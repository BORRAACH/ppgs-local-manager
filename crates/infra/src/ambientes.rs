//! Os ambientes: lê as descrições, sobe a escuta e os programas (nesta máquina ou cada um em
//! um container) com dados só deles, e guarda o que passou entre eles.

use std::collections::BTreeMap;
use std::fs::{self, DirBuilder, File};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ppgs_aplicacao::{
    Acompanhamento, Ambientes, ErroDoMotor, LinhaBruta, MotorDeSandbox, ProcessoVisto, ProcessosLocais,
    ProjetoComDefeito, RegistroDoAmbiente, SandboxObservado, servicos,
};
use ppgs_dominio::{
    Ambiente, Comandos, Contrato, Destino, Esquema, Estado, Execucao, ExecucaoLocal, Falha, Identificador, Imagem,
    Instancia, Ligacao, Limites, Lugar, Observacao, Projeto, Rede, RefInstancia, Requisicao, Sandbox, Servico, Troca,
    Valores,
};
use serde::Deserialize;
use serde_json::Value;

use crate::ProcessosNaMaquina;
use crate::cauda::Cauda;
use crate::escuta::{self, Configuracao, Container, DestinoEscrito as Alcance, LigacaoEscrita};
use crate::pastas;

/// Um corpo gravado tem até 64 KB de cada lado, e o JSON pode crescer ao ser escapado.
const MAIOR_TROCA: usize = 1024 * 1024;
const ESPERA_DA_ESCUTA: Duration = Duration::from_secs(5);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Descricao {
    id: String,
    nome: String,
    #[serde(default)]
    descricao: String,
    servico: Vec<ServicoEscrito>,
    #[serde(default)]
    ligacao: Vec<LigacaoDescrita>,
    #[serde(default)]
    contrato: Vec<ContratoEscrito>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServicoEscrito {
    projeto: String,
    /// Sem ele, o serviço tem o nome do projeto.
    nome: Option<String>,
    comando: Option<ComandosEscritos>,
    dados_de: Option<String>,
    #[serde(default)]
    ambiente: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ComandosEscritos {
    isolado: Vec<String>,
    maquina: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LigacaoDescrita {
    de: String,
    para: String,
    porta: u16,
    destino: DestinoEscrito,
    pronto: Option<String>,
}

/// O combinado para uma rota. Os esquemas são arquivos JSON Schema em `<ambiente>/contratos/`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContratoEscrito {
    /// `POST /api/pedidos`; um trecho entre chaves serve a qualquer valor.
    rota: String,
    pedido: Option<String>,
    /// Por código da resposta.
    #[serde(default)]
    resposta: BTreeMap<String, String>,
}

/// `"servico:porta"` ou o número de uma porta desta máquina. Um endereço não serve, de propósito.
#[derive(Deserialize)]
#[serde(untagged)]
enum DestinoEscrito {
    Porta(u16),
    Nome(String),
}

/// Um esquema cita outro por `$ref`; mais fundo que isto é um círculo.
const MAIS_FUNDO: usize = 8;

/// Lê um arquivo de esquema e põe no lugar de cada `$ref` o arquivo citado.
fn ler_esquema(pasta: &Path, arquivo: &str, fundura: usize) -> Result<Value, String> {
    // Só um nome: um contrato não sai da pasta dele.
    if Path::new(arquivo).file_name().is_none_or(|nome| nome != arquivo) {
        return Err(format!("{arquivo:?} não é o nome de um arquivo em {}", pasta.display()));
    }
    if fundura > MAIS_FUNDO {
        return Err(format!("{arquivo}: os esquemas citam uns aos outros em círculo"));
    }
    let caminho = pasta.join(arquivo);
    let texto = com_contexto(fs::read_to_string(&caminho), &caminho)?;
    let mut lido = serde_json::from_str(&texto).map_err(|e| format!("{arquivo}: {e}"))?;
    trocar_citados(&mut lido, &|citado| ler_esquema(pasta, citado, fundura + 1))?;
    Ok(lido)
}

fn trocar_citados(valor: &mut Value, ler: &dyn Fn(&str) -> Result<Value, String>) -> Result<(), String> {
    if let Some(citado) = valor.get("$ref").and_then(Value::as_str) {
        *valor = ler(citado)?;
        return Ok(());
    }
    match valor {
        Value::Array(itens) => itens.iter_mut().try_for_each(|item| trocar_citados(item, ler)),
        Value::Object(campos) => campos.values_mut().try_for_each(|campo| trocar_citados(campo, ler)),
        _ => Ok(()),
    }
}

fn ler_contrato(escrito: ContratoEscrito, pasta: &Path) -> Result<Contrato, String> {
    let rota = escrito.rota;
    let (metodo, caminho) = rota.split_once(' ').ok_or_else(|| format!("rota {rota:?}: use \"POST /caminho\""))?;
    let esquema = |arquivo: &String| {
        let lido = ler_esquema(pasta, arquivo, 0)?;
        Esquema::ler(&lido).map_err(|erro| format!("{arquivo}: {erro}"))
    };
    let resposta = |(codigo, arquivo): (&String, &String)| {
        let codigo = codigo.parse().map_err(|_| format!("{rota}: {codigo:?} não é um código de resposta"))?;
        Ok::<_, String>((codigo, esquema(arquivo)?))
    };
    Ok(Contrato {
        metodo: metodo.to_owned(),
        caminho: caminho.trim().to_owned(),
        pedido: escrito.pedido.as_ref().map(esquema).transpose()?,
        respostas: escrito.resposta.iter().map(resposta).collect::<Result<_, _>>()?,
    })
}

/// Os arquivos de uma pasta e das que estão nela, com o caminho a partir dela.
fn ler_arquivos(raiz: &Path, pasta: &Path, lidos: &mut Vec<(PathBuf, String)>) -> Result<(), String> {
    let entradas = match fs::read_dir(pasta) {
        Err(erro) if erro.kind() == ErrorKind::NotFound => return Ok(()),
        entradas => com_contexto(entradas, pasta)?,
    };
    let mut entradas = com_contexto(entradas.collect::<std::io::Result<Vec<_>>>(), pasta)?;
    entradas.sort_by_key(fs::DirEntry::file_name);
    for entrada in entradas {
        let caminho = entrada.path();
        let tipo = com_contexto(entrada.file_type(), &caminho)?;
        if tipo.is_dir() {
            ler_arquivos(raiz, &caminho, lidos)?;
        } else if tipo.is_file() {
            let texto = com_contexto(fs::read_to_string(&caminho), &caminho)?;
            lidos.push((caminho.strip_prefix(raiz).unwrap_or(&caminho).to_owned(), texto));
        }
    }
    Ok(())
}

/// `pasta` é onde está a descrição: os contratos, os cenários e os dados com que cada serviço
/// começa ficam em uma com o nome do ambiente.
fn interpretar(texto: &str, pasta: &Path) -> Result<Ambiente, String> {
    let lida: Descricao = toml::from_str(texto).map_err(|e| e.to_string())?;
    let id = |texto: String| Identificador::novo(texto).map_err(|e| e.to_string());
    let do_ambiente = pasta.join(&lida.id);
    let servico = |s: ServicoEscrito| {
        let projeto = id(s.projeto)?;
        let nome = s.nome.map(id).transpose()?.unwrap_or_else(|| projeto.clone());
        let (dados, mut arquivos) = (do_ambiente.join("dados").join(nome.como_str()), Vec::new());
        ler_arquivos(&dados, &dados, &mut arquivos)?;
        Ok::<_, String>(Servico {
            nome,
            projeto,
            comando: s.comando.map(|c| Comandos { isolado: c.isolado, maquina: c.maquina }),
            dados_de: s.dados_de.map(id).transpose()?,
            arquivos,
            ambiente: s.ambiente,
        })
    };
    let ligacao = |l: LigacaoDescrita| {
        let destino = match l.destino {
            DestinoEscrito::Porta(porta) => Destino::Porta(porta),
            DestinoEscrito::Nome(texto) => {
                let servico = texto.split_once(':').and_then(|(nome, porta)| {
                    Some(Destino::Servico { nome: id(nome.to_owned()).ok()?, porta: porta.parse().ok()? })
                });
                servico.ok_or_else(|| {
                    format!(
                        "destino {texto:?}: use \"servico:porta\" ou o número de uma porta desta máquina. Um \
                         ambiente de teste não alcança servidores de verdade"
                    )
                })?
            }
        };
        Ok::<_, String>(Ligacao { de: id(l.de)?, para: id(l.para)?, porta: l.porta, destino, pronto: l.pronto })
    };
    let contratos = do_ambiente.join("contratos");
    let ambiente = Ambiente {
        id: id(lida.id)?,
        nome: lida.nome,
        descricao: lida.descricao,
        servicos: lida.servico.into_iter().map(servico).collect::<Result<_, _>>()?,
        ligacoes: lida.ligacao.into_iter().map(ligacao).collect::<Result<_, _>>()?,
        contratos: lida.contrato.into_iter().map(|c| ler_contrato(c, &contratos)).collect::<Result<_, _>>()?,
    };
    ambiente.conferir()?;
    Ok(ambiente)
}

/// De quanto em quanto tempo perguntar de novo ao motor como estão os containers: cada
/// pergunta abre um processo.
const ENTRE_PERGUNTAS: Duration = Duration::from_secs(2);
/// O mesmo com a escuta parada, quando é raro algo mudar.
const ENTRE_PERGUNTAS_PARADO: Duration = Duration::from_secs(10);

pub struct AmbientesLocais {
    /// Onde estão as descrições: um `.toml` por ambiente.
    descricoes: Vec<PathBuf>,
    /// Uma pasta por ambiente, com tudo o que ele grava.
    dados: PathBuf,
    /// O que roda fora dos ambientes, para não disputar a mesma porta.
    soltos: Arc<dyn ProcessosLocais>,
    /// Onde os ambientes isolados rodam.
    motor: Arc<dyn MotorDeSandbox>,
    /// Quem vira a escuta: este executável (veja [`escuta::se_for_a_escuta`]).
    executavel: PathBuf,
    /// Um só por ambiente: é ele que sabe o código de saída do que iniciou.
    processos: Mutex<BTreeMap<Identificador, Arc<ProcessosNaMaquina>>>,
    /// Os containers de cada ambiente, e quando se perguntou por eles.
    vistos: Mutex<BTreeMap<Identificador, (Instant, Vec<Instancia>)>>,
}

fn com_contexto<T>(feito: std::io::Result<T>, caminho: &Path) -> Result<T, String> {
    feito.map_err(|erro| format!("{}: {erro}", caminho.display()))
}

fn pasta_de(caminho: &Path) -> &Path {
    caminho.parent().unwrap_or(caminho)
}

fn escuta_id() -> Result<Identificador, String> {
    Identificador::novo(Ambiente::ESCUTA).map_err(|e| e.to_string())
}

/// 32 dígitos que ninguém adivinha.
fn sortear_segredo() -> std::io::Result<String> {
    let mut bytes = [0_u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// De uma vez: quem lê no meio não pode pegar a metade.
fn trocar_conteudo(caminho: &Path, texto: &str) -> Result<(), String> {
    let temporario = caminho.with_extension("tmp");
    com_contexto(fs::write(&temporario, texto).and_then(|()| fs::rename(&temporario, caminho)), caminho)
}

/// O bastante de um projeto para [`ProcessosNaMaquina`] cuidar do processo dele.
fn programa(id: Identificador, raiz: PathBuf, comando: Vec<String>) -> Projeto {
    let local = ExecucaoLocal { comando, ambiente: BTreeMap::new(), porta: None, observar: Observacao::default() };
    let execucao = Execucao {
        comando: Vec::new(),
        pasta_codigo: String::new(),
        pasta_dados: String::new(),
        ambiente: BTreeMap::new(),
        ocultar: Vec::new(),
    };
    Projeto {
        nome: id.to_string(),
        id,
        descricao: String::new(),
        raiz,
        imagem: Imagem { dockerfile: PathBuf::new(), dependencias: Vec::new() },
        execucao,
        limites: Limites::default(),
        local: Some(local),
        antes_do_commit: None,
    }
}

/// O sandbox em que um ambiente roda isolado. Tem o nome dele, e nenhum projeto.
fn sandbox(ambiente: &Ambiente) -> Sandbox {
    Sandbox { id: ambiente.id.clone(), projeto: None, rede: Rede::Isolada, instancias: Vec::new() }
}

fn achar<'a>(projetos: &'a [Projeto], servico: &Servico) -> Result<&'a Projeto, String> {
    let achado = projetos.iter().find(|p| p.id == servico.projeto);
    achado.ok_or_else(|| format!("o projeto {} não está cadastrado", servico.projeto))
}

/// Um início em andamento: o que todos os programas precisam saber.
struct Partida<'a> {
    ambiente: &'a Ambiente,
    projetos: &'a [Projeto],
    lugar: Lugar,
    pasta: PathBuf,
    segredo: String,
    escuta: Ipv4Addr,
}

impl Partida<'_> {
    fn container(&self, servico: &Identificador, porta: u16) -> Container {
        Container { porta, sandbox: self.ambiente.id.to_string(), instancia: servico.to_string() }
    }
}

impl AmbientesLocais {
    pub fn novo(
        descricoes: Vec<PathBuf>,
        dados: PathBuf,
        soltos: Arc<dyn ProcessosLocais>,
        motor: Arc<dyn MotorDeSandbox>,
        executavel: PathBuf,
    ) -> Self {
        let (processos, vistos) = (Mutex::default(), Mutex::default());
        Self { descricoes, dados, soltos, motor, executavel, processos, vistos }
    }

    fn pasta(&self, ambiente: &Identificador) -> PathBuf {
        self.dados.join(ambiente.como_str())
    }

    fn gravacao(&self, ambiente: &Identificador) -> PathBuf {
        self.pasta(ambiente).join("trafego.jsonl")
    }

    fn lugar(&self, ambiente: &Identificador) -> Lugar {
        let escrito = fs::read_to_string(self.pasta(ambiente).join("lugar")).unwrap_or_default();
        Lugar::TODOS.into_iter().find(|l| l.nome() == escrito.trim()).unwrap_or_default()
    }

    fn processos(&self, ambiente: &Identificador) -> Arc<ProcessosNaMaquina> {
        let mut todos = self.processos.lock().unwrap_or_else(PoisonError::into_inner);
        let novo = || Arc::new(ProcessosNaMaquina::novo(self.pasta(ambiente).join("programas")));
        Arc::clone(todos.entry(ambiente.clone()).or_insert_with(novo))
    }

    /// A pasta, que só o usuário abre: há dados de clientes no tráfego, mesmo inventados.
    fn criar_pasta(&self, ambiente: &Identificador) -> Result<PathBuf, String> {
        let pasta = self.pasta(ambiente);
        com_contexto(DirBuilder::new().recursive(true).mode(0o700).create(&pasta), &pasta)?;
        Ok(pasta)
    }

    /// O mesmo enquanto a pasta existir: reiniciar um programa não pode deixá-lo de fora.
    fn segredo(pasta: &Path) -> Result<String, String> {
        let caminho = pasta.join("segredo");
        match fs::read_to_string(&caminho) {
            Ok(segredo) if !segredo.is_empty() => return Ok(segredo),
            Err(erro) if erro.kind() != ErrorKind::NotFound => return Err(format!("{}: {erro}", caminho.display())),
            _ => {}
        }
        let segredo = com_contexto(sortear_segredo(), &caminho)?;
        com_contexto(escuta::abrir_reservado(&caminho).and_then(|mut a| a.write_all(segredo.as_bytes())), &caminho)?;
        Ok(segredo)
    }

    // ── A escuta ─────────────────────────────────────────────────────────────

    fn iniciar_escuta(&self, p: &Partida<'_>) -> Result<(), String> {
        // Antes de criar o processo: daqui, o erro chega a quem pediu.
        for ligacao in &p.ambiente.ligacoes {
            escuta::abrir_porta(p.escuta, ligacao.porta)?;
        }
        let repasses = Self::repasses(p)?;
        for repasse in &repasses {
            escuta::abrir_porta(Ipv4Addr::LOCALHOST, repasse.porta)?;
        }
        let ligacao = |l: &Ligacao| LigacaoEscrita {
            de: l.de.to_string(),
            para: l.para.to_string(),
            porta: l.porta,
            destino: match &l.destino {
                Destino::Servico { nome, porta } if p.lugar == Lugar::Isolado => {
                    Alcance::Container(p.container(nome, *porta))
                }
                Destino::Servico { porta, .. } | Destino::Porta(porta) => Alcance::Porta(*porta),
            },
        };
        let configuracao = Configuracao {
            endereco: p.escuta,
            repasses,
            ligacoes: p.ambiente.ligacoes.iter().map(ligacao).collect(),
            segredo: p.segredo.clone(),
            gravacao: self.gravacao(&p.ambiente.id),
            falha: p.pasta.join("falha"),
        };
        let caminho = p.pasta.join("escuta.json");
        let texto = serde_json::to_string_pretty(&configuracao).map_err(|e| e.to_string())?;
        _ = fs::remove_file(&caminho);
        com_contexto(escuta::abrir_reservado(&caminho).and_then(|mut a| a.write_all(texto.as_bytes())), &caminho)?;

        let em_texto = |p: &Path| p.to_str().map(str::to_owned).ok_or("caminho que não é UTF-8");
        let comando = vec![em_texto(&self.executavel)?, escuta::ARGUMENTO.into(), em_texto(&caminho)?];
        let projeto = programa(escuta_id()?, p.pasta.clone(), comando);
        let processos = self.processos(&p.ambiente.id);
        processos.iniciar(&projeto, None)?;

        let limite = Instant::now() + ESPERA_DA_ESCUTA;
        let atende = |l: &Ligacao| TcpStream::connect((p.escuta, l.porta)).is_ok();
        while !p.ambiente.ligacoes.iter().all(atende) {
            let caiu = !matches!(processos.ver(&projeto).processo, ProcessoVisto::Rodando { .. });
            if caiu || Instant::now() > limite {
                return Err("a escuta não subiu; veja o log dela no modo Logs".into());
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    /// As portas que o navegador abre, para os projetos que têm uma e rodam em container.
    fn repasses(p: &Partida<'_>) -> Result<Vec<Container>, String> {
        if p.lugar == Lugar::Maquina {
            return Ok(Vec::new());
        }
        let mut repasses = Vec::new();
        for servico in &p.ambiente.servicos {
            let porta = servico.porta(achar(p.projetos, servico)?);
            repasses.extend(porta.map(|porta| p.container(&servico.nome, porta)));
        }
        Ok(repasses)
    }

    // ── Cada programa ────────────────────────────────────────────────────────

    /// Os programas, na ordem em que sobem. Sem ligações, não há o que escutar, mas um
    /// container ainda pode precisar da porta do navegador.
    fn programas(ambiente: &Ambiente) -> Vec<Identificador> {
        escuta_id().into_iter().chain(ambiente.servicos.iter().map(|s| s.nome.clone())).collect()
    }

    fn processo(&self, ambiente: &Identificador, programa: &Identificador) -> Estado {
        let projeto = self::programa(programa.clone(), PathBuf::new(), Vec::new());
        match self.processos(ambiente).ver(&projeto).processo {
            ProcessoVisto::Rodando { .. } => Estado::Executando,
            ProcessoVisto::Encerrado { codigo: Some(codigo) } if codigo != 0 => Estado::Falhou { codigo },
            ProcessoVisto::Encerrado { .. } | ProcessoVisto::Parado => Estado::Parada,
        }
    }

    /// Os containers do ambiente, perguntando ao motor só de tempos em tempos.
    fn containers(&self, ambiente: &Identificador, validade: Duration) -> Result<Vec<Instancia>, ErroDoMotor> {
        let vistos = || self.vistos.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((quando, instancias)) = vistos().get(ambiente).filter(|(quando, _)| quando.elapsed() < validade) {
            log::trace!("containers de {ambiente} vistos há {:?}", quando.elapsed());
            return Ok(instancias.clone());
        }
        let todos = servicos::listar(&*self.motor)?;
        let nosso = todos.into_iter().find(|s| s.id == *ambiente && s.projeto.is_none());
        let instancias = nosso.map(|s| s.instancias).unwrap_or_default();
        vistos().insert(ambiente.clone(), (Instant::now(), instancias.clone()));
        Ok(instancias)
    }

    /// Como está cada programa, no lugar em que o ambiente roda.
    fn estados(&self, ambiente: &Ambiente, lugar: Lugar, validade: Duration) -> Vec<(Identificador, Estado)> {
        let containers = match lugar {
            Lugar::Maquina => Vec::new(),
            Lugar::Isolado => self.containers(&ambiente.id, validade).unwrap_or_else(|erro| {
                log::warn!("containers de {}: {erro}", ambiente.id);
                Vec::new()
            }),
        };
        let estado = |programa: &Identificador| match lugar {
            Lugar::Isolado if programa.como_str() != Ambiente::ESCUTA => {
                containers.iter().find(|i| i.nome == *programa).map_or(Estado::Parada, |i| i.estado)
            }
            _ => self.processo(&ambiente.id, programa),
        };
        Self::programas(ambiente).into_iter().map(|p| (p.clone(), estado(&p))).collect()
    }

    fn parar_um(&self, ambiente: &Ambiente, programa: &Identificador, lugar: Lugar) -> Result<(), String> {
        let feito = if lugar == Lugar::Isolado && programa.como_str() != Ambiente::ESCUTA {
            self.motor.parar(&sandbox(ambiente).referencia(programa)).map_err(|e| e.to_string())
        } else {
            self.processos(&ambiente.id).parar(&self::programa(programa.clone(), PathBuf::new(), Vec::new()))
        };
        feito.map_err(|e| format!("{programa}: {e}"))
    }

    fn iniciar_servico(&self, p: &Partida<'_>, servico: &Servico) -> Result<(), String> {
        let projeto = achar(p.projetos, servico)?;
        let dono = p.ambiente.servico(servico.dono_dos_dados()).unwrap_or(servico);
        let dados = p.pasta.join("dados").join(dono.nome.como_str());
        let valores = Valores { segredo: &p.segredo, dados: &dados, escuta: p.escuta };
        let mut adaptado = p.ambiente.adaptar(servico, projeto, p.lugar, valores)?;
        match p.lugar {
            Lugar::Maquina => {
                if matches!(self.soltos.ver(projeto).processo, ProcessoVisto::Rodando { .. }) {
                    return Err(format!("{} já roda fora do ambiente; pare-o antes, na aba do projeto", projeto.nome));
                }
                pastas::semear(&dados, &dono.arquivos)?;
                // O processo e o log são do serviço: um projeto pode ter mais de um.
                adaptado.id = servico.nome.clone();
                self.processos(&p.ambiente.id).iniciar(&adaptado, None).map(drop)
            }
            Lugar::Isolado => {
                let (sandbox, instancia) =
                    (sandbox(p.ambiente), Instancia::nova(servico.nome.clone(), projeto.id.clone()));
                // Refeito a cada início: a descrição, o projeto ou a imagem podem ter mudado.
                let refeito = self.motor.desfazer_instancia(&sandbox.referencia(&instancia.nome));
                refeito
                    .and_then(|()| self.motor.preparar_dados(&sandbox.referencia(&dono.nome), &dono.arquivos))
                    .and_then(|()| self.motor.criar_instancia(&adaptado, &sandbox, &instancia, &dono.nome))
                    .map_err(|e| format!("{}: {e}", servico.nome))
            }
        }
    }

    /// Deixa prontas as imagens e a rede, e diz em que endereço os containers acham a escuta.
    fn preparar_isolamento(
        &self,
        ambiente: &Ambiente,
        projetos: &[Projeto],
        progresso: &mut dyn FnMut(&str),
    ) -> Result<Ipv4Addr, ErroDoMotor> {
        self.motor.verificar()?;
        let mut prontas = Vec::new();
        for servico in &ambiente.servicos {
            let projeto = achar(projetos, servico).map_err(ErroDoMotor::Falha)?;
            if prontas.contains(&&projeto.id) {
                continue;
            }
            prontas.push(&projeto.id);
            progresso(&format!("Preparando a imagem de {}…", projeto.nome));
            self.motor.preparar_imagem(projeto, progresso)?;
        }
        match self.motor.listar()?.into_iter().find(|s| s.id == ambiente.id) {
            None => self.motor.criar_sandbox(&sandbox(ambiente))?,
            Some(SandboxObservado { projeto: Some(_), .. }) => {
                return Err(ErroDoMotor::Falha(format!(
                    "já existe um sandbox chamado {}; remova-o ou mude o id do ambiente",
                    ambiente.id
                )));
            }
            Some(_) => {}
        }
        self.motor.endereco_da_maquina(&ambiente.id)
    }

    fn esquecer_containers(&self, ambiente: &Identificador) {
        self.vistos.lock().unwrap_or_else(PoisonError::into_inner).remove(ambiente);
    }
}

impl Ambientes for AmbientesLocais {
    fn listar(&self) -> Vec<Result<Ambiente, ProjetoComDefeito>> {
        let mut arquivos = Vec::new();
        for pasta in &self.descricoes {
            let entradas = fs::read_dir(pasta).into_iter().flatten().flatten().map(|e| e.path());
            let mut daqui: Vec<_> = entradas.filter(|p| p.extension().is_some_and(|e| e == "toml")).collect();
            daqui.sort();
            arquivos.extend(daqui);
        }
        let mut vistos: Vec<Identificador> = Vec::new();
        let mut ler = |caminho: PathBuf| {
            let lido = fs::read_to_string(&caminho)
                .map_err(|e| e.to_string())
                .and_then(|t| interpretar(&t, pasta_de(&caminho)));
            let unico = lido.and_then(|ambiente| {
                if vistos.contains(&ambiente.id) {
                    return Err(format!("o id {} já é de outro ambiente", ambiente.id));
                }
                vistos.push(ambiente.id.clone());
                Ok(ambiente)
            });
            unico.map_err(|motivo| ProjetoComDefeito { caminho, motivo })
        };
        arquivos.into_iter().map(&mut ler).collect()
    }

    fn iniciar(
        &self,
        ambiente: &Ambiente,
        projetos: &[Projeto],
        lugar: Lugar,
        progresso: &mut dyn FnMut(&str),
    ) -> Result<(), String> {
        let anterior = self.lugar(&ambiente.id);
        let ja_roda = |(_, estado): &(Identificador, Estado)| *estado == Estado::Executando;
        if anterior != lugar && self.estados(ambiente, anterior, Duration::ZERO).iter().any(ja_roda) {
            return Err(format!("{} já roda em outro lugar ({}); pare-o antes", ambiente.nome, anterior.rotulo()));
        }
        let pasta = self.criar_pasta(&ambiente.id)?;
        let segredo = Self::segredo(&pasta)?;
        let escuta = match lugar {
            Lugar::Maquina => Ipv4Addr::LOCALHOST,
            Lugar::Isolado => {
                self.preparar_isolamento(ambiente, projetos, progresso).map_err(|erro| erro.to_string())?
            }
        };
        trocar_conteudo(&pasta.join("lugar"), lugar.nome())?;
        let partida = Partida { ambiente, projetos, lugar, pasta, segredo, escuta };
        let mut iniciados = Vec::new();
        let mut feito = Ok(());
        for (programa, estado) in self.estados(ambiente, lugar, Duration::ZERO) {
            if estado == Estado::Executando {
                continue;
            }
            progresso(&format!("Iniciando {programa}…"));
            feito = match ambiente.servico(&programa) {
                Some(servico) => self.iniciar_servico(&partida, servico),
                None => self.iniciar_escuta(&partida),
            };
            if let Err(erro) = &feito {
                log::warn!("{programa} não iniciou: {erro}");
                // Um processo pode ter nascido antes da falha; um container, o motor desfaz.
                if lugar == Lugar::Maquina || programa.como_str() == Ambiente::ESCUTA {
                    iniciados.push(programa);
                }
                break;
            }
            iniciados.push(programa);
        }
        let resultado = feito.map_err(|erro| {
            let sobras = iniciados.iter().rev().filter_map(|p| self.parar_um(ambiente, p, lugar).err());
            let sobras: String = sobras.map(|e| format!("\nAlém disso, ficou rodando: {e}")).collect();
            format!("{erro}{sobras}")
        });
        self.esquecer_containers(&ambiente.id);
        resultado
    }

    fn parar(&self, ambiente: &Ambiente, progresso: &mut dyn FnMut(&str)) -> Result<(), String> {
        let lugar = self.lugar(&ambiente.id);
        let mut erros = Vec::new();
        // A escuta por último, para ver também o que os programas dizem ao sair.
        for (programa, estado) in self.estados(ambiente, lugar, Duration::ZERO).iter().rev() {
            // Um container parado o motor pode nem ter mais; um processo caído ainda tem anotação.
            let container = lugar == Lugar::Isolado && programa.como_str() != Ambiente::ESCUTA;
            if container && *estado != Estado::Executando {
                continue;
            }
            progresso(&format!("Parando {programa}…"));
            erros.extend(self.parar_um(ambiente, programa, lugar).err());
        }
        self.esquecer_containers(&ambiente.id);
        if erros.is_empty() { Ok(()) } else { Err(erros.join("\n")) }
    }

    fn ver(&self, ambiente: &Ambiente) -> RegistroDoAmbiente {
        let pasta = self.pasta(&ambiente.id);
        let lugar = self.lugar(&ambiente.id);
        // Nunca isolado aqui: não há o que perguntar ao motor.
        let nunca = lugar == Lugar::Isolado && !pasta.join("lugar").exists();
        let escutando = escuta_id().is_ok_and(|e| self.processo(&ambiente.id, &e) == Estado::Executando);
        let validade = if escutando { ENTRE_PERGUNTAS } else { ENTRE_PERGUNTAS_PARADO };
        let programas = if nunca {
            Self::programas(ambiente).into_iter().map(|p| (p, Estado::Parada)).collect()
        } else {
            self.estados(ambiente, lugar, validade)
        };
        let falha = fs::read_to_string(pasta.join("falha")).ok();
        RegistroDoAmbiente { programas, lugar, falha: falha.and_then(|f| Falha::de_nome(f.trim())) }
    }

    fn provocar(&self, ambiente: &Identificador, falha: Option<Falha>) -> Result<(), String> {
        let caminho = self.criar_pasta(ambiente)?.join("falha");
        trocar_conteudo(&caminho, falha.map(Falha::nome).unwrap_or_default())
    }

    fn enviar(&self, ambiente: &Ambiente, requisicao: &Requisicao) -> Result<u64, String> {
        requisicao.conferir()?;
        let ligacao = ambiente.ligacao(&requisicao.de, requisicao.para.as_ref())?;
        if self.processo(&ambiente.id, &escuta_id()?) != Estado::Executando {
            return Err("a escuta está parada; inicie o ambiente antes".into());
        }
        let caminho = self.pasta(&ambiente.id).join("escuta.json");
        let texto = com_contexto(fs::read_to_string(&caminho), &caminho)?;
        // Uma escuta que ficou de pé durante uma atualização do gerenciador escreve de outro jeito.
        let configuracao = serde_json::from_str(&texto)
            .map_err(|e| format!("a escuta é de outra versão; pare e inicie o ambiente ({e})"))?;
        escuta::enviar(&configuracao, ligacao.porta, requisicao)
    }

    fn apagar(&self, ambiente: &Ambiente) -> Result<(), String> {
        let pasta = self.pasta(&ambiente.id);
        // Nunca isolado aqui: não há o que pedir ao motor.
        if !pasta.exists() {
            return Ok(());
        }
        self.parar(ambiente, &mut |_| {})?;
        if self.lugar(&ambiente.id) == Lugar::Isolado {
            self.motor.remover_sandbox(&ambiente.id).map_err(|e| e.to_string())?;
        }
        self.processos.lock().unwrap_or_else(PoisonError::into_inner).remove(&ambiente.id);
        self.esquecer_containers(&ambiente.id);
        match fs::remove_dir_all(&pasta) {
            Err(erro) if erro.kind() != ErrorKind::NotFound => Err(format!("{}: {erro}", pasta.display())),
            _ => Ok(()),
        }
    }

    fn apagar_trafego(&self, ambiente: &Identificador) -> Result<(), String> {
        let atual = self.gravacao(ambiente);
        for caminho in [atual.with_extension("anterior.jsonl"), atual] {
            match fs::remove_file(&caminho) {
                Err(erro) if erro.kind() != ErrorKind::NotFound => {
                    return Err(format!("{}: {erro}", caminho.display()));
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn acompanhar_trafego(
        &self,
        ambiente: &Identificador,
        seguir: bool,
        ao_receber: Box<dyn Fn(Troca) + Send + Sync>,
    ) -> Result<Acompanhamento, String> {
        let converter = move |linha: String| match escuta::ler_troca(&linha) {
            Ok(troca) => ao_receber(troca),
            Err(erro) => log::warn!("troca ilegível, ignorada: {erro}"),
        };
        Cauda::nova(self.gravacao(ambiente), MAIOR_TROCA, Box::new(converter)).acompanhar(seguir)
    }

    fn acompanhar_log(
        &self,
        ambiente: &Identificador,
        programa: &Identificador,
        seguir: bool,
        ao_receber: Box<dyn Fn(LinhaBruta) + Send + Sync>,
    ) -> Result<Acompanhamento, String> {
        if self.lugar(ambiente) == Lugar::Maquina || programa.como_str() == Ambiente::ESCUTA {
            return self.processos(ambiente).acompanhar_log(programa, seguir, ao_receber);
        }
        let alvo = RefInstancia { sandbox: ambiente.clone(), nome: programa.clone() };
        let existe = self.containers(ambiente, ENTRE_PERGUNTAS).map_err(|e| e.to_string())?;
        if !existe.iter().any(|i| i.nome == *programa) {
            // Ainda não rodou aqui: um log vazio, e não um erro.
            return Ok(Acompanhamento::novo(|| ()));
        }
        let (avisar, fim) = channel();
        let ao_encerrar = Box::new(move || _ = avisar.send(()));
        let acompanhamento = self.motor.acompanhar_logs(&alvo, None, seguir, ao_receber, ao_encerrar);
        let acompanhamento = acompanhamento.map_err(|e| e.to_string())?;
        if !seguir {
            _ = fim.recv();
        }
        Ok(acompanhamento)
    }
}

#[cfg(test)]
mod testes {
    use ppgs_aplicacao::motor_falso::MotorFalso;
    use ppgs_dominio::Conferencia;

    use super::*;

    const BOM: &str = "id = \"a\"\nnome = \"A\"\n[[servico]]\nprojeto = \"site\"\n\
                       ambiente = { URL = \"${escuta:servidor}\" }\n[[ligacao]]\nde = \"site\"\npara = \"servidor\"\nporta = 8787\n";

    #[test]
    fn um_destino_fora_desta_maquina_e_recusado_com_o_motivo() {
        let interpretar = |texto: &str| interpretar(texto, Path::new("/nenhuma"));
        assert_eq!(interpretar(&format!("{BOM}destino = 3000")).unwrap().ligacoes[0].destino, Destino::Porta(3000));
        for fora in ["https://api.exemplo.com", "https://api.exemplo.com:443", "api.exemplo.com:443"] {
            let erro = interpretar(&format!("{BOM}destino = \"{fora}\"")).unwrap_err();
            assert!(erro.contains("servidores de verdade"), "{erro}");
        }
    }

    #[test]
    fn um_projeto_roda_duas_vezes_e_os_dados_comecam_com_os_arquivos_da_pasta() {
        let pasta = tempfile::tempdir().unwrap();
        let dados = pasta.path().join("a/dados/site/Config");
        fs::create_dir_all(&dados).unwrap();
        fs::write(dados.join("loja.json"), "{}").unwrap();
        let outro = "[[servico]]\nprojeto = \"site\"\nnome = \"api\"\ndados_de = \"site\"\n\
                     comando = { isolado = [\"x\"], maquina = [\"y\"] }\n";
        let ambiente = interpretar(&format!("{BOM}destino = \"api:80\"\n{outro}"), pasta.path()).unwrap();
        let [site, api] = &ambiente.servicos[..] else { panic!("são dois") };
        assert_eq!(site.arquivos, [(PathBuf::from("Config/loja.json"), "{}".to_owned())]);
        assert_eq!((api.nome.como_str(), api.dono_dos_dados()), ("api", &site.nome));
        assert!(api.arquivos.is_empty() && api.projeto == site.projeto);
        assert_eq!(ambiente.ligacoes[0].destino, Destino::Servico { nome: api.nome.clone(), porta: 80 });
    }

    #[test]
    fn um_contrato_cita_outro_arquivo_mas_nao_sai_da_pasta() {
        let pasta = tempfile::tempdir().unwrap();
        let contratos = pasta.path().join("a/contratos");
        fs::create_dir_all(&contratos).unwrap();
        let gravar = |nome: &str, texto: &str| fs::write(contratos.join(nome), texto).unwrap();
        gravar("fila.json", r#"{ "type": "array", "items": { "$ref": "pedido.json" } }"#);
        gravar("pedido.json", r#"{ "type": "object", "required": ["codigo"] }"#);
        gravar("circulo.json", r#"{ "items": { "$ref": "circulo.json" } }"#);
        let ler = |arquivo: &str| {
            let contrato = format!("[[contrato]]\nrota = \"GET /fila\"\nresposta = {{ 200 = \"{arquivo}\" }}");
            interpretar(&format!("{BOM}destino = 3000\n{contrato}"), pasta.path())
        };
        let linha = |corpo: &str| {
            format!(
                r#"{{"numero":1,"duracao_ms":1,"de":"site","para":"servidor","metodo":"GET","caminho":"/fila","codigo":200,"pedido":{{"cabecalhos":[],"corpo":"","cortado":false}},"resposta":{{"cabecalhos":[],"corpo":"{corpo}","cortado":false}},"erro":null,"falha":null}}"#
            )
        };
        let ambiente = ler("fila.json").unwrap();
        assert_eq!(ambiente.conferir_troca(&escuta::ler_troca(&linha("[]")).unwrap()), Conferencia::Cumpre);
        let Conferencia::Quebra(quebras) = ambiente.conferir_troca(&escuta::ler_troca(&linha("[{}]")).unwrap()) else {
            panic!("faltou o código")
        };
        assert_eq!(quebras[0].to_string(), "resposta, [0].codigo: falta");
        for (ruim, motivo) in
            [("circulo.json", "em círculo"), ("../fila.json", "não é o nome"), ("falta.json", "falta")]
        {
            let erro = ler(ruim).unwrap_err();
            assert!(erro.contains(motivo), "{ruim}: {erro}");
        }
    }

    #[test]
    fn os_ambientes_deste_repositorio_tem_formato_valido() {
        let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ambientes");
        let soltos = Arc::new(ProcessosNaMaquina::novo(PathBuf::new()));
        let motor = Arc::new(MotorFalso::novo());
        let lidos = AmbientesLocais::novo(vec![pasta], PathBuf::new(), soltos, motor, PathBuf::new()).listar();
        assert!(!lidos.is_empty() && lidos.iter().all(Result::is_ok), "{lidos:?}");
    }
}
