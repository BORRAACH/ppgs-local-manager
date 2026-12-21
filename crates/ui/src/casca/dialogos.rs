//! Os diálogos: criar um sandbox, escolher onde abrir um projeto, dar um nome e
//! confirmar o que não tem volta. O da senha da chave SSH não é aberto pelo usuário: vem
//! de uma operação de Git que espera por ela.

use std::path::Path;

use egui::{Align, Context, Frame, Id, Key, Layout, Margin, Modal, ModalResponse, Modifiers, RichText, ScrollArea, Ui};
use ppgs_aplicacao::catalogo::Matiz;
use ppgs_aplicacao::trafego::entre;
use ppgs_aplicacao::{Atualizacao, PedidoDeSenha, Senha, Sessao};
use ppgs_dominio::{AreaDeTrabalho, Identificador, MAX_INSTANCIAS, OndeAbrir, OperacaoGit, PedidoDeSandbox, Rede};

use crate::app::{Cena, Dialogo, Intencao, RequisicaoEditada};
use crate::componentes::{
    Estilo, Linha, alerta, botao, botao_de_icone, caixa, caminho, campo, campo_de_senha, campo_longo, escolha, legenda,
    linha, progresso, suave, titulo,
};
use crate::tema::{RAIO_CARTAO, Tokens, forte};

/// Quantos arquivos listar antes de só contar o resto.
const ARQUIVOS_LISTADOS: usize = 8;

enum Saida {
    Continuar,
    Cancelar,
    Pedir(Intencao),
}

pub fn mostrar(ctx: &Context, cena: &mut Cena<'_>) {
    let Some(mut dialogo) = cena.visao.dialogo.take() else { return pedir_senha(ctx, cena) };
    // Um id para cada: o egui lembra o tamanho da janela pelo id.
    let id = Id::unique(("dialogo", std::mem::discriminant(&dialogo)));
    let janela = modal(ctx, id, |ui| match &mut dialogo {
        Dialogo::NovoSandbox(pedido) => novo_sandbox(ui, cena.sessao, pedido),
        Dialogo::RemoverSandbox(id) => remover(ui, cena.sessao, id),
        Dialogo::OndeAbrir { area, lembrar } => onde_abrir(ui, cena.sessao, area, lembrar),
        Dialogo::NovaBranch(nome) => nova_branch(ui, cena.sessao, nome),
        Dialogo::Guardar(mensagem) => guardar(ui, cena.sessao, mensagem),
        Dialogo::ConfirmarGit(operacao) => confirmar_git(ui, cena.sessao, operacao),
        Dialogo::NovoArquivo(caminho) => novo_arquivo(ui, cena.sessao, caminho),
        Dialogo::IrParaLinha(linha) => ir_para_linha(ui, cena.sessao, linha),
        Dialogo::FecharSemSalvar(arquivo) => fechar_sem_salvar(ui, arquivo),
        Dialogo::SairSemSalvar => sair_sem_salvar(ui, cena.sessao),
        Dialogo::ApagarTrafego => apagar_trafego(ui, cena.sessao),
        Dialogo::Requisicao(editada) => requisicao(ui, cena.sessao, editada),
        Dialogo::CriarTeste { nome, troca } => criar_teste(ui, cena.sessao, nome, *troca),
        Dialogo::Atualizar => atualizar(ui, cena.sessao),
    });
    // No meio de uma atualização, só o botão desiste dela: um clique fora não.
    let preso = matches!(dialogo, Dialogo::Atualizar) && cena.sessao.atualizando();
    let fechou = janela.should_close() && !preso;
    match janela.inner {
        Saida::Pedir(intencao) => cena.pedir(intencao),
        Saida::Continuar if !fechou => cena.visao.dialogo = Some(dialogo),
        Saida::Continuar | Saida::Cancelar => {}
    }
}

fn modal(ctx: &Context, id: Id, conteudo: impl FnOnce(&mut Ui) -> Saida) -> ModalResponse<Saida> {
    let moldura = Frame::popup(&ctx.global_style()).inner_margin(Margin::same(22)).corner_radius(RAIO_CARTAO);
    Modal::new(id).frame(moldura).backdrop_color(Tokens::de(ctx).veu).show(ctx, |ui| {
        ui.set_width(430.0);
        conteudo(ui)
    })
}

/// Fica aberto enquanto a sessão esperar pela senha, e some quando ela servir.
fn pedir_senha(ctx: &Context, cena: &mut Cena<'_>) {
    let Some(pedido) = cena.sessao.pedido_de_senha() else {
        cena.visao.senha.clear();
        return;
    };
    let senha = &mut cena.visao.senha;
    let janela = modal(ctx, Id::unique("senha da chave"), |ui| senha_da_chave(ui, pedido, senha));
    let fechou = janela.should_close();
    match janela.inner {
        Saida::Pedir(intencao) => cena.pedir(intencao),
        Saida::Continuar if !fechou => {}
        Saida::Continuar | Saida::Cancelar => cena.pedir(Intencao::DesistirDaSenha),
    }
}

fn senha_da_chave(ui: &mut Ui, pedido: &PedidoDeSenha, senha: &mut String) -> Saida {
    titulo(ui, "Senha da chave SSH", 18.0);
    suave(ui, &format!("{} ({}): para continuar, digite a senha desta chave.", pedido.operacao(), pedido.projeto()));
    ui.add_space(6.0);
    caminho(ui, &pedido.chave().display().to_string());
    ui.add_space(8.0);
    let (resposta, apertado) = campo_de_senha(ui, senha, "Senha da chave SSH");
    if !apertado && ui.ctx().memory(|m| m.focused().is_none()) {
        resposta.request_focus();
    }
    ui.add_space(6.0);
    if pedido.recusada && !pedido.conferindo {
        alerta(ui, "Senha incorreta. Tente de novo.");
    }
    suave(ui, "Ela não é gravada. Enquanto o gerenciador estiver aberto, não será pedida de novo para esta chave.");
    ui.add_space(16.0);
    let (acao, motivo) = match (pedido.conferindo, senha.is_empty()) {
        (true, _) => ("Conferindo…", Some("A senha está sendo conferida")),
        (false, true) => ("Continuar", Some("Digite a senha")),
        (false, false) => ("Continuar", None),
    };
    let enter = if apertado { Enter::Apertado } else { Enter::Confirma };
    rodape(ui, acao, Estilo::Principal, enter, motivo, || Intencao::ResponderSenha(Senha::nova(std::mem::take(senha))))
}

fn novo_sandbox(ui: &mut Ui, sessao: &Sessao, pedido: &mut PedidoDeSandbox) -> Saida {
    titulo(ui, "Novo sandbox", 18.0);
    suave(ui, "Um ambiente isolado, com dados próprios para cada instância.");
    ui.add_space(10.0);

    legenda(ui, "Projeto");
    for projeto in sessao.projetos() {
        let marcada = pedido.projeto == projeto.id;
        let cor = Tokens::de(ui.ctx()).matiz(Matiz::Azul);
        let dados = Linha { icone: "package", cor, texto: &projeto.nome, nota: "", marcada, motivo: None };
        if linha(ui, &dados).clicked() {
            pedido.projeto = projeto.id.clone();
        }
    }
    ui.add_space(10.0);

    legenda(ui, "Instâncias");
    ui.horizontal(|ui| {
        let no_minimo = (pedido.quantidade <= 1).then_some("Um sandbox tem pelo menos uma instância");
        if botao_de_icone(ui, "minus", "Menos uma instância", "Menos uma", false, no_minimo).clicked() {
            pedido.quantidade -= 1;
        }
        ui.label(RichText::new(pedido.quantidade.to_string()).font(forte(16.0)));
        let cheio = format!("O máximo é {MAX_INSTANCIAS}");
        let no_maximo = (pedido.quantidade >= MAX_INSTANCIAS).then_some(cheio.as_str());
        if botao_de_icone(ui, "plus", "Mais uma instância", "Mais uma", false, no_maximo).clicked() {
            pedido.quantidade += 1;
        }
    });
    ui.add_space(10.0);

    legenda(ui, "Rede");
    escolha(ui, &mut pedido.rede, &[Rede::Isolada, Rede::ComInternet].map(|r| (r, r.rotulo())));
    match pedido.rede {
        Rede::Isolada => suave(ui, "As instâncias só enxergam umas às outras."),
        Rede::ComInternet => alerta(
            ui,
            "As instâncias alcançam a internet e a sua rede local: elas podem falar com máquinas e impressoras de verdade.",
        ),
    }
    ui.add_space(16.0);
    rodape(ui, "Criar", Estilo::Principal, Enter::Confirma, None, || Intencao::Criar(pedido.clone()))
}

fn remover(ui: &mut Ui, sessao: &Sessao, id: &Identificador) -> Saida {
    let Some(sandbox) = sessao.sandbox(id) else { return Saida::Cancelar };
    titulo(ui, &format!("Remover {id}?"), 18.0);
    let quantas = sandbox.instancias.len();
    let plural = if quantas == 1 { "a instância e os dados dela" } else { "as instâncias e os dados delas" };
    suave(ui, &format!("Isto apaga {plural} ({quantas}). O código do projeto não é tocado."));
    ui.add_space(6.0);
    alerta(ui, "Não dá para desfazer.");
    ui.add_space(16.0);
    rodape(ui, "Remover", Estilo::Perigo, Enter::Ignorado, None, || Intencao::ConfirmarRemocao)
}

fn apagar_trafego(ui: &mut Ui, sessao: &Sessao) -> Saida {
    let Some(ambiente) = sessao.ambiente_ativo() else { return Saida::Cancelar };
    titulo(ui, "Apagar o tráfego gravado?", 18.0);
    let nome = &ambiente.nome;
    suave(ui, &format!("Some a lista de requisições e de pedidos de {nome}. Os dados dos programas não são tocados."));
    ui.add_space(6.0);
    alerta(ui, "Não dá para desfazer.");
    ui.add_space(16.0);
    rodape(ui, "Apagar", Estilo::Perigo, Enter::Ignorado, None, || Intencao::ApagarTrafegoConfirmado)
}

fn requisicao(ui: &mut Ui, sessao: &Sessao, editada: &mut RequisicaoEditada) -> Saida {
    let Some(ambiente) = sessao.ambiente_ativo() else { return Saida::Cancelar };
    titulo(ui, "Enviar requisição", 18.0);
    suave(ui, "O gerenciador a faz no lugar do programa. Ela aparece no Tráfego como as outras.");
    ui.add_space(8.0);
    let pedido = &mut editada.requisicao;
    legenda(ui, "De quem para quem");
    let atual = ambiente.ligacao(&pedido.de, pedido.para.as_ref()).ok().map(|l| (&l.de, &l.para));
    let nomes: Vec<_> = ambiente.ligacoes.iter().map(|l| ((&l.de, &l.para), entre(&l.de, &l.para))).collect();
    let opcoes: Vec<_> = nomes.iter().map(|(ligacao, nome)| (Some(*ligacao), nome.as_str())).collect();
    let mut escolhida = atual;
    escolha(ui, &mut escolhida, &opcoes);
    if let Some((de, para)) = escolhida.filter(|_| escolhida != atual) {
        (pedido.de, pedido.para) = (de.clone(), Some(para.clone()));
    }
    ui.add_space(6.0);
    legenda(ui, "Método e caminho");
    ui.horizontal(|ui| {
        ui.scope(|ui| {
            ui.set_max_width(90.0);
            campo(ui, &mut pedido.metodo, "Método", "POST");
        });
        campo(ui, &mut pedido.caminho, "Caminho", "/api/pedidos");
    });
    ui.add_space(6.0);
    legenda(ui, "Cabeçalhos, um por linha");
    campo_longo(ui, &mut editada.cabecalhos, "Cabeçalhos", "Content-Type: application/json", 2);
    suave(ui, "${segredo} vira a senha entre os programas.");
    ui.add_space(6.0);
    legenda(ui, "Conteúdo");
    campo_longo(ui, &mut pedido.corpo, "Conteúdo", "Vazio", 6);
    ui.add_space(12.0);
    let pronta = editada.pronta();
    let motivo = match &pronta {
        Ok(pronta) => sessao.motivo_para_nao_enviar(pronta),
        Err(motivo) => Some(motivo.clone()),
    };
    let enviar = || pronta.map_or_else(Intencao::Avisar, Intencao::Enviar);
    rodape(ui, "Enviar", Estilo::Principal, Enter::Confirma, motivo.as_deref(), enviar)
}

fn criar_teste(ui: &mut Ui, sessao: &Sessao, nome: &mut String, troca: u64) -> Saida {
    titulo(ui, "Criar teste desta requisição", 18.0);
    suave(
        ui,
        "O teste repete a requisição em um ambiente novo, com os dados com que ele começa, e espera o mesmo código.",
    );
    ui.add_space(8.0);
    let enter = um_texto(ui, nome, "Nome do teste", "ex.: Pedido sem endereço é recusado");
    ui.add_space(6.0);
    suave(ui, "Vira um arquivo ao lado do ambiente. Outros passos se escrevem nele, como em docs/cenarios.md.");
    ui.add_space(14.0);
    let motivo = sessao.motivo_para_nao_criar_teste(nome, troca);
    let criar = || Intencao::CriarTeste { nome: nome.clone(), troca };
    rodape(ui, "Criar teste", Estilo::Principal, enter, motivo.as_deref(), criar)
}

/// O projeto já rodou aqui antes: abrir a janela onde ela estava ou onde se está?
fn onde_abrir(ui: &mut Ui, sessao: &Sessao, area: &AreaDeTrabalho, lembrar: &mut bool) -> Saida {
    let Some(projeto) = sessao.projeto_ativo() else { return Saida::Cancelar };
    titulo(ui, "Abrir onde estava?", 18.0);
    let monitor = if area.monitor.is_empty() { String::new() } else { format!(" ({})", area.monitor) };
    suave(ui, &format!("O {} foi fechado no {area}{monitor}.", projeto.nome));
    ui.add_space(14.0);
    let enter = enter_sem_foco(ui);
    let escolhida = ui
        .horizontal_wrapped(|ui| {
            let anterior = botao(ui, None, &format!("Abrir no {area}"), Estilo::Principal, None).clicked() || enter;
            let atual = botao(ui, None, "Abrir aqui", Estilo::Contorno, None).clicked();
            match (anterior, atual) {
                (true, _) => Some(OndeAbrir::Anterior),
                (_, true) => Some(OndeAbrir::Atual),
                _ => None,
            }
        })
        .inner;
    ui.add_space(12.0);
    if caixa(ui, *lembrar, "Lembrar minha escolha e não perguntar de novo", None).clicked() {
        *lembrar ^= true;
    }
    match escolhida {
        Some(onde) => Saida::Pedir(Intencao::IniciarLocal { onde, lembrar: *lembrar }),
        None => Saida::Continuar,
    }
}

fn nova_branch(ui: &mut Ui, sessao: &Sessao, nome: &mut String) -> Saida {
    titulo(ui, "Nova branch", 18.0);
    let atual = sessao.repositorio().and_then(|r| r.branch.as_deref()).unwrap_or("o commit atual");
    suave(ui, &format!("Parte de {atual} e já passa a ser a branch atual. As alterações vão junto."));
    ui.add_space(8.0);
    let enter = um_texto(ui, nome, "Nome da branch", "ex.: mesas-no-mapa");
    ui.add_space(14.0);
    let operacao = OperacaoGit::CriarBranch(nome.clone());
    let motivo = sessao.motivo_de(&operacao);
    rodape(ui, "Criar", Estilo::Principal, enter, motivo.as_deref(), || Intencao::Git(operacao))
}

fn guardar(ui: &mut Ui, sessao: &Sessao, mensagem: &mut String) -> Saida {
    titulo(ui, "Guardar alterações para depois", 18.0);
    suave(ui, "Tira da pasta tudo o que não está em um commit, arquivos novos inclusive. Dá para aplicar de volta.");
    ui.add_space(8.0);
    let enter = um_texto(ui, mensagem, "Descrição", "O que é (opcional)");
    ui.add_space(14.0);
    let operacao = OperacaoGit::Guardar { mensagem: mensagem.clone() };
    let motivo = sessao.motivo_de(&operacao);
    rodape(ui, "Guardar", Estilo::Principal, enter, motivo.as_deref(), || Intencao::Git(operacao))
}

fn confirmar_git(ui: &mut Ui, sessao: &Sessao, operacao: &OperacaoGit) -> Saida {
    let (pergunta, explicacao, acao) = match operacao {
        OperacaoGit::Descartar(arquivos) => (
            if arquivos.len() == 1 {
                "Descartar as alterações?".to_owned()
            } else {
                format!("Descartar as alterações de {} arquivos?", arquivos.len())
            },
            "Volta ao que está na fila ou no último commit. Um arquivo novo é apagado.",
            "Descartar",
        ),
        OperacaoGit::ApagarBranch { nome, .. } => {
            (format!("Apagar a branch {nome}?"), "Ela tem commits que não estão na branch atual.", "Apagar")
        }
        OperacaoGit::ApagarGuardado(_) => {
            ("Apagar o que foi guardado?".to_owned(), "As alterações se perdem sem serem aplicadas.", "Apagar")
        }
        _ => (
            "Cancelar o merge?".to_owned(),
            "A branch volta a como estava. O que já foi resolvido nos conflitos se perde.",
            "Desistir do merge",
        ),
    };
    titulo(ui, &pergunta, 18.0);
    suave(ui, explicacao);
    ui.add_space(6.0);
    match operacao {
        OperacaoGit::Descartar(arquivos) => {
            listar(ui, arquivos.iter().map(|a| a.display().to_string()));
        }
        OperacaoGit::ApagarGuardado(hash) => {
            let guardado = sessao.repositorio().and_then(|r| r.guardados.iter().find(|g| &g.hash == hash));
            caminho(ui, guardado.map_or(hash.as_str(), |g| g.texto.as_str()));
        }
        _ => {}
    }
    ui.add_space(6.0);
    alerta(ui, "Não dá para desfazer.");
    ui.add_space(16.0);
    let motivo = sessao.motivo_de(operacao);
    rodape(ui, acao, Estilo::Perigo, Enter::Ignorado, motivo.as_deref(), || Intencao::GitConfirmado(operacao.clone()))
}

fn listar(ui: &mut Ui, arquivos: impl ExactSizeIterator<Item = String>) {
    let quantos = arquivos.len();
    arquivos.take(ARQUIVOS_LISTADOS).for_each(|arquivo| caminho(ui, &arquivo));
    if let Some(resto) = quantos.checked_sub(ARQUIVOS_LISTADOS).filter(|n| *n > 0) {
        suave(ui, &format!("… e mais {resto}"));
    }
}

fn novo_arquivo(ui: &mut Ui, sessao: &Sessao, arquivo: &mut String) -> Saida {
    titulo(ui, "Novo arquivo", 18.0);
    suave(ui, "O caminho é a partir da pasta do projeto. As pastas que faltarem são criadas.");
    ui.add_space(8.0);
    let enter = um_texto(ui, arquivo, "Caminho do arquivo", "ex.: utils/precos.py");
    ui.add_space(14.0);
    let motivo = sessao.motivo_para_criar(arquivo);
    rodape(ui, "Criar", Estilo::Principal, enter, motivo.as_deref(), || Intencao::CriarArquivo(arquivo.clone()))
}

fn ir_para_linha(ui: &mut Ui, sessao: &Sessao, linha: &mut String) -> Saida {
    let documento = sessao.editor_ativo().and_then(|e| e.ativo());
    let Some((documento, aberto)) = documento.and_then(|d| Some((d, d.aberto()?))) else { return Saida::Cancelar };
    titulo(ui, "Ir para linha", 18.0);
    let linhas = aberto.texto().matches('\n').count() + 1;
    suave(ui, &format!("O arquivo vai da linha 1 à {linhas}."));
    ui.add_space(8.0);
    let enter = um_texto(ui, linha, "Número da linha", "ex.: 120");
    ui.add_space(14.0);
    let numero = linha.trim().parse().ok().filter(|n| (1..=linhas).contains(n));
    let motivo = numero.is_none().then(|| format!("Digite um número de 1 a {linhas}"));
    rodape(ui, "Ir", Estilo::Principal, enter, motivo.as_deref(), || {
        Intencao::AbrirNoEditor(documento.caminho.clone(), numero)
    })
}

fn fechar_sem_salvar(ui: &mut Ui, arquivo: &Path) -> Saida {
    titulo(ui, "Fechar sem salvar?", 18.0);
    suave(ui, "O que você escreveu neste arquivo desde a última vez que o salvou se perde.");
    ui.add_space(6.0);
    caminho(ui, &arquivo.display().to_string());
    ui.add_space(6.0);
    alerta(ui, "Não dá para desfazer.");
    ui.add_space(16.0);
    let intencao = || Intencao::FecharSemSalvar(arquivo.to_path_buf());
    rodape(ui, "Fechar sem salvar", Estilo::Perigo, Enter::Ignorado, None, intencao)
}

fn sair_sem_salvar(ui: &mut Ui, sessao: &Sessao) -> Saida {
    let arquivos = sessao.nao_salvos();
    titulo(ui, "Sair sem salvar?", 18.0);
    suave(ui, "O que você escreveu nestes arquivos se perde.");
    ui.add_space(6.0);
    let nome = |id| sessao.projeto(id).map_or(id.como_str(), |p| p.nome.as_str()).to_owned();
    listar(ui, arquivos.iter().map(|(projeto, arquivo)| format!("{}: {}", nome(projeto), arquivo.display())));
    ui.add_space(6.0);
    alerta(ui, "Não dá para desfazer.");
    ui.add_space(16.0);
    rodape(ui, "Sair sem salvar", Estilo::Perigo, Enter::Ignorado, None, || Intencao::SairSemSalvar)
}

/// A mesma janela oferece, acompanha e explica a falha. Quando a versão nova está no lugar,
/// o gerenciador fecha e reabre sozinho.
fn atualizar(ui: &mut Ui, sessao: &Sessao) -> Saida {
    match sessao.atualizacao() {
        Atualizacao::EmDia | Atualizacao::Indisponivel(_) => Saida::Cancelar,
        Atualizacao::Disponivel(_) => {
            titulo(ui, "Atualizar o gerenciador?", 18.0);
            suave(ui, "O código dele mudou desde a versão que está aberta.");
            ui.add_space(4.0);
            suave(ui, "Ao terminar, o gerenciador fecha e abre de novo, já atualizado. O que está rodando continua.");
            ui.add_space(16.0);
            let motivo = sessao.motivo_para_nao_reabrir();
            rodape_com(
                ui,
                "Depois",
                "Atualizar e reiniciar",
                Estilo::Principal,
                Enter::Confirma,
                motivo.as_deref(),
                || Intencao::InstalarAtualizacao,
            )
        }
        Atualizacao::EmAndamento { avanco, .. } => {
            titulo(ui, "Atualizando o gerenciador", 18.0);
            suave(ui, "Ele fecha e abre de novo ao terminar.");
            ui.add_space(12.0);
            progresso(ui, avanco.fracao, &avanco.etapa);
            ui.add_space(16.0);
            let cancelar = |ui: &mut Ui| botao(ui, None, "Cancelar", Estilo::Contorno, None).clicked();
            if ui.with_layout(Layout::right_to_left(Align::Center), cancelar).inner {
                Saida::Pedir(Intencao::DesistirDaAtualizacao)
            } else {
                Saida::Continuar
            }
        }
        Atualizacao::Instalada => {
            titulo(ui, "Atualizando o gerenciador", 18.0);
            suave(ui, "A versão nova está pronta.");
            ui.add_space(12.0);
            progresso(ui, 1.0, sessao.motivo_para_nao_reabrir().as_deref().unwrap_or("Reiniciando"));
            Saida::Continuar
        }
        Atualizacao::Falhou { erro, .. } => {
            titulo(ui, "Não foi possível atualizar", 18.0);
            alerta(ui, "A versão aberta continua valendo. Resolva o erro abaixo e tente de novo.");
            ui.add_space(8.0);
            ScrollArea::vertical().id_salt("erro-da-atualizacao").max_height(220.0).show(ui, |ui| caminho(ui, erro));
            ui.add_space(16.0);
            let motivo = sessao.motivo_para_nao_reabrir();
            rodape_com(ui, "Fechar", "Tentar de novo", Estilo::Principal, Enter::Ignorado, motivo.as_deref(), || {
                Intencao::InstalarAtualizacao
            })
        }
    }
}

/// O campo principal de um diálogo, já com o cursor. Diz se Enter o confirmou.
fn um_texto(ui: &mut Ui, texto: &mut String, nome: &str, sugestao: &str) -> Enter {
    let (resposta, enter) = campo(ui, texto, nome, sugestao);
    if enter {
        return Enter::Apertado;
    }
    if ui.ctx().memory(|m| m.focused().is_none()) {
        resposta.request_focus();
    }
    Enter::Confirma
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Enter {
    /// Confirma, se o foco não estiver em um controle, que aí o usa.
    Confirma,
    /// O campo de texto já o recebeu.
    Apertado,
    /// Apagar dados exige escolher o botão.
    Ignorado,
}

fn enter_sem_foco(ui: &mut Ui) -> bool {
    let sem_foco = ui.ctx().memory(|m| m.focused().is_none());
    sem_foco && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
}

fn rodape(
    ui: &mut Ui,
    acao: &str,
    estilo: Estilo,
    enter: Enter,
    motivo: Option<&str>,
    intencao: impl FnOnce() -> Intencao,
) -> Saida {
    rodape_com(ui, "Cancelar", acao, estilo, enter, motivo, intencao)
}

/// O rodapé com outro nome para o botão que não faz nada.
fn rodape_com(
    ui: &mut Ui,
    desistir: &str,
    acao: &str,
    estilo: Estilo,
    enter: Enter,
    motivo: Option<&str>,
    intencao: impl FnOnce() -> Intencao,
) -> Saida {
    let enter = enter == Enter::Apertado || (enter == Enter::Confirma && enter_sem_foco(ui));
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if botao(ui, None, acao, estilo, motivo).clicked() || (enter && motivo.is_none()) {
            Saida::Pedir(intencao())
        } else if botao(ui, None, desistir, Estilo::Contorno, None).clicked() {
            Saida::Cancelar
        } else {
            Saida::Continuar
        }
    })
    .inner
}
