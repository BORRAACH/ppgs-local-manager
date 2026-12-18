//! A parte da sessão que cuida do Git dos projetos.

use std::path::{Path, PathBuf};

use ppgs_dominio::{Identificador, OperacaoGit, Projeto, Repositorio};

use super::{Ocupa, SEM_PROJETO, Sessao, Tom};
use crate::comandos::IdComando;
use crate::eventos::{ArquivoVisto, Efeito, IdTarefa};
use crate::portas::Senha;

/// A diferença aberta na tela. Sem texto, ainda está a caminho.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diferenca {
    pub arquivo: ArquivoVisto,
    pub texto: Option<Result<String, String>>,
}

/// Uma operação parada até alguém dizer a senha da chave SSH.
#[derive(Clone, Debug, PartialEq)]
pub struct PedidoDeSenha {
    pub(super) projeto: Box<Projeto>,
    pub(super) operacao: OperacaoGit,
    pub(super) chave: PathBuf,
    /// A última senha digitada não era a da chave.
    pub recusada: bool,
    /// Há uma senha sendo conferida.
    pub conferindo: bool,
}

impl PedidoDeSenha {
    pub fn chave(&self) -> &Path {
        &self.chave
    }

    /// O que está esperando, como em "Buscando no remoto".
    pub fn operacao(&self) -> String {
        self.operacao.textos().0
    }

    pub fn projeto(&self) -> &str {
        &self.projeto.nome
    }
}

/// O que se sabe do repositório de um projeto.
#[derive(Clone, Debug, Default)]
pub struct EstadoDoGit {
    /// `None` até a primeira leitura; um erro quando não dá para ler.
    pub repositorio: Option<Result<Box<Repositorio>, String>>,
    pub diferenca: Option<Diferenca>,
    /// Quantos commits foram feitos por aqui: quando muda, a mensagem já foi usada.
    pub commits_feitos: u64,
    pub(super) lendo: usize,
    commit: Option<IdTarefa>,
}

impl EstadoDoGit {
    pub fn visto(&self) -> Option<&Repositorio> {
        self.repositorio.as_ref()?.as_ref().ok().map(Box::as_ref)
    }
}

impl Sessao {
    pub fn git(&self, projeto: &Identificador) -> Option<&EstadoDoGit> {
        self.git.get(projeto)
    }

    /// O repositório do projeto aberto, se já foi lido.
    pub fn repositorio(&self) -> Option<&Repositorio> {
        self.git.get(&self.projeto_ativo()?.id)?.visto()
    }

    /// Relê o repositório do projeto aberto, a menos que uma leitura esteja a caminho.
    pub fn ver_repositorio(&mut self) -> Vec<Efeito> {
        let Some(projeto) = self.projeto_ativo().cloned() else { return Vec::new() };
        let estado = self.git.entry(projeto.id.clone()).or_default();
        if estado.lendo > 0 {
            return Vec::new();
        }
        estado.lendo += 1;
        vec![Efeito::VerRepositorio(Box::new(projeto))]
    }

    pub fn ver_diferenca(&mut self, arquivo: ArquivoVisto) -> Vec<Efeito> {
        let Some(projeto) = self.projeto_ativo().cloned() else { return Vec::new() };
        let estado = self.git.entry(projeto.id.clone()).or_default();
        // O texto velho fica até o novo chegar, para a tela não piscar.
        if estado.diferenca.as_ref().is_none_or(|d| d.arquivo != arquivo) {
            estado.diferenca = Some(Diferenca { arquivo: arquivo.clone(), texto: None });
        }
        vec![Efeito::VerDiferenca { projeto: Box::new(projeto), arquivo }]
    }

    /// Por que uma operação não pode rodar agora no projeto aberto.
    pub fn motivo_de(&self, operacao: &OperacaoGit) -> Option<String> {
        let Some(projeto) = self.projeto_ativo() else { return Some(SEM_PROJETO.into()) };
        if let Some(tarefa) = self.tarefa_em(&Ocupa::Git(projeto.id.clone())) {
            return Some(format!("Aguarde: {}", tarefa.titulo));
        }
        match self.git.get(&projeto.id).and_then(|g| g.repositorio.as_ref()) {
            None => Some("Lendo o repositório…".into()),
            Some(Err(erro)) => Some(erro.clone()),
            Some(Ok(repositorio)) => repositorio.impede(operacao),
        }
    }

    /// Roda uma operação no projeto aberto. Quem chama já confirmou as que apagam.
    pub fn operar_git(&mut self, operacao: OperacaoGit) -> Vec<Efeito> {
        if let Some(motivo) = self.motivo_de(&operacao) {
            self.avisar(Tom::Neutro, motivo);
            return Vec::new();
        }
        let Some(projeto) = self.projeto_ativo().cloned() else { return Vec::new() };
        let (titulo, sucesso) = operacao.textos();
        let tarefa = self.nova_tarefa(titulo, sucesso, Some(Ocupa::Git(projeto.id.clone())));
        if matches!(operacao, OperacaoGit::Commit { .. }) {
            self.git.entry(projeto.id.clone()).or_default().commit = Some(tarefa);
        }
        vec![Efeito::OperarGit { tarefa, projeto: Box::new(projeto), operacao }]
    }

    /// A senha que está sendo pedida agora. Com mais de uma, vale a mais antiga.
    pub fn pedido_de_senha(&self) -> Option<&PedidoDeSenha> {
        self.senhas_pedidas.values().next()
    }

    pub fn responder_senha(&mut self, senha: Senha) -> Vec<Efeito> {
        let Some((tarefa, pedido)) = self.senhas_pedidas.iter_mut().next() else { return Vec::new() };
        if std::mem::replace(&mut pedido.conferindo, true) {
            return Vec::new();
        }
        let PedidoDeSenha { projeto, operacao, chave, .. } = pedido.clone();
        vec![Efeito::DestrancarChave { tarefa: *tarefa, projeto, operacao, chave, senha }]
    }

    /// Desiste da operação que esperava pela senha.
    pub fn desistir_da_senha(&mut self) -> Vec<Efeito> {
        let Some((&id, pedido)) = self.senhas_pedidas.iter().next() else { return Vec::new() };
        // A resposta está a caminho e decide o que acontece.
        if pedido.conferindo {
            return Vec::new();
        }
        let projeto = pedido.projeto.id.clone();
        self.senhas_pedidas.remove(&id);
        if let Some(tarefa) = self.tarefas.remove(&id) {
            self.avisar(Tom::Neutro, format!("{}: cancelado, sem a senha da chave SSH", tarefa.titulo));
        }
        self.git_concluido(&projeto, id, false)
    }

    pub(super) fn pedir_senha(&mut self, id: IdTarefa, pedido: PedidoDeSenha) {
        if let Some(tarefa) = self.tarefas.get_mut(&id) {
            tarefa.mensagem = "Esperando a senha da chave SSH".into();
            self.senhas_pedidas.insert(id, pedido);
        }
    }

    pub(super) fn chave_destrancada(&mut self, id: IdTarefa) {
        self.senhas_pedidas.remove(&id);
        if let Some(tarefa) = self.tarefas.get_mut(&id) {
            tarefa.mensagem.clear();
        }
    }

    /// A operação de um comando que não precisa de mais nada além do repositório.
    pub fn operacao_do_comando(&self, id: IdComando) -> Option<OperacaoGit> {
        use OperacaoGit as O;
        let caminhos = |da_fila: bool| -> Vec<PathBuf> {
            let Some(r) = self.repositorio() else { return Vec::new() };
            if da_fila {
                r.na_fila().map(|a| a.caminho.clone()).collect()
            } else {
                r.fora_da_fila().map(|a| a.caminho.clone()).collect()
            }
        };
        Some(match id {
            IdComando::PrepararTudo => O::Preparar(caminhos(false)),
            IdComando::RetirarTudo => O::Retirar(caminhos(true)),
            IdComando::Buscar => O::Buscar,
            IdComando::Puxar => O::Puxar,
            IdComando::Enviar => O::Enviar,
            IdComando::DesfazerCommit => O::DesfazerCommit,
            IdComando::CancelarMerge => O::CancelarMerge,
            _ => return None,
        })
    }

    pub(super) fn motivo_git(&self, id: IdComando) -> Option<String> {
        // Os três que pedem um texto são conferidos como se ele já existisse.
        let operacao = self.operacao_do_comando(id).unwrap_or_else(|| match id {
            IdComando::FazerCommit => OperacaoGit::Commit { mensagem: "-".into(), preparo: false },
            IdComando::GuardarAlteracoes => OperacaoGit::Guardar { mensagem: String::new() },
            // Um nome com espaço nunca existe no Git.
            _ => OperacaoGit::CriarBranch("nova branch".into()),
        });
        self.motivo_de(&operacao)
    }

    pub(super) fn executar_git(&mut self, id: IdComando) -> Vec<Efeito> {
        self.operacao_do_comando(id).map(|operacao| self.operar_git(operacao)).unwrap_or_default()
    }

    pub(super) fn repositorio_visto(
        &mut self,
        id: &Identificador,
        visto: Result<Box<Repositorio>, String>,
    ) -> Vec<Efeito> {
        let estado = self.git.entry(id.clone()).or_default();
        estado.lendo = estado.lendo.saturating_sub(1);
        let aberta = estado.diferenca.as_ref().map(|d| d.arquivo.clone());
        // A diferença aberta segue o arquivo; se ele saiu daquele lado da fila, fecha.
        let ainda_existe = |a: &ArquivoVisto| {
            let arquivo = visto.as_ref().ok().and_then(|r| r.arquivo(&a.caminho));
            arquivo.is_some_and(|x| x.conflito || if a.da_fila { x.fila.is_some() } else { x.fora.is_some() })
        };
        let manter = aberta.filter(|a| ainda_existe(a));
        estado.repositorio = Some(visto);
        match manter {
            Some(arquivo) if self.projeto_ativo().is_some_and(|p| &p.id == id) => self.ver_diferenca(arquivo),
            Some(_) => Vec::new(),
            None => {
                if let Some(estado) = self.git.get_mut(id) {
                    estado.diferenca = None;
                }
                Vec::new()
            }
        }
    }

    pub(super) fn diferenca_vista(
        &mut self,
        id: &Identificador,
        arquivo: &ArquivoVisto,
        texto: Result<String, String>,
    ) {
        let aberta = self.git.get_mut(id).and_then(|g| g.diferenca.as_mut());
        if let Some(diferenca) = aberta.filter(|d| &d.arquivo == arquivo) {
            diferenca.texto = Some(texto);
        }
    }

    pub(super) fn git_concluido(&mut self, id: &Identificador, tarefa: IdTarefa, deu_certo: bool) -> Vec<Efeito> {
        let Some(projeto) = self.projeto(id).cloned() else { return Vec::new() };
        let estado = self.git.entry(id.clone()).or_default();
        if estado.commit == Some(tarefa) {
            estado.commit = None;
            estado.commits_feitos += u64::from(deu_certo);
        }
        // Mesmo com outra leitura a caminho: ela pode ter começado antes da operação.
        estado.lendo += 1;
        let mut efeitos = vec![Efeito::VerRepositorio(Box::new(projeto))];
        // Trocar de branch, puxar ou descartar muda os arquivos abertos no editor.
        efeitos.extend(self.reler_arquivos(id));
        efeitos
    }
}
