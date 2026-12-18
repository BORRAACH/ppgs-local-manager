//! Chaves SSH com senha. O `ssh` que o Git chama não tem onde perguntar, então a chave
//! é destrancada antes, em um agente: o do usuário, se houver, ou um nosso, que termina
//! junto com o gerenciador.
//!
//! A senha só passa por um pipe. Nunca vai para o disco, para os argumentos nem para o
//! ambiente de um processo, que outros programas do usuário poderiam ler.

use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ppgs_aplicacao::Senha;

/// O `ssh-add` pergunta a um programa e lê a resposta da saída dele. Este repassa a
/// entrada, que é herdada e onde a senha está.
const REPASSAR_ENTRADA: &str = "#!/bin/sh\nexec cat\n";
const ESPERA_PELO_AGENTE: Duration = Duration::from_secs(3);

/// Um agente nosso. O `ssh-agent` vive enquanto viver o comando que ele acompanha, e um
/// `cat` vive enquanto a entrada dele estiver aberta: se o gerenciador fechar ou cair,
/// os dois terminam.
struct Agente {
    acompanhado: Child,
    soquete: PathBuf,
}

impl Drop for Agente {
    fn drop(&mut self) {
        // `wait` fecha a entrada antes de esperar.
        if let Err(erro) = self.acompanhado.wait() {
            log::warn!("o agente SSH não terminou: {erro}");
        }
    }
}

pub(crate) struct Chaveiro {
    pasta: PathBuf,
    agente: Mutex<Option<Agente>>,
}

impl Chaveiro {
    pub fn novo(pasta: PathBuf) -> Self {
        Self { pasta, agente: Mutex::default() }
    }

    fn trancar(&self) -> MutexGuard<'_, Option<Agente>> {
        self.agente.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Onde o nosso agente atende, se ele existir.
    pub fn soquete(&self) -> Option<PathBuf> {
        self.trancar().as_ref().map(|a| a.soquete.clone())
    }

    /// `false` quando a senha não é a da chave.
    pub fn destrancar(&self, chave: &Path, senha: &Senha) -> Result<bool, String> {
        let mut agente = self.trancar();
        if agente.as_mut().is_some_and(|a| !matches!(a.acompanhado.try_wait(), Ok(None))) {
            *agente = None;
        }
        self.preparar_pasta().map_err(|erro| format!("{}: {erro}", self.pasta.display()))?;
        if agente.is_none() && !ha_agente_do_usuario() {
            *agente = Some(self.abrir_agente()?);
        }
        let mut comando = Command::new("ssh-add");
        comando.arg("--").arg(chave);
        comando.env("SSH_ASKPASS", self.repassador()).env("SSH_ASKPASS_REQUIRE", "force");
        if let Some(agente) = agente.as_ref() {
            comando.env("SSH_AUTH_SOCK", &agente.soquete);
        }
        let saida = rodar(comando, format!("{}\n", senha.revelar()).as_bytes())?;
        if saida.status.success() {
            return Ok(true);
        }
        // Com a senha errada ele pergunta de novo, não recebe nada e desiste calado.
        let erro = String::from_utf8_lossy(&saida.stderr);
        if erro.trim().is_empty() { Ok(false) } else { Err(format!("ssh-add: {}", erro.trim())) }
    }

    fn repassador(&self) -> PathBuf {
        self.pasta.join("repassar-entrada.sh")
    }

    fn preparar_pasta(&self) -> std::io::Result<()> {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.pasta)?;
        let programa = self.repassador();
        if fs::read_to_string(&programa).is_ok_and(|atual| atual == REPASSAR_ENTRADA) {
            return Ok(());
        }
        let mut arquivo = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o700).open(programa)?;
        arquivo.write_all(REPASSAR_ENTRADA.as_bytes())
    }

    fn abrir_agente(&self) -> Result<Agente, String> {
        let soquete = self.pasta.join(format!("agente-{}.sock", std::process::id()));
        // De um processo antigo com o mesmo número; o normal é não existir.
        let _ = fs::remove_file(&soquete);
        let mut comando = Command::new("ssh-agent");
        comando.arg("-a").arg(&soquete).arg("cat");
        let acompanhado = comando
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|erro| format!("ssh-agent: {erro}"))?;
        let agente = Agente { acompanhado, soquete };
        let limite = Instant::now() + ESPERA_PELO_AGENTE;
        while !agente.soquete.exists() {
            if Instant::now() >= limite {
                return Err("o ssh-agent não respondeu".into());
            }
            thread::sleep(Duration::from_millis(10));
        }
        Ok(agente)
    }
}

fn rodar(mut comando: Command, entrada: &[u8]) -> Result<Output, String> {
    let nome = comando.get_program().display().to_string();
    let explicar = |erro: std::io::Error| format!("{nome}: {erro}");
    comando.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut filho = comando.spawn().map_err(explicar)?;
    if let Some(mut stdin) = filho.stdin.take() {
        // Quem terminou antes de ler já diz o porquê na saída.
        let _ = stdin.write_all(entrada);
    }
    filho.wait_with_output().map_err(explicar)
}

/// Se o `SSH_AUTH_SOCK` leva a um agente vivo: o `ssh-add -l` sai com 2 quando não.
fn ha_agente_do_usuario() -> bool {
    let mut comando = Command::new("ssh-add");
    comando.arg("-l");
    std::env::var_os("SSH_AUTH_SOCK").is_some()
        && rodar(comando, b"").is_ok_and(|s| matches!(s.status.code(), Some(0 | 1)))
}

/// Se um arquivo de chave só abre com senha.
pub(crate) fn tem_senha(chave: &Path) -> bool {
    let mut comando = Command::new("ssh-keygen");
    comando.args(["-y", "-P", "", "-f"].map(OsStr::new)).arg(chave);
    rodar(comando, b"").is_ok_and(|s| !s.status.success() && String::from_utf8_lossy(&s.stderr).contains("passphrase"))
}

/// As chaves em arquivo que o servidor disse aceitar, pelo que o `ssh -v` conta:
/// `debug1: Server accepts key: <arquivo> <tipo> SHA256:<impressão>[ agent]`.
pub(crate) fn aceitas(conversa: &str) -> impl Iterator<Item = PathBuf> {
    conversa.lines().filter_map(|linha| {
        let chave = linha.trim_end().strip_prefix("debug1: Server accepts key: ")?;
        // A que veio de um agente já está destrancada.
        if chave.ends_with(" agent") {
            return None;
        }
        let (arquivo, _tipo) = chave.rsplit_once(" SHA256:")?.0.rsplit_once(' ')?;
        Some(PathBuf::from(arquivo))
    })
}
