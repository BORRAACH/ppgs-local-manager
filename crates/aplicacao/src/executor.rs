//! Roda os efeitos fora da thread da interface e devolve eventos por um canal.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ppgs_dominio::{AreaDeTrabalho, Identificador, OperacaoGit, Projeto, RefInstancia};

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
    /// Ler o repositório e enviar o retrato também é uma coisa só.
    repositorio: Arc<Mutex<()>>,
    /// Também para os arquivos: uma leitura de antes de uma gravação, contada depois
    /// dela, pareceria uma mudança feita por fora.
    disco: Arc<Mutex<()>>,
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
            repositorio: Arc::default(),
            disco: Arc::default(),
            fechando: Arc::default(),
        };
        (Self { contexto }, receptor)
    }

    pub fn executar(&self, efeito: Efeito) {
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
    }
}

impl Contexto {
    fn enviar(&self, evento: Evento) {
        // O receptor só some quando a janela fecha; aí não há a quem avisar.
        if self.eventos.send(evento).is_ok() {
            (self.despertar)();
        }
    }

    fn realizar(&self, efeito: Efeito) {
        match efeito {
            Efeito::VerificarMotor => self.verificar_motor(),
            Efeito::CarregarProjetos => self.enviar(Evento::ProjetosCarregados(self.portas.projetos.listar())),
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
