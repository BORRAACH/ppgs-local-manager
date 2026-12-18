//! Inter para a interface e JetBrains Mono para logs, embutidas no executável.

use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

macro_rules! fonte {
    ($arquivo:literal) => {
        FontData::from_static(include_bytes!(concat!("../../../recursos/fontes/", $arquivo)))
    };
}

pub fn instalar(ctx: &egui::Context) {
    let mut fontes = FontDefinitions::default();
    for (nome, dados) in [
        ("Inter", fonte!("Inter-Regular.ttf")),
        ("Inter-Medium", fonte!("Inter-Medium.ttf")),
        ("Inter-SemiBold", fonte!("Inter-SemiBold.ttf")),
        ("JetBrainsMono", fonte!("JetBrainsMono-Regular.ttf")),
    ] {
        fontes.font_data.insert(nome.to_owned(), Arc::new(dados));
    }
    fontes.families.entry(FontFamily::Proportional).or_default().insert(0, "Inter".to_owned());
    let mono = fontes.families.entry(FontFamily::Monospace).or_default();
    mono.insert(0, "JetBrainsMono".to_owned());
    mono.insert(1, "Inter".to_owned());
    // Os pesos caem nas mesmas fontes de reserva do texto normal.
    let reserva = fontes.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (familia, principal) in [("media", "Inter-Medium"), ("forte", "Inter-SemiBold")] {
        let pilha = std::iter::once(principal.to_owned()).chain(reserva.iter().cloned()).collect();
        fontes.families.insert(FontFamily::Name(familia.into()), pilha);
    }
    ctx.set_fonts(fontes);
}
