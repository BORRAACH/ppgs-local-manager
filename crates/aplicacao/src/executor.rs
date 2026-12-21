//! Roda os efeitos fora da thread da interface e devolve eventos por um canal.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ppgs_dominio::{Ambiente, AreaDeTrabalho, Identificador, OperacaoGit, Projeto, RefInstancia};

use crate::cenarios::{self, Bancada};
use crate::eventos::{ArquivoVisto, Efeito, Evento, IdTarefa};
use crate::logs::FonteDeLog;
use crate::portas::{Acompanhamento, ErroDoGit, MotorDeSandbox, Portas, ProcessoVisto};
use crate::servicos::{self, Operacao};
use crate::servicos_locais::{self, Vigia};
use crate::{servicos_arquivos, servicos_git};

/// Intervalo entre tentativas de voltar a observar um motor que sumiu.
const NOVA_TENTATIVA: Duration = Duration::from_secs(5);

/// De quanto em quanto tempo olhar os arquivos; o processo e a janela, uma vez a cada duas.
const RONDA: Duration = Duration::from_millis(500);

type Despertar = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
struct Contexto {
    portas: Portas,
    eventos: Sender<Evento>,
    despertar: Despertar,
    /// Listar e enviar o retrato é uma coisa só: sem isto, um retrato velho poderia
    /// chegar depois de um novo.
    retrato: Arc<Mutex<()>>,
    observacao: Arc<Mutex<Option<Acompanhamento>>>,
    logs: Arc<Mutex<HashMap<FonteDeLog, Acompanhamento>>>,
    vigiados: Arc<Mutex<HashMap<Identificador, Vigiado>>>,
    trafegos: Arc<Mutex<HashMap<Identificador, Acompanhamento>>>,
    /// Os ambientes a olhar; quem olha os anteriores para ao ver que são outros.
    ambientes: Arc<Mutex<Arc<Vec<Ambiente>>>>,
    /// Ler o repositório e enviar o retrato também é uma coisa só.
    repositorio: Arc<Mutex<()>>,
    /// Também para os arquivos: uma leitura de antes de uma gravação, contada depois
    /// dela, pareceria uma mudança feita por fora.
    disco: Arc<Mutex<()>>,
    /// O número da última tentativa de atualização de que se desistiu.
    desistencia: Arc<AtomicU64>,
    /// A última tarefa de testes que se mandou parar.
    interrompidos: Arc<AtomicU64>,
    fechando: Arc<AtomicBool>,
}

/// Um projeto que roda na máquina e quem olha por ele.
#[derive(Clone)]
struct Vigiado {
    projeto: Arc<Projeto>,
    vigia: Arc<Mutex<Vigia>>,
    /// O PID cuja janela ainda está sendo levada ao lugar: a posição dela não conta.
    a_caminho: Arc<Mutex<Option<u32>>>,
}

pub struct Executor {
    contexto: Contexto,
}

fn trancar<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Executor {
    /// `despertar` é chamado a cada evento, para a interface se redesenhar.
    pub fn novo(portas: Portas, despertar: impl Fn() + Send + Sync + 'static) -> (Self, Receiver<Evento>) {
        let (eventos, receptor) = channel();
        let contexto = Contexto {
            portas,
            eventos,
            despertar: Arc::new(despertar),
            retrato: Arc::default(),
            observacao: Arc::default(),
            logs: Arc::default(),
            vigiados: Arc::default(),
            trafegos: Arc::default(),
            ambientes: Arc::default(),
            repositorio: Arc::default(),
            disco: Arc::default(),
            desistencia: Arc::default(),
            interrompidos: Arc::default(),
            fechando: Arc::default(),
        };
        (Self { contexto }, receptor)
    }

    pub fn executar(&self, efeito: Efeito) {
        // Na hora: em uma thread, poderia chegar depois de a versão nova já estar no lugar.
        if let Efeito::DesistirDaAtualizacao { numero } = efeito {
            return self.contexto.desistir(numero);
        }
        if let Efeito::InterromperCenarios(tarefa) = efeito {
            return self.contexto.interromper(tarefa);
        }
        let contexto = self.contexto.clone();
        let nome = "efeito".to_owned();
        if let Err(erro) = thread::Builder::new().name(nome).spawn(move || contexto.realizar(efeito)) {
            log::error!("não foi possível criar a thread de um efeito: {erro}");
        }
    }

    pub fn motor(&self) -> &Arc<dyn MotorDeSandbox> {
        &self.contexto.portas.motor
    }
}

fn novo_vigiado(projeto: &Projeto) -> Vigiado {
    Vigiado { projeto: Arc::new(projeto.clone()), vigia: Arc::default(), a_caminho: Arc::default() }
}

impl Vigiado {
    /// Marca que a janela do processo vai mudar de lugar: até chegar, ela não conta.
    fn posicionar_depois(&self, pid: u32, area: AreaDeTrabalho) -> (u32, AreaDeTrabalho) {
        *trancar(&self.a_caminho) = Some(pid);
        (pid, area)
    }

    fn chegou(&self, pid: u32) {
        let mut a_caminho = trancar(&self.a_caminho);
        // Pode já ser a vez de outro processo, iniciado logo depois.
        if *a_caminho == Some(pid) {
            *a_caminho = None;
        }
    }
}

impl Drop for Executor {
    /// Solta os acompanhamentos, que são processos filhos no caso do Docker.
    fn drop(&mut self) {
        self.contexto.fechando.store(true, Ordering::Release);
        trancar(&self.contexto.observacao).take();
        trancar(&self.contexto.logs).clear();
        trancar(&self.contexto.trafegos).clear();
    }
}

impl Contexto {
    fn enviar(&self, evento: Evento) {
        // O receptor só some quando a janela fecha; aí não há a quem avisar.
        if self.eventos.send(evento).is_ok() {
            (self.despertar)();
        }
    }

    fn desistir(&self, da_atualizacao: u64) {
        self.desistencia.fetch_max(da_atualizacao, Ordering::AcqRel);
    }

    fn interromper(&self, tarefa: IdTarefa) {
        self.interrompidos.fetch_max(tarefa.0, Ordering::AcqRel);
    }

    fn realizar(&self, efeito: Efeito) {
        match efeito {
            Efeito::VerificarMotor => self.verificar_motor(),
            Efeito::CarregarProjetos => self.enviar(Evento::ProjetosCarregados {
                projetos: self.portas.projetos.listar(),
                ambientes: self.portas.ambientes.listar(),
                cenarios: self.portas.cenarios.listar(),
            }),
            Efeito::CriarSandbox { tarefa, projeto, pedido } => self.tarefa_no_motor(tarefa, |progresso| {
                let mut ao_reservar = |s: &ppgs_dominio::Sandbox| {
                    self.enviar(Evento::SandboxReservado { tarefa, sandbox: s.clone() });
                };
                servicos::criar_sandbox(&*self.portas.motor, &projeto, &pedido, &mut ao_reservar, progresso).map(|_| ())
            }),
            Efeito::CriarInstancia { tarefa, projeto, sandbox, instancia } => {
                self.tarefa_no_motor(tarefa, |progresso| {
                    servicos::adicionar_instancia(&*self.portas.motor, &projeto, &sandbox, &instancia, progresso)
                })
            }
            Efeito::Iniciar { tarefa, alvos } => self.operar(tarefa, Operacao::Iniciar, &alvos),
            Efeito::Parar { tarefa, alvos } => self.operar(tarefa, Operacao::Parar, &alvos),
            Efeito::Reiniciar { tarefa, alvos } => self.operar(tarefa, Operacao::Reiniciar, &alvos),
            Efeito::RemoverSandbox { tarefa, id } => self.tarefa_no_motor(tarefa, |progresso| {
                progresso("Removendo instâncias, rede e dados…");
                self.portas.motor.remover_sandbox(&id)
            }),
            Efeito::SeguirLogs { fonte, desde } => self.seguir_logs(&fonte, desde.as_deref()),
            Efeito::DeixarDeSeguir(fonte) => {
                trancar(&self.logs).remove(&fonte);
            }
            Efeito::VigiarLocais(projetos) => self.vigiar(projetos),
            Efeito::IniciarLocal { tarefa, projeto, destino } => self.na_maquina(tarefa, &projeto, |v| {
                let pid = self.portas.processos.iniciar(&projeto, None)?;
                Ok(destino.map(|area| v.posicionar_depois(pid, area)))
            }),
            Efeito::PararLocal { tarefa, projeto } => self.na_maquina(tarefa, &projeto, |_| {
                servicos_locais::parar(&*self.portas.processos, &*self.portas.janelas, &projeto).map(|()| None)
            }),
            Efeito::ReiniciarLocal { tarefa, projeto, motivo } => self.na_maquina(tarefa, &projeto, |v| {
                let (processos, janelas) = (&*self.portas.processos, &*self.portas.janelas);
                let (pid, area) = servicos_locais::reiniciar(processos, janelas, &projeto, &motivo)?;
                Ok(area.map(|area| v.posicionar_depois(pid, area)))
            }),
            Efeito::VerRepositorio(projeto) => {
                let _ordem = trancar(&self.repositorio);
                let visto = self.portas.repositorios.ver(&projeto).map(Box::new);
                self.enviar(Evento::RepositorioVisto { projeto: projeto.id, visto });
            }
            Efeito::VerDiferenca { projeto, arquivo } => {
                let ArquivoVisto { caminho, da_fila } = &arquivo;
                let texto = self.portas.repositorios.diferenca(&projeto, caminho, *da_fila);
                self.enviar(Evento::DiferencaVista { projeto: projeto.id, arquivo, texto });
            }
            Efeito::OperarGit { tarefa, projeto, operacao } => self.no_git(tarefa, projeto, operacao, None),
            Efeito::DestrancarChave { tarefa, projeto, operacao, chave, senha } => {
                match self.portas.repositorios.destrancar(&chave, &senha) {
                    Ok(true) => {
                        self.enviar(Evento::ChaveDestrancada { tarefa });
                        self.no_git(tarefa, projeto, operacao, Some(&chave));
                    }
                    Ok(false) => {
                        self.enviar(Evento::SenhaPedida { tarefa, projeto, operacao, chave, recusada: true });
                    }
                    Err(erro) => self.enviar(Evento::TarefaConcluida { tarefa, resultado: Err(erro) }),
                }
            }
            Efeito::ListarArquivos(projeto) => {
                let arquivos = self.portas.arquivos.listar(&projeto);
                self.enviar(Evento::ArquivosListados { projeto: projeto.id, arquivos });
            }
            Efeito::LerArquivos { projeto, caminhos } => {
                for caminho in caminhos {
                    let _ordem = trancar(&self.disco);
                    let lido = self.portas.arquivos.ler(&projeto, &caminho);
                    self.enviar(Evento::ArquivoLido { projeto: projeto.id.clone(), caminho, lido });
                }
            }
            Efeito::GravarArquivo { projeto, caminho, base, novo } => {
                let _ordem = trancar(&self.disco);
                let arquivos = &*self.portas.arquivos;
                let resultado = servicos_arquivos::salvar(arquivos, &projeto, &caminho, base.as_ref(), &novo);
                self.enviar(Evento::ArquivoGravado { projeto: projeto.id, caminho, resultado });
            }
            Efeito::CriarArquivo { projeto, caminho } => {
                let resultado = self.portas.arquivos.criar(&projeto, &caminho);
                self.enviar(Evento::ArquivoCriado { projeto: projeto.id, caminho, resultado });
            }
            Efeito::BuscarNoProjeto { projeto, numero, consulta } => {
                let achados = servicos_arquivos::buscar(&*self.portas.arquivos, &projeto, &consulta);
                self.enviar(Evento::BuscaConcluida { projeto: projeto.id, numero, achados });
            }
            Efeito::ProcurarAtualizacao => {
                self.enviar(Evento::AtualizacaoProcurada(self.portas.atualizador.procurar()));
            }
            Efeito::InstalarAtualizacao { numero } => {
                let mut avanco = |avanco| self.enviar(Evento::AtualizacaoAvancou { numero, avanco });
                let desistiu =
                    || self.fechando.load(Ordering::Acquire) || self.desistencia.load(Ordering::Acquire) >= numero;
                let resultado = self.portas.atualizador.instalar(&mut avanco, &desistiu);
                self.enviar(Evento::AtualizacaoConcluida { numero, resultado });
            }
            Efeito::DesistirDaAtualizacao { numero } => self.desistir(numero),
            Efeito::VigiarAmbientes(ambientes) => self.vigiar_ambientes(ambientes),
            Efeito::IniciarAmbiente { tarefa, lugar, ambiente, projetos } => {
                self.tarefa(tarefa, |progresso| self.portas.ambientes.iniciar(&ambiente, &projetos, lugar, progresso));
                self.ver_ambiente(&ambiente);
            }
            Efeito::PararAmbiente { tarefa, ambiente } => {
                self.tarefa(tarefa, |progresso| self.portas.ambientes.parar(&ambiente, progresso));
                self.ver_ambiente(&ambiente);
            }
            Efeito::SeguirTrafego(id) => self.seguir_trafego(id),
            Efeito::ApagarTrafego(id) => self.ou_avisar(self.portas.ambientes.apagar_trafego(&id)),
            Efeito::Provocar { ambiente, falha } => {
                self.ou_avisar(self.portas.ambientes.provocar(&ambiente, falha));
            }
            Efeito::EnviarRequisicao { tarefa, ambiente, requisicao } => self.tarefa(tarefa, |_| {
                let marca = self.portas.ambientes.enviar(&ambiente, &requisicao)?;
                self.enviar(Evento::RequisicaoEnviada { ambiente: ambiente.id.clone(), marca });
                Ok::<_, String>(())
            }),
            Efeito::ExecutarCenarios { tarefa, cenarios, projetos, ambientes } => {
                let desistiu =
                    || self.fechando.load(Ordering::Acquire) || self.interrompidos.load(Ordering::Acquire) >= tarefa.0;
                let bancada = Bancada {
                    motor: &*self.portas.motor,
                    ambientes: &*self.portas.ambientes,
                    projetos: &projetos,
                    descritos: &ambientes,
                    desistiu: &desistiu,
                };
                for cenario in cenarios.iter().take_while(|_| !desistiu()) {
                    let mut contar = |andamento| self.enviar(Evento::CenarioAndou(andamento));
                    let relatorio = cenarios::executar(&bancada, cenario, &mut contar);
                    self.enviar(Evento::CenarioTerminou(Box::new(relatorio)));
                }
                self.enviar(Evento::TarefaConcluida { tarefa, resultado: Ok(()) });
                self.retratar();
            }
            Efeito::InterromperCenarios(tarefa) => self.interromper(tarefa),
            Efeito::CriarCenario(cenario) => {
                self.enviar(Evento::CenarioCriado(self.portas.cenarios.criar(&cenario)));
            }
        }
    }

    fn operar(&self, tarefa: IdTarefa, operacao: Operacao, alvos: &[RefInstancia]) {
        self.tarefa_no_motor(tarefa, |progresso| servicos::operar(&*self.portas.motor, operacao, alvos, progresso));
    }

    /// Uma operação de Git. Se faltar a senha de uma chave, a tarefa fica esperando por
    /// ela, a menos que a chave seja a que acabou de ser destrancada: pedir de novo não
    /// teria fim.
    fn no_git(&self, tarefa: IdTarefa, projeto: Box<Projeto>, operacao: OperacaoGit, destrancada: Option<&Path>) {
        let mut progresso = |mensagem: &str| self.enviar(Evento::Progresso { tarefa, mensagem: mensagem.to_owned() });
        let resultado = servicos_git::operar(&*self.portas.repositorios, &projeto, &operacao, &mut progresso);
        self.enviar(match resultado {
            Err(ErroDoGit::ChaveTrancada(chave)) if destrancada != Some(&chave) => {
                Evento::SenhaPedida { tarefa, projeto, operacao, chave, recusada: false }
            }
            outro => Evento::TarefaConcluida { tarefa, resultado: outro.map_err(|e| e.to_string()) },
        });
    }

    /// Faz o trabalho de uma tarefa contando o progresso.
    fn tarefa<E: ToString>(&self, tarefa: IdTarefa, trabalho: impl FnOnce(&mut dyn FnMut(&str)) -> Result<(), E>) {
        let resultado =
            trabalho(&mut |mensagem| self.enviar(Evento::Progresso { tarefa, mensagem: mensagem.to_owned() }));
        self.enviar(Evento::TarefaConcluida { tarefa, resultado: resultado.map_err(|e| e.to_string()) });
    }

    /// Uma tarefa que muda sandboxes: tira um retrato novo no fim.
    fn tarefa_no_motor(
        &self,
        tarefa: IdTarefa,
        trabalho: impl FnOnce(&mut dyn FnMut(&str)) -> Result<(), crate::ErroDoMotor>,
    ) {
        self.tarefa(tarefa, trabalho);
        self.retratar();
    }

    /// Uma tarefa sobre um projeto na máquina: conta como ele ficou e, se houver uma
    /// janela a posicionar, cuida dela depois de dar a tarefa por concluída.
    fn na_maquina(
        &self,
        tarefa: IdTarefa,
        projeto: &Projeto,
        trabalho: impl FnOnce(&Vigiado) -> Result<Option<(u32, AreaDeTrabalho)>, String>,
    ) {
        // Fora da lista de vigiados (um projeto que acabou de sair dela), vale por esta vez.
        let vigiado = trancar(&self.vigiados).get(&projeto.id).cloned().unwrap_or_else(|| novo_vigiado(projeto));
        let mut janela = None;
        self.tarefa(tarefa, |_| trabalho(&vigiado).map(|feito| janela = feito));
        trancar(&vigiado.vigia).esquecer();
        self.olhar(&vigiado);
        let Some((pid, area)) = janela else { return };
        let vale_a_pena = || {
            let rodando = self.portas.processos.ver(projeto).processo == ProcessoVisto::Rodando { pid };
            rodando && !self.fechando.load(Ordering::Acquire)
        };
        servicos_locais::posicionar(&*self.portas.janelas, pid, &area, &vale_a_pena, &|| vigiado.chegou(pid));
        vigiado.chegou(pid);
    }

    /// Olha o processo e a janela de um projeto e conta o que mudou.
    fn olhar(&self, vigiado: &Vigiado) {
        let mut vigia = trancar(&vigiado.vigia);
        let anotar_area = trancar(&vigiado.a_caminho).is_none();
        let Portas { processos, janelas, .. } = &self.portas;
        if let Some(registro) = vigia.ver(&**processos, &**janelas, &vigiado.projeto, anotar_area) {
            self.enviar(Evento::LocalVisto { projeto: vigiado.projeto.id.clone(), registro });
        }
    }

    /// Passa a vigiar estes projetos e larga os outros. Cada um tem a própria thread,
    /// que termina quando ele sai da lista ou muda de configuração.
    fn vigiar(&self, projetos: Vec<Projeto>) {
        self.enviar(Evento::JanelasVerificadas(self.portas.janelas.disponivel()));
        let mut vigiados = trancar(&self.vigiados);
        vigiados.retain(|_, v| projetos.contains(&v.projeto));
        for projeto in projetos {
            if vigiados.contains_key(&projeto.id) {
                continue;
            }
            let vigiado = novo_vigiado(&projeto);
            vigiados.insert(projeto.id.clone(), vigiado.clone());
            let contexto = self.clone();
            if let Err(erro) = thread::Builder::new().name("vigia".into()).spawn(move || contexto.rondar(&vigiado)) {
                log::error!("não foi possível vigiar {}: {erro}", projeto.id);
            }
        }
    }

    fn rondar(&self, vigiado: &Vigiado) {
        let id = &vigiado.projeto.id;
        let ainda_vale = || {
            let atual = trancar(&self.vigiados).get(id).is_some_and(|v| Arc::ptr_eq(&v.vigia, &vigiado.vigia));
            atual && !self.fechando.load(Ordering::Acquire)
        };
        let mut volta = 0_u64;
        while ainda_vale() {
            if volta.is_multiple_of(2) {
                self.olhar(vigiado);
            }
            let mudanca = trancar(&vigiado.vigia).arquivos(&*self.portas.processos, &vigiado.projeto);
            if let Some(mudanca) = mudanca {
                self.enviar(Evento::ArquivosMudaram { projeto: id.clone(), mudanca, quando: Instant::now() });
            }
            volta += 1;
            thread::sleep(RONDA);
        }
    }

    fn ou_avisar(&self, feito: Result<(), String>) {
        if let Err(erro) = feito {
            self.enviar(Evento::Falhou(erro));
        }
    }

    fn ver_ambiente(&self, ambiente: &Ambiente) {
        let registro = self.portas.ambientes.ver(ambiente);
        self.enviar(Evento::AmbienteVisto { ambiente: ambiente.id.clone(), registro });
    }

    /// Olha os programas de cada ambiente e conta o que mudou.
    fn vigiar_ambientes(&self, ambientes: Vec<Ambiente>) {
        let estes = Arc::new(ambientes);
        *trancar(&self.ambientes) = Arc::clone(&estes);
        let mut vistos = HashMap::new();
        while Arc::ptr_eq(&estes, &trancar(&self.ambientes)) && !self.fechando.load(Ordering::Acquire) {
            for ambiente in estes.iter() {
                let registro = self.portas.ambientes.ver(ambiente);
                if vistos.get(&ambiente.id) != Some(&registro) {
                    vistos.insert(ambiente.id.clone(), registro.clone());
                    self.enviar(Evento::AmbienteVisto { ambiente: ambiente.id.clone(), registro });
                }
            }
            thread::sleep(RONDA);
        }
    }

    fn seguir_trafego(&self, id: Identificador) {
        let (contexto, ambiente) = (self.clone(), id.clone());
        let ao_receber =
            move |troca| contexto.enviar(Evento::TrocaVista { ambiente: ambiente.clone(), troca: Box::new(troca) });
        match self.portas.ambientes.acompanhar_trafego(&id, true, Box::new(ao_receber)) {
            Ok(acompanhamento) => _ = trancar(&self.trafegos).insert(id, acompanhamento),
            Err(erro) => self.enviar(Evento::Falhou(format!("O tráfego não pôde ser lido: {erro}"))),
        }
    }

    fn retratar(&self) {
        let _ordem = trancar(&self.retrato);
        match self.portas.motor.listar() {
            Ok(sandboxes) => self.enviar(Evento::Observado(sandboxes)),
            Err(erro) => self.enviar(Evento::MotorVerificado(Err(erro))),
        }
    }

    fn verificar_motor(&self) {
        let verificado = self.portas.motor.verificar();
        let disponivel = verificado.is_ok();
        self.enviar(Evento::MotorVerificado(verificado));
        if disponivel {
            self.observar();
            self.retratar();
        }
    }

    /// Começa a observar o motor, se já não estiver observando.
    fn observar(&self) {
        let mut observacao = trancar(&self.observacao);
        if observacao.is_some() {
            return;
        }
        let ao_mudar = self.clone();
        let ao_encerrar = self.clone();
        let iniciada = self.portas.motor.observar(
            Box::new(move || ao_mudar.retratar()),
            Box::new(move || {
                if ao_encerrar.fechando.load(Ordering::Acquire) {
                    return;
                }
                trancar(&ao_encerrar.observacao).take();
                thread::sleep(NOVA_TENTATIVA);
                if !ao_encerrar.fechando.load(Ordering::Acquire) {
                    ao_encerrar.verificar_motor();
                }
            }),
        );
        match iniciada {
            Ok(acompanhamento) => *observacao = Some(acompanhamento),
            Err(erro) => self.enviar(Evento::MotorVerificado(Err(erro))),
        }
    }

    fn seguir_logs(&self, fonte: &FonteDeLog, desde: Option<&str>) {
        let ao_receber = {
            let (contexto, fonte) = (self.clone(), fonte.clone());
            Box::new(move |linha| contexto.enviar(Evento::Log { fonte: fonte.clone(), linha }))
        };
        // O mapa fica trancado até o registro: um fim imediato espera e limpa a entrada certa.
        let mut logs = trancar(&self.logs);
        let iniciado = match fonte {
            FonteDeLog::Instancia(alvo) => {
                let (contexto, fonte) = (self.clone(), fonte.clone());
                let ao_encerrar = Box::new(move || {
                    trancar(&contexto.logs).remove(&fonte);
                    contexto.enviar(Evento::LogEncerrado(fonte));
                });
                let motor = &self.portas.motor;
                motor.acompanhar_logs(alvo, desde, true, ao_receber, ao_encerrar).map_err(|e| e.to_string())
            }
            FonteDeLog::Local(projeto) => self.portas.processos.acompanhar_log(projeto, true, ao_receber),
            FonteDeLog::Servico { ambiente, servico } => {
                self.portas.ambientes.acompanhar_log(ambiente, servico, true, ao_receber)
            }
        };
        match iniciado {
            Ok(acompanhamento) => {
                logs.insert(fonte.clone(), acompanhamento);
            }
            Err(erro) => {
                log::warn!("log de {fonte}: {erro}");
                self.enviar(Evento::LogEncerrado(fonte.clone()));
            }
        }
    }
}
