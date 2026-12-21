//! O editor, do mesmo jeito: pelo teclado e pelos nomes acessíveis.

use ppgs_aplicacao::TextoAberto;

use super::*;

const SALAO: &str = "controllers/salaoController.py";
const QML: &str = "qml/pages/salao/Salao.qml";
/// Como o sistema o manda: há teclas que o egui só reconhece pelo Ctrl de verdade.
const CTRL: Modifiers = Modifiers { ctrl: true, ..Modifiers::COMMAND };
const CTRL_SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };

fn no_editor() -> (Mundo, Janela) {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    let mut janela = mundo.abrir_projeto();
    tecla(&mut janela, Modifiers::COMMAND, Key::Num3);
    esperar(&mut janela, "a lista", |s| s.editor_ativo().is_some_and(|e| e.arquivos.is_some()));
    (mundo, janela)
}

fn aberto(s: &Sessao) -> Option<&TextoAberto> {
    s.editor_ativo()?.ativo()?.aberto()
}

fn texto(janela: &Janela) -> &str {
    aberto(&janela.state().sessao).unwrap().texto()
}

fn com_o_arquivo(caminho: &str) -> impl Fn(&Sessao) -> bool + '_ {
    move |s| aberto(s).is_some() && s.editor_ativo().unwrap().ativo().unwrap().caminho == Path::new(caminho)
}

/// Pelo teclado: Ctrl+O, parte do nome e Enter.
fn abrir(janela: &mut Janela, filtro: &str, caminho: &str) {
    tecla(janela, Modifiers::COMMAND, Key::O);
    tecla(janela, Modifiers::COMMAND, Key::A);
    digitar(janela, filtro);
    tecla(janela, Modifiers::NONE, Key::Enter);
    esperar(janela, caminho, com_o_arquivo(caminho));
}

#[test]
fn da_para_abrir_mudar_e_salvar_so_com_o_teclado() {
    let (mundo, mut janela) = no_editor();
    abrir(&mut janela, "main", "main.py");
    tecla(&mut janela, CTRL, Key::End);
    digitar(&mut janela, "# fim");
    assert!(janela.query_by_label("main.py: não salvo").is_some(), "a aba diz que falta salvar");
    assert!(!mundo.arquivos.texto("main.py").unwrap().contains("# fim"), "nada é gravado sozinho");
    tecla(&mut janela, Modifiers::COMMAND, Key::S);
    esperar(&mut janela, "salvar", |s| aberto(s).is_some_and(|t| !t.nao_salvo()));
    assert!(mundo.arquivos.texto("main.py").unwrap().ends_with("sys.exit(0)\n# fim"));
    tecla(&mut janela, Modifiers::COMMAND, Key::Z);
    assert!(!texto(&janela).contains("# fim"), "salvar não apaga o desfazer");
}

#[test]
fn pela_paleta_o_teclado_tambem_vai_para_o_campo_certo() {
    let (_, mut janela) = no_editor();
    tecla(&mut janela, Modifiers::COMMAND, Key::K);
    digitar(&mut janela, "abrir arquivo");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    digitar(&mut janela, "main");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    esperar(&mut janela, "o arquivo", com_o_arquivo("main.py"));
}

#[test]
fn na_arvore_as_pastas_abrem_e_fecham() {
    let (_, mut janela) = no_editor();
    assert!(janela.query_by_label(&format!("Abrir {SALAO}")).is_none());
    clicar(&mut janela, "Pasta controllers: fechada");
    clicar(&mut janela, &format!("Abrir {SALAO}"));
    esperar(&mut janela, "o arquivo", com_o_arquivo(SALAO));
    clicar(&mut janela, "Pasta controllers: aberta");
    assert!(janela.query_by_label(&format!("Abrir {SALAO}")).is_none());
}

#[test]
fn cada_aba_guarda_o_que_se_escreveu_e_fechar_uma_pede_confirmacao() {
    let (mundo, mut janela) = no_editor();
    abrir(&mut janela, "main", "main.py");
    digitar(&mut janela, "um");
    abrir(&mut janela, "salao controller", SALAO);
    digitar(&mut janela, "dois");
    clicar(&mut janela, "main.py: não salvo");
    digitar(&mut janela, "+");
    assert!(texto(&janela).starts_with("um+import"), "o cursor começa no começo e, na volta, está onde ficou");

    tecla(&mut janela, Modifiers::COMMAND, Key::W);
    assert!(janela.state().sessao.projeto_ativo().is_some(), "com um arquivo na tela, o projeto fica");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    assert!(matches!(janela.state().visao.dialogo, Some(Dialogo::FecharSemSalvar(_))), "Enter não confirma");
    clicar(&mut janela, "Fechar sem salvar");
    assert!(com_o_arquivo(SALAO)(&janela.state().sessao), "a aba vizinha fica na tela");
    assert!(texto(&janela).contains("dois"));

    // Fechar a aba do projeto não perde nada.
    tecla(&mut janela, CTRL_SHIFT, Key::W);
    assert!(janela.state().sessao.projeto_ativo().is_none());
    clicar(&mut janela, "Abrir projeto");
    assert!(texto(&janela).contains("dois"));
    assert!(!mundo.arquivos.texto("main.py").unwrap().contains("um"));
}

#[test]
fn ctrl_w_fecha_um_arquivo_por_vez_e_so_sem_nenhum_na_tela_fecha_a_aba() {
    let (_, mut janela) = no_editor();
    abrir(&mut janela, "main", "main.py");
    abrir(&mut janela, "salao controller", SALAO);
    tecla(&mut janela, Modifiers::COMMAND, Key::W);
    assert!(com_o_arquivo("main.py")(&janela.state().sessao), "só o que estava na frente fecha");
    tecla(&mut janela, Modifiers::COMMAND, Key::W);
    assert!(janela.state().sessao.editor_ativo().is_some_and(|e| e.ativo().is_none()));
    tecla(&mut janela, Modifiers::COMMAND, Key::W);
    assert!(janela.state().sessao.projeto_ativo().is_none());

    // Fora do editor, o arquivo aberto não está na tela: é a aba que fecha.
    clicar(&mut janela, "Abrir projeto");
    abrir(&mut janela, "main", "main.py");
    tecla(&mut janela, Modifiers::COMMAND, Key::G);
    tecla(&mut janela, Modifiers::COMMAND, Key::W);
    assert!(janela.state().sessao.projeto_ativo().is_none());
    clicar(&mut janela, "Abrir projeto");
    assert!(com_o_arquivo("main.py")(&janela.state().sessao), "o arquivo continua aberto");
}

#[test]
fn sair_com_algo_por_salvar_pede_confirmacao_tambem_pelo_x_da_janela() {
    let (_, mut janela) = no_editor();
    let pedir = |janela: &mut Janela| {
        let raiz = janela.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default();
        raiz.events.push(egui::ViewportEvent::Close);
        janela.step();
        let saida = janela.output().viewport_output.get(&egui::ViewportId::ROOT);
        let cancelou = saida.is_some_and(|v| v.commands.contains(&egui::ViewportCommand::CancelClose));
        janela.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.clear();
        janela.run_steps(2);
        cancelou
    };
    assert!(!pedir(&mut janela), "sem nada por salvar, a janela fecha");
    abrir(&mut janela, "main", "main.py");
    digitar(&mut janela, "x");
    assert!(pedir(&mut janela));
    assert!(janela.query_by_label_contains("PPGS System: main.py").is_some());
    tecla(&mut janela, Modifiers::NONE, Key::Escape);
    tecla(&mut janela, Modifiers::COMMAND, Key::Q);
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    assert!(matches!(janela.state().visao.dialogo, Some(Dialogo::SairSemSalvar)), "Enter não confirma");
    clicar(&mut janela, "Sair sem salvar");
    assert!(!pedir(&mut janela), "quem confirmou sai");
}

#[test]
fn o_que_mudou_por_fora_so_troca_o_texto_se_nada_se_perder() {
    let (mundo, mut janela) = no_editor();
    abrir(&mut janela, "main", "main.py");
    mundo.arquivos.mudar_por_fora("main.py", Some("de fora\n"));
    esperar(&mut janela, "a releitura", |s| aberto(s).is_some_and(|t| t.texto() == "de fora\n"));

    digitar(&mut janela, "meu ");
    mundo.arquivos.mudar_por_fora("main.py", Some("de novo\n"));
    esperar(&mut janela, "o aviso", |s| aberto(s).is_some_and(TextoAberto::em_conflito));
    assert!(texto(&janela).contains("meu "));
    let salvar = janela.get_all_by_label("Salvar arquivo").last().unwrap();
    let motivo = salvar.accesskit_node().data().description().unwrap_or_default().to_owned();
    assert!(motivo.contains("mudou por fora"), "{motivo}");
    clicar(&mut janela, "Usar a do disco");
    assert_eq!(texto(&janela), "de novo\n");
    clicar(&mut janela, "Texto de main.py");
    tecla(&mut janela, Modifiers::COMMAND, Key::Z);
    assert!(texto(&janela).contains("meu "), "a escolha tem volta");
}

#[test]
fn da_para_localizar_andar_e_substituir() {
    let (_, mut janela) = no_editor();
    abrir(&mut janela, "main", "main.py");
    tecla(&mut janela, Modifiers::COMMAND, Key::F);
    digitar(&mut janela, "sys");
    assert!(janela.query_by_label("1 de 2").is_some());
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    assert!(janela.query_by_label("2 de 2").is_some());
    tecla(&mut janela, Modifiers::SHIFT, Key::Enter);
    assert!(janela.query_by_label("1 de 2").is_some());

    clicar(&mut janela, "Substituir por");
    digitar(&mut janela, "sys.sys");
    clicar(&mut janela, "Substituir");
    assert!(texto(&janela).starts_with("import sys.sys\n"));
    assert!(janela.query_by_label("3 de 3").is_some(), "passa para a próxima, não para o que acabou de escrever");
    clicar(&mut janela, "Substituir todas");
    assert_eq!(texto(&janela).matches("sys").count(), 6);
    // Esc na barra a fecha e devolve o teclado ao texto, que ainda sabe desfazer.
    clicar(&mut janela, "Localizar");
    tecla(&mut janela, Modifiers::COMMAND, Key::F);
    tecla(&mut janela, Modifiers::NONE, Key::Escape);
    assert!(janela.query_by_label("Substituir por").is_none());
    tecla(&mut janela, Modifiers::COMMAND, Key::Z);
    assert_eq!(texto(&janela).matches("sys").count(), 3);
}

#[test]
fn ir_para_uma_linha_poe_o_cursor_nela() {
    let (_, mut janela) = no_editor();
    abrir(&mut janela, "main", "main.py");
    tecla(&mut janela, Modifiers::COMMAND, Key::J);
    digitar(&mut janela, "99");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    assert!(janela.state().visao.dialogo.is_some(), "o arquivo não tem essa linha");
    tecla(&mut janela, Modifiers::COMMAND, Key::A);
    digitar(&mut janela, "3");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    janela.run_steps(3);
    assert!(janela.query_by_label_contains("Linha 3, coluna 1").is_some());
    digitar(&mut janela, "# ");
    assert!(texto(&janela).contains("\n# from controllers"), "o teclado volta para o texto");
}

#[test]
fn a_busca_no_projeto_abre_o_arquivo_na_linha_certa() {
    let (_, mut janela) = no_editor();
    tecla(&mut janela, CTRL_SHIFT, Key::F);
    digitar(&mut janela, "abrirMesa");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    esperar(&mut janela, "a busca", |s| {
        s.editor_ativo().and_then(|e| e.busca.as_ref()).is_some_and(|b| b.achados.is_some())
    });
    let nome = format!("Abrir {QML} na linha 11: return salaoController.abrirMesa(numero)");
    clicar(&mut janela, &nome);
    esperar(&mut janela, "o arquivo", com_o_arquivo(QML));
    assert!(janela.query_by_label_contains("Linha 11, coluna 1").is_some());
}

#[test]
fn page_down_e_page_up_andam_uma_tela_e_voltar_ao_editor_devolve_o_teclado() {
    let (mundo, mut janela) = no_editor();
    mundo.arquivos.mudar_por_fora("longo.txt", Some(&"linha\n".repeat(200)));
    esperar(&mut janela, "a lista", |s| {
        let arquivos = s.editor_ativo().and_then(|e| e.arquivos.as_ref());
        arquivos.is_some_and(|a| a.as_ref().is_ok_and(|a| a.iter().any(|a| a == Path::new("longo.txt"))))
    });
    abrir(&mut janela, "longo", "longo.txt");
    tecla(&mut janela, Modifiers::NONE, Key::ArrowRight);
    tecla(&mut janela, Modifiers::COMMAND, Key::Num2);
    tecla(&mut janela, Modifiers::COMMAND, Key::Num3);
    tecla(&mut janela, Modifiers::NONE, Key::PageDown);
    tecla(&mut janela, Modifiers::SHIFT, Key::PageDown);
    digitar(&mut janela, "x");
    let linhas = texto(&janela).lines().count();
    assert!((140..190).contains(&linhas), "Shift+Page Down selecionou uma tela: sobraram {linhas}");
    let onde = texto(&janela).lines().position(|l| l == "lxinha").unwrap();
    tecla(&mut janela, Modifiers::NONE, Key::PageUp);
    assert!(onde > 10 && janela.query_by_label_contains("Linha 1, coluna").is_some());
}

#[test]
fn um_arquivo_novo_nasce_aberto_e_pronto_para_escrever() {
    let (mundo, mut janela) = no_editor();
    clicar(&mut janela, "Novo arquivo…");
    digitar(&mut janela, "../fora.py");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    assert!(janela.state().visao.dialogo.is_some(), "fora do projeto não dá");
    tecla(&mut janela, Modifiers::COMMAND, Key::A);
    digitar(&mut janela, "utils/novo.py");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    esperar(&mut janela, "o arquivo", com_o_arquivo("utils/novo.py"));
    assert_eq!(mundo.arquivos.texto("utils/novo.py").as_deref(), Some(""));
    digitar(&mut janela, "x = 1");
    assert_eq!(texto(&janela), "x = 1");
}

#[test]
fn tab_recua_enter_repete_o_recuo_e_esc_devolve_o_tab_a_navegacao() {
    let (_, mut janela) = no_editor();
    abrir(&mut janela, "novoServico", "services/novoServico.py");
    tecla(&mut janela, CTRL, Key::End);
    tecla(&mut janela, Modifiers::NONE, Key::Tab);
    digitar(&mut janela, "a");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    digitar(&mut janela, "b");
    tecla(&mut janela, Modifiers::SHIFT, Key::Tab);
    assert!(texto(&janela).ends_with("pass\n    a\nb"), "{:?}", texto(&janela));
    digitar(&mut janela, "c");
    assert!(texto(&janela).ends_with("\nbc"), "o cursor acompanha a linha");
    tecla(&mut janela, Modifiers::COMMAND, Key::A);
    tecla(&mut janela, Modifiers::NONE, Key::Tab);
    assert_eq!(texto(&janela), "    class NovoServico:\n        pass\n        a\n    bc");
    tecla(&mut janela, Modifiers::COMMAND, Key::Z);
    assert!(texto(&janela).starts_with("class"));
    let antes = texto(&janela).to_owned();
    tecla(&mut janela, Modifiers::NONE, Key::Escape);
    tecla(&mut janela, Modifiers::NONE, Key::Tab);
    digitar(&mut janela, "z");
    assert_eq!(texto(&janela), antes);
}

#[test]
fn o_git_abre_no_editor_e_avisa_o_que_nao_entra_no_commit() {
    let (mundo, mut janela) = no_editor();
    mundo.arquivos.mudar_por_fora(QML, Some("\0"));
    tecla(&mut janela, Modifiers::COMMAND, Key::G);
    clicar(&mut janela, "services/novoServico.py: novo");
    clicar(&mut janela, "Abrir no editor");
    esperar(&mut janela, "o arquivo", com_o_arquivo("services/novoServico.py"));
    digitar(&mut janela, "x");
    tecla(&mut janela, Modifiers::COMMAND, Key::G);
    assert!(janela.query_by_label_contains("não entra no commit").is_some());
    clicar(&mut janela, &format!("{QML}: modificado"));
    clicar(&mut janela, "Abrir no editor");
    esperar(&mut janela, "a recusa", |s| {
        matches!(s.editor_ativo().unwrap().ativo().unwrap().estado, ppgs_aplicacao::EstadoDoDocumento::Recusado(_))
    });
    assert!(janela.query_by_label("Abrir no programa do sistema").is_some());
}

pub fn capturas(fotografar: &dyn Fn(&mut Janela, &str)) {
    for (tema, sufixo) in [(Tema::Claro, "claro"), (Tema::Escuro, "escuro")] {
        let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), tema);
        let mut janela = mundo.abrir_projeto();
        tecla(&mut janela, Modifiers::COMMAND, Key::Num3);
        fotografar(&mut janela, &format!("editor-vazio-{sufixo}"));
        abrir(&mut janela, "main", "main.py");
        digitar(&mut janela, "# novo\n");
        abrir(&mut janela, "salao controller", SALAO);
        tecla(&mut janela, Modifiers::COMMAND, Key::O);
        tecla(&mut janela, Modifiers::COMMAND, Key::A);
        tecla(&mut janela, Modifiers::NONE, Key::Backspace);
        tecla(&mut janela, Modifiers::COMMAND, Key::F);
        digitar(&mut janela, "numero");
        fotografar(&mut janela, &format!("editor-localizar-{sufixo}"));
        tecla(&mut janela, Modifiers::NONE, Key::Escape);
        tecla(&mut janela, CTRL_SHIFT, Key::F);
        tecla(&mut janela, Modifiers::COMMAND, Key::A);
        digitar(&mut janela, "abrirMesa");
        tecla(&mut janela, Modifiers::NONE, Key::Enter);
        esperar(&mut janela, "a busca", |s| {
            s.editor_ativo().and_then(|e| e.busca.as_ref()).is_some_and(|b| b.achados.is_some())
        });
        clicar(&mut janela, &format!("Abrir {QML} na linha 11: return salaoController.abrirMesa(numero)"));
        esperar(&mut janela, "o arquivo", com_o_arquivo(QML));
        fotografar(&mut janela, &format!("editor-busca-{sufixo}"));
        clicar(&mut janela, "main.py: não salvo");
        mundo.arquivos.mudar_por_fora("main.py", Some("de fora\n"));
        esperar(&mut janela, "o aviso", |s| aberto(s).is_some_and(TextoAberto::em_conflito));
        janela.set_size(egui::vec2(820.0, 560.0));
        tecla(&mut janela, Modifiers::COMMAND, Key::F);
        fotografar(&mut janela, &format!("editor-conflito-estreita-{sufixo}"));
        janela.set_size(egui::vec2(1360.0, 820.0));
        tecla(&mut janela, Modifiers::COMMAND, Key::Q);
        fotografar(&mut janela, &format!("editor-sair-{sufixo}"));
    }
}
