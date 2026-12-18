//! Os adaptadores das portas de `ppgs-aplicacao`: Docker, processos na máquina,
//! Hyprland, Git, manifestos e preferências em TOML, e as pastas XDG.

pub mod config;
pub mod docker;
pub mod git;
pub mod hyprland;
pub mod local;
pub mod manifesto;
pub mod pastas;
mod ssh;
mod texto;

pub use config::PreferenciasEmToml;
pub use docker::Docker;
pub use git::GitPelaLinhaDeComando;
pub use hyprland::Hyprland;
pub use local::ProcessosNaMaquina;
pub use manifesto::ProjetosEmPastas;
pub use pastas::Pastas;
