//! O conteúdo do centro da janela.

mod execucao;
mod git;
mod inicio;
mod instancias;
mod logs;

pub use git::VisaoDoGit;
pub use logs::VisaoDoLog;

use egui::{Margin, ScrollArea, Ui};

use crate::app::{Cena, Modo, ModoDoProjeto};
use crate::componentes::vazio;

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    if cena.sessao.projeto_ativo().is_some() {
        match cena.visao.modo_do_projeto {
            ModoDoProjeto::Execucao => execucao::mostrar(ui, cena),
            ModoDoProjeto::Git => git::mostrar(ui, cena),
        }
        return;
    }
    if cena.sessao.ativo().is_none() {
        rolavel(ui, "inicio", |ui| inicio::mostrar(ui, cena));
        return;
    }
    match cena.visao.modo {
        Modo::Instancias => rolavel(ui, "instancias", |ui| instancias::mostrar(ui, cena)),
        Modo::Logs => logs::mostrar(ui, cena),
        Modo::Testes => vazio(
            ui,
            "flask-conical",
            "Testes: em breve",
            "Aqui vão ficar os cenários: subir instâncias, rodar passos e conferir o resultado. \
             O formato já está descrito em docs/cenarios.md.",
        ),
    }
}

fn rolavel(ui: &mut Ui, nome: &str, conteudo: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical()
        .id_salt(nome)
        .auto_shrink(false)
        .content_margin(Margin::symmetric(32, 26))
        .show(ui, conteudo);
}

/// Quantas colunas de pelo menos `minimo` cabem, e a largura de cada uma.
fn colunas(ui: &Ui, minimo: f32) -> (usize, f32) {
    let (total, vao) = (ui.available_width(), ui.spacing().item_spacing.x);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "é um número pequeno e positivo")]
    let n = (((total + vao) / (minimo + vao)).floor().max(1.0)) as usize;
    (n, (total + vao) / n as f32 - vao)
}

/// Uma data local, curta; vazia se não fizer sentido.
fn data(segundos: i64) -> String {
    let data = chrono::DateTime::from_timestamp(segundos, 0);
    data.map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string()).unwrap_or_default()
}
