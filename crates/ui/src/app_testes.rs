//! A interface inteira sobre um computador falso, usada como uma pessoa usaria: pelo
//! teclado e pelos nomes acessíveis dos controles.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::Instant;

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use ppgs_aplicacao::falsos::{
    AmbientesFalsos, ArquivosFalsos, AtualizadorFalso, CenariosFalsos, GitFalso, MaquinaFalsa, PreferenciasNaMemoria,
    area,
};
use ppgs_aplicacao::motor_falso::{Falha, MotorFalso};
use ppgs_aplicacao::{FonteDeLog, ProjetoComDefeito, RepositorioDeProjetos, SituacaoDoMotor};
use ppgs_dominio::{AntesDoCommit, Estado, Execucao, ExecucaoLocal, Imagem, Limites, Observacao, Sandbox};

use super::*;

#[path = "app_testes_do_ambiente.rs"]
mod ambiente;
#[path = "app_testes_do_editor.rs"]
mod editor;

struct Projetos {
    porta: Option<u16>,
}
impl RepositorioDeProjetos for Projetos {
    fn listar(&self) -> Vec<Result<Projeto, ProjetoComDefeito>> {
        vec![Ok(Projeto {
            id: Identificador::novo("ppgs-system").unwrap(),
            nome: "PPGS System".into(),
            descricao: "Gestão da pizzaria, com malha entre as máquinas.".into(),
            raiz: "/home/voce/ppgs/PPGS-System".into(),
            imagem: Imagem { dockerfile: "/Dockerfile".into(), dependencias: Vec::new() },
            execucao: Execucao {
                comando: vec!["python".into(), "main.py".into()],
                pasta_codigo: "/app".into(),
                pasta_dados: "/dados".into(),
                ambiente: BTreeMap::from([("PIZZARIA_DADOS".into(), "/dados".into())]),
                ocultar: vec![".git".into()],
            },
            limites: Limites::default(),
            local: Some(ExecucaoLocal {
                comando: vec![".venv/bin/python".into(), "-u".into(), "main.py".into()],
                ambiente: BTreeMap::new(),
                porta: self.porta,
                observar: Observacao {
                    extensoes: vec!["py".into(), "qml".into(), "json".into()],
                    ignorar: vec![".git".into(), ".venv".into(), "pedidos".into()],
                },
            }),
            antes_do_commit: Some(AntesDoCommit {
                rotulo: "Atualizar o grafo (graphify) e incluí-lo".into(),
                comando: vec!["graphify".into(), "update".into(), ".".into()],
                incluir: vec!["graphify-out".into()],
            }),
        })]
    }
}

type Janela = Harness<'static, Gerenciador>;

/// O computador falso inteiro, para os testes mexerem nele por fora.
struct Mundo {
    motor: Arc<MotorFalso>,
    maquina: MaquinaFalsa,
    git: GitFalso,
    arquivos: ArquivosFalsos,
    preferencias: PreferenciasNaMemoria,
    atualizador: AtualizadorFalso,
    ambientes: AmbientesFalsos,
    reabrir: Arc<AtomicBool>,
    /// Onde o projeto atende no navegador, se não tiver janela própria.
    porta: Option<u16>,
}

thread_local! {
    /// O que se pediu ao sistema para abrir.
    static ABERTOS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

impl Mundo {
    fn novo(motor: Arc<MotorFalso>, tema: Tema) -> Self {
        let preferencias = PreferenciasNaMemoria::com(Preferencias { tema, ..Default::default() });
        let arquivos = ArquivosFalsos::demonstracao();
        Self {
            motor,
            maquina: MaquinaFalsa::nova(),
            git: GitFalso::novo(),
            arquivos,
            preferencias,
            atualizador: AtualizadorFalso::default(),
            ambientes: AmbientesFalsos::default(),
            reabrir: Arc::default(),
            porta: None,
        }
    }

    fn abrir(&self) -> Janela {
        let dependencias = Dependencias {
            portas: Portas {
                motor: Arc::clone(&self.motor) as Arc<dyn MotorDeSandbox>,
                projetos: Arc::new(Projetos { porta: self.porta }),
                processos: Arc::new(self.maquina.clone()),
                janelas: Arc::new(self.maquina.clone()),
                repositorios: Arc::new(self.git.clone()),
                arquivos: Arc::new(self.arquivos.clone()),
                atualizador: Arc::new(self.atualizador.clone()),
                ambientes: Arc::new(self.ambientes.clone()),
                cenarios: Arc::new(CenariosFalsos::demonstracao()),
            },
            preferencias: Box::new(self.preferencias.clone()),
            abrir: |alvo| {
                ABERTOS.with_borrow_mut(|a| a.push(alvo.to_string_lossy().into_owned()));
                Ok(())
            },
            reabrir: Arc::clone(&self.reabrir),
            demonstracao: false,
        };
        let mut janela = Harness::builder()
            .with_size(egui::vec2(1360.0, 820.0))
            .build_eframe(|cc| Gerenciador::novo(&cc.egui_ctx, dependencias));
        esperar(&mut janela, "o motor responder", |s| {
            *s.motor() != SituacaoDoMotor::Verificando && !s.projetos().is_empty()
        });
        janela
    }

    /// A janela já na aba do projeto, com o que roda na máquina conhecido.
    fn abrir_projeto(&self) -> Janela {
        let mut janela = self.abrir();
        clicar(&mut janela, "Abrir projeto");
        esperar(&mut janela, "a aba do projeto", |s| {
            s.com_janelas() && s.repositorio().is_some() && s.local(&projeto()).is_some()
        });
        janela
    }
}

fn janela(motor: &Arc<MotorFalso>, tema: Tema) -> Janela {
    Mundo::novo(Arc::clone(motor), tema).abrir()
}

fn projeto() -> Identificador {
    Identificador::novo("ppgs-system").unwrap()
}

fn no_estado(estado: Estado) -> impl Fn(&Sessao) -> bool {
    move |s| s.tarefas().next().is_none() && s.local(&projeto()).is_some_and(|l| l.estado == estado)
}

/// Inicia o projeto, põe a janela dele no workspace 3 e a fecha.
fn usar_no_workspace_3(janela: &mut Janela, mundo: &Mundo) {
    clicar(janela, "Iniciar projeto");
    esperar(janela, "o início", no_estado(Estado::Executando));
    mundo.maquina.mover_janela(area(3));
    esperar(janela, "a janela ser vista no 3", |s| {
        s.local(&projeto()).is_some_and(|l| l.registro.area == Some(area(3)))
    });
    mundo.maquina.encerrar(0);
    esperar(janela, "o fim", no_estado(Estado::Parada));
}

/// Os efeitos rodam em threads: avança quadros até a sessão chegar onde se quer.
fn esperar(janela: &mut Janela, o_que: &str, pronto: impl Fn(&Sessao) -> bool) {
    let limite = Instant::now() + Duration::from_secs(20);
    while !pronto(&janela.state().sessao) {
        assert!(Instant::now() < limite, "demorou demais: {o_que}");
        janela.step();
        std::thread::sleep(Duration::from_millis(3));
    }
    janela.run_steps(3);
}

fn digitar(janela: &mut Janela, texto: &str) {
    janela.event(egui::Event::Text(texto.into()));
    janela.run_steps(2);
}

fn tecla(janela: &mut Janela, modificadores: Modifiers, tecla: Key) {
    janela.key_press_modifiers(modificadores, tecla);
    janela.run_steps(3);
}

/// O mesmo comando pode estar no painel de ações e na tela: vale o da tela, que é
/// desenhada depois.
fn clicar(janela: &mut Janela, nome: &str) {
    janela.get_all_by_label(nome).last().unwrap().click();
    janela.run_steps(3);
}

fn rodando(quantas: usize) -> impl Fn(&Sessao) -> bool {
    move |s| s.tarefas().next().is_none() && s.ativo().is_some_and(|a| a.em_execucao() == quantas)
}

/// Cria um sandbox com três instâncias sem tocar no mouse.
fn criar_tres(janela: &mut Janela) {
    tecla(janela, Modifiers::COMMAND, Key::K);
    digitar(janela, "novo sandbox");
    tecla(janela, Modifiers::NONE, Key::Enter);
    clicar(janela, "Mais uma instância");
    clicar(janela, "Mais uma instância");
    clicar(janela, "Criar");
}

#[test]
fn da_para_criar_um_sandbox_so_com_o_teclado_pela_paleta() {
    let mut janela = janela(&Arc::new(MotorFalso::novo()), Tema::Claro);
    tecla(&mut janela, Modifiers::COMMAND, Key::K);
    digitar(&mut janela, "novo sand");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    assert!(matches!(janela.state().visao.dialogo, Some(Dialogo::NovoSandbox(_))));
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    esperar(&mut janela, "a instância subir", rodando(1));
    assert!(janela.query_by_label("maquina-a: Em execução").is_some());
}

#[test]
fn o_fluxo_completo_criar_ver_log_parar_e_remover() {
    let motor = Arc::new(MotorFalso::novo());
    let mut janela = janela(&motor, Tema::Claro);
    criar_tres(&mut janela);
    esperar(&mut janela, "as três instâncias", rodando(3));

    clicar(&mut janela, "Ver logs: maquina-b");
    let (alvo, _) = janela.state().sessao.selecionada().unwrap();
    let alvo = alvo.clone();
    assert_eq!(alvo.nome.como_str(), "maquina-b");
    // O acompanhamento começa numa thread: escreve até aparecer.
    let escritor = Arc::clone(&motor);
    esperar(&mut janela, "a linha no log", |s| {
        escritor.escrever(&alvo, "Comanda nº 7 impressa");
        s.log(&FonteDeLog::Instancia(alvo.clone())).is_some_and(|b| !b.linhas().is_empty())
    });
    assert!(janela.query_all_by_label_contains("Comanda nº 7 impressa").next().is_some());

    tecla(&mut janela, Modifiers::COMMAND, Key::Num1);
    clicar(&mut janela, "Parar instância: maquina-b");
    esperar(&mut janela, "a parada", rodando(2));

    let Sandbox { id, .. } = janela.state().sessao.ativo().unwrap().clone();
    janela.state_mut().comandar(&egui::Context::default(), IdComando::RemoverSandbox);
    janela.run_steps(3);
    clicar(&mut janela, "Cancelar");
    assert!(janela.state().sessao.sandbox(&id).is_some(), "cancelar não pode remover");
    janela.state_mut().comandar(&egui::Context::default(), IdComando::RemoverSandbox);
    janela.run_steps(3);
    clicar(&mut janela, "Remover");
    esperar(&mut janela, "a remoção", |s| s.sandbox(&id).is_none());
    assert!(janela.query_by_label("Projetos").is_some(), "sem sandbox aberto, volta ao início");
}

#[test]
fn enter_nao_confirma_a_remocao() {
    let mut janela = janela(&Arc::new(MotorFalso::novo()), Tema::Claro);
    criar_tres(&mut janela);
    esperar(&mut janela, "as três instâncias", rodando(3));
    janela.state_mut().comandar(&egui::Context::default(), IdComando::RemoverSandbox);
    janela.run_steps(3);
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    assert!(janela.state().sessao.tarefas().next().is_none());
    assert!(matches!(janela.state().visao.dialogo, Some(Dialogo::RemoverSandbox(_))));
}

#[test]
fn sem_docker_a_tela_diz_o_que_fazer_e_o_botao_explica_por_que_nao_pode() {
    let motor = Arc::new(MotorFalso::novo());
    motor.falhar_em(Falha::Verificar);
    let mut janela = janela(&motor, Tema::Claro);
    assert!(janela.query_by_label("Os sandboxes precisam do Docker").is_some());
    let SituacaoDoMotor::Indisponivel(motivo) = janela.state().sessao.motor().clone() else { panic!() };
    let botao = janela.get_by_label("Criar sandbox");
    assert!(botao.accesskit_node().is_disabled());
    assert_eq!(botao.accesskit_node().data().description(), Some(motivo.as_str()));

    clicar(&mut janela, "Verificar de novo");
    esperar(&mut janela, "o motor voltar", |s| matches!(s.motor(), SituacaoDoMotor::Disponivel(_)));
    assert!(!janela.get_by_label("Criar sandbox").accesskit_node().is_disabled());
}

#[test]
fn uma_instancia_que_cai_avisa_e_o_aviso_fica_ate_ser_dispensado() {
    let motor = Arc::new(MotorFalso::novo());
    let mut janela = janela(&motor, Tema::Claro);
    criar_tres(&mut janela);
    esperar(&mut janela, "as três instâncias", rodando(3));
    let sandbox = janela.state().sessao.ativo().unwrap().clone();
    motor.derrubar(&sandbox.referencia(&sandbox.instancias[0].nome), 139);
    esperar(&mut janela, "a queda", |s| s.ativo().is_some_and(|a| a.com_falha() == 1));
    assert_eq!(janela.state().sessao.ativo().unwrap().instancias[0].estado, Estado::Falhou { codigo: 139 });
    let caiu = "maquina-a de ppgs-system-1 caiu com código 139";
    janela.input_mut().time = Some(1e6);
    janela.run_steps(3);
    assert!(janela.query_by_label(caiu).is_some());
}

#[test]
fn enquanto_se_digita_as_teclas_soltas_sao_do_texto() {
    let mut janela = janela(&Arc::new(MotorFalso::novo()), Tema::Claro);
    tecla(&mut janela, Modifiers::COMMAND, Key::K);
    tecla(&mut janela, Modifiers::COMMAND, Key::B);
    assert!(janela.state().visao.acoes, "com a paleta aberta, os outros atalhos esperam");
    tecla(&mut janela, Modifiers::NONE, Key::Escape);
    assert!(janela.state().visao.paleta.is_none());
    tecla(&mut janela, Modifiers::COMMAND, Key::B);
    assert!(!janela.state().visao.acoes);
}

#[test]
fn trocar_o_tema_vale_na_hora_e_fica_guardado() {
    let mut janela = janela(&Arc::new(MotorFalso::novo()), Tema::Claro);
    clicar(&mut janela, "Trocar o tema");
    assert!(tema::Tokens::de(&janela.ctx).escuro);
    assert_eq!(janela.state().preferencias.ler().tema, Tema::Escuro);
}

#[test]
fn um_site_se_abre_no_navegador_e_nao_fala_em_workspace() {
    let mut mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    mundo.porta = Some(5173);
    let mut janela = mundo.abrir_projeto();
    assert!(janela.query_by_label("Ao iniciar, abrir no").is_none());
    let botao = janela.get_all_by_label("Abrir no navegador").last().unwrap();
    assert!(botao.accesskit_node().is_disabled());
    assert_eq!(botao.accesskit_node().data().description(), Some("Inicie o projeto primeiro"));

    clicar(&mut janela, "Iniciar projeto");
    esperar(&mut janela, "o início", no_estado(Estado::Executando));
    clicar(&mut janela, "Abrir no navegador");
    assert_eq!(ABERTOS.take(), ["http://localhost:5173"]);
}

#[test]
fn ao_iniciar_de_novo_pergunta_onde_abrir_e_a_resposta_so_vale_desta_vez() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    let mut janela = mundo.abrir_projeto();
    usar_no_workspace_3(&mut janela, &mundo);

    clicar(&mut janela, "Iniciar projeto");
    assert!(janela.query_by_label("Abrir onde estava?").is_some());
    assert_eq!(mundo.maquina.inicios(), 1, "nada começa antes da resposta");
    tecla(&mut janela, Modifiers::NONE, Key::Escape);
    assert!(janela.state().visao.dialogo.is_none());
    assert_eq!(mundo.maquina.inicios(), 1, "Esc desiste de iniciar");

    clicar(&mut janela, "Iniciar projeto");
    clicar(&mut janela, "Abrir no workspace 3");
    esperar(&mut janela, "o início", no_estado(Estado::Executando));
    let maquina = mundo.maquina.clone();
    esperar(&mut janela, "a janela ir para o 3", |_| maquina.janela() == Some(area(3)));
    mundo.maquina.encerrar(0);
    esperar(&mut janela, "o fim", no_estado(Estado::Parada));

    clicar(&mut janela, "Iniciar projeto");
    assert!(janela.query_by_label("Abrir onde estava?").is_some(), "sem a caixa marcada, pergunta de novo");
}

#[test]
fn com_a_caixa_marcada_o_popup_nao_aparece_mais_nem_em_outra_sessao() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    let mut janela = mundo.abrir_projeto();
    usar_no_workspace_3(&mut janela, &mundo);
    clicar(&mut janela, "Iniciar projeto");
    clicar(&mut janela, "Lembrar minha escolha e não perguntar de novo");
    clicar(&mut janela, "Abrir aqui");
    esperar(&mut janela, "o início", no_estado(Estado::Executando));
    assert_eq!(mundo.maquina.janela(), Some(area(1)));
    assert_eq!(mundo.preferencias.ler().local(&projeto()).ao_iniciar, OndeAbrir::Atual);
    mundo.maquina.encerrar(0);
    esperar(&mut janela, "o fim", no_estado(Estado::Parada));
    drop(janela);

    let mut outra = mundo.abrir_projeto();
    clicar(&mut outra, "Iniciar projeto");
    assert!(outra.state().visao.dialogo.is_none());
    esperar(&mut outra, "o início", no_estado(Estado::Executando));

    // E dá para voltar atrás.
    clicar(&mut outra, "Perguntar");
    assert_eq!(mundo.preferencias.ler().local(&projeto()).ao_iniciar, OndeAbrir::Perguntar);
}

#[test]
fn a_janela_reaberta_reencontra_o_que_ja_rodava() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    let mut janela = mundo.abrir_projeto();
    clicar(&mut janela, "Iniciar projeto");
    esperar(&mut janela, "o início", no_estado(Estado::Executando));
    drop(janela);
    let mut outra = mundo.abrir_projeto();
    esperar(&mut outra, "reencontrar", no_estado(Estado::Executando));
    clicar(&mut outra, "Parar projeto");
    esperar(&mut outra, "a parada", no_estado(Estado::Parada));
    assert_eq!(mundo.maquina.inicios(), 1);
}

#[test]
fn um_arquivo_alterado_reinicia_e_desmarcar_a_caixa_desliga_isso() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    let mut janela = mundo.abrir_projeto();
    clicar(&mut janela, "Iniciar projeto");
    esperar(&mut janela, "o início", no_estado(Estado::Executando));
    let maquina = mundo.maquina.clone();
    let limite = Instant::now() + Duration::from_secs(20);
    // A primeira varredura só conhece a árvore: edita até uma mudança ser vista.
    while maquina.inicios() < 2 {
        assert!(Instant::now() < limite, "nunca reiniciou");
        maquina.editar("main.py");
        let ate = Instant::now() + Duration::from_millis(1800);
        while Instant::now() < ate && maquina.inicios() < 2 {
            janela.step();
            std::thread::sleep(Duration::from_millis(3));
        }
    }
    esperar(&mut janela, "o reinício", no_estado(Estado::Executando));

    clicar(&mut janela, "Reiniciar quando um arquivo do projeto mudar");
    assert!(!mundo.preferencias.ler().local(&projeto()).reinicio_automatico);
    let antes = maquina.inicios();
    maquina.editar("main.py");
    let ate = Instant::now() + Duration::from_millis(1800);
    while Instant::now() < ate {
        janela.step();
        std::thread::sleep(Duration::from_millis(3));
    }
    assert_eq!(maquina.inicios(), antes);
}

#[test]
fn as_acoes_do_git_so_aparecem_ao_clicar_no_git() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    let mut janela = mundo.abrir_projeto();
    let aberto = |janela: &Janela| janela.get_all_by_label("Git").last().unwrap().accesskit_node().data().is_expanded();
    assert_eq!(aberto(&janela), Some(false));
    assert!(janela.query_by_label("Guardar alterações…").is_none());
    assert!(janela.query_by_label("Salvar arquivo").is_some(), "os outros grupos continuam à vista");

    clicar(&mut janela, "Git");
    assert_eq!(aberto(&janela), Some(true));
    clicar(&mut janela, "Nova branch…");
    assert!(matches!(janela.state().visao.dialogo, Some(Dialogo::NovaBranch(_))));
    tecla(&mut janela, Modifiers::NONE, Key::Escape);

    // Também pelo teclado.
    janela.get_all_by_label("Git").last().unwrap().focus();
    janela.run_steps(2);
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    assert_eq!(aberto(&janela), Some(false));
    assert!(janela.query_by_label("Guardar alterações…").is_none());
}

#[test]
fn da_para_preparar_escrever_e_fazer_um_commit() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    let mut janela = mundo.abrir_projeto();
    tecla(&mut janela, Modifiers::COMMAND, Key::G);
    let botao = janela.get_all_by_label("Fazer commit").last().unwrap();
    assert_eq!(botao.accesskit_node().data().description(), Some("Escreva a mensagem do commit"));

    clicar(&mut janela, "Pôr na fila: services/novoServico.py");
    esperar(&mut janela, "a fila", |s| s.repositorio().is_some_and(|r| r.na_fila().count() == 2));
    clicar(&mut janela, "services/novoServico.py: novo");
    esperar(&mut janela, "a diferença", |s| {
        s.git(&projeto()).and_then(|g| g.diferenca.as_ref()).is_some_and(|d| d.texto.is_some())
    });
    assert!(janela.query_by_label("+linha de agora").is_some());

    // Sem mensagem, o atalho leva até onde ela se escreve.
    tecla(&mut janela, Modifiers::COMMAND, Key::Enter);
    digitar(&mut janela, "Novo serviço");
    tecla(&mut janela, Modifiers::COMMAND, Key::Enter);
    esperar(&mut janela, "o commit", |s| s.git(&projeto()).is_some_and(|g| g.commits_feitos == 1));
    esperar(&mut janela, "a releitura", |s| s.repositorio().is_some_and(|r| r.na_fila().count() == 0));
    assert_eq!(mundo.git.agora().commits[0].assunto, "Novo serviço");
    let vazia = OperacaoGit::Commit { mensagem: String::new(), preparo: true };
    assert_eq!(janela.state().visao.git.commit(&janela.state().sessao), vazia, "a mensagem já foi usada");
}

#[test]
fn descartar_pede_confirmacao_e_enter_nao_confirma() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    let mut janela = mundo.abrir_projeto();
    tecla(&mut janela, Modifiers::COMMAND, Key::G);
    let descartar = "Descartar as alterações: qml/pages/salao/Salao.qml";
    clicar(&mut janela, descartar);
    tecla(&mut janela, Modifiers::NONE, Key::Tab);
    tecla(&mut janela, Modifiers::NONE, Key::Escape);
    clicar(&mut janela, descartar);
    assert!(matches!(janela.state().visao.dialogo, Some(Dialogo::ConfirmarGit(_))));
    assert_eq!(mundo.git.agora().arquivos.len(), 3);
    clicar(&mut janela, "Descartar");
    esperar(&mut janela, "o descarte", |s| s.repositorio().is_some_and(|r| r.arquivos.len() == 2));
}

#[test]
fn so_apagar_uma_branch_nao_mesclada_pede_confirmacao() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    let mut janela = mundo.abrir_projeto();
    tecla(&mut janela, Modifiers::COMMAND, Key::G);
    clicar(&mut janela, "Branches");
    clicar(&mut janela, "Apagar a branch: mesas-no-mapa");
    assert!(janela.query_by_label("Apagar a branch mesas-no-mapa?").is_some());
    clicar(&mut janela, "Cancelar");

    clicar(&mut janela, "Mesclar na branch atual: mesas-no-mapa");
    esperar(&mut janela, "o merge", |s| {
        s.tarefas().next().is_none()
            && s.repositorio().is_some_and(|r| r.branches.iter().any(|b| b.nome == "mesas-no-mapa" && b.mesclada))
    });
    clicar(&mut janela, "Apagar a branch: mesas-no-mapa");
    esperar(&mut janela, "a remoção", |s| {
        s.repositorio().is_some_and(|r| !r.branches.iter().any(|b| b.nome == "mesas-no-mapa"))
    });
}

#[test]
fn criar_uma_branch_so_com_o_teclado() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    let mut janela = mundo.abrir_projeto();
    tecla(&mut janela, Modifiers::COMMAND, Key::K);
    digitar(&mut janela, "nova branch");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    digitar(&mut janela, "tela-nova");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    esperar(&mut janela, "a branch", |s| s.repositorio().is_some_and(|r| r.branch.as_deref() == Some("tela-nova")));
}

#[test]
fn com_a_senha_da_chave_ssh_a_operacao_segue_sozinha() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    mundo.git.trancar_chave("pizza quente");
    let mut janela = mundo.abrir_projeto();
    tecla(&mut janela, Modifiers::COMMAND, Key::G);
    clicar(&mut janela, "Enviar ao remoto");
    esperar(&mut janela, "o pedido", |s| s.pedido_de_senha().is_some());
    janela.get_by_label("/home/voce/.ssh/id_ed25519");

    digitar(&mut janela, "errada");
    assert!(janela.query_by_value("errada").is_none(), "a senha não pode aparecer");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    esperar(&mut janela, "a recusa", |s| s.pedido_de_senha().is_some_and(|p| p.recusada && !p.conferindo));
    janela.get_by_label("Senha incorreta. Tente de novo.");

    digitar(&mut janela, "pizza quente");
    tecla(&mut janela, Modifiers::NONE, Key::Enter);
    esperar(&mut janela, "o envio", |s| {
        s.tarefas().next().is_none() && s.repositorio().is_some_and(|r| r.adiante == 0)
    });
    assert!(janela.query_by_label("Senha da chave SSH").is_none(), "o pop-up some");
    assert!(janela.state().visao.senha.is_empty());
}

#[test]
fn esc_no_pedido_de_senha_desiste_so_daquela_operacao() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    mundo.git.trancar_chave("x");
    let mut janela = mundo.abrir_projeto();
    tecla(&mut janela, Modifiers::COMMAND, Key::G);
    clicar(&mut janela, "Enviar ao remoto");
    esperar(&mut janela, "o pedido", |s| s.pedido_de_senha().is_some());
    digitar(&mut janela, "metade");
    tecla(&mut janela, Modifiers::NONE, Key::Escape);
    esperar(&mut janela, "a desistência", |s| s.pedido_de_senha().is_none() && s.tarefas().next().is_none());
    assert_eq!(mundo.git.agora().adiante, 1, "nada foi enviado");
    assert!(janela.state().visao.senha.is_empty(), "o que se digitou não fica");
    clicar(&mut janela, "Enviar ao remoto");
    esperar(&mut janela, "o pedido de novo", |s| s.pedido_de_senha().is_some());
}

/// O gerenciador aberto com uma versão nova esperando, já com o convite na tela.
fn com_versao_nova(tema: Tema) -> (Mundo, Janela) {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), tema);
    mundo.atualizador.publicar("v2");
    let mut janela = mundo.abrir();
    esperar(&mut janela, "a versão nova", Sessao::tem_atualizacao);
    assert!(janela.query_by_label("Atualizar o gerenciador?").is_some(), "o convite aparece sozinho");
    (mundo, janela)
}

/// Se a janela pediu para fechar no último quadro.
fn fechando(janela: &Janela) -> bool {
    let saida = janela.output().viewport_output.get(&egui::ViewportId::ROOT);
    saida.is_some_and(|v| v.commands.contains(&egui::ViewportCommand::Close))
}

#[test]
fn aceitar_a_atualizacao_mostra_o_progresso_na_mesma_janela_e_reabre() {
    let (mundo, mut janela) = com_versao_nova(Tema::Claro);
    mundo.atualizador.segurar(true);
    clicar(&mut janela, "Atualizar e reiniciar");
    esperar(
        &mut janela,
        "o progresso",
        |s| matches!(s.atualizacao(), Atualizacao::EmAndamento { avanco, .. } if avanco.fracao > 0.0),
    );
    let barra = janela.get_by_label("Compilando ppgs-ui: 40%");
    assert_eq!(barra.accesskit_node().data().numeric_value().map(f64::round), Some(40.0));
    tecla(&mut janela, Modifiers::NONE, Key::Escape);
    assert!(janela.query_by_label("Compilando ppgs-ui: 40%").is_some(), "Esc não esconde o que está em curso");
    assert!(!mundo.reabrir.load(Ordering::Acquire));

    mundo.atualizador.segurar(false);
    let limite = Instant::now() + Duration::from_secs(20);
    while !fechando(&janela) {
        assert!(Instant::now() < limite, "a janela nunca fechou");
        janela.step();
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!(mundo.reabrir.load(Ordering::Acquire), "quem abriu a janela precisa abrir a versão nova");
}

#[test]
fn deixar_a_atualizacao_para_depois_mantem_um_botao_e_nao_pergunta_de_novo() {
    let (mundo, mut janela) = com_versao_nova(Tema::Claro);
    clicar(&mut janela, "Depois");
    mundo.atualizador.publicar("v3");
    tecla(&mut janela, Modifiers::NONE, Key::F5);
    esperar(&mut janela, "a outra versão", |s| *s.atualizacao() == Atualizacao::Disponivel("v3".into()));
    assert!(janela.state().visao.dialogo.is_none());
    clicar(&mut janela, "Atualizar o gerenciador…");
    assert!(janela.query_by_label("Atualizar o gerenciador?").is_some());

    mundo.atualizador.segurar(true);
    clicar(&mut janela, "Atualizar e reiniciar");
    clicar(&mut janela, "Cancelar");
    assert!(janela.state().visao.dialogo.is_none());
    assert_eq!(mundo.atualizador.instaladas(), 0);
    assert!(janela.query_by_label("Atualizar o gerenciador…").is_some(), "dá para mudar de ideia");
}

#[test]
fn se_a_atualizacao_falhar_a_janela_diz_por_que_e_deixa_tentar_de_novo() {
    let (mundo, mut janela) = com_versao_nova(Tema::Claro);
    mundo.atualizador.falhar(Some("error: falta um ;"));
    clicar(&mut janela, "Atualizar e reiniciar");
    esperar(&mut janela, "a falha", |s| matches!(s.atualizacao(), Atualizacao::Falhou { .. }));
    assert!(janela.query_by_label("Não foi possível atualizar").is_some());
    assert!(janela.query_all_by_label_contains("falta um ;").next().is_some());
    assert!(!mundo.reabrir.load(Ordering::Acquire), "a versão aberta continua");
    mundo.atualizador.falhar(None);
    clicar(&mut janela, "Tentar de novo");
    esperar(&mut janela, "a instalação", Sessao::pode_reabrir);
}

#[test]
fn o_convite_para_atualizar_espera_quem_esta_escrevendo() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    let mut janela = mundo.abrir();
    tecla(&mut janela, Modifiers::COMMAND, Key::K);
    digitar(&mut janela, "ver");
    mundo.atualizador.publicar("v2");
    let efeitos = janela.state().sessao.procurar_atualizacao();
    janela.state().realizar(efeitos);
    esperar(&mut janela, "a versão nova", Sessao::tem_atualizacao);
    assert!(janela.state().visao.dialogo.is_none());
    tecla(&mut janela, Modifiers::NONE, Key::Escape);
    janela.run_steps(3);
    assert!(janela.query_by_label("Atualizar o gerenciador?").is_some());
}

/// Arrasta por cima de um texto, aperta Ctrl+C e devolve o que foi copiado.
fn copiar_arrastando(janela: &mut Janela, trecho: &str) -> Option<String> {
    let area = janela.get_all_by_label_contains(trecho).last().unwrap().rect();
    let (inicio, fim) = (area.left_center() + egui::vec2(1.0, 0.0), area.right_center() - egui::vec2(1.0, 0.0));
    let botao = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    for evento in [egui::Event::PointerMoved(inicio), botao(inicio, true)] {
        janela.event(evento);
        janela.step();
    }
    for parte in [0.3, 0.6, 1.0] {
        janela.event(egui::Event::PointerMoved(inicio.lerp(fim, parte)));
        janela.step();
    }
    janela.event(botao(fim, false));
    janela.step();
    janela.event(egui::Event::Copy);
    janela.step();
    janela.output().platform_output.commands.iter().find_map(|comando| match comando {
        egui::OutputCommand::CopyText(texto) => Some(texto.clone()),
        _ => None,
    })
}

#[test]
fn da_para_selecionar_e_copiar_o_log_os_avisos_e_os_detalhes() {
    let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), Tema::Claro);
    let mut janela = mundo.abrir_projeto();
    mundo.maquina.falhar("a porta 8080 já está em uso");
    clicar(&mut janela, "Iniciar projeto");
    esperar(&mut janela, "a falha", |s| s.tarefas().next().is_none());
    assert!(copiar_arrastando(&mut janela, "porta 8080").is_some_and(|t| t.contains("porta 8080")), "o aviso");
    clicar(&mut janela, "Iniciar projeto");
    esperar(&mut janela, "o início", no_estado(Estado::Executando));
    mundo.maquina.escrever("Traceback: linha 42");
    esperar(&mut janela, "a linha", |s| {
        s.fonte().and_then(|f| s.log(&f)).is_some_and(|b| b.linhas().iter().any(|l| l.texto.contains("linha 42")))
    });
    assert!(copiar_arrastando(&mut janela, "linha 42").is_some_and(|t| t.contains("linha 42")), "o log");
    assert!(copiar_arrastando(&mut janela, "/ppgs/PPGS-System").is_some_and(|t| t.contains("PPGS-System")), "a pasta");
    tecla(&mut janela, Modifiers::COMMAND, Key::G);
    clicar(&mut janela, "qml/pages/salao/Salao.qml: modificado");
    esperar(&mut janela, "a diferença", |s| {
        s.git(&projeto()).and_then(|g| g.diferenca.as_ref()).is_some_and(|d| d.texto.is_some())
    });
    assert!(
        copiar_arrastando(&mut janela, "+linha de agora").is_some_and(|t| t.contains("linha de agora")),
        "a diferença"
    );
    clicar(&mut janela, "Histórico");
    assert!(copiar_arrastando(&mut janela, "861f90b").is_some_and(|t| t.contains("861f90")), "o hash do commit");
}

/// Gera as imagens das telas em `target/capturas`, para conferir o visual:
/// `cargo test -p ppgs-ui capturas -- --ignored`. Precisa de uma GPU (ou do lavapipe).
#[test]
#[ignore = "gera imagens para conferência humana"]
fn capturas() {
    let pasta = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/capturas");
    std::fs::create_dir_all(&pasta).unwrap();
    let fotografar = |janela: &mut Janela, nome: &str| {
        janela.remove_cursor();
        janela.run_steps(20);
        janela.render().unwrap().save(pasta.join(format!("{nome}.png"))).unwrap();
    };
    for (tema, sufixo) in [(Tema::Claro, "claro"), (Tema::Escuro, "escuro")] {
        let motor = Arc::new(MotorFalso::demonstracao());
        let mut janela = janela(&motor, tema);
        fotografar(&mut janela, &format!("inicio-{sufixo}"));
        tecla(&mut janela, Modifiers::COMMAND, Key::N);
        fotografar(&mut janela, &format!("novo-sandbox-{sufixo}"));
        tecla(&mut janela, Modifiers::NONE, Key::Escape);
        criar_tres(&mut janela);
        esperar(&mut janela, "a criação começar", |s| s.ativo().is_some_and(|a| a.em_execucao() == 1));
        fotografar(&mut janela, &format!("criando-{sufixo}"));
        esperar(&mut janela, "as três instâncias", rodando(3));
        let sandbox = janela.state().sessao.ativo().unwrap().clone();
        motor.derrubar(&sandbox.referencia(&sandbox.instancias[2].nome), 1);
        esperar(&mut janela, "a queda", |s| s.ativo().is_some_and(|a| a.com_falha() == 1));
        fotografar(&mut janela, &format!("instancias-{sufixo}"));
        tecla(&mut janela, Modifiers::COMMAND, Key::L);
        esperar(&mut janela, "o log encher", |s| {
            s.fonte().and_then(|f| s.log(&f)).is_some_and(|b| b.linhas().len() > 8)
        });
        fotografar(&mut janela, &format!("logs-{sufixo}"));
        tecla(&mut janela, Modifiers::COMMAND, Key::K);
        digitar(&mut janela, "inst");
        fotografar(&mut janela, &format!("paleta-{sufixo}"));
        tecla(&mut janela, Modifiers::NONE, Key::Escape);
        janela.state_mut().comandar(&egui::Context::default(), IdComando::RemoverSandbox);
        fotografar(&mut janela, &format!("remover-{sufixo}"));
    }
    for (tema, sufixo) in [(Tema::Claro, "claro"), (Tema::Escuro, "escuro")] {
        let mundo = Mundo::novo(Arc::new(MotorFalso::novo()), tema);
        let mut janela = mundo.abrir_projeto();
        usar_no_workspace_3(&mut janela, &mundo);
        clicar(&mut janela, "Iniciar projeto");
        fotografar(&mut janela, &format!("onde-abrir-{sufixo}"));
        clicar(&mut janela, "Abrir no workspace 3");
        esperar(&mut janela, "o início", no_estado(Estado::Executando));
        mundo.maquina.escrever("[startup] tempo total até a janela: 1840ms");
        fotografar(&mut janela, &format!("execucao-{sufixo}"));
        clicar(&mut janela, "Git");
        fotografar(&mut janela, &format!("acoes-do-git-{sufixo}"));
        clicar(&mut janela, "Git");
        tecla(&mut janela, Modifiers::COMMAND, Key::G);
        clicar(&mut janela, "qml/pages/salao/Salao.qml: modificado");
        esperar(&mut janela, "a diferença", |s| {
            s.git(&projeto()).and_then(|g| g.diferenca.as_ref()).is_some_and(|d| d.texto.is_some())
        });
        fotografar(&mut janela, &format!("git-alteracoes-{sufixo}"));
        for (secao, nome) in [("Branches", "branches"), ("Histórico", "historico"), ("Guardados (1)", "guardados")] {
            clicar(&mut janela, secao);
            fotografar(&mut janela, &format!("git-{nome}-{sufixo}"));
        }
        clicar(&mut janela, "Alterações (3)");
        clicar(&mut janela, "Descartar as alterações: services/novoServico.py");
        fotografar(&mut janela, &format!("git-descartar-{sufixo}"));
        tecla(&mut janela, Modifiers::NONE, Key::Escape);
        mundo.git.trancar_chave("certa");
        clicar(&mut janela, "Enviar ao remoto");
        esperar(&mut janela, "o pedido", |s| s.pedido_de_senha().is_some());
        digitar(&mut janela, "errada");
        tecla(&mut janela, Modifiers::NONE, Key::Enter);
        esperar(&mut janela, "a recusa", |s| s.pedido_de_senha().is_some_and(|p| p.recusada));
        digitar(&mut janela, "outra senha");
        fotografar(&mut janela, &format!("senha-{sufixo}"));
    }
    for (tema, sufixo) in [(Tema::Claro, "claro"), (Tema::Escuro, "escuro")] {
        let (mundo, mut janela) = com_versao_nova(tema);
        fotografar(&mut janela, &format!("atualizar-{sufixo}"));
        mundo.atualizador.segurar(true);
        clicar(&mut janela, "Atualizar e reiniciar");
        fotografar(&mut janela, &format!("atualizando-{sufixo}"));
        let erro = "error[E0425]: cannot find value `cena` in this scope\n  --> crates/ui/src/app.rs:42:9\n   |\n\
                    42 |         cena.pedir();\n   |         ^^^^ not found in this scope";
        mundo.atualizador.falhar(Some(erro));
        mundo.atualizador.segurar(false);
        esperar(&mut janela, "a falha", |s| matches!(s.atualizacao(), Atualizacao::Falhou { .. }));
        fotografar(&mut janela, &format!("atualizacao-falhou-{sufixo}"));
        clicar(&mut janela, "Fechar");
        fotografar(&mut janela, &format!("atualizacao-depois-{sufixo}"));
    }
    editor::capturas(&fotografar);
    ambiente::capturas(&fotografar);
    let motor = Arc::new(MotorFalso::novo());
    motor.falhar_em(Falha::Verificar);
    let mut sem_docker = janela(&motor, Tema::Claro);
    sem_docker.set_size(egui::vec2(900.0, 620.0));
    fotografar(&mut sem_docker, "sem-docker-estreita");
}
