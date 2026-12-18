//! A área em que se escreve: o `TextEdit` do egui com cores, números de linha e o recuo
//! do próprio arquivo.

use std::any::TypeId;
use std::borrow::Cow;
use std::ops::Range;
use std::path::{Path, PathBuf};

use egui::text::{CCursor, CCursorRange, CharIndex, LayoutJob, TextFormat};
use egui::text_edit::TextEditState;
use egui::{
    Align2, Context, Frame, Id, Key, Margin, Modifiers, Rect, ScrollArea, Shape, TextBuffer, TextEdit, Ui, UiBuilder,
    pos2, vec2,
};
use ppgs_aplicacao::{Documento, TextoAberto};
use ppgs_dominio::{Consulta, Identificador};

use super::Foco;
use crate::app::{Cena, Intencao};
use crate::sintaxe::{self, Linguagem};
use crate::tema::{Tokens, mono};

const TAMANHO: f32 = 13.0;
const RECUO_PADRAO: &str = "    ";

/// Aonde levar o cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destino {
    /// Só o teclado: o cursor fica onde estava.
    OndeEstava,
    /// O começo de uma linha, a partir de 1, e o teclado.
    Linha(usize),
    /// Uma faixa, em bytes; o teclado fica onde está.
    Faixa(Range<usize>),
}

pub fn id(projeto: &Identificador, caminho: &Path) -> Id {
    Id::unique(("texto do editor", projeto, caminho))
}

// ── O cursor e o desfazer, que são do egui ───────────────────────────────────

fn letras_ate(texto: &str, byte: usize) -> usize {
    texto.get(..byte).map_or(0, |antes| antes.chars().count())
}

fn byte_da_letra(texto: &str, letra: usize) -> usize {
    texto.char_indices().nth(letra).map_or(texto.len(), |(byte, _)| byte)
}

/// O que está selecionado, em letras. Sem cursor ainda, o começo do texto.
fn selecao(ctx: &Context, id: Id) -> Range<usize> {
    let faixa = TextEditState::load(ctx, id).and_then(|e| e.cursor.char_range()).unwrap_or_default();
    let Range { start, end } = faixa.as_sorted_char_range();
    start.0..end.0
}

fn tem_cursor(ctx: &Context, id: Id) -> bool {
    TextEditState::load(ctx, id).is_some_and(|e| e.cursor.char_range().is_some())
}

fn selecionar(ctx: &Context, id: Id, letras: &Range<usize>) {
    let mut estado = TextEditState::load(ctx, id).unwrap_or_default();
    let cursor = |letra| CCursor::new(CharIndex(letra));
    estado.cursor.set_char_range(Some(CCursorRange::two(cursor(letras.start), cursor(letras.end))));
    estado.store(ctx, id);
}

pub fn esquecer(ctx: &Context, id: Id) {
    TextEditState::default().store(ctx, id);
}

pub fn selecionar_tudo(ctx: &Context, id: Id, texto: &str) {
    selecionar(ctx, id, &(0..texto.chars().count()));
}

/// Onde o cursor está, em bytes.
pub fn cursor(ctx: &Context, id: Id, texto: &str) -> usize {
    byte_da_letra(texto, selecao(ctx, id).start)
}

/// O texto selecionado, se couber numa linha.
pub fn selecionado(ctx: &Context, id: Id, texto: &str) -> Option<String> {
    let letras = selecao(ctx, id);
    let trecho = texto.get(byte_da_letra(texto, letras.start)..byte_da_letra(texto, letras.end))?;
    (!trecho.is_empty() && !trecho.contains('\n')).then(|| trecho.to_owned())
}

/// Guarda o texto como está, para uma troca feita fora do campo também ter volta.
pub fn poder_desfazer(ctx: &Context, id: Id, texto: &str) {
    let mut estado = TextEditState::load(ctx, id).unwrap_or_default();
    let faixa = estado.cursor.char_range().unwrap_or_default();
    let mut historico = estado.undoer();
    historico.add_undo(&(faixa, texto.to_owned()));
    estado.set_undoer(historico);
    estado.store(ctx, id);
}

// ── O que se digita ──────────────────────────────────────────────────────────

/// O texto da sessão, copiado só se algo mudar.
struct Edicao<'a> {
    texto: Cow<'a, str>,
    recuo: &'static str,
}

/// O recuo da linha em que esta posição está.
fn recuo_da_linha(texto: &str, byte: usize) -> &str {
    let antes = texto.get(..byte).unwrap_or_default();
    let linha = antes.rsplit('\n').next().unwrap_or_default();
    linha.get(..linha.len() - linha.trim_start_matches([' ', '\t']).len()).unwrap_or_default()
}

impl TextBuffer for Edicao<'_> {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        &self.texto
    }

    /// Enter repete o recuo da linha, e Tab entra com o do arquivo.
    fn insert_text(&mut self, texto: &str, onde: CharIndex) -> usize {
        let novo = match texto {
            "\n" => format!("\n{}", recuo_da_linha(&self.texto, byte_da_letra(&self.texto, onde.0))),
            "\t" => self.recuo.to_owned(),
            colado => colado.replace("\r\n", "\n"),
        };
        self.texto.insert_text(&novo, onde)
    }

    fn delete_char_range(&mut self, letras: Range<CharIndex>) {
        self.texto.delete_char_range(letras);
    }

    fn type_id(&self) -> TypeId {
        TypeId::of::<Edicao<'static>>()
    }
}

/// Como o arquivo recua: pela primeira linha recuada dele.
fn recuo_do_arquivo(texto: &str) -> &'static str {
    let primeira = texto.lines().find(|l| l.starts_with([' ', '\t']) && !l.trim().is_empty());
    match primeira.map(|l| (l.starts_with('\t'), l.len() - l.trim_start_matches(' ').len())) {
        Some((true, _)) => "\t",
        Some((_, 2)) => "  ",
        _ => RECUO_PADRAO,
    }
}

/// Recua as linhas da seleção, ou desfaz um recuo delas. Devolve o texto novo e a seleção,
/// em letras.
fn recuar(texto: &str, letras: &Range<usize>, recuo: &str, tirar: bool) -> (String, Range<usize>) {
    let (inicio, fim) = (byte_da_letra(texto, letras.start), byte_da_letra(texto, letras.end));
    let comeco = texto.get(..inicio).and_then(|antes| antes.rfind('\n')).map_or(0, |i| i + 1);
    // Uma seleção que termina no começo de uma linha não a inclui.
    let ultimo = if fim > inicio && texto.get(..fim).is_some_and(|t| t.ends_with('\n')) { fim - 1 } else { fim };
    let final_ = texto.get(ultimo..).and_then(|resto| resto.find('\n')).map_or(texto.len(), |i| ultimo + i);

    let mut novo = String::with_capacity(texto.len() + 64);
    novo.push_str(texto.get(..comeco).unwrap_or_default());
    for (i, linha) in texto.get(comeco..final_).unwrap_or_default().split('\n').enumerate() {
        if i > 0 {
            novo.push('\n');
        }
        if tirar {
            let brancos = linha.len() - linha.trim_start_matches(' ').len();
            let sobra = linha.strip_prefix('\t').or_else(|| linha.get(brancos.min(recuo.len().max(1))..));
            novo.push_str(sobra.unwrap_or(linha));
        } else {
            if !linha.is_empty() {
                novo.push_str(recuo);
            }
            novo.push_str(linha);
        }
    }
    let selecao = letras_ate(texto, comeco)..novo.chars().count();
    novo.push_str(texto.get(final_..).unwrap_or_default());
    (novo, selecao)
}

/// Tab com mais de uma linha selecionada, e Shift+Tab sempre, valem para as linhas
/// inteiras: o campo do egui trocaria a seleção por um Tab.
fn tab_nas_linhas(ui: &Ui, id: Id, edicao: &mut Edicao<'_>) {
    if !ui.memory(|m| m.has_focus(id)) {
        return;
    }
    let letras = selecao(ui.ctx(), id);
    let tirar = ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab));
    let varias = || edicao.texto.chars().skip(letras.start).take(letras.len()).any(|c| c == '\n');
    if !tirar && !(varias() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab))) {
        return;
    }
    let (novo, mudadas) = recuar(&edicao.texto, &letras, edicao.recuo, tirar);
    poder_desfazer(ui.ctx(), id, &edicao.texto);
    if varias() {
        selecionar(ui.ctx(), id, &mudadas);
    } else {
        let tirados = edicao.texto.chars().count() - novo.chars().count();
        let cursor = letras.start.saturating_sub(tirados).max(mudadas.start);
        selecionar(ui.ctx(), id, &(cursor..cursor));
    }
    edicao.texto = Cow::Owned(novo);
}

/// Page Up e Page Down, que o campo do egui não conhece: o cursor anda uma tela de linhas,
/// na mesma coluna, e Shift estende a seleção. Devolve onde ele parou, em bytes.
fn paginar(ui: &Ui, id: Id, texto: &str, linhas: usize) -> Option<usize> {
    if !ui.memory(|m| m.has_focus(id)) {
        return None;
    }
    let apertou = |tecla| {
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::SHIFT, tecla) {
                Some(true)
            } else {
                i.consume_key(Modifiers::NONE, tecla).then_some(false)
            }
        })
    };
    let (estende, desce) = match (apertou(Key::PageUp), apertou(Key::PageDown)) {
        (Some(estende), _) => (estende, false),
        (None, Some(estende)) => (estende, true),
        (None, None) => return None,
    };
    let mut estado = TextEditState::load(ui.ctx(), id).unwrap_or_default();
    let mut faixa = estado.cursor.char_range().unwrap_or_default();
    let antes = texto.get(..byte_da_letra(texto, faixa.primary.index.0)).unwrap_or_default();
    let atual = antes.matches('\n').count() + 1;
    let coluna = antes.rsplit('\n').next().unwrap_or_default().chars().count();
    let inicio = inicio_da_linha(texto, if desce { atual + linhas } else { atual.saturating_sub(linhas) });
    let da_linha = texto.get(inicio..).and_then(|t| t.split('\n').next()).unwrap_or_default();
    let byte = inicio + byte_da_letra(da_linha, coluna);
    faixa.primary = CCursor::new(CharIndex(letras_ate(texto, byte)));
    if !estende {
        faixa.secondary = faixa.primary;
    }
    estado.cursor.set_char_range(Some(faixa));
    estado.store(ui.ctx(), id);
    Some(byte)
}

// ── As cores ─────────────────────────────────────────────────────────────────

/// De que a pintura depende, além do texto.
#[derive(PartialEq)]
struct Chave {
    arquivo: PathBuf,
    escuro: bool,
    /// O que se localiza e qual ocorrência está em questão.
    localizar: Option<(Consulta, usize)>,
}

/// O texto já colorido, refeito só quando algo muda.
#[derive(Default)]
pub struct Pintura {
    chave: Option<Chave>,
    achadas: Vec<Range<usize>>,
    job: LayoutJob,
}

impl Pintura {
    pub fn achadas(&self) -> &[Range<usize>] {
        &self.achadas
    }

    pub fn preparar(&mut self, texto: &str, caminho: &Path, t: &Tokens, localizar: Option<(&Consulta, usize)>) {
        let procurado = localizar.map(|(consulta, marcada)| (consulta.clone(), marcada));
        let chave = Some(Chave { arquivo: caminho.to_path_buf(), escuro: t.escuro, localizar: procurado });
        if self.chave == chave && self.job.text == texto {
            return;
        }
        self.achadas = localizar.map(|(consulta, _)| consulta.ocorrencias(texto)).unwrap_or_default();
        let trechos = Linguagem::de(caminho).map(|l| sintaxe::analisar(l, texto)).unwrap_or_default();
        let marcada = localizar.map(|(_, marcada)| marcada);
        let formato = |tipo: Option<_>, achada: Option<usize>| {
            let mut formato = TextFormat::simple(mono(TAMANHO), tipo.map_or(t.texto, |tipo| t.sintaxe(tipo)));
            if achada.is_some() {
                formato.background = t.achado;
                if achada == marcada {
                    formato.underline = egui::Stroke::new(2.0, t.destaque_texto);
                }
            }
            formato
        };
        self.job = LayoutJob { keep_trailing_whitespace: true, ..LayoutJob::default() };
        // Um arquivo vazio também precisa da altura de uma linha.
        self.job.append("", 0.0, formato(None, None));
        for (faixa, tipo, achada) in sintaxe::pedacos(texto.len(), &trechos, &self.achadas) {
            self.job.append(texto.get(faixa).unwrap_or_default(), 0.0, formato(tipo, achada));
        }
        self.chave = chave;
    }
}

// ── A tela ───────────────────────────────────────────────────────────────────

/// Onde o cursor está, a linguagem e como sair do texto pelo teclado.
pub fn situacao(ctx: &Context, id: Id, documento: &Documento, aberto: &TextoAberto) -> String {
    let texto = aberto.texto();
    let antes = texto.get(..cursor(ctx, id, texto)).unwrap_or_default();
    let linha = antes.matches('\n').count() + 1;
    let coluna = antes.rsplit('\n').next().unwrap_or_default().chars().count() + 1;
    let linguagem = Linguagem::de(&documento.caminho).map_or("Texto", Linguagem::rotulo);
    format!("Linha {linha}, coluna {coluna}  ·  {linguagem}  ·  Esc e depois Tab saem do texto")
}

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>, id: Id, documento: &Documento, aberto: &TextoAberto) {
    let t = Tokens::de(ui.ctx());
    let caminho = documento.caminho.as_path();
    let (altura, letra) = ui.fonts_mut(|f| (f.row_height(&mono(TAMANHO)), f.glyph_width(&mono(TAMANHO), '0')));
    let inteiro = ui.available_rect_before_wrap();
    ui.painter().rect_filled(inteiro, 0.0, t.campo);
    let linhas = aberto.texto().matches('\n').count() + 1;
    let dos_numeros = linhas.max(1_000).ilog10() as f32 * letra + letra + 22.0;
    let (margem, corpo) = inteiro.split_left_right_at_x(inteiro.left() + dos_numeros);

    let mut edicao = Edicao { texto: aberto.texto().into(), recuo: recuo_do_arquivo(aberto.texto()) };
    tab_nas_linhas(ui, id, &mut edicao);

    let mut area = ScrollArea::both().id_salt(id).auto_shrink(false);
    let visao = &mut cena.visao.editor;
    let mut ver = paginar(ui, id, &edicao.texto, ((corpo.height() / altura) as usize).saturating_sub(2).max(1));
    if let Some((_, destino)) = visao.destino.take_if(|(arquivo, _)| arquivo == caminho) {
        let texto = aberto.texto();
        if !matches!(destino, Destino::Faixa(_)) {
            visao.foco = Some(Foco::Texto);
        }
        let faixa = match destino {
            // Um arquivo recém-aberto começa do começo; o egui poria o cursor no fim.
            Destino::OndeEstava => (!tem_cursor(ui.ctx(), id)).then_some(0..0),
            Destino::Linha(linha) => Some(inicio_da_linha(texto, linha)).map(|inicio| inicio..inicio),
            Destino::Faixa(faixa) => Some(faixa),
        };
        if let Some(faixa) = faixa {
            selecionar(ui.ctx(), id, &(letras_ate(texto, faixa.start)..letras_ate(texto, faixa.end)));
            ver = Some(faixa.start);
        }
    }
    if let Some(byte) = ver {
        let antes = edicao.texto.get(..byte).unwrap_or_default();
        let x = antes.rsplit('\n').next().unwrap_or_default().chars().count() as f32 * letra;
        let y = antes.matches('\n').count() as f32 * altura;
        let longe = x + 10.0 * letra > corpo.width();
        area = area.vertical_scroll_offset((y - corpo.height() / 2.0).max(0.0)).horizontal_scroll_offset(if longe {
            x - corpo.width() / 2.0
        } else {
            0.0
        });
    }
    if visao.tomar_foco(ui, Foco::Texto) {
        ui.memory_mut(|m| m.request_focus(id));
    }

    let super::VisaoDoEditor { pintura, localizar, .. } = visao;
    let localizar = localizar.as_ref().map(|l| (&l.consulta, l.marcada));
    let mut layouter = |ui: &Ui, texto: &dyn TextBuffer, _: f32| {
        pintura.preparar(texto.as_str(), caminho, &t, localizar);
        ui.fonts_mut(|f| f.layout_job(pintura.job.clone()))
    };
    let saida = ui
        .scope_builder(UiBuilder::new().max_rect(corpo), |ui| {
            area.show(ui, |ui| {
                let faixa_do_cursor = ui.painter().add(Shape::Noop);
                let visivel = ui.clip_rect();
                let saida = TextEdit::multiline(&mut edicao)
                    .id(id)
                    .font(mono(TAMANHO))
                    .lock_focus(true)
                    .frame(Frame::NONE)
                    .margin(Margin { left: 4, right: 24, top: 6, bottom: 24 })
                    .desired_width(f32::INFINITY)
                    .min_size(vec2(0.0, corpo.height()))
                    .layouter(&mut layouter)
                    .show(ui);
                let linha = saida.state.cursor.range(&saida.galley).map(|c| {
                    let da_linha = saida.galley.pos_from_cursor(c.primary);
                    let y = saida.galley_pos.y + da_linha.top();
                    Rect::from_min_max(pos2(visivel.left(), y), pos2(visivel.right(), y + altura))
                });
                if let Some(linha) = linha {
                    ui.painter().set(faixa_do_cursor, Shape::rect_filled(linha, 0.0, t.sobre));
                }
                (saida, linha)
            })
            .inner
        })
        .inner;
    let (saida, linha_do_cursor) = saida;
    let nome = format!("Texto de {}", caminho.display());
    ui.ctx().accesskit_node_builder(id, |no| no.set_label(nome));

    let pintor = ui.painter_at(margem);
    for (i, linha) in saida.galley.rows.iter().enumerate() {
        let y = saida.galley_pos.y + linha.pos.y;
        if y + altura < margem.top() {
            continue;
        }
        if y > margem.bottom() {
            break;
        }
        let atual = linha_do_cursor.is_some_and(|l| (l.top() - y).abs() < 1.0);
        let cor = if atual { t.texto } else { t.texto_fraco };
        let onde = pos2(margem.right() - 12.0, y);
        pintor.text(onde, Align2::RIGHT_TOP, i + 1, mono(TAMANHO), cor);
    }

    if let Cow::Owned(novo) = edicao.texto {
        cena.pedir(Intencao::Escrever(documento.caminho.clone(), novo));
    }
}

fn inicio_da_linha(texto: &str, linha: usize) -> usize {
    match linha.checked_sub(2) {
        None => 0,
        // Depois da última, vale a última.
        Some(quebra) => {
            let mut quebras = texto.match_indices('\n').map(|(i, _)| i + 1);
            quebras.nth(quebra).or_else(|| texto.rfind('\n').map(|i| i + 1)).unwrap_or(0)
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn recuar_e_desfazer_o_recuo_valem_para_as_linhas_inteiras_da_selecao() {
        let texto = "é\n    b\n\nc\nd";
        // Do meio da primeira linha até o começo de `d`, que fica de fora.
        let (recuado, selecao) = recuar(texto, &(1..11), "    ", false);
        assert_eq!(recuado, "    é\n        b\n\n    c\nd");
        assert_eq!(recuado.chars().skip(selecao.start).take(selecao.len()).last(), Some('c'));
        let (volta, _) = recuar(&recuado, &selecao, "    ", true);
        assert_eq!(volta, texto);
        assert_eq!(recuar("  a\n\tb", &(0..6), "    ", true).0, "a\nb", "tira o que houver");
        assert_eq!(recuar("", &(0..0), "    ", true), (String::new(), 0..0));
    }

    #[test]
    fn enter_repete_o_recuo_e_tab_usa_o_do_arquivo() {
        let mut edicao = Edicao { texto: "a\n  é".into(), recuo: recuo_do_arquivo("a\n  é") };
        assert_eq!(edicao.insert_text("\n", CharIndex(5)), 3);
        assert_eq!(edicao.insert_text("\t", CharIndex(8)), 2);
        assert_eq!(edicao.insert_text("x\r\ny", CharIndex(10)), 3);
        assert_eq!(edicao.as_str(), "a\n  é\n    x\ny");
        assert_eq!(recuo_do_arquivo("a\n\tb"), "\t");
        assert_eq!(recuo_do_arquivo("sem recuo"), "    ");
    }

    #[test]
    fn ir_para_uma_linha_que_nao_existe_vai_para_a_ultima() {
        let texto = "um\ndois\ntrês";
        assert_eq!([0, 1, 2, 3, 99].map(|l| inicio_da_linha(texto, l)), [0, 0, 3, 8, 8]);
        assert_eq!(inicio_da_linha("", 5), 0);
    }
}
