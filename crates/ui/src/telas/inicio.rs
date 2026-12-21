//! O início: o que falta resolver, os projetos, os ambientes e os sandboxes que existem.

use egui::{Align, Color32, Layout, RichText, Role, Sense, Ui, UiBuilder, WidgetInfo, vec2};
use ppgs_aplicacao::catalogo::Matiz;
use ppgs_aplicacao::{IdComando, SituacaoDoMotor};
use ppgs_dominio::{Cenario, Estado, Projeto, Sandbox};

use super::colunas;
use crate::app::{Cena, Intencao};
use crate::componentes::{Estilo, botao, cartao, estado_do_projeto, selo, suave, texto_do_projeto, titulo};
use crate::icones;
use crate::tema::{Tokens, Toque, foco, forte, media, mono};

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    titulo(ui, "PPGS Local Manager", 26.0);
    suave(ui, "Rode seus projetos aqui na máquina ou várias instâncias deles em ambientes isolados.");
    ui.add_space(14.0);

    if let SituacaoDoMotor::Indisponivel(motivo) = cena.sessao.motor() {
        sem_docker(ui, cena, motivo);
        ui.add_space(14.0);
    }
    cartao(ui, false, |ui| {
        ui.set_width(ui.available_width());
        titulo(ui, "Projetos", 16.0);
        ui.add_space(6.0);
        projetos(ui, cena);
    });
    ambientes(ui, cena);
    ui.add_space(22.0);
    titulo(ui, "Sandboxes", 17.0);
    ui.add_space(4.0);
    let sessao = cena.sessao;
    let mut algum = false;
    // O de um ambiente se abre pelo ambiente.
    for sandbox in sessao.sandboxes().filter(|s| !sessao.do_ambiente(s)) {
        algum = true;
        linha(ui, cena, sandbox);
    }
    if !algum {
        suave(ui, "Nenhum por enquanto. Crie o primeiro a partir de um projeto.");
    }
}

fn sem_docker(ui: &mut Ui, cena: &mut Cena<'_>, motivo: &str) {
    cartao(ui, false, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            icones::mostrar(ui, "triangle-alert", 22.0, Tokens::de(ui.ctx()).alerta);
            titulo(ui, "Os sandboxes precisam do Docker", 15.0);
        });
        ui.add(egui::Label::new(motivo).wrap().selectable(true));
        ui.add_space(4.0);
        if botao(ui, Some("refresh-cw"), "Verificar de novo", Estilo::Principal, None).clicked() {
            cena.pedir(Intencao::Comando(IdComando::Atualizar));
        }
    });
}

fn projetos(ui: &mut Ui, cena: &mut Cena<'_>) {
    let sessao = cena.sessao;
    if sessao.projetos().is_empty() && sessao.defeitos().is_empty() {
        suave(ui, "Nenhum projeto cadastrado. Crie uma pasta com um projeto.toml; o README explica o formato.");
    }
    let (n, largura) = colunas(ui, 320.0);
    for fila in sessao.projetos().chunks(n) {
        ui.horizontal_top(|ui| fila.iter().for_each(|projeto| um_projeto(ui, cena, projeto, largura)));
    }
    let cor = Tokens::de(ui.ctx()).erro;
    for defeito in sessao.defeitos() {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            icones::mostrar(ui, "circle-x", 16.0, cor);
            ui.label(RichText::new("Arquivo com defeito").font(media(13.0)).color(cor));
            ui.label(RichText::new(defeito.caminho.display().to_string()).font(mono(11.5)));
        });
        ui.add(egui::Label::new(&defeito.motivo).wrap().selectable(true));
    }
}

fn um_projeto(ui: &mut Ui, cena: &mut Cena<'_>, projeto: &Projeto, largura: f32) {
    ui.allocate_ui_with_layout(vec2(largura, 0.0), Layout::top_down(Align::Min), |ui| {
        cartao(ui, false, |ui| {
            ui.set_width(largura - 34.0);
            let t = Tokens::de(ui.ctx());
            ui.horizontal(|ui| {
                icones::mostrar(ui, "package", 20.0, t.matiz(Matiz::Azul));
                ui.label(RichText::new(&projeto.nome).font(forte(14.0)));
            });
            suave(ui, &projeto.descricao);
            let raiz = RichText::new(projeto.raiz.display().to_string()).font(mono(11.0)).color(t.texto_fraco);
            ui.add(egui::Label::new(raiz).truncate());
            let local = cena.sessao.local(&projeto.id).map(|l| l.estado);
            if let Some(atual) = local.filter(|e| *e != Estado::Parada) {
                estado_do_projeto(ui, atual);
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if botao(ui, Some("monitor"), "Abrir projeto", Estilo::Principal, None).clicked() {
                    cena.pedir(Intencao::AbrirProjeto(projeto.id.clone()));
                }
                let motivo = cena.sessao.motivo_desabilitado(IdComando::NovoSandbox);
                if botao(ui, Some("plus"), "Criar sandbox", Estilo::Contorno, motivo.as_deref()).clicked() {
                    cena.pedir(Intencao::NovoSandboxDe(projeto.id.clone()));
                }
            });
        });
    });
}

/// Quantas instâncias rodam, e quantas falharam se houver alguma.
pub fn contagem(sandbox: &Sandbox) -> String {
    let base = format!("{} de {} em execução", sandbox.em_execucao(), sandbox.instancias.len());
    match sandbox.com_falha() {
        0 => base,
        1 => format!("{base} · 1 com falha"),
        n => format!("{base} · {n} com falha"),
    }
}

fn linha(ui: &mut Ui, cena: &mut Cena<'_>, sandbox: &Sandbox) {
    let t = Tokens::de(ui.ctx());
    let situacao = contagem(sandbox);
    let cor = match (sandbox.com_falha(), sandbox.em_execucao()) {
        (1.., _) => t.erro,
        (0, 1..) => t.sucesso,
        _ => t.texto_suave,
    };
    let dados = LinhaDoInicio {
        icone: ("boxes", t.matiz(Matiz::Verde)),
        nome: sandbox.id.como_str(),
        explicacao: match &sandbox.projeto {
            _ if Cenario::e_palco(&sandbox.id) => "De um cenário de teste",
            Some(projeto) => projeto.como_str(),
            None => "De um ambiente que não está mais descrito",
        },
        situacao: (&situacao, cor),
        selo: Some(sandbox.rede.rotulo()),
    };
    if linha_do_inicio(ui, &dados) {
        cena.pedir(Intencao::Abrir(sandbox.id.clone()));
    }
}

/// Os projetos que rodam juntos. A seção só existe quando há algum.
fn ambientes(ui: &mut Ui, cena: &mut Cena<'_>) {
    let sessao = cena.sessao;
    if sessao.ambientes().is_empty() {
        return;
    }
    ui.add_space(22.0);
    titulo(ui, "Ambientes", 17.0);
    ui.add_space(4.0);
    let t = Tokens::de(ui.ctx());
    for ambiente in sessao.ambientes() {
        let estado = sessao.situacao_do_ambiente(&ambiente.id);
        let dados = LinhaDoInicio {
            icone: ("server", t.matiz(Matiz::Verde)),
            nome: &ambiente.nome,
            explicacao: &ambiente.descricao,
            situacao: (&texto_do_projeto(estado), t.estado(estado)),
            selo: None,
        };
        if linha_do_inicio(ui, &dados) {
            cena.pedir(Intencao::AbrirAmbiente(ambiente.id.clone()));
        }
    }
}

struct LinhaDoInicio<'a> {
    icone: (&'a str, Color32),
    nome: &'a str,
    explicacao: &'a str,
    situacao: (&'a str, Color32),
    selo: Option<&'a str>,
}

/// Uma linha inteira que abre algo; devolve se foi clicada.
fn linha_do_inicio(ui: &mut Ui, dados: &LinhaDoInicio<'_>) -> bool {
    let t = Tokens::de(ui.ctx());
    let (situacao, cor) = dados.situacao;
    let (rect, resposta) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    Toque::acompanhar(ui, &resposta).fundo(ui, rect, 8, false);
    foco(ui, &resposta, 8);
    resposta.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Abrir {}: {situacao}", dados.nome)));
    let area = UiBuilder::new().max_rect(rect.shrink2(vec2(12.0, 6.0))).layout(Layout::left_to_right(Align::Center));
    ui.scope_builder(area, |ui| {
        ui.style_mut().interaction.selectable_labels = false;
        icones::mostrar(ui, dados.icone.0, 22.0, dados.icone.1);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(dados.nome).font(media(13.5)));
            ui.label(RichText::new(dados.explicacao).small().color(t.texto_suave));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(situacao).color(cor));
            if let Some(texto) = dados.selo {
                selo(ui, texto, t.texto_suave);
            }
        });
    });
    resposta.clicked()
}
