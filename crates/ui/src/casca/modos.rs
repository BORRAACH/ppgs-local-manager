//! A segunda barra: os modos do sandbox, do projeto ou do ambiente aberto, a busca e os detalhes.

use egui::{Align, Layout, Role, Sense, Stroke, Ui, WidgetInfo, vec2};
use ppgs_aplicacao::IdComando;

use super::com_detalhes;
use super::titulo::caixa_de_busca;
use crate::app::{Cena, Intencao, Modo, ModoDoAmbiente, ModoDoProjeto};
use crate::componentes::{Estilo, botao, dica};
use crate::tema::{Tokens, Toque, foco, forte, media};

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    ui.horizontal_centered(|ui| {
        let espec = IdComando::AlternarAcoes.espec();
        if botao(ui, Some(espec.icone), "Ações", Estilo::Plano, None).on_hover_text(dica(espec)).clicked() {
            cena.pedir(Intencao::Comando(espec.id));
        }
        if cena.sessao.ativo().is_some() {
            ui.separator();
            for (modo, texto) in [(Modo::Instancias, "Instâncias"), (Modo::Logs, "Logs"), (Modo::Testes, "Testes")] {
                if aba(ui, texto, cena.visao.modo == modo) {
                    cena.visao.modo = modo;
                }
            }
        } else if cena.sessao.projeto_ativo().is_some() {
            ui.separator();
            // Pelo comando: ver o Git ou o editor também os relê.
            for (modo, texto, id) in [
                (ModoDoProjeto::Execucao, "Execução", IdComando::VerExecucao),
                (ModoDoProjeto::Git, "Git", IdComando::VerGit),
                (ModoDoProjeto::Editor, "Editor", IdComando::VerEditor),
            ] {
                if aba(ui, texto, cena.visao.modo_do_projeto == modo) {
                    cena.pedir(Intencao::Comando(id));
                }
            }
        } else if cena.sessao.ambiente_ativo().is_some() {
            ui.separator();
            for (modo, texto, id) in [
                (ModoDoAmbiente::Trafego, "Tráfego", IdComando::VerTrafego),
                (ModoDoAmbiente::Logs, "Logs", IdComando::VerLogs),
                (ModoDoAmbiente::Testes, "Testes", IdComando::VerTestes),
            ] {
                if aba(ui, texto, cena.visao.modo_do_ambiente == modo) {
                    cena.pedir(Intencao::Comando(id));
                }
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if com_detalhes(cena) {
                cena.icone(ui, IdComando::AlternarDetalhes, cena.visao.detalhes);
            }
            caixa_de_busca(ui, cena);
        });
    });
}

fn aba(ui: &mut Ui, texto: &str, ativa: bool) -> bool {
    let t = Tokens::de(ui.ctx());
    let (fonte, cor) = if ativa { (forte(13.5), t.texto) } else { (media(13.5), t.texto_suave) };
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), fonte, cor);
    let (rect, resposta) = ui.allocate_exact_size(vec2(galeria.size().x + 20.0, 50.0), Sense::click());
    Toque::acompanhar(ui, &resposta).fundo(ui, rect.shrink2(vec2(0.0, 10.0)), 6, false);
    ui.painter().galley(rect.center() - galeria.size() / 2.0, galeria, cor);
    if ativa {
        ui.painter().hline(rect.shrink2(vec2(10.0, 0.0)).x_range(), rect.bottom() - 1.0, Stroke::new(2.0, t.texto));
    }
    foco(ui, &resposta, 6);
    resposta.widget_info(|| WidgetInfo::selected(Role::Tab, true, ativa, texto));
    resposta.clicked()
}
