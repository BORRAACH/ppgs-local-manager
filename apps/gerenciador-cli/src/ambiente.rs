//! `ambiente …`: projetos rodando juntos, e o que passa entre eles.

use std::fs;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread;

use clap::Subcommand;
use ppgs_aplicacao::cenarios::de_troca;
use ppgs_aplicacao::trafego::{arrumar, desfecho, entre, rotineira};
use ppgs_aplicacao::{Ambientes, RepositorioDeCenarios, RepositorioDeProjetos};
use ppgs_dominio::{Ambiente, Conferencia, Estado, Falha, Identificador, Lugar, Mensagem, Requisicao, Troca};
use ppgs_infra::{AmbientesLocais, Docker, Pastas, ProcessosNaMaquina, pastas};

use crate::{Resultado, mostrar, progresso, texto};

#[derive(Subcommand)]
pub enum Comando {
    /// Lista os ambientes e os programas de cada um
    Listar,
    /// Inicia a escuta e os programas, que continuam rodando depois deste comando
    Iniciar {
        ambiente: String,
        /// Roda direto nesta máquina, com as janelas, em vez de em containers sem internet
        #[arg(long)]
        na_maquina: bool,
    },
    /// Encerra os programas e a escuta; os dados e a gravação ficam
    Parar { ambiente: String },
    /// Mostra o que está rodando e a falha provocada
    Estado { ambiente: String },
    /// Abre no navegador o site do ambiente
    Abrir { ambiente: String },
    /// Mostra o log de um programa do ambiente (ou da `escuta`)
    Logs {
        ambiente: String,
        programa: String,
        /// Continua mostrando até Ctrl+C
        #[arg(short, long)]
        seguir: bool,
    },
    /// Mostra as requisições que passaram entre os programas
    Trafego {
        ambiente: String,
        /// Continua mostrando até Ctrl+C
        #[arg(short, long)]
        seguir: bool,
        /// Mostra também as consultas de rotina e as perguntas do navegador
        #[arg(long)]
        tudo: bool,
        /// Mostra os cabeçalhos e os corpos
        #[arg(long)]
        detalhes: bool,
    },
    /// Provoca uma falha nas próximas requisições, ou volta ao normal
    Provocar {
        ambiente: String,
        /// fora-do-ar, erro-500, demora, resposta-perdida ou nenhuma
        falha: String,
    },
    /// Faz uma requisição no lugar de um programa e mostra o que voltou
    Enviar {
        ambiente: String,
        /// O programa em nome de quem falar
        #[arg(long)]
        de: String,
        metodo: String,
        /// A partir da barra: /api/loja
        caminho: String,
        /// O conteúdo, ou @arquivo
        #[arg(long)]
        corpo: Option<String>,
        /// "Nome: valor"; ${segredo} vira a senha entre os programas
        #[arg(long = "cabecalho")]
        cabecalhos: Vec<String>,
    },
    /// Faz de novo uma requisição gravada
    Repetir {
        ambiente: String,
        /// O número que aparece em `ambiente trafego`
        numero: u64,
    },
    /// Cria um cenário de teste que repete uma requisição gravada
    CriarTeste {
        ambiente: String,
        /// O número que aparece em `ambiente trafego`
        numero: u64,
        #[arg(long)]
        nome: String,
    },
    /// Apaga o tráfego gravado
    Apagar {
        ambiente: String,
        /// Confirma, porque não tem volta
        #[arg(long)]
        sim: bool,
    },
}

/// Os ambientes desta máquina, para a CLI e com os mesmos dados da interface.
pub fn ambientes(pastas: &Pastas) -> Resultado<AmbientesLocais> {
    let soltos = Arc::new(ProcessosNaMaquina::novo(pastas.locais()));
    let motor = Arc::new(Docker::novo(pastas.sandboxes()));
    let executavel = std::env::current_exe().map_err(texto)?;
    Ok(AmbientesLocais::novo(pastas.descricoes_de_ambientes(), pastas.ambientes(), soltos, motor, executavel))
}

fn achar(todos: &AmbientesLocais, id: &str) -> Resultado<Ambiente> {
    let achado = todos.listar().into_iter().flatten().find(|a| a.id.como_str() == id);
    achado.ok_or_else(|| format!("o ambiente {id} não existe (veja com: ambiente listar)"))
}

pub fn executar(pastas: &Pastas, projetos: &dyn RepositorioDeProjetos, comando: Comando) -> Resultado {
    let todos = ambientes(pastas)?;
    let achar = |id: &str| achar(&todos, id);
    match comando {
        Comando::Listar => listar(&todos),
        Comando::Iniciar { ambiente, na_maquina } => {
            let lugar = if na_maquina { Lugar::Maquina } else { Lugar::Isolado };
            let projetos: Vec<_> = projetos.listar().into_iter().flatten().collect();
            todos.iniciar(&achar(&ambiente)?, &projetos, lugar, &mut progresso)
        }
        Comando::Parar { ambiente } => todos.parar(&achar(&ambiente)?, &mut progresso),
        Comando::Estado { ambiente } => {
            estado(&todos, &achar(&ambiente)?);
            Ok(())
        }
        Comando::Abrir { ambiente } => {
            let ambiente = achar(&ambiente)?;
            let projetos: Vec<_> = projetos.listar().into_iter().flatten().collect();
            let projeto = |id: &Identificador| projetos.iter().find(|p| p.id == *id);
            let site = ambiente.servicos.iter().find_map(|s| Some((&s.nome, s.endereco(projeto(&s.projeto)?)?)));
            let (servico, endereco) = site.ok_or("nenhum projeto deste ambiente abre no navegador")?;
            if !todos.ver(&ambiente).roda(servico) {
                return Err(format!("{servico} não está rodando (inicie com: ambiente iniciar {})", ambiente.id));
            }
            println!("{endereco}");
            pastas::abrir(endereco.as_ref())
        }
        Comando::Logs { ambiente, programa, seguir } => {
            let ambiente = achar(&ambiente)?;
            let existe = todos.ver(&ambiente).programas.into_iter().find(|(id, _)| id.como_str() == programa);
            let (programa, _) = existe.ok_or_else(|| format!("{programa} não é um programa de {}", ambiente.id))?;
            let ao_receber = Box::new(|linha: ppgs_aplicacao::LinhaBruta| mostrar(&linha.texto));
            let _seguindo = todos.acompanhar_log(&ambiente.id, &programa, seguir, ao_receber)?;
            esperar_se(seguir);
            Ok(())
        }
        Comando::Trafego { ambiente, seguir, tudo, detalhes } => {
            let ambiente = achar(&ambiente)?;
            let (id, conferidor) = (ambiente.id.clone(), ambiente);
            let ao_receber = move |troca: Troca| {
                if tudo || !rotineira(&troca) {
                    mostrar(&descrever(&conferidor, &troca, detalhes));
                }
            };
            let _seguindo = todos.acompanhar_trafego(&id, seguir, Box::new(ao_receber))?;
            esperar_se(seguir);
            Ok(())
        }
        Comando::Enviar { ambiente, de, metodo, caminho, corpo, cabecalhos } => {
            let cabecalho = |escrito: &String| {
                let (nome, valor) =
                    escrito.split_once(':').ok_or_else(|| format!("{escrito:?}: use \"Nome: valor\""))?;
                Ok::<_, String>((nome.trim().to_owned(), valor.trim().to_owned()))
            };
            let corpo = match corpo.as_deref().map(|c| (c, c.strip_prefix('@'))) {
                Some((_, Some(arquivo))) => fs::read_to_string(arquivo).map_err(|e| format!("{arquivo}: {e}"))?,
                Some((corpo, None)) => corpo.to_owned(),
                None => String::new(),
            };
            let requisicao = Requisicao {
                de: Identificador::novo(de).map_err(texto)?,
                para: None,
                metodo,
                caminho,
                cabecalhos: cabecalhos.iter().map(cabecalho).collect::<Result<_, _>>()?,
                corpo,
            };
            enviar(&todos, &achar(&ambiente)?, &requisicao)
        }
        Comando::Repetir { ambiente, numero } => {
            let ambiente = achar(&ambiente)?;
            let troca = gravada(&todos, &ambiente, |t| t.numero == numero)?;
            enviar(&todos, &ambiente, &Requisicao::de_troca(&troca)?)
        }
        Comando::CriarTeste { ambiente, numero, nome } => {
            let ambiente = achar(&ambiente)?;
            let troca = gravada(&todos, &ambiente, |t| t.numero == numero)?;
            let cenario = de_troca(&ambiente.id, &nome, &troca)?;
            let cenarios = crate::testar::cenarios(pastas);
            if cenarios.listar().iter().flatten().any(|c| c.id == cenario.id) {
                return Err(format!("já existe um cenário chamado {}", cenario.id));
            }
            println!("{}", cenarios.criar(&cenario)?.display());
            Ok(())
        }
        Comando::Provocar { ambiente, falha } => {
            let ambiente = achar(&ambiente)?;
            let pedida = Falha::de_nome(&falha);
            if pedida.is_none() && falha != "nenhuma" {
                let nomes: Vec<_> = Falha::TODAS.iter().map(|f| f.nome()).collect();
                return Err(format!("a falha {falha} não existe; use {} ou nenhuma", nomes.join(", ")));
            }
            todos.provocar(&ambiente.id, pedida)
        }
        Comando::Apagar { ambiente, sim } => {
            let ambiente = achar(&ambiente)?;
            if !sim {
                return Err(format!(
                    "isto apaga o tráfego gravado de {}; para confirmar, repita com --sim",
                    ambiente.id
                ));
            }
            todos.apagar_trafego(&ambiente.id)
        }
    }
}

/// A primeira troca gravada que serve.
fn gravada(todos: &AmbientesLocais, ambiente: &Ambiente, serve: impl Fn(&Troca) -> bool) -> Resultado<Troca> {
    let (enviar, receber) = channel();
    let ao_receber = Box::new(move |troca| _ = enviar.send(troca));
    drop(todos.acompanhar_trafego(&ambiente.id, false, ao_receber)?);
    receber.try_iter().find(serve).ok_or_else(|| "esta requisição não está gravada (veja com: ambiente trafego)".into())
}

fn enviar(todos: &AmbientesLocais, ambiente: &Ambiente, requisicao: &Requisicao) -> Resultado {
    let marca = todos.enviar(ambiente, requisicao)?;
    let troca = gravada(todos, ambiente, |t| t.avulsa == Some(marca))?;
    println!("{}", descrever(ambiente, &troca, true));
    Ok(())
}

fn esperar_se(seguir: bool) {
    if seguir {
        loop {
            thread::park();
        }
    }
}

fn listar(todos: &AmbientesLocais) -> Resultado {
    let mut defeitos = 0;
    for lido in todos.listar() {
        match lido {
            Ok(a) => println!("{}\t{}", a.id, a.nome),
            Err(d) => {
                defeitos += 1;
                eprintln!("com defeito: {}: {}", d.caminho.display(), d.motivo);
            }
        }
    }
    if defeitos == 0 { Ok(()) } else { Err(format!("{defeitos} ambiente(s) com defeito")) }
}

fn estado(todos: &AmbientesLocais, ambiente: &Ambiente) {
    let registro = todos.ver(ambiente);
    for (programa, visto) in &registro.programas {
        let situacao = match visto {
            Estado::Falhou { codigo } => format!("falhou (código {codigo})"),
            Estado::Executando => "em execução".to_owned(),
            _ => "parado".to_owned(),
        };
        println!("{programa}\t{situacao}");
    }
    println!("onde\t{}", registro.lugar.rotulo().to_lowercase());
    if let Some(falha) = registro.falha {
        println!("provocando\t{}", falha.nome());
    }
}

fn descrever(ambiente: &Ambiente, troca: &Troca, detalhes: bool) -> String {
    let falha = troca.falha.map(|f| format!("\tprovocado: {}", f.nome())).unwrap_or_default();
    let Troca { numero, duracao_ms, metodo, caminho, .. } = troca;
    let (quem, fim) = (entre(&troca.de, &troca.para), desfecho(troca));
    let avulsa = if troca.avulsa.is_some() { "\tenviada pelo gerenciador" } else { "" };
    let quebras = match ambiente.conferir_troca(troca) {
        Conferencia::Quebra(quebras) => quebras,
        Conferencia::Cumpre | Conferencia::SemContrato => Vec::new(),
    };
    let fora = if quebras.is_empty() { "" } else { "\tfora do contrato" };
    let mut linha = format!("{numero}\t{quem}\t{metodo} {caminho}\t{fim}\t{duracao_ms} ms{falha}{avulsa}{fora}");
    if detalhes {
        quebras.iter().for_each(|quebra| linha.push_str(&format!("\n  {quebra}")));
        let mensagem = |m: &Mensagem| {
            let cabecalhos: String = m.cabecalhos.iter().map(|(n, v)| format!("\n  {n}: {v}")).collect();
            let corpo = if m.corpo.is_empty() { String::new() } else { format!("\n{}", arrumar(&m.corpo)) };
            format!("{cabecalhos}{corpo}")
        };
        linha.push_str(&format!("\npedido:{}", mensagem(&troca.pedido)));
        match &troca.resposta {
            Ok(r) => linha.push_str(&format!("\nresposta:{}\n", mensagem(&r.mensagem))),
            Err(erro) => linha.push_str(&format!("\nresposta: {erro}\n")),
        }
    }
    linha
}
