//! O painel esquerdo: as ações, desenhadas a partir do catálogo.

use egui::{Align, Layout, ScrollArea, Ui};
use ppgs_aplicacao::catalogo::{Alvo, CATALOGO};
use ppgs_aplicacao::{Disponibilidade, IdComando};

use crate::app::{Cena, Intencao};
use crate::componentes::{self, Linha, legenda, linha, titulo};
use crate::tema::Tokens;

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    cabecalho(ui, cena, "Ações", IdComando::AlternarAcoes);
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        // Sem nada aberto, valem as do sandbox: é por elas que se começa um.
        let fora = if cena.sessao.projeto_ativo().is_some() { Alvo::Sandbox } else { Alvo::Projeto };
        for grupo in CATALOGO.iter().filter(|g| g.alvo != fora) {
            ui.add_space(10.0);
            legenda(ui, grupo.titulo);
            ui.add_space(2.0);
            let cor = Tokens::de(ui.ctx()).matiz(grupo.matiz);
            for id in grupo.comandos {
                let espec = id.espec();
                let motivo = cena.sessao.motivo_desabilitado(*id);
                let atalho = espec.atalho.map(|a| a.rotulo()).unwrap_or_default();
                let nota = match espec.disponibilidade {
                    Disponibilidade::Planejado => "Em breve",
                    Disponibilidade::Pronto if *id == IdComando::AlternarReinicio => reinicio(cena),
                    Disponibilidade::Pronto => &atalho,
                };
                let dados = Linha {
                    icone: espec.icone,
                    cor,
                    texto: espec.rotulo,
                    nota,
                    marcada: false,
                    motivo: motivo.as_deref(),
                };
                if linha(ui, &dados).clicked() {
                    cena.pedir(Intencao::Comando(*id));
                }
            }
        }
    });
}

/// Se o projeto aberto reinicia sozinho: o rótulo do comando não diz.
fn reinicio(cena: &Cena<'_>) -> &'static str {
    let projeto = cena.sessao.projeto_ativo();
    let ligado = projeto.is_some_and(|p| cena.sessao.preferencias_do_projeto(&p.id).reinicio_automatico);
    if ligado { "Ligado" } else { "Desligado" }
}

/// O título de um painel lateral e o botão que o recolhe.
pub fn cabecalho(ui: &mut Ui, cena: &mut Cena<'_>, texto: &str, alternar: IdComando) {
    ui.horizontal(|ui| {
        ui.set_height(30.0);
        titulo(ui, texto, 15.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let dica = componentes::dica(alternar.espec());
            let nome = format!("Ocultar o painel {texto}");
            if componentes::botao_de_icone(ui, "x", &nome, &dica, false, None).clicked() {
                cena.pedir(Intencao::Comando(alternar));
            }
        });
    });
}
