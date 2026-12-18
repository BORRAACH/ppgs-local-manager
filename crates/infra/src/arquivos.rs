//! Os arquivos de um projeto no disco, para o editor. É o único lugar, além do Git, que
//! altera o código: por isso confere para onde o caminho leva antes de abrir qualquer coisa.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use ppgs_aplicacao::{ArquivosDoProjeto, ErroDeArquivo};
use ppgs_dominio::{Conteudo, Observacao, Projeto, impede_caminho};

use crate::git::GitPelaLinhaDeComando;

const MAIOR_ARQUIVO: u64 = 1024 * 1024;
/// Fora de um repositório, a pasta pode ser qualquer uma.
const MAIOR_LISTA: usize = 20_000;

pub struct ArquivosNaPasta {
    git: GitPelaLinhaDeComando,
}

fn com_contexto(caminho: &Path) -> impl Fn(io::Error) -> ErroDeArquivo + '_ {
    move |erro| match erro.kind() {
        ErrorKind::NotFound => ErroDeArquivo::NaoExiste,
        ErrorKind::PermissionDenied => ErroDeArquivo::Outro(format!("sem permissão em {}", caminho.display())),
        _ => ErroDeArquivo::Outro(format!("{}: {erro}", caminho.display())),
    }
}

fn recusar(motivo: &str) -> ErroDeArquivo {
    ErroDeArquivo::Outro(motivo.to_owned())
}

/// Onde o arquivo está de verdade, seguindo os links, se for dentro do projeto. Vale
/// também para um que ainda não existe, pela pasta mais próxima que já existe.
fn no_disco(projeto: &Projeto, relativo: &Path) -> Result<PathBuf, ErroDeArquivo> {
    if let Some(motivo) = impede_caminho(relativo) {
        return Err(recusar(motivo));
    }
    let raiz = projeto.raiz.canonicalize().map_err(com_contexto(&projeto.raiz))?;
    let escrito = raiz.join(relativo);
    let mut existente = escrito.as_path();
    // Um link para o nada existe, mas não leva a lugar nenhum: não é nosso para trocar.
    while existente.symlink_metadata().is_err() {
        existente = existente.parent().ok_or(ErroDeArquivo::NaoExiste)?;
    }
    let destino = existente.canonicalize().map_err(com_contexto(&escrito))?;
    let dentro = destino.strip_prefix(&raiz).map_err(|_| recusar("o caminho leva para fora da pasta do projeto"))?;
    if !dentro.as_os_str().is_empty()
        && let Some(motivo) = impede_caminho(dentro)
    {
        return Err(recusar(motivo));
    }
    // `join` com nada acrescentaria uma barra no fim.
    Ok(match escrito.strip_prefix(existente) {
        Ok(resto) if !resto.as_os_str().is_empty() => destino.join(resto),
        _ => destino,
    })
}

fn criar_pastas(caminho: &Path) -> Result<(), ErroDeArquivo> {
    let Some(pasta) = caminho.parent() else { return Ok(()) };
    fs::create_dir_all(pasta)
        .map_err(|erro| recusar(&format!("não foi possível criar a pasta {}: {erro}", pasta.display())))
}

impl ArquivosNaPasta {
    pub fn novo(git: GitPelaLinhaDeComando) -> Self {
        Self { git }
    }
}

impl ArquivosDoProjeto for ArquivosNaPasta {
    fn listar(&self, projeto: &Projeto) -> Result<Vec<PathBuf>, String> {
        if let Some(do_git) = self.git.arquivos(projeto) {
            return Ok(do_git?.into_iter().filter(|a| projeto.raiz.join(a).is_file()).collect());
        }
        let observados = projeto.local.iter().flat_map(|l| &l.observar.ignorar);
        let fora = observados.chain(&projeto.execucao.ocultar).cloned().chain([".git".into()]).collect();
        let fora = Observacao { extensoes: Vec::new(), ignorar: fora };
        fs::read_dir(&projeto.raiz).map_err(|erro| format!("{}: {erro}", projeto.raiz.display()))?;
        let mut achados = BTreeSet::new();
        percorrer(&projeto.raiz, Path::new(""), &fora, &mut achados);
        Ok(achados.into_iter().collect())
    }

    fn ler(&self, projeto: &Projeto, caminho: &Path) -> Result<Conteudo, ErroDeArquivo> {
        let caminho = no_disco(projeto, caminho)?;
        let dados = fs::metadata(&caminho).map_err(com_contexto(&caminho))?;
        // Ler um dispositivo ou um pipe poderia não terminar nunca.
        if !dados.is_file() {
            return Err(recusar("não é um arquivo comum"));
        }
        let mut bytes = Vec::new();
        let aberto = File::open(&caminho).map_err(com_contexto(&caminho))?;
        aberto.take(MAIOR_ARQUIVO + 1).read_to_end(&mut bytes).map_err(com_contexto(&caminho))?;
        if bytes.contains(&0) {
            return Err(ErroDeArquivo::NaoEhTexto);
        }
        if bytes.len() as u64 > MAIOR_ARQUIVO {
            return Err(ErroDeArquivo::GrandeDemais(MAIOR_ARQUIVO / 1024));
        }
        String::from_utf8(bytes).map(Conteudo::do_disco).map_err(|_| ErroDeArquivo::NaoEhTexto)
    }

    fn gravar(&self, projeto: &Projeto, caminho: &Path, conteudo: &Conteudo) -> Result<(), ErroDeArquivo> {
        let caminho = no_disco(projeto, caminho)?;
        criar_pastas(&caminho)?;
        let permissoes = match fs::metadata(&caminho) {
            Ok(dados) if !dados.is_file() => return Err(recusar("não é um arquivo comum")),
            Ok(dados) if dados.permissions().readonly() => return Err(recusar("o arquivo é somente leitura")),
            Ok(dados) => Some(dados.permissions()),
            Err(_) => None,
        };
        // Temporário e troca: uma queda no meio não deixa meio arquivo. A extensão não é
        // a do arquivo, para o reinício automático não ver dois.
        let nome = caminho.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let temporario = caminho.with_file_name(format!(".{nome}.ppgs-{}", std::process::id()));
        let gravar = || {
            let mut arquivo = File::create(&temporario)?;
            arquivo.write_all(conteudo.para_o_disco().as_bytes())?;
            if let Some(permissoes) = permissoes {
                arquivo.set_permissions(permissoes)?;
            }
            arquivo.sync_all()?;
            fs::rename(&temporario, &caminho)
        };
        gravar().map_err(|erro| {
            _ = fs::remove_file(&temporario);
            com_contexto(&caminho)(erro)
        })
    }

    fn criar(&self, projeto: &Projeto, caminho: &Path) -> Result<(), ErroDeArquivo> {
        let caminho = no_disco(projeto, caminho)?;
        if caminho.exists() {
            return Err(recusar("já existe algo com esse nome"));
        }
        criar_pastas(&caminho)?;
        File::create_new(&caminho).map(|_| ()).map_err(com_contexto(&caminho))
    }
}

fn percorrer(raiz: &Path, relativa: &Path, fora: &Observacao, achados: &mut BTreeSet<PathBuf>) {
    let Ok(entradas) = fs::read_dir(raiz.join(relativa)) else { return };
    for entrada in entradas.flatten() {
        let caminho = relativa.join(entrada.file_name());
        // Um link para uma pasta não é seguido: poderia dar em círculos.
        let Ok(tipo) = entrada.file_type() else { continue };
        if achados.len() >= MAIOR_LISTA {
            return;
        }
        if fora.ignora(&caminho) {
            continue;
        }
        if tipo.is_dir() {
            percorrer(raiz, &caminho, fora, achados);
        } else if entrada.path().is_file() {
            achados.insert(caminho);
        }
    }
}
