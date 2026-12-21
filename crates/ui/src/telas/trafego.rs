//! Um ambiente: ligar e desligar, provocar falhas e ver o que passa entre os programas.

use std::collections::HashSet;

use egui::{Color32, Frame, Margin, Panel, RichText, ScrollArea, Ui};
use ppgs_aplicacao::trafego::{arrumar, desfecho, entre, rotineira};
use ppgs_aplicacao::{EnvioSeguido, EstadoDoAmbiente, FonteDeLog, IdComando, Trafego};
use ppgs_dominio::{Ambiente, Conferencia, Estado, Falha, Identificador, Lugar, Mensagem, Requisicao, Troca};

use super::{hora, logs};
use crate::app::{Cena, Intencao};
use crate::componentes::{
    Estilo, LinhaDeArquivo, alerta, botao, busca, caixa, escolha, estado_do_projeto, legenda, linha_de_arquivo, opcao,
    selo, suave, titulo, vazio,
};
use crate::icones;
use crate::tema::{Tokens, media, mono};

/// Quantos envios listar acima das trocas; os outros se acham pela busca.
const ENVIOS_LISTADOS: usize = 6;

/// O que se vê do tráfego: a busca, o que fica escondido e a troca aberta.
#[derive(Default)]
pub struct VisaoDoTrafego {
    busca: String,
    tudo: bool,
    aberta: Option<u64>,
    /// As marcas das requisições avulsas que já se abriram sozinhas.
    mostradas: HashSet<u64>,
    filtradas: Filtradas,
}

/// Os números das trocas que passam no filtro, refeitos só quando algo muda.
#[derive(Default)]
struct Filtradas {
    chave: Option<(Identificador, u64, usize, String, bool)>,
    numeros: Vec<u64>,
    escondidas: usize,
}

impl VisaoDoTrafego {
    /// Quem acabou de enviar uma requisição quer ver o que voltou.
    fn abrir_enviada(&mut self, estado: &EstadoDoAmbiente) {
        let Some(marca) = estado.enviada.filter(|marca| !self.mostradas.contains(marca)) else { return };
        if let Some(troca) = estado.trafego.trocas().iter().rev().find(|t| t.avulsa == Some(marca)) {
            self.aberta = Some(troca.numero);
            self.mostradas.insert(marca);
        }
    }

    fn filtrar(&mut self, ambiente: &Identificador, trafego: &Trafego) {
        let procurado = self.busca.trim().to_lowercase();
        let chave = (ambiente.clone(), trafego.recebidas(), trafego.trocas().len(), procurado, self.tudo);
        if self.filtradas.chave.as_ref() == Some(&chave) {
            return;
        }
        let contem = |texto: &str| texto.to_lowercase().contains(&chave.3);
        let passa = |t: &&Troca| {
            let resposta = || t.resposta.as_ref().is_ok_and(|r| contem(&r.mensagem.corpo));
            contem(&format!("{} {} {}", t.metodo, t.caminho, desfecho(t))) || contem(&t.pedido.corpo) || resposta()
        };
        let achadas: Vec<_> = trafego.trocas().iter().rev().filter(passa).collect();
        let mostradas = achadas.iter().filter(|t| self.tudo || !rotineira(t));
        self.filtradas.numeros = mostradas.map(|t| t.numero).collect();
        self.filtradas.escondidas = achadas.len() - self.filtradas.numeros.len();
        self.filtradas.chave = Some(chave);
    }
}

pub fn mostrar(ui: &mut Ui, cena: &mut Cena<'_>) {
    let sessao = cena.sessao;
    let Some(ambiente) = sessao.ambiente_ativo() else { return };
    let vazio = EstadoDoAmbiente::default();
    let estado = sessao.estado_do_ambiente(&ambiente.id).unwrap_or(&vazio);
    Frame::new().fill(Tokens::de(ui.ctx()).painel).inner_margin(Margin::symmetric(24, 16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        cabecalho(ui, cena, ambiente, estado);
    });
    trocas(ui, cena, ambiente, estado);
}

fn cabecalho(ui: &mut Ui, cena: &mut Cena<'_>, ambiente: &Ambiente, estado: &EstadoDoAmbiente) {
    let atual = cena.sessao.situacao_do_ambiente(&ambiente.id);
    ui.horizontal(|ui| {
        titulo(ui, &ambiente.nome, 22.0);
        ui.add_space(6.0);
        estado_do_projeto(ui, atual);
        if estado.registro.algo_roda() {
            selo(ui, estado.registro.lugar.rotulo(), Tokens::de(ui.ctx()).texto_suave);
        }
    });
    suave(ui, &ambiente.descricao);
    ui.horizontal_wrapped(|ui| {
        for (programa, visto) in &estado.registro.programas {
            ui.label(RichText::new(programa.como_str()).font(media(12.0)));
            estado_do_projeto(ui, *visto);
            ui.add_space(8.0);
        }
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if atual == Estado::Executando {
            cena.botao(ui, IdComando::PararAmbiente, Estilo::Principal);
        } else {
            cena.botao(ui, IdComando::IniciarAmbiente, Estilo::Principal);
            // Um programa caiu e os outros continuam: também dá para encerrar o que sobrou.
            if estado.registro.algo_roda() {
                cena.botao(ui, IdComando::PararAmbiente, Estilo::Contorno);
            }
        }
        cena.botao(ui, IdComando::AbrirAmbiente, Estilo::Contorno);
        cena.botao(ui, IdComando::EnviarRequisicao, Estilo::Contorno);
        cena.botao(ui, IdComando::ApagarTrafego, Estilo::Contorno);
    });
    ui.add_space(8.0);
    // Com algo rodando, não dá para mudar: o selo lá em cima basta.
    if !estado.registro.algo_roda() {
        lugar(ui, cena, ambiente);
        ui.add_space(4.0);
    }
    falhas(ui, cena, estado.registro.falha);
}

/// Em containers sem internet ou direto aqui, com as janelas.
fn lugar(ui: &mut Ui, cena: &mut Cena<'_>, ambiente: &Ambiente) {
    legenda(ui, "Onde rodar");
    let atual = cena.sessao.lugar_do_ambiente(&ambiente.id);
    let mut escolhido = atual;
    let opcoes = Lugar::TODOS.map(|lugar| (lugar, lugar.rotulo()));
    ui.horizontal_wrapped(|ui| {
        escolha(ui, &mut escolhido, &opcoes);
        suave(
            ui,
            match atual {
                Lugar::Isolado => "Cada projeto em um container, sem internet e sem janela.",
                Lugar::Maquina => "Com as janelas dos programas. Os dados também são só do ambiente.",
            },
        );
    });
    if escolhido != atual {
        cena.pedir(Intencao::EscolherLugar(escolhido));
    }
}

/// O que provocar nas próximas requisições, para ver como cada lado reage.
fn falhas(ui: &mut Ui, cena: &mut Cena<'_>, atual: Option<Falha>) {
    legenda(ui, "Provocar uma falha");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if opcao(ui, atual.is_none(), "Nenhuma", None).clicked() {
            cena.pedir(Intencao::Provocar(None));
        }
        for falha in Falha::TODAS {
            if opcao(ui, atual == Some(falha), falha.rotulo(), None).clicked() {
                cena.pedir(Intencao::Provocar(Some(falha)));
            }
        }
    });
    if let Some(falha) = atual {
        alerta(ui, falha.explicacao());
    }
}

fn trocas(ui: &mut Ui, cena: &mut Cena<'_>, ambiente: &Ambiente, estado: &EstadoDoAmbiente) {
    let trafego = &estado.trafego;
    if trafego.trocas().is_empty() {
        let dica =
            "Inicie o ambiente e faça um pedido no site: cada requisição aparece aqui, com o que foi e o que voltou.";
        vazio(ui, "server", "Nada passou por aqui ainda", dica);
        return;
    }
    let t = Tokens::de(ui.ctx());
    cena.visao.trafego.filtrar(&ambiente.id, trafego);
    cena.visao.trafego.abrir_enviada(estado);
    let moldura = Frame::new().fill(t.painel).inner_margin(Margin::symmetric(12, 8));
    // Numa janela estreita, o conteúdo da requisição ainda precisa caber.
    let metade = (ui.available_width() / 2.0).clamp(240.0, 620.0);
    Panel::left("trafego-lista").default_size(430.0).size_range(240.0..=metade).frame(moldura).show(ui, |ui| {
        busca(ui, &mut cena.visao.trafego.busca, "Buscar no tráfego", (ui.available_width() - 30.0).max(80.0));
        ui.spacing_mut().item_spacing.y = 2.0;
        envios(ui, cena, trafego);
        ui.add_space(8.0);
        let (mostradas, escondidas) =
            (cena.visao.trafego.filtradas.numeros.len(), cena.visao.trafego.filtradas.escondidas);
        legenda(ui, &format!("Requisições ({mostradas})"));
        let rotulo = if escondidas == 0 {
            "Mostrar também as consultas de rotina".to_owned()
        } else {
            format!("Mostrar também as consultas de rotina ({escondidas})")
        };
        if caixa(ui, cena.visao.trafego.tudo, &rotulo, None).clicked() {
            cena.visao.trafego.tudo ^= true;
        }
        lista(ui, cena, trafego, &t);
    });
    let visao = &mut cena.visao.trafego;
    let codigo = visao.busca.trim().to_owned();
    if let Some(troca) = visao.aberta.and_then(|numero| trafego.troca(numero)) {
        detalhe(ui, cena, troca, trafego.conferencia(troca.numero), &t);
    } else if let Some(envio) = trafego.envios().find(|e| e.codigo == codigo) {
        caminho_do_envio(ui, envio);
    } else {
        vazio(
            ui,
            "file-text",
            "Nenhuma requisição aberta",
            "Escolha um pedido para ver o caminho dele, ou uma requisição para ver o conteúdo.",
        );
    }
}

/// O que chegou do site; escolher um mostra só o que passou com o código dele.
fn envios(ui: &mut Ui, cena: &mut Cena<'_>, trafego: &Trafego) {
    let todos = trafego.envios().count();
    if todos == 0 {
        return;
    }
    ui.add_space(8.0);
    legenda(ui, &format!("Pedidos e reservas ({todos})"));
    let t = Tokens::de(ui.ctx());
    for envio in trafego.envios().take(ENVIOS_LISTADOS) {
        let aberto = cena.visao.trafego.busca.trim() == envio.codigo;
        let situacao = envio.situacao();
        let cor = if envio.sabido.is_some() { t.sucesso } else { t.alerta };
        let dados = LinhaDeArquivo {
            icone: Some(("package", 0.0)),
            nome: &envio.codigo,
            pasta: &envio.cliente,
            nota: (situacao, cor),
            aberto,
            descricao: &format!("{} {}: {situacao}", envio.especie(), envio.codigo),
        };
        if linha_de_arquivo(ui, ui.available_width(), &dados).clicked() {
            cena.visao.trafego.aberta = None;
            cena.visao.trafego.busca = if aberto { String::new() } else { envio.codigo.clone() };
        }
    }
    if todos > ENVIOS_LISTADOS {
        suave(ui, &format!("… e mais {}: busque pelo código", todos - ENVIOS_LISTADOS));
    }
}

fn cor_de(t: &Tokens, troca: &Troca) -> Color32 {
    if troca.deu_certo() { t.sucesso } else { t.erro }
}

fn lista(ui: &mut Ui, cena: &mut Cena<'_>, trafego: &Trafego, t: &Tokens) {
    let visao = &mut cena.visao.trafego;
    if visao.filtradas.numeros.is_empty() {
        ui.add_space(8.0);
        suave(ui, "Nada passa neste filtro.");
        return;
    }
    let (numeros, aberta) = (&visao.filtradas.numeros, &mut visao.aberta);
    ScrollArea::vertical().id_salt("trafego-trocas").auto_shrink(false).show_rows(
        ui,
        30.0,
        numeros.len(),
        |ui, faixa| {
            for troca in numeros.get(faixa).unwrap_or_default().iter().filter_map(|n| trafego.troca(*n)) {
                let (quando, quem, fim) = (hora(troca.numero), entre(&troca.de, &troca.para), desfecho(troca));
                let nome = format!("{} {}", troca.metodo, troca.caminho);
                let fora = matches!(trafego.conferencia(troca.numero), Conferencia::Quebra(_));
                let contrato = if fora { ", fora do contrato" } else { "" };
                let dados = LinhaDeArquivo {
                    icone: fora.then_some(("triangle-alert", 0.0)),
                    nome: &nome,
                    pasta: &quem,
                    nota: (&format!("{fim} · {quando}"), cor_de(t, troca)),
                    aberto: *aberta == Some(troca.numero),
                    descricao: &format!("{quando} {nome}, {quem}: {fim}{contrato}"),
                };
                let clicou =
                    ui.push_id(troca.numero, |ui| linha_de_arquivo(ui, ui.available_width(), &dados).clicked());
                if clicou.inner {
                    *aberta = (*aberta != Some(troca.numero)).then_some(troca.numero);
                }
            }
        },
    );
}

/// Por onde um pedido ou uma reserva passou, e quem continua.
fn caminho_do_envio(ui: &mut Ui, envio: &EnvioSeguido) {
    Frame::new().inner_margin(Margin::symmetric(24, 18)).show(ui, |ui| {
        let de = if envio.cliente.is_empty() { String::new() } else { format!(" de {}", envio.cliente) };
        titulo(ui, &format!("{} {}{de}", envio.especie(), envio.codigo), 17.0);
        ui.add_space(8.0);
        legenda(ui, "Guardado pelo receptor");
        ui.label(hora(envio.recebido));
        ui.add_space(8.0);
        legenda(ui, "O site soube");
        match envio.sabido {
            Some(numero) => drop(ui.label(hora(numero))),
            None => suave(ui, "Ainda não: a resposta se perdeu. O site pode enviar de novo sem duplicar."),
        }
        ui.add_space(8.0);
        if envio.vezes > 1 {
            alerta(ui, &format!("O site enviou {} vezes com a mesma chave: continua sendo um só.", envio.vezes));
            ui.add_space(8.0);
        }
        let depois = if envio.reserva {
            "Daqui em diante, siga no PPGS System: a reserva entra na agenda e espera um atendente escolher a mesa."
        } else {
            "Daqui em diante, siga no PPGS System: o pedido espera a revisão de um atendente antes de imprimir."
        };
        ui.add(egui::Label::new(RichText::new(depois).color(Tokens::de(ui.ctx()).texto_suave)).wrap());
    });
}

/// O que dá para fazer com uma troca gravada.
fn acoes_da_troca(ui: &mut Ui, cena: &mut Cena<'_>, troca: &Troca) {
    let requisicao = Requisicao::de_troca(troca);
    let sem_copia = requisicao.as_ref().err().cloned();
    let sem_envio = match &requisicao {
        Ok(requisicao) => cena.sessao.motivo_para_nao_enviar(requisicao),
        Err(motivo) => Some(motivo.clone()),
    };
    ui.horizontal_wrapped(|ui| {
        let repetir = botao(ui, Some("rotate-cw"), "Repetir", Estilo::Contorno, sem_envio.as_deref()).clicked();
        let editar = botao(ui, Some("pencil"), "Editar e enviar…", Estilo::Contorno, sem_envio.as_deref()).clicked();
        match requisicao {
            Ok(requisicao) if repetir => cena.pedir(Intencao::Enviar(requisicao)),
            Ok(requisicao) if editar => cena.pedir(Intencao::EditarRequisicao(requisicao)),
            _ => {}
        }
        if botao(ui, Some("flask-conical"), "Criar teste…", Estilo::Contorno, sem_copia.as_deref()).clicked() {
            cena.pedir(Intencao::NovoTeste(troca.numero));
        }
        if botao(ui, Some("copy"), "Copiar", Estilo::Plano, None).clicked() {
            ui.ctx().copy_text(em_texto(troca));
            cena.pedir(Intencao::Avisar("Requisição copiada".into()));
        }
    });
}

/// Se a troca cumpre o combinado entre os dois lados e, se não, o que está errado.
fn contrato(ui: &mut Ui, conferencia: &Conferencia, t: &Tokens) {
    legenda(ui, "Contrato");
    match conferencia {
        Conferencia::SemContrato => suave(ui, "Nada combinado para esta rota."),
        Conferencia::Cumpre => {
            ui.horizontal(|ui| {
                icones::mostrar(ui, "circle-check", 14.0, t.sucesso);
                ui.label(RichText::new("Cumpre o contrato").color(t.sucesso));
            });
        }
        Conferencia::Quebra(quebras) => {
            alerta(ui, "Fora do contrato:");
            for quebra in quebras {
                ui.add(egui::Label::new(RichText::new(quebra.to_string()).font(mono(12.0))).wrap().selectable(true));
            }
        }
    }
}

fn detalhe(ui: &mut Ui, cena: &mut Cena<'_>, troca: &Troca, conferencia: &Conferencia, t: &Tokens) {
    let margem = Margin::symmetric(20, 14);
    ScrollArea::vertical().id_salt(troca.numero).auto_shrink(false).content_margin(margem).show(ui, |ui| {
        titulo(ui, &format!("{} {}", troca.metodo, troca.caminho), 15.0);
        ui.label(RichText::new(desfecho(troca)).font(media(13.0)).color(cor_de(t, troca)));
        let quem = entre(&troca.de, &troca.para);
        suave(ui, &format!("{quem} · {} · {} ms", hora(troca.numero), troca.duracao_ms));
        if let Some(falha) = troca.falha {
            alerta(ui, &format!("Falha provocada: {}. {}", falha.rotulo(), falha.explicacao()));
        }
        if troca.avulsa.is_some() {
            suave(ui, "Enviada pelo gerenciador, e não pelo programa.");
        }
        ui.add_space(6.0);
        acoes_da_troca(ui, cena, troca);
        ui.add_space(10.0);
        contrato(ui, conferencia, t);
        ui.add_space(10.0);
        mensagem(ui, "Pedido", &troca.pedido);
        match &troca.resposta {
            Ok(resposta) => mensagem(ui, "Resposta", &resposta.mensagem),
            Err(erro) => {
                legenda(ui, "Resposta");
                ui.add(egui::Label::new(erro).wrap().selectable(true));
            }
        }
    });
}

fn mensagem(ui: &mut Ui, nome: &str, mensagem: &Mensagem) {
    let t = Tokens::de(ui.ctx());
    let bloco = |ui: &mut Ui, texto: &str, cor| {
        ui.add(egui::Label::new(RichText::new(texto).font(mono(12.0)).color(cor)).wrap().selectable(true));
    };
    legenda(ui, nome);
    if mensagem.corpo.is_empty() {
        suave(ui, "Sem conteúdo.");
    } else {
        bloco(ui, &arrumar(&mensagem.corpo), t.texto);
    }
    if mensagem.cortado {
        alerta(ui, "O conteúdo era maior do que se grava: aqui está só o começo.");
    }
    ui.add_space(6.0);
    bloco(ui, &cabecalhos(mensagem), t.texto_suave);
    ui.add_space(12.0);
}

fn cabecalhos(mensagem: &Mensagem) -> String {
    mensagem.cabecalhos.iter().map(|(nome, valor)| format!("{nome}: {valor}")).collect::<Vec<_>>().join("\n")
}

/// A troca inteira, para colar em outro lugar. As senhas já foram escondidas ao gravar.
fn em_texto(troca: &Troca) -> String {
    let parte = |m: &Mensagem| format!("{}\n\n{}", cabecalhos(m), arrumar(&m.corpo));
    let resposta = match &troca.resposta {
        Ok(resposta) => format!("{}\n{}", resposta.codigo, parte(&resposta.mensagem)),
        Err(erro) => erro.clone(),
    };
    format!("{} {}\n{}\n\n{resposta}\n", troca.metodo, troca.caminho, parte(&troca.pedido))
}

/// Os logs dos programas do ambiente, um de cada vez.
pub fn mostrar_logs(ui: &mut Ui, cena: &mut Cena<'_>) {
    let sessao = cena.sessao;
    let (Some(ambiente), Some(atual)) = (sessao.ambiente_ativo(), sessao.programa_escolhido()) else { return };
    let programas =
        sessao.estado_do_ambiente(&ambiente.id).map(|e| e.registro.programas.as_slice()).unwrap_or_default();
    Frame::new().fill(Tokens::de(ui.ctx()).painel).inner_margin(Margin::symmetric(16, 8)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let nomes: Vec<_> = programas.iter().map(|(id, _)| (id, id.como_str())).collect();
            let mut escolhido = atual;
            escolha(ui, &mut escolhido, &nomes);
            if escolhido != atual {
                cena.pedir(Intencao::VerPrograma(escolhido.clone()));
            }
        });
    });
    let fonte = FonteDeLog::Servico { ambiente: ambiente.id.clone(), servico: atual.clone() };
    logs::corpo(ui, cena, &fonte, "As mensagens do programa aparecem aqui quando ele roda.");
}
