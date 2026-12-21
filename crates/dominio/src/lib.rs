//! O vocabulário do gerenciador: projeto, sandbox e instância. Tipos puros, sem
//! E/S e sem interface; nada aqui sabe o que é Docker ou egui.

mod ambiente;
mod cenario;
mod contrato;
mod git;
mod identificador;
mod instancia;
mod local;
mod projeto;
mod sandbox;
mod texto;
mod trafego;

pub use ambiente::{Ambiente, Comandos, Destino, Ligacao, Lugar, Servico, Valores};
pub use cenario::{Acao, Cenario, Espera, Guardados, Palco, Passo};
pub use contrato::{Conferencia, Contrato, Esquema, Lado, Quebra};
pub use git::{ArquivoAlterado, Branch, Commit, Guardado, Mudanca, OperacaoGit, Repositorio};
pub use identificador::{Identificador, IdentificadorInvalido};
pub use instancia::{Estado, Instancia, RefInstancia, Sinal, TransicaoInvalida};
pub use local::{AreaDeTrabalho, OndeAbrir};
pub use projeto::{AntesDoCommit, Execucao, ExecucaoLocal, Imagem, Limites, Observacao, Projeto};
pub use sandbox::{MAX_INSTANCIAS, PedidoDeSandbox, PedidoInvalido, Rede, Sandbox};
pub use texto::{Consulta, Conteudo, impede_caminho};
pub use trafego::{ESCONDIDO, Falha, Mensagem, Requisicao, Resposta, Troca, mascarar};
