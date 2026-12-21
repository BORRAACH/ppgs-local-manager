//! Um ambiente isolado, com o motor de mentira e a escuta de verdade.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "as funções de apoio também são teste")]

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ppgs_aplicacao::cenarios::{self, Bancada};
use ppgs_aplicacao::motor_falso::{Falha, MotorFalso};
use ppgs_aplicacao::{Ambientes, MotorDeSandbox};
use ppgs_dominio::{
    Acao, Ambiente, Cenario, Comandos, Destino, Espera, Estado, Execucao, Identificador, Imagem, Ligacao, Limites,
    Lugar, Palco, Passo, Projeto, Rede, RefInstancia, Requisicao, Sandbox, Servico,
};
use ppgs_infra::{AmbientesLocais, ProcessosNaMaquina};

struct Cena {
    pasta: tempfile::TempDir,
    motor: MotorFalso,
    ambientes: AmbientesLocais,
    ambiente: Ambiente,
    projetos: Vec<Projeto>,
}

fn id(texto: &str) -> Identificador {
    Identificador::novo(texto).unwrap()
}

fn porta() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port()
}

fn projeto(nome: &str) -> Projeto {
    Projeto {
        id: id(nome),
        nome: nome.into(),
        descricao: String::new(),
        raiz: PathBuf::new(),
        imagem: Imagem { dockerfile: PathBuf::new(), dependencias: Vec::new() },
        execucao: Execucao {
            comando: vec!["x".into()],
            pasta_codigo: "/app".into(),
            pasta_dados: "/dados".into(),
            ambiente: BTreeMap::from([("DO_PROJETO".into(), "1".into())]),
            ocultar: Vec::new(),
        },
        limites: Limites::default(),
        local: None,
        antes_do_commit: None,
    }
}

/// Quem responde a tudo com uma loja vazia, se a senha vier ou se só perguntarem se está
/// pronto. Às primeiras requisições responde que ainda não está.
fn receptor(mut ate_ficar_pronto: usize) -> u16 {
    let porta = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let numero = porta.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut conexao in porta.incoming().flatten() {
            let mut lido = [0; 4096];
            let quantos = conexao.read(&mut lido).unwrap_or_default();
            let pedido = String::from_utf8_lossy(&lido[..quantos]).to_lowercase();
            let aceito = pedido.contains("authorization: bearer ") || pedido.starts_with("get /pronto ");
            let codigo = match ate_ficar_pronto {
                0 if aceito => "200 OK",
                0 => "401 Unauthorized",
                _ => "503 Service Unavailable",
            };
            ate_ficar_pronto = ate_ficar_pronto.saturating_sub(1);
            _ = write!(conexao, "HTTP/1.1 {codigo}\r\nContent-Length: 2\r\n\r\n{{}}");
        }
    });
    numero
}

impl Cena {
    fn nova() -> Self {
        let texto = |s: &str| s.to_owned();
        let variaveis = BTreeMap::from([
            (texto("URL"), texto("${escuta:receptor}")),
            (texto("SEGREDO"), texto("${segredo}")),
            (texto("DADOS"), texto("${dados}/x")),
        ]);
        let nomes = ["site", "caixa"];
        let destino = Destino::Porta(receptor(0));
        let ligacao = |nome: &str| Ligacao {
            de: id(nome),
            para: id("receptor"),
            porta: porta(),
            destino: destino.clone(),
            pronto: None,
        };
        let ambiente = Ambiente {
            id: id("conversa"),
            nome: "Conversa".into(),
            descricao: String::new(),
            servicos: nomes.map(|n| Servico { ambiente: variaveis.clone(), ..Servico::novo(id(n)) }).into(),
            ligacoes: nomes.map(ligacao).into(),
            contratos: Vec::new(),
        };
        let pasta = tempfile::tempdir().unwrap();
        let motor = MotorFalso::novo();
        let ambientes = AmbientesLocais::novo(
            Vec::new(),
            pasta.path().join("ambientes"),
            Arc::new(ProcessosNaMaquina::novo(pasta.path().join("locais"))),
            Arc::new(motor.clone()),
            env!("CARGO_BIN_EXE_gerenciador-cli").into(),
        );
        Self { pasta, motor, ambientes, ambiente, projetos: nomes.map(projeto).into() }
    }

    fn iniciar(&self, lugar: Lugar) -> Result<(), String> {
        self.ambientes.iniciar(&self.ambiente, &self.projetos, lugar, &mut |_| {})
    }

    fn estado(&self) -> Estado {
        self.ambientes.ver(&self.ambiente).estado()
    }

    fn variaveis(&self, nome: &str) -> BTreeMap<String, String> {
        self.motor.variaveis(&RefInstancia { sandbox: id("conversa"), nome: id(nome) }).unwrap()
    }
}

impl Drop for Cena {
    fn drop(&mut self) {
        _ = self.ambientes.parar(&self.ambiente, &mut |_| {});
    }
}

#[test]
fn cada_container_recebe_a_escuta_e_os_dados_dele_e_a_conversa_e_gravada() {
    let cena = Cena::nova();
    assert_eq!(cena.estado(), Estado::Parada);
    cena.iniciar(Lugar::Isolado).unwrap();
    assert_eq!(cena.estado(), Estado::Executando);
    let sandbox = cena.motor.listar().unwrap().remove(0);
    assert_eq!((sandbox.projeto, sandbox.rede, sandbox.instancias.len()), (None, Rede::Isolada, 2));

    let caixa = cena.variaveis("caixa");
    assert_eq!((caixa["DADOS"].as_str(), caixa["DO_PROJETO"].as_str()), ("/dados/x", "1"));
    let endereco = caixa["URL"].strip_prefix("http://").unwrap();
    let mut conexao = TcpStream::connect(endereco).unwrap();
    let senha = &caixa["SEGREDO"];
    write!(conexao, "GET /api/loja HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {senha}\r\n\r\n").unwrap();
    let mut resposta = String::new();
    _ = conexao.read_to_string(&mut resposta);
    assert!(resposta.starts_with("HTTP/1.1 200"), "{resposta}");

    // Parar e iniciar refaz os containers, mas a senha do ambiente é a mesma.
    cena.ambientes.parar(&cena.ambiente, &mut |_| {}).unwrap();
    assert_eq!(cena.estado(), Estado::Parada);
    assert!(TcpStream::connect(endereco).is_err());
    cena.iniciar(Lugar::Isolado).unwrap();
    assert_eq!(cena.variaveis("caixa")["SEGREDO"], *senha);
}

#[test]
fn um_segundo_programa_do_projeto_divide_os_dados_e_tem_o_proprio_comando() {
    let mut cena = Cena::nova();
    cena.ambiente.servicos[1].arquivos = vec![("Config/loja.json".into(), "{}".into())];
    cena.ambiente.servicos.push(Servico {
        nome: id("receptor"),
        comando: Some(Comandos { isolado: vec!["receber".into()], maquina: vec!["outro".into()] }),
        dados_de: Some(id("caixa")),
        ..Servico::novo(id("caixa"))
    });
    cena.iniciar(Lugar::Isolado).unwrap();
    let alvo = |nome: &str| RefInstancia { sandbox: id("conversa"), nome: id(nome) };
    assert_eq!(cena.motor.comando(&alvo("caixa")).unwrap(), (vec!["x".into()], id("caixa")));
    assert_eq!(cena.motor.comando(&alvo("receptor")).unwrap(), (vec!["receber".into()], id("caixa")));
    assert_eq!(cena.motor.arquivos(&alvo("caixa")).len(), 1);
    assert_eq!(cena.ambientes.ver(&cena.ambiente).programas.len(), 4);
}

#[test]
fn um_cenario_roda_ao_lado_do_ambiente_aberto_sem_tocar_nele() {
    let cena = Cena::nova();
    cena.iniciar(Lugar::Isolado).unwrap();
    let passo = |nome: &str, acao| Passo { nome: nome.into(), acao, limite: Duration::from_secs(5) };
    let requisicao = Requisicao {
        de: id("caixa"),
        para: None,
        metodo: "GET".into(),
        caminho: "/api/loja".into(),
        cabecalhos: vec![("Authorization".into(), "Bearer ${segredo}".into())],
        corpo: String::new(),
    };
    let espera = Espera { codigo: Some(200), resposta_contem: Some("{}".into()), ..Espera::default() };
    let cenario = Cenario {
        id: id("loja-vazia"),
        nome: "Loja vazia".into(),
        palco: Palco::Ambiente(id("conversa")),
        manter: false,
        passos: vec![
            passo("consulta", Acao::Requisitar { requisicao, espera }),
            passo("cai", Acao::Reiniciar(id("caixa"))),
        ],
    };
    // Aqui os dois atenderiam no mesmo endereço; no Docker, cada rede tem o seu.
    let mut descrito = cena.ambiente.clone();
    descrito.ligacoes.iter_mut().for_each(|l| l.porta = porta());
    descrito.ligacoes[1].destino = Destino::Porta(receptor(2));
    descrito.ligacoes[1].pronto = Some("/pronto".into());
    let descritos = [descrito];
    let rodar = |cena: &Cena, cenario: &Cenario| {
        let (motor, ambientes, projetos) = (&cena.motor, &cena.ambientes, &cena.projetos);
        let bancada = Bancada { motor, ambientes, projetos, descritos: &descritos, desistiu: &|| false };
        cenarios::executar(&bancada, cenario, &mut |_| {})
    };
    let relatorio = rodar(&cena, &cenario);
    assert!(relatorio.passou(), "{relatorio:?}");
    let pasta = |cena: &Cena| cena.pasta.path().join("ambientes/cenario-loja-vazia");
    assert!(!pasta(&cena).exists(), "os dados do cenário se apagam com ele");
    let sobraram: Vec<_> = cena.motor.listar().unwrap().into_iter().map(|s| s.id).collect();
    assert_eq!(sobraram, [id("conversa")]);

    let mut ruim = cenario;
    ruim.passos.push(passo("nunca", Acao::Parar(id("outro"))));
    let relatorio = rodar(&cena, &ruim);
    assert!(relatorio.motivo().unwrap().contains("não faz parte do cenário; use site, caixa"));
    assert!(pasta(&cena).exists() && relatorio.mantido == Some(id("cenario-loja-vazia")));
    assert!(rodar(&cena, &ruim).erro.is_none(), "o que ficou não atrapalha a próxima vez");
    assert_eq!(cena.estado(), Estado::Executando);
}

#[test]
fn para_mudar_de_lugar_e_preciso_parar() {
    let cena = Cena::nova();
    cena.iniciar(Lugar::Isolado).unwrap();
    let erro = cena.iniciar(Lugar::Maquina).unwrap_err();
    assert!(erro.contains("pare-o antes"), "{erro}");
    assert_eq!(cena.estado(), Estado::Executando);
}

#[test]
fn um_container_que_nao_sobe_leva_a_escuta_junto() {
    let cena = Cena::nova();
    cena.motor.falhar_em(Falha::CriarInstancia);
    assert!(cena.iniciar(Lugar::Isolado).unwrap_err().contains("falha simulada"));
    assert!(!cena.ambientes.ver(&cena.ambiente).algo_roda());
    cena.iniciar(Lugar::Isolado).unwrap();
    assert_eq!(cena.estado(), Estado::Executando, "tentar de novo aproveita a rede que ficou");
}

#[test]
fn um_sandbox_alheio_com_o_mesmo_nome_nao_e_tocado() {
    let cena = Cena::nova();
    let alheio =
        Sandbox { id: id("conversa"), projeto: Some(id("outro")), rede: Rede::Isolada, instancias: Vec::new() };
    cena.motor.criar_sandbox(&alheio).unwrap();
    assert!(cena.iniciar(Lugar::Isolado).unwrap_err().contains("já existe um sandbox chamado conversa"));
    assert_eq!(cena.motor.listar().unwrap().remove(0).projeto, Some(id("outro")));
}
