//! Onde o gerenciador guarda as coisas, segundo a especificação XDG.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

const NOME: &str = "ppgs-local-manager";

#[derive(Clone, Debug)]
pub struct Pastas {
    pub config: PathBuf,
    pub dados: PathBuf,
    /// O que só vale enquanto o gerenciador está aberto.
    pub execucao: PathBuf,
}

impl Pastas {
    /// `None` quando nem as variáveis XDG nem `HOME` dizem onde é a casa do usuário.
    pub fn do_usuario() -> Option<Self> {
        let variavel = |nome: &str| std::env::var_os(nome).map(PathBuf::from).filter(|p| p.is_absolute());
        let casa = variavel("HOME");
        let pasta = |xdg: &str, padrao: &str| variavel(xdg).or_else(|| Some(casa.as_ref()?.join(padrao)));
        let dados = pasta("XDG_DATA_HOME", ".local/share")?.join(NOME);
        Some(Self {
            config: pasta("XDG_CONFIG_HOME", ".config")?.join(NOME),
            execucao: variavel("XDG_RUNTIME_DIR").map_or_else(|| dados.join("execucao"), |p| p.join(NOME)),
            dados,
        })
    }

    pub fn sandboxes(&self) -> PathBuf {
        self.dados.join("sandboxes")
    }

    /// Uma pasta por projeto que roda na máquina: o processo, a janela e o log.
    pub fn locais(&self) -> PathBuf {
        self.dados.join("locais")
    }

    /// Onde procurar projetos: a pasta do usuário e a deste repositório. A variável
    /// `PPGS_GERENCIADOR_PROJETOS` substitui as duas.
    pub fn projetos(&self) -> Vec<PathBuf> {
        if let Some(pasta) = std::env::var_os("PPGS_GERENCIADOR_PROJETOS") {
            return vec![pasta.into()];
        }
        let repositorio = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../projetos"));
        let mut pastas = vec![self.config.join("projetos")];
        pastas.extend(repositorio.canonicalize());
        pastas
    }
}

/// Abre uma pasta no gerenciador de arquivos do sistema.
pub fn abrir(pasta: &Path) -> Result<(), String> {
    let mut filho = Command::new("xdg-open")
        .arg(pasta)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|erro| format!("Não foi possível abrir {}: {erro}", pasta.display()))?;
    // Alguém precisa esperar por ele, ou sobra um processo zumbi.
    thread::spawn(move || filho.wait());
    Ok(())
}
