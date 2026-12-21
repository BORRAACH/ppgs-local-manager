use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use ppgs_dominio::Rede;

use super::*;
use crate::falsos::{AmbientesFalsos, CenariosFalsos, projeto as app, troca};
use crate::motor_falso::{Falha as FalhaDoMotor, MotorFalso};
use crate::portas::RepositorioDeCenarios;

fn id(texto: &str) -> Identificador {
    Identificador::novo(texto).unwrap()
}

fn passo(nome: &str, acao: Acao) -> Passo {
    Passo { nome: nome.into(), acao, limite: Duration::from_millis(200) }
}

fn no_sandbox(passos: Vec<Passo>) -> Cenario {
    let palco = Palco::Sandbox { projeto: id("app"), instancias: 2, rede: Rede::Isolada };
    Cenario { id: id("malha"), nome: "Malha".into(), palco, manter: false, passos }
}

#[derive(Default)]
struct Cena {
    motor: MotorFalso,
    ambientes: AmbientesFalsos,
    parar: AtomicBool,
}

impl Cena {
    fn rodar(&self, cenario: &Cenario) -> Relatorio {
        self.rodar_contando(cenario, &mut |_| {})
    }

    fn rodar_contando(&self, cenario: &Cenario, contar: &mut dyn FnMut(Andamento)) -> Relatorio {
        let descritos: Vec<_> = self.ambientes.listar().into_iter().flatten().collect();
        let desistiu = || self.parar.load(Ordering::Acquire);
        let bancada = Bancada {
            motor: &self.motor,
            ambientes: &self.ambientes,
            projetos: &[app()],
            descritos: &descritos,
            desistiu: &desistiu,
        };
        executar(&bancada, cenario, contar)
    }
}

fn situacoes(relatorio: &Relatorio) -> Vec<&Situacao> {
    relatorio.passos.iter().map(|(_, s, _)| s).collect()
}

#[test]
fn os_passos_rodam_em_ordem_e_nada_sobra_quando_passam() {
    let cena = Cena::default();
    cena.motor.responder("listar", 0, "maquina-b");
    let executar =
        Acao::Executar { comando: vec!["listar".into()], em: id("maquina-a"), saida_contem: Some("maquina-b".into()) };
    let passos = vec![
        passo("no ar", Acao::EsperarLog { texto: "instância no ar".into(), em: None }),
        passo("lista", executar),
        passo("cai", Acao::Parar(id("maquina-b"))),
    ];
    let mut vistos = Vec::new();
    let relatorio = cena.rodar_contando(&no_sandbox(passos), &mut |a| vistos.push(a));
    assert!(relatorio.passou(), "{relatorio:?}");
    assert!(vistos.contains(&Andamento::Passo(2)));
    assert!(cena.motor.listar().unwrap().is_empty());
}

#[test]
fn o_primeiro_que_falha_encerra_e_o_sandbox_fica_parado_para_investigar() {
    let cena = Cena::default();
    cena.motor.responder("quebrar", 3, "sem memória");
    let quebrar = Acao::Executar { comando: vec!["quebrar".into()], em: id("maquina-a"), saida_contem: None };
    let cenario = no_sandbox(vec![passo("quebra", quebrar), passo("depois", Acao::Parar(id("maquina-a")))]);
    let relatorio = cena.rodar(&cenario);
    assert!(matches!(situacoes(&relatorio)[..], [Situacao::Falhou(_), Situacao::Pulado]));
    let motivo = relatorio.motivo().unwrap();
    assert!(motivo.contains("quebra: terminou com código 3") && motivo.contains("sem memória"), "{motivo}");
    let sobrou = cena.motor.listar().unwrap().remove(0);
    assert_eq!(Some(&sobrou.id), relatorio.mantido.as_ref());
    assert!(sobrou.instancias.iter().all(|i| i.estado != crate::EstadoObservado::Rodando));

    // Rodar de novo começa do zero, por cima do que ficou.
    cena.motor.responder("quebrar", 0, "");
    assert!(cena.rodar(&cenario).passou());
    assert!(cena.motor.listar().unwrap().is_empty());
}

#[test]
fn se_nao_da_para_montar_nenhum_passo_roda() {
    let cena = Cena::default();
    cena.motor.falhar_em(FalhaDoMotor::CriarInstancia);
    let relatorio = cena.rodar(&no_sandbox(vec![passo("nada", Acao::Parar(id("maquina-a")))]));
    assert_eq!(situacoes(&relatorio), [&Situacao::Pulado]);
    assert!(!relatorio.passou() && relatorio.motivo().unwrap().contains("falha simulada"));
    assert!(cena.motor.listar().unwrap().is_empty());
}

#[test]
fn desistir_para_a_espera_e_desfaz_tudo() {
    let cena = Cena::default();
    let mut espera = passo("nunca", Acao::EsperarLog { texto: "isto não vem".into(), em: None });
    espera.limite = Duration::from_secs(60);
    let comeco = Instant::now();
    let relatorio = thread::scope(|escopo| {
        escopo.spawn(|| {
            thread::sleep(Duration::from_millis(50));
            cena.parar.store(true, Ordering::Release);
        });
        cena.rodar(&no_sandbox(vec![espera]))
    });
    assert!(comeco.elapsed() < Duration::from_secs(5));
    assert!(relatorio.interrompido && !relatorio.passou());
    assert!(cena.motor.listar().unwrap().is_empty(), "interromper não deixa nada para investigar");
}

fn requisitar(espera: Espera) -> Passo {
    let requisicao = Requisicao {
        de: id("ppgs-site"),
        para: None,
        metodo: "POST".into(),
        caminho: "/api/pedidos".into(),
        cabecalhos: Vec::new(),
        corpo: r#"{"cliente":{},"itens":[]}"#.into(),
    };
    passo("envia", Acao::Requisitar { requisicao, espera })
}

fn no_ambiente(passos: Vec<Passo>) -> Cenario {
    let palco = Palco::Ambiente(id("pedidos-do-site"));
    Cenario { id: id("pedido"), nome: "Pedido".into(), palco, manter: false, passos }
}

fn com_ambiente() -> Cena {
    Cena { ambientes: AmbientesFalsos::com(&["ppgs-site", "ppgs-system"]), ..Cena::default() }
}

#[test]
fn o_codigo_da_resposta_serve_ao_passo_seguinte_e_cada_requisicao_a_um_passo() {
    let cena = com_ambiente();
    let guardar = [("codigo".to_owned(), "/codigo".to_owned())].into();
    let consulta = || {
        let caminho = "/api/envios/${codigo}".to_owned();
        let espera = Espera { codigo: Some(200), ..Espera::default() };
        passo("consulta", Acao::EsperarRequisicao { de: None, metodo: "GET".into(), caminho, espera })
    };
    let envio = requisitar(Espera { codigo: Some(201), guardar, ..Espera::default() });
    let cenario = no_ambiente(vec![envio, consulta(), consulta()]);
    // O site de mentira consulta uma vez, depois de um erro que tenta de novo.
    let mut contar = |andamento| {
        if andamento == Andamento::Passo(1) {
            cena.ambientes.passar(troca(50, "GET", "/api/envios/AB2CD", "", 500, "{}"));
            cena.ambientes.passar(troca(51, "GET", "/api/envios/AB2CD", "", 200, "{}"));
        }
    };
    let relatorio = cena.rodar_contando(&cenario, &mut contar);
    let [Situacao::Passou, Situacao::Passou, Situacao::Falhou(motivo)] = situacoes(&relatorio)[..] else {
        panic!("{relatorio:?}")
    };
    assert!(motivo.contains("esperava o código 200, mas veio 500"), "{motivo}");
    assert!(motivo.contains("ppgs-site → receptor: GET /api/envios/AB2CD: 200"), "{motivo}");
}

#[test]
fn amanha_e_um_dia_que_ainda_nao_chegou() {
    let cena = com_ambiente();
    let mut reserva = requisitar(Espera { no_contrato: false, ..Espera::default() });
    if let Acao::Requisitar { requisicao, .. } = &mut reserva.acao {
        requisicao.corpo = r#"{"dia":"${amanha}"}"#.into();
    }
    let hoje = chrono::Local::now().date_naive();
    let visto = Arc::new(Mutex::new(String::new()));
    let anotar = Arc::clone(&visto);
    let ouvir = Box::new(move |t: Troca| *anotar.lock().unwrap() = t.pedido.corpo);
    let _ouvindo = cena.ambientes.acompanhar_trafego(&id("pedidos-do-site"), true, ouvir).unwrap();
    assert!(cena.rodar(&no_ambiente(vec![reserva])).passou());
    let dia = visto.lock().unwrap().split('"').nth(3).unwrap().parse::<chrono::NaiveDate>().unwrap();
    assert!(dia > hoje);
}

#[test]
fn o_contrato_e_a_falta_de_resposta_tambem_se_conferem() {
    let cena = com_ambiente();
    let mut sem_itens = requisitar(Espera::default());
    if let Acao::Requisitar { requisicao, .. } = &mut sem_itens.acao {
        requisicao.corpo = r#"{"cliente":{}}"#.into();
    }
    let motivo = cena.rodar(&no_ambiente(vec![sem_itens])).motivo().unwrap();
    assert!(motivo.contains("fora do contrato") && motivo.contains("pedido, itens: falta"), "{motivo}");

    let sem_resposta = || requisitar(Espera { sem_resposta: true, ..Espera::default() });
    let cair = passo("cai", Acao::ProvocarFalha(Some(Falha::ForaDoAr)));
    assert!(cena.rodar(&no_ambiente(vec![cair, sem_resposta()])).passou());
    let motivo = cena.rodar(&no_ambiente(vec![sem_resposta()])).motivo().unwrap();
    assert!(motivo.contains("recebeu 201"), "{motivo}");
    assert!(cena.ambientes.apagados().iter().all(|a| a.como_str() == "cenario-pedido"), "só o dele se apaga");
}

#[test]
fn uma_troca_gravada_vira_um_teste_que_a_repete() {
    let cena = com_ambiente();
    let boa = troca(1, "POST", "/api/pedidos", r#"{"cliente":{},"itens":[]}"#, 201, r#"{"codigo":"K7M2P"}"#);
    let cenario = de_troca(&id("pedidos-do-site"), "Pedido às 20h", &boa).unwrap();
    assert_eq!(cenario.id.como_str(), "pedido-as-20h");
    assert!(cena.rodar(&cenario).passou());
    let provocada = Troca { falha: Some(Falha::Erro500), ..boa };
    assert!(de_troca(&id("pedidos-do-site"), "x", &provocada).is_err());
}

#[test]
fn pedir_um_cenario_que_nao_existe_ou_calar_sobre_um_com_defeito_e_erro() {
    let lidos = || CenariosFalsos::demonstracao().listar();
    let com_defeito = || {
        let defeito = ProjetoComDefeito { caminho: PathBuf::from("/x/torto.toml"), motivo: "sem passos".into() };
        let mut lidos = lidos();
        lidos.push(Err(defeito));
        lidos
    };
    assert_eq!(escolher(lidos(), &[]).unwrap().len(), 2);
    assert!(escolher(com_defeito(), &[]).unwrap_err().contains("sem passos"));
    assert_eq!(escolher(com_defeito(), &["o-receptor-aceita-o-pedido".into()]).unwrap().len(), 1);
    assert!(escolher(com_defeito(), &["torto".into()]).unwrap_err().contains("sem passos"));
    assert!(escolher(lidos(), &["outro".into()]).unwrap_err().contains("não existe"));
}

#[test]
fn o_junit_conta_as_falhas_e_nao_se_quebra_com_o_texto_delas() {
    let relatorio = Relatorio {
        cenario: id("a"),
        nome: "A & B".into(),
        passos: vec![
            ("um".into(), Situacao::Passou, Duration::from_millis(1500)),
            ("dois".into(), Situacao::Falhou("veio <nada>\n\u{1b}[31m\"x\"".into()), Duration::ZERO),
            ("três".into(), Situacao::Pulado, Duration::ZERO),
        ],
        erro: None,
        duracao: Duration::from_secs(2),
        mantido: None,
        interrompido: false,
    };
    let xml = junit(&[relatorio]);
    assert!(xml.contains(r#"name="A &amp; B" tests="3" failures="1" skipped="1" errors="0" time="2.000""#), "{xml}");
    assert!(xml.contains(r#"message="veio &lt;nada&gt;""#) && !xml.contains('\u{1b}'), "{xml}");
}
