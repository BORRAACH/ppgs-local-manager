//! O editor: os arquivos do projeto aberto, os que estão em edição e a busca neles.

mod arquivos;
mod busca;
mod localizar;
mod texto;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use egui::{Align, CentralPanel, Context, Frame, Label, Layout, Margin, Panel, RichText, ScrollArea, Ui};
use ppgs_aplicacao::{Documento, EstadoDoDocumento, IdComando, Sessao, TextoAberto};
use ppgs_dominio::{Consulta, Identificador};

use self::localizar::Localizar;
use self::texto::{Destino, Pintura};
use super::nome_e_pasta;
use crate::app::{Cena, Intencao};
use crate::componentes::{DadosDaAba, Estilo, NaAba, aba, alerta, botao, caminho, escolha, selo, vazio};
use crate::tema::{Tokens, normal};

/// A largura que o texto precisa para os controles dele caberem.
const MENOR_TEXTO: f32 = 350.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lateral {
    #[default]
    Arquivos,
    Busca,
}

/// Onde pôr o cursor no próximo quadro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foco {
    Filtro,
    Busca,
    Localizar,
    Texto,
}

/// O que se vê do editor. Os textos em si ficam na sessão.
#[derive(Default)]
pub struct VisaoDoEditor {
    lateral: Lateral,
    foco: Option<Foco>,
    filtro: String,
    /// As pastas abertas na árvore de cada projeto.
    pastas: HashMap<Identificador, HashSet<PathBuf>>,
    /// O que se está escrevendo para procurar no projeto todo.
    consulta: Consulta,
    localizar: Option<Localizar>,
    /// Aonde levar o cursor assim que este arquivo estiver na tela.
    destino: Option<(PathBuf, Destino)>,
    pintura: Pintura,
}

impl VisaoDoEditor {
    /// Devolve o teclado ao texto que está na tela.
    pub fn ir_para_o_texto(&mut self) {
        self.foco = Some(Foco::Texto);
    }

    pub fn ir_para(&mut self, lateral: Lateral, foco: Foco) {
        self.lateral = lateral;
        self.foco = Some(foco);
    }

    /// Prepara a tela para um arquivo: a pasta dele aberta na árvore e o cursor no texto.
    pub fn revelar(&mut self, projeto: &Identificador, caminho: &Path, linha: Option<usize>) {
        let pastas = caminho.ancestors().skip(1).filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf);
        self.pastas.entry(projeto.clone()).or_default().extend(pastas);
        self.destino = Some((caminho.to_path_buf(), linha.map_or(Destino::OndeEstava, Destino::Linha)));
    }

    /// Abre a barra de localizar, já com o que estiver selecionado no texto.
    pub fn abrir_localizar(&mut self, ctx: &Context, sessao: &Sessao) {
        self.localizar.get_or_insert_default().procurar(selecionado(ctx, sessao));
        self.foco = Some(Foco::Localizar);
    }

    /// Deixa o que estiver selecionado no texto pronto para procurar no projeto todo.
    pub fn procurar_a_selecao(&mut self, ctx: &Context, sessao: &Sessao) {
        if let Some(selecao) = selecionado(ctx, sessao) {
            self.consulta.texto = selecao;
        }
    }

    /// Esquece o cursor e o desfazer de um arquivo que se fechou.
    pub fn esquecer(ctx: &Context, projeto: &Identificador, caminho: &Path) {
        texto::esquecer(ctx, texto::id(projeto, caminho));
    }

    /// Guarda o texto como está no desfazer, antes de trocá-lo por outro.
    pub fn poder_desfazer(ctx: &Context, sessao: &Sessao) {
        if let Some((id, documento, aberto)) = aberto_agora(sessao) {
            texto::poder_desfazer(ctx, texto::id(id, &documento.caminho), aberto.texto());
        }
    }

    /// Se é a vez de este controle receber o teclado. Espera o diálogo ou a paleta sair da
    /// frente: até lá, o egui tiraria o foco dele.
    fn tomar_foco(&mut self, ui: &Ui, qual: Foco) -> bool {
        let pedido = self.foco == Some(qual) && ui.memory(|m| m.allows_interaction(ui.layer_id()));
        if pedido {
            self.foco = None;
        }
        pedido
    }
}

/// O arquivo em edição na tela, com o projeto dele.
fn aberto_agora(sessao: &Sessao) -> Option<(&Identificador, &Documento, &TextoAberto)> {
    let projeto = &sessao.projeto_ativo()?.id;
    let documento = sessao.editor(projeto)?.ativo()?;
    Some((projeto, documento, documento.aberto()?))
}

/// O que está selecionado no texto que está na tela.
fn selecionado(ctx: &Context, sessao: &Sessao) -> Option<String> {
    let (projeto, documento, aberto) = aberto_agora(sessao)?;
    texto::selecionado(ctx, texto::id(projeto, &documento.caminho), aberto.texto())
}

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    let sessao = cena.sessao;
    let Some(projeto) = sessao.projeto_ativo() else { return };
    let t = Tokens::de(ui.ctx());
    let moldura = Frame::new().fill(t.painel).inner_margin(Margin::symmetric(12, 10));
    // Na menor janela, quem cede é a lista: no texto é que se trabalha.
    let maior = (ui.available_width() - MENOR_TEXTO).clamp(200.0, 460.0);
    Panel::left("editor-lateral").default_size(290.0).size_range(200.0..=maior).frame(moldura).show(ui, |ui| {
        let opcoes = [(Lateral::Arquivos, "Arquivos"), (Lateral::Busca, "Buscar no projeto")];
        escolha(ui, &mut cena.visao.editor.lateral, &opcoes);
        ui.add_space(4.0);
        match cena.visao.editor.lateral {
            Lateral::Arquivos => arquivos::mostrar(ui, cena, &projeto.id),
            Lateral::Busca => busca::mostrar(ui, cena),
        }
    });
    let Some(editor) = sessao.editor(&projeto.id) else { return };
    let Some(ativo) = editor.ativo() else {
        vazio(
            ui,
            "file-text",
            "Nenhum arquivo aberto",
            "Escolha um arquivo na lista, ou aperte Ctrl+O e digite parte do nome.",
        );
        return;
    };
    CentralPanel::default().frame(Frame::new().fill(t.painel)).show(ui, |ui| {
        abas(ui, cena, editor.documentos(), ativo);
        match &ativo.estado {
            EstadoDoDocumento::Abrindo => vazio(ui, "file-text", "Abrindo o arquivo…", "Isto leva só um instante."),
            EstadoDoDocumento::Recusado(erro) => {
                vazio(ui, "file-text", "Este arquivo não abre aqui", &format!("{erro}."));
                ui.vertical_centered(|ui| {
                    let texto = "Abrir no programa do sistema";
                    if botao(ui, Some("folder-open"), texto, Estilo::Contorno, None).clicked() {
                        cena.pedir(Intencao::AbrirPorFora(ativo.caminho.clone()));
                    }
                });
            }
            EstadoDoDocumento::Aberto(aberto) => em_edicao(ui, cena, &projeto.id, ativo, aberto),
        }
    });
}

/// Uma aba por arquivo. Dois com o mesmo nome mostram também a pasta.
fn abas(ui: &mut Ui, cena: &mut Cena<'_>, documentos: &[Documento], ativo: &Documento) {
    let t = Tokens::de(ui.ctx());
    Frame::new().fill(t.fundo).inner_margin(Margin { left: 8, right: 8, top: 6, bottom: 3 }).show(ui, |ui| {
        ScrollArea::horizontal().id_salt("editor-abas").auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for documento in documentos {
                    let (nome, _) = nome_e_pasta(&documento.caminho);
                    let iguais = documentos.iter().filter(|d| d.caminho.file_name() == documento.caminho.file_name());
                    let inteiro = documento.caminho.display().to_string();
                    let nao_salvo = documento.nao_salvo();
                    let descricao = if nao_salvo { format!("{inteiro}: não salvo") } else { inteiro.clone() };
                    let icone = if nao_salvo { ("pencil", t.alerta) } else { ("file-text", t.icone) };
                    let dados = DadosDaAba {
                        icone,
                        nome: if iguais.count() > 1 { &inteiro } else { &nome },
                        descricao: &descricao,
                        ativa: documento.caminho == ativo.caminho,
                        corpo: t.painel,
                        faixa: t.fundo,
                        dica_de_fechar: "Fechar o arquivo",
                    };
                    let feito = ui.push_id(&documento.caminho, |ui| aba(ui, &dados)).inner;
                    match feito {
                        NaAba::Abrir => cena.pedir(Intencao::AbrirNoEditor(documento.caminho.clone(), None)),
                        NaAba::Fechar => cena.pedir(Intencao::FecharArquivo(documento.caminho.clone())),
                        NaAba::Nada => {}
                    }
                }
            });
        });
    });
}

fn em_edicao(ui: &mut Ui, cena: &mut Cena<'_>, projeto: &Identificador, documento: &Documento, aberto: &TextoAberto) {
    Frame::new().inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        cabecalho(ui, cena, documento, aberto);
        avisar_do_disco(ui, cena, documento, aberto);
        localizar::mostrar(ui, cena, projeto, documento, aberto);
    });
    let t = Tokens::de(ui.ctx());
    let id = texto::id(projeto, &documento.caminho);
    let moldura = Frame::new().fill(t.painel).inner_margin(Margin::symmetric(12, 4));
    Panel::bottom("editor-rodape").resizable(false).frame(moldura).show(ui, |ui| {
        let situacao = texto::situacao(ui.ctx(), id, documento, aberto);
        ui.add(Label::new(RichText::new(situacao).font(normal(11.5)).color(t.texto_suave)).truncate());
    });
    texto::mostrar(ui, cena, id, documento, aberto);
}

/// Onde o arquivo está e o que se faz com ele.
fn cabecalho(ui: &mut Ui, cena: &mut Cena<'_>, documento: &Documento, aberto: &TextoAberto) {
    ui.horizontal(|ui| {
        ui.set_min_height(30.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Estreito, o nome do comando fica só na dica: o caminho do arquivo importa mais.
            if ui.available_width() < 420.0 {
                cena.icone(ui, IdComando::SalvarArquivo, false);
            } else {
                cena.botao(ui, IdComando::SalvarArquivo, Estilo::Principal);
            }
            cena.icone(ui, IdComando::IrParaLinha, false);
            cena.icone(ui, IdComando::Localizar, cena.visao.editor.localizar.is_some());
            if aberto.nao_salvo() {
                selo(ui, "não salvo", Tokens::de(ui.ctx()).alerta);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                caminho(ui, &documento.caminho.display().to_string());
            });
        });
    });
}

/// O que aconteceu com o arquivo por fora, quando isso pede uma decisão.
fn avisar_do_disco(ui: &mut Ui, cena: &mut Cena<'_>, documento: &Documento, aberto: &TextoAberto) {
    if aberto.sumiu() {
        alerta(ui, "Este arquivo foi apagado por fora. Salvar o cria de novo.");
    }
    if !aberto.em_conflito() {
        return;
    }
    alerta(ui, "Este arquivo mudou por fora, e aqui há alterações não salvas. Qual versão fica?");
    ui.horizontal_wrapped(|ui| {
        for (nome, usar_o_do_disco) in [("Usar a do disco", true), ("Manter a minha", false)] {
            if botao(ui, None, nome, Estilo::Contorno, None).clicked() {
                cena.pedir(Intencao::ResolverConflito(documento.caminho.clone(), usar_o_do_disco));
            }
        }
    });
}
