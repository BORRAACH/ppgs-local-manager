//! `git …`: o repositório de um projeto.

use std::io::IsTerminal;
use std::path::PathBuf;

use clap::Subcommand;
use ppgs_aplicacao::{Repositorios, servicos_git};
use ppgs_dominio::{ArquivoAlterado, Mudanca, OperacaoGit as O, Projeto, Repositorio};
use ppgs_infra::{GitPelaLinhaDeComando, Pastas};

use crate::{Resultado, mostrar, progresso};

#[derive(Subcommand)]
pub enum Comando {
    /// Mostra a branch e os arquivos alterados
    Estado {
        projeto: String,
        #[arg(long)]
        json: bool,
    },
    /// Mostra o que mudou em um arquivo
    Diferenca {
        projeto: String,
        arquivo: PathBuf,
        /// O que está na fila, em vez do que está fora dela
        #[arg(long)]
        fila: bool,
    },
    /// Põe arquivos na fila do próximo commit; sem dizer quais, todos
    Preparar { projeto: String, arquivos: Vec<PathBuf> },
    /// Tira arquivos da fila; sem dizer quais, todos
    Retirar { projeto: String, arquivos: Vec<PathBuf> },
    /// Joga fora as alterações que não estão na fila
    Descartar {
        projeto: String,
        #[arg(required = true)]
        arquivos: Vec<PathBuf>,
        /// Confirma: não tem volta
        #[arg(long)]
        sim: bool,
    },
    /// Faz um commit com o que está na fila
    Commit {
        projeto: String,
        #[arg(short, long)]
        mensagem: String,
        /// Não roda antes o que o projeto pede em `antes_do_commit`
        #[arg(long)]
        sem_preparo: bool,
    },
    /// Lista as branches
    Branches { projeto: String },
    /// Cria uma branch a partir da atual e troca para ela
    CriarBranch { projeto: String, nome: String },
    /// Troca de branch
    Trocar { projeto: String, nome: String },
    /// Apaga uma branch desta máquina
    ApagarBranch {
        projeto: String,
        nome: String,
        /// Apaga mesmo que se percam commits
        #[arg(long)]
        sim: bool,
    },
    /// Mescla uma branch na atual
    Mesclar { projeto: String, nome: String },
    /// Desiste de um merge pela metade
    CancelarMerge {
        projeto: String,
        /// Confirma: o que já foi resolvido se perde
        #[arg(long)]
        sim: bool,
    },
    /// Busca as novidades do remoto sem mexer nos arquivos
    Buscar { projeto: String },
    /// Traz os commits do remoto, se a sua branch não tiver seguido outro caminho
    Puxar { projeto: String },
    /// Envia os commits ao remoto, sem nunca forçar
    Enviar { projeto: String },
    /// Mostra os últimos commits
    Historico {
        projeto: String,
        #[arg(short = 'n', long, default_value_t = 20)]
        quantos: usize,
    },
    /// Guarda as alterações para depois (stash)
    Guardar {
        projeto: String,
        #[arg(short, long, default_value = "")]
        mensagem: String,
    },
    /// Lista as alterações guardadas
    Guardados { projeto: String },
    /// Aplica de volta alterações guardadas
    AplicarGuardado {
        projeto: String,
        /// O começo do hash, como `git guardados` o mostra
        hash: String,
    },
    /// Apaga alterações guardadas sem aplicar
    ApagarGuardado {
        projeto: String,
        hash: String,
        /// Confirma: não tem volta
        #[arg(long)]
        sim: bool,
    },
    /// Desfaz o último commit, se não foi enviado, e mantém as alterações na fila
    DesfazerCommit { projeto: String },
}

impl Comando {
    pub fn projeto(&self) -> &str {
        match self {
            Self::Estado { projeto, .. }
            | Self::Diferenca { projeto, .. }
            | Self::Preparar { projeto, .. }
            | Self::Retirar { projeto, .. }
            | Self::Descartar { projeto, .. }
            | Self::Commit { projeto, .. }
            | Self::Branches { projeto }
            | Self::CriarBranch { projeto, .. }
            | Self::Trocar { projeto, .. }
            | Self::ApagarBranch { projeto, .. }
            | Self::Mesclar { projeto, .. }
            | Self::CancelarMerge { projeto, .. }
            | Self::Buscar { projeto }
            | Self::Puxar { projeto }
            | Self::Enviar { projeto }
            | Self::Historico { projeto, .. }
            | Self::Guardar { projeto, .. }
            | Self::Guardados { projeto }
            | Self::AplicarGuardado { projeto, .. }
            | Self::ApagarGuardado { projeto, .. }
            | Self::DesfazerCommit { projeto } => projeto,
        }
    }
}

pub fn executar(pastas: &Pastas, projeto: &Projeto, comando: Comando) -> Resultado {
    let git =
        GitPelaLinhaDeComando::novo(pastas.execucao.clone()).perguntando_no_terminal(std::io::stdin().is_terminal());
    // Cada comando ou mostra algo e termina, ou vira uma operação e uma confirmação.
    let (operacao, sim) = match comando {
        Comando::Estado { json, .. } => {
            let visto = git.ver(projeto)?;
            if json {
                println!("{:#}", em_json(&visto));
            } else {
                estado(&visto);
            }
            return Ok(());
        }
        Comando::Diferenca { arquivo, fila, .. } => {
            git.diferenca(projeto, &na_raiz(projeto, arquivo), fila)?.lines().for_each(mostrar);
            return Ok(());
        }
        Comando::Branches { .. } => {
            branches(&git.ver(projeto)?);
            return Ok(());
        }
        Comando::Historico { quantos, .. } => {
            for c in git.ver(projeto)?.commits.iter().take(quantos) {
                let marca = if c.enviado { "" } else { "\t(não enviado)" };
                mostrar(&format!("{}\t{}\t{}\t{}{marca}", c.curto(), data(c.quando), c.autor, c.assunto));
            }
            return Ok(());
        }
        Comando::Guardados { .. } => {
            for g in git.ver(projeto)?.guardados {
                println!("{}\t{}\t{}", g.hash.get(..10).unwrap_or(&g.hash), data(g.quando), g.texto);
            }
            return Ok(());
        }
        Comando::Preparar { arquivos, .. } if arquivos.is_empty() => {
            (O::Preparar(git.ver(projeto)?.fora_da_fila().map(|a| a.caminho.clone()).collect()), true)
        }
        Comando::Preparar { arquivos, .. } => (O::Preparar(todos_na_raiz(projeto, arquivos)), true),
        Comando::Retirar { arquivos, .. } if arquivos.is_empty() => {
            (O::Retirar(git.ver(projeto)?.na_fila().map(|a| a.caminho.clone()).collect()), true)
        }
        Comando::Retirar { arquivos, .. } => (O::Retirar(todos_na_raiz(projeto, arquivos)), true),
        Comando::Descartar { arquivos, sim, .. } => (O::Descartar(todos_na_raiz(projeto, arquivos)), sim),
        Comando::Commit { mensagem, sem_preparo, .. } => (O::Commit { mensagem, preparo: !sem_preparo }, true),
        Comando::CriarBranch { nome, .. } => (O::CriarBranch(nome), true),
        Comando::Trocar { nome, .. } => {
            let remota = achar_branch(&git.ver(projeto)?, &nome)?;
            (O::TrocarBranch { nome, remota }, true)
        }
        Comando::ApagarBranch { nome, sim, .. } => {
            let visto = git.ver(projeto)?;
            let branch = visto.branches.iter().find(|b| !b.remota && b.nome == nome);
            let forcar = !branch.ok_or_else(|| format!("não há uma branch {nome} nesta máquina"))?.mesclada;
            (O::ApagarBranch { nome, forcar }, sim)
        }
        Comando::Mesclar { nome, .. } => {
            achar_branch(&git.ver(projeto)?, &nome)?;
            (O::Mesclar(nome), true)
        }
        Comando::CancelarMerge { sim, .. } => (O::CancelarMerge, sim),
        Comando::Buscar { .. } => (O::Buscar, true),
        Comando::Puxar { .. } => (O::Puxar, true),
        Comando::Enviar { .. } => (O::Enviar, true),
        Comando::Guardar { mensagem, .. } => (O::Guardar { mensagem }, true),
        Comando::AplicarGuardado { hash, .. } => {
            (O::AplicarGuardado { hash: achar_guardado(&git.ver(projeto)?, &hash)? }, true)
        }
        Comando::ApagarGuardado { hash, sim, .. } => {
            (O::ApagarGuardado(achar_guardado(&git.ver(projeto)?, &hash)?), sim)
        }
        Comando::DesfazerCommit { .. } => (O::DesfazerCommit, true),
    };
    if operacao.apaga() && !sim {
        return Err("isto apaga trabalho que não volta; para confirmar, repita com --sim".into());
    }
    servicos_git::operar(&git, projeto, &operacao, &mut progresso).map_err(|e| e.to_string())?;
    progresso(&operacao.textos().1);
    Ok(())
}

/// Os caminhos são relativos à raiz do projeto, como `git estado` os mostra; um
/// absoluto dentro dela também serve.
fn na_raiz(projeto: &Projeto, caminho: PathBuf) -> PathBuf {
    caminho.strip_prefix(&projeto.raiz).map(PathBuf::from).unwrap_or(caminho)
}

fn todos_na_raiz(projeto: &Projeto, caminhos: Vec<PathBuf>) -> Vec<PathBuf> {
    caminhos.into_iter().map(|c| na_raiz(projeto, c)).collect()
}

/// Se a branch é remota.
fn achar_branch(visto: &Repositorio, nome: &str) -> Resultado<bool> {
    let achada = visto.branches.iter().find(|b| b.nome == nome);
    achada.map(|b| b.remota).ok_or_else(|| format!("não há uma branch {nome} (veja com: git branches)"))
}

fn achar_guardado(visto: &Repositorio, comeco: &str) -> Resultado<String> {
    let mut achados = visto.guardados.iter().filter(|g| !comeco.is_empty() && g.hash.starts_with(comeco));
    match (achados.next(), achados.next()) {
        (Some(unico), None) => Ok(unico.hash.clone()),
        (Some(_), Some(_)) => Err(format!("{comeco} serve a mais de um; escreva mais do hash")),
        _ => Err(format!("não há nada guardado com {comeco} (veja com: git guardados)")),
    }
}

fn data(segundos: i64) -> String {
    let data = chrono::DateTime::from_timestamp(segundos, 0);
    data.map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
}

fn estado(visto: &Repositorio) {
    let branch = visto.branch.as_deref().unwrap_or("(commit solto)");
    let upstream = visto.upstream.as_deref().unwrap_or("sem remoto");
    println!("{branch}\t{upstream}\ta enviar: {}\ta puxar: {}", visto.adiante, visto.atras);
    if visto.mesclando {
        println!("merge pela metade");
    }
    let mostrar = |nome: &str, mudanca: Option<Mudanca>, a: &ArquivoAlterado| {
        println!("  {nome}\t{}\t{}", mudanca.map_or("", Mudanca::rotulo), a.caminho.display());
    };
    visto.conflitos().for_each(|a| mostrar("conflito", None, a));
    visto.na_fila().for_each(|a| mostrar("na fila", a.fila, a));
    visto.fora_da_fila().for_each(|a| mostrar("fora", a.fora, a));
}

fn branches(visto: &Repositorio) {
    for b in &visto.branches {
        let marca = if b.atual { "*" } else { " " };
        let mesclada = if b.mesclada { "" } else { "\t(não mesclada)" };
        println!("{marca} {}\t{}{mesclada}", b.nome, b.assunto);
    }
}

fn em_json(visto: &Repositorio) -> serde_json::Value {
    let arquivo = |a: &ArquivoAlterado| {
        serde_json::json!({
            "caminho": a.caminho.to_string_lossy(),
            "fila": a.fila.map(Mudanca::rotulo),
            "fora": a.fora.map(Mudanca::rotulo),
            "conflito": a.conflito,
        })
    };
    serde_json::json!({
        "branch": visto.branch,
        "upstream": visto.upstream,
        "adiante": visto.adiante,
        "atras": visto.atras,
        "mesclando": visto.mesclando,
        "arquivos": visto.arquivos.iter().map(arquivo).collect::<Vec<_>>(),
    })
}
