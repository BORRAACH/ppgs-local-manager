//! Os arquivos alterados, a diferença do que estiver aberto e o commit.

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align, Color32, Frame, Layout, Margin, Panel, RichText, Role, ScrollArea, Sense, Ui, WidgetInfo, vec2};
use ppgs_aplicacao::{ArquivoVisto, IdComando};
use ppgs_dominio::{ArquivoAlterado, Mudanca, OperacaoGit, Repositorio};

use super::diferenca;
use crate::app::{Cena, Intencao};
use crate::componentes::{Estilo, botao, botao_de_icone, caixa, legenda, moldura_de_campo, suave};
use crate::tema::{RAIO, Tokens, Toque, foco, normal};

/// Mais linhas que isto ninguém lê; a contagem diz quantas ficaram de fora.
const MAXIMO_NA_LISTA: usize = 300;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lado {
    Conflito,
    Fila,
    Fora,
}

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>, repositorio: &Repositorio) {
    let t = Tokens::de(ui.ctx());
    let moldura = |x, y| Frame::new().fill(t.painel).inner_margin(Margin::symmetric(x, y));
    Panel::left("git-arquivos").default_size(390.0).size_range(300.0..=560.0).frame(moldura(12, 0)).show(ui, |ui| {
        Panel::bottom("git-commit").resizable(false).frame(moldura(0, 10)).show(ui, |ui| commit(ui, cena));
        ScrollArea::vertical().id_salt("git-lista").auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if repositorio.arquivos.is_empty() {
                ui.add_space(12.0);
                suave(ui, "Nada mudou desde o último commit.");
            }
            grupo(ui, cena, Lado::Conflito, &repositorio.conflitos().collect::<Vec<_>>());
            grupo(ui, cena, Lado::Fila, &repositorio.na_fila().collect::<Vec<_>>());
            grupo(ui, cena, Lado::Fora, &repositorio.fora_da_fila().collect::<Vec<_>>());
        });
    });
    diferenca::mostrar(ui, cena);
}

fn grupo(ui: &mut Ui, cena: &mut Cena<'_>, lado: Lado, arquivos: &[&ArquivoAlterado]) {
    if arquivos.is_empty() {
        return;
    }
    ui.add_space(10.0);
    let (nome, todos) = match lado {
        Lado::Conflito => ("Em conflito", None),
        Lado::Fila => ("Na fila do próximo commit", Some(IdComando::RetirarTudo)),
        Lado::Fora => ("Fora da fila", Some(IdComando::PrepararTudo)),
    };
    ui.horizontal(|ui| {
        legenda(ui, &format!("{nome} ({})", arquivos.len()));
        if let Some(id) = todos {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| cena.icone(ui, id, false));
        }
    });
    if lado == Lado::Conflito {
        suave(ui, "Abra cada arquivo, escolha o que fica e marque como resolvido.");
    }
    for arquivo in arquivos.iter().take(MAXIMO_NA_LISTA) {
        ui.push_id((nome, &arquivo.caminho), |ui| linha(ui, cena, lado, arquivo));
    }
    if let Some(resto) = arquivos.len().checked_sub(MAXIMO_NA_LISTA).filter(|n| *n > 0) {
        suave(ui, &format!("… e mais {resto}"));
    }
}

/// Um botão de uma linha: o que faz com aquele arquivo.
struct Acao {
    icone: &'static str,
    nome: &'static str,
    intencao: Intencao,
    motivo: Option<String>,
}

fn acoes(cena: &Cena<'_>, lado: Lado, arquivo: &ArquivoAlterado) -> Vec<Acao> {
    let so_este = || vec![arquivo.caminho.clone()];
    let git = |icone, nome, operacao: OperacaoGit| Acao {
        icone,
        nome,
        motivo: cena.sessao.motivo_de(&operacao),
        intencao: Intencao::Git(operacao),
    };
    match lado {
        Lado::Conflito => vec![
            git("check", "Marcar como resolvido", OperacaoGit::Preparar(so_este())),
            Acao {
                icone: "folder-open",
                nome: "Abrir no editor",
                intencao: Intencao::AbrirArquivo(arquivo.caminho.clone()),
                motivo: None,
            },
        ],
        Lado::Fila => vec![git("minus", "Tirar da fila", OperacaoGit::Retirar(so_este()))],
        Lado::Fora => vec![
            git("plus", "Pôr na fila", OperacaoGit::Preparar(so_este())),
            git("undo-2", "Descartar as alterações", OperacaoGit::Descartar(so_este())),
        ],
    }
}

fn linha(ui: &mut Ui, cena: &mut Cena<'_>, lado: Lado, arquivo: &ArquivoAlterado) {
    let visto = ArquivoVisto { caminho: arquivo.caminho.clone(), da_fila: lado == Lado::Fila };
    let git = cena.sessao.projeto_ativo().and_then(|p| cena.sessao.git(&p.id));
    let aberto = git.and_then(|g| g.diferenca.as_ref()).is_some_and(|d| d.arquivo == visto);
    let acoes = acoes(cena, lado, arquivo);
    let mudanca = match lado {
        Lado::Conflito => "em conflito",
        Lado::Fila => arquivo.fila.map_or("", Mudanca::rotulo),
        Lado::Fora => arquivo.fora.map_or("", Mudanca::rotulo),
    };
    let caminho = arquivo.caminho.display().to_string();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let dos_botoes = acoes.len() as f32 * 32.0;
        if nome_do_arquivo(ui, arquivo, mudanca, aberto, ui.available_width() - dos_botoes) {
            cena.pedir(Intencao::VerDiferenca(visto));
        }
        for Acao { icone, nome, intencao, motivo } in acoes {
            let nome_completo = format!("{nome}: {caminho}");
            if botao_de_icone(ui, icone, &nome_completo, nome, false, motivo.as_deref()).clicked() {
                cena.pedir(intencao);
            }
        }
    });
}

/// O nome em destaque e a pasta depois, discreta: é ela que encurta.
fn nome_do_arquivo(ui: &mut Ui, arquivo: &ArquivoAlterado, mudanca: &str, aberto: bool, largura: f32) -> bool {
    let t = Tokens::de(ui.ctx());
    let (rect, resposta) = ui.allocate_exact_size(vec2(largura, 30.0), Sense::click());
    Toque::acompanhar(ui, &resposta).fundo(ui, rect, RAIO, aberto);
    let cor = match mudanca {
        "novo" => t.sucesso,
        "removido" | "em conflito" => t.erro,
        _ => t.texto_suave,
    };
    let meio = rect.center().y;
    let fim = egui::pos2(rect.right() - 8.0, meio);
    let nota = ui.painter().text(fim, egui::Align2::RIGHT_CENTER, mudanca, normal(11.0), cor);

    let formato = |tamanho, color: Color32| TextFormat { font_id: normal(tamanho), color, ..Default::default() };
    let nome = arquivo.caminho.file_name().unwrap_or(arquivo.caminho.as_os_str()).to_string_lossy();
    let pasta = arquivo.caminho.parent().map(|p| p.display().to_string()).unwrap_or_default();
    let mut job = LayoutJob::default();
    job.append(&nome, 0.0, formato(13.0, t.texto));
    job.append(&pasta, 8.0, formato(11.0, t.texto_fraco));
    job.wrap = TextWrapping::truncate_at_width(nota.left() - rect.left() - 18.0);
    let galeria = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(egui::pos2(rect.left() + 8.0, meio - galeria.size().y / 2.0), galeria, t.texto);
    foco(ui, &resposta, RAIO);

    let caminho = arquivo.caminho.display();
    let descricao = match &arquivo.de {
        Some(de) => format!("{caminho}: {mudanca} de {}", de.display()),
        None => format!("{caminho}: {mudanca}"),
    };
    resposta.widget_info(|| WidgetInfo::selected(Role::Button, true, aberto, &descricao));
    resposta.on_hover_text(&descricao).clicked()
}

fn commit(ui: &mut Ui, cena: &mut Cena<'_>) {
    let t = Tokens::de(ui.ctx());
    let Some(projeto) = cena.sessao.projeto_ativo() else { return };
    let feitos = cena.sessao.git(&projeto.id).map_or(0, |g| g.commits_feitos);
    let focar = std::mem::take(&mut cena.visao.git.focar_mensagem);
    let rascunho = cena.visao.git.rascunho(&projeto.id, feitos);
    let moldura = moldura_de_campo(ui);
    let mensagem = ui.add(
        egui::TextEdit::multiline(&mut rascunho.mensagem)
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .frame(moldura)
            .hint_text(RichText::new("O que muda neste commit").color(t.texto_fraco)),
    );
    ui.ctx().accesskit_node_builder(mensagem.id, |no| no.set_label("Mensagem do commit"));
    if focar {
        mensagem.request_focus();
    }
    if let Some(antes) = &projeto.antes_do_commit
        && caixa(ui, rascunho.preparo, &antes.rotulo, None).clicked()
    {
        rascunho.preparo ^= true;
    }
    ui.add_space(4.0);
    // O motivo inclui a mensagem que falta, e não só o repositório.
    let motivo = cena.sessao.motivo_de(&cena.visao.git.commit(cena.sessao));
    let espec = IdComando::FazerCommit.espec();
    if botao(ui, Some(espec.icone), espec.rotulo, Estilo::Principal, motivo.as_deref()).clicked() {
        cena.pedir(Intencao::Comando(espec.id));
    }
}
