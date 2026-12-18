//! Branches, histórico e alterações guardadas.

use egui::{Align, Layout, RichText, Ui};
use ppgs_aplicacao::IdComando;
use ppgs_dominio::{Branch, Commit, Guardado, OperacaoGit, Repositorio};

use crate::app::{Cena, Intencao};
use crate::componentes::{Estilo, botao_de_icone, cartao, legenda, selo, suave, titulo};
use crate::icones;
use crate::telas::data;
use crate::tema::{Tokens, media, mono, normal};

/// Um item da lista: o que ele é à esquerda, os botões à direita.
fn item(ui: &mut Ui, cena: &mut Cena<'_>, botoes: &[Botao], conteudo: impl FnOnce(&mut Ui)) {
    cartao(ui, false, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for botao in botoes.iter().rev() {
                    let motivo = cena.sessao.motivo_de(&botao.operacao);
                    let nome = format!("{}: {}", botao.nome, botao.de_quem);
                    if botao_de_icone(ui, botao.icone, &nome, botao.nome, false, motivo.as_deref()).clicked() {
                        cena.pedir(Intencao::Git(botao.operacao.clone()));
                    }
                }
                ui.with_layout(Layout::top_down(Align::Min), conteudo);
            });
        });
    });
    ui.add_space(2.0);
}

struct Botao {
    icone: &'static str,
    nome: &'static str,
    de_quem: String,
    operacao: OperacaoGit,
}

pub fn branches(ui: &mut Ui, cena: &mut Cena<'_>, repositorio: &Repositorio) {
    ui.horizontal(|ui| {
        titulo(ui, "Branches", 18.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            cena.botao(ui, IdComando::NovaBranch, Estilo::Principal);
        });
    });
    for (nome, remota) in [("Nesta máquina", false), ("Só no remoto", true)] {
        let mut destas = repositorio.branches.iter().filter(|b| b.remota == remota).peekable();
        if destas.peek().is_none() {
            continue;
        }
        ui.add_space(10.0);
        legenda(ui, nome);
        for branch in destas {
            ui.push_id(&branch.nome, |ui| uma_branch(ui, cena, branch));
        }
    }
}

fn uma_branch(ui: &mut Ui, cena: &mut Cena<'_>, branch: &Branch) {
    let Branch { nome, remota, atual, upstream, mesclada, assunto } = branch;
    let botao = |icone, rotulo, operacao| Botao { icone, nome: rotulo, de_quem: nome.clone(), operacao };
    let mut botoes = Vec::new();
    if !atual {
        botoes.push(botao(
            "git-branch",
            "Trocar para esta branch",
            OperacaoGit::TrocarBranch { nome: nome.clone(), remota: *remota },
        ));
        botoes.push(botao("git-merge", "Mesclar na branch atual", OperacaoGit::Mesclar(nome.clone())));
        if !remota {
            // Forçar é o que faz pedir confirmação: há commits que só existem nela.
            let apagar = OperacaoGit::ApagarBranch { nome: nome.clone(), forcar: !mesclada };
            botoes.push(botao("trash-2", "Apagar a branch", apagar));
        }
    }
    item(ui, cena, &botoes, |ui| {
        let t = Tokens::de(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(nome).font(media(13.5)));
            if *atual {
                selo(ui, "atual", t.destaque_texto);
            } else if !mesclada {
                selo(ui, "não mesclada", t.alerta);
            }
            if let Some(upstream) = upstream {
                ui.label(RichText::new(upstream).font(mono(11.0)).color(t.texto_fraco));
            }
        });
        ui.add(egui::Label::new(RichText::new(assunto).font(normal(12.0)).color(t.texto_suave)).truncate());
    });
}

pub fn historico(ui: &mut Ui, cena: &mut Cena<'_>, repositorio: &Repositorio) {
    ui.horizontal(|ui| {
        titulo(ui, "Histórico", 18.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            cena.botao(ui, IdComando::DesfazerCommit, Estilo::Contorno);
        });
    });
    ui.add_space(6.0);
    if repositorio.commits.is_empty() {
        suave(ui, "Ainda não há commits.");
    }
    for commit in &repositorio.commits {
        um_commit(ui, commit);
    }
}

fn um_commit(ui: &mut Ui, commit: &Commit) {
    let t = Tokens::de(ui.ctx());
    ui.horizontal(|ui| {
        ui.set_min_height(42.0);
        let cor = if commit.enviado { t.texto_fraco } else { t.destaque_texto };
        icones::mostrar(ui, "git-commit-horizontal", 18.0, cor);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !commit.enviado {
                selo(ui, "não enviado", t.destaque_texto);
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add(egui::Label::new(RichText::new(&commit.assunto).font(media(13.0))).truncate());
                let quem = format!("{} · {}", commit.autor, data(commit.quando));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(commit.curto()).font(mono(11.0)).color(t.texto_suave));
                    ui.label(RichText::new(quem).font(normal(11.5)).color(t.texto_fraco));
                });
            });
        });
    });
}

pub fn guardados(ui: &mut Ui, cena: &mut Cena<'_>, repositorio: &Repositorio) {
    ui.horizontal(|ui| {
        titulo(ui, "Guardados", 18.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            cena.botao(ui, IdComando::GuardarAlteracoes, Estilo::Principal);
        });
    });
    suave(ui, "Alterações deixadas de lado sem fazer um commit (o stash do Git).");
    ui.add_space(8.0);
    if repositorio.guardados.is_empty() {
        suave(ui, "Nada guardado por enquanto.");
    }
    for Guardado { hash, quando, texto } in &repositorio.guardados {
        let botao = |icone, nome, operacao| Botao { icone, nome, de_quem: texto.clone(), operacao };
        let botoes = [
            botao("arrow-down-to-line", "Aplicar de volta", OperacaoGit::AplicarGuardado { hash: hash.clone() }),
            botao("trash-2", "Apagar sem aplicar", OperacaoGit::ApagarGuardado(hash.clone())),
        ];
        ui.push_id(hash, |ui| {
            item(ui, cena, &botoes, |ui| {
                let t = Tokens::de(ui.ctx());
                ui.add(egui::Label::new(RichText::new(texto).font(media(13.5))).truncate());
                ui.label(RichText::new(data(*quando)).font(normal(11.5)).color(t.texto_fraco));
            });
        });
    }
}
