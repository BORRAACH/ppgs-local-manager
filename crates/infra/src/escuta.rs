//! A escuta: um processo próprio que fica entre os programas de um ambiente, repassa cada
//! requisição e anota o que viu. É o executável do gerenciador chamado de outro jeito, para
//! o tráfego continuar passando com o gerenciador fechado.

use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Write};
use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use ppgs_aplicacao::MotorDeSandbox;
use ppgs_dominio::{
    Falha, Identificador, Mensagem, RefInstancia, Requisicao, Resposta as RespostaVista, Troca, mascarar,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::Docker;
use crate::http::{self, Cabecalhos, Pedido, Resposta, cabecalho, em_json, liberar_navegador};
use crate::repasse::{self, Caminho};

/// O primeiro argumento que faz o executável virar a escuta, seguido do arquivo com a
/// [`Configuracao`].
pub const ARGUMENTO: &str = "__escuta";

/// O cabeçalho com que o gerenciador marca as requisições que ele mesmo faz.
const MARCA: &str = "x-ppgs-avulsa";

const ESPERA: Duration = Duration::from_secs(30);
/// Mais do que o site (8 s) e o PPGS System (10 s) esperam.
const DEMORA: Duration = Duration::from_secs(12);
/// O quanto de um corpo se grava; o resto passa, mas não fica.
const MAIOR_CORPO_GRAVADO: usize = 64 * 1024;
const MAIOR_GRAVACAO: u64 = 20 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
pub struct Configuracao {
    /// Onde atender as ligações: esta máquina, ou a ponte da rede dos containers.
    pub endereco: Ipv4Addr,
    /// Portas desta máquina que levam a um container, para o navegador.
    pub repasses: Vec<Container>,
    pub ligacoes: Vec<LigacaoEscrita>,
    pub segredo: String,
    /// Uma [`Troca`] por linha.
    pub gravacao: PathBuf,
    /// O nome da falha a provocar; lido a cada requisição.
    pub falha: PathBuf,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LigacaoEscrita {
    pub de: String,
    pub para: String,
    pub porta: u16,
    pub destino: DestinoEscrito,
}

/// Quem atende uma ligação.
#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DestinoEscrito {
    Porta(u16),
    Container(Container),
}

/// Uma porta de um container.
#[derive(Debug, Serialize, Deserialize)]
pub struct Container {
    pub porta: u16,
    pub sandbox: String,
    pub instancia: String,
}

type Procura = Box<dyn Fn() -> Result<Ipv4Addr, String> + Send + Sync>;

impl Container {
    /// Em que endereço ele está agora. Muda quando o container é refeito.
    fn procura(self) -> Result<Procura, String> {
        let id = |texto: String| Identificador::novo(texto).map_err(|e| e.to_string());
        let alvo = RefInstancia { sandbox: id(self.sandbox)?, nome: id(self.instancia)? };
        // Só o endereço interessa aqui, e ele não depende da pasta dos dados.
        let motor = Docker::novo(PathBuf::new());
        Ok(Box::new(move || motor.endereco(&alvo).map_err(|e| e.to_string())))
    }
}

#[derive(Serialize, Deserialize)]
struct TrocaEscrita {
    numero: u64,
    duracao_ms: u64,
    de: String,
    para: String,
    metodo: String,
    caminho: String,
    pedido: MensagemEscrita,
    codigo: Option<u16>,
    resposta: Option<MensagemEscrita>,
    erro: Option<String>,
    falha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    avulsa: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct MensagemEscrita {
    cabecalhos: Vec<(String, String)>,
    corpo: String,
    cortado: bool,
}

impl From<Mensagem> for MensagemEscrita {
    fn from(Mensagem { cabecalhos, corpo, cortado }: Mensagem) -> Self {
        Self { cabecalhos, corpo, cortado }
    }
}

impl From<MensagemEscrita> for Mensagem {
    fn from(MensagemEscrita { cabecalhos, corpo, cortado }: MensagemEscrita) -> Self {
        Self { cabecalhos, corpo, cortado }
    }
}

fn escrever_troca(troca: Troca) -> Result<String, String> {
    let (codigo, resposta, erro) = match troca.resposta {
        Ok(r) => (Some(r.codigo), Some(r.mensagem.into()), None),
        Err(erro) => (None, None, Some(erro)),
    };
    let escrita = TrocaEscrita {
        numero: troca.numero,
        duracao_ms: troca.duracao_ms,
        de: troca.de.to_string(),
        para: troca.para.to_string(),
        metodo: troca.metodo,
        caminho: troca.caminho,
        pedido: troca.pedido.into(),
        codigo,
        resposta,
        erro,
        falha: troca.falha.map(|f| f.nome().to_owned()),
        avulsa: troca.avulsa,
    };
    serde_json::to_string(&escrita).map_err(|e| e.to_string())
}

pub fn ler_troca(linha: &str) -> Result<Troca, String> {
    let t: TrocaEscrita = serde_json::from_str(linha).map_err(|e| e.to_string())?;
    let id = |texto: String| Identificador::novo(texto).map_err(|e| e.to_string());
    let resposta = match (t.codigo, t.resposta) {
        (Some(codigo), Some(mensagem)) => Ok(RespostaVista { codigo, mensagem: mensagem.into() }),
        _ => Err(t.erro.unwrap_or_default()),
    };
    Ok(Troca {
        numero: t.numero,
        duracao_ms: t.duracao_ms,
        de: id(t.de)?,
        para: id(t.para)?,
        metodo: t.metodo,
        caminho: t.caminho,
        pedido: t.pedido.into(),
        resposta,
        falha: t.falha.as_deref().and_then(Falha::de_nome),
        avulsa: t.avulsa,
    })
}

fn para_gravar(cabecalhos: &Cabecalhos, corpo: &[u8]) -> Mensagem {
    let cortado = corpo.len() > MAIOR_CORPO_GRAVADO;
    let guardado = corpo.get(..MAIOR_CORPO_GRAVADO).unwrap_or(corpo);
    Mensagem { cabecalhos: mascarar(cabecalhos), corpo: String::from_utf8_lossy(guardado).into_owned(), cortado }
}

/// Grava num arquivo que só o usuário lê: há nome, telefone e endereço nas requisições.
pub fn abrir_reservado(caminho: &Path) -> std::io::Result<File> {
    OpenOptions::new().create(true).append(true).mode(0o600).open(caminho)
}

/// Se este processo foi chamado para ser a escuta. Nesse caso só volta se algo der errado.
pub fn se_for_a_escuta() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_none_or(|a| a != ARGUMENTO) {
        return;
    }
    let lida = args.next().ok_or_else(|| "falta o arquivo de configuração".to_owned()).and_then(|caminho| {
        let texto = fs::read_to_string(&caminho).map_err(|e| format!("{}: {e}", caminho.display()))?;
        serde_json::from_str(&texto).map_err(|e| format!("{}: {e}", caminho.display()))
    });
    if let Err(erro) = lida.and_then(atender_para_sempre) {
        eprintln!("erro: {erro}");
    }
    std::process::exit(1);
}

fn atender_para_sempre(mut configuracao: Configuracao) -> Result<(), String> {
    let endereco = configuracao.endereco;
    let mut repasses = Vec::new();
    for repasse in std::mem::take(&mut configuracao.repasses) {
        let (porta, numero) = (abrir_porta(Ipv4Addr::LOCALHOST, repasse.porta)?, repasse.porta);
        println!("navegador → {}: http://localhost:{numero}", repasse.instancia);
        repasses.push((porta, numero, repasse.procura()?));
    }
    let (ligacoes, escuta) = Escuta::nova(configuracao)?;
    let mut portas = Vec::new();
    for ligacao in ligacoes {
        let porta = abrir_porta(endereco, ligacao.porta)?;
        println!("{} → {}: http://{endereco}:{}", ligacao.de, ligacao.para, ligacao.porta);
        portas.push((ligacao, porta));
    }
    for (porta, numero, achar) in repasses {
        thread::spawn(move || repasse::atender(&porta, numero, achar));
    }
    let atendentes: Vec<_> = portas
        .into_iter()
        .map(|(ligacao, porta)| {
            let escuta = Arc::clone(&escuta);
            thread::spawn(move || escuta.receber(&Arc::new(ligacao), &porta))
        })
        .collect();
    atendentes.into_iter().for_each(|a| drop(a.join()));
    Err("a escuta parou de atender".into())
}

/// Faz uma requisição a uma escuta que está de pé e devolve a marca dela. Uma conexão
/// fechada sem resposta não é erro: pode ser a falha que se provocou, e a gravação conta.
pub fn enviar(configuracao: &Configuracao, porta: u16, requisicao: &Requisicao) -> Result<u64, String> {
    let marca = numerar(&AtomicU64::new(0));
    let senha = format!("${{{}}}", Requisicao::SEGREDO);
    let cabecalho = |(nome, valor): &(String, String)| (nome.clone(), valor.replace(&senha, &configuracao.segredo));
    let mut cabecalhos: Vec<_> = requisicao.cabecalhos.iter().map(cabecalho).collect();
    cabecalhos.push((MARCA.to_owned(), marca.to_string()));
    let pedido = Pedido {
        metodo: requisicao.metodo.clone(),
        caminho: requisicao.caminho.clone(),
        cabecalhos,
        corpo: requisicao.corpo.clone().into_bytes(),
    };
    let sem_escuta = |erro| format!("a escuta não atendeu em {}:{porta}: {erro}", configuracao.endereco);
    let conexao = TcpStream::connect((configuracao.endereco, porta)).map_err(sem_escuta)?;
    // Mais que a escuta espera pelo destino, somada à demora que se pode provocar.
    conexao.set_read_timeout(Some(ESPERA + DEMORA * 2)).map_err(sem_escuta)?;
    http::repassar(&mut &conexao, &pedido, porta)?;
    if let Err(erro) = http::ler_resposta(&mut BufReader::new(&conexao), &pedido.metodo) {
        log::debug!("requisição avulsa sem resposta: {erro}");
    }
    Ok(marca)
}

pub fn abrir_porta(endereco: Ipv4Addr, porta: u16) -> Result<TcpListener, String> {
    TcpListener::bind((endereco, porta)).map_err(|e| match e.kind() {
        std::io::ErrorKind::AddrInUse => format!("a porta {porta} já está em uso por outro programa"),
        _ => format!("a porta {porta} não pôde ser aberta: {e}"),
    })
}

struct Ligacao {
    de: Identificador,
    para: Identificador,
    porta: u16,
    destino: Alcance,
}

enum Alcance {
    Porta(u16),
    Container(Caminho<Procura>),
}

impl Alcance {
    fn porta(&self) -> u16 {
        match self {
            Self::Porta(porta) => *porta,
            Self::Container(caminho) => caminho.destino,
        }
    }

    fn ligar(&self) -> Result<TcpStream, String> {
        match self {
            // Só esta máquina, em IPv4 ou IPv6: o Vite, por exemplo, atende só em um deles.
            Self::Porta(porta) => {
                let enderecos: [SocketAddr; 2] =
                    [(Ipv4Addr::LOCALHOST, *porta).into(), (Ipv6Addr::LOCALHOST, *porta).into()];
                TcpStream::connect(&enderecos[..]).map_err(|e| format!("porta {porta}: {e}"))
            }
            Self::Container(caminho) => caminho.ligar(),
        }
    }
}

struct Escuta {
    gravacao: Mutex<PathBuf>,
    falha: PathBuf,
    ultimo: AtomicU64,
}

/// Agora, em microssegundos, e sempre maior que o último.
fn numerar(ultimo: &AtomicU64) -> u64 {
    let agora = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let agora = u64::try_from(agora.as_micros()).unwrap_or(u64::MAX);
    let novo = |antes: u64| agora.max(antes.saturating_add(1));
    let antes = ultimo.try_update(Ordering::AcqRel, Ordering::Acquire, |a| Some(novo(a)));
    novo(antes.unwrap_or_default())
}

impl Escuta {
    fn nova(c: Configuracao) -> Result<(Vec<Ligacao>, Arc<Self>), String> {
        let id = |texto: String| Identificador::novo(texto).map_err(|e| e.to_string());
        let converter = |LigacaoEscrita { de, para, porta, destino }| {
            let destino = match destino {
                DestinoEscrito::Porta(porta) => Alcance::Porta(porta),
                DestinoEscrito::Container(container) => {
                    Alcance::Container(Caminho::novo(container.porta, container.procura()?))
                }
            };
            Ok::<_, String>(Ligacao { de: id(de)?, para: id(para)?, porta, destino })
        };
        let ligacoes = c.ligacoes.into_iter().map(converter).collect::<Result<_, _>>()?;
        let escuta = Self { gravacao: Mutex::new(c.gravacao), falha: c.falha, ultimo: AtomicU64::new(0) };
        Ok((ligacoes, Arc::new(escuta)))
    }

    fn receber(self: &Arc<Self>, ligacao: &Arc<Ligacao>, porta: &TcpListener) {
        for conexao in porta.incoming() {
            let Ok(conexao) = conexao else {
                // Sem descritores de arquivo, por exemplo: insistir já só gastaria CPU.
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            let (escuta, ligacao) = (Arc::clone(self), Arc::clone(ligacao));
            thread::spawn(move || escuta.atender(&ligacao, &conexao));
        }
    }

    fn falha_pedida(&self) -> Option<Falha> {
        Falha::de_nome(fs::read_to_string(&self.falha).ok()?.trim())
    }

    fn atender(&self, ligacao: &Ligacao, conexao: &TcpStream) {
        let sem_prazo = conexao.set_read_timeout(Some(ESPERA)).and(conexao.set_write_timeout(Some(ESPERA)));
        if let Err(erro) = sem_prazo {
            eprintln!("conexão sem prazo: {erro}");
        }
        let (comeco, numero) = (Instant::now(), numerar(&self.ultimo));
        let mut saida = conexao;
        let mut pedido = match http::ler_pedido(&mut BufReader::new(conexao)) {
            Ok(Some(pedido)) => pedido,
            Ok(None) => return,
            Err(erro) => {
                eprintln!("{} → {}: {erro}", ligacao.de, ligacao.para);
                _ = http::responder(&mut saida, &em_json(400, &json!({ "erro": erro })));
                return;
            }
        };
        // Só a escuta precisa da marca: o destino recebe a requisição como o programa a faria.
        let avulsa = cabecalho(&pedido.cabecalhos, MARCA).and_then(|m| m.parse().ok());
        pedido.cabecalhos.retain(|(nome, _)| !nome.eq_ignore_ascii_case(MARCA));
        // O navegador pergunta antes se pode (`OPTIONS`); falhar ali esconderia o que se quer ver.
        let falha = self.falha_pedida().filter(|_| pedido.metodo != "OPTIONS");
        let resposta = match falha {
            Some(Falha::ForaDoAr) => Err("falha provocada: a conexão foi fechada sem resposta".to_owned()),
            Some(Falha::Erro500) => {
                let erro = em_json(500, &json!({ "erro": "falha provocada pelo gerenciador" }));
                Ok(liberar_navegador(erro, &pedido))
            }
            _ => encaminhar(&pedido, ligacao),
        };
        if falha == Some(Falha::Demora) {
            thread::sleep(DEMORA);
        }
        // Grava antes de responder: quem recebe a resposta já encontra a troca gravada.
        self.gravar(Troca {
            numero,
            duracao_ms: u64::try_from(comeco.elapsed().as_millis()).unwrap_or(u64::MAX),
            de: ligacao.de.clone(),
            para: ligacao.para.clone(),
            metodo: pedido.metodo.clone(),
            caminho: pedido.caminho.clone(),
            pedido: para_gravar(&pedido.cabecalhos, &pedido.corpo),
            resposta: resposta
                .as_ref()
                .map_err(Clone::clone)
                .map(|r| RespostaVista { codigo: r.codigo, mensagem: para_gravar(&r.cabecalhos, &r.corpo) }),
            falha,
            avulsa,
        });
        if matches!(falha, Some(Falha::ForaDoAr | Falha::RespostaPerdida)) {
            _ = conexao.shutdown(Shutdown::Both);
            return;
        }
        let entregar = resposta.unwrap_or_else(|erro| {
            liberar_navegador(
                em_json(502, &json!({ "erro": format!("a escuta não alcançou o destino: {erro}") })),
                &pedido,
            )
        });
        // Quem perguntou pode já ter desistido de esperar: não há a quem contar.
        _ = http::responder(&mut saida, &entregar);
    }

    fn gravar(&self, troca: Troca) {
        let gravacao = self.gravacao.lock().unwrap_or_else(PoisonError::into_inner);
        let gravado = escrever_troca(troca).and_then(|linha| {
            if fs::metadata(&*gravacao).is_ok_and(|m| m.len() > MAIOR_GRAVACAO) {
                fs::rename(&*gravacao, gravacao.with_extension("anterior.jsonl")).map_err(|e| e.to_string())?;
            }
            // Aberto a cada vez: apagar a gravação é só apagar o arquivo.
            abrir_reservado(&gravacao)
                .and_then(|mut a| a.write_all(format!("{linha}\n").as_bytes()))
                .map_err(|e| e.to_string())
        });
        if let Err(erro) = gravado {
            eprintln!("troca não gravada: {erro}");
        }
    }
}

fn encaminhar(pedido: &Pedido, ligacao: &Ligacao) -> Result<Resposta, String> {
    let conexao = ligacao.destino.ligar()?;
    conexao.set_read_timeout(Some(ESPERA)).map_err(|e| e.to_string())?;
    http::repassar(&mut &conexao, pedido, ligacao.destino.porta())?;
    http::ler_resposta(&mut BufReader::new(&conexao), &pedido.metodo)
}
