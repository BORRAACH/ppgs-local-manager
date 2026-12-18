//! As duas metades do fluxo: o que a sessão pede ao mundo e o que o mundo responde.

use std::path::PathBuf;
use std::time::Instant;

use ppgs_dominio::{
    AreaDeTrabalho, Consulta, Conteudo, Identificador, Instancia, OperacaoGit, PedidoDeSandbox, Projeto, RefInstancia,
    Repositorio, Sandbox,
};

use crate::logs::FonteDeLog;
use crate::portas::{
    ErroDeArquivo, ErroDoMotor, LinhaBruta, ProjetoComDefeito, RegistroLocal, SandboxObservado, Senha,
};
use crate::servicos_arquivos::Achados;
use crate::servicos_locais::ArquivosMudados;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IdTarefa(pub u64);

/// Trabalho que a sessão pede e o [`crate::Executor`] faz fora da interface.
#[derive(Clone, Debug, PartialEq)]
pub enum Efeito {
    VerificarMotor,
    CarregarProjetos,
    CriarSandbox {
        tarefa: IdTarefa,
        projeto: Box<Projeto>,
        pedido: PedidoDeSandbox,
    },
    CriarInstancia {
        tarefa: IdTarefa,
        projeto: Box<Projeto>,
        sandbox: Sandbox,
        instancia: Instancia,
    },
    Iniciar {
        tarefa: IdTarefa,
        alvos: Vec<RefInstancia>,
    },
    Parar {
        tarefa: IdTarefa,
        alvos: Vec<RefInstancia>,
    },
    Reiniciar {
        tarefa: IdTarefa,
        alvos: Vec<RefInstancia>,
    },
    RemoverSandbox {
        tarefa: IdTarefa,
        id: Identificador,
    },
    SeguirLogs {
        fonte: FonteDeLog,
        desde: Option<String>,
    },
    DeixarDeSeguir(FonteDeLog),
    /// Vigiar estes projetos, e só eles.
    VigiarLocais(Vec<Projeto>),
    /// Inicia e, com `destino`, leva a janela para lá.
    IniciarLocal {
        tarefa: IdTarefa,
        projeto: Box<Projeto>,
        destino: Option<AreaDeTrabalho>,
    },
    PararLocal {
        tarefa: IdTarefa,
        projeto: Box<Projeto>,
    },
    ReiniciarLocal {
        tarefa: IdTarefa,
        projeto: Box<Projeto>,
        motivo: String,
    },
    VerRepositorio(Box<Projeto>),
    VerDiferenca {
        projeto: Box<Projeto>,
        arquivo: ArquivoVisto,
    },
    OperarGit {
        tarefa: IdTarefa,
        projeto: Box<Projeto>,
        operacao: OperacaoGit,
    },
    /// Destranca a chave e retoma a operação que esperava por ela.
    DestrancarChave {
        tarefa: IdTarefa,
        projeto: Box<Projeto>,
        operacao: OperacaoGit,
        chave: PathBuf,
        senha: Senha,
    },
    ListarArquivos(Box<Projeto>),
    /// Lê cada um e conta como ele está no disco.
    LerArquivos {
        projeto: Box<Projeto>,
        caminhos: Vec<PathBuf>,
    },
    /// Grava se o arquivo ainda estiver como a base.
    GravarArquivo {
        projeto: Box<Projeto>,
        caminho: PathBuf,
        base: Option<Conteudo>,
        novo: Conteudo,
    },
    CriarArquivo {
        projeto: Box<Projeto>,
        caminho: PathBuf,
    },
    BuscarNoProjeto {
        projeto: Box<Projeto>,
        /// Qual busca é esta: só a resposta da última interessa.
        numero: u64,
        consulta: Consulta,
    },
}

/// Um arquivo cuja diferença se quer ver, e de que lado da fila.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArquivoVisto {
    pub caminho: PathBuf,
    pub da_fila: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Evento {
    MotorVerificado(Result<String, ErroDoMotor>),
    ProjetosCarregados(Vec<Result<Projeto, ProjetoComDefeito>>),
    /// O sandbox pedido ganhou identidade e começou a ser criado.
    SandboxReservado {
        tarefa: IdTarefa,
        sandbox: Sandbox,
    },
    Progresso {
        tarefa: IdTarefa,
        mensagem: String,
    },
    TarefaConcluida {
        tarefa: IdTarefa,
        resultado: Result<(), String>,
    },
    /// Uma operação de Git parou porque a chave SSH tem senha. A tarefa continua aberta.
    SenhaPedida {
        tarefa: IdTarefa,
        projeto: Box<Projeto>,
        operacao: OperacaoGit,
        chave: PathBuf,
        /// A senha que se acabou de tentar não era a dela.
        recusada: bool,
    },
    ChaveDestrancada {
        tarefa: IdTarefa,
    },
    /// O retrato completo do que existe no motor.
    Observado(Vec<SandboxObservado>),
    Log {
        fonte: FonteDeLog,
        linha: LinhaBruta,
    },
    LogEncerrado(FonteDeLog),
    /// Se o ambiente gráfico sabe dizer e mudar onde as janelas estão.
    JanelasVerificadas(bool),
    LocalVisto {
        projeto: Identificador,
        registro: RegistroLocal,
    },
    ArquivosMudaram {
        projeto: Identificador,
        mudanca: ArquivosMudados,
        quando: Instant,
    },
    RepositorioVisto {
        projeto: Identificador,
        visto: Result<Box<Repositorio>, String>,
    },
    DiferencaVista {
        projeto: Identificador,
        arquivo: ArquivoVisto,
        texto: Result<String, String>,
    },
    ArquivosListados {
        projeto: Identificador,
        arquivos: Result<Vec<PathBuf>, String>,
    },
    ArquivoLido {
        projeto: Identificador,
        caminho: PathBuf,
        lido: Result<Conteudo, ErroDeArquivo>,
    },
    ArquivoGravado {
        projeto: Identificador,
        caminho: PathBuf,
        resultado: Result<(), ErroDeArquivo>,
    },
    ArquivoCriado {
        projeto: Identificador,
        caminho: PathBuf,
        resultado: Result<(), ErroDeArquivo>,
    },
    BuscaConcluida {
        projeto: Identificador,
        numero: u64,
        achados: Result<Achados, String>,
    },
}
