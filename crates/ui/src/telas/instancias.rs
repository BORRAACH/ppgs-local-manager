//! As instâncias do sandbox aberto, um cartão para cada.

use egui::{Align, Layout, RichText, Role, Sense, Ui, UiBuilder, WidgetInfo, vec2};
use ppgs_aplicacao::IdComando;
use ppgs_dominio::{Cenario, Estado, Instancia, Sandbox};

use super::{colunas, inicio::contagem};
use crate::app::{Cena, Intencao};
use crate::componentes::{Estilo, cartao, estado, selo, suave, texto_do_estado, titulo};
use crate::icones;
use crate::tema::{RAIO_CARTAO, Tokens, foco, forte};

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    let Some(sandbox) = cena.sessao.ativo() else { return };
    ui.horizontal(|ui| {
        titulo(ui, sandbox.id.como_str(), 22.0);
        let t = Tokens::de(ui.ctx());
        let cor = if sandbox.rede == ppgs_dominio::Rede::Isolada { t.texto_suave } else { t.alerta };
        selo(ui, &format!("Rede: {}", sandbox.rede.rotulo().to_lowercase()), cor);
    });
    let projeto = match &sandbox.projeto {
        _ if Cenario::e_palco(&sandbox.id) => "De um cenário de teste",
        Some(id) => cena.sessao.projeto(id).map_or(id.como_str(), |p| p.nome.as_str()),
        None => "De um ambiente",
    };
    suave(ui, &format!("{projeto} · {}", contagem(sandbox)));
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        cena.botao(ui, IdComando::AdicionarInstancia, Estilo::Principal);
        cena.botao(ui, IdComando::IniciarTodas, Estilo::Contorno);
        cena.botao(ui, IdComando::PararTodas, Estilo::Contorno);
    });
    ui.add_space(14.0);
    if sandbox.instancias.is_empty() {
        suave(ui, "Este sandbox não tem instâncias. Adicione uma ou remova o sandbox.");
    }
    ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
    let (n, largura) = colunas(ui, 250.0);
    for fila in sandbox.instancias.chunks(n) {
        ui.horizontal_top(|ui| fila.iter().for_each(|instancia| um_cartao(ui, cena, sandbox, instancia, largura)));
    }
}

fn um_cartao(ui: &mut Ui, cena: &mut Cena<'_>, sandbox: &Sandbox, instancia: &Instancia, largura: f32) {
    let alvo = sandbox.referencia(&instancia.nome);
    let marcada = cena.sessao.selecionada().is_some_and(|(a, _)| *a == alvo);
    let area = UiBuilder::new().id_salt(&alvo).sense(Sense::click()).layout(Layout::top_down(Align::Min));
    let resposta = ui
        .scope_builder(area, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
            ui.style_mut().interaction.selectable_labels = false;
            cartao(ui, marcada, |ui| {
                ui.set_width(largura - 34.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    icones::mostrar(ui, "monitor", 20.0, Tokens::de(ui.ctx()).icone);
                    ui.label(RichText::new(instancia.nome.como_str()).font(forte(14.0)));
                });
                estado(ui, instancia.estado);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let ligar = match instancia.estado {
                        Estado::Parada | Estado::Falhou { .. } => IdComando::IniciarInstancia,
                        _ => IdComando::PararInstancia,
                    };
                    for id in [ligar, IdComando::ReiniciarInstancia, IdComando::VerLogs, IdComando::AbrirPastaDeDados] {
                        cena.icone_em(ui, &alvo, id);
                    }
                });
            });
        })
        .response;
    foco(ui, &resposta, RAIO_CARTAO);
    let nome = format!("{}: {}", instancia.nome, texto_do_estado(instancia.estado));
    resposta.widget_info(|| WidgetInfo::selected(Role::Button, true, marcada, &nome));
    if resposta.double_clicked() {
        cena.pedir(Intencao::ComandoEm(alvo, IdComando::VerLogs));
    } else if resposta.clicked() {
        cena.pedir(Intencao::Selecionar(alvo));
    }
}
