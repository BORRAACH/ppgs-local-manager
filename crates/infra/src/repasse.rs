//! Leva uma porta desta máquina até um container, byte a byte. O navegador precisa dela:
//! uma rede sem internet não publica portas, e há recursos da web que só existem em
//! `localhost` ou com HTTPS.

use std::io;
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

const ESPERA: Duration = Duration::from_secs(2);

/// Atende enquanto a porta existir. `achar` diz o endereço do destino, que muda quando ele
/// reinicia: só é chamado quando o último conhecido não serve.
pub fn atender<F>(porta: &TcpListener, destino: u16, achar: F)
where
    F: Fn() -> Result<Ipv4Addr, String> + Send + Sync + 'static,
{
    let caminho = Arc::new(Caminho::novo(destino, achar));
    for conexao in porta.incoming() {
        let Ok(conexao) = conexao else {
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        let caminho = Arc::clone(&caminho);
        thread::spawn(move || match caminho.ligar() {
            Ok(outro) => juntar(&conexao, &outro),
            Err(erro) => eprintln!("porta {destino}: {erro}"),
        });
    }
}

/// Como se chega a uma porta de um container.
pub struct Caminho<F> {
    pub destino: u16,
    achar: F,
    ultimo: Mutex<Option<Ipv4Addr>>,
}

impl<F: Fn() -> Result<Ipv4Addr, String>> Caminho<F> {
    pub fn novo(destino: u16, achar: F) -> Self {
        Self { destino, achar, ultimo: Mutex::new(None) }
    }

    pub fn ligar(&self) -> Result<TcpStream, String> {
        let ir = |ip: Ipv4Addr| TcpStream::connect_timeout(&SocketAddr::from((ip, self.destino)), ESPERA);
        let conhecido = *self.ultimo.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(conexao) = conhecido.and_then(|ip| ir(ip).ok()) {
            return Ok(conexao);
        }
        let ip = (self.achar)()?;
        *self.ultimo.lock().unwrap_or_else(PoisonError::into_inner) = Some(ip);
        ir(ip).map_err(|e| format!("o programa ainda não atende em {ip}: {e}"))
    }
}

fn juntar(a: &TcpStream, b: &TcpStream) {
    let levar = |mut de: &TcpStream, mut para: &TcpStream| {
        _ = io::copy(&mut de, &mut para);
        // O outro lado só sabe que acabou se a ponta for fechada.
        _ = para.shutdown(Shutdown::Write);
    };
    thread::scope(|s| {
        s.spawn(|| levar(a, b));
        levar(b, a);
    });
}

#[cfg(test)]
mod testes {
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Um destino que responde o que recebeu, com o próprio nome na frente.
    fn eco(ip: Ipv4Addr, porta: u16, nome: &'static str) -> TcpListener {
        let ouvinte = TcpListener::bind((ip, porta)).unwrap();
        let copia = ouvinte.try_clone().unwrap();
        thread::spawn(move || {
            for conexao in copia.incoming() {
                let mut conexao = conexao.unwrap();
                let mut recebido = String::new();
                conexao.read_to_string(&mut recebido).unwrap();
                write!(conexao, "{nome}:{recebido}").unwrap();
            }
        });
        ouvinte
    }

    fn perguntar(porta: u16) -> String {
        let mut conexao = TcpStream::connect((Ipv4Addr::LOCALHOST, porta)).unwrap();
        conexao.write_all(b"oi").unwrap();
        conexao.shutdown(Shutdown::Write).unwrap();
        let mut resposta = String::new();
        // Fechada na cara, a conexão pode dar erro em vez de acabar.
        _ = conexao.read_to_string(&mut resposta);
        resposta
    }

    #[test]
    fn leva_e_traz_e_so_procura_o_endereco_de_novo_quando_ele_deixa_de_servir() {
        let (primeiro, segundo) = (Ipv4Addr::new(127, 0, 0, 2), Ipv4Addr::new(127, 0, 0, 3));
        let um = eco(primeiro, 0, "um");
        let destino = um.local_addr().unwrap().port();
        let procuras = Arc::new(AtomicUsize::new(0));
        let contador = Arc::clone(&procuras);
        let entrada = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let porta = entrada.local_addr().unwrap().port();
        let achar = move || {
            let vez = contador.fetch_add(1, Ordering::AcqRel);
            match vez {
                0 => Ok(Ipv4Addr::new(127, 0, 0, 9)),
                1 => Ok(primeiro),
                _ => Ok(segundo),
            }
        };
        thread::spawn(move || atender(&entrada, destino, achar));

        assert_eq!(perguntar(porta), "", "ninguém atende ainda: a conexão só se fecha");
        assert_eq!(perguntar(porta), "um:oi");
        assert_eq!(perguntar(porta), "um:oi");
        assert_eq!(procuras.load(Ordering::Acquire), 2);
    }
}
