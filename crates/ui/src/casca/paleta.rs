//! A paleta de comandos: tudo o que o gerenciador faz, pelo teclado.

use egui::{Align2, Area, Context, Frame, Id, Key, Margin, Modal, Modifiers, ScrollArea, Stroke, vec2};
use ppgs_aplicacao::{COMANDOS, Disponibilidade, EspecComando, IdComando};

use crate::app::{Cena, Intencao};
use crate::componentes::{Linha, busca, linha, suave};
use crate::tema::{RAIO_CARTAO, Tokens};

#[derive(Default)]
pub struct Paleta {
    texto: String,
    marcada: usize,
    aberta: bool,
}

/// Sem acento e em minúsculas: "instancia" acha "Instância".
pub fn simples(texto: &str) -> String {
    texto
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            outra => outra,
        })
        .collect()
}

/// Os comandos que têm todas as palavras digitadas, no rótulo ou no grupo.
fn procurar(texto: &str) -> Vec<&'static EspecComando> {
    let texto = simples(texto);
    let combina = |c: &&EspecComando| {
        let alvo = simples(&format!("{} {}", c.rotulo, c.grupo.rotulo()));
        c.id != IdComando::Paleta && texto.split_whitespace().all(|palavra| alvo.contains(palavra))
    };
    COMANDOS.iter().filter(combina).collect()
}

pub fn mostrar(ctx: &Context, cena: &mut Cena<'_>) {
    let Some(mut paleta) = cena.visao.paleta.take() else { return };
    let t = Tokens::de(ctx);
    let id = Id::unique("paleta");
    let area: Area = Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, 96.0));
    let moldura = Frame::popup(&ctx.global_style()).inner_margin(Margin::same(12)).corner_radius(RAIO_CARTAO);

    // Antes do campo de texto, que também usa as setas e o Enter.
    let apertou = |tecla| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, tecla));
    let (sobe, desce, confirma) = (apertou(Key::ArrowUp), apertou(Key::ArrowDown), apertou(Key::Enter));

    let janela = Modal::new(id).area(area).frame(moldura).backdrop_color(t.veu).show(ctx, |ui| {
        ui.set_width(560.0);
        let campo = busca(ui, &mut paleta.texto, "Buscar ações e comandos", 530.0);
        if !std::mem::replace(&mut paleta.aberta, true) {
            campo.request_focus();
        }
        if campo.changed() {
            paleta.marcada = 0;
        }
        ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top() + 2.0, Stroke::new(1.0, t.divisor));
        ui.add_space(8.0);

        let achados = procurar(&paleta.texto);
        if achados.is_empty() {
            suave(ui, "Nenhum comando com esse nome.");
            return None;
        }
        let ultimo = achados.len() - 1;
        paleta.marcada = match (sobe, desce) {
            (true, _) => paleta.marcada.checked_sub(1).unwrap_or(ultimo),
            (_, true) if paleta.marcada >= ultimo => 0,
            (_, true) => paleta.marcada + 1,
            _ => paleta.marcada.min(ultimo),
        };
        let mut escolhido = None;
        ScrollArea::vertical().max_height(380.0).min_scrolled_height(380.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, espec) in achados.iter().enumerate() {
                let motivo = cena.sessao.motivo_desabilitado(espec.id);
                let atalho = espec.atalho.map(|a| format!("   {}", a.rotulo())).unwrap_or_default();
                let em_breve = if espec.disponibilidade == Disponibilidade::Planejado { "   Em breve" } else { "" };
                let nota = format!("{}{atalho}{em_breve}", espec.grupo.rotulo());
                let marcada = i == paleta.marcada;
                let resposta = linha(
                    ui,
                    &Linha {
                        icone: espec.icone,
                        cor: t.icone,
                        texto: espec.rotulo,
                        nota: &nota,
                        marcada,
                        motivo: motivo.as_deref(),
                    },
                );
                if marcada && (sobe || desce) {
                    resposta.scroll_to_me(None);
                }
                // Um comando desabilitado também pode ser escolhido: aí o aviso conta o motivo.
                if resposta.clicked() || (marcada && confirma) {
                    escolhido = Some(espec.id);
                }
            }
        });
        escolhido
    });

    if let Some(id) = janela.inner {
        cena.pedir(Intencao::Comando(id));
    } else if !janela.should_close() {
        cena.visao.paleta = Some(paleta);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_busca_ignora_acento_caixa_e_ordem_das_palavras() {
        let primeiro = |texto| procurar(texto).first().map(|c| c.id);
        assert_eq!(primeiro("REINICIAR instancia"), Some(IdComando::ReiniciarInstancia));
        assert_eq!(primeiro("novo sand"), Some(IdComando::NovoSandbox));
        assert_eq!(primeiro("sandbox novo"), Some(IdComando::NovoSandbox));
        assert_eq!(primeiro("xyz"), None);
    }
}
