//! A interface do gerenciador, em egui. O visual e as regras de interação vêm do
//! PdfCraft (ver ATRIBUICAO.md e docs/interface.md).
//!
//! Nenhum painel muda o estado: ele empilha uma [`app::Intencao`], que o
//! aplicativo realiza no fim do quadro.

pub mod app;
mod casca;
mod componentes;
mod fontes;
mod guarda;
mod icones;
mod sintaxe;
mod telas;
mod tema;

pub use app::{Dependencias, Gerenciador};

/// O identificador do aplicativo no Wayland e no X11.
pub const ID_DO_APLICATIVO: &str = "ppgs-local-manager";
