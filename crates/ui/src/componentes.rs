//! As peças da interface. Cada uma já traz o que as regras pedem: nome acessível,
//! foco visível, resposta ao toque e, quando desabilitada, o motivo.

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Response, RichText, Role, Sense, Stroke, Ui, Vec2,
    WidgetInfo, vec2,
};
use ppgs_aplicacao::EspecComando;
use ppgs_dominio::Estado;

use crate::icones;
use crate::tema::{RAIO, RAIO_CARTAO, Tokens, Toque, foco, forte, media, mono, normal};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Estilo {
    /// A ação principal da tela: no máximo uma por cartão.
    Principal,
    Contorno,
    /// Só texto e ícone, para barras.
    Plano,
    /// Confirma algo que não tem volta.
    Perigo,
}

/// Um controle desabilitado continua alcançável pelo teclado, para que o motivo
/// chegue a quem não usa o mouse.
fn sentido(motivo: Option<&str>) -> Sense {
    if motivo.is_none() { Sense::click() } else { Sense::focusable_noninteractive() }
}

/// Nome, papel e dica de um controle; devolve a resposta pronta para uso.
fn descrever(
    ui: &Ui,
    resposta: Response,
    info: impl Fn() -> WidgetInfo,
    dica: Option<&str>,
    motivo: Option<&str>,
) -> Response {
    resposta.widget_info(info);
    if let Some(motivo) = motivo {
        ui.ctx().accesskit_node_builder(resposta.id, |no| no.set_description(motivo));
        if resposta.has_focus() {
            resposta.show_tooltip_text(motivo);
        }
        return resposta.on_hover_text(motivo).on_hover_cursor(egui::CursorIcon::NotAllowed);
    }
    match dica {
        Some(dica) => resposta.on_hover_text(dica),
        None => resposta,
    }
}

pub fn botao(ui: &mut Ui, icone: Option<&str>, texto: &str, estilo: Estilo, motivo: Option<&str>) -> Response {
    let t = Tokens::de(ui.ctx());
    let (borda, frente) = match (estilo, motivo) {
        (_, Some(_)) => (if estilo == Estilo::Plano { Color32::TRANSPARENT } else { t.borda }, t.texto_fraco),
        (Estilo::Principal | Estilo::Perigo, _) => (Color32::TRANSPARENT, t.no_destaque),
        (Estilo::Contorno, _) => (t.icone, t.texto),
        (Estilo::Plano, _) => (Color32::TRANSPARENT, t.texto),
    };
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), media(13.0), frente);
    let do_icone = if icone.is_some() { 16.0 + 7.0 } else { 0.0 };
    let margem = if estilo == Estilo::Plano { 9.0 } else { 14.0 };
    let tamanho = vec2(galeria.size().x + do_icone + 2.0 * margem, 30.0);
    let (rect, resposta) = ui.allocate_exact_size(tamanho, sentido(motivo));
    let toque = Toque::acompanhar(ui, &resposta);
    let raio = if estilo == Estilo::Plano { RAIO } else { 15 };
    let fundo = match estilo {
        _ if motivo.is_some() => Color32::TRANSPARENT,
        Estilo::Principal => toque.misturar(t.destaque, t.destaque.lerp_to_gamma(t.texto, 0.1), t.destaque_texto),
        Estilo::Perigo => toque.misturar(t.perigo, t.perigo.lerp_to_gamma(t.texto, 0.1), t.perigo),
        Estilo::Contorno | Estilo::Plano => toque.misturar(Color32::TRANSPARENT, t.sobre, t.pressionado),
    };
    let traco = Stroke::new(1.0, borda);
    ui.painter().rect(rect, CornerRadius::same(raio), fundo, traco, egui::StrokeKind::Inside);
    let mut x = rect.left() + margem;
    if let Some(icone) = icone {
        let centro = egui::pos2(x + 8.0, rect.center().y) + toque.deslocamento();
        icones::pintar(ui, icone, centro, 16.0, frente);
        x += do_icone;
    }
    let posicao = egui::pos2(x, rect.center().y - galeria.size().y / 2.0) + toque.deslocamento();
    ui.painter().galley(posicao, galeria, frente);
    foco(ui, &resposta, raio);
    let info = || WidgetInfo::labeled(Role::Button, motivo.is_none(), texto);
    descrever(ui, resposta, info, None, motivo)
}

/// Um botão só com ícone: o nome aparece na dica e para leitores de tela.
pub fn botao_de_icone(
    ui: &mut Ui,
    icone: &str,
    nome: &str,
    dica: &str,
    marcado: bool,
    motivo: Option<&str>,
) -> Response {
    let t = Tokens::de(ui.ctx());
    let (rect, resposta) = ui.allocate_exact_size(Vec2::splat(30.0), sentido(motivo));
    let toque = Toque::acompanhar(ui, &resposta);
    if motivo.is_none() {
        toque.fundo(ui, rect, RAIO, marcado);
    }
    let cor = match (motivo, marcado) {
        (Some(_), _) => t.texto_fraco.gamma_multiply(0.6),
        (None, true) => t.destaque_texto,
        (None, false) => t.icone,
    };
    icones::pintar(ui, icone, rect.center() + toque.deslocamento(), 17.0, cor);
    foco(ui, &resposta, RAIO);
    let info = || WidgetInfo::selected(Role::Button, motivo.is_none(), marcado, nome);
    descrever(ui, resposta, info, Some(dica), motivo)
}

/// A dica de um comando: o rótulo e o atalho.
pub fn dica(espec: &EspecComando) -> String {
    match espec.atalho {
        Some(atalho) => format!("{} ({})", espec.rotulo, atalho.rotulo()),
        None => espec.rotulo.to_owned(),
    }
}

/// Uma caixa de marcar com o texto ao lado; os dois são clicáveis.
pub fn caixa(ui: &mut Ui, marcada: bool, texto: &str, motivo: Option<&str>) -> Response {
    const LADO: f32 = 17.0;
    let t = Tokens::de(ui.ctx());
    let frente = if motivo.is_some() { t.texto_fraco } else { t.texto };
    let largura = (ui.available_width() - LADO - 20.0).max(60.0);
    let galeria = ui.painter().layout(texto.to_owned(), normal(13.0), frente, largura);
    let tamanho = vec2(galeria.size().x + LADO + 20.0, galeria.size().y.max(LADO) + 10.0);
    let (rect, resposta) = ui.allocate_exact_size(tamanho, sentido(motivo));
    let toque = Toque::acompanhar(ui, &resposta);
    if motivo.is_none() {
        toque.fundo(ui, rect, RAIO, false);
    }
    let quadrado =
        egui::Rect::from_center_size(egui::pos2(rect.left() + 5.0 + LADO / 2.0, rect.center().y), Vec2::splat(LADO));
    let (fundo, borda) = match (marcada, motivo) {
        (true, None) => (t.destaque, t.destaque),
        (_, Some(_)) => (Color32::TRANSPARENT, t.borda),
        (false, None) => (t.campo, t.icone),
    };
    ui.painter().rect(quadrado, CornerRadius::same(4), fundo, Stroke::new(1.0, borda), egui::StrokeKind::Inside);
    if marcada {
        let tinta = if motivo.is_some() { t.texto_fraco } else { t.no_destaque };
        icones::pintar(ui, "check", quadrado.center(), 13.0, tinta);
    }
    ui.painter().galley(egui::pos2(quadrado.right() + 9.0, rect.center().y - galeria.size().y / 2.0), galeria, frente);
    foco(ui, &resposta, RAIO);
    let info = || WidgetInfo::selected(Role::CheckBox, motivo.is_none(), marcada, texto);
    descrever(ui, resposta, info, None, motivo)
}

/// A moldura de um campo em que se escreve.
pub fn moldura_de_campo(ui: &Ui) -> Frame {
    let t = Tokens::de(ui.ctx());
    Frame::new()
        .fill(t.campo)
        .stroke(Stroke::new(1.0, t.texto_fraco))
        .corner_radius(CornerRadius::same(RAIO))
        .inner_margin(Margin::symmetric(10, 7))
}

/// Um campo de texto com moldura. Devolve a resposta e se Enter foi apertado nele.
pub fn campo(ui: &mut Ui, texto: &mut String, nome: &str, sugestao: &str) -> (Response, bool) {
    emoldurado(ui, egui::TextEdit::singleline(texto), nome, sugestao)
}

/// Um campo que não mostra nem deixa copiar o que se digita.
pub fn campo_de_senha(ui: &mut Ui, texto: &mut String, nome: &str) -> (Response, bool) {
    let (resposta, enter) = emoldurado(ui, egui::TextEdit::singleline(texto).password(true), nome, "");
    // O histórico de desfazer guardaria cópias da senha.
    if let Some(mut estado) = egui::text_edit::TextEditState::load(ui.ctx(), resposta.id) {
        estado.clear_undoer();
        estado.store(ui.ctx(), resposta.id);
    }
    (resposta, enter)
}

/// Um campo de várias linhas, em que Enter pula de linha. Passando do dobro das linhas, rola.
pub fn campo_longo(ui: &mut Ui, texto: &mut String, nome: &str, sugestao: &str, linhas: u8) {
    let altura = f32::from(linhas) * 2.0 * ui.text_style_height(&egui::TextStyle::Monospace) + 16.0;
    egui::ScrollArea::vertical().id_salt(nome).max_height(altura).show(ui, |ui| {
        emoldurado(
            ui,
            egui::TextEdit::multiline(texto).code_editor().lock_focus(false).desired_rows(linhas.into()),
            nome,
            sugestao,
        );
    });
}

fn emoldurado(ui: &mut Ui, edicao: egui::TextEdit<'_>, nome: &str, sugestao: &str) -> (Response, bool) {
    let t = Tokens::de(ui.ctx());
    let moldura = moldura_de_campo(ui);
    let resposta = ui.add(
        edicao.frame(moldura).hint_text(RichText::new(sugestao).color(t.texto_fraco)).desired_width(f32::INFINITY),
    );
    ui.ctx().accesskit_node_builder(resposta.id, |no| no.set_label(nome));
    let enter = resposta.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    (resposta, enter)
}

/// O que uma linha clicável mostra.
pub struct Linha<'a> {
    pub icone: &'a str,
    pub cor: Color32,
    pub texto: &'a str,
    /// À direita, discreto.
    pub nota: &'a str,
    pub marcada: bool,
    pub motivo: Option<&'a str>,
}

/// Uma linha da largura toda: painel de ações e paleta.
pub fn linha(ui: &mut Ui, dados: &Linha<'_>) -> Response {
    let t = Tokens::de(ui.ctx());
    let (rect, resposta) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), sentido(dados.motivo));
    let toque = Toque::acompanhar(ui, &resposta);
    if dados.motivo.is_none() || dados.marcada {
        toque.fundo(ui, rect, RAIO, dados.marcada);
    }
    let (tinta, frente) =
        if dados.motivo.is_some() { (t.texto_fraco.gamma_multiply(0.6), t.texto_fraco) } else { (dados.cor, t.texto) };
    let meio = rect.center().y;
    icones::pintar(ui, dados.icone, egui::pos2(rect.left() + 19.0, meio) + toque.deslocamento(), 18.0, tinta);
    let inicio = egui::pos2(rect.left() + 40.0, meio) + toque.deslocamento();
    let fim = egui::pos2(rect.right() - 10.0, meio);
    let nota = ui.painter().text(fim, Align2::RIGHT_CENTER, dados.nota, normal(11.0), t.texto_fraco);
    // Num painel estreito, é o rótulo que encurta, sem passar por cima da nota.
    let mut job = LayoutJob::simple_singleline(dados.texto.to_owned(), normal(13.5), frente);
    job.wrap = TextWrapping::truncate_at_width(nota.left() - inicio.x - 8.0);
    let galeria = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(inicio - vec2(0.0, galeria.size().y / 2.0), galeria, frente);
    foco(ui, &resposta, RAIO);
    let info = || WidgetInfo::selected(Role::Button, dados.motivo.is_none(), dados.marcada, dados.texto);
    descrever(ui, resposta, info, None, dados.motivo)
}

/// Uma linha que mostra ou esconde as que vêm abaixo dela.
pub fn linha_que_abre(ui: &mut Ui, icone: &str, cor: Color32, texto: &str, aberta: bool) -> Response {
    let resposta = linha(ui, &Linha { icone, cor, texto, nota: "", marcada: false, motivo: None });
    let seta = if aberta { "chevron-up" } else { "chevron-down" };
    let centro = egui::pos2(resposta.rect.right() - 18.0, resposta.rect.center().y);
    icones::pintar(ui, seta, centro, 16.0, Tokens::de(ui.ctx()).icone);
    ui.ctx().accesskit_node_builder(resposta.id, |no| no.set_expanded(aberta));
    resposta
}

/// Um arquivo em uma lista, com o nome em destaque e a pasta depois, discreta: é ela que
/// encurta.
pub struct LinhaDeArquivo<'a> {
    /// O desenho e quanto ele entra, numa árvore.
    pub icone: Option<(&'a str, f32)>,
    pub nome: &'a str,
    pub pasta: &'a str,
    /// À direita, com a cor dela.
    pub nota: (&'a str, Color32),
    pub aberto: bool,
    /// O nome para leitores de tela e a dica: muitos arquivos têm o mesmo nome.
    pub descricao: &'a str,
}

pub fn linha_de_arquivo(ui: &mut Ui, largura: f32, dados: &LinhaDeArquivo<'_>) -> Response {
    let t = Tokens::de(ui.ctx());
    let (rect, resposta) = ui.allocate_exact_size(vec2(largura, 30.0), Sense::click());
    let toque = Toque::acompanhar(ui, &resposta);
    toque.fundo(ui, rect, RAIO, dados.aberto);
    let meio = rect.center().y;
    let (nota, cor) = dados.nota;
    let nota = ui.painter().text(egui::pos2(rect.right() - 8.0, meio), Align2::RIGHT_CENTER, nota, normal(11.0), cor);
    let mut x = rect.left() + 8.0;
    if let Some((icone, recuo)) = dados.icone {
        x += recuo;
        icones::pintar(ui, icone, egui::pos2(x + 8.0, meio) + toque.deslocamento(), 15.0, t.icone);
        x += 23.0;
    }
    let formato = |tamanho, color: Color32| TextFormat { font_id: normal(tamanho), color, ..Default::default() };
    let mut job = LayoutJob::default();
    job.append(dados.nome, 0.0, formato(13.0, t.texto));
    job.append(dados.pasta, 8.0, formato(11.0, t.texto_fraco));
    job.wrap = TextWrapping::truncate_at_width((nota.left() - x - 10.0).max(0.0));
    let galeria = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(egui::pos2(x, meio - galeria.size().y / 2.0) + toque.deslocamento(), galeria, t.texto);
    foco(ui, &resposta, RAIO);
    let info = || WidgetInfo::selected(Role::Button, true, dados.aberto, dados.descricao);
    descrever(ui, resposta, info, Some(dados.descricao), None)
}

/// Uma aba que se pode fechar.
pub struct DadosDaAba<'a> {
    pub icone: (&'a str, Color32),
    pub nome: &'a str,
    /// O nome para leitores de tela.
    pub descricao: &'a str,
    pub ativa: bool,
    /// A cor do que está embaixo: a aba ativa se junta a ele.
    pub corpo: Color32,
    /// A cor da faixa em que ela está.
    pub faixa: Color32,
    pub dica_de_fechar: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NaAba {
    Nada,
    Abrir,
    Fechar,
}

pub fn aba(ui: &mut Ui, dados: &DadosDaAba<'_>) -> NaAba {
    let t = Tokens::de(ui.ctx());
    let cor = if dados.ativa { t.texto } else { t.texto_suave };
    let galeria = ui.painter().layout_no_wrap(dados.nome.to_owned(), media(13.0), cor);
    let (rect, resposta) = ui.allocate_exact_size(vec2(galeria.size().x + 72.0, 36.0), Sense::click());
    let cantos = CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 };
    let toque = Toque::acompanhar(ui, &resposta);
    let fundo = if dados.ativa { dados.corpo } else { toque.misturar(dados.faixa, t.sobre, t.pressionado) };
    // A aba ativa desce até encostar no que está embaixo.
    ui.painter().rect_filled(egui::Rect::from_min_max(rect.min, rect.max + vec2(0.0, 4.0)), cantos, fundo);
    let meio = rect.center().y;
    icones::pintar(ui, dados.icone.0, egui::pos2(rect.left() + 19.0, meio), 15.0, dados.icone.1);
    ui.painter().galley(egui::pos2(rect.left() + 34.0, meio - galeria.size().y / 2.0), galeria, cor);
    foco(ui, &resposta, 8);
    resposta.widget_info(|| WidgetInfo::selected(Role::Tab, true, dados.ativa, dados.descricao));

    let rect_x = egui::Rect::from_center_size(egui::pos2(rect.right() - 18.0, meio), Vec2::splat(22.0));
    let fechar = ui.interact(rect_x, resposta.id.with("fechar"), Sense::click());
    Toque::acompanhar(ui, &fechar).fundo(ui, rect_x, 5, false);
    icones::pintar(ui, "x", rect_x.center(), 13.0, t.icone);
    foco(ui, &fechar, 5);
    let nome = format!("Fechar a aba {}", dados.nome);
    fechar.widget_info(|| WidgetInfo::labeled(Role::Button, true, &nome));

    if fechar.on_hover_text(dados.dica_de_fechar).clicked() || resposta.middle_clicked() {
        NaAba::Fechar
    } else if resposta.clicked() {
        NaAba::Abrir
    } else {
        NaAba::Nada
    }
}

pub fn cartao<R>(ui: &mut Ui, marcado: bool, conteudo: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let t = Tokens::de(ui.ctx());
    // A borda de destaque é mais grossa; a margem compensa, para nada mudar de lugar.
    let (traco, margem) =
        if marcado { (Stroke::new(2.0, t.destaque_texto), 15) } else { (Stroke::new(1.0, t.borda), 16) };
    Frame::new()
        .fill(t.cartao)
        .stroke(traco)
        .corner_radius(CornerRadius::same(RAIO_CARTAO))
        .inner_margin(Margin::same(margem))
        .show(ui, conteudo)
}

/// Uma etiqueta curta. A cor reforça o texto, nunca o substitui.
pub fn selo(ui: &mut Ui, texto: &str, cor: Color32) {
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), media(11.0), cor);
    let (rect, resposta) = ui.allocate_exact_size(galeria.size() + vec2(16.0, 6.0), Sense::hover());
    let traco = Stroke::new(1.0, cor.gamma_multiply(0.45));
    ui.painter().rect_stroke(rect, CornerRadius::same(9), traco, egui::StrokeKind::Inside);
    ui.painter().galley(rect.center() - galeria.size() / 2.0, galeria, cor);
    resposta.widget_info(|| WidgetInfo::labeled(Role::Label, true, texto));
}

pub fn icone_do_estado(estado: Estado) -> &'static str {
    match estado {
        Estado::Criando | Estado::Parando => "loader-circle",
        Estado::Executando => "circle-check",
        Estado::Parada => "circle-stop",
        Estado::Falhou { .. } => "circle-x",
    }
}

/// O estado por extenso, com o código de saída quando ele explica a falha.
pub fn texto_do_estado(estado: Estado) -> String {
    match estado {
        Estado::Falhou { codigo } => format!("{} (código {codigo})", estado.rotulo()),
        _ => estado.rotulo().to_owned(),
    }
}

/// O mesmo para um projeto na máquina: ele é iniciado, e não criado como um sandbox.
pub fn texto_do_projeto(estado: Estado) -> String {
    match estado {
        Estado::Criando => "Iniciando".into(),
        Estado::Parada => "Parado".into(),
        _ => texto_do_estado(estado),
    }
}

pub fn estado(ui: &mut Ui, estado: Estado) {
    com_icone(ui, estado, texto_do_estado(estado));
}

pub fn estado_do_projeto(ui: &mut Ui, estado: Estado) {
    com_icone(ui, estado, texto_do_projeto(estado));
}

fn com_icone(ui: &mut Ui, estado: Estado, texto: String) {
    let cor = Tokens::de(ui.ctx()).estado(estado);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        icones::mostrar(ui, icone_do_estado(estado), 14.0, cor);
        ui.label(RichText::new(texto).font(media(12.0)).color(cor));
    });
}

pub fn titulo(ui: &mut Ui, texto: &str, tamanho: f32) {
    let resposta = ui.label(RichText::new(texto).font(forte(tamanho)));
    ui.ctx().accesskit_node_builder(resposta.id, |no| {
        // Um título, ao contrário de um texto comum, é lido pelo nome e não pelo valor.
        no.set_role(egui::accesskit::Role::Heading);
        no.set_label(texto);
    });
}

pub fn suave(ui: &mut Ui, texto: &str) {
    let cor = Tokens::de(ui.ctx()).texto_suave;
    ui.add(egui::Label::new(RichText::new(texto).color(cor)).wrap());
}

/// Um caminho, comando ou variável, que se pode selecionar e copiar.
pub fn caminho(ui: &mut Ui, texto: &str) {
    let cor = Tokens::de(ui.ctx()).texto_suave;
    ui.add(egui::Label::new(RichText::new(texto).font(mono(11.5)).color(cor)).wrap().selectable(true));
}

/// Algo a que prestar atenção antes de seguir.
pub fn alerta(ui: &mut Ui, texto: &str) {
    let cor = Tokens::de(ui.ctx()).alerta;
    ui.horizontal_top(|ui| {
        icones::mostrar(ui, "triangle-alert", 16.0, cor);
        ui.add(egui::Label::new(RichText::new(texto).color(cor)).wrap());
    });
}

/// Quanto de um trabalho já foi feito, de 0 a 1, com a etapa atual por extenso.
pub fn progresso(ui: &mut Ui, fracao: f32, etapa: &str) {
    const ALTURA: f32 = 8.0;
    let t = Tokens::de(ui.ctx());
    let fracao = fracao.clamp(0.0, 1.0);
    let (rect, resposta) = ui.allocate_exact_size(vec2(ui.available_width(), ALTURA), Sense::hover());
    let cheio = ui.ctx().animate_value_with_time(resposta.id, fracao, 0.2);
    let raio = CornerRadius::same(4);
    ui.painter().rect(rect, raio, t.pressionado, Stroke::new(1.0, t.texto_fraco), egui::StrokeKind::Inside);
    let feito = egui::Rect::from_min_size(rect.min, vec2(rect.width() * cheio, ALTURA));
    ui.painter().rect_filled(feito, raio, t.destaque);
    let porcento = format!("{:.0}%", fracao * 100.0);
    resposta.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, format!("{etapa}: {porcento}")));
    ui.ctx().accesskit_node_builder(resposta.id, |no| {
        no.set_numeric_value(f64::from(fracao * 100.0));
        no.set_min_numeric_value(0.0);
        no.set_max_numeric_value(100.0);
    });
    ui.horizontal(|ui| {
        suave(ui, etapa);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(porcento).font(media(12.0)).color(t.texto_suave));
        });
    });
}

/// O título pequeno de uma seção.
pub fn legenda(ui: &mut Ui, texto: &str) {
    let cor = Tokens::de(ui.ctx()).texto_fraco;
    ui.label(RichText::new(texto.to_uppercase()).font(forte(10.5)).color(cor).extra_letter_spacing(0.6));
}

pub fn vazio(ui: &mut Ui, icone: &str, texto: &str, explicacao: &str) {
    ui.add_space(48.0);
    ui.vertical_centered(|ui| {
        ui.set_max_width(440.0);
        icones::mostrar(ui, icone, 36.0, Tokens::de(ui.ctx()).texto_fraco);
        ui.add_space(8.0);
        titulo(ui, texto, 16.0);
        suave(ui, explicacao);
    });
}

/// Um campo de busca arredondado.
pub fn busca(ui: &mut Ui, texto: &mut String, sugestao: &str, largura: f32) -> Response {
    let t = Tokens::de(ui.ctx());
    Frame::new()
        .fill(t.campo)
        .stroke(Stroke::new(1.0, t.borda))
        .corner_radius(CornerRadius::same(15))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(vec2(largura, 20.0), Layout::left_to_right(Align::Center), |ui| {
                icones::mostrar(ui, "search", 15.0, t.icone);
                let campo = egui::TextEdit::singleline(texto)
                    .frame(Frame::NONE)
                    .margin(Margin::ZERO)
                    .align(Align2::LEFT_CENTER)
                    .hint_text(RichText::new(sugestao).color(t.texto_fraco))
                    .desired_width(ui.available_width());
                let resposta = ui.add(campo);
                ui.ctx().accesskit_node_builder(resposta.id, |no| no.set_label(sugestao));
                resposta
            })
            .inner
        })
        .inner
}

/// Uma escolha entre poucas, sempre visíveis.
pub fn escolha<T: PartialEq + Copy>(ui: &mut Ui, valor: &mut T, opcoes: &[(T, &str)]) {
    escolha_com_motivo(ui, valor, opcoes, None);
}

pub fn escolha_com_motivo<T: PartialEq + Copy>(ui: &mut Ui, valor: &mut T, opcoes: &[(T, &str)], motivo: Option<&str>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (esta, texto) in opcoes {
            if opcao(ui, valor == esta, texto, motivo).clicked() {
                *valor = *esta;
            }
        }
    });
}

/// Uma das opções de uma escolha, para quando cada uma tem o próprio motivo.
pub fn opcao(ui: &mut Ui, marcada: bool, texto: &str, motivo: Option<&str>) -> Response {
    let t = Tokens::de(ui.ctx());
    let cor = match (motivo, marcada) {
        (Some(_), _) => t.texto_fraco,
        (None, true) => t.destaque_texto,
        (None, false) => t.texto_suave,
    };
    let galeria = ui.painter().layout_no_wrap(texto.to_owned(), media(12.0), cor);
    let (rect, resposta) = ui.allocate_exact_size(vec2(galeria.size().x + 18.0, 28.0), sentido(motivo));
    let toque = Toque::acompanhar(ui, &resposta);
    if motivo.is_none() || marcada {
        toque.fundo(ui, rect, RAIO, marcada);
    }
    ui.painter().galley(rect.center() - galeria.size() / 2.0, galeria, cor);
    foco(ui, &resposta, RAIO);
    let info = || WidgetInfo::selected(Role::RadioButton, motivo.is_none(), marcada, texto);
    descrever(ui, resposta, info, None, motivo)
}
