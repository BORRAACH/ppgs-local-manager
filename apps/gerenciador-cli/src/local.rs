//! `local …`: um projeto rodando direto na máquina.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use clap::Subcommand;
use ppgs_aplicacao::servicos_locais::{self, FreioDeReinicio, Vigia};
use ppgs_aplicacao::{Janelas, ProcessoVisto, ProcessosLocais, RepositorioDePreferencias};
use ppgs_dominio::{AreaDeTrabalho, OndeAbrir, Projeto};
use ppgs_infra::{Hyprland, Pastas, PreferenciasEmToml, ProcessosNaMaquina, pastas};

use crate::{Resultado, mostrar, progresso};

const RONDA: Duration = Duration::from_millis(500);

#[derive(Subcommand)]
pub enum Comando {
    /// Inicia o projeto, que continua rodando depois deste comando
    Iniciar {
        projeto: String,
        /// Abre a janela no workspace em que ela estava da última vez
        #[arg(long)]
        no_anterior: bool,
        /// Abre a janela no workspace atual
        #[arg(long, conflicts_with = "no_anterior")]
        aqui: bool,
    },
    /// Encerra o projeto
    Parar { projeto: String },
    /// Encerra e inicia de novo, no mesmo workspace
    Reiniciar { projeto: String },
    /// Abre no navegador o projeto que está rodando
    Abrir { projeto: String },
    /// Mostra se está rodando e em que workspace
    Estado { projeto: String },
    /// Mostra o log
    Logs {
        projeto: String,
        /// Continua mostrando até Ctrl+C
        #[arg(short, long)]
        seguir: bool,
    },
    /// Reinicia o projeto a cada arquivo alterado, até Ctrl+C
    ///
    /// Inicia o projeto se ele estiver parado. Ctrl+C encerra só a vigia. Com a
    /// janela do gerenciador aberta, ela já faz isto.
    Vigiar { projeto: String },
}

impl Comando {
    pub fn projeto(&self) -> &str {
        match self {
            Self::Iniciar { projeto, .. }
            | Self::Parar { projeto }
            | Self::Reiniciar { projeto }
            | Self::Abrir { projeto }
            | Self::Estado { projeto }
            | Self::Logs { projeto, .. }
            | Self::Vigiar { projeto } => projeto,
        }
    }
}

struct Maquina {
    processos: Arc<ProcessosNaMaquina>,
    janelas: Arc<Hyprland>,
    preferencias: PreferenciasEmToml,
}

pub fn executar(pastas: &Pastas, projeto: &Projeto, comando: &Comando) -> Resultado {
    let maquina = Maquina {
        processos: Arc::new(ProcessosNaMaquina::novo(pastas.locais())),
        janelas: Arc::new(Hyprland::default()),
        preferencias: PreferenciasEmToml::nova(&pastas.config),
    };
    match comando {
        Comando::Iniciar { no_anterior, aqui, .. } => {
            let onde = match (no_anterior, aqui) {
                (true, _) => Some(OndeAbrir::Anterior),
                (_, true) => Some(OndeAbrir::Atual),
                _ => None,
            };
            let (pid, area) = maquina.iniciar(projeto, onde)?;
            println!("{pid}");
            maquina.posicionar(projeto, pid, area.as_ref());
            Ok(())
        }
        Comando::Parar { .. } => {
            if !matches!(maquina.processos.ver(projeto).processo, ProcessoVisto::Rodando { .. }) {
                return Err(format!("{} não está rodando", projeto.nome));
            }
            servicos_locais::parar(&*maquina.processos, &*maquina.janelas, projeto)
        }
        Comando::Reiniciar { .. } => {
            let (pid, area) = maquina.reiniciar(projeto, "reinício pedido")?;
            println!("{pid}");
            maquina.posicionar(projeto, pid, area.as_ref());
            Ok(())
        }
        Comando::Abrir { .. } => maquina.abrir(projeto),
        Comando::Estado { .. } => {
            maquina.estado(projeto);
            Ok(())
        }
        Comando::Logs { seguir, .. } => {
            let _seguindo =
                maquina.processos.acompanhar_log(&projeto.id, *seguir, Box::new(|linha| mostrar(&linha.texto)))?;
            if *seguir {
                loop {
                    thread::park();
                }
            }
            Ok(())
        }
        Comando::Vigiar { .. } => maquina.vigiar(projeto),
    }
}

impl Maquina {
    /// Sem dizer onde, vale a preferência; e "perguntar", aqui, é o workspace atual.
    fn iniciar(&self, projeto: &Projeto, onde: Option<OndeAbrir>) -> Resultado<(u32, Option<AreaDeTrabalho>)> {
        let lembrada = self.processos.ver(projeto).area.filter(|_| self.janelas.disponivel());
        let onde = onde.unwrap_or_else(|| self.preferencias.ler().local(&projeto.id).ao_iniciar);
        if let (OndeAbrir::Perguntar, Some(area)) = (onde, &lembrada) {
            progresso(&format!("abrindo no workspace atual; para abrir no {area}, use --no-anterior"));
        }
        let pid = self.processos.iniciar(projeto, None)?;
        Ok((pid, lembrada.filter(|_| onde == OndeAbrir::Anterior)))
    }

    fn reiniciar(&self, projeto: &Projeto, motivo: &str) -> Resultado<(u32, Option<AreaDeTrabalho>)> {
        servicos_locais::reiniciar(&*self.processos, &*self.janelas, projeto, motivo)
    }

    fn posicionar(&self, projeto: &Projeto, pid: u32, area: Option<&AreaDeTrabalho>) {
        if let Some(area) = area {
            progresso(&format!("levando a janela para o {area}…"));
            let roda = || self.processos.ver(projeto).processo == ProcessoVisto::Rodando { pid };
            servicos_locais::posicionar(&*self.janelas, pid, area, &roda, &|| ());
        }
    }

    fn abrir(&self, projeto: &Projeto) -> Resultado {
        let endereco = projeto.local.as_ref().and_then(|l| l.endereco());
        let endereco = endereco.ok_or_else(|| format!("{} não tem local.porta no projeto.toml", projeto.nome))?;
        if !matches!(self.processos.ver(projeto).processo, ProcessoVisto::Rodando { .. }) {
            return Err(format!("{} não está rodando (inicie com: local iniciar {})", projeto.nome, projeto.id));
        }
        println!("{endereco}");
        pastas::abrir(endereco.as_ref())
    }

    fn estado(&self, projeto: &Projeto) {
        let registro = self.processos.ver(projeto);
        let (situacao, area) = match registro.processo {
            ProcessoVisto::Rodando { pid } => {
                (format!("em execução\tpid {pid}"), servicos_locais::area_atual(&*self.janelas, pid).or(registro.area))
            }
            ProcessoVisto::Encerrado { codigo: Some(codigo) } if codigo != 0 => {
                (format!("falhou (código {codigo})"), registro.area)
            }
            ProcessoVisto::Parado | ProcessoVisto::Encerrado { .. } => ("parado".to_owned(), registro.area),
        };
        let area = area.map(|a| format!("\t{a} ({})", a.monitor)).unwrap_or_default();
        println!("{}\t{situacao}{area}", projeto.id);
    }

    fn vigiar(&self, projeto: &Projeto) -> Resultado {
        let mut vigia = Vigia::default();
        let mut freio = FreioDeReinicio::default();
        // Enquanto a janela está a caminho, a posição dela ainda não é a do usuário.
        let a_caminho = Arc::new(AtomicBool::new(false));
        vigia.arquivos(&*self.processos, projeto);
        let mut pid = match self.processos.ver(projeto).processo {
            ProcessoVisto::Rodando { pid } => pid,
            _ => {
                let (pid, area) = self.iniciar(projeto, None)?;
                self.levar_ao_lado(projeto, pid, area, &a_caminho);
                pid
            }
        };
        let _log = self.processos.acompanhar_log(&projeto.id, true, Box::new(|linha| mostrar(&linha.texto)))?;
        progresso(&format!("vigiando {} (pid {pid}); Ctrl+C encerra só a vigia", projeto.nome));
        loop {
            thread::sleep(RONDA);
            let anotar = !a_caminho.load(Ordering::Acquire);
            match vigia.ver(&*self.processos, &*self.janelas, projeto, anotar).map(|r| r.processo) {
                Some(ProcessoVisto::Encerrado { codigo: Some(codigo) }) if codigo != 0 => {
                    progresso(&format!("caiu com código {codigo}; esperando um arquivo mudar"));
                }
                Some(ProcessoVisto::Parado | ProcessoVisto::Encerrado { .. }) => {
                    progresso("o projeto foi fechado; fim da vigia");
                    return Ok(());
                }
                Some(ProcessoVisto::Rodando { pid: outro }) => pid = outro,
                None => {}
            }
            let Some(mudanca) = vigia.arquivos(&*self.processos, projeto) else { continue };
            if !freio.permite(Instant::now()) {
                return Err(format!(
                    "{mudanca}, depois de {} reinícios em um minuto. Se é o próprio programa que grava esse arquivo, \
                     inclua-o em local.observar.ignorar no projeto.toml",
                    FreioDeReinicio::MAXIMO
                ));
            }
            progresso(&format!("{mudanca}: reiniciando (pid {pid})"));
            let (novo, area) = self.reiniciar(projeto, &mudanca.to_string())?;
            vigia.esquecer();
            self.levar_ao_lado(projeto, novo, area, &a_caminho);
        }
    }

    /// Leva a janela em outra thread, para a vigia dos arquivos não esperar por ela.
    fn levar_ao_lado(&self, projeto: &Projeto, pid: u32, area: Option<AreaDeTrabalho>, a_caminho: &Arc<AtomicBool>) {
        let Some(area) = area else { return };
        a_caminho.store(true, Ordering::Release);
        let (processos, janelas) = (Arc::clone(&self.processos), Arc::clone(&self.janelas));
        let (projeto, a_caminho) = (projeto.clone(), Arc::clone(a_caminho));
        thread::spawn(move || {
            let roda = || processos.ver(&projeto).processo == ProcessoVisto::Rodando { pid };
            servicos_locais::posicionar(&*janelas, pid, &area, &roda, &|| a_caminho.store(false, Ordering::Release));
            a_caminho.store(false, Ordering::Release);
        });
    }
}
