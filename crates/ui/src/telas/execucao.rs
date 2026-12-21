//! Um projeto rodando na máquina: ligar e desligar, onde abrir, reiniciar sozinho e
//! o log.

use egui::{Frame, Margin, Ui};
use ppgs_aplicacao::{FonteDeLog, IdComando, RegistroLocal};
use ppgs_dominio::{Estado, Identificador, OndeAbrir};

use super::{data, logs};
use crate::app::{Cena, Intencao};
use crate::componentes::{Estilo, alerta, caixa, escolha_com_motivo, estado_do_projeto, legenda, suave, titulo, vazio};
use crate::tema::Tokens;

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    let sessao = cena.sessao;
    let Some(projeto) = sessao.projeto_ativo() else { return };
    let Some(como) = &projeto.local else {
        vazio(
            ui,
            "monitor",
            "Este projeto só roda em sandbox",
            "Para rodá-lo na máquina, inclua uma seção [local] no projeto.toml; o README explica o formato.",
        );
        return;
    };
    let local = sessao.local(&projeto.id);
    let atual = local.map_or(Estado::Parada, |l| l.estado);
    Frame::new().fill(Tokens::de(ui.ctx()).painel).inner_margin(Margin::symmetric(24, 16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            titulo(ui, &projeto.nome, 22.0);
            ui.add_space(6.0);
            estado_do_projeto(ui, atual);
        });
        suave(ui, &situacao(local.map(|l| &l.registro), atual));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let parado = matches!(atual, Estado::Parada | Estado::Falhou { .. });
            if parado {
                cena.botao(ui, IdComando::IniciarLocal, Estilo::Principal);
            } else {
                cena.botao(ui, IdComando::PararLocal, Estilo::Principal);
                cena.botao(ui, IdComando::ReiniciarLocal, Estilo::Contorno);
            }
            if como.porta.is_some() {
                cena.botao(ui, IdComando::AbrirNoNavegador, Estilo::Contorno);
            }
        });
        ui.add_space(10.0);
        preferencias(ui, cena);
        if let Some(motivo) = local.and_then(|l| l.suspenso.as_ref()) {
            ui.add_space(4.0);
            alerta(ui, &format!("Reinício automático suspenso: {motivo}. Reinicie para retomar."));
        }
    });
    let fonte = FonteDeLog::Local(projeto.id.clone());
    logs::corpo(ui, cena, &fonte, "As mensagens do programa aparecem aqui quando ele roda.");
}

/// Onde a janela está (ou foi vista por último) e desde quando roda.
fn situacao(registro: Option<&RegistroLocal>, atual: Estado) -> String {
    let rodando = atual == Estado::Executando;
    let area = registro.and_then(|r| r.area.as_ref()).map(|area| {
        let monitor = if area.monitor.is_empty() { String::new() } else { format!(" ({})", area.monitor) };
        let onde = if rodando { "No" } else { "Visto por último no" };
        format!("{onde} {area}{monitor}")
    });
    let inicio = registro.and_then(|r| r.iniciado_em).and_then(|s| i64::try_from(s).ok()).map(data);
    let desde = inicio.map(|d| if rodando { format!("desde {d}") } else { format!("iniciado em {d}") });
    let partes: Vec<_> = area.into_iter().chain(desde).collect();
    if partes.is_empty() { "Ainda não rodou por aqui.".into() } else { partes.join(" · ") }
}

fn preferencias(ui: &mut Ui, cena: &mut Cena<'_>) {
    let Some(projeto) = cena.sessao.projeto_ativo() else { return };
    let escolhidas = cena.sessao.preferencias_do_projeto(&projeto.id);
    // O que se abre no navegador não tem janela própria para levar a um workspace.
    if projeto.local.as_ref().is_some_and(|l| l.porta.is_none()) {
        onde_abrir(ui, cena, &projeto.id, escolhidas.ao_iniciar);
    }
    if caixa(ui, escolhidas.reinicio_automatico, "Reiniciar quando um arquivo do projeto mudar", None).clicked() {
        cena.pedir(Intencao::Comando(IdComando::AlternarReinicio));
    }
}

fn onde_abrir(ui: &mut Ui, cena: &mut Cena<'_>, projeto: &Identificador, escolhida: OndeAbrir) {
    legenda(ui, "Ao iniciar, abrir no");
    let opcoes = [
        (OndeAbrir::Perguntar, "Perguntar"),
        (OndeAbrir::Anterior, "Workspace anterior"),
        (OndeAbrir::Atual, "Workspace atual"),
    ];
    let sem_janelas = (!cena.sessao.com_janelas()).then_some("Só funciona dentro do Hyprland, com o hyprctl");
    let mut onde = escolhida;
    escolha_com_motivo(ui, &mut onde, &opcoes, sem_janelas);
    if onde != escolhida {
        cena.pedir(Intencao::PreferirArea(projeto.clone(), onde));
    }
}
