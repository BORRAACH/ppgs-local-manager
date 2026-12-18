//! `arquivo …`: os arquivos de um projeto, como o editor os vê e os grava.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use clap::Subcommand;
use ppgs_aplicacao::{ArquivosDoProjeto, servicos_arquivos};
use ppgs_dominio::{Consulta, Conteudo, Projeto};
use ppgs_infra::{ArquivosNaPasta, GitPelaLinhaDeComando, Pastas};

use crate::{Resultado, mostrar, na_raiz, progresso, texto};

#[derive(Subcommand)]
pub enum Comando {
    /// Lista os arquivos do projeto, sem o que o Git ignora
    Listar { projeto: String },
    /// Mostra um arquivo
    Ver { projeto: String, arquivo: PathBuf },
    /// Cria um arquivo vazio, e as pastas que faltarem
    Criar { projeto: String, arquivo: PathBuf },
    /// Troca o conteúdo de um arquivo pelo que vier da entrada
    Salvar {
        projeto: String,
        arquivo: PathBuf,
        /// Confirma: o que havia no arquivo se perde
        #[arg(long)]
        sim: bool,
    },
    /// Procura um texto em todos os arquivos
    Buscar {
        projeto: String,
        texto: String,
        /// Maiúsculas e minúsculas contam
        #[arg(long)]
        diferenciar_caixa: bool,
    },
}

impl Comando {
    pub fn projeto(&self) -> &str {
        match self {
            Self::Listar { projeto }
            | Self::Ver { projeto, .. }
            | Self::Criar { projeto, .. }
            | Self::Salvar { projeto, .. }
            | Self::Buscar { projeto, .. } => projeto,
        }
    }
}

pub fn executar(pastas: &Pastas, projeto: &Projeto, comando: Comando) -> Resultado {
    let arquivos = ArquivosNaPasta::novo(GitPelaLinhaDeComando::novo(pastas.execucao.clone()));
    match comando {
        Comando::Listar { .. } => {
            arquivos.listar(projeto)?.iter().for_each(|a| mostrar(&a.display().to_string()));
        }
        Comando::Ver { arquivo, .. } => {
            let conteudo = arquivos.ler(projeto, &na_raiz(projeto, arquivo)).map_err(texto)?;
            // Os mesmos bytes do arquivo: serve para editar e mandar de volta a `salvar`.
            // Se quem lê já fechou, não há mais o que mostrar.
            _ = std::io::stdout().write_all(conteudo.para_o_disco().as_bytes());
        }
        Comando::Criar { arquivo, .. } => {
            let arquivo = na_raiz(projeto, arquivo);
            arquivos.criar(projeto, &arquivo).map_err(texto)?;
            progresso(&format!("{} criado", arquivo.display()));
        }
        Comando::Salvar { arquivo, sim, .. } => salvar(&arquivos, projeto, &na_raiz(projeto, arquivo), sim)?,
        Comando::Buscar { texto, diferenciar_caixa, .. } => {
            let consulta = Consulta { texto, diferencia_caixa: diferenciar_caixa };
            let achados = servicos_arquivos::buscar(&arquivos, projeto, &consulta)?;
            for (caminho, linhas) in &achados.arquivos {
                for linha in linhas {
                    mostrar(&format!("{}:{}:{}", caminho.display(), linha.numero, linha.trecho));
                }
            }
            if achados.cortado {
                progresso("há mais do que isto: procure algo mais específico");
            }
        }
    }
    Ok(())
}

fn salvar(arquivos: &ArquivosNaPasta, projeto: &Projeto, caminho: &Path, sim: bool) -> Resultado {
    let antes = arquivos.ler(projeto, caminho).map_err(texto)?;
    if !sim {
        return Err(format!("isto substitui {}; para confirmar, repita com --sim", caminho.display()));
    }
    let mut novo = String::new();
    std::io::stdin().read_to_string(&mut novo).map_err(|_| "a entrada não é texto em UTF-8")?;
    let novo = Conteudo::do_disco(novo);
    servicos_arquivos::salvar(arquivos, projeto, caminho, Some(&antes), &novo).map_err(texto)?;
    progresso(&format!("{} salvo", caminho.display()));
    Ok(())
}
