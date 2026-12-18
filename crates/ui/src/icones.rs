//! Os ícones Lucide (ISC), embutidos e pintados com a cor do tema.

use std::collections::HashMap;
use std::sync::LazyLock;

use egui::{Color32, Image, Rect, Ui, Vec2, load::Bytes};

macro_rules! icones {
    ($($nome:literal),* $(,)?) => {
        const ICONES: &[(&str, &str)] =
            &[$(($nome, include_str!(concat!("../../../recursos/icones/", $nome, ".svg")))),*];
    };
}

icones![
    "archive",
    "arrow-down-to-line",
    "arrow-right-to-line",
    "boxes",
    "check",
    "chevron-down",
    "chevron-up",
    "circle-check",
    "circle-stop",
    "circle-x",
    "cloud-download",
    "copy",
    "copy-plus",
    "download",
    "eraser",
    "file-plus",
    "file-text",
    "flask-conical",
    "folder",
    "folder-open",
    "folder-search",
    "git-branch",
    "git-branch-plus",
    "git-commit-horizontal",
    "git-merge",
    "globe",
    "house",
    "info",
    "list-checks",
    "list-minus",
    "list-plus",
    "loader-circle",
    "log-out",
    "minus",
    "monitor",
    "moon",
    "package",
    "panel-left",
    "pencil",
    "play",
    "plus",
    "refresh-cw",
    "rotate-cw",
    "save",
    "scroll-text",
    "search",
    "server",
    "square",
    "sun",
    "trash-2",
    "triangle-alert",
    "undo-2",
    "upload",
    "wifi-off",
    "x",
];

/// Os desenhos em branco: a cor de verdade entra como tinta, que multiplica.
static BRANCOS: LazyLock<HashMap<&'static str, (String, Bytes)>> = LazyLock::new(|| {
    let branco = |svg: &str| Bytes::from(svg.replace("currentColor", "#ffffff").into_bytes());
    ICONES.iter().map(|(nome, svg)| (*nome, (format!("bytes://icones/{nome}.svg"), branco(svg)))).collect()
});

pub fn pintar(ui: &Ui, nome: &str, centro: egui::Pos2, tamanho: f32, cor: Color32) {
    let desenho = BRANCOS.get(nome);
    debug_assert!(desenho.is_some(), "ícone desconhecido: {nome}");
    let Some((uri, bytes)) = desenho else { return };
    let lado = Vec2::splat(tamanho);
    Image::from_bytes(uri.clone(), bytes.clone())
        .fit_to_exact_size(lado)
        .tint(cor)
        .paint_at(ui, Rect::from_center_size(centro, lado));
}

/// O ícone como parte do fluxo do layout.
pub fn mostrar(ui: &mut Ui, nome: &str, tamanho: f32, cor: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(tamanho), egui::Sense::hover());
    pintar(ui, nome, rect.center(), tamanho, cor);
}

#[cfg(test)]
mod testes {
    use ppgs_aplicacao::COMANDOS;

    use super::*;

    /// Um nome errado não desenha nada, e ninguém percebe.
    #[test]
    fn todo_icone_citado_existe() {
        for comando in COMANDOS {
            assert!(BRANCOS.contains_key(comando.icone), "{}: falta {}", comando.nome, comando.icone);
        }
    }
}
