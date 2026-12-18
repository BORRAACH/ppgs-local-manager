//! O log de uma instância ou de um projeto na máquina: filtro, busca e "seguir o fim".

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Frame, Layout, Margin, ScrollArea, Ui};
use ppgs_aplicacao::{BufferDeLog, FonteDeLog, IdComando, LinhaDeLog, Nivel};

use crate::app::{Cena, Intencao};
use crate::componentes::{busca, escolha, vazio};
use crate::tema::{Tokens, mono};

/// O que se vê do log: filtro, busca e posição.
#[derive(Default)]
pub struct VisaoDoLog {
    busca: String,
    minimo: Minimo,
    pular_para_o_fim: bool,
    filtradas: Filtradas,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Minimo {
    #[default]
    Tudo,
    Avisos,
    Erros,
}

impl Minimo {
    fn mostra(self, nivel: Nivel) -> bool {
        match self {
            Self::Tudo => true,
            Self::Avisos => nivel != Nivel::Info,
            Self::Erros => nivel == Nivel::Erro,
        }
    }
}

/// Os índices das linhas que passam no filtro, refeitos só quando algo muda.
#[derive(Default)]
struct Filtradas {
    chave: Option<(FonteDeLog, u64, usize, String, Minimo)>,
    indices: Vec<usize>,
}

impl VisaoDoLog {
    pub fn ir_para_o_fim(&mut self) {
        self.pular_para_o_fim = true;
    }

    fn passa(&self, linha: &LinhaDeLog, procurado: &str) -> bool {
        self.minimo.mostra(linha.nivel) && (procurado.is_empty() || linha.texto.to_lowercase().contains(procurado))
    }

    /// O log filtrado, como texto.
    pub fn texto(&self, buffer: &BufferDeLog) -> String {
        let procurado = self.busca.trim().to_lowercase();
        let linhas = buffer.linhas().iter().filter(|l| self.passa(l, &procurado));
        let linha = |l: &LinhaDeLog| match &l.quando {
            Some(quando) => format!("{quando} {}\n", l.texto),
            None => format!("{}\n", l.texto),
        };
        linhas.map(linha).collect()
    }

    fn filtrar(&mut self, fonte: &FonteDeLog, buffer: &BufferDeLog) {
        let procurado = self.busca.trim().to_lowercase();
        let chave = (fonte.clone(), buffer.recebidas(), buffer.linhas().len(), procurado, self.minimo);
        if self.filtradas.chave.as_ref() == Some(&chave) {
            return;
        }
        let passam = buffer.linhas().iter().enumerate().filter(|(_, l)| self.passa(l, &chave.3));
        self.filtradas.indices = passam.map(|(i, _)| i).collect();
        self.filtradas.chave = Some(chave);
    }
}

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    let (Some(sandbox), Some((alvo, _))) = (cena.sessao.ativo(), cena.sessao.selecionada()) else {
        vazio(ui, "scroll-text", "Nenhuma instância selecionada", "Selecione uma instância para ver o log dela.");
        return;
    };
    let t = Tokens::de(ui.ctx());
    Frame::new().fill(t.painel).inner_margin(Margin::symmetric(16, 8)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let nomes: Vec<_> = sandbox.instancias.iter().map(|i| (&i.nome, i.nome.como_str())).collect();
            let mut escolhida = &alvo.nome;
            escolha(ui, &mut escolhida, &nomes);
            if *escolhida != alvo.nome {
                cena.pedir(Intencao::Selecionar(sandbox.referencia(escolhida)));
            }
        });
    });
    let fonte = FonteDeLog::Instancia(alvo.clone());
    corpo(ui, cena, &fonte, "As mensagens aparecem aqui assim que a instância escrever algo.");
}

/// Os filtros e as linhas do log de uma fonte.
pub fn corpo(ui: &mut Ui, cena: &mut Cena<'_>, fonte: &FonteDeLog, se_vazio: &str) {
    let t = Tokens::de(ui.ctx());
    Frame::new().fill(t.painel).inner_margin(Margin::symmetric(16, 8)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let opcoes = [(Minimo::Tudo, "Tudo"), (Minimo::Avisos, "Avisos e erros"), (Minimo::Erros, "Só erros")];
            escolha(ui, &mut cena.visao.log.minimo, &opcoes);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for id in [IdComando::LimparLog, IdComando::CopiarLog, IdComando::SeguirFim] {
                    cena.icone(ui, id, false);
                }
                let largura = (ui.available_width() - 30.0).clamp(80.0, 260.0);
                busca(ui, &mut cena.visao.log.busca, "Buscar no log", largura);
            });
        });
    });
    let Some(buffer) = cena.sessao.log(fonte).filter(|b| !b.linhas().is_empty()) else {
        vazio(ui, "scroll-text", "O log está vazio", se_vazio);
        return;
    };
    let visao = &mut cena.visao.log;
    visao.filtrar(fonte, buffer);
    if visao.filtradas.indices.is_empty() {
        vazio(ui, "search", "Nada passa neste filtro", "Mude a busca ou mostre todos os níveis.");
        return;
    }
    linhas(ui, visao, fonte, buffer);
}

fn linhas(ui: &mut Ui, visao: &mut VisaoDoLog, fonte: &FonteDeLog, buffer: &BufferDeLog) {
    let t = Tokens::de(ui.ctx());
    let indices = &visao.filtradas.indices;
    ui.spacing_mut().item_spacing.y = 1.0;
    let altura = ui.fonts_mut(|f| f.row_height(&mono(12.0))) + 3.0;
    let mut area = ScrollArea::both()
        .id_salt(fonte)
        .auto_shrink(false)
        .stick_to_bottom(true)
        .content_margin(Margin::symmetric(16, 8));
    if std::mem::take(&mut visao.pular_para_o_fim) {
        area = area.vertical_scroll_offset(indices.len() as f32 * (altura + 1.0));
    }
    area.show_rows(ui, altura, indices.len(), |ui, faixa| {
        for linha in indices.get(faixa).unwrap_or_default().iter().filter_map(|i| buffer.linhas().get(*i)) {
            ui.push_id(linha.numero, |ui| ui.add(egui::Label::new(desenhar(&t, linha)).extend().selectable(true)));
        }
    });
}

/// `14:02:31  ERRO  mensagem`: o nível vai escrito, não só na cor.
fn desenhar(t: &Tokens, linha: &LinhaDeLog) -> LayoutJob {
    let formato = |color| TextFormat { font_id: mono(12.0), color, ..Default::default() };
    let mut job = LayoutJob::default();
    // O programa na máquina já escreve a própria hora, se quiser.
    if linha.quando.is_some() {
        job.append(&hora(linha.quando.as_deref()), 0.0, formato(t.texto_fraco));
    }
    let nivel = match linha.nivel {
        Nivel::Info if linha.quando.is_none() => "",
        Nivel::Info => "     ",
        Nivel::Aviso => "AVISO",
        Nivel::Erro => "ERRO ",
    };
    for texto in [nivel, &linha.texto].into_iter().filter(|t| !t.is_empty()) {
        let recuo = if job.text.is_empty() { 0.0 } else { 10.0 };
        job.append(texto, recuo, formato(t.nivel(linha.nivel)));
    }
    job
}

/// A hora local de uma data RFC 3339.
fn hora(quando: Option<&str>) -> String {
    quando
        .and_then(|q| chrono::DateTime::parse_from_rfc3339(q).ok())
        .map_or_else(|| "--:--:--".into(), |d| d.with_timezone(&chrono::Local).format("%H:%M:%S").to_string())
}
