//! A camada que a GUI e a CLI compartilham: o registro de comandos, a sessão
//! (todo o estado), as portas que os adaptadores implementam e o executor que
//! roda os efeitos em segundo plano.
//!
//! O fluxo é sempre o mesmo:
//!
//! ```text
//! comando → Sessao::executar → Efeito → Executor (thread) → Evento → Sessao::aplicar
//! ```

pub mod catalogo;
pub mod cenarios;
pub mod comandos;
pub mod eventos;
pub mod executor;
pub mod falsos;
pub mod logs;
pub mod motor_falso;
pub mod portas;
pub mod servicos;
pub mod servicos_arquivos;
pub mod servicos_git;
pub mod servicos_locais;
pub mod sessao;
pub mod trafego;

pub use cenarios::{Andamento, Relatorio, Situacao};
pub use comandos::{Atalho, COMANDOS, Disponibilidade, EspecComando, Grupo, IdComando};
pub use eventos::{ArquivoVisto, Efeito, Evento, IdTarefa};
pub use executor::Executor;
pub use logs::{BufferDeLog, Fluxo, FonteDeLog, LinhaDeLog, Nivel};
pub use portas::{
    Acompanhamento, Ambientes, ArquivosDoProjeto, Atualizador, Avanco, ErroDeArquivo, ErroDoGit, ErroDoMotor,
    EstadoObservado, InstanciaObservada, Janela, Janelas, LinhaBruta, MotorDeSandbox, Portas, Preferencias,
    PreferenciasLocais, ProcessoVisto, ProcessosLocais, ProjetoComDefeito, RegistroDoAmbiente, RegistroLocal,
    RepositorioDeCenarios, RepositorioDePreferencias, RepositorioDeProjetos, Repositorios, Saida, SandboxObservado,
    Senha, Tema, Varredura,
};
pub use sessao::{
    Aba, Atualizacao, Aviso, BuscaNoProjeto, Diferenca, Documento, EstadoDoAmbiente, EstadoDoDocumento, EstadoDoEditor,
    EstadoDoGit, Local, Ocupa, PedidoDeSenha, Rodando, Sessao, SituacaoDoMotor, Tarefa, TextoAberto, Tom,
};
pub use trafego::{EnvioSeguido, Trafego};
