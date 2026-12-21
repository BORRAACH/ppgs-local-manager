//! O que fica em volta da tela: abas, modos, painéis, paleta, diálogos e avisos.

mod acoes;
mod avisos;
mod detalhes;
mod dialogos;
mod modos;
mod paleta;
mod titulo;

pub use avisos::Avisos;
pub use paleta::{Paleta, simples};

use egui::{CentralPanel, Frame, Margin, Panel, Ui};

use crate::app::{Cena, ModoDoProjeto};
use crate::tema::Tokens;

/// O Git e o editor usam a largura toda: a lista e o arquivo ficam lado a lado.
fn com_detalhes(cena: &Cena<'_>) -> bool {
    let em_execucao = cena.visao.modo_do_projeto == ModoDoProjeto::Execucao;
    cena.sessao.ativo().is_some() || (em_execucao && cena.sessao.projeto_ativo().is_some())
}

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>, tela: impl FnOnce(&mut Ui, &mut Cena<'_>)) {
    let t = Tokens::de(ui.ctx());
    let barra = |cor, y| Frame::new().fill(cor).inner_margin(Margin::symmetric(8, y));
    Panel::top("titulo")
        .exact_size(42.0)
        .show_separator_line(false)
        .frame(barra(t.titulo, 0))
        .show(ui, |ui| titulo::mostrar(ui, cena));
    Panel::top("modos").exact_size(50.0).frame(barra(t.painel, 0)).show(ui, |ui| modos::mostrar(ui, cena));

    let lateral = Frame::new().fill(t.painel).inner_margin(Margin::symmetric(12, 12));
    let mut acoes = cena.visao.acoes;
    Panel::left("acoes").default_size(266.0).size_range(210.0..=340.0).frame(lateral).show_collapsible(
        ui,
        &mut acoes,
        |ui| acoes::mostrar(ui, cena),
    );
    cena.visao.acoes = acoes;

    if com_detalhes(cena) {
        let mut detalhes = cena.visao.detalhes;
        Panel::right("detalhes").default_size(290.0).size_range(230.0..=420.0).frame(lateral).show_collapsible(
            ui,
            &mut detalhes,
            |ui| detalhes::mostrar(ui, cena),
        );
        cena.visao.detalhes = detalhes;
    }

    CentralPanel::default().frame(Frame::new().fill(t.fundo)).show(ui, |ui| tela(ui, cena));

    avisos::mostrar(ui.ctx(), cena);
    paleta::mostrar(ui.ctx(), cena);
    dialogos::mostrar(ui.ctx(), cena);
}
