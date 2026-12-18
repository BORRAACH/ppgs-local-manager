//! Rodar um projeto direto na máquina: iniciar e parar lembrando da janela, e
//! vigiar o processo, a janela e os arquivos. A GUI e a CLI usam as mesmas funções.

use std::collections::HashSet;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use ppgs_dominio::{AreaDeTrabalho, Projeto};

use crate::portas::{Janelas, ProcessoVisto, ProcessosLocais, RegistroLocal, Varredura};

/// Quanto esperar pela primeira janela, e por quanto tempo depois dela cuidar das
/// outras: a tela de abertura vem antes da principal, que pode demorar.
const ESPERA: Duration = Duration::from_secs(60);
const ASSENTAR: Duration = Duration::from_secs(20);
const INTERVALO: Duration = Duration::from_millis(100);

/// Onde está a janela principal de um processo.
pub fn area_atual(janelas: &dyn Janelas, pid: u32) -> Option<AreaDeTrabalho> {
    if !janelas.disponivel() {
        return None;
    }
    let abertas = janelas.do_processo(pid).unwrap_or_default();
    abertas.into_iter().max_by_key(|j| j.tamanho).map(|j| j.area)
}

/// Anota onde a janela está agora e devolve o que se sabe do projeto.
fn anotar(processos: &dyn ProcessosLocais, janelas: &dyn Janelas, projeto: &Projeto) -> RegistroLocal {
    let mut registro = processos.ver(projeto);
    if let ProcessoVisto::Rodando { pid } = registro.processo
        && let Some(area) = area_atual(janelas, pid)
        && registro.area.as_ref() != Some(&area)
    {
        match processos.lembrar_area(projeto, &area) {
            Ok(()) => registro.area = Some(area),
            Err(erro) => log::warn!("área de {} não anotada: {erro}", projeto.id),
        }
    }
    registro
}

pub fn parar(processos: &dyn ProcessosLocais, janelas: &dyn Janelas, projeto: &Projeto) -> Result<(), String> {
    anotar(processos, janelas, projeto);
    processos.parar(projeto)
}

/// Para e inicia de novo, mantendo o log. Devolve o PID e a área para onde a
/// janela nova deve voltar.
pub fn reiniciar(
    processos: &dyn ProcessosLocais,
    janelas: &dyn Janelas,
    projeto: &Projeto,
    motivo: &str,
) -> Result<(u32, Option<AreaDeTrabalho>), String> {
    let area = anotar(processos, janelas, projeto).area;
    processos.parar(projeto)?;
    Ok((processos.iniciar(projeto, Some(motivo))?, area))
}

/// Leva as janelas de um processo recém-iniciado para uma área, cada uma uma vez
/// só: depois disso, quem manda é o usuário. Avisa quando a primeira chega e volta
/// quando todas assentam, ou quando `vale_a_pena` diz que não.
pub fn posicionar(
    janelas: &dyn Janelas,
    pid: u32,
    area: &AreaDeTrabalho,
    vale_a_pena: &dyn Fn() -> bool,
    ao_chegar: &dyn Fn(),
) {
    if !janelas.disponivel() {
        return;
    }
    let mut vistas = HashSet::new();
    let mut limite = Instant::now() + ESPERA;
    while Instant::now() < limite && vale_a_pena() {
        for janela in janelas.do_processo(pid).unwrap_or_default() {
            if vistas.contains(&janela.id) {
                continue;
            }
            let primeira = vistas.is_empty();
            if janela.area.seletor != area.seletor
                && let Err(erro) = janelas.levar(&janela, area)
            {
                log::warn!("não foi possível levar a janela para {area}: {erro}");
            }
            vistas.insert(janela.id);
            if primeira {
                limite = Instant::now() + ASSENTAR;
                ao_chegar();
            }
        }
        thread::sleep(INTERVALO);
    }
}

/// Arquivos que mudaram, vistos depois que pararam de mudar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArquivosMudados {
    /// Um deles, para contar ao usuário.
    pub exemplo: PathBuf,
    pub quantos: usize,
}

impl std::fmt::Display for ArquivosMudados {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.quantos {
            0 | 1 => write!(f, "{} mudou", self.exemplo.display()),
            2 => write!(f, "{} e mais 1 arquivo mudaram", self.exemplo.display()),
            n => write!(f, "{} e mais {} arquivos mudaram", self.exemplo.display(), n - 1),
        }
    }
}

/// O que mudou entre duas varreduras, incluindo o que surgiu e o que sumiu.
fn comparar(antes: &Varredura, depois: &Varredura) -> Option<ArquivosMudados> {
    let mudados = depois.iter().filter(|(caminho, marca)| antes.get(*caminho) != Some(marca));
    let sumidos = antes.keys().filter(|caminho| !depois.contains_key(*caminho));
    let mut todos = mudados.map(|(caminho, _)| caminho).chain(sumidos);
    let exemplo = todos.next()?.clone();
    Some(ArquivosMudados { exemplo, quantos: 1 + todos.count() })
}

/// O vigia de um projeto. Quem o usa chama [`Vigia::ver`] e [`Vigia::arquivos`] de
/// tempos em tempos; ele só responde quando algo mudou.
#[derive(Default)]
pub struct Vigia {
    visto: Option<RegistroLocal>,
    base: Option<Varredura>,
    mexendo: Option<Varredura>,
}

impl Vigia {
    /// O estado do processo e da janela, se mudou desde a última vez. Com `anotar_area`
    /// falso, a posição da janela é ignorada: ela ainda está a caminho.
    pub fn ver(
        &mut self,
        processos: &dyn ProcessosLocais,
        janelas: &dyn Janelas,
        projeto: &Projeto,
        anotar_area: bool,
    ) -> Option<RegistroLocal> {
        let visto = if anotar_area { anotar(processos, janelas, projeto) } else { processos.ver(projeto) };
        if self.visto.as_ref() == Some(&visto) {
            return None;
        }
        self.visto = Some(visto.clone());
        Some(visto)
    }

    /// Faz o próximo [`Vigia::ver`] responder mesmo que nada tenha mudado.
    pub fn esquecer(&mut self) {
        self.visto = None;
    }

    /// Os arquivos que mudaram. Espera duas varreduras iguais, para uma troca de
    /// branch ou um "salvar tudo" contar como uma mudança só.
    pub fn arquivos(&mut self, processos: &dyn ProcessosLocais, projeto: &Projeto) -> Option<ArquivosMudados> {
        let agora = processos.varrer(projeto);
        let Some(base) = &self.base else {
            self.base = Some(agora);
            return None;
        };
        if *base == agora {
            self.mexendo = None;
            return None;
        }
        if self.mexendo.as_ref() != Some(&agora) {
            self.mexendo = Some(agora);
            return None;
        }
        let mudou = comparar(base, &agora);
        self.base = Some(agora);
        self.mexendo = None;
        mudou
    }
}

/// Segura o reinício automático quando o próprio programa mexe no que é observado:
/// sem isto, ele reiniciaria para sempre.
#[derive(Clone, Debug, Default)]
pub struct FreioDeReinicio {
    recentes: Vec<Instant>,
}

impl FreioDeReinicio {
    pub const MAXIMO: usize = 5;
    const JANELA: Duration = Duration::from_secs(60);

    /// Registra um reinício; `false` quando já houve reinícios demais no último minuto.
    pub fn permite(&mut self, agora: Instant) -> bool {
        self.recentes.retain(|antes| agora.saturating_duration_since(*antes) < Self::JANELA);
        if self.recentes.len() >= Self::MAXIMO {
            return false;
        }
        self.recentes.push(agora);
        true
    }

    pub fn soltar(&mut self) {
        self.recentes.clear();
    }
}
