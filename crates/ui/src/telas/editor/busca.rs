//! A busca em todos os arquivos do projeto.

use std::path::Path;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align2, Role, ScrollArea, Sense, Ui, WidgetInfo, vec2};
use ppgs_aplicacao::servicos_arquivos::{Achados, LinhaAchada};

use super::Foco;
use crate::app::{Cena, Intencao};
use crate::componentes::{Estilo, LinhaDeArquivo, botao, caixa, campo, linha_de_arquivo, suave};
use crate::telas::nome_e_pasta;
use crate::tema::{RAIO, Tokens, Toque, foco, mono, normal};

enum Item<'a> {
    Arquivo(&'a Path, usize),
    Linha(&'a Path, &'a LinhaAchada),
}

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    let visao = &mut cena.visao.editor;
    let (resposta, enter) = campo(ui, &mut visao.consulta.texto, "Buscar no projeto", "O que procurar");
    if visao.tomar_foco(ui, Foco::Busca) {
        resposta.request_focus();
    }
    if caixa(ui, visao.consulta.diferencia_caixa, "Diferenciar maiúsculas", None).clicked() {
        visao.consulta.diferencia_caixa ^= true;
    }
    let consulta = visao.consulta.clone();
    let motivo = consulta.texto.is_empty().then_some("Escreva o que procurar");
    if botao(ui, Some("search"), "Buscar", Estilo::Principal, motivo).clicked() || (enter && motivo.is_none()) {
        cena.pedir(Intencao::BuscarNoProjeto(consulta));
    }
    ui.add_space(6.0);
    let sessao = cena.sessao;
    let Some(busca) = sessao.editor_ativo().and_then(|e| e.busca.as_ref()) else {
        return suave(ui, "Procura no que está salvo, menos no que o projeto ignora em local.observar.ignorar.");
    };
    match &busca.achados {
        None => suave(ui, "Procurando…"),
        Some(Err(erro)) => suave(ui, &format!("Não foi possível procurar: {erro}")),
        Some(Ok(achados)) if achados.arquivos.is_empty() => {
            suave(ui, &format!("Nada com “{}”.", busca.consulta.texto));
        }
        Some(Ok(achados)) => {
            suave(ui, &resumo(&busca.consulta.texto, achados));
            ui.add_space(4.0);
            resultados(ui, cena, achados);
        }
    }
}

fn resumo(procurado: &str, achados: &Achados) -> String {
    let quantos = |n: usize, um: &str, varios: &str| if n == 1 { format!("1 {um}") } else { format!("{n} {varios}") };
    let linhas = quantos(achados.linhas(), "linha", "linhas");
    let arquivos = quantos(achados.arquivos.len(), "arquivo", "arquivos");
    let mais = if achados.cortado { " Há mais: procure algo mais específico." } else { "" };
    format!("“{procurado}” em {linhas} de {arquivos}.{mais}")
}

fn resultados(ui: &mut Ui, cena: &mut Cena<'_>, achados: &Achados) {
    let itens: Vec<_> = achados
        .arquivos
        .iter()
        .flat_map(|(caminho, linhas)| {
            let linhas_dele = linhas.iter().map(|linha| Item::Linha(caminho, linha));
            std::iter::once(Item::Arquivo(caminho, linhas.len())).chain(linhas_dele)
        })
        .collect();
    ui.spacing_mut().item_spacing.y = 1.0;
    ScrollArea::vertical().id_salt("editor-busca").auto_shrink(false).show_rows(ui, 30.0, itens.len(), |ui, faixa| {
        for item in itens.get(faixa).unwrap_or_default() {
            let (caminho, linha) = match item {
                Item::Arquivo(caminho, quantas) => (*caminho, cabecalho(ui, caminho, *quantas).then_some(None)),
                Item::Linha(caminho, linha) => {
                    let clicada = ui.push_id((caminho, linha.numero), |ui| uma_linha(ui, caminho, linha)).inner;
                    (*caminho, clicada.then_some(Some(linha.numero)))
                }
            };
            if let Some(linha) = linha {
                cena.pedir(Intencao::AbrirNoEditor(caminho.to_path_buf(), linha));
            }
        }
    });
}

fn cabecalho(ui: &mut Ui, caminho: &Path, quantas: usize) -> bool {
    let (nome, pasta) = nome_e_pasta(caminho);
    let nota = quantas.to_string();
    let dados = LinhaDeArquivo {
        icone: Some(("file-text", 0.0)),
        nome: &nome,
        pasta: &pasta,
        nota: (&nota, Tokens::de(ui.ctx()).texto_suave),
        aberto: false,
        descricao: &format!("Abrir {}", caminho.display()),
    };
    ui.push_id(caminho, |ui| linha_de_arquivo(ui, ui.available_width(), &dados).clicked()).inner
}

/// O número da linha e o trecho, com o que foi achado marcado.
fn uma_linha(ui: &mut Ui, caminho: &Path, linha: &LinhaAchada) -> bool {
    const DO_NUMERO: f32 = 44.0;
    let t = Tokens::de(ui.ctx());
    let (rect, resposta) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    Toque::acompanhar(ui, &resposta).fundo(ui, rect, RAIO, false);
    let meio = rect.center().y;
    let x = rect.left() + DO_NUMERO;
    let numero = linha.numero.to_string();
    ui.painter().text(egui::pos2(x - 8.0, meio), Align2::RIGHT_CENTER, numero, normal(11.0), t.texto_fraco);
    let formato = |fundo| TextFormat { font_id: mono(11.5), color: t.texto, background: fundo, ..Default::default() };
    let mut job = LayoutJob::default();
    let trecho = |de, ate| linha.trecho.get(de..ate).unwrap_or_default();
    job.append(trecho(0, linha.faixa.start), 0.0, formato(egui::Color32::TRANSPARENT));
    job.append(trecho(linha.faixa.start, linha.faixa.end), 0.0, formato(t.achado));
    job.append(trecho(linha.faixa.end, linha.trecho.len()), 0.0, formato(egui::Color32::TRANSPARENT));
    job.wrap = TextWrapping::truncate_at_width(rect.right() - x - 6.0);
    let galeria = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(egui::pos2(x, meio - galeria.size().y / 2.0), galeria, t.texto);
    foco(ui, &resposta, RAIO);
    let nome = format!("Abrir {} na linha {}: {}", caminho.display(), linha.numero, linha.trecho);
    resposta.widget_info(|| WidgetInfo::labeled(Role::Button, true, &nome));
    resposta.on_hover_text(&nome).clicked()
}
