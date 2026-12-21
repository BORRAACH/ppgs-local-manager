//! Os adaptadores das portas de `ppgs-aplicacao`: Docker, processos na máquina,
//! Hyprland, Git, arquivos, a atualização do gerenciador, as pastas XDG e o que se descreve em
//! TOML: projetos, ambientes, cenários e preferências.

pub mod ambientes;
pub mod arquivos;
pub mod atualizacao;
mod cauda;
pub mod cenarios;
pub mod config;
pub mod docker;
pub mod escuta;
pub mod git;
mod http;
pub mod hyprland;
pub mod local;
pub mod manifesto;
pub mod pastas;
mod repasse;
mod ssh;
mod texto;

pub use ambientes::AmbientesLocais;
pub use arquivos::ArquivosNaPasta;
pub use atualizacao::AtualizacaoPeloCodigo;
pub use cenarios::CenariosEmPastas;
pub use config::PreferenciasEmToml;
pub use docker::Docker;
pub use git::GitPelaLinhaDeComando;
pub use hyprland::Hyprland;
pub use local::ProcessosNaMaquina;
pub use manifesto::ProjetosEmPastas;
pub use pastas::Pastas;
