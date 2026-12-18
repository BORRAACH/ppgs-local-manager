//! A GUI: liga os adaptadores à interface e abre a janela.

use std::sync::Arc;

use clap::Parser;
use ppgs_aplicacao::falsos::{ArquivosFalsos, GitFalso, MaquinaFalsa, PreferenciasNaMemoria};
use ppgs_aplicacao::motor_falso::MotorFalso;
use ppgs_aplicacao::{Portas, RepositorioDePreferencias};
use ppgs_infra::{
    ArquivosNaPasta, Docker, GitPelaLinhaDeComando, Hyprland, Pastas, PreferenciasEmToml, ProcessosNaMaquina,
    ProjetosEmPastas, pastas,
};
use ppgs_ui::{Dependencias, Gerenciador, ID_DO_APLICATIVO};

#[derive(Parser)]
#[command(name = "gerenciador", about = "Interface do PPGS Local Manager", version)]
struct Args {
    /// Troca o Docker, os processos, o Git e os arquivos por versões de mentira, para conhecer a interface
    #[arg(long)]
    demonstracao: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let args = Args::parse();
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
        }
    } else {
        Portas {
            motor: Arc::new(Docker::novo(pastas.sandboxes())),
            projetos,
            processos: Arc::new(ProcessosNaMaquina::novo(pastas.locais())),
            janelas: Arc::new(Hyprland::default()),
            repositorios: Arc::new(GitPelaLinhaDeComando::novo(pastas.execucao.clone())),
            arquivos: Arc::new(ArquivosNaPasta::novo(GitPelaLinhaDeComando::novo(pastas.execucao.clone()))),
        }
    };
    let gravadas = PreferenciasEmToml::nova(&pastas.config);
    let dependencias = Dependencias {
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
    Ok(())
}
