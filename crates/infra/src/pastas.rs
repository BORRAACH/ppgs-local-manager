//! Onde o gerenciador guarda as coisas, segundo a especificação XDG.

use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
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

    /// Uma pasta por ambiente: os programas, os dados deles e o tráfego gravado.
    pub fn ambientes(&self) -> PathBuf {
        self.dados.join("ambientes")
    }

    /// Onde procurar descrições de ambientes: como os projetos, na pasta do usuário e neste
    /// repositório. A variável `PPGS_GERENCIADOR_AMBIENTES` substitui as duas.
    pub fn descricoes_de_ambientes(&self) -> Vec<PathBuf> {
        if let Some(pasta) = std::env::var_os("PPGS_GERENCIADOR_AMBIENTES") {
            return vec![pasta.into()];
        }
        let mut pastas = vec![self.config.join("ambientes")];
        pastas.extend(repositorio().join("ambientes").canonicalize());
        pastas
    }

    /// Onde procurar projetos: a pasta do usuário e a deste repositório. A variável
    /// `PPGS_GERENCIADOR_PROJETOS` substitui as duas.
    pub fn projetos(&self) -> Vec<PathBuf> {
        if let Some(pasta) = std::env::var_os("PPGS_GERENCIADOR_PROJETOS") {
            return vec![pasta.into()];
        }
        let mut pastas = vec![self.config.join("projetos")];
        pastas.extend(repositorio().join("projetos").canonicalize());
        pastas
    }
}

/// A pasta do código de que este programa foi compilado.
pub fn repositorio() -> PathBuf {
    let escrita = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    escrita.canonicalize().unwrap_or_else(|_| escrita.to_path_buf())
}

/// Cria uma pasta de dados com estes arquivos dentro. O que já está lá fica como está: pode
/// ter sido mudado pelo próprio programa.
pub fn semear(pasta: &Path, arquivos: &[(PathBuf, String)]) -> Result<(), String> {
    let em = |caminho: &Path, erro: std::io::Error| format!("{}: {erro}", caminho.display());
    fs::create_dir_all(pasta).map_err(|e| em(pasta, e))?;
    let raiz = pasta.canonicalize().map_err(|e| em(pasta, e))?;
    for (nome, conteudo) in arquivos {
        let caminho = raiz.join(nome);
        let dentro = caminho.parent().unwrap_or(&raiz);
        fs::create_dir_all(dentro).map_err(|e| em(dentro, e))?;
        // O programa manda nesta pasta: um atalho dele não pode nos fazer gravar em outra.
        if !dentro.canonicalize().is_ok_and(|real| real.starts_with(&raiz)) {
            return Err(format!("{} leva para fora da pasta de dados", dentro.display()));
        }
        match OpenOptions::new().write(true).create_new(true).open(&caminho) {
            Ok(mut arquivo) => arquivo.write_all(conteudo.as_bytes()).map_err(|e| em(&caminho, e))?,
            Err(erro) if erro.kind() == ErrorKind::AlreadyExists => {}
            Err(erro) => return Err(em(&caminho, erro)),
        }
    }
    Ok(())
}

/// Onde fica o gerenciador instalado, para o usuário e para o menu do sistema.
pub fn instalado() -> Option<PathBuf> {
    std::env::home_dir().map(|casa| casa.join(".local/bin/gerenciador"))
}

/// Abre uma pasta, um arquivo ou um endereço no programa que o sistema usa para ele.
pub fn abrir(alvo: &OsStr) -> Result<(), String> {
    let mut filho = Command::new("xdg-open")
        .arg(alvo)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|erro| format!("Não foi possível abrir {}: {erro}", alvo.display()))?;
    // Alguém precisa esperar por ele, ou sobra um processo zumbi.
    thread::spawn(move || filho.wait());
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn os_dados_comecam_com_os_arquivos_e_o_que_ja_mudou_nao_se_perde() {
        let temporaria = tempfile::tempdir().unwrap();
        let pasta = temporaria.path().join("dados");
        let arquivos = [(PathBuf::from("Config/a.json"), "1".to_owned())];
        semear(&pasta, &arquivos).unwrap();
        fs::write(pasta.join("Config/a.json"), "2").unwrap();
        semear(&pasta, &arquivos).unwrap();
        assert_eq!(fs::read_to_string(pasta.join("Config/a.json")).unwrap(), "2");

        let fora = temporaria.path().join("fora");
        fs::create_dir(&fora).unwrap();
        std::os::unix::fs::symlink(&fora, pasta.join("atalho")).unwrap();
        assert!(semear(&pasta, &[("atalho/b.json".into(), String::new())]).unwrap_err().contains("para fora"));
        assert_eq!(fs::read_dir(&fora).unwrap().count(), 0);
    }
}
