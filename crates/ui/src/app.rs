//! O aplicativo: recebe os eventos do mundo, desenha o quadro e realiza as
//! intenções que os painéis pediram.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use egui::{Key, Modifiers};
use ppgs_aplicacao::{
    Aba, ArquivoVisto, COMANDOS, Efeito, Evento, Executor, IdComando, MotorDeSandbox, Portas, Preferencias,
    RepositorioDePreferencias, Senha, Sessao, Tema, Tom,
};
use ppgs_dominio::{AreaDeTrabalho, Identificador, OndeAbrir, OperacaoGit, PedidoDeSandbox, Projeto, RefInstancia};

use crate::casca::{self, Avisos, Paleta};
use crate::componentes::{self, Estilo};
use crate::guarda::Guarda;
use crate::telas::{self, VisaoDoGit, VisaoDoLog};
use crate::{fontes, tema};

/// Quantos eventos aplicar por quadro, para uma enxurrada de log não travar a janela.
const EVENTOS_POR_QUADRO: usize = 5_000;

/// De quanto em quanto tempo reler o repositório que está na tela, em segundos: ele
/// também muda pelo editor e pelo terminal.
const RELER_O_GIT: f64 = 3.0;

/// O que a raiz de composição liga à interface.
pub struct Dependencias {
    pub portas: Portas,
    pub preferencias: Box<dyn RepositorioDePreferencias>,
    /// Abre uma pasta ou um arquivo no programa que o sistema usa para ele.
    pub abrir: fn(&Path) -> Result<(), String>,
    /// Mostra, o tempo todo, que nada do que aparece é de verdade.
    pub demonstracao: bool,
}

/// O que um painel pede. Só o aplicativo realiza.
#[derive(Clone, Debug)]
pub enum Intencao {
    Comando(IdComando),
    /// O comando sobre uma instância específica, que passa a ser a selecionada.
    ComandoEm(RefInstancia, IdComando),
    Selecionar(RefInstancia),
    Abrir(Identificador),
    AbrirProjeto(Identificador),
    Fechar(Aba),
    /// O diálogo de novo sandbox já com o projeto escolhido.
    NovoSandboxDe(Identificador),
    Criar(PedidoDeSandbox),
    ConfirmarRemocao,
    /// Inicia o projeto aberto; com `lembrar`, a resposta vale para as próximas vezes.
    IniciarLocal {
        onde: OndeAbrir,
        lembrar: bool,
    },
    PreferirArea(Identificador, OndeAbrir),
    /// Uma operação no repositório aberto. A que apaga algo pede confirmação antes.
    Git(OperacaoGit),
    GitConfirmado(OperacaoGit),
    /// A senha da chave SSH que uma operação de Git está esperando.
    ResponderSenha(Senha),
    DesistirDaSenha,
    VerDiferenca(ArquivoVisto),
    /// Um arquivo do repositório aberto, no editor do usuário.
    AbrirArquivo(PathBuf),
}

impl Intencao {
    /// Voltar para uma aba.
    pub fn abrir(aba: &Aba) -> Self {
        match aba {
            Aba::Sandbox(id) => Self::Abrir(id.clone()),
            Aba::Projeto(id) => Self::AbrirProjeto(id.clone()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Modo {
    #[default]
    Instancias,
    Logs,
    Testes,
}

/// Os modos de uma aba de projeto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModoDoProjeto {
    #[default]
    Execucao,
    Git,
}

pub enum Dialogo {
    NovoSandbox(PedidoDeSandbox),
    RemoverSandbox(Identificador),
    /// Antes de iniciar um projeto que já teve uma janela em outro lugar.
    OndeAbrir {
        area: AreaDeTrabalho,
        lembrar: bool,
    },
    NovaBranch(String),
    Guardar(String),
    /// Algo no Git que não tem volta.
    ConfirmarGit(OperacaoGit),
}

/// O que é só da tela: nada disto existe para a CLI.
pub struct Visao {
    pub modo: Modo,
    pub modo_do_projeto: ModoDoProjeto,
    pub git: VisaoDoGit,
    pub acoes: bool,
    pub detalhes: bool,
    pub paleta: Option<Paleta>,
    pub dialogo: Option<Dialogo>,
    /// O que já se digitou no pedido de senha da chave SSH.
    pub senha: String,
    pub log: VisaoDoLog,
    pub avisos: Avisos,
    pub demonstracao: bool,
}

/// O que um painel recebe: a sessão para ler, a visão da tela e onde deixar pedidos.
pub struct Cena<'a> {
    pub sessao: &'a Sessao,
    pub visao: &'a mut Visao,
    pub intencoes: &'a mut Vec<Intencao>,
    pub motor: &'a dyn MotorDeSandbox,
}

impl Cena<'_> {
    pub fn pedir(&mut self, intencao: Intencao) {
        self.intencoes.push(intencao);
    }

    /// Um botão para um comando, com o motivo quando ele não pode rodar.
    pub fn botao(&mut self, ui: &mut egui::Ui, id: IdComando, estilo: Estilo) {
        let espec = id.espec();
        let motivo = self.sessao.motivo_desabilitado(id);
        if componentes::botao(ui, Some(espec.icone), espec.rotulo, estilo, motivo.as_deref()).clicked() {
            self.pedir(Intencao::Comando(id));
        }
    }

    pub fn icone(&mut self, ui: &mut egui::Ui, id: IdComando, marcado: bool) {
        let espec = id.espec();
        let motivo = self.sessao.motivo_desabilitado(id);
        let dica = componentes::dica(espec);
        if componentes::botao_de_icone(ui, espec.icone, espec.rotulo, &dica, marcado, motivo.as_deref()).clicked() {
            self.pedir(Intencao::Comando(id));
        }
    }

    pub fn icone_em(&mut self, ui: &mut egui::Ui, alvo: &RefInstancia, id: IdComando) {
        let espec = id.espec();
        let motivo = self.sessao.motivo_para(id, Some(alvo));
        // Vários cartões têm o mesmo botão: o nome acessível diz de quem ele é.
        let nome = format!("{}: {}", espec.rotulo, alvo.nome);
        if componentes::botao_de_icone(ui, espec.icone, &nome, espec.rotulo, false, motivo.as_deref()).clicked() {
            self.pedir(Intencao::ComandoEm(alvo.clone(), id));
        }
    }
}

pub struct Gerenciador {
    sessao: Sessao,
    executor: Executor,
    eventos: Receiver<Evento>,
    visao: Visao,
    guarda: Guarda,
    preferencias: Box<dyn RepositorioDePreferencias>,
    /// Como estão no disco: só grava quando a sessão as muda.
    gravadas: Preferencias,
    abrir: fn(&Path) -> Result<(), String>,
    /// Quando o repositório foi relido, no relógio do egui.
    git_lido_em: f64,
}

impl Gerenciador {
    pub fn novo(ctx: &egui::Context, dependencias: Dependencias) -> Self {
        egui_extras::install_image_loaders(ctx);
        fontes::instalar(ctx);
        let Dependencias { portas, preferencias, abrir, demonstracao } = dependencias;
        let despertador = ctx.clone();
        let (executor, eventos) = Executor::novo(portas, move || despertador.request_repaint());
        let gravadas = preferencias.ler();
        let sessao = Sessao::com_preferencias(gravadas.clone());
        let visao = Visao {
            modo: Modo::default(),
            modo_do_projeto: ModoDoProjeto::default(),
            git: VisaoDoGit::default(),
            acoes: true,
            detalhes: true,
            paleta: None,
            dialogo: None,
            senha: String::new(),
            log: VisaoDoLog::default(),
            avisos: Avisos::default(),
            demonstracao,
        };
        tema::aplicar(ctx, gravadas.tema);
        let app = Self {
            eventos,
            visao,
            guarda: Guarda::default(),
            preferencias,
            gravadas,
            abrir,
            git_lido_em: 0.0,
            executor,
            sessao,
        };
        app.realizar(app.sessao.iniciar());
        app
    }

    fn realizar(&self, efeitos: Vec<Efeito>) {
        for efeito in efeitos {
            self.executor.executar(efeito);
        }
    }

    fn receber(&mut self, ctx: &egui::Context) {
        let eventos: Vec<_> = self.eventos.try_iter().take(EVENTOS_POR_QUADRO).collect();
        if eventos.len() == EVENTOS_POR_QUADRO {
            ctx.request_repaint();
        }
        for evento in eventos {
            let efeitos = self.sessao.aplicar(evento);
            self.realizar(efeitos);
        }
    }

    fn quadro(&mut self, ui: &mut egui::Ui) {
        let mut intencoes = Vec::new();
        let pedindo_senha = self.sessao.pedido_de_senha().is_some();
        if pedindo_senha {
            // Ela pegaria o teclado do campo da senha.
            self.visao.paleta = None;
        }
        if self.visao.dialogo.is_none() && !pedindo_senha {
            intencoes.extend(atalhos(ui.ctx(), self.visao.paleta.is_some()).map(Intencao::Comando));
        }
        let motor = Arc::clone(self.executor.motor());
        let mut cena =
            Cena { sessao: &self.sessao, visao: &mut self.visao, intencoes: &mut intencoes, motor: motor.as_ref() };
        casca::mostrar(ui, &mut cena, telas::mostrar);
        for intencao in intencoes {
            self.atender(ui.ctx(), intencao);
        }
        self.guardar_preferencias();
        self.reler_o_git(ui.ctx());
        if self.visao.modo == Modo::Logs {
            let efeitos = self.sessao.seguir_log_da_selecionada();
            self.realizar(efeitos);
        }
    }

    fn guardar_preferencias(&mut self) {
        if *self.sessao.preferencias() == self.gravadas {
            return;
        }
        // Mesmo se falhar: tentar de novo a cada quadro não ajudaria.
        self.gravadas = self.sessao.preferencias().clone();
        if let Err(erro) = self.preferencias.gravar(&self.gravadas) {
            self.sessao.avisar(Tom::Erro, format!("Não foi possível guardar as preferências: {erro}"));
        }
    }

    /// Enquanto o Git está na tela, acompanha o que o editor e o terminal fazem.
    fn reler_o_git(&mut self, ctx: &egui::Context) {
        if self.visao.modo_do_projeto != ModoDoProjeto::Git || self.sessao.projeto_ativo().is_none() {
            return;
        }
        let agora = ctx.input(|i| i.time);
        if agora - self.git_lido_em >= RELER_O_GIT {
            self.git_lido_em = agora;
            let efeitos = self.sessao.ver_repositorio();
            self.realizar(efeitos);
        }
        ctx.request_repaint_after(Duration::from_secs_f64(RELER_O_GIT));
    }

    fn atender(&mut self, ctx: &egui::Context, intencao: Intencao) {
        match intencao {
            Intencao::Comando(id) => self.comandar(ctx, id),
            Intencao::ComandoEm(alvo, id) => {
                self.sessao.selecionar(alvo);
                self.comandar(ctx, id);
            }
            Intencao::Selecionar(alvo) => self.sessao.selecionar(alvo),
            Intencao::Abrir(id) => self.sessao.abrir(&id),
            Intencao::AbrirProjeto(id) => {
                let efeitos = self.sessao.abrir_projeto(&id);
                self.realizar(efeitos);
            }
            Intencao::Fechar(aba) => self.sessao.fechar(&aba),
            Intencao::NovoSandboxDe(projeto) => self.abrir_novo_sandbox(Some(projeto)),
            Intencao::Criar(pedido) => {
                self.visao.modo = Modo::Instancias;
                let efeitos = self.sessao.criar_sandbox(pedido);
                self.realizar(efeitos);
            }
            Intencao::ConfirmarRemocao => {
                let efeitos = self.sessao.executar(IdComando::RemoverSandbox);
                self.realizar(efeitos);
            }
            Intencao::IniciarLocal { onde, lembrar } => {
                let efeitos = self.sessao.iniciar_local(onde, lembrar);
                self.realizar(efeitos);
            }
            Intencao::PreferirArea(projeto, onde) => self.sessao.preferir_area(&projeto, onde),
            Intencao::Git(operacao) if operacao.apaga() => {
                self.visao.dialogo = Some(Dialogo::ConfirmarGit(operacao));
            }
            Intencao::Git(operacao) | Intencao::GitConfirmado(operacao) => {
                let efeitos = self.sessao.operar_git(operacao);
                self.realizar(efeitos);
            }
            Intencao::ResponderSenha(senha) => {
                let efeitos = self.sessao.responder_senha(senha);
                self.realizar(efeitos);
            }
            Intencao::DesistirDaSenha => {
                let efeitos = self.sessao.desistir_da_senha();
                self.realizar(efeitos);
            }
            Intencao::VerDiferenca(arquivo) => {
                let efeitos = self.sessao.ver_diferenca(arquivo);
                self.realizar(efeitos);
            }
            Intencao::AbrirArquivo(caminho) => {
                let caminho = self.sessao.projeto_ativo().map(|p| p.raiz.join(caminho));
                if let Some(Err(erro)) = caminho.map(|c| (self.abrir)(&c)) {
                    self.sessao.avisar(Tom::Erro, erro);
                }
            }
        }
    }

    /// Todo comando passa por aqui. Os que só mexem na tela terminam aqui; os outros
    /// seguem para a sessão.
    fn comandar(&mut self, ctx: &egui::Context, id: IdComando) {
        use IdComando as C;
        if let Some(motivo) = self.sessao.motivo_desabilitado(id) {
            self.sessao.avisar(Tom::Neutro, motivo);
            return;
        }
        match id {
            C::NovoSandbox => self.abrir_novo_sandbox(None),
            C::RemoverSandbox => {
                self.visao.dialogo = self.sessao.ativo().map(|s| Dialogo::RemoverSandbox(s.id.clone()));
            }
            C::AbrirPastaDeDados => self.abrir_pasta_de_dados(),
            C::IniciarLocal => {
                self.visao.modo_do_projeto = ModoDoProjeto::Execucao;
                match self.sessao.pergunta_de_area().cloned() {
                    Some(area) => self.visao.dialogo = Some(Dialogo::OndeAbrir { area, lembrar: false }),
                    None => {
                        let efeitos = self.sessao.executar(id);
                        self.realizar(efeitos);
                    }
                }
            }
            C::FazerCommit => self.fazer_commit(ctx),
            C::NovaBranch => self.visao.dialogo = Some(Dialogo::NovaBranch(String::new())),
            C::GuardarAlteracoes => self.visao.dialogo = Some(Dialogo::Guardar(String::new())),
            C::CancelarMerge => self.atender(ctx, Intencao::Git(OperacaoGit::CancelarMerge)),
            C::SeguirFim => {
                if self.sessao.projeto_ativo().is_some() {
                    self.visao.modo_do_projeto = ModoDoProjeto::Execucao;
                } else {
                    self.visao.modo = Modo::Logs;
                }
                self.visao.log.ir_para_o_fim();
            }
            C::CopiarLog => {
                let buffer = self.sessao.fonte().and_then(|fonte| self.sessao.log(&fonte));
                if let Some(buffer) = buffer {
                    ctx.copy_text(self.visao.log.texto(buffer));
                    self.sessao.avisar(Tom::Sucesso, "Log copiado");
                }
            }
            C::VerInstancias => self.visao.modo = Modo::Instancias,
            C::VerExecucao => self.visao.modo_do_projeto = ModoDoProjeto::Execucao,
            C::VerGit => {
                self.visao.modo_do_projeto = ModoDoProjeto::Git;
                let efeitos = self.sessao.ver_repositorio();
                self.realizar(efeitos);
            }
            C::AlternarAcoes => self.visao.acoes ^= true,
            C::AlternarDetalhes => self.visao.detalhes ^= true,
            C::Paleta => {
                self.visao.paleta = if self.visao.paleta.is_some() { None } else { Some(Paleta::default()) };
            }
            C::AlternarTema => {
                let escuro = tema::Tokens::de(ctx).escuro;
                self.sessao.mudar_tema(if escuro { Tema::Claro } else { Tema::Escuro });
            }
            C::Sair => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            _ => {
                if id == C::VerLogs {
                    self.visao.modo = Modo::Logs;
                }
                let efeitos = self.sessao.executar(id);
                self.realizar(efeitos);
            }
        }
    }

    fn abrir_novo_sandbox(&mut self, projeto: Option<Identificador>) {
        if let Some(motivo) = self.sessao.motivo_desabilitado(IdComando::NovoSandbox) {
            self.sessao.avisar(Tom::Neutro, motivo);
            return;
        }
        let do_ativo = || self.sessao.ativo().map(|s| s.projeto.clone());
        let existe = |id: &Identificador| self.sessao.projeto(id).is_some();
        let primeiro = || self.sessao.projetos().first().map(|p: &Projeto| p.id.clone());
        let projeto = projeto.or_else(do_ativo).filter(existe).or_else(primeiro);
        self.visao.dialogo = projeto.map(|projeto| {
            Dialogo::NovoSandbox(PedidoDeSandbox { projeto, quantidade: 1, rede: ppgs_dominio::Rede::Isolada })
        });
    }

    fn abrir_pasta_de_dados(&mut self) {
        let pasta = self.sessao.selecionada().and_then(|(alvo, _)| self.executor.motor().pasta_de_dados(alvo));
        let resultado = match pasta {
            Some(pasta) => (self.abrir)(&pasta),
            None => Err("Esta instância não tem pasta de dados".into()),
        };
        if let Err(erro) = resultado {
            self.sessao.avisar(Tom::Erro, erro);
        }
    }

    /// Sem mensagem, leva até onde ela se escreve em vez de só reclamar.
    fn fazer_commit(&mut self, ctx: &egui::Context) {
        self.visao.modo_do_projeto = ModoDoProjeto::Git;
        let operacao = self.visao.git.commit(&self.sessao);
        if matches!(&operacao, OperacaoGit::Commit { mensagem, .. } if mensagem.trim().is_empty()) {
            self.visao.git.ir_para_a_mensagem();
        }
        self.atender(ctx, Intencao::Git(operacao));
    }
}

/// Os comandos cujo atalho foi apertado neste quadro. Com a paleta aberta, só o
/// dela vale; enquanto se digita, uma tecla sem Ctrl é do texto (menos as F).
fn atalhos(ctx: &egui::Context, com_paleta: bool) -> impl Iterator<Item = IdComando> + use<> {
    let digitando = ctx.text_edit_focused();
    let mut pedidos = Vec::new();
    for comando in COMANDOS {
        let Some(atalho) = comando.atalho else { continue };
        let do_texto = digitando && !atalho.ctrl && !atalho.tecla.starts_with('F');
        if do_texto || (com_paleta && comando.id != IdComando::Paleta) {
            continue;
        }
        let Some(tecla) = Key::from_name(atalho.tecla) else { continue };
        let mut modificadores = Modifiers::NONE;
        modificadores.command = atalho.ctrl;
        modificadores.shift = atalho.shift;
        modificadores.alt = atalho.alt;
        if ctx.input_mut(|i| i.consume_key(modificadores, tecla)) {
            pedidos.push(comando.id);
        }
    }
    pedidos.into_iter()
}

impl eframe::App for Gerenciador {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.receber(ctx);
        tema::aplicar(ctx, self.sessao.preferencias().tema);
        self.visao.avisos.receber(ctx, self.sessao.tomar_avisos());
        // Para as contagens de "há quanto tempo" e os avisos que somem sozinhos.
        ctx.request_repaint_after(Duration::from_secs(5));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let mut guarda = std::mem::take(&mut self.guarda);
        if let Some(erro) = guarda.proteger(|| self.quadro(ui)) {
            log::error!("pânico ao desenhar: {erro}");
            self.sessao.avisar(Tom::Erro, format!("Algo deu errado ao desenhar a tela: {erro}"));
            ui.ctx().request_repaint();
        }
        self.guarda = guarda;
    }
}

#[cfg(test)]
#[path = "app_testes.rs"]
mod testes;
