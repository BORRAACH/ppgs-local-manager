//! O repositório do projeto aberto: alterações, branches, histórico e guardados.

mod alteracoes;
mod diferenca;
mod listas;

use std::collections::HashMap;

use egui::{Frame, Margin, RichText, Ui};
use ppgs_aplicacao::{IdComando, Sessao};
use ppgs_dominio::{Identificador, OperacaoGit, Repositorio};

use super::rolavel;
use crate::app::Cena;
use crate::componentes::{Estilo, alerta, escolha, selo, vazio};
use crate::icones;
use crate::tema::{Tokens, forte};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Secao {
    #[default]
    Alteracoes,
    Branches,
    Historico,
    Guardados,
}

/// O commit que se está escrevendo.
struct Rascunho {
    mensagem: String,
    preparo: bool,
    /// Quantos commits havia ao começar: quando aumenta, a mensagem já foi usada.
    commits: u64,
}

impl Default for Rascunho {
    fn default() -> Self {
        Self { mensagem: String::new(), preparo: true, commits: 0 }
    }
}

/// O que se vê do Git: a seção aberta e o commit que se está escrevendo, um por projeto.
#[derive(Default)]
pub struct VisaoDoGit {
    pub secao: Secao,
    rascunhos: HashMap<Identificador, Rascunho>,
    /// Pôr o cursor na mensagem no próximo quadro.
    focar_mensagem: bool,
}

impl VisaoDoGit {
    /// Mostra onde se escreve o commit.
    pub fn ir_para_a_mensagem(&mut self) {
        self.secao = Secao::Alteracoes;
        self.focar_mensagem = true;
    }

    /// O commit como está escrito agora para o projeto aberto.
    pub fn commit(&self, sessao: &Sessao) -> OperacaoGit {
        let projeto = sessao.projeto_ativo();
        let rascunho = projeto.and_then(|p| self.rascunhos.get(&p.id));
        OperacaoGit::Commit {
            mensagem: rascunho.map(|r| r.mensagem.clone()).unwrap_or_default(),
            preparo: projeto.is_some_and(|p| p.antes_do_commit.is_some()) && rascunho.is_none_or(|r| r.preparo),
        }
    }

    /// O rascunho do projeto; a mensagem some quando o commit dela é feito.
    fn rascunho(&mut self, projeto: &Identificador, commits: u64) -> &mut Rascunho {
        let rascunho = self.rascunhos.entry(projeto.clone()).or_default();
        if rascunho.commits != commits {
            *rascunho = Rascunho { commits, preparo: rascunho.preparo, ..Rascunho::default() };
        }
        rascunho
    }
}

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    let sessao = cena.sessao;
    let Some(estado) = sessao.projeto_ativo().and_then(|p| sessao.git(&p.id)) else { return };
    let repositorio = match &estado.repositorio {
        None => {
            vazio(ui, "git-branch", "Lendo o repositório…", "Isto leva só um instante.");
            return;
        }
        Some(Err(erro)) => {
            vazio(ui, "git-branch", "Não foi possível ler o repositório", erro);
            return;
        }
        Some(Ok(repositorio)) => repositorio.as_ref(),
    };
    Frame::new().fill(Tokens::de(ui.ctx()).painel).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        barra(ui, cena, repositorio);
        if repositorio.mesclando {
            merge_pela_metade(ui, cena, repositorio);
        }
        ui.add_space(4.0);
        let com_numero = |texto: &str, n: usize| if n == 0 { texto.to_owned() } else { format!("{texto} ({n})") };
        let alteracoes = com_numero("Alterações", repositorio.arquivos.len());
        let guardados = com_numero("Guardados", repositorio.guardados.len());
        escolha(
            ui,
            &mut cena.visao.git.secao,
            &[
                (Secao::Alteracoes, &alteracoes),
                (Secao::Branches, "Branches"),
                (Secao::Historico, "Histórico"),
                (Secao::Guardados, &guardados),
            ],
        );
    });
    match cena.visao.git.secao {
        Secao::Alteracoes => alteracoes::mostrar(ui, cena, repositorio),
        Secao::Branches => rolavel(ui, "branches", |ui| listas::branches(ui, cena, repositorio)),
        Secao::Historico => rolavel(ui, "historico", |ui| listas::historico(ui, cena, repositorio)),
        Secao::Guardados => rolavel(ui, "guardados", |ui| listas::guardados(ui, cena, repositorio)),
    }
}

/// A branch, a distância do remoto e o que fala com ele.
fn barra(ui: &mut Ui, cena: &mut Cena<'_>, repositorio: &Repositorio) {
    let t = Tokens::de(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        // Com a altura dos botões, o nome da branch fica centrado com eles.
        ui.set_row_height(32.0);
        icones::mostrar(ui, "git-branch", 18.0, t.icone);
        ui.label(RichText::new(repositorio.branch.as_deref().unwrap_or("commit solto")).font(forte(15.0)));
        match &repositorio.upstream {
            Some(upstream) => {
                let distancia = match (repositorio.adiante, repositorio.atras) {
                    (0, 0) => format!("igual a {upstream}"),
                    (n, 0) => format!("{n} a enviar"),
                    (0, n) => format!("{n} a puxar"),
                    (a, b) => format!("{a} a enviar · {b} a puxar"),
                };
                let cor = if repositorio.atras > 0 { t.alerta } else { t.texto_suave };
                selo(ui, &distancia, cor);
            }
            None => selo(ui, "ainda não está no remoto", t.texto_suave),
        }
        ui.add_space(8.0);
        for id in [IdComando::Buscar, IdComando::Puxar, IdComando::Enviar] {
            cena.botao(ui, id, Estilo::Contorno);
        }
    });
}

fn merge_pela_metade(ui: &mut Ui, cena: &mut Cena<'_>, repositorio: &Repositorio) {
    ui.add_space(4.0);
    let texto = match repositorio.conflitos().count() {
        0 => "Há um merge pela metade, sem conflitos: faça o commit para concluir.".to_owned(),
        1 => "Há um merge pela metade, com 1 arquivo em conflito.".to_owned(),
        n => format!("Há um merge pela metade, com {n} arquivos em conflito."),
    };
    alerta(ui, &texto);
    cena.botao(ui, IdComando::CancelarMerge, Estilo::Contorno);
}
