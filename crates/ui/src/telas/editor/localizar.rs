//! A barra que localiza e substitui no arquivo aberto.

use egui::{Key, Ui, vec2};
use ppgs_aplicacao::{Documento, TextoAberto};
use ppgs_dominio::{Consulta, Identificador};

use super::texto::{self, Destino};
use super::{Foco, VisaoDoEditor};
use crate::app::{Cena, Intencao};
use crate::componentes::{Estilo, botao, botao_de_icone, caixa, campo, suave};
use crate::tema::Tokens;

#[derive(Default)]
pub struct Localizar {
    pub consulta: Consulta,
    por: String,
    /// Qual ocorrência está em questão.
    pub marcada: usize,
    /// Levar a tela até ela no próximo quadro.
    mostrar: bool,
    /// A consulta de quando `marcada` foi escolhida.
    vista: Consulta,
}

impl Localizar {
    /// Passa a procurar o que estava selecionado, se algo estava.
    pub fn procurar(&mut self, selecao: Option<String>) {
        if let Some(selecao) = selecao {
            self.consulta.texto = selecao;
        }
    }

    fn andar(&mut self, total: usize, para_tras: bool) {
        let ultima = total.saturating_sub(1);
        self.marcada = match para_tras {
            true => self.marcada.checked_sub(1).unwrap_or(ultima),
            false if self.marcada >= ultima => 0,
            false => self.marcada + 1,
        };
        self.mostrar = true;
    }
}

enum Pedido {
    Andar { para_tras: bool },
    Substituir,
    SubstituirTodas,
    Fechar,
}

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>, projeto: &Identificador, documento: &Documento, aberto: &TextoAberto) {
    let focar = cena.visao.editor.tomar_foco(ui, Foco::Localizar);
    let VisaoDoEditor { localizar, pintura, destino, foco, .. } = &mut cena.visao.editor;
    let Some(estado) = localizar.as_mut() else { return };
    let t = Tokens::de(ui.ctx());
    let id = texto::id(projeto, &documento.caminho);
    pintura.preparar(aberto.texto(), &documento.caminho, &t, Some((&estado.consulta, estado.marcada)));

    // O que se procura mudou: começa pela primeira depois do cursor.
    if estado.vista != estado.consulta {
        estado.vista = estado.consulta.clone();
        let cursor = texto::cursor(ui.ctx(), id, aberto.texto());
        estado.marcada = pintura.achadas().iter().position(|f| f.end >= cursor).unwrap_or(0);
        estado.mostrar = true;
    }
    let total = pintura.achadas().len();
    estado.marcada = estado.marcada.min(total.saturating_sub(1));
    if std::mem::take(&mut estado.mostrar)
        && let Some(faixa) = pintura.achadas().get(estado.marcada)
    {
        *destino = Some((documento.caminho.clone(), Destino::Faixa(faixa.clone())));
    }

    let pedido = barra(ui, estado, total, focar);
    let Some(pedido) = pedido else { return };
    let trocar = |cena_texto: String, intencoes: &mut Vec<Intencao>| {
        texto::poder_desfazer(ui.ctx(), id, aberto.texto());
        intencoes.push(Intencao::Escrever(documento.caminho.clone(), cena_texto));
    };
    match pedido {
        Pedido::Andar { para_tras } => estado.andar(total, para_tras),
        Pedido::Substituir => {
            if let Some(faixa) = pintura.achadas().get(estado.marcada) {
                let mut novo = aberto.texto().to_owned();
                novo.replace_range(faixa.clone(), &estado.por);
                // O que se escreveu pode ter a própria busca: não é para substituir de novo.
                estado.marcada += estado.consulta.ocorrencias(&estado.por).len();
                estado.mostrar = true;
                trocar(novo, cena.intencoes);
            }
        }
        Pedido::SubstituirTodas => {
            let (novo, _) = estado.consulta.substituir_todas(aberto.texto(), &estado.por);
            trocar(novo, cena.intencoes);
        }
        Pedido::Fechar => {
            *localizar = None;
            *foco = Some(Foco::Texto);
        }
    }
    ui.ctx().request_repaint();
}

fn barra(ui: &mut Ui, estado: &mut Localizar, total: usize, focar: bool) -> Option<Pedido> {
    let largura = (ui.available_width() - 90.0).clamp(120.0, 240.0);
    let mut pedido = None;
    let sem_achados = (total == 0).then_some(if estado.consulta.texto.is_empty() {
        "Escreva o que localizar"
    } else {
        "Nada foi encontrado"
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.set_row_height(32.0);
        let (resposta, enter) = ui
            .allocate_ui(vec2(largura, 32.0), |ui| campo(ui, &mut estado.consulta.texto, "Localizar", "Localizar"))
            .inner;
        if focar {
            resposta.request_focus();
            texto::selecionar_tudo(ui.ctx(), resposta.id, &estado.consulta.texto);
        }
        if enter {
            pedido = Some(Pedido::Andar { para_tras: ui.input(|i| i.modifiers.shift) });
            resposta.request_focus();
        }
        if resposta.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            pedido = Some(Pedido::Fechar);
        }
        for (icone, nome, dica, para_tras) in [
            ("chevron-up", "Ocorrência anterior", "Anterior (Shift+Enter)", true),
            ("chevron-down", "Próxima ocorrência", "Próxima (Enter)", false),
        ] {
            if botao_de_icone(ui, icone, nome, dica, false, sem_achados).clicked() {
                pedido = Some(Pedido::Andar { para_tras });
            }
        }
        match total {
            0 if estado.consulta.texto.is_empty() => {}
            0 => suave(ui, "Nada encontrado"),
            _ => suave(ui, &format!("{} de {total}", estado.marcada + 1)),
        }
        if caixa(ui, estado.consulta.diferencia_caixa, "Diferenciar maiúsculas", None).clicked() {
            estado.consulta.diferencia_caixa ^= true;
        }
        if botao_de_icone(ui, "x", "Fechar a barra de localizar", "Fechar (Esc)", false, None).clicked() {
            pedido = Some(Pedido::Fechar);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.set_row_height(32.0);
        ui.allocate_ui(vec2(largura, 32.0), |ui| campo(ui, &mut estado.por, "Substituir por", "Substituir por"));
        if botao(ui, None, "Substituir", Estilo::Contorno, sem_achados).clicked() {
            pedido = Some(Pedido::Substituir);
        }
        if botao(ui, None, "Substituir todas", Estilo::Contorno, sem_achados).clicked() {
            pedido = Some(Pedido::SubstituirTodas);
        }
    });
    pedido
}
