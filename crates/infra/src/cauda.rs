//! Acompanhar um arquivo de linhas que cresce: o log de um programa, o tráfego gravado.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use ppgs_aplicacao::Acompanhamento;

/// Quanto do fim de um arquivo antigo mostrar ao abrir.
const FIM: u64 = 1024 * 1024;
const INTERVALO: Duration = Duration::from_millis(200);

/// Lê um arquivo que cresce e que pode ser trocado por outro.
pub struct Cauda {
    caminho: PathBuf,
    aberto: Option<(u64, File)>,
    /// O começo de uma linha que ainda não terminou.
    resto: Vec<u8>,
    /// Descarta até a próxima quebra: a leitura começou no meio de uma linha.
    no_meio: bool,
    primeira_vez: bool,
    maior_linha: usize,
    ao_receber: Box<dyn Fn(String) + Send + Sync>,
}

impl Cauda {
    pub fn nova(caminho: PathBuf, maior_linha: usize, ao_receber: Box<dyn Fn(String) + Send + Sync>) -> Self {
        Self { caminho, aberto: None, resto: Vec::new(), no_meio: false, primeira_vez: true, maior_linha, ao_receber }
    }

    /// Com `seguir`, entrega em segundo plano até ser descartado; sem, só o que já existe,
    /// antes de retornar.
    pub fn acompanhar(mut self, seguir: bool) -> Result<Acompanhamento, String> {
        if !seguir {
            self.avancar();
            self.soltar_resto();
            return Ok(Acompanhamento::novo(|| ()));
        }
        let cancelado = Arc::new(AtomicBool::new(false));
        let parar = Arc::clone(&cancelado);
        let seguir = move || {
            while !parar.load(Ordering::Acquire) {
                self.avancar();
                thread::sleep(INTERVALO);
            }
        };
        thread::Builder::new().name("cauda".into()).spawn(seguir).map_err(|e| e.to_string())?;
        Ok(Acompanhamento::novo(move || cancelado.store(true, Ordering::Release)))
    }

    /// Entrega o que chegou desde a última vez.
    fn avancar(&mut self) {
        let atual = fs::metadata(&self.caminho).ok().map(|m| m.ino());
        if let Some((numero, _)) = &self.aberto
            && atual != Some(*numero)
        {
            // Outro início: termina de ler o antigo antes de passar ao novo.
            self.ler_tudo();
            self.soltar_resto();
            self.aberto = None;
        }
        if self.aberto.is_none() && atual.is_some() {
            self.abrir();
        }
        self.ler_tudo();
    }

    fn abrir(&mut self) {
        let Ok(mut arquivo) = File::open(&self.caminho) else { return };
        let Ok(dados) = arquivo.metadata() else { return };
        if std::mem::take(&mut self.primeira_vez) && dados.len() > FIM {
            self.no_meio = arquivo.seek(SeekFrom::Start(dados.len() - FIM)).is_ok();
        }
        self.aberto = Some((dados.ino(), arquivo));
    }

    fn ler_tudo(&mut self) {
        let mut pedaco = vec![0; 32 * 1024];
        loop {
            let Some((_, arquivo)) = &mut self.aberto else { return };
            let lidos = match arquivo.read(&mut pedaco) {
                Ok(0) | Err(_) => return,
                Ok(lidos) => lidos,
            };
            for byte in pedaco.iter().take(lidos) {
                if *byte == b'\n' || self.resto.len() >= self.maior_linha {
                    self.soltar_resto();
                }
                if *byte != b'\n' {
                    self.resto.push(*byte);
                }
            }
        }
    }

    fn soltar_resto(&mut self) {
        let linha = std::mem::take(&mut self.resto);
        if std::mem::take(&mut self.no_meio) || linha.is_empty() {
            return;
        }
        (self.ao_receber)(String::from_utf8_lossy(&linha).into_owned());
    }
}
