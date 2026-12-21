use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use ppgs_dominio::{Acao, AreaDeTrabalho, Consulta, OndeAbrir, OperacaoGit, Palco, Passo, Rede};

use super::*;
use crate::falsos::{
    AmbientesFalsos, ArquivosFalsos, AtualizadorFalso, CenariosFalsos, GitFalso, MaquinaFalsa, area, projeto,
};
use crate::motor_falso::{Falha, MotorFalso};
use crate::portas::{Portas, ProcessosLocais, RepositorioDeProjetos};
use crate::{ErroDoMotor, Executor};

struct UmProjeto;
impl RepositorioDeProjetos for UmProjeto {
    fn listar(&self) -> Vec<Result<Projeto, ProjetoComDefeito>> {
        vec![Ok(projeto())]
    }
}

/// Um cenário de um passo, que espera um texto no log por muito tempo.
fn cenario(nome: &str, texto: &str) -> Cenario {
    let acao = Acao::EsperarLog { texto: texto.into(), em: None };
    Cenario {
        id: Identificador::novo(nome).unwrap(),
        nome: nome.into(),
        palco: Palco::Sandbox { projeto: projeto().id, instancias: 1, rede: Rede::Isolada },
        manter: false,
        passos: vec![Passo { nome: "espera".into(), acao, limite: Duration::from_secs(60) }],
    }
}

/// A sessão ligada a um executor de verdade sobre o motor falso, como na GUI.
struct Bancada {
    sessao: Sessao,
    executor: Executor,
    eventos: Receiver<Evento>,
    motor: MotorFalso,
    maquina: MaquinaFalsa,
    git: GitFalso,
    arquivos: ArquivosFalsos,
    atualizador: AtualizadorFalso,
}

impl Bancada {
    fn nova() -> Self {
        Self::com(MotorFalso::novo(), MaquinaFalsa::nova())
    }

    fn com(motor: MotorFalso, maquina: MaquinaFalsa) -> Self {
        let git = GitFalso::novo();
        let arquivos = ArquivosFalsos::com(&[("a.py", "um\n"), ("b.py", "dois\n")]);
        let atualizador = AtualizadorFalso::default();
        let portas = Portas {
            motor: Arc::new(motor.clone()),
            projetos: Arc::new(UmProjeto),
            processos: Arc::new(maquina.clone()),
            janelas: Arc::new(maquina.clone()),
            repositorios: Arc::new(git.clone()),
            arquivos: Arc::new(arquivos.clone()),
            atualizador: Arc::new(atualizador.clone()),
            ambientes: Arc::new(AmbientesFalsos::default()),
            cenarios: Arc::new(CenariosFalsos::com(vec![cenario("passa", "no ar"), cenario("espera", "nunca vem")])),
        };
        let (executor, eventos) = Executor::novo(portas, || {});
        let sessao = Sessao::default();
        sessao.iniciar().into_iter().for_each(|e| executor.executar(e));
        let mut bancada = Self { sessao, executor, eventos, motor, maquina, git, arquivos, atualizador };
        bancada.ate("motor e projetos", |s| *s.motor() != SituacaoDoMotor::Verificando && !s.projetos().is_empty());
        bancada
    }

    fn ate(&mut self, o_que: &str, pronto: impl Fn(&Sessao) -> bool) {
        let limite = Instant::now() + Duration::from_secs(10);
        while !pronto(&self.sessao) {
            let resta = limite.saturating_duration_since(Instant::now());
            let evento = self.eventos.recv_timeout(resta).unwrap_or_else(|_| panic!("nunca aconteceu: {o_que}"));
            self.sessao.aplicar(evento).into_iter().for_each(|e| self.executor.executar(e));
        }
    }

    fn comando(&mut self, id: IdComando) {
        self.sessao.executar(id).into_iter().for_each(|e| self.executor.executar(e));
    }

    fn com_sandbox(quantidade: usize) -> Self {
        let mut bancada = Self::nova();
        bancada.criar(quantidade);
        bancada
            .ate("sandbox no ar", |s| s.tarefas.is_empty() && s.ativo().is_some_and(|a| a.em_execucao() == quantidade));
        bancada
    }

    fn criar(&mut self, quantidade: usize) {
        let pedido = PedidoDeSandbox { projeto: projeto().id, quantidade, rede: Rede::Isolada };
        self.sessao.criar_sandbox(pedido).into_iter().for_each(|e| self.executor.executar(e));
    }

    fn realizar(&mut self, efeitos: Vec<Efeito>) {
        efeitos.into_iter().for_each(|e| self.executor.executar(e));
    }

    /// Com a aba do projeto aberta e o repositório lido.
    fn com_projeto(maquina: MaquinaFalsa) -> Self {
        let mut b = Self::com(MotorFalso::novo(), maquina);
        let efeitos = b.sessao.abrir_projeto(&projeto().id);
        b.realizar(efeitos);
        b.ate("ler o repositório e olhar o processo", |s| {
            s.repositorio().is_some() && s.com_janelas() && s.local(&projeto().id).is_some()
        });
        b
    }

    fn iniciar_local(&mut self) {
        self.comando(IdComando::IniciarLocal);
        self.ate("o projeto rodar", local_em(Estado::Executando));
    }

    fn operar(&mut self, operacao: OperacaoGit) {
        let efeitos = self.sessao.operar_git(operacao);
        self.realizar(efeitos);
        self.ate("a operação e a releitura", |s| s.tarefas.is_empty() && s.git[&projeto().id].lendo == 0);
    }

    /// Deixa passar tempo bastante para algo que não deveria acontecer.
    fn esperar_a_toa(&mut self) {
        let fim = Instant::now() + Duration::from_millis(1700);
        while let Ok(evento) = self.eventos.recv_timeout(fim.saturating_duration_since(Instant::now())) {
            let efeitos = self.sessao.aplicar(evento);
            self.realizar(efeitos);
        }
    }

    fn estado(&self) -> Estado {
        self.sessao.selecionada().unwrap().1.estado
    }
}

/// O projeto neste estado e sem tarefa em andamento.
fn local_em(estado: Estado) -> impl Fn(&Sessao) -> bool {
    move |s| s.tarefas.is_empty() && s.local(&projeto().id).is_some_and(|l| l.estado == estado)
}

fn lembrada(qual: AreaDeTrabalho) -> impl Fn(&Sessao) -> bool {
    move |s| s.local(&projeto().id).is_some_and(|l| l.registro.area.as_ref() == Some(&qual))
}

fn erros(sessao: &mut Sessao) -> Vec<String> {
    sessao.tomar_avisos().into_iter().filter(|a| a.tom == Tom::Erro).map(|a| a.texto).collect()
}

#[test]
fn criar_um_sandbox_abre_a_aba_dele_com_as_instancias_rodando() {
    let mut b = Bancada::com_sandbox(3);
    assert_eq!(b.sessao.abas().len(), 1);
    assert_eq!(b.sessao.selecionada().unwrap().0.nome.como_str(), "maquina-a");
    assert!(erros(&mut b.sessao).is_empty());
}

#[test]
fn uma_falha_no_meio_da_criacao_nao_deixa_sobras() {
    let mut b = Bancada::nova();
    b.motor.falhar_em(Falha::CriarInstancia);
    b.criar(2);
    b.ate("a criação desistir", |s| s.tarefas.is_empty() && s.sandboxes().count() == 0);
    assert!(b.sessao.ativo().is_none());
    assert!(erros(&mut b.sessao).concat().contains("falha simulada"));
}

#[test]
fn parar_iniciar_e_reiniciar_levam_a_instancia_aos_estados_certos() {
    let mut b = Bancada::com_sandbox(1);
    b.comando(IdComando::PararInstancia);
    assert_eq!(b.estado(), Estado::Parando);
    b.ate("parar", |s| s.tarefas.is_empty() && s.selecionada().unwrap().1.estado == Estado::Parada);
    b.comando(IdComando::IniciarInstancia);
    b.ate("iniciar", |s| s.tarefas.is_empty() && s.selecionada().unwrap().1.estado == Estado::Executando);
    b.comando(IdComando::ReiniciarInstancia);
    assert_eq!(b.estado(), Estado::Criando);
    b.ate("reiniciar", |s| s.tarefas.is_empty() && s.selecionada().unwrap().1.estado == Estado::Executando);
    assert!(erros(&mut b.sessao).is_empty());
}

#[test]
fn se_parar_falha_a_instancia_volta_a_constar_como_em_execucao() {
    let mut b = Bancada::com_sandbox(1);
    b.motor.falhar_em(Falha::Parar);
    b.comando(IdComando::PararInstancia);
    b.ate("a parada falhar", |s| s.tarefas.is_empty());
    assert_eq!(b.estado(), Estado::Executando);
    assert_eq!(erros(&mut b.sessao).len(), 1);
}

#[test]
fn uma_instancia_que_cai_sozinha_vira_falha_e_o_usuario_fica_sabendo() {
    let mut b = Bancada::com_sandbox(1);
    let alvo = b.sessao.selecionada().unwrap().0.clone();
    b.motor.derrubar(&alvo, 1);
    b.ate("a queda", |s| s.selecionada().unwrap().1.estado == Estado::Falhou { codigo: 1 });
    assert!(erros(&mut b.sessao).concat().contains("código 1"));
}

#[test]
fn reabrir_o_gerenciador_reencontra_os_sandboxes() {
    let b = Bancada::com_sandbox(2);
    let mut reaberto = Bancada::com(b.motor.clone(), MaquinaFalsa::nova());
    reaberto.ate("reencontrar", |s| s.sandboxes().any(|x| x.em_execucao() == 2));
    assert!(reaberto.sessao.ativo().is_none(), "reencontrar não abre abas sozinho");
}

#[test]
fn um_sandbox_removido_por_fora_some_com_a_aba_e_o_log() {
    let mut b = Bancada::com_sandbox(1);
    b.comando(IdComando::VerLogs);
    let alvo = b.sessao.selecionada().unwrap().0.clone();
    crate::MotorDeSandbox::remover_sandbox(&b.motor, &alvo.sandbox).unwrap();
    b.ate("sumir", |s| s.sandboxes().count() == 0);
    assert_eq!(b.sessao.abas().len(), 0);
    assert!(b.sessao.log(&FonteDeLog::Instancia(alvo)).is_none());
}

#[test]
fn o_log_continua_sem_repetir_depois_de_um_reinicio() {
    let mut b = Bancada::com_sandbox(1);
    let alvo = b.sessao.selecionada().unwrap().0.clone();
    b.comando(IdComando::VerLogs);
    b.motor.escrever(&alvo, "antes");
    let tem = |texto: &'static str| {
        let fonte = FonteDeLog::Instancia(alvo.clone());
        move |s: &Sessao| s.log(&fonte).is_some_and(|l| l.linhas().iter().any(|l| l.texto == texto))
    };
    b.ate("a linha de antes", tem("antes"));
    b.comando(IdComando::PararInstancia);
    b.ate("parar e soltar o log", |s| s.tarefas.is_empty() && s.seguindo.is_empty());
    b.comando(IdComando::IniciarInstancia);
    b.ate("voltar", |s| s.tarefas.is_empty() && !s.seguindo.is_empty());
    b.motor.escrever(&alvo, "depois");
    b.ate("a linha de depois", tem("depois"));
    let antes =
        b.sessao.log(&FonteDeLog::Instancia(alvo)).unwrap().linhas().iter().filter(|l| l.texto == "antes").count();
    assert_eq!(antes, 1);
}

#[test]
fn comando_desabilitado_explica_o_motivo_e_nao_faz_nada() {
    let mut sessao = Sessao::default();
    sessao.aplicar(Evento::MotorVerificado(Err(ErroDoMotor::Indisponivel("Docker parado".into()))));
    assert_eq!(sessao.motivo_desabilitado(IdComando::NovoSandbox).as_deref(), Some("Docker parado"));
    assert!(sessao.executar(IdComando::PararTodas).is_empty());
    assert_eq!(sessao.tomar_avisos().len(), 1);
}

#[test]
fn um_sandbox_ocupado_nao_aceita_outro_comando() {
    let mut b = Bancada::com_sandbox(2);
    b.comando(IdComando::PararTodas);
    let motivo = b.sessao.motivo_desabilitado(IdComando::RemoverSandbox).unwrap();
    assert!(motivo.starts_with("Aguarde"), "{motivo}");
}

#[test]
fn fechar_a_aba_nao_para_o_sandbox() {
    let mut b = Bancada::com_sandbox(1);
    b.comando(IdComando::FecharAba);
    assert!(b.sessao.ativo().is_none());
    assert_eq!(b.sessao.sandboxes().next().unwrap().em_execucao(), 1);
}

// ── Na máquina ───────────────────────────────────────────────────────────────

/// Um projeto que já foi fechado uma vez na área 3.
fn fechado_na_area_3() -> MaquinaFalsa {
    let maquina = MaquinaFalsa::nova();
    maquina.lembrar_area(&projeto(), &area(3)).unwrap();
    maquina
}

#[test]
fn na_primeira_vez_nao_ha_o_que_perguntar() {
    let mut b = Bancada::com_projeto(MaquinaFalsa::nova());
    assert_eq!(b.sessao.pergunta_de_area(), None);
    b.iniciar_local();
    assert_eq!(b.maquina.janela(), Some(area(1)));
}

#[test]
fn a_area_em_que_o_projeto_foi_fechado_e_oferecida_ao_iniciar_de_novo() {
    let mut b = Bancada::com_projeto(MaquinaFalsa::nova());
    b.iniciar_local();
    b.maquina.mover_janela(area(5));
    b.ate("a área ser anotada", lembrada(area(5)));
    b.maquina.encerrar(0);
    b.ate("o fim", local_em(Estado::Parada));
    assert_eq!(b.sessao.pergunta_de_area(), Some(&area(5)));

    let efeitos = b.sessao.iniciar_local(OndeAbrir::Anterior, false);
    b.realizar(efeitos);
    b.ate("rodar", local_em(Estado::Executando));
    let maquina = b.maquina.clone();
    b.ate("a janela voltar ao lugar", move |_| maquina.janela() == Some(area(5)));
    assert_eq!(b.sessao.preferencias().local(&projeto().id).ao_iniciar, OndeAbrir::Perguntar);
}

#[test]
fn lembrar_a_escolha_faz_a_pergunta_nao_aparecer_mais() {
    for (escolha, onde_abre) in [(OndeAbrir::Anterior, area(3)), (OndeAbrir::Atual, area(1))] {
        let mut b = Bancada::com_projeto(fechado_na_area_3());
        assert!(b.sessao.pergunta_de_area().is_some());
        let efeitos = b.sessao.iniciar_local(escolha, true);
        b.realizar(efeitos);
        b.ate("rodar", local_em(Estado::Executando));
        let (maquina, esperada) = (b.maquina.clone(), onde_abre.clone());
        b.ate("a janela assentar", move |_| maquina.janela() == Some(esperada.clone()));
        b.comando(IdComando::PararLocal);
        b.ate("parar", local_em(Estado::Parada));
        assert_eq!(b.sessao.pergunta_de_area(), None, "{escolha:?} já foi lembrada");
        b.iniciar_local();
        let maquina = b.maquina.clone();
        b.ate("abrir onde foi escolhido", move |_| maquina.janela() == Some(onde_abre.clone()));
    }
}

#[test]
fn mudar_um_arquivo_reinicia_e_a_janela_volta_para_onde_estava() {
    let mut b = Bancada::com_projeto(MaquinaFalsa::nova());
    b.iniciar_local();
    b.maquina.mover_janela(area(4));
    b.ate("a área ser anotada", lembrada(area(4)));
    b.maquina.editar("main.py");
    let maquina = b.maquina.clone();
    b.ate("reiniciar", move |s| maquina.inicios() == 2 && local_em(Estado::Executando)(s));
    let maquina = b.maquina.clone();
    b.ate("a janela voltar", move |_| maquina.janela() == Some(area(4)));
    assert!(erros(&mut b.sessao).is_empty());
}

#[test]
fn com_o_reinicio_automatico_desligado_nada_acontece() {
    let mut b = Bancada::com_projeto(MaquinaFalsa::nova());
    b.iniciar_local();
    b.comando(IdComando::AlternarReinicio);
    b.maquina.editar("main.py");
    b.esperar_a_toa();
    assert_eq!(b.maquina.inicios(), 1);
}

#[test]
fn o_que_o_usuario_fechou_nao_reabre_mas_o_que_caiu_tenta_de_novo() {
    let mut b = Bancada::com_projeto(MaquinaFalsa::nova());
    b.iniciar_local();
    b.maquina.encerrar(0);
    b.ate("fechar", local_em(Estado::Parada));
    b.maquina.editar("main.py");
    b.esperar_a_toa();
    assert_eq!(b.maquina.inicios(), 1);

    b.iniciar_local();
    b.maquina.encerrar(1);
    b.ate("cair", local_em(Estado::Falhou { codigo: 1 }));
    assert!(erros(&mut b.sessao).concat().contains("caiu com código 1"));
    b.maquina.editar("main.py");
    b.ate("voltar sozinho", local_em(Estado::Executando));
    assert_eq!(b.maquina.inicios(), 3);
}

#[test]
fn reinicios_demais_suspendem_o_automatico_ate_o_usuario_reiniciar() {
    let mut sessao = Sessao::default();
    sessao.aplicar(Evento::ProjetosCarregados {
        projetos: vec![Ok(projeto())],
        ambientes: Vec::new(),
        cenarios: Vec::new(),
    });
    sessao.abrir_projeto(&projeto().id);
    let rodando = || Evento::LocalVisto {
        projeto: projeto().id,
        registro: crate::RegistroLocal { processo: crate::ProcessoVisto::Rodando { pid: 1 }, ..Default::default() },
    };
    sessao.aplicar(rodando());
    let comeco = Instant::now();
    let mudar = |sessao: &mut Sessao, segundo| {
        let mudanca = crate::servicos_locais::ArquivosMudados { exemplo: "cache.json".into(), quantos: 1 };
        let quando = comeco + Duration::from_secs(segundo);
        let efeitos = sessao.aplicar(Evento::ArquivosMudaram { projeto: projeto().id, mudanca, quando });
        for efeito in &efeitos {
            let Efeito::ReiniciarLocal { tarefa, .. } = efeito else { panic!("{efeito:?}") };
            sessao.aplicar(Evento::TarefaConcluida { tarefa: *tarefa, resultado: Ok(()) });
            sessao.aplicar(rodando());
        }
        efeitos.len()
    };
    let reinicios: usize = (0..20).map(|i| mudar(&mut sessao, i)).sum();
    assert_eq!(reinicios, crate::servicos_locais::FreioDeReinicio::MAXIMO);
    assert!(sessao.local(&projeto().id).unwrap().suspenso.as_ref().unwrap().contains("cache.json"));
    let avisos = erros(&mut sessao);
    assert_eq!(avisos.len(), 1, "avisa uma vez só: {avisos:?}");

    let [Efeito::ReiniciarLocal { tarefa, .. }] = sessao.executar(IdComando::ReiniciarLocal)[..] else { panic!() };
    sessao.aplicar(Evento::TarefaConcluida { tarefa, resultado: Ok(()) });
    sessao.aplicar(rodando());
    assert_eq!(mudar(&mut sessao, 30), 1);
}

#[test]
fn reabrir_o_gerenciador_reencontra_o_projeto_rodando() {
    let mut b = Bancada::com_projeto(MaquinaFalsa::nova());
    b.iniciar_local();
    let mut reaberto = Bancada::com_projeto(b.maquina.clone());
    reaberto.ate("reencontrar", local_em(Estado::Executando));
    assert!(reaberto.sessao.motivo_desabilitado(IdComando::IniciarLocal).is_some());
    reaberto.comando(IdComando::PararLocal);
    reaberto.ate("parar", local_em(Estado::Parada));
}

#[test]
fn um_inicio_que_falha_conta_o_motivo_e_deixa_tentar_de_novo() {
    let mut b = Bancada::com_projeto(MaquinaFalsa::nova());
    b.maquina.falhar(".venv/bin/python não existe");
    b.comando(IdComando::IniciarLocal);
    b.ate("desistir", local_em(Estado::Parada));
    assert!(erros(&mut b.sessao).concat().contains("não existe"));
    b.iniciar_local();
}

// ── Git ──────────────────────────────────────────────────────────────────────

#[test]
fn preparar_e_fazer_commit_esvaziam_a_fila_e_contam_o_commit() {
    let mut b = Bancada::com_projeto(MaquinaFalsa::nova());
    b.comando(IdComando::PrepararTudo);
    b.ate("preparar", |s| s.tarefas.is_empty() && s.repositorio().unwrap().fora_da_fila().count() == 0);
    b.operar(OperacaoGit::Commit { mensagem: "Tudo".into(), preparo: false });
    assert_eq!(b.git.agora().commits[0].assunto, "Tudo");
    assert_eq!(b.sessao.git(&projeto().id).unwrap().commits_feitos, 1);
    assert!(b.sessao.motivo_desabilitado(IdComando::FazerCommit).unwrap().contains("fila está vazia"));
}

#[test]
fn a_diferenca_aberta_se_fecha_quando_o_arquivo_sai_daquele_lado_da_fila() {
    let mut b = Bancada::com_projeto(MaquinaFalsa::nova());
    let caminho = b.git.agora().fora_da_fila().next().unwrap().caminho.clone();
    let efeitos = b.sessao.ver_diferenca(crate::ArquivoVisto { caminho: caminho.clone(), da_fila: false });
    b.realizar(efeitos);
    b.ate("o texto", |s| s.git(&projeto().id).unwrap().diferenca.as_ref().is_some_and(|d| d.texto.is_some()));
    b.operar(OperacaoGit::Preparar(vec![caminho]));
    assert_eq!(b.sessao.git(&projeto().id).unwrap().diferenca, None);
}

#[test]
fn sem_projeto_aberto_os_comandos_dele_dizem_o_que_falta() {
    let b = Bancada::nova();
    for id in [IdComando::IniciarLocal, IdComando::Enviar, IdComando::VerGit] {
        assert_eq!(b.sessao.motivo_desabilitado(id).as_deref(), Some("Abra um projeto primeiro"));
    }
}

// ── Editor ───────────────────────────────────────────────────────────────────

fn texto<'a>(sessao: &'a Sessao, caminho: &str) -> Option<&'a TextoAberto> {
    sessao.editor_ativo()?.documento(Path::new(caminho))?.aberto()
}

impl Bancada {
    /// Com o projeto aberto e este arquivo no editor.
    fn editando(caminho: &str) -> Self {
        let mut bancada = Self::com_projeto(MaquinaFalsa::nova());
        bancada.abrir_arquivo(caminho);
        bancada
    }

    fn abrir_arquivo(&mut self, caminho: &str) {
        let efeitos = self.sessao.abrir_arquivo(caminho.into());
        self.realizar(efeitos);
        self.ate("o arquivo abrir", |s| texto(s, caminho).is_some());
    }

    fn reler(&mut self) {
        let efeitos = self.sessao.ver_editor();
        self.realizar(efeitos);
        self.ate("a releitura", |s| s.editor_ativo().is_some_and(|e| e.lendo == 0 && !e.listando));
    }

    fn escrever(&mut self, caminho: &str, novo: &str) {
        self.sessao.escrever(Path::new(caminho), novo.into());
    }
}

#[test]
fn salvar_grava_e_o_que_se_digitou_enquanto_isso_continua_por_salvar() {
    let mut b = Bancada::editando("a.py");
    assert!(b.sessao.motivo_desabilitado(IdComando::SalvarArquivo).is_some(), "nada mudou ainda");
    b.escrever("a.py", "dois\n");
    let efeitos = b.sessao.executar(IdComando::SalvarArquivo);
    b.escrever("a.py", "dois\ntres\n");
    assert!(b.sessao.executar(IdComando::SalvarArquivo).is_empty(), "uma gravação por vez");
    b.realizar(efeitos);
    b.ate("a gravação", |s| s.motivo_desabilitado(IdComando::SalvarArquivo).is_none());
    assert_eq!(b.arquivos.texto("a.py").as_deref(), Some("dois\n"));
    assert_eq!(b.sessao.nao_salvos(), [(&projeto().id, Path::new("a.py"))]);
    b.comando(IdComando::SalvarArquivo);
    b.ate("a segunda", |s| s.nao_salvos().is_empty());
    assert_eq!(b.arquivos.texto("a.py").as_deref(), Some("dois\ntres\n"));
}

#[test]
fn sem_nada_por_salvar_o_texto_acompanha_o_disco() {
    let mut b = Bancada::editando("a.py");
    b.arquivos.mudar_por_fora("a.py", Some("de fora\n"));
    b.reler();
    let aberto = texto(&b.sessao, "a.py").unwrap();
    assert_eq!((aberto.texto(), aberto.nao_salvo()), ("de fora\n", false));
}

#[test]
fn mudar_aqui_e_por_fora_exige_escolher_qual_versao_fica() {
    for (do_disco, no_fim) in [(true, "de fora\n"), (false, "daqui\n")] {
        let mut b = Bancada::editando("a.py");
        b.escrever("a.py", "daqui\n");
        b.arquivos.mudar_por_fora("a.py", Some("de fora\n"));
        // A tela ainda não sabe: é a gravação que descobre.
        b.comando(IdComando::SalvarArquivo);
        b.ate("o conflito", |s| texto(s, "a.py").is_some_and(TextoAberto::em_conflito));
        assert_eq!(erros(&mut b.sessao).len(), 1);
        assert_eq!(b.arquivos.texto("a.py").as_deref(), Some("de fora\n"), "nada foi gravado por cima");
        assert!(b.sessao.motivo_desabilitado(IdComando::SalvarArquivo).is_some());

        b.sessao.resolver_conflito(Path::new("a.py"), do_disco);
        assert_eq!(texto(&b.sessao, "a.py").unwrap().texto(), no_fim);
        b.comando(IdComando::SalvarArquivo);
        b.ate("tudo salvo", |s| s.nao_salvos().is_empty());
        assert_eq!(b.arquivos.texto("a.py").as_deref(), Some(no_fim));
    }
}

#[test]
fn um_arquivo_apagado_por_fora_nao_leva_o_texto_junto_e_salvar_o_recria() {
    let mut b = Bancada::editando("a.py");
    b.arquivos.mudar_por_fora("a.py", None);
    b.reler();
    assert!(texto(&b.sessao, "a.py").is_some_and(|t| t.sumiu() && t.texto() == "um\n"));
    b.comando(IdComando::SalvarArquivo);
    b.ate("a gravação", |s| s.nao_salvos().is_empty());
    assert_eq!(b.arquivos.texto("a.py").as_deref(), Some("um\n"));
}

#[test]
fn fechar_a_aba_do_projeto_guarda_o_que_falta_salvar() {
    let mut b = Bancada::editando("a.py");
    b.escrever("a.py", "pela metade");
    b.comando(IdComando::FecharAba);
    assert_eq!(b.sessao.nao_salvos().len(), 1);
    let efeitos = b.sessao.abrir_projeto(&projeto().id);
    b.realizar(efeitos);
    assert_eq!(texto(&b.sessao, "a.py").unwrap().texto(), "pela metade");
}

#[test]
fn fechar_um_arquivo_mostra_o_vizinho() {
    let mut b = Bancada::editando("a.py");
    b.abrir_arquivo("b.py");
    b.sessao.fechar_arquivo(Path::new("b.py"));
    assert_eq!(b.sessao.editor_ativo().unwrap().ativo().unwrap().caminho, Path::new("a.py"));
    b.sessao.fechar_arquivo(Path::new("a.py"));
    assert!(b.sessao.editor_ativo().unwrap().ativo().is_none());
    assert!(b.sessao.motivo_desabilitado(IdComando::FecharArquivo).is_some());
}

#[test]
fn criar_um_arquivo_o_abre_e_nunca_passa_por_cima_de_outro() {
    let mut b = Bancada::com_projeto(MaquinaFalsa::nova());
    // Sem a lista lida, quem percebe que ele já existe é o disco.
    let efeitos = b.sessao.criar_arquivo("a.py");
    b.realizar(efeitos);
    b.ate("a recusa", |s| !s.avisos.is_empty());
    assert_eq!(erros(&mut b.sessao).len(), 1);
    assert_eq!(b.arquivos.texto("a.py").as_deref(), Some("um\n"));

    let efeitos = b.sessao.criar_arquivo("pasta/novo.py");
    b.realizar(efeitos);
    b.ate("o novo abrir", |s| texto(s, "pasta/novo.py").is_some());
    b.ate("a lista", |s| s.editor_ativo().is_some_and(|e| e.arquivos.is_some()));
    assert!(b.sessao.motivo_para_criar("pasta/novo.py").is_some());
    assert!(b.sessao.criar_arquivo("../fora.py").is_empty());
}

#[test]
fn so_a_resposta_da_ultima_busca_aparece() {
    let mut b = Bancada::com_projeto(MaquinaFalsa::nova());
    let consulta = |texto: &str| Consulta { texto: texto.into(), diferencia_caixa: false };
    let mut efeitos = b.sessao.buscar_no_projeto(consulta("um"));
    efeitos.extend(b.sessao.buscar_no_projeto(consulta("dois")));
    efeitos.reverse();
    b.realizar(efeitos);
    b.ate("a busca", |s| {
        s.editor_ativo().and_then(|e| e.busca.as_ref()).is_some_and(|b| matches!(b.achados, Some(Ok(_))))
    });
    let achados = b.sessao.editor_ativo().unwrap().busca.as_ref().unwrap().achados.clone().unwrap().unwrap();
    assert_eq!(achados.arquivos.len(), 1);
    assert_eq!(achados.arquivos[0].0, Path::new("b.py"));
}

impl Bancada {
    /// O código muda, e a sessão fica sabendo.
    fn com_versao_nova(&mut self, versao: &str) {
        self.atualizador.publicar(versao);
        let efeitos = self.sessao.procurar_atualizacao();
        self.realizar(efeitos);
        let nova = Atualizacao::Disponivel(versao.into());
        self.ate("a versão nova", |s| *s.atualizacao() == nova);
    }

    fn instalar(&mut self) {
        let efeitos = self.sessao.instalar_atualizacao();
        self.realizar(efeitos);
    }
}

#[test]
fn a_atualizacao_e_instalada_e_so_entao_o_gerenciador_pode_reabrir() {
    let mut b = Bancada::nova();
    assert!(b.sessao.motivo_desabilitado(IdComando::AtualizarGerenciador).is_some(), "em dia, não há o que fazer");
    b.com_versao_nova("v2");
    assert!(b.sessao.motivo_desabilitado(IdComando::AtualizarGerenciador).is_none());
    b.atualizador.segurar(true);
    b.instalar();
    b.ate("o avanço", |s| matches!(s.atualizacao(), Atualizacao::EmAndamento { avanco, .. } if avanco.fracao > 0.0));
    assert!(!b.sessao.pode_reabrir());
    assert!(b.sessao.procurar_atualizacao().is_empty(), "no meio de uma, não se procura outra");
    b.atualizador.segurar(false);
    b.ate("a instalação", |s| s.pode_reabrir());
}

#[test]
fn quem_desiste_da_atualizacao_continua_podendo_fazer_outra() {
    let mut b = Bancada::nova();
    b.com_versao_nova("v2");
    b.atualizador.segurar(true);
    b.instalar();
    let efeitos = b.sessao.desistir_da_atualizacao();
    b.realizar(efeitos);
    assert_eq!(*b.sessao.atualizacao(), Atualizacao::Disponivel("v2".into()));
    b.atualizador.segurar(false);
    b.instalar();
    b.ate("a segunda", |s| s.pode_reabrir());
    assert_eq!(b.atualizador.instaladas(), 1, "a primeira não chegou ao fim");
}

#[test]
fn uma_atualizacao_que_falhou_guarda_o_erro_ate_o_codigo_mudar() {
    let mut b = Bancada::nova();
    b.com_versao_nova("v2");
    b.atualizador.falhar(Some("error: falta um ;"));
    b.instalar();
    b.ate("a falha", |s| matches!(s.atualizacao(), Atualizacao::Falhou { .. }));
    b.sessao.aplicar(Evento::AtualizacaoProcurada(Ok(Some("v2".into()))));
    assert!(matches!(b.sessao.atualizacao(), Atualizacao::Falhou { erro, .. } if erro.contains("falta um ;")));
    b.atualizador.falhar(None);
    b.com_versao_nova("v3");
    b.instalar();
    b.ate("a instalação", |s| s.pode_reabrir());
}

#[test]
fn nada_se_perde_ao_reabrir() {
    let mut b = Bancada::editando("a.py");
    b.com_versao_nova("v2");
    b.sessao.escrever(Path::new("a.py"), "outra coisa".into());
    assert!(b.sessao.instalar_atualizacao().is_empty(), "com algo por salvar, nem começa");
    assert!(b.sessao.motivo_para_nao_reabrir().is_some_and(|m| m.contains("a.py")));
    b.sessao.escrever(Path::new("a.py"), "um\n".into());
    b.instalar();
    // Um arquivo do projeto muda no meio: o reinício dele termina antes.
    let tarefa = b.sessao.nova_tarefa("Reiniciando App".into(), String::new(), None);
    b.ate("a instalação", |s| *s.atualizacao() == Atualizacao::Instalada);
    assert!(!b.sessao.pode_reabrir());
    b.sessao.aplicar(Evento::TarefaConcluida { tarefa, resultado: Ok(()) });
    assert!(b.sessao.pode_reabrir());
}

#[test]
fn os_cenarios_rodam_um_de_cada_vez_e_interromper_nao_conta_como_falha() {
    let mut b = Bancada::com_sandbox(1);
    assert!(b.sessao.motivo_desabilitado(IdComando::InterromperCenarios).is_some());
    let passa = Identificador::novo("passa").unwrap();
    b.comando(IdComando::ExecutarCenarios);
    assert!(b.sessao.motivo_desabilitado(IdComando::ExecutarCenarios).unwrap().contains("Espere os testes"));
    // A ordem da lista: "passa" primeiro; o outro esperaria um minuto.
    b.ate("o primeiro terminar", |s| s.relatorio(&passa).is_some());
    assert!(b.sessao.relatorio(&passa).unwrap().passou());
    b.sessao.tomar_avisos();
    b.comando(IdComando::InterromperCenarios);
    assert!(b.sessao.motivo_desabilitado(IdComando::InterromperCenarios).unwrap().contains("Já está parando"));
    b.ate("os testes pararem", |s| s.testando().is_none());
    let avisos = b.sessao.tomar_avisos();
    assert!(avisos.iter().all(|a| a.tom != Tom::Erro), "{avisos:?}");
    assert!(avisos.iter().any(|a| a.texto == "Testes interrompidos"), "{avisos:?}");
}
