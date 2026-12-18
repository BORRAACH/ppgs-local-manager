//! A diferença do arquivo aberto, linha a linha.

use egui::{Align, Color32, Frame, Layout, Margin, RichText, ScrollArea, Ui, vec2};

use crate::app::{Cena, Intencao};
use crate::componentes::{Estilo, botao, vazio};
use crate::tema::{Tokens, media, mono};

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    let git = cena.sessao.projeto_ativo().and_then(|p| cena.sessao.git(&p.id));
    let Some(diferenca) = git.and_then(|g| g.diferenca.as_ref()) else {
        vazio(ui, "copy", "Nenhum arquivo aberto", "Escolha um arquivo da lista para ver o que mudou nele.");
        return;
    };
    let t = Tokens::de(ui.ctx());
    Frame::new().inner_margin(Margin::symmetric(16, 8)).show(ui, |ui| {
        let lado = if diferenca.arquivo.da_fila { "na fila" } else { "fora da fila" };
        let nome = format!("{} ({lado})", diferenca.arquivo.caminho.display());
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 30.0), Layout::right_to_left(Align::Center), |ui| {
            if botao(ui, Some("file-text"), "Abrir no editor", Estilo::Plano, None).clicked() {
                cena.intencoes.push(Intencao::AbrirNoEditor(diferenca.arquivo.caminho.clone(), None));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(nome).font(media(13.0))).truncate());
            });
        });
    });
    let texto = match &diferenca.texto {
        None => return,
        Some(Err(erro)) => {
            vazio(ui, "circle-x", "Não foi possível ver a diferença", erro);
            return;
        }
        Some(Ok(texto)) if texto.trim().is_empty() => {
            vazio(ui, "copy", "Sem diferença de texto", "O arquivo está vazio, ou só mudou a permissão dele.");
            return;
        }
        Some(Ok(texto)) => texto,
    };
    let linhas: Vec<_> = texto.lines().skip_while(|l| cabecalho(l)).collect();
    ui.spacing_mut().item_spacing.y = 0.0;
    let altura = ui.fonts_mut(|f| f.row_height(&mono(12.0))) + 3.0;
    ScrollArea::both()
        .id_salt((&diferenca.arquivo.caminho, diferenca.arquivo.da_fila))
        .auto_shrink(false)
        .content_margin(Margin::symmetric(16, 4))
        .show_rows(ui, altura, linhas.len(), |ui, faixa| {
            let primeira = faixa.start;
            for (i, linha) in linhas.get(faixa).unwrap_or_default().iter().enumerate() {
                let texto = RichText::new(linha.replace('\t', "    ")).font(mono(12.0)).color(cor(&t, linha));
                ui.push_id(primeira + i, |ui| ui.add(egui::Label::new(texto).extend().selectable(true)));
            }
        });
}

/// As linhas do Git antes da primeira alteração: o nome do arquivo já está em cima.
fn cabecalho(linha: &str) -> bool {
    ["diff --git ", "index ", "--- ", "+++ ", "new file mode ", "deleted file mode "]
        .iter()
        .any(|inicio| linha.starts_with(inicio))
}

/// O sinal na frente da linha diz o mesmo que a cor.
fn cor(t: &Tokens, linha: &str) -> Color32 {
    match linha.as_bytes().first() {
        Some(b'+') => t.sucesso,
        Some(b'-') => t.erro,
        Some(b'@') => t.destaque_texto,
        _ => t.texto,
    }
}
