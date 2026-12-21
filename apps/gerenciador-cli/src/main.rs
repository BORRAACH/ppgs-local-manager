//! Tudo o que a GUI faz, sem janela: para scripts, agentes e testes.

mod ambiente;
mod arquivo;
mod git;
mod local;
mod testar;

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::channel;

use clap::{Parser, Subcommand};
use ppgs_aplicacao::servicos::{self, Operacao};
use ppgs_aplicacao::{Atualizador, Fluxo, MotorDeSandbox, RepositorioDeProjetos};
use ppgs_dominio::{Estado, Identificador, Instancia, PedidoDeSandbox, Projeto, Rede, RefInstancia, Sandbox};
use ppgs_infra::{AtualizacaoPeloCodigo, Docker, Pastas, ProjetosEmPastas, pastas};

#[derive(Parser)]
#[command(name = "gerenciador-cli", about = "PPGS Local Manager pela linha de comando", version)]
struct Cli {
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum Comando {
    /// Confere o Docker e os projetos cadastrados
    Verificar,
    /// Lista os projetos cadastrados
    Projetos,
    /// Cria um sandbox e inicia as instâncias
    Subir {
        projeto: String,
        #[arg(short = 'n', long, default_value_t = 1)]
        instancias: usize,
        /// Deixa as instâncias alcançarem a internet e a rede local de verdade
        #[arg(long)]
        com_internet: bool,
    },
    /// Lista os sandboxes e o estado das instâncias
    Listar {
        #[arg(long)]
        json: bool,
    },
    /// Acrescenta uma instância a um sandbox
    Adicionar { sandbox: String },
    /// Inicia as instâncias paradas
    Iniciar {
        /// `sandbox` ou `sandbox/instancia`
        alvo: String,
    },
    /// Para as instâncias em execução
    Parar {
        /// `sandbox` ou `sandbox/instancia`
        alvo: String,
    },
    /// Para e inicia de novo
    Reiniciar {
        /// `sandbox` ou `sandbox/instancia`
        alvo: String,
    },
    /// Mostra o log de uma instância
    Logs {
        /// `sandbox/instancia`
        alvo: String,
        /// Continua mostrando até a instância parar
        #[arg(short, long)]
        seguir: bool,
    },
    /// Mostra a pasta de dados de uma instância
    Dados {
        /// `sandbox/instancia`
        alvo: String,
    },
    /// Roda um projeto direto na máquina, com a janela e os dados de verdade
    Local {
        #[command(subcommand)]
        comando: local::Comando,
    },
    /// Cuida do repositório de um projeto
    Git {
        #[command(subcommand)]
        comando: git::Comando,
    },
    /// Lê, cria, salva e procura nos arquivos de um projeto
    Arquivo {
        #[command(subcommand)]
        comando: arquivo::Comando,
    },
    /// Roda projetos juntos e mostra o que passa entre eles
    Ambiente {
        #[command(subcommand)]
        comando: ambiente::Comando,
    },
    /// Roda os cenários de teste em containers só deles
    Testar(testar::Testar),
    /// Compila a versão mais recente do gerenciador e a instala em ~/.local/bin
    Atualizar,
    /// Remove um sandbox, com as instâncias e os dados delas
    Remover {
        sandbox: String,
        /// Confirma a remoção, que não tem volta
        #[arg(long)]
        sim: bool,
    },
}

type Resultado<T = ()> = Result<T, String>;

fn texto(erro: impl ToString) -> String {
    erro.to_string()
}

struct Alvo {
    sandbox: Identificador,
    instancia: Option<Identificador>,
}

fn alvo(escrito: &str) -> Resultado<Alvo> {
    let (sandbox, instancia) = match escrito.split_once('/') {
        Some((sandbox, instancia)) => (sandbox, Some(Identificador::novo(instancia).map_err(texto)?)),
        None => (escrito, None),
    };
    Ok(Alvo { sandbox: Identificador::novo(sandbox).map_err(texto)?, instancia })
}

fn instancia(escrito: &str) -> Resultado<RefInstancia> {
    let Alvo { sandbox, instancia } = alvo(escrito)?;
    let nome = instancia.ok_or_else(|| format!("diga a instância: {sandbox}/maquina-a"))?;
    Ok(RefInstancia { sandbox, nome })
}

struct Aplicacao {
    pastas: Pastas,
    motor: Docker,
    projetos: ProjetosEmPastas,
}

/// Uma linha na saída. Se quem a lê já fechou (`logs … | head`), não há mais o que
/// mostrar, e isso não é um erro.
fn mostrar(linha: &str) {
    if writeln!(std::io::stdout(), "{linha}").is_err() {
        std::process::exit(0);
    }
}

/// Os caminhos são relativos à raiz do projeto, como `git estado` e `arquivo listar` os
/// mostram; um absoluto dentro dela também serve.
fn na_raiz(projeto: &Projeto, caminho: PathBuf) -> PathBuf {
    caminho.strip_prefix(&projeto.raiz).map(PathBuf::from).unwrap_or(caminho)
}

fn progresso(mensagem: &str) {
    eprintln!("{mensagem}");
}

impl Aplicacao {
    fn projeto(&self, id: &str) -> Resultado<Projeto> {
        self.projetos
            .listar()
            .into_iter()
            .flatten()
            .find(|p| p.id.como_str() == id)
            .ok_or_else(|| format!("o projeto {id} não está cadastrado (veja com: projetos)"))
    }

    fn executar(&self, comando: Comando) -> Resultado {
        match comando {
            Comando::Verificar => {
                self.projetos()?;
                println!("{}", self.motor.verificar().map_err(texto)?);
                Ok(())
            }
            Comando::Projetos => self.projetos(),
            Comando::Subir { projeto, instancias, com_internet } => self.subir(&projeto, instancias, com_internet),
            Comando::Listar { json } => self.listar(json),
            Comando::Adicionar { sandbox } => self.adicionar(&sandbox),
            Comando::Iniciar { alvo } => self.operar(Operacao::Iniciar, &alvo),
            Comando::Parar { alvo } => self.operar(Operacao::Parar, &alvo),
            Comando::Reiniciar { alvo } => self.operar(Operacao::Reiniciar, &alvo),
            Comando::Logs { alvo, seguir } => self.logs(&instancia(&alvo)?, seguir),
            Comando::Dados { alvo } => {
                let alvo = instancia(&alvo)?;
                let pasta = self.motor.pasta_de_dados(&alvo).ok_or_else(|| format!("{alvo} não tem pasta de dados"))?;
                println!("{}", pasta.display());
                Ok(())
            }
            Comando::Local { comando } => {
                let projeto = self.projeto(comando.projeto())?;
                local::executar(&self.pastas, &projeto, &comando)
            }
            Comando::Git { comando } => git::executar(&self.pastas, &self.projeto(comando.projeto())?, comando),
            Comando::Arquivo { comando } => arquivo::executar(&self.pastas, &self.projeto(comando.projeto())?, comando),
            Comando::Ambiente { comando } => ambiente::executar(&self.pastas, &self.projetos, comando),
            Comando::Testar(pedido) => testar::executar(&self.pastas, &self.projetos, &pedido),
            Comando::Atualizar => self.atualizar(),
            Comando::Remover { sandbox, sim } => self.remover(&sandbox, sim),
        }
    }

    fn atualizar(&self) -> Resultado {
        let instalado = pastas::instalado().ok_or("defina HOME para saber onde instalar")?;
        let dados = self.pastas.dados.clone();
        let atualizador = AtualizacaoPeloCodigo::do_instalado(pastas::repositorio(), instalado.clone(), dados);
        if atualizador.procurar()?.is_none() {
            println!("{} já está na versão mais recente", instalado.display());
            return Ok(());
        }
        let mut etapa = String::new();
        let mut contar = |avanco: ppgs_aplicacao::Avanco| {
            if avanco.etapa != etapa {
                progresso(&avanco.etapa);
                etapa = avanco.etapa;
            }
        };
        atualizador.instalar(&mut contar, &|| false)?;
        println!("{}", instalado.display());
        Ok(())
    }

    fn projetos(&self) -> Resultado {
        let mut defeitos = 0;
        for lido in self.projetos.listar() {
            match lido {
                Ok(p) => println!("{}\t{}\t{}", p.id, p.nome, p.raiz.display()),
                Err(d) => {
                    defeitos += 1;
                    eprintln!("com defeito: {}: {}", d.caminho.display(), d.motivo);
                }
            }
        }
        if defeitos == 0 { Ok(()) } else { Err(format!("{defeitos} projeto(s) com defeito")) }
    }

    fn subir(&self, projeto: &str, quantidade: usize, com_internet: bool) -> Resultado {
        let projeto = self.projeto(projeto)?;
        let rede = if com_internet { Rede::ComInternet } else { Rede::Isolada };
        let pedido = PedidoDeSandbox { projeto: projeto.id.clone(), quantidade, rede };
        let sandbox =
            servicos::criar_sandbox(&self.motor, &projeto, &pedido, &mut |_| {}, &mut progresso).map_err(texto)?;
        println!("{}", sandbox.id);
        Ok(())
    }

    fn listar(&self, json: bool) -> Resultado {
        let sandboxes = servicos::listar(&self.motor).map_err(texto)?;
        if json {
            let lista: Vec<_> = sandboxes.iter().map(em_json).collect();
            println!("{:#}", serde_json::Value::from(lista));
            return Ok(());
        }
        for s in &sandboxes {
            let projeto = s.projeto.as_ref().map_or("(ambiente)", Identificador::como_str);
            println!("{}\t{projeto}\trede: {}", s.id, s.rede.rotulo().to_lowercase());
            for i in &s.instancias {
                println!("  {}\t{}", i.nome, descrever(i));
            }
        }
        Ok(())
    }

    fn sandbox(&self, id: &Identificador) -> Resultado<Sandbox> {
        servicos::procurar(&self.motor, id).map_err(texto)
    }

    fn adicionar(&self, id: &str) -> Resultado {
        let sandbox = self.sandbox(&Identificador::novo(id).map_err(texto)?)?;
        let projeto = self.projeto(
            sandbox.projeto.as_ref().ok_or("as instâncias deste sandbox vêm da descrição do ambiente")?.como_str(),
        )?;
        let nova = Instancia::nova(sandbox.proximo_nome().map_err(texto)?, projeto.id.clone());
        servicos::adicionar_instancia(&self.motor, &projeto, &sandbox, &nova, &mut progresso).map_err(texto)?;
        println!("{}", sandbox.referencia(&nova.nome));
        Ok(())
    }

    fn operar(&self, operacao: Operacao, escrito: &str) -> Resultado {
        let Alvo { sandbox, instancia } = alvo(escrito)?;
        let sandbox = self.sandbox(&sandbox)?;
        let serve = |i: &&Instancia| match &instancia {
            Some(nome) => &i.nome == nome,
            // No sandbox inteiro, só as que a operação muda.
            None => match operacao {
                Operacao::Iniciar => i.estado != Estado::Executando,
                Operacao::Parar => i.estado == Estado::Executando,
                Operacao::Reiniciar => true,
            },
        };
        let alvos: Vec<_> = sandbox.instancias.iter().filter(serve).map(|i| sandbox.referencia(&i.nome)).collect();
        if alvos.is_empty() {
            return Err(format!("nada a fazer em {escrito}: nenhuma instância se aplica"));
        }
        servicos::operar(&self.motor, operacao, &alvos, &mut progresso).map_err(texto)
    }

    fn logs(&self, alvo: &RefInstancia, seguir: bool) -> Resultado {
        let (fim, encerrado) = channel();
        let _acompanhamento = self
            .motor
            .acompanhar_logs(
                alvo,
                None,
                seguir,
                Box::new(|linha| match linha.fluxo {
                    Fluxo::Saida => mostrar(&linha.texto),
                    Fluxo::Erro => eprintln!("{}", linha.texto),
                }),
                Box::new(move || _ = fim.send(())),
            )
            .map_err(texto)?;
        encerrado.recv().map_err(texto)
    }

    fn remover(&self, id: &str, sim: bool) -> Resultado {
        let id = Identificador::novo(id).map_err(texto)?;
        if !sim {
            return Err(format!("isto apaga {id}, as instâncias e os dados delas; para confirmar, repita com --sim"));
        }
        self.sandbox(&id)?;
        self.motor.remover_sandbox(&id).map_err(texto)
    }
}

fn descrever(instancia: &Instancia) -> String {
    match instancia.estado {
        Estado::Falhou { codigo } => format!("falhou (código {codigo})"),
        estado => estado.rotulo().to_lowercase(),
    }
}

fn em_json(sandbox: &Sandbox) -> serde_json::Value {
    let instancias: Vec<_> = sandbox
        .instancias
        .iter()
        .map(|i| serde_json::json!({ "nome": i.nome.como_str(), "estado": descrever(i) }))
        .collect();
    serde_json::json!({
        "id": sandbox.id.como_str(),
        "projeto": sandbox.projeto.as_ref().map(Identificador::como_str),
        "rede": sandbox.rede.rotulo(),
        "instancias": instancias,
    })
}

fn main() -> ExitCode {
    ppgs_infra::escuta::se_for_a_escuta();
    env_logger::init();
    let cli = Cli::parse();
    let Some(pastas) = Pastas::do_usuario() else {
        eprintln!("erro: defina HOME para o gerenciador saber onde guardar os dados");
        return ExitCode::FAILURE;
    };
    let aplicacao = Aplicacao {
        motor: Docker::novo(pastas.sandboxes()),
        projetos: ProjetosEmPastas::novo(pastas.projetos()),
        pastas,
    };
    match aplicacao.executar(cli.comando) {
        Ok(()) => ExitCode::SUCCESS,
        Err(erro) => {
            eprintln!("erro: {erro}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod testes {
    use clap::CommandFactory;
    use ppgs_aplicacao::{COMANDOS, Disponibilidade, Grupo};

    use super::*;

    /// A regra "tudo que a GUI faz, a CLI também faz": um comando novo que mexe em
    /// sandbox, instância, projeto, Git, arquivo ou ambiente precisa dizer qual subcomando faz o mesmo.
    #[test]
    fn todo_comando_que_age_sobre_o_mundo_tem_equivalente_na_cli() {
        let cli = Cli::command();
        for comando in COMANDOS.iter().filter(|c| c.disponibilidade == Disponibilidade::Pronto) {
            match comando.cli {
                Some(nome) => assert!(
                    nome.split(' ').try_fold(&cli, |c, parte| c.find_subcommand(parte)).is_some(),
                    "{}: não existe `{nome}`",
                    comando.nome
                ),
                None => {
                    let age = matches!(
                        comando.grupo,
                        Grupo::Sandbox
                            | Grupo::Instancia
                            | Grupo::Local
                            | Grupo::Git
                            | Grupo::Arquivo
                            | Grupo::Ambiente
                    );
                    assert!(!age, "{} sem CLI", comando.nome)
                }
            }
        }
    }
}
