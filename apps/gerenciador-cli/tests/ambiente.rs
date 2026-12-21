//! Um ambiente de verdade, do começo ao fim: a escuta em outro processo, programas de
//! mentira e requisições pela rede desta máquina.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::expect_used,
    reason = "as funções de apoio também são teste"
)]

use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

struct Cena {
    pasta: tempfile::TempDir,
    site: u16,
    caixa: u16,
    /// O que chegou ao receptor de mentira.
    recebidas: Recebidas,
}

type Recebidas = Arc<Mutex<Vec<String>>>;

/// Guarda o que chega, e responde com um código aos pedidos. O resto exige uma senha.
fn receptor(recebidas: &Recebidas) -> u16 {
    let porta = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let numero = porta.local_addr().unwrap().port();
    let recebidas = Arc::clone(recebidas);
    thread::spawn(move || {
        for mut conexao in porta.incoming().flatten() {
            // A escuta manda tudo de uma vez, e os pedidos daqui são pequenos.
            let mut lido = [0; 8192];
            let quantos = conexao.read(&mut lido).unwrap_or_default();
            let pedido = String::from_utf8_lossy(&lido[..quantos]).into_owned();
            let (codigo, corpo) = match pedido.split_whitespace().next() {
                Some("POST") => ("201 Created", r#"{"codigo":"AB2CD"}"#),
                _ if pedido.to_lowercase().contains("authorization: bearer ") => ("200 OK", r#"{"nome":"Loja"}"#),
                _ => ("401 Unauthorized", r#"{"erro":"senha"}"#),
            };
            recebidas.lock().unwrap().push(pedido);
            _ = write!(conexao, "HTTP/1.1 {codigo}\r\nContent-Length: {}\r\n\r\n{corpo}", corpo.len());
        }
    });
    numero
}

/// Uma porta que estava livre agora há pouco.
fn porta_livre() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port()
}

impl Cena {
    /// Dois programas: o `site` mostra as variáveis que recebeu, o `caixa` roda `caixa`.
    fn nova(caixa: &str) -> Self {
        let recebidas = Recebidas::default();
        let destino = receptor(&recebidas);
        let cena = Self { pasta: tempfile::tempdir().unwrap(), site: porta_livre(), caixa: porta_livre(), recebidas };
        for (nome, roteiro) in [("site", "echo $URL $SEGREDO; pwd; exec sleep 60"), ("caixa", caixa)] {
            let pasta = cena.pasta.path().join("projetos").join(nome);
            fs::create_dir_all(&pasta).unwrap();
            fs::write(pasta.join("Dockerfile"), "FROM scratch").unwrap();
            let manifesto = format!(
                "id = \"{nome}\"\nnome = \"{nome}\"\nraiz = \".\"\n[imagem]\ndockerfile = \"Dockerfile\"\n\
                 [execucao]\ncomando = [\"x\"]\n[local]\ncomando = [\"sh\", \"-c\", \"{roteiro}\"]\n"
            );
            fs::write(pasta.join("projeto.toml"), manifesto).unwrap();
        }
        let ambientes = cena.pasta.path().join("ambientes");
        fs::create_dir(&ambientes).unwrap();
        let servico = |nome: &str| {
            format!(
                "[[servico]]\nprojeto = \"{nome}\"\n\
                 ambiente = {{ URL = \"${{escuta:receptor}}\", SEGREDO = \"${{segredo}}\" }}\n"
            )
        };
        let ligacao = |nome: &str, porta: u16| {
            format!("[[ligacao]]\nde = \"{nome}\"\npara = \"receptor\"\nporta = {porta}\ndestino = {destino}\n")
        };
        let descricao = format!(
            "id = \"teste\"\nnome = \"Teste\"\n{}{}{}{}",
            servico("site"),
            servico("caixa"),
            ligacao("site", cena.site),
            ligacao("caixa", cena.caixa)
        );
        fs::write(ambientes.join("teste.toml"), descricao).unwrap();
        cena
    }

    fn cli(&self, args: &[&str]) -> Result<String, String> {
        let pasta = self.pasta.path();
        let saida = Command::new(env!("CARGO_BIN_EXE_gerenciador-cli"))
            .arg("ambiente")
            .args(args)
            .env("XDG_DATA_HOME", pasta.join("dados"))
            .env("XDG_CONFIG_HOME", pasta.join("config"))
            .env("PPGS_GERENCIADOR_PROJETOS", pasta.join("projetos"))
            .env("PPGS_GERENCIADOR_AMBIENTES", pasta.join("ambientes"))
            .output()
            .unwrap();
        let texto = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        if saida.status.success() { Ok(texto(&saida.stdout)) } else { Err(texto(&saida.stderr)) }
    }

    fn segredo(&self) -> String {
        let log = self.esperar_log("site", "http://");
        log.split_whitespace().nth(1).unwrap().to_owned()
    }

    fn esperar_log(&self, programa: &str, contem: &str) -> String {
        let limite = Instant::now() + Duration::from_secs(5);
        loop {
            let log = self.cli(&["logs", "teste", programa]).unwrap();
            if log.contains(contem) {
                return log;
            }
            assert!(Instant::now() < limite, "{programa} não escreveu {contem:?}: {log}");
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Cena {
    fn recebidas(&self) -> usize {
        self.recebidas.lock().unwrap().len()
    }
}

impl Drop for Cena {
    fn drop(&mut self) {
        _ = self.cli(&["parar", "teste"]);
    }
}

/// O código e o corpo; o código é 0 quando a conexão se fechou sem resposta.
fn pedir(porta: u16, metodo: &str, caminho: &str, segredo: &str, corpo: &str) -> (u16, String) {
    let mut conexao = TcpStream::connect((Ipv4Addr::LOCALHOST, porta)).unwrap();
    conexao.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let pedido = format!(
        "{metodo} {caminho} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {segredo}\r\nContent-Length: {}\r\n\r\n{corpo}",
        corpo.len()
    );
    conexao.write_all(pedido.as_bytes()).unwrap();
    let mut resposta = String::new();
    _ = conexao.read_to_string(&mut resposta);
    let codigo = resposta.split_whitespace().nth(1).map_or(0, |c| c.parse().unwrap());
    (codigo, resposta.split_once("\r\n\r\n").map(|(_, c)| c.to_owned()).unwrap_or_default())
}

const PEDIDO: &str = r#"{"cliente":{"nome":"Ana"},"tipo":"retirada","pagamento":"pix","itens":[],"total":1}"#;

#[test]
fn o_que_passa_chega_ao_destino_e_fica_gravado_sem_a_senha() {
    let cena = Cena::nova("exec sleep 60");
    cena.cli(&["iniciar", "teste", "--na-maquina"]).unwrap();
    let segredo = cena.segredo();
    assert!(cena.esperar_log("site", "http://").starts_with(&format!("http://127.0.0.1:{}", cena.site)));
    assert_eq!(cena.cli(&["estado", "teste"]).unwrap().matches("em execução").count(), 3);

    let (codigo, corpo) = pedir(cena.site, "POST", "/api/pedidos", "", PEDIDO);
    assert_eq!(codigo, 201, "{corpo}");
    assert_eq!(pedir(cena.caixa, "GET", "/api/loja", &segredo, "").0, 200);
    let recebidas = cena.recebidas.lock().unwrap().clone();
    assert!(recebidas[0].ends_with(PEDIDO) && recebidas[1].contains(&segredo), "{recebidas:?}");

    let resumo = cena.cli(&["trafego", "teste"]).unwrap();
    assert_eq!(resumo.lines().count(), 1, "a consulta de rotina não aparece: {resumo}");
    assert!(resumo.lines().next().unwrap().contains("site → receptor\tPOST /api/pedidos\t201"), "{resumo}");
    let tudo = cena.cli(&["trafego", "teste", "--tudo", "--detalhes"]).unwrap();
    assert!(tudo.contains("caixa → receptor"));
    assert!(tudo.contains("\"nome\": \"Ana\"") && tudo.contains("(escondido)"), "{tudo}");
    assert!(!tudo.contains(&segredo), "a senha não pode ser gravada");

    assert!(cena.cli(&["apagar", "teste"]).unwrap_err().contains("--sim"));
    cena.cli(&["apagar", "teste", "--sim"]).unwrap();
    assert_eq!(cena.cli(&["trafego", "teste", "--tudo"]).unwrap(), "");
    pedir(cena.site, "POST", "/api/pedidos", "", PEDIDO);
    assert_eq!(cena.cli(&["trafego", "teste"]).unwrap().lines().count(), 1, "volta a gravar depois de apagar");

    cena.cli(&["parar", "teste"]).unwrap();
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, cena.site)).is_err(), "a escuta continua de pé");
}

#[test]
fn as_falhas_provocadas_valem_na_hora_e_aparecem_no_trafego() {
    let cena = Cena::nova("exec sleep 60");
    cena.cli(&["iniciar", "teste", "--na-maquina"]).unwrap();

    cena.cli(&["provocar", "teste", "erro-500"]).unwrap();
    assert_eq!(pedir(cena.site, "POST", "/api/pedidos", "", PEDIDO).0, 500);
    cena.cli(&["provocar", "teste", "fora-do-ar"]).unwrap();
    assert_eq!(pedir(cena.site, "POST", "/api/pedidos", "", PEDIDO).0, 0);
    assert_eq!(cena.recebidas(), 0, "nem o erro nem a queda chegaram ao receptor");

    cena.cli(&["provocar", "teste", "resposta-perdida"]).unwrap();
    assert_eq!(pedir(cena.site, "POST", "/api/pedidos", "", PEDIDO).0, 0);
    assert_eq!(cena.recebidas(), 1, "a resposta se perdeu, mas o pedido entrou");
    cena.cli(&["provocar", "teste", "nenhuma"]).unwrap();
    assert_eq!(pedir(cena.site, "POST", "/api/pedidos", "", PEDIDO).0, 201);

    let trafego = cena.cli(&["trafego", "teste"]).unwrap();
    for falha in ["erro-500", "fora-do-ar", "resposta-perdida"] {
        assert!(trafego.contains(&format!("provocado: {falha}")), "{falha}: {trafego}");
    }
    assert!(cena.cli(&["provocar", "teste", "inventada"]).is_err());
}

#[test]
fn uma_requisicao_se_envia_se_repete_e_vira_teste() {
    let cena = Cena::nova("exec sleep 60");
    let enviar = ["enviar", "teste", "--de", "site", "POST", "/api/pedidos", "--corpo", PEDIDO];
    assert!(cena.cli(&enviar).unwrap_err().contains("inicie o ambiente"));
    cena.cli(&["iniciar", "teste", "--na-maquina"]).unwrap();
    let enviada = cena.cli(&enviar).unwrap();
    assert!(enviada.contains("\t201\t") && enviada.contains("enviada pelo gerenciador"), "{enviada}");
    assert!(!enviada.contains("x-ppgs-avulsa"), "a marca não chega ao destino nem à gravação: {enviada}");

    // A senha vai na requisição e não aparece em lugar nenhum.
    let fila = ["enviar", "teste", "--de", "caixa", "GET", "/api/loja"];
    assert!(cena.cli(&fila).unwrap().contains("\t401\t"));
    let com_senha = cena.cli(&[&fila[..], &["--cabecalho", "Authorization: Bearer ${segredo}"]].concat()).unwrap();
    assert!(com_senha.contains("\t200\t") && com_senha.contains("Loja"), "{com_senha}");
    let numero = com_senha.split('\t').next().unwrap();
    let repetida = cena.cli(&["repetir", "teste", numero]).unwrap();
    assert!(repetida.contains("\t200\t") && !repetida.contains(&cena.segredo()), "{repetida}");

    cena.cli(&["provocar", "teste", "fora-do-ar"]).unwrap();
    assert!(cena.cli(&enviar).unwrap().contains("sem resposta"));
    assert!(cena.cli(&["enviar", "teste", "--de", "outro", "GET", "/"]).unwrap_err().contains("não fala"));

    let criar = ["criar-teste", "teste", enviada.split('\t').next().unwrap(), "--nome", "Pedido da Ana"];
    let arquivo = cena.cli(&criar).unwrap();
    assert!(arquivo.trim().ends_with("ambientes/teste/cenarios/pedido-da-ana.toml"), "{arquivo}");
    assert!(cena.cli(&criar).unwrap_err().contains("já existe"));
}

#[test]
fn se_um_programa_nao_inicia_nada_fica_rodando() {
    let cena = Cena::nova("exec sleep 60");
    fs::remove_dir_all(cena.pasta.path().join("projetos/caixa")).unwrap();
    let erro = cena.cli(&["iniciar", "teste", "--na-maquina"]).unwrap_err();
    assert!(erro.contains("caixa não está cadastrado"), "{erro}");
    assert!(!cena.cli(&["estado", "teste"]).unwrap().contains("em execução"));
}

#[test]
fn uma_porta_ocupada_e_dita_pelo_numero() {
    let cena = Cena::nova("exec sleep 60");
    let _ocupada = TcpListener::bind((Ipv4Addr::LOCALHOST, cena.site)).unwrap();
    let erro = cena.cli(&["iniciar", "teste", "--na-maquina"]).unwrap_err();
    assert!(erro.contains(&format!("a porta {} já está em uso", cena.site)), "{erro}");
}
