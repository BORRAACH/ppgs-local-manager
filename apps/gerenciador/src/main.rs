//! A GUI: liga os adaptadores à interface e abre a janela.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use clap::Parser;
use ppgs_aplicacao::falsos::{
    AmbientesFalsos, ArquivosFalsos, AtualizadorFalso, CenariosFalsos, GitFalso, MaquinaFalsa, PreferenciasNaMemoria,
};
use ppgs_aplicacao::motor_falso::MotorFalso;
use ppgs_aplicacao::{MotorDeSandbox, Portas, ProcessosLocais, RepositorioDePreferencias};
use ppgs_infra::{
    AmbientesLocais, ArquivosNaPasta, AtualizacaoPeloCodigo, CenariosEmPastas, Docker, GitPelaLinhaDeComando, Hyprland,
    Pastas, PreferenciasEmToml, ProcessosNaMaquina, ProjetosEmPastas, pastas,
};
use ppgs_ui::{Dependencias, Gerenciador, ID_DO_APLICATIVO};

/// A versão do código, se esta cópia veio de uma atualização (`AtualizacaoPeloCodigo`).
const ATUALIZADA: Option<&str> = option_env!("PPGS_VERSAO");
const VERSAO: &str = match ATUALIZADA {
    Some(versao) => versao,
    None => concat!(env!("CARGO_PKG_VERSION"), " (compilada à mão)"),
};

#[derive(Parser)]
#[command(name = "gerenciador", about = "Interface do PPGS Local Manager", version = VERSAO)]
struct Args {
    /// Troca o Docker, os processos, o Git e os arquivos por versões de mentira, para conhecer a interface
    #[arg(long)]
    demonstracao: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    ppgs_infra::escuta::se_for_a_escuta();
    env_logger::init();
    let args = Args::parse();
    // Já: depois de uma atualização, o sistema diria que este arquivo foi apagado.
    let executavel = std::env::current_exe()?;
    let pastas = Pastas::do_usuario().ok_or("defina HOME para o gerenciador saber onde guardar os dados")?;
    let projetos = Arc::new(ProjetosEmPastas::novo(pastas.projetos()));
    let portas = if args.demonstracao {
        let maquina = MaquinaFalsa::nova();
        Portas {
            motor: Arc::new(MotorFalso::demonstracao()),
            projetos,
            processos: Arc::new(maquina.clone()),
            janelas: Arc::new(maquina),
            repositorios: Arc::new(GitFalso::demonstracao()),
            arquivos: Arc::new(ArquivosFalsos::demonstracao()),
            atualizador: Arc::new(AtualizadorFalso::default()),
            ambientes: Arc::new(AmbientesFalsos::demonstracao()),
            cenarios: Arc::new(CenariosFalsos::demonstracao()),
        }
    } else {
        let motor = Arc::new(Docker::novo(pastas.sandboxes()));
        let processos = Arc::new(ProcessosNaMaquina::novo(pastas.locais()));
        let ambientes = AmbientesLocais::novo(
            pastas.descricoes_de_ambientes(),
            pastas.ambientes(),
            Arc::clone(&processos) as Arc<dyn ProcessosLocais>,
            Arc::clone(&motor) as Arc<dyn MotorDeSandbox>,
            executavel.clone(),
        );
        Portas {
            motor,
            projetos,
            processos,
            janelas: Arc::new(Hyprland::default()),
            repositorios: Arc::new(GitPelaLinhaDeComando::novo(pastas.execucao.clone())),
            arquivos: Arc::new(ArquivosNaPasta::novo(GitPelaLinhaDeComando::novo(pastas.execucao.clone()))),
            atualizador: Arc::new(atualizador(&pastas, executavel.clone())),
            ambientes: Arc::new(ambientes),
            cenarios: Arc::new(CenariosEmPastas::novo(pastas.projetos(), pastas.descricoes_de_ambientes())),
        }
    };
    let gravadas = PreferenciasEmToml::nova(&pastas.config);
    let reabrir = Arc::new(AtomicBool::new(false));
    let dependencias = Dependencias {
        reabrir: Arc::clone(&reabrir),
        portas,
        // A demonstração começa com as suas, mas o que se mudar nela não fica.
        preferencias: if args.demonstracao {
            Box::new(PreferenciasNaMemoria::com(gravadas.ler()))
        } else {
            Box::new(gravadas)
        },
        abrir: pastas::abrir,
        demonstracao: args.demonstracao,
    };
    let opcoes = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_app_id(ID_DO_APLICATIVO)
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([820.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "PPGS Local Manager",
        opcoes,
        Box::new(|cc| Ok(Box::new(Gerenciador::novo(&cc.egui_ctx, dependencias)))),
    )?;
    if reabrir.load(Ordering::Acquire) {
        abrir_a_nova(&executavel)?;
    }
    Ok(())
}

fn atualizador(pastas: &Pastas, executavel: PathBuf) -> AtualizacaoPeloCodigo {
    let versao = ATUALIZADA.map(str::to_owned);
    AtualizacaoPeloCodigo::nova(pastas::repositorio(), executavel, versao, pastas.dados.clone())
}

/// Só depois que a janela fechou: as duas não disputam as preferências nem os projetos. Um
/// processo novo, e não este com outro programa, para não herdar os filhos dele.
fn abrir_a_nova(executavel: &Path) -> Result<(), String> {
    let mut comando = Command::new(executavel);
    comando.stdin(Stdio::null()).process_group(0);
    let erro = |erro| format!("a versão nova está em {}, mas não abriu: {erro}", executavel.display());
    comando.spawn().map(|_| ()).map_err(erro)
}
