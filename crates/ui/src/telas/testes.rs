//! Os cenários de teste da aba: rodar um ou todos, e ver o passo que falhou e por quê.

use egui::{Color32, Label, RichText, Ui};
use ppgs_aplicacao::{Andamento, IdComando, Relatorio, Situacao};
use ppgs_dominio::{Cenario, Palco};

use crate::app::{Cena, Intencao};
use crate::componentes::{Estilo, alerta, botao_de_icone, cartao, progresso, selo, suave, titulo, vazio};
use crate::icones;
use crate::tema::{Tokens, media, mono};

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    let cenarios: Vec<Cenario> = cena.sessao.cenarios().into_iter().cloned().collect();
    if cenarios.is_empty() {
        let dica = "Um cenário sobe os programas, roda passos e confere o resultado. Crie um a partir de uma \
                    requisição gravada no Tráfego, ou escreva como em docs/cenarios.md.";
        vazio(ui, "flask-conical", "Nenhum cenário aqui ainda", dica);
        return;
    }
    titulo(ui, "Testes", 22.0);
    suave(ui, "Cada cenário roda em containers só dele, com dados vazios. O que está aberto não é tocado.");
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        if cena.sessao.testando().is_some() {
            cena.botao(ui, IdComando::InterromperCenarios, Estilo::Principal);
        } else {
            cena.botao(ui, IdComando::ExecutarCenarios, Estilo::Principal);
        }
    });
    ui.add_space(14.0);
    for cenario in &cenarios {
        ui.push_id(&cenario.id, |ui| {
            cartao(ui, false, |ui| {
                ui.set_width(ui.available_width());
                um_cenario(ui, cena, cenario);
            });
        });
        ui.add_space(10.0);
    }
}

/// Como um cenário está, em palavras.
fn situacao(t: &Tokens, cena: &Cena<'_>, cenario: &Cenario) -> (&'static str, Color32) {
    if let Some(posicao) = cena.sessao.testando().and_then(|r| r.fila.iter().position(|id| *id == cenario.id)) {
        return if posicao == 0 { ("Rodando", t.destaque) } else { ("Na espera", t.texto_suave) };
    }
    match cena.sessao.relatorio(&cenario.id) {
        None => ("Ainda não rodou", t.texto_suave),
        Some(r) if r.passou() => ("Passou", t.sucesso),
        Some(r) if r.interrompido => ("Interrompido", t.alerta),
        Some(_) => ("Não passou", t.erro),
    }
}

fn um_cenario(ui: &mut Ui, cena: &mut Cena<'_>, cenario: &Cenario) {
    let t = Tokens::de(ui.ctx());
    let (texto, cor) = situacao(&t, cena, cenario);
    ui.horizontal_wrapped(|ui| {
        ui.set_row_height(32.0);
        titulo(ui, &cenario.nome, 15.0);
        selo(ui, texto, cor);
        let motivo = cena.sessao.motivo_para_nao_testar();
        let nome = format!("Executar: {}", cenario.nome);
        if botao_de_icone(ui, "play", &nome, "Executar só este", false, motivo.as_deref()).clicked() {
            cena.pedir(Intencao::Testar(cenario.id.clone()));
        }
    });
    if let Palco::Sandbox { instancias, rede, .. } = &cenario.palco {
        let quantas = if *instancias == 1 { "1 instância".to_owned() } else { format!("{instancias} instâncias") };
        suave(ui, &format!("{quantas}, rede {}", rede.rotulo().to_lowercase()));
    }
    ui.add_space(4.0);
    let rodando = cena.sessao.testando().filter(|r| r.fila.first() == Some(&cenario.id));
    if let Some(rodando) = rodando {
        let total = cenario.passos.len().max(1) as f32;
        let (feito, agora) = match &rodando.andamento {
            _ if rodando.interrompendo => (0.0, "Encerrando os programas…".into()),
            Some(Andamento::Preparando(texto)) => (0.0, texto.clone()),
            Some(Andamento::Passo(i)) => {
                let nome = cenario.passos.get(*i).map_or("", |p| &p.nome);
                (*i as f32 / total, format!("Passo {} de {}: {nome}", i + 1, cenario.passos.len()))
            }
            None => (0.0, "Começando…".into()),
        };
        progresso(ui, feito, &agora);
        return;
    }
    match cena.sessao.relatorio(&cenario.id) {
        Some(relatorio) => resultado(ui, &t, relatorio),
        None => {
            for passo in &cenario.passos {
                suave(ui, &format!("· {}", passo.nome));
            }
        }
    }
}

fn resultado(ui: &mut Ui, t: &Tokens, relatorio: &Relatorio) {
    for (nome, situacao, duracao) in &relatorio.passos {
        let (icone, cor, palavra) = match situacao {
            Situacao::Passou => ("circle-check", t.sucesso, format!("{:.1} s", duracao.as_secs_f64())),
            Situacao::Falhou(_) => ("circle-x", t.erro, "falhou".into()),
            Situacao::Pulado => ("minus", t.texto_fraco, "não rodou".into()),
        };
        ui.horizontal_wrapped(|ui| {
            icones::mostrar(ui, icone, 15.0, cor);
            ui.label(RichText::new(nome).font(media(13.0)));
            suave(ui, &palavra);
        });
        if let Situacao::Falhou(motivo) = situacao {
            ui.add(Label::new(RichText::new(motivo).font(mono(12.0)).color(t.erro)).wrap().selectable(true));
        }
    }
    if let Some(erro) = &relatorio.erro {
        alerta(ui, erro);
    }
    if let Some(sandbox) = &relatorio.mantido {
        ui.add_space(4.0);
        suave(ui, &format!("Os containers ficaram parados em {sandbox}, no Início, para você ver os logs."));
    }
}
