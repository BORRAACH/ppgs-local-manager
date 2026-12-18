//! Os tokens visuais e o estilo do egui. Toda cor da interface nasce aqui.
//!
//! Portado de `crates/ui-egui/src/theme.rs` do PdfCraft (MIT, ver
//! recursos/licencas/MIT-pdfcraft.txt), com as cores de estado que este
//! aplicativo acrescenta.

#![allow(clippy::disallowed_methods, reason = "é o único lugar onde cores são definidas")]

use egui::{Color32, CornerRadius, FontFamily, FontId, Rect, Response, Stroke, Vec2, Visuals};
use ppgs_aplicacao::catalogo::Matiz;
use ppgs_aplicacao::{Nivel, Tema, Tom};
use ppgs_dominio::Estado;

use crate::sintaxe::Tipo;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub escuro: bool,
    /// Barra de abas.
    pub titulo: Color32,
    /// Barra de modos e painéis.
    pub painel: Color32,
    /// A área de trabalho, atrás dos cartões.
    pub fundo: Color32,
    pub cartao: Color32,
    pub borda: Color32,
    pub divisor: Color32,
    pub texto: Color32,
    pub texto_suave: Color32,
    pub texto_fraco: Color32,
    pub icone: Color32,
    pub sobre: Color32,
    pub pressionado: Color32,
    pub selecionado: Color32,
    pub destaque: Color32,
    /// Texto sobre o `destaque`.
    pub no_destaque: Color32,
    pub destaque_texto: Color32,
    pub destaque_suave: Color32,
    pub campo: Color32,
    pub sucesso: Color32,
    pub alerta: Color32,
    pub erro: Color32,
    /// Fundo do botão que confirma algo sem volta.
    pub perigo: Color32,
    pub veu: Color32,
    /// Atrás do que a busca achou num texto.
    pub achado: Color32,
}

pub const RAIO: u8 = 6;
pub const RAIO_CARTAO: u8 = 10;

const fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

impl Tokens {
    pub const CLARO: Self = Self {
        escuro: false,
        titulo: rgb(0xE9E9EB),
        painel: rgb(0xFFFFFF),
        fundo: rgb(0xF1F1F3),
        cartao: rgb(0xFFFFFF),
        borda: rgb(0xDADADE),
        divisor: rgb(0xE8E8EB),
        texto: rgb(0x222226),
        texto_suave: rgb(0x5E5E66),
        texto_fraco: rgb(0x66666E),
        icone: rgb(0x44444B),
        sobre: rgb(0xF0F0F3),
        pressionado: rgb(0xE4E4E9),
        selecionado: rgb(0xE6EEFD),
        destaque: rgb(0x1B63E0),
        no_destaque: rgb(0xFFFFFF),
        destaque_texto: rgb(0x1755C4),
        destaque_suave: rgb(0xE3ECFD),
        campo: rgb(0xFFFFFF),
        sucesso: rgb(0x1A7340),
        alerta: rgb(0x8A5200),
        erro: rgb(0xBF2626),
        perigo: rgb(0xBF2626),
        veu: Color32::from_black_alpha(60),
        achado: rgb(0xFFEDB0),
    };

    pub const ESCURO: Self = Self {
        escuro: true,
        titulo: rgb(0x1B1B1E),
        painel: rgb(0x26262A),
        fundo: rgb(0x19191C),
        cartao: rgb(0x2E2E33),
        borda: rgb(0x3C3C43),
        divisor: rgb(0x333339),
        texto: rgb(0xECECEF),
        texto_suave: rgb(0xAEAEB6),
        texto_fraco: rgb(0x9C9CA3),
        icone: rgb(0xD4D4DA),
        sobre: rgb(0x34343A),
        pressionado: rgb(0x3E3E45),
        selecionado: rgb(0x233A63),
        destaque: rgb(0x2F6FE0),
        no_destaque: rgb(0xFFFFFF),
        destaque_texto: rgb(0x8CB6FA),
        destaque_suave: rgb(0x243657),
        campo: rgb(0x1E1E22),
        sucesso: rgb(0x62CE90),
        alerta: rgb(0xF0B45C),
        erro: rgb(0xFF9088),
        perigo: rgb(0xC93A3A),
        veu: Color32::from_black_alpha(130),
        achado: rgb(0x40361A),
    };

    /// Os tokens do tema aplicado.
    pub fn de(ctx: &egui::Context) -> Self {
        ctx.data(|d| d.get_temp(id_dos_tokens())).unwrap_or(Self::CLARO)
    }

    pub fn matiz(&self, matiz: Matiz) -> Color32 {
        match (matiz, self.escuro) {
            (Matiz::Verde, false) => rgb(0x2A8F54),
            (Matiz::Verde, true) => rgb(0x4DB97C),
            (Matiz::Azul, false) => rgb(0x3A6FE8),
            (Matiz::Azul, true) => rgb(0x6A9BFA),
            (Matiz::Laranja, false) => rgb(0xC06A10),
            (Matiz::Laranja, true) => rgb(0xEBA045),
            (Matiz::Roxo, false) => rgb(0x8E4EE6),
            (Matiz::Roxo, true) => rgb(0xB387F5),
        }
    }

    pub fn sintaxe(&self, tipo: Tipo) -> Color32 {
        match tipo {
            Tipo::Palavra if self.escuro => rgb(0xC7A5F8),
            Tipo::Palavra => rgb(0x7636CC),
            Tipo::Texto => self.sucesso,
            Tipo::Valor => self.alerta,
            Tipo::Comentario => self.texto_suave,
            Tipo::Nome => self.destaque_texto,
        }
    }

    pub fn estado(&self, estado: Estado) -> Color32 {
        match estado {
            Estado::Executando => self.sucesso,
            Estado::Criando | Estado::Parando => self.alerta,
            Estado::Parada => self.texto_suave,
            Estado::Falhou { .. } => self.erro,
        }
    }

    pub fn nivel(&self, nivel: Nivel) -> Color32 {
        match nivel {
            Nivel::Info => self.texto,
            Nivel::Aviso => self.alerta,
            Nivel::Erro => self.erro,
        }
    }

    pub fn tom(&self, tom: Tom) -> Color32 {
        match tom {
            Tom::Neutro => self.icone,
            Tom::Sucesso => self.sucesso,
            Tom::Erro => self.erro,
        }
    }
}

fn id_dos_tokens() -> egui::Id {
    egui::Id::unique("ppgs-tokens")
}

/// Quanto um controle está sob o ponteiro e pressionado, com transição suave. Ao
/// pressionar, o conteúdo desce um ponto, como uma tecla.
#[derive(Clone, Copy, Debug)]
pub struct Toque {
    sobre: f32,
    baixo: f32,
}

impl Toque {
    pub fn acompanhar(ui: &egui::Ui, resposta: &Response) -> Self {
        let pressionado = resposta.is_pointer_button_down_on();
        let suave = egui::emath::easing::quadratic_out;
        let anima = |nome: &str, ativo, tempo| {
            ui.ctx().animate_bool_with_time_and_easing(resposta.id.with(nome), ativo, tempo, suave)
        };
        Self {
            sobre: anima("sobre", resposta.hovered() || pressionado, 0.12),
            baixo: anima("baixo", pressionado, 0.06),
        }
    }

    pub fn misturar(self, repouso: Color32, sobre: Color32, pressionado: Color32) -> Color32 {
        repouso.lerp_to_gamma(sobre, self.sobre).lerp_to_gamma(pressionado, self.baixo)
    }

    pub fn deslocamento(self) -> Vec2 {
        Vec2::new(0.0, self.baixo)
    }

    /// O fundo suave de um controle; `selecionado` mantém o preenchimento de destaque.
    pub fn fundo(self, ui: &egui::Ui, rect: Rect, raio: u8, selecionado: bool) {
        let t = Tokens::de(ui.ctx());
        let cor = if selecionado {
            self.misturar(t.destaque_suave, t.destaque_suave.lerp_to_gamma(t.destaque, 0.16), t.selecionado)
        } else {
            self.misturar(Color32::TRANSPARENT, t.sobre, t.pressionado)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(raio), cor);
    }
}

/// O anel de foco do teclado.
pub fn foco(ui: &egui::Ui, resposta: &Response, raio: u8) {
    if resposta.has_focus() {
        let traco = Stroke::new(2.0, Tokens::de(ui.ctx()).destaque_texto);
        ui.painter().rect_stroke(resposta.rect, CornerRadius::same(raio), traco, egui::StrokeKind::Inside);
    }
}

pub fn normal(tamanho: f32) -> FontId {
    FontId::proportional(tamanho)
}
pub fn media(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Name("media".into()))
}
pub fn forte(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Name("forte".into()))
}
pub fn mono(tamanho: f32) -> FontId {
    FontId::monospace(tamanho)
}

/// Aplica o tema escolhido, se for outro. Chamar a cada quadro é barato.
pub fn aplicar(ctx: &egui::Context, tema: Tema) {
    let escuro = match tema {
        Tema::Claro => false,
        Tema::Escuro => true,
        Tema::Sistema => ctx.system_theme() == Some(egui::Theme::Dark),
    };
    let t = if escuro { Tokens::ESCURO } else { Tokens::CLARO };
    let atual: Option<Tokens> = ctx.data(|d| d.get_temp(id_dos_tokens()));
    if atual == Some(t) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id_dos_tokens(), t));

    let mut v = if escuro { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = t.painel;
    v.window_fill = t.cartao;
    v.window_stroke = Stroke::new(1.0, t.borda);
    v.extreme_bg_color = t.campo;
    v.faint_bg_color = t.sobre;
    v.selection.bg_fill = t.destaque_suave;
    v.selection.stroke = Stroke::new(1.0, t.destaque_texto);
    v.hyperlink_color = t.destaque_texto;
    v.override_text_color = Some(t.texto);
    v.window_corner_radius = CornerRadius::same(RAIO_CARTAO);
    v.menu_corner_radius = CornerRadius::same(8);
    let sombra = |y, blur, claro, escura| egui::Shadow {
        offset: [0, y],
        blur,
        spread: 0,
        color: Color32::from_black_alpha(if escuro { escura } else { claro }),
    };
    v.window_shadow = sombra(8, 28, 38, 110);
    v.popup_shadow = sombra(4, 16, 30, 90);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(RAIO);
        w.fg_stroke.color = t.texto;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, t.divisor);
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = t.campo;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.weak_bg_fill = t.sobre;
    v.widgets.hovered.bg_fill = t.sobre;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.active.weak_bg_fill = t.pressionado;
    v.widgets.active.bg_fill = t.pressionado;
    v.widgets.open.weak_bg_fill = t.sobre;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);

    ctx.all_styles_mut(|s| {
        s.visuals = v.clone();
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.scroll.floating = true;
        s.spacing.scroll.floating_width = 3.0;
        s.spacing.scroll.foreground_color = true;
        s.text_styles.insert(egui::TextStyle::Body, normal(13.0));
        s.text_styles.insert(egui::TextStyle::Button, normal(13.0));
        s.text_styles.insert(egui::TextStyle::Small, normal(11.0));
        s.text_styles.insert(egui::TextStyle::Heading, forte(17.0));
        s.text_styles.insert(egui::TextStyle::Monospace, mono(12.0));
        s.interaction.tooltip_delay = 0.35;
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Razão de contraste do WCAG 2 entre duas cores opacas.
    fn contraste(a: Color32, b: Color32) -> f32 {
        let luz = |c: Color32| {
            let linear = |v: u8| {
                let s = f32::from(v) / 255.0;
                if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
        };
        let (x, y) = (luz(a) + 0.05, luz(b) + 0.05);
        x.max(y) / x.min(y)
    }

    #[test]
    fn todo_texto_e_legivel_sobre_as_superficies_em_que_aparece() {
        for t in [Tokens::CLARO, Tokens::ESCURO] {
            let textos = [t.texto, t.texto_suave, t.texto_fraco, t.destaque_texto, t.sucesso, t.alerta, t.erro];
            for (i, texto) in textos.into_iter().enumerate() {
                for fundo in [t.painel, t.fundo, t.cartao, t.campo] {
                    let c = contraste(texto, fundo);
                    assert!(c >= 4.5, "texto {i} com {c:.2}:1 (escuro: {})", t.escuro);
                }
            }
            assert!(contraste(t.no_destaque, t.destaque) >= 4.5, "botão principal (escuro: {})", t.escuro);
            assert!(contraste(t.no_destaque, t.perigo) >= 4.5, "botão de perigo (escuro: {})", t.escuro);
            assert!(contraste(t.texto, t.titulo) >= 4.5 && contraste(t.texto, t.destaque_suave) >= 4.5);
        }
    }

    #[test]
    fn o_codigo_e_legivel_tambem_selecionado_na_linha_do_cursor_e_nos_achados() {
        for t in [Tokens::CLARO, Tokens::ESCURO] {
            for tipo in [Tipo::Palavra, Tipo::Texto, Tipo::Valor, Tipo::Comentario, Tipo::Nome] {
                for fundo in [t.campo, t.sobre, t.destaque_suave, t.achado] {
                    let c = contraste(t.sintaxe(tipo), fundo);
                    assert!(c >= 4.5, "{tipo:?} com {c:.2}:1 sobre {fundo:?}");
                }
            }
        }
    }

    #[test]
    fn todo_icone_se_distingue_do_painel() {
        for t in [Tokens::CLARO, Tokens::ESCURO] {
            for cor in [Matiz::Verde, Matiz::Azul, Matiz::Laranja, Matiz::Roxo].map(|m| t.matiz(m)) {
                assert!(contraste(cor, t.painel) >= 3.0);
            }
        }
    }
}
