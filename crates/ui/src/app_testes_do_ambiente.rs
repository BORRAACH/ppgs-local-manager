//! O ambiente pela interface: iniciar, ver um pedido passar, provocar e apagar.

use ppgs_dominio::{Lugar, Troca};

use super::*;

fn ambiente() -> Identificador {
    Identificador::novo("pedidos-do-site").unwrap()
}

/// Um ambiente com o único projeto destes testes, que atende no navegador.
fn aberto(tema: Tema) -> (Mundo, Janela) {
    let mut mundo = Mundo::novo(Arc::new(MotorFalso::novo()), tema);
    mundo.porta = Some(5173);
    mundo.ambientes = AmbientesFalsos::com(&["ppgs-site", "ppgs-system"]);
    let mut janela = mundo.abrir();
    esperar(&mut janela, "o ambiente", |s| !s.ambientes().is_empty());
    clicar(&mut janela, "Abrir Pedidos do site: Parado");
    (mundo, janela)
}

fn iniciado(tema: Tema) -> (Mundo, Janela) {
    let (mundo, mut janela) = aberto(tema);
    clicar(&mut janela, "Iniciar ambiente");
    esperar(&mut janela, "o ambiente no ar", |s| s.situacao_do_ambiente(&ambiente()) == Estado::Executando);
    (mundo, janela)
}

fn passar(mundo: &Mundo, janela: &mut Janela, trocas: &[Troca]) {
    let antes = janela.state().sessao.estado_do_ambiente(&ambiente()).map_or(0, |e| e.trafego.recebidas());
    trocas.iter().for_each(|troca| mundo.ambientes.passar(troca.clone()));
    let total = antes + trocas.len() as u64;
    esperar(janela, "o tráfego", |s| {
        s.estado_do_ambiente(&ambiente()).is_some_and(|e| e.trafego.recebidas() == total)
    });
}

#[test]
fn um_pedido_mostra_que_chegou_e_se_o_site_soube() {
    let (mundo, mut janela) = iniciado(Tema::Claro);
    assert!(janela.query_by_label("Nada passou por aqui ainda").is_some());
    let trocas = AmbientesFalsos::exemplo(1_000_000);

    passar(&mundo, &mut janela, &trocas[..3]);
    assert!(janela.query_by_label("Pedido K7M2P: Chegou, sem o site saber").is_some());
    passar(&mundo, &mut janela, &trocas[3..]);
    assert!(janela.query_by_label("Reserva R4WQT: Chegou").is_some());

    assert!(janela.query_by_label("REQUISIÇÕES (5)").is_some(), "as rotineiras ficam escondidas");
    clicar(&mut janela, "Pedido K7M2P: Chegou");
    assert!(janela.query_by_label("Pedido K7M2P de Ana").is_some());
    assert!(janela.query_all_by_label_contains("2 vezes com a mesma chave").next().is_some());
    assert!(janela.query_by_label("REQUISIÇÕES (2)").is_some(), "só o que é do pedido");
    clicar(&mut janela, "Pedido K7M2P: Chegou");
    clicar(&mut janela, "Mostrar também as consultas de rotina (2)");
    assert!(janela.query_by_label("REQUISIÇÕES (7)").is_some());
}

#[test]
fn uma_requisicao_mostra_o_que_foi_e_o_que_voltou() {
    let (mundo, mut janela) = iniciado(Tema::Claro);
    passar(&mundo, &mut janela, &AmbientesFalsos::exemplo(1_000_000));
    let recusada = janela.query_all_by_label_contains("POST /api/pedidos, ppgs-site → receptor: 400").next();
    recusada.unwrap().click();
    janela.run_steps(3);
    assert!(janela.query_all_by_label_contains("falta o cliente").next().is_some());
    janela.get_by_label("Copiar").click();
    let copiado = (0..3).find_map(|_| {
        janela.step();
        janela.output().platform_output.commands.iter().find_map(|comando| match comando {
            egui::OutputCommand::CopyText(texto) => Some(texto.clone()),
            _ => None,
        })
    });
    assert!(copiado.unwrap().starts_with("POST /api/pedidos\nContent-Type: application/json"));
}

#[test]
fn provocar_vale_na_hora_e_nenhuma_volta_ao_normal() {
    let (mundo, mut janela) = iniciado(Tema::Claro);
    clicar(&mut janela, "Resposta perdida");
    let limite = Instant::now() + Duration::from_secs(5);
    while mundo.ambientes.falha() != Some(ppgs_dominio::Falha::RespostaPerdida) {
        assert!(Instant::now() < limite);
        janela.step();
    }
    assert!(janela.query_all_by_label_contains("nunca recebe a resposta").next().is_some());
    clicar(&mut janela, "Nenhuma");
    while mundo.ambientes.falha().is_some() {
        assert!(Instant::now() < limite);
        janela.step();
    }
}

#[test]
fn apagar_o_trafego_pede_confirmacao_e_enter_nao_confirma() {
    let (mundo, mut janela) = iniciado(Tema::Claro);
    passar(&mundo, &mut janela, &AmbientesFalsos::exemplo(1_000_000));
    clicar(&mut janela, "Apagar o tráfego gravado…");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    assert_eq!(mundo.ambientes.gravadas(), 7, "Enter não apaga");
    clicar(&mut janela, "Apagar");
    esperar(&mut janela, "o fim da gravação", |_| mundo.ambientes.gravadas() == 0);
    assert!(janela.query_by_label("Nada passou por aqui ainda").is_some());
}

#[test]
fn o_site_do_ambiente_so_abre_com_ele_no_ar() {
    let (_mundo, mut janela) = aberto(Tema::Claro);
    let motivo = |janela: &Janela| janela.state().sessao.motivo_desabilitado(IdComando::AbrirAmbiente);
    assert_eq!(motivo(&janela).as_deref(), Some("Inicie o ambiente primeiro"));
    clicar(&mut janela, "Iniciar ambiente");
    esperar(&mut janela, "o ambiente no ar", |s| s.situacao_do_ambiente(&ambiente()) == Estado::Executando);
    ABERTOS.take();
    clicar(&mut janela, "Abrir o site no navegador");
    assert_eq!(ABERTOS.take(), ["http://localhost:5173"]);
}

#[test]
fn a_falha_ao_iniciar_e_a_queda_de_um_programa_ficam_na_tela() {
    let (mundo, mut janela) = aberto(Tema::Claro);
    mundo.ambientes.falhar("a porta 8787 já está em uso por outro programa");
    clicar(&mut janela, "Iniciar ambiente");
    esperar(&mut janela, "a falha", |s| s.tarefas().next().is_none());
    assert!(janela.query_all_by_label_contains("a porta 8787 já está em uso").next().is_some());

    clicar(&mut janela, "Iniciar ambiente");
    esperar(&mut janela, "o ambiente no ar", |s| s.situacao_do_ambiente(&ambiente()) == Estado::Executando);
    mundo.ambientes.encerrar("ppgs-system", 3);
    esperar(&mut janela, "a queda", |s| s.situacao_do_ambiente(&ambiente()) == Estado::Falhou { codigo: 3 });
    assert!(janela.query_all_by_label_contains("ppgs-system caiu com código 3").next().is_some());
    let registro = &janela.state().sessao.estado_do_ambiente(&ambiente()).unwrap().registro;
    assert!(registro.algo_roda());
    assert!(janela.query_all_by_label("Parar ambiente").count() > 0, "o que sobrou também se encerra");
}

#[test]
fn isolado_e_o_padrao_e_so_se_muda_de_lugar_com_tudo_parado() {
    let (_mundo, mut janela) = aberto(Tema::Claro);
    let lugar = |janela: &Janela| janela.state().sessao.lugar_do_ambiente(&ambiente());
    assert_eq!(lugar(&janela), Lugar::Isolado);
    clicar(&mut janela, "Nesta máquina");
    clicar(&mut janela, "Iniciar ambiente");
    esperar(&mut janela, "o ambiente no ar", |s| s.situacao_do_ambiente(&ambiente()) == Estado::Executando);
    assert!(janela.query_by_label("ONDE RODAR").is_none() && janela.query_by_label("Isolado").is_none());
    assert_eq!(lugar(&janela), Lugar::Maquina);
    clicar(&mut janela, "Parar ambiente");
    esperar(&mut janela, "a parada", |s| s.situacao_do_ambiente(&ambiente()) == Estado::Parada);
    clicar(&mut janela, "Isolado");
    assert_eq!(lugar(&janela), Lugar::Isolado);
}

#[test]
fn sem_docker_o_motivo_ensina_a_saida() {
    let motor = Arc::new(MotorFalso::novo());
    motor.falhar_em(Falha::Verificar);
    let mut mundo = Mundo::novo(motor, Tema::Claro);
    mundo.ambientes = AmbientesFalsos::com(&["ppgs-system"]);
    let mut janela = mundo.abrir();
    esperar(&mut janela, "o ambiente", |s| !s.ambientes().is_empty());
    clicar(&mut janela, "Abrir Pedidos do site: Parado");
    let motivo = janela.state().sessao.motivo_desabilitado(IdComando::IniciarAmbiente).unwrap();
    assert!(motivo.contains("Nesta máquina"), "{motivo}");
    clicar(&mut janela, "Nesta máquina");
    assert_eq!(janela.state().sessao.motivo_desabilitado(IdComando::IniciarAmbiente), None);
}

#[test]
fn os_logs_mostram_um_programa_de_cada_vez() {
    let (_mundo, mut janela) = iniciado(Tema::Claro);
    clicar(&mut janela, "Logs");
    esperar(&mut janela, "o log", |s| s.fonte().and_then(|f| s.log(&f)).is_some_and(|b| !b.linhas().is_empty()));
    assert!(janela.query_all_by_label_contains("ppgs-site no ar").next().is_some());
    clicar(&mut janela, "escuta");
    esperar(&mut janela, "o outro log", |s| s.fonte().and_then(|f| s.log(&f)).is_some_and(|b| !b.linhas().is_empty()));
    assert!(janela.query_all_by_label_contains("escuta no ar").next().is_some());
}

#[test]
fn fora_do_contrato_diz_qual_campo_falhou() {
    let (mundo, mut janela) = iniciado(Tema::Claro);
    passar(&mundo, &mut janela, &AmbientesFalsos::exemplo(1_000_000));
    let ruim = janela.query_all_by_label_contains("fora do contrato").next();
    ruim.expect("a lista marca a que não cumpre").click();
    janela.run_steps(3);
    assert!(janela.query_all_by_label_contains("cliente: falta").next().is_some());
}

#[test]
fn repetir_e_editar_enviam_e_a_resposta_abre_sozinha() {
    let (mundo, mut janela) = iniciado(Tema::Claro);
    passar(&mundo, &mut janela, &AmbientesFalsos::exemplo(1_000_000));
    janela.query_all_by_label_contains("POST /api/pedidos, ppgs-site → receptor: 201").last().unwrap().click();
    janela.run_steps(3);
    assert!(janela.query_all_by_label_contains("Enviada pelo gerenciador").next().is_none());
    clicar(&mut janela, "Repetir");
    esperar(&mut janela, "a repetida", |_| mundo.ambientes.gravadas() == 8);
    janela.run_steps(3);
    assert!(janela.query_all_by_label_contains("Enviada pelo gerenciador").next().is_some());

    clicar(&mut janela, "Editar e enviar…");
    let caminho = janela.get_by_label("Caminho");
    assert_eq!(caminho.accesskit_node().value().as_deref(), Some("/api/pedidos"));
    caminho.focus();
    janela.run_steps(2);
    digitar(&mut janela, " x");
    let motivo = janela.query_all_by_label_contains("não tem espaços").next();
    assert!(motivo.is_some() || janela.get_by_label("Enviar").accesskit_node().is_disabled());
    tecla(&mut janela, Modifiers::NONE, Key::Backspace);
    tecla(&mut janela, Modifiers::NONE, Key::Backspace);
    digitar(&mut janela, "/outro");
    clicar(&mut janela, "Enviar");
    esperar(&mut janela, "a editada", |_| mundo.ambientes.gravadas() == 9);
    janela.run_steps(3);
    assert!(janela.query_by_label("POST /api/pedidos/outro").is_some());
}

#[test]
fn uma_requisicao_vira_teste_e_o_nome_repetido_e_recusado() {
    let (mundo, mut janela) = iniciado(Tema::Claro);
    passar(&mundo, &mut janela, &AmbientesFalsos::exemplo(1_000_000));
    janela.query_all_by_label_contains("POST /api/pedidos, ppgs-site → receptor: 400").next().unwrap().click();
    janela.run_steps(3);
    clicar(&mut janela, "Criar teste…");
    digitar(&mut janela, "Sem cliente");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    esperar(&mut janela, "o cenário novo", |s| s.cenarios().len() == 3);
    clicar(&mut janela, "Testes");
    assert!(janela.query_by_label("Sem cliente").is_some());
    assert!(janela.state().sessao.motivo_para_nao_criar_teste("sem cliente", 0).is_some());
}

#[test]
fn os_testes_dizem_o_passo_que_falhou_e_por_que() {
    let (_mundo, mut janela) = aberto(Tema::Claro);
    tecla(&mut janela, Modifiers::COMMAND, Key::Num5);
    assert_eq!(janela.query_all_by_label("Ainda não rodou").count(), 2);
    clicar(&mut janela, "Executar: O receptor aceita o pedido");
    esperar(&mut janela, "o primeiro", |s| s.testando().is_none());
    assert!(janela.query_by_label("Passou").is_some() && janela.query_by_label("Ainda não rodou").is_some());

    tecla(&mut janela, Modifiers::COMMAND, Key::T);
    assert!(janela.state().sessao.motivo_desabilitado(IdComando::ExecutarCenarios).is_some(), "um de cada vez");
    esperar(&mut janela, "todos", |s| s.testando().is_none());
    assert!(janela.query_by_label("Não passou").is_some());
    assert!(janela.query_all_by_label_contains("GET /api/loja").next().is_some(), "diz o que esperava");
    assert!(janela.query_all_by_label_contains("1 de 2 cenários não passaram").next().is_some());
}

pub fn capturas(fotografar: &dyn Fn(&mut Janela, &str)) {
    for (tema, sufixo) in [(Tema::Claro, "claro"), (Tema::Escuro, "escuro")] {
        let (mundo, mut janela) = iniciado(tema);
        fotografar(&mut janela, &format!("ambiente-vazio-{sufixo}"));
        passar(&mundo, &mut janela, &AmbientesFalsos::exemplo(1_700_000_000_000_000));
        clicar(&mut janela, "Pedido K7M2P: Chegou");
        fotografar(&mut janela, &format!("trafego-pedido-{sufixo}"));
        clicar(&mut janela, "Pedido K7M2P: Chegou");
        clicar(&mut janela, "Demora de 12 s");
        janela.query_all_by_label_contains("POST /api/pedidos, ppgs-site → receptor: 201").last().unwrap().click();
        janela.run_steps(3);
        fotografar(&mut janela, &format!("trafego-requisicao-{sufixo}"));
        janela.set_size(egui::vec2(820.0, 560.0));
        fotografar(&mut janela, &format!("trafego-estreita-{sufixo}"));
        janela.set_size(egui::vec2(1360.0, 820.0));
        janela.run_steps(5);
        clicar(&mut janela, "Editar e enviar…");
        janela.run_steps(3);
        fotografar(&mut janela, &format!("trafego-enviar-{sufixo}"));
        tecla(&mut janela, Modifiers::NONE, Key::Escape);
        clicar(&mut janela, "Nenhuma");
        janela.query_all_by_label_contains("fora do contrato").next().unwrap().click();
        janela.run_steps(3);
        fotografar(&mut janela, &format!("trafego-contrato-{sufixo}"));
        clicar(&mut janela, "Criar teste…");
        janela.run_steps(3);
        fotografar(&mut janela, &format!("trafego-criar-teste-{sufixo}"));
        tecla(&mut janela, Modifiers::NONE, Key::Escape);
        clicar(&mut janela, "Testes");
        fotografar(&mut janela, &format!("testes-{sufixo}"));
        tecla(&mut janela, Modifiers::COMMAND, Key::T);
        esperar(&mut janela, "os testes", |s| s.testando().is_none());
        janela.run_steps(5);
        fotografar(&mut janela, &format!("testes-fim-{sufixo}"));
        clicar(&mut janela, "Logs");
        fotografar(&mut janela, &format!("ambiente-logs-{sufixo}"));
        tecla(&mut janela, Modifiers::COMMAND, Key::H);
        fotografar(&mut janela, &format!("inicio-ambiente-{sufixo}"));
    }
}
