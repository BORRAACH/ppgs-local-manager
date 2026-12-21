//! O painel direito: como a instância selecionada foi montada, ou como o projeto roda.

use egui::{RichText, ScrollArea, Ui};
use ppgs_aplicacao::IdComando;
use ppgs_dominio::{Projeto, Rede};

use super::acoes::cabecalho;
use crate::app::Cena;
use crate::componentes::{caminho, estado, legenda, suave};
use crate::tema::media;

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    cabecalho(ui, cena, "Detalhes", IdComando::AlternarDetalhes);
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        if let Some(projeto) = cena.sessao.projeto_ativo() {
            do_projeto(ui, projeto);
            return;
        }
        let Some(sandbox) = cena.sessao.ativo() else { return };
        let Some((alvo, instancia)) = cena.sessao.selecionada() else {
            suave(ui, "Selecione uma instância para ver como ela foi montada.");
            return;
        };
        ui.label(RichText::new(instancia.nome.como_str()).font(media(14.0)));
        estado(ui, instancia.estado);

        secao(ui, "Rede");
        ui.label(sandbox.rede.rotulo());
        suave(
            ui,
            match sandbox.rede {
                Rede::Isolada => "Alcança só as outras instâncias deste sandbox.",
                Rede::ComInternet => "Alcança a internet e a sua rede local de verdade.",
            },
        );

        if let Some(pasta) = cena.motor.pasta_de_dados(alvo) {
            secao(ui, "Dados");
            caminho(ui, &pasta.display().to_string());
        }

        let Some(projeto) = cena.sessao.projeto(&instancia.projeto) else {
            secao(ui, "Projeto");
            suave(ui, &format!("{} não está mais cadastrado.", instancia.projeto));
            return;
        };
        let execucao = &projeto.execucao;
        secao(ui, "Código (somente leitura)");
        caminho(ui, &projeto.raiz.display().to_string());
        secao(ui, "Comando");
        caminho(ui, &execucao.comando.join(" "));
        secao(ui, "Limites");
        ui.label(format!("{} MB de memória · {} CPU", projeto.limites.memoria_mb, projeto.limites.cpus));
        if !execucao.ocultar.is_empty() {
            secao(ui, "Escondido da instância");
            for oculto in &execucao.ocultar {
                caminho(ui, &oculto.display().to_string());
            }
        }
        if !execucao.ambiente.is_empty() {
            secao(ui, "Variáveis");
            for (nome, valor) in &execucao.ambiente {
                caminho(ui, &format!("{nome}={valor}"));
            }
        }
    });
}

fn secao(ui: &mut Ui, texto: &str) {
    ui.add_space(12.0);
    legenda(ui, texto);
}

fn do_projeto(ui: &mut Ui, projeto: &Projeto) {
    ui.label(RichText::new(&projeto.nome).font(media(14.0)));
    secao(ui, "Pasta");
    caminho(ui, &projeto.raiz.display().to_string());
    if let Some(local) = &projeto.local {
        suave(ui, "Roda aqui mesmo, com os dados de verdade desta pasta.");
        secao(ui, "Comando");
        caminho(ui, &local.comando.join(" "));
        if let Some(endereco) = local.endereco() {
            secao(ui, "Endereço");
            caminho(ui, &endereco);
        }
        if !local.ambiente.is_empty() {
            secao(ui, "Variáveis");
            for (nome, valor) in &local.ambiente {
                caminho(ui, &format!("{nome}={valor}"));
            }
        }
        secao(ui, "Reinicia quando muda");
        caminho(ui, &local.observar.extensoes.join(", "));
        if !local.observar.ignorar.is_empty() {
            secao(ui, "Menos em");
            for ignorado in &local.observar.ignorar {
                caminho(ui, &ignorado.display().to_string());
            }
        }
    }
    if let Some(antes) = &projeto.antes_do_commit {
        secao(ui, "Antes do commit");
        caminho(ui, &antes.comando.join(" "));
    }
}
