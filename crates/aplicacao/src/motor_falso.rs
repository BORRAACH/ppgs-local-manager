//! Um motor em memória, sem containers: serve aos testes e ao modo de
//! demonstração da GUI, que diz claramente que é uma simulação.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use ppgs_dominio::{Identificador, Instancia, Projeto, Rede, RefInstancia, Sandbox};

use crate::logs::Fluxo;
use crate::portas::{
    Acompanhamento, ErroDoMotor, EstadoObservado, InstanciaObservada, LinhaBruta, MotorDeSandbox, SandboxObservado,
};

/// A operação que deve falhar na próxima vez, para testar caminhos de erro.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Falha {
    Verificar,
    CriarSandbox,
    CriarInstancia,
    Parar,
}

struct Maquina {
    estado: EstadoObservado,
    linhas: Vec<LinhaBruta>,
}

struct Ambiente {
    projeto: Identificador,
    rede: Rede,
    maquinas: BTreeMap<Identificador, Maquina>,
}

type Observador = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Mundo {
    ambientes: BTreeMap<Identificador, Ambiente>,
    observadores: BTreeMap<u64, Observador>,
    falhas: HashSet<Falha>,
}

#[derive(Default)]
struct Interior {
    mundo: Mutex<Mundo>,
    mudou: Condvar,
    relogio: AtomicU64,
}

impl Interior {
    fn mundo(&self) -> MutexGuard<'_, Mundo> {
        self.mundo.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn avisar(&self) {
        self.mudou.notify_all();
        let observadores: Vec<_> = self.mundo().observadores.values().cloned().collect();
        for observador in observadores {
            observador();
        }
    }

    fn escrever(&self, alvo: &RefInstancia, fluxo: Fluxo, texto: &str) {
        let tique = self.relogio.fetch_add(1, Ordering::Relaxed);
        let (h, m, s) = (tique / 3600 % 24, tique / 60 % 60, tique % 60);
        let quando = Some(format!("2026-01-01T{h:02}:{m:02}:{s:02}.{tique:09}Z"));
        if let Some(maquina) = self.mundo().maquina(alvo) {
            maquina.linhas.push(LinhaBruta { quando, fluxo, texto: texto.to_owned() });
        }
        self.mudou.notify_all();
    }
}

impl Mundo {
    fn maquina(&mut self, alvo: &RefInstancia) -> Option<&mut Maquina> {
        self.ambientes.get_mut(&alvo.sandbox)?.maquinas.get_mut(&alvo.nome)
    }
}

#[derive(Clone, Default)]
pub struct MotorFalso {
    interior: Arc<Interior>,
    pausa: Duration,
}

impl MotorFalso {
    /// Instantâneo e silencioso, para testes.
    pub fn novo() -> Self {
        Self::default()
    }

    /// Com pausas e logs inventados, para experimentar a interface.
    pub fn demonstracao() -> Self {
        let motor = Self { pausa: Duration::from_millis(450), ..Self::default() };
        let interior = Arc::clone(&motor.interior);
        // A thread vive enquanto o processo viver; a demonstração não tem outro fim.
        thread::spawn(move || {
            for volta in 0..=usize::MAX {
                thread::sleep(Duration::from_millis(700));
                let ativas: Vec<_> = {
                    let mundo = interior.mundo();
                    let rodando = |(id, a): (&Identificador, &Ambiente)| {
                        let id = id.clone();
                        a.maquinas
                            .iter()
                            .filter(|(_, m)| m.estado == EstadoObservado::Rodando)
                            .map(move |(nome, _)| RefInstancia { sandbox: id.clone(), nome: nome.clone() })
                            .collect::<Vec<_>>()
                    };
                    mundo.ambientes.iter().flat_map(rodando).collect()
                };
                for (i, alvo) in ativas.iter().enumerate() {
                    let (fluxo, texto) = fala(volta + i * 3);
                    interior.escrever(alvo, fluxo, texto);
                }
            }
        });
        motor
    }

    /// Faz a próxima chamada dessa operação falhar.
    pub fn falhar_em(&self, falha: Falha) {
        self.interior.mundo().falhas.insert(falha);
    }

    /// Encerra uma instância como se o processo dela tivesse morrido.
    pub fn derrubar(&self, alvo: &RefInstancia, codigo: i32) {
        self.mudar(alvo, EstadoObservado::Encerrado { codigo });
    }

    pub fn escrever(&self, alvo: &RefInstancia, texto: &str) {
        self.interior.escrever(alvo, Fluxo::Saida, texto);
    }

    fn mudar(&self, alvo: &RefInstancia, estado: EstadoObservado) {
        if let Some(maquina) = self.interior.mundo().maquina(alvo) {
            maquina.estado = estado;
        }
        self.interior.avisar();
    }

    fn passo(&self, falha: Option<Falha>) -> Result<(), ErroDoMotor> {
        thread::sleep(self.pausa);
        match falha {
            Some(falha) if self.interior.mundo().falhas.remove(&falha) => {
                Err(ErroDoMotor::Falha(format!("falha simulada em {falha:?}")))
            }
            _ => Ok(()),
        }
    }

    fn exigir(&self, alvo: &RefInstancia) -> Result<(), ErroDoMotor> {
        match self.interior.mundo().maquina(alvo) {
            Some(_) => Ok(()),
            None => Err(ErroDoMotor::Falha(format!("{alvo} não existe"))),
        }
    }
}

/// As falas imitam o formato do log do PPGS-System.
fn fala(volta: usize) -> (Fluxo, &'static str) {
    const FALAS: &[(Fluxo, &str)] = &[
        (Fluxo::Saida, "[descoberta] Anunciando '_pizzaria-rede._tcp.local.' e procurando outras máquinas."),
        (Fluxo::Saida, "[rede] Peer encontrado: maquina-b (172.18.0.3)"),
        (Fluxo::Saida, "[rede] Reconciliação concluída: nada a puxar."),
        (Fluxo::Erro, "[qt/aviso] QML Image: ícone não carregado"),
        (Fluxo::Saida, "[cardapio] Índice de busca montado: 214 itens."),
        (Fluxo::Saida, "[printer/linux] Nenhuma impressora encontrada."),
        (Fluxo::Erro, "[erro] BalcaoController.enviarPedido falhou (o app continua rodando)"),
        (Fluxo::Saida, "[rede] Evento 3f9a propagado para 2 peers."),
    ];
    FALAS.get(volta % FALAS.len()).copied().unwrap_or((Fluxo::Saida, ""))
}

impl MotorDeSandbox for MotorFalso {
    fn verificar(&self) -> Result<String, ErroDoMotor> {
        if self.interior.mundo().falhas.remove(&Falha::Verificar) {
            return Err(ErroDoMotor::Indisponivel("O Docker não está instalado".into()));
        }
        Ok("Simulação".into())
    }

    fn preparar_imagem(&self, _: &Projeto, progresso: &mut dyn FnMut(&str)) -> Result<(), ErroDoMotor> {
        self.passo(None)?;
        progresso("Imagem simulada pronta");
        Ok(())
    }

    fn reservar(&self, projeto: &Projeto) -> Result<Identificador, ErroDoMotor> {
        let mundo = self.interior.mundo();
        (1..1000)
            .filter_map(|n| Identificador::novo(format!("{}-{n}", projeto.id)).ok())
            .find(|id| !mundo.ambientes.contains_key(id))
            .ok_or_else(|| ErroDoMotor::Falha("sandboxes demais".into()))
    }

    fn criar_sandbox(&self, sandbox: &Sandbox) -> Result<(), ErroDoMotor> {
        self.passo(Some(Falha::CriarSandbox))?;
        let ambiente = Ambiente { projeto: sandbox.projeto.clone(), rede: sandbox.rede, maquinas: BTreeMap::new() };
        self.interior.mundo().ambientes.insert(sandbox.id.clone(), ambiente);
        self.interior.avisar();
        Ok(())
    }

    fn criar_instancia(&self, _: &Projeto, sandbox: &Sandbox, instancia: &Instancia) -> Result<(), ErroDoMotor> {
        self.passo(Some(Falha::CriarInstancia))?;
        let maquina = Maquina { estado: EstadoObservado::Rodando, linhas: Vec::new() };
        match self.interior.mundo().ambientes.get_mut(&sandbox.id) {
            Some(ambiente) => ambiente.maquinas.insert(instancia.nome.clone(), maquina),
            None => return Err(ErroDoMotor::Falha(format!("{} não existe", sandbox.id))),
        };
        self.interior.escrever(&sandbox.referencia(&instancia.nome), Fluxo::Saida, "[simulação] instância no ar");
        self.interior.avisar();
        Ok(())
    }

    fn iniciar(&self, alvo: &RefInstancia) -> Result<(), ErroDoMotor> {
        self.passo(None)?;
        self.exigir(alvo)?;
        self.mudar(alvo, EstadoObservado::Rodando);
        Ok(())
    }

    fn parar(&self, alvo: &RefInstancia) -> Result<(), ErroDoMotor> {
        self.passo(Some(Falha::Parar))?;
        self.exigir(alvo)?;
        self.mudar(alvo, EstadoObservado::Encerrado { codigo: 143 });
        Ok(())
    }

    fn remover_sandbox(&self, id: &Identificador) -> Result<(), ErroDoMotor> {
        self.passo(None)?;
        self.interior.mundo().ambientes.remove(id);
        self.interior.avisar();
        Ok(())
    }

    fn listar(&self) -> Result<Vec<SandboxObservado>, ErroDoMotor> {
        let mundo = self.interior.mundo();
        let observar = |(id, a): (&Identificador, &Ambiente)| SandboxObservado {
            id: id.clone(),
            projeto: a.projeto.clone(),
            rede: a.rede,
            instancias: a
                .maquinas
                .iter()
                .map(|(nome, m)| InstanciaObservada { nome: nome.clone(), estado: m.estado })
                .collect(),
        };
        Ok(mundo.ambientes.iter().map(observar).collect())
    }

    fn acompanhar_logs(
        &self,
        alvo: &RefInstancia,
        desde: Option<&str>,
        seguir: bool,
        ao_receber: Box<dyn Fn(LinhaBruta) + Send + Sync>,
        ao_encerrar: Box<dyn FnOnce() + Send>,
    ) -> Result<Acompanhamento, ErroDoMotor> {
        self.exigir(alvo)?;
        let cancelado = Arc::new(AtomicBool::new(false));
        let (interior, alvo, desde) = (Arc::clone(&self.interior), alvo.clone(), desde.map(str::to_owned));
        let parar = Arc::clone(&cancelado);
        thread::spawn(move || {
            let mut vistas = 0;
            loop {
                let mut mundo = interior.mundo();
                let Some(maquina) = mundo.maquina(&alvo) else { break };
                let novas: Vec<_> = maquina.linhas.iter().skip(vistas).cloned().collect();
                let rodando = maquina.estado == EstadoObservado::Rodando;
                vistas += novas.len();
                if novas.is_empty() {
                    if !seguir || !rodando || parar.load(Ordering::Acquire) {
                        break;
                    }
                    let espera = interior.mudou.wait_timeout(mundo, Duration::from_millis(100));
                    drop(espera.unwrap_or_else(PoisonError::into_inner));
                    continue;
                }
                drop(mundo);
                for linha in novas.into_iter().filter(|l| l.quando >= desde) {
                    ao_receber(linha);
                }
            }
            ao_encerrar();
        });
        Ok(Acompanhamento::novo(move || cancelado.store(true, Ordering::Release)))
    }

    fn observar(
        &self,
        ao_mudar: Box<dyn Fn() + Send + Sync>,
        _ao_encerrar: Box<dyn FnOnce() + Send>,
    ) -> Result<Acompanhamento, ErroDoMotor> {
        let chave = self.interior.relogio.fetch_add(1, Ordering::Relaxed);
        self.interior.mundo().observadores.insert(chave, ao_mudar.into());
        let interior = Arc::clone(&self.interior);
        Ok(Acompanhamento::novo(move || {
            interior.mundo().observadores.remove(&chave);
        }))
    }

    fn pasta_de_dados(&self, _: &RefInstancia) -> Option<PathBuf> {
        None
    }
}
