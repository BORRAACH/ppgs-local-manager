//! Os arquivos do projeto: em árvore ou, com algo no filtro, em uma lista corrida.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use egui::{Align, Layout, ScrollArea, Ui};
use ppgs_aplicacao::{Documento, IdComando};
use ppgs_dominio::Identificador;

use super::Foco;
use crate::app::{Cena, Intencao};
use crate::casca::simples;
use crate::componentes::{LinhaDeArquivo, campo, linha_de_arquivo, suave};
use crate::telas::nome_e_pasta;
use crate::tema::Tokens;

/// Quanto cada nível da árvore entra.
const RECUO: f32 = 14.0;

#[derive(Debug, PartialEq, Eq)]
enum Item<'a> {
    Pasta { caminho: PathBuf, nivel: usize, aberta: bool },
    Arquivo { caminho: &'a Path, nivel: usize },
}

/// As linhas visíveis da árvore: em cada pasta, primeiro as pastas e depois os arquivos.
/// Os caminhos chegam em ordem, então os de uma pasta estão juntos.
fn arvore<'a>(mut arquivos: &'a [PathBuf], nivel: usize, abertas: &HashSet<PathBuf>, itens: &mut Vec<Item<'a>>) {
    let mut soltos = Vec::new();
    while let Some((primeiro, resto)) = arquivos.split_first() {
        let mut partes = primeiro.components().skip(nivel);
        let nome = partes.next();
        if partes.next().is_none() {
            soltos.push(Item::Arquivo { caminho: primeiro, nivel });
            arquivos = resto;
            continue;
        }
        let juntos = arquivos.iter().take_while(|a| a.components().nth(nivel) == nome).count();
        let (desta, depois) = arquivos.split_at(juntos);
        let caminho: PathBuf = primeiro.components().take(nivel + 1).collect();
        let aberta = abertas.contains(&caminho);
        itens.push(Item::Pasta { caminho, nivel, aberta });
        if aberta {
            arvore(desta, nivel + 1, abertas, itens);
        }
        arquivos = depois;
    }
    itens.append(&mut soltos);
}

/// Os arquivos que têm todas as palavras do filtro no caminho.
fn filtrar<'a>(arquivos: &'a [PathBuf], filtro: &str) -> Vec<Item<'a>> {
    let filtro = simples(filtro);
    let serve = |a: &&PathBuf| {
        let caminho = simples(&a.to_string_lossy());
        filtro.split_whitespace().all(|palavra| caminho.contains(palavra))
    };
    arquivos.iter().filter(serve).map(|caminho| Item::Arquivo { caminho, nivel: 0 }).collect()
}

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>, projeto: &Identificador) {
    let enter = ui
        .allocate_ui_with_layout(egui::vec2(ui.available_width(), 34.0), Layout::right_to_left(Align::Center), |ui| {
            cena.icone(ui, IdComando::NovoArquivo, false);
            let visao = &mut cena.visao.editor;
            let (resposta, enter) = campo(ui, &mut visao.filtro, "Filtrar os arquivos", "Filtrar pelo nome");
            if visao.tomar_foco(ui, Foco::Filtro) {
                resposta.request_focus();
            }
            enter
        })
        .inner;
    ui.add_space(4.0);
    let sessao = cena.sessao;
    let Some(editor) = sessao.editor(projeto) else { return };
    let arquivos = match &editor.arquivos {
        None => return suave(ui, "Listando os arquivos…"),
        Some(Err(erro)) => return suave(ui, &format!("Não foi possível listar os arquivos: {erro}")),
        Some(Ok(arquivos)) => arquivos,
    };
    let abertas = cena.visao.editor.pastas.entry(projeto.clone()).or_default();
    let filtrando = !cena.visao.editor.filtro.trim().is_empty();
    let itens = if filtrando {
        filtrar(arquivos, &cena.visao.editor.filtro)
    } else {
        let mut itens = Vec::new();
        arvore(arquivos, 0, abertas, &mut itens);
        itens
    };
    if itens.is_empty() {
        return suave(ui, if filtrando { "Nenhum arquivo com esse nome." } else { "O projeto não tem arquivos." });
    }
    if let (true, Some(Item::Arquivo { caminho, .. })) = (enter && filtrando, itens.first()) {
        cena.pedir(Intencao::AbrirNoEditor(caminho.to_path_buf(), None));
    }

    let ativo = editor.ativo().map(|d| d.caminho.as_path());
    let mut alternada = None;
    ui.spacing_mut().item_spacing.y = 1.0;
    ScrollArea::vertical().id_salt(("editor-arquivos", filtrando)).auto_shrink(false).show_rows(
        ui,
        30.0,
        itens.len(),
        |ui, faixa| {
            for item in itens.get(faixa).unwrap_or_default() {
                match item {
                    Item::Pasta { caminho, nivel, aberta } => {
                        if pasta(ui, caminho, *nivel, *aberta) {
                            alternada = Some(caminho);
                        }
                    }
                    Item::Arquivo { caminho, nivel } => {
                        let nao_salvo = editor.documento(caminho).is_some_and(Documento::nao_salvo);
                        if arquivo(ui, caminho, *nivel, filtrando, ativo == Some(caminho), nao_salvo) {
                            cena.intencoes.push(Intencao::AbrirNoEditor(caminho.to_path_buf(), None));
                        }
                    }
                }
            }
        },
    );
    if let Some(pasta) = alternada {
        let abertas = cena.visao.editor.pastas.entry(projeto.clone()).or_default();
        if !abertas.remove(pasta) {
            abertas.insert(pasta.clone());
        }
    }
}

fn pasta(ui: &mut Ui, caminho: &Path, nivel: usize, aberta: bool) -> bool {
    let (nome, _) = nome_e_pasta(caminho);
    let descricao = format!("Pasta {}: {}", caminho.display(), if aberta { "aberta" } else { "fechada" });
    let icone = if aberta { "folder-open" } else { "folder" };
    let dados = LinhaDeArquivo {
        icone: Some((icone, nivel as f32 * RECUO)),
        nome: &nome,
        pasta: "",
        nota: ("", Tokens::de(ui.ctx()).texto_fraco),
        aberto: false,
        descricao: &descricao,
    };
    ui.push_id(caminho, |ui| linha_de_arquivo(ui, ui.available_width(), &dados).clicked()).inner
}

fn arquivo(ui: &mut Ui, caminho: &Path, nivel: usize, com_pasta: bool, aberto: bool, nao_salvo: bool) -> bool {
    let (nome, pasta) = nome_e_pasta(caminho);
    let inteiro = caminho.display();
    let descricao = if nao_salvo { format!("Abrir {inteiro} (não salvo)") } else { format!("Abrir {inteiro}") };
    let dados = LinhaDeArquivo {
        icone: Some(("file-text", nivel as f32 * RECUO)),
        nome: &nome,
        pasta: if com_pasta { &pasta } else { "" },
        nota: (if nao_salvo { "não salvo" } else { "" }, Tokens::de(ui.ctx()).alerta),
        aberto,
        descricao: &descricao,
    };
    ui.push_id(caminho, |ui| linha_de_arquivo(ui, ui.available_width(), &dados).clicked()).inner
}

#[cfg(test)]
mod testes {
    use super::*;

    fn arquivos() -> Vec<PathBuf> {
        ["a.py", "qml/Main.qml", "qml/pages/Salao.qml", "qml/pages/salao/Mesa.qml", "z/z.py"].map(PathBuf::from).into()
    }

    #[test]
    fn a_arvore_mostra_so_o_que_esta_aberto_com_as_pastas_antes() {
        let todos = arquivos();
        let linhas = |abertas: &[&str]| {
            let mut itens = Vec::new();
            arvore(&todos, 0, &abertas.iter().map(PathBuf::from).collect(), &mut itens);
            let linha = |i: &Item<'_>| match i {
                Item::Pasta { caminho, nivel, .. } => format!("{nivel} {}/", caminho.display()),
                Item::Arquivo { caminho, nivel } => format!("{nivel} {}", caminho.display()),
            };
            itens.iter().map(linha).collect::<Vec<_>>()
        };
        assert_eq!(linhas(&[]), ["0 qml/", "0 z/", "0 a.py"]);
        assert_eq!(
            linhas(&["qml", "qml/pages"]),
            [
                "0 qml/",
                "1 qml/pages/",
                "2 qml/pages/salao/",
                "2 qml/pages/Salao.qml",
                "1 qml/Main.qml",
                "0 z/",
                "0 a.py"
            ]
        );
        assert_eq!(linhas(&["qml/pages"]).len(), 3, "uma pasta aberta dentro de uma fechada não aparece");
    }

    #[test]
    fn o_filtro_vale_para_a_pasta_e_em_qualquer_ordem() {
        let todos = arquivos();
        assert_eq!(filtrar(&todos, "SALAO pages").len(), 2);
        assert_eq!(filtrar(&todos, "salão mesa").len(), 1);
        assert!(filtrar(&todos, "nada").is_empty());
    }
}
