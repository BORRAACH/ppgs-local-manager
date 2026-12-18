//! Os avisos e os trabalhos em andamento, no canto de baixo.

use egui::accesskit::Live;
use egui::{Align2, Area, Context, Frame, Id, Layout, Margin, Order, RichText, Ui, vec2};
use ppgs_aplicacao::{Aviso, Tarefa, Tom};

use crate::app::Cena;
use crate::componentes::botao_de_icone;
use crate::icones;
use crate::tema::{RAIO_CARTAO, Tokens, media, normal};

/// Segundos que um aviso comum fica na tela. Um erro fica até ser dispensado.
const DURACAO: f64 = 6.0;
const MAXIMO: usize = 5;

struct NaTela {
    id: u64,
    aviso: Aviso,
    /// Quando some, no relógio do egui.
    ate: Option<f64>,
}

#[derive(Default)]
pub struct Avisos {
    lista: Vec<NaTela>,
    proximo: u64,
}

impl Avisos {
    pub fn receber(&mut self, ctx: &Context, novos: Vec<Aviso>) {
        let agora = ctx.input(|i| i.time);
        self.lista.retain(|a| a.ate.is_none_or(|ate| agora < ate));
        for aviso in novos {
            self.lista.retain(|a| a.aviso != aviso);
            self.proximo += 1;
            let ate = (aviso.tom != Tom::Erro).then_some(agora + DURACAO);
            self.lista.push(NaTela { id: self.proximo, aviso, ate });
        }
        let sobra = self.lista.len().saturating_sub(MAXIMO);
        self.lista.drain(..sobra);
    }
}

pub fn mostrar(ctx: &Context, cena: &mut Cena<'_>) {
    let avisos = &mut cena.visao.avisos.lista;
    if avisos.is_empty() && cena.sessao.tarefas().next().is_none() {
        return;
    }
    Area::new(Id::unique("avisos")).order(Order::Foreground).anchor(Align2::RIGHT_BOTTOM, vec2(-18.0, -18.0)).show(
        ctx,
        |ui| {
            ui.set_width(360.0);
            for tarefa in cena.sessao.tarefas() {
                moldura(ui, |ui| em_andamento(ui, tarefa));
            }
            avisos.retain(|a| moldura(ui, |ui| !aviso(ui, a)));
        },
    );
}

fn moldura<R>(ui: &mut Ui, conteudo: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::popup(ui.style()).inner_margin(Margin::symmetric(14, 8)).corner_radius(RAIO_CARTAO).show(ui, conteudo).inner
}

fn em_andamento(ui: &mut Ui, tarefa: &Tarefa) {
    let t = Tokens::de(ui.ctx());
    ui.horizontal(|ui| {
        ui.set_min_height(30.0);
        ui.add(egui::Spinner::new().size(16.0).color(t.destaque_texto));
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            let titulo = ui.add(egui::Label::new(RichText::new(&tarefa.titulo).font(media(13.0))).wrap());
            ui.ctx().accesskit_node_builder(titulo.id, |no| no.set_live(Live::Polite));
            if !tarefa.mensagem.is_empty() {
                let texto = RichText::new(&tarefa.mensagem).font(normal(11.5)).color(t.texto_suave);
                ui.add(egui::Label::new(texto).truncate());
            }
        });
    });
}

/// Desenha um aviso; devolve se foi dispensado.
fn aviso(ui: &mut Ui, na_tela: &NaTela) -> bool {
    let Aviso { tom, texto } = &na_tela.aviso;
    let icone = match tom {
        Tom::Neutro => "info",
        Tom::Sucesso => "circle-check",
        Tom::Erro => "circle-x",
    };
    ui.push_id(na_tela.id, |ui| {
        ui.horizontal(|ui| {
            ui.set_min_height(30.0);
            icones::mostrar(ui, icone, 17.0, Tokens::de(ui.ctx()).tom(*tom));
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let fechar = botao_de_icone(ui, "x", "Dispensar o aviso", "Dispensar", false, None).clicked();
                ui.with_layout(Layout::top_down(egui::Align::Min), |ui| {
                    let rotulo = ui.add(egui::Label::new(texto).wrap().selectable(true));
                    let urgencia = if *tom == Tom::Erro { Live::Assertive } else { Live::Polite };
                    ui.ctx().accesskit_node_builder(rotulo.id, |no| no.set_live(urgencia));
                });
                fechar
            })
            .inner
        })
        .inner
    })
    .inner
}
