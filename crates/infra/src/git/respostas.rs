//! Como as saídas do Git são entendidas. Só formatos feitos para máquinas, que não
//! mudam com o idioma nem com a configuração.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use ppgs_dominio::{ArquivoAlterado, Branch, Commit, Guardado, Mudanca, Repositorio};

fn caminho(bytes: &[u8]) -> PathBuf {
    OsStr::from_bytes(bytes).into()
}

fn texto(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn mudanca(letra: u8) -> Option<Mudanca> {
    match letra {
        b'A' | b'C' => Some(Mudanca::Novo),
        b'M' | b'T' => Some(Mudanca::Modificado),
        b'D' => Some(Mudanca::Removido),
        b'R' => Some(Mudanca::Renomeado),
        _ => None,
    }
}

/// `git status --porcelain=v2 --branch -z`.
pub fn situacao(saida: &[u8]) -> Repositorio {
    let mut repositorio = Repositorio::default();
    let mut partes = saida.split(|b| *b == 0);
    while let Some(parte) = partes.next() {
        match parte {
            [b'#', b' ', resto @ ..] => cabecalho(&mut repositorio, &texto(resto)),
            [b'?', b' ', nome @ ..] => repositorio.arquivos.push(ArquivoAlterado {
                caminho: caminho(nome),
                de: None,
                fila: None,
                fora: Some(Mudanca::Novo),
                conflito: false,
            }),
            [tipo @ (b'1' | b'2' | b'u'), b' ', fila, fora, b' ', resto @ ..] => {
                // Campos fixos entre o XY e o nome, que é o último e pode ter espaços.
                let campos = match tipo {
                    b'1' => 6,
                    b'2' => 7,
                    _ => 8,
                };
                let Some(nome) = resto.splitn(campos + 1, |b| *b == b' ').nth(campos) else { continue };
                repositorio.arquivos.push(ArquivoAlterado {
                    caminho: caminho(nome),
                    // O nome antigo vem na parte seguinte.
                    de: if *tipo == b'2' { partes.next().map(caminho) } else { None },
                    fila: mudanca(*fila),
                    fora: mudanca(*fora),
                    conflito: *tipo == b'u',
                });
            }
            _ => {}
        }
    }
    repositorio
}

fn cabecalho(repositorio: &mut Repositorio, linha: &str) {
    match linha.split_once(' ') {
        Some(("branch.head", nome)) if nome != "(detached)" => repositorio.branch = Some(nome.to_owned()),
        Some(("branch.upstream", nome)) => repositorio.upstream = Some(nome.to_owned()),
        Some(("branch.ab", contas)) => {
            let mut contas = contas.split(' ').map(|n| n.trim_start_matches(['+', '-']).parse().unwrap_or(0));
            repositorio.adiante = contas.next().unwrap_or(0);
            repositorio.atras = contas.next().unwrap_or(0);
        }
        _ => {}
    }
}

/// `git for-each-ref`, uma branch por linha. Uma remota que já tem a sua local fica
/// de fora: seria a mesma coisa duas vezes.
pub fn branches(saida: &[u8], mescladas: &str) -> Vec<Branch> {
    let mescladas: HashSet<_> = mescladas.lines().collect();
    let saida = texto(saida);
    let mut lidas = Vec::new();
    for linha in saida.lines() {
        let mut campos = linha.split('\0');
        let (Some(referencia), Some(atual), Some(upstream), Some(assunto)) =
            (campos.next(), campos.next(), campos.next(), campos.next())
        else {
            continue;
        };
        let (nome, remota) = match (referencia.strip_prefix("refs/heads/"), referencia.strip_prefix("refs/remotes/")) {
            (Some(nome), _) => (nome, false),
            (None, Some(nome)) if !nome.ends_with("/HEAD") => (nome, true),
            _ => continue,
        };
        lidas.push(Branch {
            nome: nome.to_owned(),
            remota,
            atual: atual == "*",
            upstream: (!upstream.is_empty()).then(|| upstream.to_owned()),
            mesclada: mescladas.contains(referencia),
            assunto: assunto.to_owned(),
        });
    }
    let acompanhadas: HashSet<_> = lidas.iter().filter_map(|b| b.upstream.clone()).collect();
    lidas.retain(|b| !b.remota || !acompanhadas.contains(&b.nome));
    lidas
}

/// Os registros de um comando com `-z`, com os campos separados por `%x1f`.
fn registros(saida: &[u8]) -> Vec<Vec<String>> {
    let partes = saida.split(|b| *b == 0).filter(|p| !p.is_empty());
    partes.map(|p| texto(p).trim_start_matches('\n').split('\u{1f}').map(str::to_owned).collect()).collect()
}

pub fn commits(saida: &[u8], por_enviar: &str) -> Vec<Commit> {
    let por_enviar: HashSet<_> = por_enviar.lines().collect();
    let converter = |campos: Vec<String>| {
        let [hash, autor, quando, assunto] = <[String; 4]>::try_from(campos).ok()?;
        let enviado = !por_enviar.contains(hash.as_str());
        Some(Commit { hash, autor, quando: quando.parse().unwrap_or(0), assunto, enviado })
    };
    registros(saida).into_iter().filter_map(converter).collect()
}

pub fn guardados(saida: &[u8]) -> Vec<Guardado> {
    let converter = |campos: Vec<String>| {
        let [hash, quando, texto] = <[String; 3]>::try_from(campos).ok()?;
        // `On master: mensagem`, ou `WIP on master: 1a2b3c assunto` sem mensagem.
        let texto = match (texto.strip_prefix("On "), texto.strip_prefix("WIP on ")) {
            (Some(resto), _) => resto.split_once(": ").map_or(resto, |(_, mensagem)| mensagem).to_owned(),
            (None, Some(resto)) => format!("Sem descrição, em {resto}"),
            _ => texto,
        };
        Some(Guardado { hash, quando: quando.parse().unwrap_or(0), texto })
    };
    registros(saida).into_iter().filter_map(converter).collect()
}
