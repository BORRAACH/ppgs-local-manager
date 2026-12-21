//! O bastante de HTTP/1.1 para a escuta: mensagens inteiras, uma por conexão. Não há
//! WebSocket nem resposta aos poucos; as APIs daqui trocam JSON pequeno.

use std::io::{BufRead, Read, Write};

use serde_json::Value;

/// Maior que isto não é uma mensagem destas APIs.
const MAIOR_CABECALHO: usize = 64 * 1024;
const MAIOR_CORPO: usize = 8 * 1024 * 1024;

pub type Cabecalhos = Vec<(String, String)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pedido {
    pub metodo: String,
    /// Com a busca (`?a=b`), como veio.
    pub caminho: String,
    pub cabecalhos: Cabecalhos,
    pub corpo: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resposta {
    pub codigo: u16,
    pub cabecalhos: Cabecalhos,
    pub corpo: Vec<u8>,
}

pub fn cabecalho<'a>(cabecalhos: &'a Cabecalhos, nome: &str) -> Option<&'a str> {
    cabecalhos.iter().find(|(n, _)| n.eq_ignore_ascii_case(nome)).map(|(_, v)| v.as_str())
}

/// O bloco de cabeçalhos, até a linha vazia. `None` se a conexão se fechou sem nada: o
/// navegador abre conexões por via das dúvidas.
fn bloco(entrada: &mut impl BufRead) -> Result<Option<Vec<u8>>, String> {
    let mut bloco = Vec::new();
    loop {
        let limite = (MAIOR_CABECALHO - bloco.len()) as u64;
        let lidos = entrada.by_ref().take(limite).read_until(b'\n', &mut bloco).map_err(|e| e.to_string())?;
        if lidos == 0 {
            return if bloco.is_empty() { Ok(None) } else { Err("cabeçalhos incompletos ou grandes demais".into()) };
        }
        if bloco.ends_with(b"\r\n\r\n") || bloco.ends_with(b"\n\n") {
            return Ok(Some(bloco));
        }
    }
}

fn copiar(cabecalhos: &[httparse::Header<'_>]) -> Cabecalhos {
    cabecalhos.iter().map(|h| (h.name.to_owned(), String::from_utf8_lossy(h.value).into_owned())).collect()
}

fn exatos(entrada: &mut impl Read, quantos: usize) -> Result<Vec<u8>, String> {
    if quantos > MAIOR_CORPO {
        return Err("mensagem grande demais para a escuta".into());
    }
    let mut corpo = vec![0; quantos];
    entrada.read_exact(&mut corpo).map_err(|e| format!("o corpo não veio inteiro: {e}"))?;
    Ok(corpo)
}

fn em_pedacos(entrada: &mut impl BufRead) -> Result<Vec<u8>, String> {
    let mut corpo = Vec::new();
    let linha = |entrada: &mut dyn BufRead| {
        let mut texto = String::new();
        entrada.take(MAIOR_CABECALHO as u64).read_line(&mut texto).map_err(|e| e.to_string())?;
        if texto.ends_with('\n') { Ok(texto.trim().to_owned()) } else { Err("o corpo não veio inteiro".to_owned()) }
    };
    loop {
        let texto = linha(entrada)?;
        let tamanho = texto.split(';').next().unwrap_or_default();
        let tamanho = usize::from_str_radix(tamanho, 16).map_err(|_| format!("pedaço inválido: {texto:?}"))?;
        if tamanho == 0 {
            while !linha(entrada)?.is_empty() {}
            return Ok(corpo);
        }
        if tamanho > MAIOR_CORPO - corpo.len() {
            return Err("mensagem grande demais para a escuta".into());
        }
        corpo.extend(exatos(entrada, tamanho)?);
        linha(entrada)?;
    }
}

/// O corpo, se os cabeçalhos disserem o tamanho.
fn corpo_medido(entrada: &mut impl BufRead, cabecalhos: &Cabecalhos) -> Result<Option<Vec<u8>>, String> {
    if cabecalho(cabecalhos, "transfer-encoding").is_some_and(|v| v.to_lowercase().contains("chunked")) {
        return em_pedacos(entrada).map(Some);
    }
    let Some(tamanho) = cabecalho(cabecalhos, "content-length") else { return Ok(None) };
    let tamanho = tamanho.trim().parse().map_err(|_| "content-length inválido".to_owned())?;
    exatos(entrada, tamanho).map(Some)
}

pub fn ler_pedido(entrada: &mut impl BufRead) -> Result<Option<Pedido>, String> {
    let Some(bloco) = bloco(entrada)? else { return Ok(None) };
    let mut espaco = [httparse::EMPTY_HEADER; 100];
    let mut lido = httparse::Request::new(&mut espaco);
    lido.parse(&bloco).map_err(|e| format!("não é HTTP: {e}"))?;
    let (metodo, caminho) = lido.method.zip(lido.path).ok_or("não é HTTP")?;
    let (metodo, caminho, cabecalhos) = (metodo.to_owned(), caminho.to_owned(), copiar(lido.headers));
    let corpo = corpo_medido(entrada, &cabecalhos)?.unwrap_or_default();
    Ok(Some(Pedido { metodo, caminho, cabecalhos, corpo }))
}

pub fn ler_resposta(entrada: &mut impl BufRead, metodo: &str) -> Result<Resposta, String> {
    let bloco = bloco(entrada)?.ok_or("o servidor fechou a conexão sem responder")?;
    let mut espaco = [httparse::EMPTY_HEADER; 100];
    let mut lida = httparse::Response::new(&mut espaco);
    lida.parse(&bloco).map_err(|e| format!("a resposta não é HTTP: {e}"))?;
    let codigo = lida.code.ok_or("a resposta não é HTTP")?;
    let cabecalhos = copiar(lida.headers);
    let corpo = if metodo == "HEAD" || matches!(codigo, 100..=199 | 204 | 304) {
        Vec::new()
    } else if let Some(corpo) = corpo_medido(entrada, &cabecalhos)? {
        corpo
    } else {
        // Sem tamanho, o corpo vai até a conexão se fechar.
        let mut corpo = Vec::new();
        entrada.take(MAIOR_CORPO as u64).read_to_end(&mut corpo).map_err(|e| e.to_string())?;
        corpo
    };
    Ok(Resposta { codigo, cabecalhos, corpo })
}

/// Os cabeçalhos que valem só entre dois vizinhos, ou que se recalculam ao repassar.
fn do_trecho(nome: &str) -> bool {
    const DO_TRECHO: [&str; 8] = [
        "connection",
        "keep-alive",
        "proxy-connection",
        "transfer-encoding",
        "te",
        "trailer",
        "upgrade",
        "content-length",
    ];
    DO_TRECHO.iter().any(|d| nome.eq_ignore_ascii_case(d))
}

fn escrever(
    saida: &mut impl Write,
    primeira: &str,
    cabecalhos: &Cabecalhos,
    pular: &[&str],
    corpo: &[u8],
    tamanho: bool,
) -> Result<(), String> {
    let mut texto = format!("{primeira}\r\n");
    for (nome, valor) in cabecalhos {
        if !do_trecho(nome) && !pular.iter().any(|p| nome.eq_ignore_ascii_case(p)) {
            texto.push_str(&format!("{nome}: {valor}\r\n"));
        }
    }
    if tamanho {
        texto.push_str(&format!("Content-Length: {}\r\n", corpo.len()));
    }
    texto.push_str("Connection: close\r\n\r\n");
    let mut tudo = texto.into_bytes();
    tudo.extend_from_slice(corpo);
    saida.write_all(&tudo).and_then(|()| saida.flush()).map_err(|e| e.to_string())
}

/// Repassa um pedido ao servidor na porta dita, sem compressão: o corpo vai ser mostrado.
pub fn repassar(saida: &mut impl Write, pedido: &Pedido, porta: u16) -> Result<(), String> {
    let primeira = format!("{} {} HTTP/1.1\r\nHost: localhost:{porta}", pedido.metodo, pedido.caminho);
    let tamanho = !pedido.corpo.is_empty() || !matches!(pedido.metodo.as_str(), "GET" | "HEAD" | "OPTIONS");
    escrever(saida, &primeira, &pedido.cabecalhos, &["host", "accept-encoding"], &pedido.corpo, tamanho)
}

pub fn responder(saida: &mut impl Write, resposta: &Resposta) -> Result<(), String> {
    let primeira = format!("HTTP/1.1 {} {}", resposta.codigo, motivo(resposta.codigo));
    let tamanho = !matches!(resposta.codigo, 204 | 304);
    escrever(saida, &primeira, &resposta.cabecalhos, &[], &resposta.corpo, tamanho)
}

fn motivo(codigo: u16) -> &'static str {
    match codigo {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

/// O que deixa a página do site, que vem de outra porta, ler a resposta.
pub fn liberar_navegador(mut resposta: Resposta, pedido: &Pedido) -> Resposta {
    let pedidos = cabecalho(&pedido.cabecalhos, "access-control-request-headers");
    for (nome, valor) in [
        ("Access-Control-Allow-Origin", "*"),
        ("Access-Control-Allow-Methods", "GET, POST, OPTIONS"),
        ("Access-Control-Allow-Headers", pedidos.unwrap_or("authorization, content-type")),
    ] {
        if cabecalho(&resposta.cabecalhos, nome).is_none() {
            resposta.cabecalhos.push((nome.to_owned(), valor.to_owned()));
        }
    }
    resposta
}

pub fn em_json(codigo: u16, corpo: &Value) -> Resposta {
    let cabecalhos = vec![("Content-Type".to_owned(), "application/json".to_owned())];
    Resposta { codigo, cabecalhos, corpo: corpo.to_string().into_bytes() }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_corpos_medidos_em_pedacos_e_ate_o_fim() {
        let medido = b"POST /a?b=1 HTTP/1.1\r\nContent-Length: 4\r\n\r\nabcdSOBRA";
        let pedido = ler_pedido(&mut &medido[..]).unwrap().unwrap();
        assert_eq!((pedido.caminho.as_str(), pedido.corpo.as_slice()), ("/a?b=1", &b"abcd"[..]));
        for texto in [
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=y\r\nde\r\n0\r\n\r\n",
            "HTTP/1.0 200 OK\r\n\r\nabcde",
        ] {
            assert_eq!(ler_resposta(&mut texto.as_bytes(), "GET").unwrap().corpo, b"abcde", "{texto:?}");
        }
    }

    #[test]
    fn o_que_nao_fecha_vira_erro_e_nao_trava() {
        assert_eq!(ler_pedido(&mut &b""[..]), Ok(None));
        for ruim in [
            "GET / HTTP/1.1\r\nA: b",
            "nada a ver\r\n\r\n",
            "POST / HTTP/1.1\r\nContent-Length: 9\r\n\r\nabc",
            "POST / HTTP/1.1\r\nContent-Length: 999999999999\r\n\r\n",
            "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\n",
            "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n",
        ] {
            assert!(ler_pedido(&mut ruim.as_bytes()).is_err(), "{ruim:?}");
        }
    }

    #[test]
    fn ao_repassar_nao_sobram_cabecalhos_do_trecho_anterior() {
        let par = |n: &str, v: &str| (n.to_owned(), v.to_owned());
        let pedido = Pedido {
            metodo: "POST".into(),
            caminho: "/x".into(),
            cabecalhos: vec![
                par("Host", "a"),
                par("Connection", "keep-alive"),
                par("X", "1"),
                par("content-length", "9"),
            ],
            corpo: b"oi".to_vec(),
        };
        let mut saida = Vec::new();
        repassar(&mut saida, &pedido, 80).unwrap();
        let esperado =
            "POST /x HTTP/1.1\r\nHost: localhost:80\r\nX: 1\r\nContent-Length: 2\r\nConnection: close\r\n\r\noi";
        assert_eq!(String::from_utf8(saida).unwrap(), esperado);
    }
}
