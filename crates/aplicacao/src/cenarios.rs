//! Roda os cenários de teste: põe de pé o que cada um pede, segue os passos até o primeiro
//! que falhar e conta o que viu. A GUI e a CLI usam as mesmas funções.

use std::collections::BTreeSet;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use chrono::{Days, Local};
use ppgs_dominio::{
    Acao, Ambiente, Cenario, Conferencia, Espera, Falha, Guardados, Identificador, Lugar, Palco, Passo,
    PedidoDeSandbox, Projeto, RefInstancia, Requisicao, Sandbox, Troca,
};
use serde_json::Value;

use crate::portas::{Acompanhamento, Ambientes, LinhaBruta, MotorDeSandbox, ProjetoComDefeito};
use crate::servicos::{self, Operacao};
use crate::trafego::{desfecho, entre, rotineira};

/// De quanto em quanto tempo olhar se desistiram, mesmo sem nada novo.
const OLHADA: Duration = Duration::from_millis(100);
/// Quanto esperar a gravação de uma requisição que já foi respondida.
const ESPERA_DA_GRAVACAO: Duration = Duration::from_secs(3);
/// Quanto esperar os programas ficarem prontos, e de quanto em quanto tempo perguntar.
const ESPERA_DOS_PROGRAMAS: Duration = Duration::from_secs(60);
const ENTRE_CONSULTAS: Duration = Duration::from_millis(250);
/// Quantas das últimas requisições ou linhas contar quando algo falha.
const CONTADAS: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Situacao {
    Passou,
    Falhou(String),
    /// Um passo anterior falhou, ou se desistiu antes.
    Pulado,
}

/// Como um cenário terminou.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relatorio {
    pub cenario: Identificador,
    pub nome: String,
    /// Cada passo, na ordem, com quanto demorou.
    pub passos: Vec<(String, Situacao, Duration)>,
    /// O que impediu o cenário de começar ou de ser desfeito.
    pub erro: Option<String>,
    pub duracao: Duration,
    /// O sandbox que ficou para investigar.
    pub mantido: Option<Identificador>,
    pub interrompido: bool,
}

impl Relatorio {
    pub fn passou(&self) -> bool {
        self.erro.is_none() && !self.interrompido && self.passos.iter().all(|(_, s, _)| *s == Situacao::Passou)
    }

    /// Por que não passou, em uma linha ou mais.
    pub fn motivo(&self) -> Option<String> {
        let passo = self.passos.iter().find_map(|(nome, situacao, _)| match situacao {
            Situacao::Falhou(motivo) => Some(format!("{nome}: {motivo}")),
            _ => None,
        });
        passo.or_else(|| self.erro.clone()).or_else(|| self.interrompido.then(|| "Interrompido".into()))
    }
}

/// O que se conta enquanto um cenário roda.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Andamento {
    Preparando(String),
    /// O passo com esta posição começou.
    Passo(usize),
}

/// Do que os cenários precisam.
pub struct Bancada<'a> {
    pub motor: &'a dyn MotorDeSandbox,
    pub ambientes: &'a dyn Ambientes,
    pub projetos: &'a [Projeto],
    pub descritos: &'a [Ambiente],
    /// Diz se desistiram.
    pub desistiu: &'a (dyn Fn() -> bool + Sync),
}

/// Algo que chega por outra thread enquanto um passo espera.
struct Chegada<T>(Arc<(Mutex<Vec<T>>, Condvar)>);

impl<T> Clone for Chegada<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Send + 'static> Chegada<T> {
    fn nova() -> Self {
        Self(Arc::new((Mutex::new(Vec::new()), Condvar::new())))
    }

    fn ver(&self) -> MutexGuard<'_, Vec<T>> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn receptor(&self) -> Box<dyn Fn(T) + Send + Sync> {
        let chegada = self.clone();
        Box::new(move |novo| {
            chegada.ver().push(novo);
            chegada.0.1.notify_all();
        })
    }

    /// Espera até `achar` responder. `None` se o tempo acabar ou se desistirem.
    fn esperar<R>(
        &self,
        limite: Duration,
        desistiu: &dyn Fn() -> bool,
        mut achar: impl FnMut(&[T]) -> Option<R>,
    ) -> Option<R> {
        let fim = Instant::now() + limite;
        let mut vistas = self.ver();
        loop {
            if let Some(achado) = achar(&vistas) {
                return Some(achado);
            }
            if Instant::now() >= fim || desistiu() {
                return None;
            }
            vistas = self.0.1.wait_timeout(vistas, OLHADA).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

/// O que está de pé para um cenário.
struct Montado<'a> {
    bancada: &'a Bancada<'a>,
    sandbox: Identificador,
    /// Os programas que os passos podem citar.
    programas: Vec<Identificador>,
    /// A descrição com o nome do palco, se o cenário é de um ambiente.
    ambiente: Option<Ambiente>,
    trocas: Chegada<Troca>,
    _trafego: Option<Acompanhamento>,
    /// As trocas que já serviram a um passo.
    usadas: BTreeSet<u64>,
}

/// Roda um cenário do começo ao fim, sem deixar nada de pé.
pub fn executar(bancada: &Bancada<'_>, cenario: &Cenario, contar: &mut dyn FnMut(Andamento)) -> Relatorio {
    let comeco = Instant::now();
    let mut relatorio = Relatorio {
        cenario: cenario.id.clone(),
        nome: cenario.nome.clone(),
        passos: cenario.passos.iter().map(|p| (p.nome.clone(), Situacao::Pulado, Duration::ZERO)).collect(),
        erro: None,
        duracao: Duration::ZERO,
        mantido: None,
        interrompido: false,
    };
    match montar(bancada, cenario, contar) {
        Ok(mut montado) => {
            match montado.esperar_programas(contar) {
                Ok(()) => seguir_passos(&mut montado, cenario, &mut relatorio, contar),
                Err(_) if (bancada.desistiu)() => relatorio.interrompido = true,
                Err(erro) => relatorio.erro = Some(erro),
            }
            contar(Andamento::Preparando("Encerrando…".into()));
            desmontar(montado, cenario, &mut relatorio);
        }
        Err(erro) => relatorio.erro = Some(erro),
    }
    relatorio.duracao = comeco.elapsed();
    relatorio
}

fn projeto<'a>(bancada: &Bancada<'a>, id: &Identificador) -> Result<&'a Projeto, String> {
    bancada.projetos.iter().find(|p| p.id == *id).ok_or_else(|| format!("o projeto {id} não está cadastrado"))
}

fn montar<'a>(
    bancada: &'a Bancada<'a>,
    cenario: &Cenario,
    contar: &mut dyn FnMut(Andamento),
) -> Result<Montado<'a>, String> {
    let sandbox = cenario.id_do_palco()?;
    let mut progresso = |texto: &str| contar(Andamento::Preparando(texto.to_owned()));
    progresso("Desfazendo o que sobrou da última vez…");
    match &cenario.palco {
        Palco::Ambiente(id) => {
            let descrito = bancada.descritos.iter().find(|a| a.id == *id);
            let descrito = descrito.ok_or_else(|| format!("o ambiente {id} não existe"))?;
            let ambiente = Ambiente { id: sandbox.clone(), ..descrito.clone() };
            bancada.ambientes.apagar(&ambiente)?;
            // Sem porta no navegador: ela pode estar em uso pelo mesmo ambiente, aberto à parte.
            let sem_navegador = |p: &Projeto| Projeto { local: None, ..p.clone() };
            let projetos: Vec<_> = bancada.projetos.iter().map(sem_navegador).collect();
            let iniciado = bancada.ambientes.iniciar(&ambiente, &projetos, Lugar::Isolado, &mut progresso);
            let trocas = Chegada::nova();
            let trafego =
                iniciado.and_then(|()| bancada.ambientes.acompanhar_trafego(&sandbox, true, trocas.receptor()));
            let trafego = trafego.map_err(|erro| match bancada.ambientes.apagar(&ambiente) {
                Ok(()) => erro,
                Err(sobra) => format!("{erro}\nAlém disso, não deu para desfazer: {sobra}"),
            })?;
            Ok(Montado {
                bancada,
                sandbox,
                programas: ambiente.servicos.iter().map(|s| s.nome.clone()).collect(),
                ambiente: Some(ambiente),
                trocas,
                _trafego: Some(trafego),
                usadas: BTreeSet::new(),
            })
        }
        Palco::Sandbox { projeto: id, instancias, rede } => {
            let projeto = projeto(bancada, id)?;
            let pedido = PedidoDeSandbox { projeto: id.clone(), quantidade: *instancias, rede: *rede };
            let novo = Sandbox::do_pedido(sandbox.clone(), &pedido).map_err(|e| e.to_string())?;
            bancada.motor.remover_sandbox(&sandbox).map_err(|e| e.to_string())?;
            servicos::montar_sandbox(bancada.motor, projeto, &novo, &mut progresso).map_err(|e| e.to_string())?;
            Ok(Montado {
                bancada,
                sandbox,
                programas: novo.instancias.into_iter().map(|i| i.nome).collect(),
                ambiente: None,
                trocas: Chegada::nova(),
                _trafego: None,
                usadas: BTreeSet::new(),
            })
        }
    }
}

fn seguir_passos(
    montado: &mut Montado<'_>,
    cenario: &Cenario,
    relatorio: &mut Relatorio,
    contar: &mut dyn FnMut(Andamento),
) {
    let amanha = Local::now().date_naive() + Days::new(1);
    let mut guardados = Guardados::from([(Cenario::AMANHA.to_owned(), amanha.to_string())]);
    for (i, (passo, (_, situacao, duracao))) in cenario.passos.iter().zip(&mut relatorio.passos).enumerate() {
        if (montado.bancada.desistiu)() {
            relatorio.interrompido = true;
            return;
        }
        contar(Andamento::Passo(i));
        let comeco = Instant::now();
        let feito = passo.preencher(&guardados).and_then(|passo| montado.fazer(&passo, &mut guardados));
        *duracao = comeco.elapsed();
        match feito {
            Ok(()) => *situacao = Situacao::Passou,
            // O passo falhou porque pararam de esperar por ele.
            Err(_) if (montado.bancada.desistiu)() => relatorio.interrompido = true,
            Err(motivo) => *situacao = Situacao::Falhou(motivo),
        }
        if *situacao != Situacao::Passou {
            return;
        }
    }
}

/// Remove tudo, ou só para, se for para investigar.
fn desmontar(montado: Montado<'_>, cenario: &Cenario, relatorio: &mut Relatorio) {
    let falhou = relatorio.erro.is_some() || relatorio.passos.iter().any(|(_, s, _)| matches!(s, Situacao::Falhou(_)));
    let manter = falhou || (cenario.manter && !relatorio.interrompido);
    let Montado { bancada, sandbox, programas, ambiente, .. } = montado;
    let feito = match (&ambiente, manter) {
        (Some(ambiente), true) => bancada.ambientes.parar(ambiente, &mut |_| {}),
        (Some(ambiente), false) => bancada.ambientes.apagar(ambiente),
        (None, true) => {
            let alvos: Vec<_> =
                programas.into_iter().map(|nome| RefInstancia { sandbox: sandbox.clone(), nome }).collect();
            servicos::operar(bancada.motor, Operacao::Parar, &alvos, &mut |_| {}).map_err(|e| e.to_string())
        }
        (None, false) => bancada.motor.remover_sandbox(&sandbox).map_err(|e| e.to_string()),
    };
    let sobra = feito.err().map(|erro| format!("o que foi criado não pôde ser encerrado: {erro}"));
    relatorio.erro = relatorio.erro.take().or(sobra);
    relatorio.mantido = manter.then_some(sandbox);
}

impl Montado<'_> {
    /// Espera cada destino que diz como se sabe que está pronto: um programa que acabou de
    /// subir recusaria o primeiro passo.
    fn esperar_programas(&mut self, contar: &mut dyn FnMut(Andamento)) -> Result<(), String> {
        let ligacoes = self.ambiente.as_ref().map(|a| a.ligacoes.clone()).unwrap_or_default();
        let espera = Espera { codigo: Some(200), no_contrato: false, ..Espera::default() };
        for ligacao in &ligacoes {
            let Some(consulta) = ligacao.consulta_de_prontidao() else { continue };
            contar(Andamento::Preparando("Esperando os programas ficarem prontos…".into()));
            let fim = Instant::now() + ESPERA_DOS_PROGRAMAS;
            while let Err(motivo) = self.requisitar(&consulta, &espera, &mut Guardados::new()) {
                if Instant::now() >= fim || (self.bancada.desistiu)() {
                    return Err(format!("{} não ficou pronto: {motivo}", ligacao.para));
                }
                thread::sleep(ENTRE_CONSULTAS);
            }
        }
        Ok(())
    }

    fn fazer(&mut self, passo: &Passo, guardados: &mut Guardados) -> Result<(), String> {
        match &passo.acao {
            Acao::Iniciar(quem) => self.operar(Operacao::Iniciar, quem),
            Acao::Parar(quem) => self.operar(Operacao::Parar, quem),
            Acao::Reiniciar(quem) => self.operar(Operacao::Reiniciar, quem),
            Acao::EsperarLog { texto, em } => self.esperar_log(texto, em.as_ref(), passo.limite),
            Acao::Executar { comando, em, saida_contem } => {
                let alvo = self.alvo(em)?;
                let saida =
                    self.bancada.motor.executar(&alvo, comando, passo.limite).map_err(|erro| erro.to_string())?;
                if saida.codigo != 0 {
                    return Err(format!("terminou com código {}\n{}", saida.codigo, o_fim(&saida.texto)));
                }
                match saida_contem {
                    Some(trecho) if !saida.texto.contains(trecho.as_str()) => {
                        Err(format!("a saída não tem {trecho:?}\n{}", o_fim(&saida.texto)))
                    }
                    _ => Ok(()),
                }
            }
            Acao::ProvocarFalha(falha) => self.bancada.ambientes.provocar(&self.sandbox, *falha),
            Acao::Requisitar { requisicao, espera } => self.requisitar(requisicao, espera, guardados),
            Acao::EsperarRequisicao { de, metodo, caminho, espera } => {
                let pronta = |t: &Troca| {
                    let mesmo = t.caminho == *caminho || t.caminho.split('?').next() == Some(caminho.as_str());
                    mesmo && t.metodo == *metodo && t.avulsa.is_none() && de.as_ref().is_none_or(|de| t.de == *de)
                };
                let rota = format!("{metodo} {caminho}");
                self.esperar_requisicao(&rota, &pronta, espera, passo.limite, guardados)
            }
        }
    }

    fn alvo(&self, quem: &Identificador) -> Result<RefInstancia, String> {
        if self.programas.contains(quem) {
            return Ok(RefInstancia { sandbox: self.sandbox.clone(), nome: quem.clone() });
        }
        let nomes: Vec<_> = self.programas.iter().map(Identificador::como_str).collect();
        Err(format!("{quem} não faz parte do cenário; use {}", nomes.join(", ")))
    }

    fn operar(&self, operacao: Operacao, quem: &Identificador) -> Result<(), String> {
        servicos::operar(self.bancada.motor, operacao, &[self.alvo(quem)?], &mut |_| {}).map_err(|e| e.to_string())
    }

    fn esperar_log(&self, texto: &str, em: Option<&Identificador>, limite: Duration) -> Result<(), String> {
        let fim = Instant::now() + limite;
        for quem in em.map_or(self.programas.as_slice(), std::slice::from_ref) {
            let alvo = self.alvo(quem)?;
            let linhas = Chegada::<LinhaBruta>::nova();
            let motor = self.bancada.motor;
            let _seguindo = motor
                .acompanhar_logs(&alvo, None, true, linhas.receptor(), Box::new(|| ()))
                .map_err(|e| e.to_string())?;
            let resta = fim.saturating_duration_since(Instant::now());
            let achar = |vistas: &[LinhaBruta]| vistas.iter().any(|l| l.texto.contains(texto)).then_some(());
            if linhas.esperar(resta, self.bancada.desistiu, achar).is_none() {
                let vistas: Vec<_> = linhas.ver().iter().map(|l| l.texto.clone()).collect();
                return Err(format!("{texto:?} não apareceu no log de {quem}\n{}", o_fim(&vistas.join("\n"))));
            }
        }
        Ok(())
    }

    fn requisitar(
        &mut self,
        requisicao: &Requisicao,
        espera: &Espera,
        guardados: &mut Guardados,
    ) -> Result<(), String> {
        let ambiente = self.ambiente.as_ref().ok_or("este cenário não tem ligações")?;
        let marca = self.bancada.ambientes.enviar(ambiente, requisicao)?;
        // Uma falha provocada pode responder sem que se veja: quem conta é a gravação.
        let achar = |vistas: &[Troca]| vistas.iter().find(|t| t.avulsa == Some(marca)).cloned();
        let troca = self.trocas.esperar(ESPERA_DA_GRAVACAO, self.bancada.desistiu, achar);
        let troca = troca.ok_or("a requisição foi enviada, mas a escuta não a gravou")?;
        self.usadas.insert(troca.numero);
        self.cumpre(&troca, espera)?;
        guardar(&troca, espera, guardados)
    }

    fn esperar_requisicao(
        &mut self,
        rota: &str,
        pronta: &dyn Fn(&Troca) -> bool,
        espera: &Espera,
        limite: Duration,
        guardados: &mut Guardados,
    ) -> Result<(), String> {
        let mut recusa = None;
        let achada = self.trocas.esperar(limite, self.bancada.desistiu, |vistas| {
            // Pode vir antes uma que ainda não é a certa: um erro que o programa tenta de novo.
            vistas.iter().filter(|t| pronta(t) && !self.usadas.contains(&t.numero)).find_map(|troca| {
                match self.cumpre(troca, espera) {
                    Ok(()) => Some(troca.clone()),
                    Err(motivo) => {
                        recusa = Some(motivo);
                        None
                    }
                }
            })
        });
        let Some(troca) = achada else {
            let motivo = match recusa {
                Some(recusa) => format!("{rota} veio, mas não como se espera: {recusa}"),
                None => format!("{rota} não veio em {} s", limite.as_secs()),
            };
            return Err(format!("{motivo}\n{}", self.o_que_passou()));
        };
        self.usadas.insert(troca.numero);
        guardar(&troca, espera, guardados)
    }

    fn cumpre(&self, troca: &Troca, espera: &Espera) -> Result<(), String> {
        let perdida = matches!(troca.falha, Some(Falha::ForaDoAr | Falha::RespostaPerdida));
        let resposta = troca.resposta.as_ref().ok().filter(|_| !perdida);
        if espera.sem_resposta {
            return match resposta {
                Some(r) => Err(format!("deveria ficar sem resposta, mas recebeu {}", r.codigo)),
                None => Ok(()),
            };
        }
        let Some(resposta) = resposta else {
            return Err(format!("ficou sem resposta ({})", desfecho(troca)));
        };
        if let Some(codigo) = espera.codigo
            && resposta.codigo != codigo
        {
            return Err(format!(
                "esperava o código {codigo}, mas veio {}\n{}",
                resposta.codigo, resposta.mensagem.corpo
            ));
        }
        if let Some(trecho) = &espera.resposta_contem
            && !resposta.mensagem.corpo.contains(trecho.as_str())
        {
            return Err(format!("a resposta não tem {trecho:?}\n{}", resposta.mensagem.corpo));
        }
        if espera.no_contrato
            && let Some(Conferencia::Quebra(quebras)) = self.ambiente.as_ref().map(|a| a.conferir_troca(troca))
        {
            let quebras: Vec<_> = quebras.iter().map(ToString::to_string).collect();
            return Err(format!("fora do contrato\n{}", quebras.join("\n")));
        }
        Ok(())
    }

    fn o_que_passou(&self) -> String {
        let vistas = self.trocas.ver();
        let mut ultimas: Vec<_> = vistas.iter().rev().filter(|t| !rotineira(t)).take(CONTADAS).collect();
        if ultimas.is_empty() {
            return "Nada além de consultas de rotina passou pela escuta.".into();
        }
        ultimas.reverse();
        let linha = |t: &&Troca| format!("{}: {} {}: {}", entre(&t.de, &t.para), t.metodo, t.caminho, desfecho(t));
        format!("O que passou por último:\n{}", ultimas.iter().map(linha).collect::<Vec<_>>().join("\n"))
    }
}

/// As últimas linhas de um texto, que é onde costuma estar o erro.
fn o_fim(texto: &str) -> String {
    let linhas: Vec<_> = texto.trim_end().lines().collect();
    linhas.get(linhas.len().saturating_sub(CONTADAS)..).unwrap_or_default().join("\n")
}

fn guardar(troca: &Troca, espera: &Espera, guardados: &mut Guardados) -> Result<(), String> {
    if espera.guardar.is_empty() {
        return Ok(());
    }
    let corpo = troca.resposta.as_ref().map(|r| r.mensagem.corpo.as_str()).unwrap_or_default();
    let corpo: Value = serde_json::from_str(corpo).map_err(|_| "a resposta não é JSON: nada a guardar")?;
    for (nome, ponteiro) in &espera.guardar {
        let valor = corpo.pointer(ponteiro).ok_or_else(|| format!("a resposta não tem {ponteiro}"))?;
        let texto = valor.as_str().map_or_else(|| valor.to_string(), str::to_owned);
        guardados.insert(nome.clone(), texto);
    }
    Ok(())
}

/// Os cenários pedidos, ou todos. Um pedido que não existe, ou que não pôde ser lido, é erro.
pub fn escolher(lidos: Vec<Result<Cenario, ProjetoComDefeito>>, pedidos: &[String]) -> Result<Vec<Cenario>, String> {
    let (bons, ruins): (Vec<_>, Vec<_>) = lidos.into_iter().partition(Result::is_ok);
    let ruins: Vec<_> = ruins.into_iter().filter_map(Result::err).collect();
    let defeito = |d: &ProjetoComDefeito| format!("{}: {}", d.caminho.display(), d.motivo);
    let mut bons: Vec<_> = bons.into_iter().flatten().collect();
    if pedidos.is_empty() {
        // Calar sobre um arquivo com defeito faria parecer que tudo foi testado.
        return match ruins.is_empty() {
            true => Ok(bons),
            false => Err(ruins.iter().map(defeito).collect::<Vec<_>>().join("\n")),
        };
    }
    for pedido in pedidos {
        if !bons.iter().any(|c| c.id.como_str() == pedido) {
            let dele = ruins.iter().find(|d| d.caminho.file_stem().is_some_and(|n| n == pedido.as_str()));
            return Err(
                dele.map_or_else(|| format!("o cenário {pedido} não existe (veja com: testar --listar)"), defeito)
            );
        }
    }
    bons.retain(|c| pedidos.iter().any(|p| c.id.como_str() == p));
    Ok(bons)
}

/// O teste que repete uma troca gravada em um ambiente novo e espera a mesma resposta.
pub fn de_troca(ambiente: &Identificador, nome: &str, troca: &Troca) -> Result<Cenario, String> {
    if troca.falha.is_some() {
        return Err("Uma falha provocada mudou esta resposta: escolha outra requisição".into());
    }
    let Ok(resposta) = &troca.resposta else {
        return Err("Esta requisição não teve resposta para conferir".into());
    };
    let nome = nome.trim();
    let id = Identificador::de_titulo(nome).ok_or("Dê um nome com ao menos uma letra")?;
    let passo = Passo {
        nome: format!("{} {} responde {}", troca.metodo, troca.caminho, resposta.codigo),
        acao: Acao::Requisitar {
            requisicao: Requisicao::de_troca(troca)?,
            espera: Espera { codigo: Some(resposta.codigo), ..Espera::default() },
        },
        limite: Passo::LIMITE,
    };
    let palco = Palco::Ambiente(ambiente.clone());
    let cenario = Cenario { id, nome: nome.to_owned(), palco, manter: false, passos: vec![passo] };
    cenario.conferir()?;
    Ok(cenario)
}

/// Os relatórios no formato JUnit, que os serviços de integração contínua leem.
pub fn junit(relatorios: &[Relatorio]) -> String {
    let segundos = |d: Duration| format!("{:.3}", d.as_secs_f64());
    let mut xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites>\n".to_owned();
    for r in relatorios {
        let quantos = |qual: fn(&Situacao) -> bool| r.passos.iter().filter(|(_, s, _)| qual(s)).count();
        let erro = r.erro.clone().or_else(|| r.interrompido.then(|| "interrompido".to_owned()));
        xml.push_str(&format!(
            "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" skipped=\"{}\" errors=\"{}\" time=\"{}\">\n",
            escapar(&r.nome),
            r.passos.len() + usize::from(erro.is_some()),
            quantos(|s| matches!(s, Situacao::Falhou(_))),
            quantos(|s| *s == Situacao::Pulado),
            usize::from(erro.is_some()),
            segundos(r.duracao)
        ));
        let caso = |nome: &str, tempo: Duration, dentro: &str| {
            let (nome, grupo, tempo) = (escapar(nome), escapar(r.cenario.como_str()), segundos(tempo));
            format!("    <testcase name=\"{nome}\" classname=\"{grupo}\" time=\"{tempo}\">{dentro}</testcase>\n")
        };
        for (nome, situacao, tempo) in &r.passos {
            let dentro = match situacao {
                Situacao::Passou => String::new(),
                Situacao::Pulado => "<skipped/>".into(),
                Situacao::Falhou(motivo) => {
                    let resumo = escapar(motivo.lines().next().unwrap_or_default());
                    format!("<failure message=\"{resumo}\">{}</failure>", escapar(motivo))
                }
            };
            xml.push_str(&caso(nome, *tempo, &dentro));
        }
        if let Some(erro) = erro {
            let dentro = format!("<error message=\"{}\"/>", escapar(&erro));
            xml.push_str(&caso("preparo e limpeza", Duration::ZERO, &dentro));
        }
        xml.push_str("  </testsuite>\n");
    }
    xml.push_str("</testsuites>\n");
    xml
}

/// Para dentro de um XML. Os caracteres de controle de um log não cabem nele.
fn escapar(texto: &str) -> String {
    let mut pronto = String::with_capacity(texto.len());
    for c in texto.chars() {
        match c {
            '&' => pronto.push_str("&amp;"),
            '<' => pronto.push_str("&lt;"),
            '>' => pronto.push_str("&gt;"),
            '"' => pronto.push_str("&quot;"),
            '\n' => pronto.push_str("&#10;"),
            c if c.is_control() => pronto.push(' '),
            c => pronto.push(c),
        }
    }
    pronto
}

#[cfg(test)]
#[path = "cenarios_testes.rs"]
mod testes;
