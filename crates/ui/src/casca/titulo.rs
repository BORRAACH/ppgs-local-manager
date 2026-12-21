//! A faixa de cima: início, uma aba por sandbox, projeto ou ambiente aberto, a situação do Docker e o tema.

use egui::{Align, Align2, CornerRadius, Layout, Role, ScrollArea, Sense, Ui, WidgetInfo, pos2, vec2};
use ppgs_aplicacao::{Aba, IdComando, Sessao, SituacaoDoMotor};
use ppgs_dominio::{Estado, Sandbox};

use crate::app::{Cena, Intencao};
use crate::componentes::{self, DadosDaAba, Estilo, NaAba, botao, icone_do_estado, selo};
use crate::icones;
use crate::tema::{Tokens, Toque, foco};

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    ui.horizontal_centered(|ui| {
        cena.icone(ui, IdComando::IrInicio, cena.sessao.aba_ativa().is_none());
        // A direita primeiro: as abas ficam com o que sobrar.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            tema(ui, cena);
            motor(ui, cena);
            if cena.sessao.tem_atualizacao() {
                cena.botao(ui, IdComando::AtualizarGerenciador, Estilo::Plano);
            }
            if cena.visao.demonstracao {
                selo(ui, "Demonstração: nada aqui é de verdade", Tokens::de(ui.ctx()).alerta);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| abas(ui, cena));
        });
    });
}

fn tema(ui: &mut Ui, cena: &mut Cena<'_>) {
    let espec = IdComando::AlternarTema.espec();
    let (icone, dica) =
        if Tokens::de(ui.ctx()).escuro { ("sun", "Usar o tema claro") } else { ("moon", "Usar o tema escuro") };
    if componentes::botao_de_icone(ui, icone, espec.rotulo, dica, false, None).clicked() {
        cena.pedir(Intencao::Comando(espec.id));
    }
}

/// A situação do Docker; clicar verifica de novo.
fn motor(ui: &mut Ui, cena: &mut Cena<'_>) {
    let (icone, texto, dica) = match cena.sessao.motor() {
        SituacaoDoMotor::Verificando => ("loader-circle", "Verificando…".to_owned(), "Procurando o Docker".to_owned()),
        SituacaoDoMotor::Disponivel(versao) => {
            ("circle-check", versao.clone(), "Pronto. Clique para verificar de novo".into())
        }
        SituacaoDoMotor::Indisponivel(motivo) => ("triangle-alert", "Docker indisponível".to_owned(), motivo.clone()),
    };
    if botao(ui, Some(icone), &texto, Estilo::Plano, None).on_hover_text(dica).clicked() {
        cena.pedir(Intencao::Comando(IdComando::Atualizar));
    }
}

fn abas(ui: &mut Ui, cena: &mut Cena<'_>) {
    const DO_BOTAO_NOVO: f32 = 160.0;
    let largura = (ui.available_width() - DO_BOTAO_NOVO).max(80.0);
    ScrollArea::horizontal().id_salt("abas").max_width(largura).auto_shrink(true).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let sessao = cena.sessao;
            for aberta in sessao.abas() {
                aba(ui, cena, aberta, sessao.aba_ativa() == Some(aberta));
            }
        });
    });
    cena.botao(ui, IdComando::NovoSandbox, Estilo::Plano);
}

/// O pior estado entre as instâncias: é ele que pede atenção.
fn resumo(sandbox: &Sandbox) -> Estado {
    let peso = |e: &Estado| match e {
        Estado::Falhou { .. } => 3,
        Estado::Criando | Estado::Parando => 2,
        Estado::Executando => 1,
        Estado::Parada => 0,
    };
    sandbox.instancias.iter().map(|i| i.estado).max_by_key(peso).unwrap_or(Estado::Parada)
}

/// O nome, a descrição para leitores de tela e o estado do que uma aba mostra.
fn conteudo(sessao: &Sessao, aba: &Aba) -> Option<(String, String, Estado)> {
    match aba {
        Aba::Sandbox(id) => {
            let estado = resumo(sessao.sandbox(id)?);
            Some((id.to_string(), format!("Sandbox {id}: {}", componentes::texto_do_estado(estado)), estado))
        }
        Aba::Projeto(id) => {
            let estado = sessao.local(id).map_or(Estado::Parada, |l| l.estado);
            let nome = &sessao.projeto(id)?.nome;
            Some((nome.clone(), format!("Projeto {nome}: {}", componentes::texto_do_projeto(estado)), estado))
        }
        Aba::Ambiente(id) => {
            let estado = sessao.situacao_do_ambiente(id);
            let nome = &sessao.ambiente(id)?.nome;
            Some((nome.clone(), format!("Ambiente {nome}: {}", componentes::texto_do_projeto(estado)), estado))
        }
    }
}

fn aba(ui: &mut Ui, cena: &mut Cena<'_>, aberta: &Aba, ativa: bool) {
    let Some((nome, descricao, estado)) = conteudo(cena.sessao, aberta) else { return };
    let t = Tokens::de(ui.ctx());
    let dados = DadosDaAba {
        icone: (icone_do_estado(estado), t.estado(estado)),
        nome: &nome,
        descricao: &descricao,
        ativa,
        corpo: t.painel,
        faixa: t.titulo,
        dica_de_fechar: "Fechar a aba (o que está rodando continua)",
    };
    match componentes::aba(ui, &dados) {
        NaAba::Fechar => cena.pedir(Intencao::Fechar(aberta.clone())),
        NaAba::Abrir => cena.pedir(Intencao::abrir(aberta)),
        NaAba::Nada => {}
    }
}

/// A caixa que imita o campo da paleta e a abre.
pub fn caixa_de_busca(ui: &mut Ui, cena: &mut Cena<'_>) {
    let t = Tokens::de(ui.ctx());
    let espec = IdComando::Paleta.espec();
    let (rect, resposta) = ui.allocate_exact_size(vec2(270.0, 32.0), Sense::click());
    let fundo = Toque::acompanhar(ui, &resposta).misturar(t.campo, t.sobre, t.pressionado);
    let traco = egui::Stroke::new(1.0, t.borda);
    ui.painter().rect(rect, CornerRadius::same(16), fundo, traco, egui::StrokeKind::Inside);
    icones::pintar(ui, "search", pos2(rect.left() + 18.0, rect.center().y), 15.0, t.icone);
    let fonte = crate::tema::normal(13.0);
    let texto = |x, lado, s: &str| {
        ui.painter().text(pos2(x, rect.center().y), lado, s, fonte.clone(), t.texto_fraco);
    };
    texto(rect.left() + 34.0, Align2::LEFT_CENTER, espec.rotulo);
    texto(rect.right() - 14.0, Align2::RIGHT_CENTER, &espec.atalho.map(|a| a.rotulo()).unwrap_or_default());
    foco(ui, &resposta, 16);
    resposta.widget_info(|| WidgetInfo::labeled(Role::Button, true, espec.rotulo));
    if resposta.clicked() {
        cena.pedir(Intencao::Comando(espec.id));
    }
}
