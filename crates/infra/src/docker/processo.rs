//! Roda o executável do Docker: uma vez, com progresso, ou continuamente.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use ppgs_aplicacao::{Acompanhamento, ErroDoMotor, Fluxo};

/// Uma linha sem fim não pode encher a memória.
const MAIOR_LINHA: u64 = 64 * 1024;

pub struct Programa {
    pub executavel: PathBuf,
    /// Argumentos antes dos do Docker.
    pub iniciais: Vec<OsString>,
}

impl Programa {
    fn comando(&self, args: &[String]) -> Command {
        let mut comando = Command::new(&self.executavel);
        comando.args(&self.iniciais).args(args).stdin(Stdio::null());
        comando
    }

    pub fn rodar(&self, args: &[String]) -> Result<String, ErroDoMotor> {
        let saida = self.comando(args).output().map_err(|e| sem_programa(&e))?;
        if saida.status.success() {
            Ok(String::from_utf8_lossy(&saida.stdout).into_owned())
        } else {
            Err(explicar(&String::from_utf8_lossy(&saida.stderr)))
        }
    }

    /// `docker build`, contando cada passo. Num erro, devolve o fim da saída.
    pub fn construir(&self, args: &[String], progresso: &mut dyn FnMut(&str)) -> Result<(), ErroDoMotor> {
        const FIM: usize = 15;
        let mut comando = self.comando(args);
        comando.env("BUILDKIT_PROGRESS", "plain").stdout(Stdio::null()).stderr(Stdio::piped());
        let mut filho = comando.spawn().map_err(|e| sem_programa(&e))?;
        let mut ultimas = VecDeque::new();
        if let Some(saida) = filho.stderr.take() {
            ler_linhas(saida, |linha| {
                if let Some(passo) = passo_do_build(linha) {
                    progresso(&format!("Construindo a imagem: {passo}"));
                }
                ultimas.push_back(linha.to_owned());
                if ultimas.len() > FIM {
                    ultimas.pop_front();
                }
            });
        }
        let fim = filho.wait().map_err(|e| ErroDoMotor::Falha(e.to_string()))?;
        if fim.success() { Ok(()) } else { Err(explicar(&Vec::from(ultimas).join("\n"))) }
    }

    /// Entrega cada linha até o processo acabar ou o acompanhamento ser descartado.
    pub fn acompanhar(
        &self,
        args: &[String],
        ao_receber: impl Fn(Fluxo, &str) + Send + Sync + 'static,
        ao_encerrar: Box<dyn FnOnce() + Send>,
    ) -> Result<Acompanhamento, ErroDoMotor> {
        let mut filho =
            self.comando(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| sem_programa(&e))?;
        let (saida, erros) = (filho.stdout.take(), filho.stderr.take());
        let filho = Arc::new(Mutex::new(filho));
        let guardado = Arc::clone(&filho);
        thread::spawn(move || {
            thread::scope(|escopo| {
                if let Some(erros) = erros {
                    escopo.spawn(|| ler_linhas(erros, |linha| ao_receber(Fluxo::Erro, linha)));
                }
                if let Some(saida) = saida {
                    ler_linhas(saida, |linha| ao_receber(Fluxo::Saida, linha));
                }
            });
            // As saídas fecharam: o processo acabou ou foi morto. Recolhê-lo evita um zumbi.
            com_filho(&guardado, Child::wait);
            ao_encerrar();
        });
        Ok(Acompanhamento::novo(move || com_filho(&filho, Child::kill)))
    }
}

fn com_filho<T>(filho: &Mutex<Child>, acao: impl FnOnce(&mut Child) -> io::Result<T>) {
    if let Err(erro) = acao(&mut filho.lock().unwrap_or_else(PoisonError::into_inner)) {
        log::debug!("processo do Docker: {erro}");
    }
}

fn ler_linhas(entrada: impl Read, mut ao_ler: impl FnMut(&str)) {
    let mut entrada = BufReader::new(entrada);
    let mut linha = Vec::new();
    loop {
        linha.clear();
        match entrada.by_ref().take(MAIOR_LINHA).read_until(b'\n', &mut linha) {
            Ok(0) | Err(_) => return,
            Ok(_) => ao_ler(String::from_utf8_lossy(&linha).trim_end_matches(['\n', '\r'])),
        }
    }
}

/// O comando de um passo do BuildKit: `#7 [3/6] RUN apt-get…` vira `[3/6] RUN apt-get…`.
fn passo_do_build(linha: &str) -> Option<&str> {
    let (_, passo) = linha.strip_prefix('#')?.split_once(' ')?;
    passo.starts_with('[').then_some(passo)
}

fn sem_programa(erro: &io::Error) -> ErroDoMotor {
    ErroDoMotor::Indisponivel(match erro.kind() {
        ErrorKind::NotFound => "O Docker não está instalado. No Arch: sudo pacman -S docker docker-buildx".to_owned(),
        _ => format!("Não foi possível executar o Docker: {erro}"),
    })
}

/// Troca os erros mais comuns pelo que fazer a respeito.
fn explicar(erro: &str) -> ErroDoMotor {
    let minusculo = erro.to_lowercase();
    if minusculo.contains("permission denied") && minusculo.contains("docker") && minusculo.contains("sock") {
        ErroDoMotor::Indisponivel(
            "Sem permissão para usar o Docker. Rode: sudo usermod -aG docker $USER, e entre de novo na sessão".into(),
        )
    } else if minusculo.contains("cannot connect to the docker daemon")
        || minusculo.contains("failed to connect to the docker api")
    {
        ErroDoMotor::Indisponivel("O Docker não está rodando. Rode: sudo systemctl enable --now docker.socket".into())
    } else if erro.trim().is_empty() {
        ErroDoMotor::Falha("o Docker falhou sem dizer por quê".into())
    } else {
        ErroDoMotor::Falha(erro.trim().to_owned())
    }
}
