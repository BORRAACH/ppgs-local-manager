//! As portas: o que a aplicação precisa do mundo, dito nos termos dela. O Docker
//! é um adaptador (`ppgs-infra`); o [`crate::motor_falso`] é outro.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use ppgs_dominio::{
    Ambiente, AreaDeTrabalho, Cenario, Conteudo, Estado, Falha, Identificador, Instancia, Lugar, OndeAbrir,
    OperacaoGit, Projeto, Rede, RefInstancia, Repositorio, Requisicao, Sandbox, Sinal, Troca,
};

use crate::logs::Fluxo;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ErroDoMotor {
    /// O motor não está instalado, não está rodando ou recusou o acesso. O texto diz o que fazer.
    #[error("{0}")]
    Indisponivel(String),
    /// Um pedido foi feito e o motor o recusou.
    #[error("{0}")]
    Falha(String),
}

/// O que o motor diz de uma instância agora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstadoObservado {
    /// Existe, mas nunca foi iniciada.
    Criado,
    Rodando,
    Encerrado {
        codigo: i32,
    },
}

impl EstadoObservado {
    /// O mesmo, para quem só vê agora, sem saber o que aconteceu antes.
    pub fn estado(self) -> Estado {
        let sinal = match self {
            Self::Rodando => Sinal::Rodando,
            Self::Criado => Sinal::Encerrou { codigo: 0 },
            Self::Encerrado { codigo } => Sinal::Encerrou { codigo },
        };
        Estado::Criando.transitar(sinal).unwrap_or(Estado::Criando)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstanciaObservada {
    pub nome: Identificador,
    pub projeto: Identificador,
    pub estado: EstadoObservado,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SandboxObservado {
    pub id: Identificador,
    /// `None` no sandbox de um ambiente.
    pub projeto: Option<Identificador>,
    pub rede: Rede,
    pub instancias: Vec<InstanciaObservada>,
}

/// Uma linha como o motor a entrega.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaBruta {
    /// Data e hora em RFC 3339 com largura fixa, comparável como texto.
    pub quando: Option<String>,
    pub fluxo: Fluxo,
    pub texto: String,
}

/// O que um comando escreveu e como terminou.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saida {
    pub codigo: i32,
    pub texto: String,
}

/// Algo que o motor continua fazendo até este valor ser descartado.
pub struct Acompanhamento(Option<Box<dyn FnOnce() + Send>>);

impl Acompanhamento {
    pub fn novo(cancelar: impl FnOnce() + Send + 'static) -> Self {
        Self(Some(Box::new(cancelar)))
    }
}

impl Drop for Acompanhamento {
    fn drop(&mut self) {
        if let Some(cancelar) = self.0.take() {
            cancelar();
        }
    }
}

/// Cria, observa e remove ambientes isolados. As chamadas bloqueiam; quem tem
/// interface as faz pelo [`crate::Executor`].
pub trait MotorDeSandbox: Send + Sync {
    /// O nome e a versão do motor, ou por que ele não serve.
    fn verificar(&self) -> Result<String, ErroDoMotor>;

    /// Garante a imagem do projeto, construindo-a se for preciso.
    fn preparar_imagem(&self, projeto: &Projeto, progresso: &mut dyn FnMut(&str)) -> Result<(), ErroDoMotor>;

    /// Reserva um identificador que nenhum sandbox usa, nem deixou dados para trás.
    fn reservar(&self, projeto: &Projeto) -> Result<Identificador, ErroDoMotor>;

    /// Cria o ambiente, ainda sem instâncias.
    fn criar_sandbox(&self, sandbox: &Sandbox) -> Result<(), ErroDoMotor>;

    /// Põe na pasta de dados de uma instância os arquivos que ainda não estão lá: o caminho
    /// dentro dela e o conteúdo.
    fn preparar_dados(&self, alvo: &RefInstancia, arquivos: &[(PathBuf, String)]) -> Result<(), ErroDoMotor>;

    /// Cria uma instância e a põe para rodar com os dados de `dono`: em geral ela mesma, ou
    /// outra do mesmo sandbox com quem ela divide a pasta.
    fn criar_instancia(
        &self,
        projeto: &Projeto,
        sandbox: &Sandbox,
        instancia: &Instancia,
        dono: &Identificador,
    ) -> Result<(), ErroDoMotor>;

    /// Desfaz uma instância, se ela existir, sem tocar nos dados dela.
    fn desfazer_instancia(&self, alvo: &RefInstancia) -> Result<(), ErroDoMotor>;

    /// Em que endereço as instâncias de um sandbox alcançam esta máquina.
    fn endereco_da_maquina(&self, sandbox: &Identificador) -> Result<Ipv4Addr, ErroDoMotor>;

    /// Em que endereço esta máquina alcança uma instância. Pode mudar quando ela reinicia.
    fn endereco(&self, alvo: &RefInstancia) -> Result<Ipv4Addr, ErroDoMotor>;

    fn iniciar(&self, alvo: &RefInstancia) -> Result<(), ErroDoMotor>;

    fn parar(&self, alvo: &RefInstancia) -> Result<(), ErroDoMotor>;

    /// Roda um comando dentro de uma instância que está rodando. Passar do limite é erro.
    fn executar(&self, alvo: &RefInstancia, comando: &[String], limite: Duration) -> Result<Saida, ErroDoMotor>;

    /// Remove o sandbox, as instâncias e os dados delas.
    fn remover_sandbox(&self, id: &Identificador) -> Result<(), ErroDoMotor>;

    /// Os sandboxes que este gerenciador criou, e só eles.
    fn listar(&self) -> Result<Vec<SandboxObservado>, ErroDoMotor>;

    /// Entrega o log de uma instância, a partir de `desde`: com `seguir`, até ela parar;
    /// sem, só o que já existe.
    fn acompanhar_logs(
        &self,
        alvo: &RefInstancia,
        desde: Option<&str>,
        seguir: bool,
        ao_receber: Box<dyn Fn(LinhaBruta) + Send + Sync>,
        ao_encerrar: Box<dyn FnOnce() + Send>,
    ) -> Result<Acompanhamento, ErroDoMotor>;

    /// Chama `ao_mudar` sempre que algum sandbox mudar.
    fn observar(
        &self,
        ao_mudar: Box<dyn Fn() + Send + Sync>,
        ao_encerrar: Box<dyn FnOnce() + Send>,
    ) -> Result<Acompanhamento, ErroDoMotor>;

    /// Onde ficam os dados de uma instância na máquina, se o motor os guarda em pasta.
    fn pasta_de_dados(&self, alvo: &RefInstancia) -> Option<PathBuf>;
}

/// O que se sabe de um programa rodando direto na máquina.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProcessoVisto {
    #[default]
    Parado,
    Rodando {
        pid: u32,
    },
    /// Terminou. O código só é conhecido por quem iniciou o processo.
    Encerrado {
        codigo: Option<i32>,
    },
}

/// O que fica anotado de um projeto, mesmo com o gerenciador fechado.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegistroLocal {
    pub processo: ProcessoVisto,
    /// Segundos desde 1970.
    pub iniciado_em: Option<u64>,
    /// A última área de trabalho em que a janela foi vista.
    pub area: Option<AreaDeTrabalho>,
}

/// Os arquivos observados de um projeto, com data e tamanho.
pub type Varredura = BTreeMap<PathBuf, (SystemTime, u64)>;

/// Roda projetos direto na máquina. Só enxerga e só encerra o que ele mesmo
/// iniciou, nesta ou em outra execução do gerenciador.
pub trait ProcessosLocais: Send + Sync {
    /// Inicia e devolve o PID. Com `continuacao`, o log continua o anterior, com
    /// esse texto no meio; sem, começa um log novo.
    fn iniciar(&self, projeto: &Projeto, continuacao: Option<&str>) -> Result<u32, String>;

    /// Pede para encerrar, espera e, se preciso, força. Não ter o que parar não é erro.
    fn parar(&self, projeto: &Projeto) -> Result<(), String>;

    fn ver(&self, projeto: &Projeto) -> RegistroLocal;

    fn lembrar_area(&self, projeto: &Projeto, area: &AreaDeTrabalho) -> Result<(), String>;

    fn varrer(&self, projeto: &Projeto) -> Varredura;

    /// Entrega o log desde o último início: com `seguir`, até ser descartado; sem,
    /// só o que já existe, antes de retornar.
    fn acompanhar_log(
        &self,
        projeto: &Identificador,
        seguir: bool,
        ao_receber: Box<dyn Fn(LinhaBruta) + Send + Sync>,
    ) -> Result<Acompanhamento, String>;
}

/// Uma janela aberta na tela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Janela {
    pub id: String,
    pub area: AreaDeTrabalho,
    /// Em pixels quadrados: a maior é a principal.
    pub tamanho: u64,
}

/// O ambiente gráfico, no que sabe dizer e mudar sobre janelas.
pub trait Janelas: Send + Sync {
    /// Se dá para saber onde uma janela está e levá-la a outro lugar.
    fn disponivel(&self) -> bool;

    fn do_processo(&self, pid: u32) -> Result<Vec<Janela>, String>;

    /// Leva uma janela a uma área, sem tirar o usuário de onde ele está.
    fn levar(&self, janela: &Janela, area: &AreaDeTrabalho) -> Result<(), String>;
}

/// Uma senha digitada pelo usuário. Não aparece em logs nem em mensagens de depuração.
#[derive(Clone, PartialEq, Eq)]
pub struct Senha(String);

impl Senha {
    pub fn nova(texto: String) -> Self {
        Self(texto)
    }

    /// O texto, para entregar a quem vai conferi-lo.
    pub fn revelar(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Senha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Senha(…)")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ErroDoGit {
    /// O remoto aceita esta chave SSH, mas ela tem senha e ninguém a destrancou.
    #[error("A chave SSH {} tem senha. Rode ssh-add no terminal e tente de novo", .0.display())]
    ChaveTrancada(PathBuf),
    #[error("{0}")]
    Outro(String),
}

impl From<String> for ErroDoGit {
    fn from(erro: String) -> Self {
        Self::Outro(erro)
    }
}

/// O controle de versão dos projetos.
pub trait Repositorios: Send + Sync {
    fn ver(&self, projeto: &Projeto) -> Result<Repositorio, String>;

    /// A diferença de um arquivo: a da fila contra o último commit, ou a que ainda
    /// está fora da fila.
    fn diferenca(&self, projeto: &Projeto, caminho: &Path, da_fila: bool) -> Result<String, String>;

    fn operar(
        &self,
        projeto: &Projeto,
        operacao: &OperacaoGit,
        progresso: &mut dyn FnMut(&str),
    ) -> Result<(), ErroDoGit>;

    /// Destranca uma chave SSH para as próximas operações. `false` quando a senha não é
    /// a dela.
    fn destrancar(&self, chave: &Path, senha: &Senha) -> Result<bool, String>;
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ErroDeArquivo {
    #[error("O arquivo mudou por fora desde que foi aberto")]
    MudouPorFora,
    #[error("O arquivo não existe")]
    NaoExiste,
    #[error("Não é um arquivo de texto em UTF-8")]
    NaoEhTexto,
    #[error("O arquivo é grande demais para editar aqui (mais de {0} KB)")]
    GrandeDemais(u64),
    #[error("{0}")]
    Outro(String),
}

/// Os arquivos de um projeto. Os caminhos são relativos à raiz, e nenhum sai dela, nem
/// por um link.
pub trait ArquivosDoProjeto: Send + Sync {
    /// Os arquivos que fazem parte do projeto, em ordem: sem o que o Git ignora.
    fn listar(&self, projeto: &Projeto) -> Result<Vec<PathBuf>, String>;

    fn ler(&self, projeto: &Projeto, caminho: &Path) -> Result<Conteudo, ErroDeArquivo>;

    /// Troca o conteúdo de uma vez: quem lê no meio vê o de antes ou o novo.
    fn gravar(&self, projeto: &Projeto, caminho: &Path, conteudo: &Conteudo) -> Result<(), ErroDeArquivo>;

    /// Cria um arquivo vazio, e as pastas que faltarem. Nunca toca em um que já existe.
    fn criar(&self, projeto: &Projeto, caminho: &Path) -> Result<(), ErroDeArquivo>;
}

/// Em que pé está uma atualização do gerenciador.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Avanco {
    /// De 0 a 1.
    pub fracao: f32,
    pub etapa: String,
}

/// Quem troca o gerenciador por uma versão mais nova dele mesmo.
pub trait Atualizador: Send + Sync {
    /// A versão mais recente, se não for a que está aberta. O erro diz por que esta cópia
    /// não tem como se atualizar.
    fn procurar(&self) -> Result<Option<String>, String>;

    /// Prepara a versão mais recente e a põe no lugar desta, que continua rodando. Se
    /// falhar ou `desistiu` passar a dizer que sim, a instalada fica como estava.
    fn instalar(&self, avanco: &mut dyn FnMut(Avanco), desistiu: &dyn Fn() -> bool) -> Result<(), String>;
}

/// O que se sabe dos programas de um ambiente.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegistroDoAmbiente {
    /// Cada serviço e a escuta, na ordem em que sobem.
    pub programas: Vec<(Identificador, Estado)>,
    /// Onde rodam, ou rodaram da última vez.
    pub lugar: Lugar,
    /// A falha que se está provocando.
    pub falha: Option<Falha>,
}

impl RegistroDoAmbiente {
    pub fn roda(&self, programa: &Identificador) -> bool {
        self.programas.iter().any(|(id, e)| id == programa && *e == Estado::Executando)
    }

    pub fn escuta_roda(&self) -> bool {
        self.programas.iter().any(|(id, e)| id.como_str() == Ambiente::ESCUTA && *e == Estado::Executando)
    }

    pub fn algo_roda(&self) -> bool {
        self.programas.iter().any(|(_, e)| *e == Estado::Executando)
    }

    /// Rodando só com tudo de pé. Uma queda vale mais que o resto: é ela que pede atenção.
    pub fn estado(&self) -> Estado {
        let queda = self.programas.iter().map(|(_, e)| *e).find(|e| matches!(e, Estado::Falhou { .. }));
        let todos = self.programas.iter().all(|(_, e)| *e == Estado::Executando);
        match queda {
            Some(falhou) => falhou,
            None if todos && !self.programas.is_empty() => Estado::Executando,
            None => Estado::Parada,
        }
    }
}

/// Os ambientes descritos e os programas deles, sempre com dados próprios.
pub trait Ambientes: Send + Sync {
    fn listar(&self) -> Vec<Result<Ambiente, ProjetoComDefeito>>;

    /// Inicia o que estiver parado: a escuta primeiro, depois os serviços. Uma falha no meio
    /// encerra o que esta chamada iniciou. Trocar de lugar exige parar antes.
    fn iniciar(
        &self,
        ambiente: &Ambiente,
        projetos: &[Projeto],
        lugar: Lugar,
        progresso: &mut dyn FnMut(&str),
    ) -> Result<(), String>;

    /// Encerra tudo. A gravação e os dados ficam.
    fn parar(&self, ambiente: &Ambiente, progresso: &mut dyn FnMut(&str)) -> Result<(), String>;

    fn ver(&self, ambiente: &Ambiente) -> RegistroDoAmbiente;

    /// Vale a partir da próxima requisição.
    fn provocar(&self, ambiente: &Identificador, falha: Option<Falha>) -> Result<(), String>;

    /// Faz uma requisição por uma das ligações, como se fosse o programa. Ela passa pela
    /// escuta como as outras, com a marca devolvida: a resposta se vê no tráfego.
    fn enviar(&self, ambiente: &Ambiente, requisicao: &Requisicao) -> Result<u64, String>;

    /// Encerra tudo e apaga o ambiente: containers, dados e gravação. Não existir não é erro.
    fn apagar(&self, ambiente: &Ambiente) -> Result<(), String>;

    /// Apaga o tráfego gravado. Os dados dos programas ficam.
    fn apagar_trafego(&self, ambiente: &Identificador) -> Result<(), String>;

    /// Entrega o tráfego gravado: com `seguir`, até ser descartado; sem, só o que já
    /// existe, antes de retornar.
    fn acompanhar_trafego(
        &self,
        ambiente: &Identificador,
        seguir: bool,
        ao_receber: Box<dyn Fn(Troca) + Send + Sync>,
    ) -> Result<Acompanhamento, String>;

    /// O mesmo, para o log de um serviço ou da escuta.
    fn acompanhar_log(
        &self,
        ambiente: &Identificador,
        programa: &Identificador,
        seguir: bool,
        ao_receber: Box<dyn Fn(LinhaBruta) + Send + Sync>,
    ) -> Result<Acompanhamento, String>;
}

/// Os cenários de teste descritos.
pub trait RepositorioDeCenarios: Send + Sync {
    fn listar(&self) -> Vec<Result<Cenario, ProjetoComDefeito>>;

    /// Grava um cenário novo e diz onde. Nunca por cima de outro.
    fn criar(&self, cenario: &Cenario) -> Result<PathBuf, String>;
}

/// Os adaptadores que a aplicação usa, escolhidos na raiz de composição.
#[derive(Clone)]
pub struct Portas {
    pub motor: Arc<dyn MotorDeSandbox>,
    pub projetos: Arc<dyn RepositorioDeProjetos>,
    pub processos: Arc<dyn ProcessosLocais>,
    pub janelas: Arc<dyn Janelas>,
    pub repositorios: Arc<dyn Repositorios>,
    pub arquivos: Arc<dyn ArquivosDoProjeto>,
    pub atualizador: Arc<dyn Atualizador>,
    pub ambientes: Arc<dyn Ambientes>,
    pub cenarios: Arc<dyn RepositorioDeCenarios>,
}

/// Um `projeto.toml`, ou a descrição de um ambiente ou cenário, que não pôde ser lido, e por quê.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjetoComDefeito {
    pub caminho: PathBuf,
    pub motivo: String,
}

pub trait RepositorioDeProjetos: Send + Sync {
    fn listar(&self) -> Vec<Result<Projeto, ProjetoComDefeito>>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tema {
    /// Segue o sistema.
    #[default]
    Sistema,
    Claro,
    Escuro,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferencias {
    pub tema: Tema,
    pub locais: BTreeMap<Identificador, PreferenciasLocais>,
}

/// Como um projeto roda direto na máquina.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreferenciasLocais {
    pub ao_iniciar: OndeAbrir,
    pub reinicio_automatico: bool,
}

impl Default for PreferenciasLocais {
    fn default() -> Self {
        Self { ao_iniciar: OndeAbrir::Perguntar, reinicio_automatico: true }
    }
}

impl Preferencias {
    pub fn local(&self, projeto: &Identificador) -> PreferenciasLocais {
        self.locais.get(projeto).copied().unwrap_or_default()
    }
}

pub trait RepositorioDePreferencias: Send + Sync {
    fn ler(&self) -> Preferencias;
    fn gravar(&self, preferencias: &Preferencias) -> Result<(), String>;
}
