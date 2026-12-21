//! O gerenciador se atualiza a partir do próprio código: compila o que está na pasta do
//! projeto e troca o executável instalado.
//!
//! A versão é um resumo do conteúdo do código. Quem compila a grava no executável (pela
//! variável [`VARIAVEL_DA_VERSAO`]); por isso uma cópia sabe qual é sem consultar ninguém, e
//! mudar e desfazer uma linha não conta como versão nova.

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use ppgs_aplicacao::{Atualizador, Avanco};
use rustix::process::{Pid, Signal, kill_process_group};
use sha2::{Digest, Sha256};

use crate::texto::sem_cores;

/// Lida em `apps/gerenciador` ao compilar.
pub const VARIAVEL_DA_VERSAO: &str = "PPGS_VERSAO";

const PROGRAMA: &str = "gerenciador";
/// De onde sai o executável. A documentação, a CLI e os testes não o mudam.
const FONTES: &[&str] = &["Cargo.toml", "Cargo.lock", "crates", "apps/gerenciador", "recursos"];

/// Quanto da barra cabe aos crates. O resto é a montagem final, que leva quase todo o tempo
/// e sobre a qual o cargo não diz nada até terminar.
const PARTE_DOS_CRATES: f32 = 0.2;
/// A montagem que demora mais que a anterior para aqui, e não em 100%.
const QUASE: f32 = 0.98;
const MONTAGEM_TIPICA: Duration = Duration::from_secs(30);

const INTERVALO: Duration = Duration::from_millis(150);
const LINHAS_DO_ERRO: usize = 12;

pub struct AtualizacaoPeloCodigo {
    /// A pasta com o código.
    projeto: PathBuf,
    instalado: PathBuf,
    /// A que está aberta; `None` em uma cópia que não veio de uma atualização.
    versao: Option<String>,
    /// Onde ficam o registro da compilação e o tempo que ela levou.
    dados: PathBuf,
}

impl AtualizacaoPeloCodigo {
    pub fn nova(projeto: PathBuf, instalado: PathBuf, versao: Option<String>, dados: PathBuf) -> Self {
        Self { projeto, instalado, versao, dados }
    }

    /// Para quem está de fora: a versão é a que o executável instalado diz ser.
    pub fn do_instalado(projeto: PathBuf, instalado: PathBuf, dados: PathBuf) -> Self {
        let versao = versao_do_executavel(&instalado).unwrap_or_default();
        Self::nova(projeto, instalado, Some(versao), dados)
    }

    fn compilado(&self) -> PathBuf {
        self.projeto.join("target/release").join(PROGRAMA)
    }

    fn arquivo_do_tempo(&self) -> PathBuf {
        self.dados.join("tempo-de-montagem")
    }

    fn tempo_esperado(&self) -> Duration {
        let lido = fs::read_to_string(self.arquivo_do_tempo()).ok();
        let segundos = lido.and_then(|t| t.trim().parse().ok()).filter(|s| (1..=3600).contains(s));
        segundos.map_or(MONTAGEM_TIPICA, Duration::from_secs)
    }

    fn compilar(
        &self,
        versao: &str,
        avanco: &mut dyn FnMut(Avanco),
        desistiu: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let mut filho = Command::new("cargo")
            .args(["build", "--release", "--locked", "--package", PROGRAMA, "--target-dir"])
            .arg(self.projeto.join("target"))
            .current_dir(&self.projeto)
            .env(VARIAVEL_DA_VERSAO, versao)
            // Sem um terminal, o cargo só conta o progresso se mandarem.
            .env("CARGO_TERM_PROGRESS_WHEN", "always")
            .env("CARGO_TERM_PROGRESS_WIDTH", "120")
            .env("CARGO_TERM_COLOR", "never")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            // Desistir encerra também os compiladores que ele abriu.
            .process_group(0)
            .spawn()
            .map_err(|erro| format!("Não foi possível executar o cargo: {erro}"))?;
        let linhas = ler_linhas(&mut filho)?;
        let mut compilacao = Compilacao::nova(self.tempo_esperado());
        let mut registro = Vec::new();
        loop {
            match linhas.recv_timeout(INTERVALO) {
                Ok(linha) => {
                    if !compilacao.ler(&linha, Instant::now()) {
                        registro.push(linha);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if desistiu() {
                encerrar(&mut filho)?;
                return Err("A atualização foi cancelada".into());
            }
            if let Some(novo) = compilacao.novidade(Instant::now()) {
                avanco(novo);
            }
        }
        let estado = filho.wait().map_err(|erro| format!("cargo: {erro}"))?;
        self.anotar(&registro, estado, &compilacao)
    }

    /// Guarda o registro e o tempo; o que falhou vira um erro com o começo do motivo.
    fn anotar(&self, registro: &[String], estado: ExitStatus, compilacao: &Compilacao) -> Result<(), String> {
        let arquivo = self.dados.join("compilacao.log");
        let guardado = fs::create_dir_all(&self.dados).and_then(|()| fs::write(&arquivo, registro.join("\n")));
        if let Err(erro) = &guardado {
            log::warn!("{}: {erro}", arquivo.display());
        }
        if !estado.success() {
            let onde = if guardado.is_ok() { format!("\n\nTudo em {}", arquivo.display()) } else { String::new() };
            return Err(format!("{}{onde}", resumir(registro)));
        }
        if let Some(inicio) = compilacao.montando {
            let segundos = inicio.elapsed().as_secs().max(1);
            if let Err(erro) = fs::write(self.arquivo_do_tempo(), segundos.to_string()) {
                log::warn!("{}: {erro}", self.arquivo_do_tempo().display());
            }
        }
        Ok(())
    }

    /// Troca o executável de uma vez. O que está rodando continua com o antigo.
    fn por_no_lugar(&self, versao: &str) -> Result<(), String> {
        let compilado = self.compilado();
        if versao_do_executavel(&compilado).as_deref() != Some(versao) {
            return Err(format!("{} não é a versão que acabou de ser compilada", compilado.display()));
        }
        let explicar = |erro: std::io::Error| format!("{}: {erro}", self.instalado.display());
        let pasta = self.instalado.parent().ok_or("O gerenciador não está em uma pasta")?;
        fs::create_dir_all(pasta).map_err(explicar)?;
        let novo = pasta.join(format!(".{PROGRAMA}-novo-{}", std::process::id()));
        let trocado = fs::copy(&compilado, &novo).and_then(|_| fs::rename(&novo, &self.instalado));
        if trocado.is_err() {
            let _ = fs::remove_file(&novo);
        }
        trocado.map_err(explicar)
    }
}

impl Atualizador for AtualizacaoPeloCodigo {
    fn procurar(&self) -> Result<Option<String>, String> {
        let Some(aberta) = &self.versao else {
            return Err("Esta cópia foi compilada à mão. Só a instalada se atualiza: gerenciador-cli atualizar".into());
        };
        let nova = versao_do_codigo(&self.projeto)?;
        Ok((nova != *aberta).then_some(nova))
    }

    fn instalar(&self, avanco: &mut dyn FnMut(Avanco), desistiu: &dyn Fn() -> bool) -> Result<(), String> {
        avanco(Avanco { fracao: 0.0, etapa: "Preparando".into() });
        // Antes de compilar: se o código mudar no meio, a próxima procura o percebe.
        let versao = versao_do_codigo(&self.projeto)?;
        self.compilar(&versao, avanco, desistiu)?;
        if desistiu() {
            return Err("A atualização foi cancelada".into());
        }
        self.por_no_lugar(&versao)?;
        avanco(Avanco { fracao: 1.0, etapa: "Pronto".into() });
        Ok(())
    }
}

/// O que o executável responde a `--version`: o nome e a versão.
fn versao_do_executavel(executavel: &Path) -> Option<String> {
    let saida = Command::new(executavel).arg("--version").stdin(Stdio::null()).output().ok()?;
    let texto = String::from_utf8(saida.stdout).ok()?;
    texto.trim().strip_prefix(PROGRAMA).map(|v| v.trim().to_owned())
}

/// Um resumo do nome e do conteúdo de cada arquivo que entra no executável.
fn versao_do_codigo(projeto: &Path) -> Result<String, String> {
    let mut arquivos = Vec::new();
    let resultado = FONTES.iter().try_for_each(|fonte| reunir(projeto, &projeto.join(fonte), &mut arquivos));
    resultado.map_err(|erro| format!("Não foi possível ler o código do gerenciador: {erro}"))?;
    arquivos.sort();
    let mut resumo = Sha256::new();
    for (nome, conteudo) in arquivos {
        for parte in [nome.as_os_str().as_encoded_bytes(), &conteudo] {
            resumo.update(parte.len().to_le_bytes());
            resumo.update(parte);
        }
    }
    Ok(resumo.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect())
}

fn reunir(projeto: &Path, caminho: &Path, arquivos: &mut Vec<(PathBuf, Vec<u8>)>) -> Result<(), String> {
    let explicar = |erro: std::io::Error| format!("{}: {erro}", caminho.display());
    if fs::metadata(caminho).map_err(explicar)?.is_file() {
        let nome = caminho.strip_prefix(projeto).unwrap_or(caminho).to_owned();
        arquivos.push((nome, fs::read(caminho).map_err(explicar)?));
        return Ok(());
    }
    for entrada in fs::read_dir(caminho).map_err(explicar)? {
        let entrada = entrada.map_err(explicar)?;
        let nome = entrada.file_name();
        let nome = nome.to_string_lossy();
        // Os temporários dos editores, os testes e os links, que poderiam dar em círculos.
        let de_fora = nome.starts_with('.') || nome.ends_with('~') || nome == "tests" || nome.contains("_testes");
        if !de_fora && !entrada.file_type().map_err(explicar)?.is_symlink() {
            reunir(projeto, &entrada.path(), arquivos)?;
        }
    }
    Ok(())
}

/// As linhas que o cargo escreve. O progresso ele reescreve por cima, com `\r`.
fn ler_linhas(filho: &mut Child) -> Result<Receiver<String>, String> {
    let saida = filho.stderr.take().ok_or("O cargo não tem saída")?;
    let (enviar, linhas) = channel();
    let ler = move || {
        let mut saida = BufReader::new(saida);
        let mut linha = Vec::new();
        while let Ok(1..) = ate_o_fim_da_linha(&mut saida, &mut linha) {
            let texto = sem_cores(&String::from_utf8_lossy(&linha)).trim_end().to_owned();
            linha.clear();
            if !texto.is_empty() && enviar.send(texto).is_err() {
                break;
            }
        }
    };
    thread::Builder::new().name("cargo".into()).spawn(ler).map_err(|e| e.to_string())?;
    Ok(linhas)
}

fn ate_o_fim_da_linha(saida: &mut impl BufRead, linha: &mut Vec<u8>) -> std::io::Result<usize> {
    let mut lidos = 0;
    for byte in saida.bytes() {
        let byte = byte?;
        lidos += 1;
        if matches!(byte, b'\n' | b'\r') {
            break;
        }
        linha.push(byte);
    }
    Ok(lidos)
}

fn encerrar(filho: &mut Child) -> Result<(), String> {
    if let Some(pid) = i32::try_from(filho.id()).ok().and_then(Pid::from_raw)
        && let Err(erro) = kill_process_group(pid, Signal::TERM)
    {
        log::warn!("não foi possível encerrar o cargo: {erro}");
    }
    filho.wait().map(|_| ()).map_err(|erro| format!("cargo: {erro}"))
}

/// O primeiro erro do compilador, que costuma ser a causa dos outros.
fn resumir(registro: &[String]) -> String {
    let inicio = registro.iter().position(|l| l.starts_with("error"));
    let inicio = inicio.unwrap_or_else(|| registro.len().saturating_sub(LINHAS_DO_ERRO));
    registro.iter().skip(inicio).take(LINHAS_DO_ERRO).map(String::as_str).collect::<Vec<_>>().join("\n")
}

/// Traduz o que o cargo conta em um avanço.
struct Compilacao {
    /// Quantos crates já estavam prontos quando ele começou.
    prontos: Option<f32>,
    dos_crates: f32,
    montando: Option<Instant>,
    esperado: Duration,
    etapa: String,
    ultimo: Avanco,
}

impl Compilacao {
    fn nova(esperado: Duration) -> Self {
        Self {
            prontos: None,
            dos_crates: 0.0,
            montando: None,
            esperado,
            etapa: "Preparando".into(),
            ultimo: Avanco::default(),
        }
    }

    /// Devolve se a linha era só progresso, que não interessa ao registro.
    fn ler(&mut self, linha: &str, agora: Instant) -> bool {
        let linha = linha.trim_start();
        if let Some(nome) = linha.strip_prefix("Compiling ").and_then(|l| l.split(' ').next()) {
            if nome == PROGRAMA {
                self.montando = Some(agora);
                self.etapa = "Montando o programa".into();
            } else {
                self.etapa = format!("Compilando {nome}");
            }
        } else if linha.starts_with("Blocking waiting") {
            self.etapa = "Esperando outra compilação terminar".into();
        } else if linha.starts_with("Building [") {
            if let Some((feitos, total)) = contagem(linha) {
                let prontos = *self.prontos.get_or_insert(feitos);
                // O último é o próprio programa, que conta à parte.
                let a_fazer = (total - 1.0 - prontos).max(1.0);
                self.dos_crates = ((feitos - prontos) / a_fazer).clamp(0.0, 1.0);
            }
            return true;
        }
        false
    }

    fn fracao(&self, agora: Instant) -> f32 {
        let Some(inicio) = self.montando else { return self.dos_crates * PARTE_DOS_CRATES };
        let passou = agora.saturating_duration_since(inicio).as_secs_f32() / self.esperado.as_secs_f32();
        PARTE_DOS_CRATES + (1.0 - PARTE_DOS_CRATES) * passou.min(QUASE)
    }

    /// O avanço, se mudou desde a última vez. Ele nunca volta atrás.
    fn novidade(&mut self, agora: Instant) -> Option<Avanco> {
        let avanco = Avanco { fracao: self.fracao(agora).max(self.ultimo.fracao), etapa: self.etapa.clone() };
        (avanco != self.ultimo).then(|| {
            self.ultimo = avanco.clone();
            avanco
        })
    }
}

/// `Building [=====>   ] 367/371: ppgs-infra, ppgs-ui`
fn contagem(linha: &str) -> Option<(f32, f32)> {
    let (feitos, total) = linha.split_once("] ")?.1.split(':').next()?.trim().split_once('/')?;
    Some((feitos.parse().ok()?, total.parse().ok()?))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_barra_segue_os_crates_depois_o_tempo_e_nunca_volta() {
        let inicio = Instant::now();
        let mut c = Compilacao::nova(Duration::from_secs(20));
        assert!(!c.ler("   Compiling ppgs-dominio v0.1.0 (/x)", inicio));
        assert!(c.ler("    Building [=====> ] 366/371: ppgs-dominio", inicio));
        assert_eq!(c.novidade(inicio).unwrap(), Avanco { fracao: 0.0, etapa: "Compilando ppgs-dominio".into() });
        c.ler("    Building [=====> ] 368/371: ppgs-infra, ppgs-ui", inicio);
        let metade = c.novidade(inicio).unwrap().fracao;
        assert!((metade - PARTE_DOS_CRATES / 2.0).abs() < 0.001, "{metade}");
        assert!(c.novidade(inicio).is_none(), "nada mudou");

        c.ler("   Compiling gerenciador v0.1.0 (/x)", inicio);
        let no_meio = c.novidade(inicio + Duration::from_secs(10)).unwrap().fracao;
        assert!((no_meio - 0.6).abs() < 0.001, "{no_meio}");
        let atrasada = c.novidade(inicio + Duration::from_secs(90)).unwrap().fracao;
        assert!(atrasada < 1.0, "só termina quando terminar");
    }
}
