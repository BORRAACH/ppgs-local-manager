//! Projetos rodando direto na máquina. O processo vive além do gerenciador: escreve
//! o log em arquivo e fica anotado, e só mexemos num processo se ele ainda for
//! aquele que anotamos.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use ppgs_aplicacao::{Acompanhamento, Fluxo, LinhaBruta, ProcessoVisto, ProcessosLocais, RegistroLocal, Varredura};
use ppgs_dominio::{AreaDeTrabalho, ExecucaoLocal, Identificador, Observacao, Projeto};
use rustix::process::{Pid, Signal, kill_process_group};
use serde::{Deserialize, Serialize};

use crate::texto::sem_cores;

/// Quanto esperar depois de pedir para encerrar, e depois de forçar.
const PACIENCIA: Duration = Duration::from_secs(5);
const DEPOIS_DE_FORCAR: Duration = Duration::from_secs(2);
/// Um log maior que isto não é continuado num reinício: começa outro.
const MAIOR_LOG: u64 = 10 * 1024 * 1024;
/// Quanto do fim de um log antigo mostrar ao abrir.
const FIM_DO_LOG: u64 = 1024 * 1024;
const MAIOR_LINHA: usize = 64 * 1024;
const INTERVALO_DO_LOG: Duration = Duration::from_millis(200);

/// O bastante para reconhecer um processo: o número sozinho é reaproveitado.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Processo {
    pid: u32,
    /// O campo `starttime` de `/proc/<pid>/stat`, contado desde o boot.
    inicio: u64,
    boot: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Anotacao {
    processo: Option<Processo>,
    iniciado_em: Option<u64>,
    area: Option<AreaEscrita>,
}

#[derive(Debug, Serialize, Deserialize)]
struct AreaEscrita {
    seletor: String,
    nome: String,
    monitor: String,
}

fn boot() -> String {
    fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default().trim().to_owned()
}

/// O início de um processo vivo. Um zumbi já terminou: só falta alguém recolhê-lo.
fn inicio_de(pid: u32) -> Option<(u64, bool)> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // O nome do programa, entre parênteses, pode ter espaços e até parênteses.
    let (_, resto) = stat.rsplit_once(')')?;
    let mut campos = resto.split_whitespace();
    let estado = campos.next()?;
    Some((campos.nth(18)?.parse().ok()?, !matches!(estado, "Z" | "X")))
}

impl Processo {
    fn vivo(&self) -> bool {
        inicio_de(self.pid) == Some((self.inicio, true)) && self.boot == boot()
    }

    fn sinalizar(&self, sinal: Signal) -> Result<(), String> {
        let pid = i32::try_from(self.pid).ok().and_then(Pid::from_raw).ok_or("PID inválido")?;
        match kill_process_group(pid, sinal) {
            Ok(()) | Err(rustix::io::Errno::SRCH) => Ok(()),
            Err(erro) => Err(format!("não foi possível encerrar o processo {}: {erro}", self.pid)),
        }
    }

    fn esperar_o_fim(&self, limite: Duration) -> bool {
        let fim = Instant::now() + limite;
        while self.vivo() {
            if Instant::now() >= fim {
                return false;
            }
            thread::sleep(Duration::from_millis(50));
        }
        true
    }
}

fn codigo(estado: ExitStatus) -> i32 {
    // Morto por um sinal: 128 + sinal, como o shell e o Docker contam.
    estado.code().unwrap_or_else(|| 128 + estado.signal().unwrap_or_default())
}

/// Os processos que este gerenciador iniciou nesta execução. Só deles se sabe o
/// código de saída, e só ele pode recolhê-los.
#[derive(Default)]
struct Filhos {
    vivos: HashMap<u32, Child>,
    codigos: HashMap<u32, i32>,
}

impl Filhos {
    fn recolher(&mut self) {
        let mut acabaram = Vec::new();
        for (pid, filho) in &mut self.vivos {
            if let Ok(Some(estado)) = filho.try_wait() {
                acabaram.push((*pid, codigo(estado)));
            }
        }
        for (pid, codigo) in acabaram {
            self.vivos.remove(&pid);
            self.codigos.insert(pid, codigo);
        }
    }
}

pub struct ProcessosNaMaquina {
    /// Uma pasta por projeto.
    pasta: PathBuf,
    filhos: Mutex<Filhos>,
}

fn com_contexto<T>(feito: io::Result<T>, caminho: &Path) -> Result<T, String> {
    feito.map_err(|erro| format!("{}: {erro}", caminho.display()))
}

impl ProcessosNaMaquina {
    pub fn novo(pasta: PathBuf) -> Self {
        Self { pasta, filhos: Mutex::default() }
    }

    fn filhos(&self) -> MutexGuard<'_, Filhos> {
        self.filhos.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn pasta_de(&self, projeto: &Identificador) -> PathBuf {
        self.pasta.join(projeto.como_str())
    }

    fn ler(&self, projeto: &Identificador) -> Anotacao {
        let caminho = self.pasta_de(projeto).join("estado.json");
        let Ok(texto) = fs::read_to_string(&caminho) else { return Anotacao::default() };
        serde_json::from_str(&texto).unwrap_or_else(|erro| {
            log::warn!("{} ilegível, ignorado: {erro}", caminho.display());
            Anotacao::default()
        })
    }

    /// Lê, muda e grava a anotação sem que outro gerenciador (a CLI, por exemplo)
    /// entre no meio.
    fn anotar<T>(
        &self,
        projeto: &Identificador,
        mudar: impl FnOnce(&mut Anotacao) -> Result<T, String>,
    ) -> Result<T, String> {
        let pasta = self.pasta_de(projeto);
        com_contexto(fs::create_dir_all(&pasta), &pasta)?;
        let trava = com_contexto(File::create(pasta.join("trava")), &pasta)?;
        com_contexto(trava.lock(), &pasta)?;
        let mut anotacao = self.ler(projeto);
        let feito = mudar(&mut anotacao)?;
        let texto = serde_json::to_string_pretty(&anotacao).map_err(|e| e.to_string())?;
        // Temporário e troca: quem lê sem a trava nunca vê meio arquivo.
        let (caminho, temporario) = (pasta.join("estado.json"), pasta.join("estado.json.tmp"));
        com_contexto(fs::write(&temporario, texto).and_then(|()| fs::rename(&temporario, &caminho)), &caminho)?;
        Ok(feito)
    }

    fn lancar(&self, projeto: &Projeto, local: &ExecucaoLocal, log: &File) -> Result<Child, String> {
        let (programa, args) = local.comando.split_first().ok_or("local.comando está vazio")?;
        // Um caminho relativo valeria a partir da pasta do gerenciador, e não da do projeto.
        let programa = if programa.contains('/') { projeto.raiz.join(programa) } else { programa.into() };
        let saida = || log.try_clone().map_err(|e| e.to_string());
        Command::new(&programa)
            .args(args)
            .envs(&local.ambiente)
            .current_dir(&projeto.raiz)
            .stdin(Stdio::null())
            .stdout(saida()?)
            .stderr(saida()?)
            // Num grupo próprio, um Ctrl+C no terminal do gerenciador não chega a ele.
            .process_group(0)
            .spawn()
            .map_err(|erro| match erro.kind() {
                ErrorKind::NotFound => format!(
                    "{} não existe. Confira local.comando no projeto.toml; num projeto Python, crie o ambiente com: \
                     uv sync",
                    programa.display()
                ),
                _ => format!("não foi possível executar {}: {erro}", programa.display()),
            })
    }
}

/// O arquivo de log para um início: continua o atual, com um aviso no meio, ou
/// começa outro e guarda o anterior.
fn abrir_log(pasta: &Path, continuacao: Option<&str>) -> Result<File, String> {
    let caminho = pasta.join("saida.log");
    let cabe = fs::metadata(&caminho).is_ok_and(|m| m.len() < MAIOR_LOG);
    if !(continuacao.is_some() && cabe)
        && let Err(erro) = fs::rename(&caminho, pasta.join("saida.anterior.log"))
        && erro.kind() != ErrorKind::NotFound
    {
        return Err(format!("{}: {erro}", caminho.display()));
    }
    let mut arquivo = com_contexto(OpenOptions::new().create(true).append(true).open(&caminho), &caminho)?;
    if let Some(motivo) = continuacao {
        com_contexto(writeln!(arquivo, "── reiniciado: {motivo} ──"), &caminho)?;
    }
    Ok(arquivo)
}

impl ProcessosLocais for ProcessosNaMaquina {
    fn iniciar(&self, projeto: &Projeto, continuacao: Option<&str>) -> Result<u32, String> {
        let local = projeto.local.as_ref().ok_or("falta [local] no projeto.toml")?;
        self.anotar(&projeto.id, |anotacao| {
            if anotacao.processo.as_ref().is_some_and(Processo::vivo) {
                return Err(format!("{} já está rodando", projeto.nome));
            }
            let log = abrir_log(&self.pasta_de(&projeto.id), continuacao)?;
            let filho = self.lancar(projeto, local, &log)?;
            let pid = filho.id();
            // Mesmo que já tenha terminado, continua em /proc até ser recolhido.
            let inicio = inicio_de(pid).map(|(inicio, _)| inicio);
            let mut filhos = self.filhos();
            filhos.codigos.remove(&pid);
            filhos.vivos.insert(pid, filho);
            anotacao.processo = inicio.map(|inicio| Processo { pid, inicio, boot: boot() });
            let agora = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
            anotacao.iniciado_em = Some(agora.as_secs());
            Ok(pid)
        })
    }

    fn parar(&self, projeto: &Projeto) -> Result<(), String> {
        let Some(processo) = self.ler(&projeto.id).processo.filter(Processo::vivo) else { return Ok(()) };
        processo.sinalizar(Signal::TERM)?;
        if !processo.esperar_o_fim(PACIENCIA) {
            log::warn!("{} não encerrou a pedido; forçando", projeto.id);
            processo.sinalizar(Signal::KILL)?;
            if !processo.esperar_o_fim(DEPOIS_DE_FORCAR) {
                return Err(format!("o processo {} não encerrou", processo.pid));
            }
        }
        self.filhos().recolher();
        self.anotar(&projeto.id, |anotacao| {
            // Sem processo anotado, o fim conta como um pedido, e não como uma queda.
            if anotacao.processo.as_ref() == Some(&processo) {
                anotacao.processo = None;
            }
            Ok(())
        })
    }

    fn ver(&self, projeto: &Projeto) -> RegistroLocal {
        let Anotacao { processo, iniciado_em, area } = self.ler(&projeto.id);
        let mut filhos = self.filhos();
        filhos.recolher();
        let processo = match processo {
            None => ProcessoVisto::Parado,
            Some(p) if p.vivo() => ProcessoVisto::Rodando { pid: p.pid },
            Some(p) => ProcessoVisto::Encerrado { codigo: filhos.codigos.get(&p.pid).copied() },
        };
        let area = area.map(|AreaEscrita { seletor, nome, monitor }| AreaDeTrabalho { seletor, nome, monitor });
        RegistroLocal { processo, iniciado_em, area }
    }

    fn lembrar_area(&self, projeto: &Projeto, area: &AreaDeTrabalho) -> Result<(), String> {
        let AreaDeTrabalho { seletor, nome, monitor } = area.clone();
        self.anotar(&projeto.id, |anotacao| {
            anotacao.area = Some(AreaEscrita { seletor, nome, monitor });
            Ok(())
        })
    }

    fn varrer(&self, projeto: &Projeto) -> Varredura {
        let mut achados = Varredura::new();
        if let Some(local) = &projeto.local {
            varrer_pasta(&projeto.raiz, Path::new(""), &local.observar, &mut achados);
        }
        achados
    }

    fn acompanhar_log(
        &self,
        projeto: &Identificador,
        seguir: bool,
        ao_receber: Box<dyn Fn(LinhaBruta) + Send + Sync>,
    ) -> Result<Acompanhamento, String> {
        let mut leitor = LeitorDeLog::novo(self.pasta_de(projeto).join("saida.log"), ao_receber);
        if !seguir {
            leitor.avancar();
            leitor.soltar_resto();
            return Ok(Acompanhamento::novo(|| ()));
        }
        let cancelado = Arc::new(AtomicBool::new(false));
        let parar = Arc::clone(&cancelado);
        let seguir = move || {
            while !parar.load(Ordering::Acquire) {
                leitor.avancar();
                thread::sleep(INTERVALO_DO_LOG);
            }
        };
        thread::Builder::new().name("log".into()).spawn(seguir).map_err(|e| e.to_string())?;
        Ok(Acompanhamento::novo(move || cancelado.store(true, Ordering::Release)))
    }
}

fn varrer_pasta(raiz: &Path, relativa: &Path, observar: &Observacao, achados: &mut Varredura) {
    let Ok(entradas) = fs::read_dir(raiz.join(relativa)) else { return };
    for entrada in entradas.flatten() {
        let caminho = relativa.join(entrada.file_name());
        // Um link para uma pasta não é seguido: poderia dar em círculos.
        let Ok(tipo) = entrada.file_type() else { continue };
        if tipo.is_dir() {
            if !observar.ignora(&caminho) {
                varrer_pasta(raiz, &caminho, observar, achados);
            }
        } else if observar.observa(&caminho)
            && let Ok(dados) = fs::metadata(entrada.path())
            && dados.is_file()
        {
            achados.insert(caminho, (dados.modified().unwrap_or(SystemTime::UNIX_EPOCH), dados.len()));
        }
    }
}

/// Lê um arquivo que cresce e que pode ser trocado por outro.
struct LeitorDeLog {
    caminho: PathBuf,
    aberto: Option<(u64, File)>,
    /// O começo de uma linha que ainda não terminou.
    resto: Vec<u8>,
    /// Descarta até a próxima quebra: a leitura começou no meio de uma linha.
    no_meio: bool,
    primeira_vez: bool,
    ao_receber: Box<dyn Fn(LinhaBruta) + Send + Sync>,
}

impl LeitorDeLog {
    fn novo(caminho: PathBuf, ao_receber: Box<dyn Fn(LinhaBruta) + Send + Sync>) -> Self {
        Self { caminho, aberto: None, resto: Vec::new(), no_meio: false, primeira_vez: true, ao_receber }
    }

    /// Entrega o que chegou desde a última vez.
    fn avancar(&mut self) {
        let atual = fs::metadata(&self.caminho).ok().map(|m| m.ino());
        if let Some((numero, _)) = &self.aberto
            && atual != Some(*numero)
        {
            // Outro início: termina de ler o antigo antes de passar ao novo.
            self.ler_tudo();
            self.soltar_resto();
            self.aberto = None;
        }
        if self.aberto.is_none() && atual.is_some() {
            self.abrir();
        }
        self.ler_tudo();
    }

    fn abrir(&mut self) {
        let Ok(mut arquivo) = File::open(&self.caminho) else { return };
        let Ok(dados) = arquivo.metadata() else { return };
        if std::mem::take(&mut self.primeira_vez) && dados.len() > FIM_DO_LOG {
            self.no_meio = arquivo.seek(SeekFrom::Start(dados.len() - FIM_DO_LOG)).is_ok();
        }
        self.aberto = Some((dados.ino(), arquivo));
    }

    fn ler_tudo(&mut self) {
        let mut pedaco = vec![0; 32 * 1024];
        loop {
            let Some((_, arquivo)) = &mut self.aberto else { return };
            let lidos = match arquivo.read(&mut pedaco) {
                Ok(0) | Err(_) => return,
                Ok(lidos) => lidos,
            };
            for byte in pedaco.iter().take(lidos) {
                if *byte == b'\n' || self.resto.len() >= MAIOR_LINHA {
                    self.soltar_resto();
                }
                if *byte != b'\n' {
                    self.resto.push(*byte);
                }
            }
        }
    }

    fn soltar_resto(&mut self) {
        let linha = std::mem::take(&mut self.resto);
        if std::mem::take(&mut self.no_meio) || linha.is_empty() {
            return;
        }
        let texto = sem_cores(&String::from_utf8_lossy(&linha));
        // A saída e os erros vão para o mesmo arquivo, na ordem em que aconteceram.
        (self.ao_receber)(LinhaBruta { quando: None, fluxo: Fluxo::Saida, texto });
    }
}
