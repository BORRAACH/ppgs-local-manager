use std::path::{Path, PathBuf};

/// O que aconteceu com um arquivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mudanca {
    Novo,
    Modificado,
    Removido,
    Renomeado,
}

impl Mudanca {
    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Novo => "novo",
            Self::Modificado => "modificado",
            Self::Removido => "removido",
            Self::Renomeado => "renomeado",
        }
    }
}

/// Um arquivo diferente do último commit. Pode estar na fila e fora dela ao mesmo
/// tempo: preparado e depois editado de novo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArquivoAlterado {
    /// Relativo à raiz do repositório.
    pub caminho: PathBuf,
    /// O nome de antes, quando foi renomeado.
    pub de: Option<PathBuf>,
    /// O que entra no próximo commit.
    pub fila: Option<Mudanca>,
    /// O que ainda não entra.
    pub fora: Option<Mudanca>,
    pub conflito: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    /// `master`, ou `origin/master` quando é remota.
    pub nome: String,
    pub remota: bool,
    pub atual: bool,
    pub upstream: Option<String>,
    /// Se tudo o que há nela já está na branch atual.
    pub mesclada: bool,
    pub assunto: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub autor: String,
    /// Segundos desde 1970.
    pub quando: i64,
    pub assunto: String,
    /// Se já está em alguma branch remota.
    pub enviado: bool,
}

impl Commit {
    pub fn curto(&self) -> &str {
        self.hash.get(..7).unwrap_or(&self.hash)
    }
}

/// Alterações guardadas para depois (um *stash*).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guardado {
    /// O que o identifica: a posição na pilha muda, o hash não.
    pub hash: String,
    pub quando: i64,
    pub texto: String,
}

/// O retrato de um repositório.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repositorio {
    /// `None` quando se está num commit solto, fora de qualquer branch.
    pub branch: Option<String>,
    pub upstream: Option<String>,
    /// Commits que faltam enviar e que faltam puxar.
    pub adiante: usize,
    pub atras: usize,
    /// Há um merge pela metade.
    pub mesclando: bool,
    /// Há ao menos um remoto configurado.
    pub tem_remoto: bool,
    pub arquivos: Vec<ArquivoAlterado>,
    pub branches: Vec<Branch>,
    /// Do mais novo para o mais antigo, até um limite.
    pub commits: Vec<Commit>,
    pub guardados: Vec<Guardado>,
}

impl Repositorio {
    pub fn conflitos(&self) -> impl Iterator<Item = &ArquivoAlterado> {
        self.arquivos.iter().filter(|a| a.conflito)
    }

    pub fn na_fila(&self) -> impl Iterator<Item = &ArquivoAlterado> {
        self.arquivos.iter().filter(|a| a.fila.is_some() && !a.conflito)
    }

    pub fn fora_da_fila(&self) -> impl Iterator<Item = &ArquivoAlterado> {
        self.arquivos.iter().filter(|a| a.fora.is_some() && !a.conflito)
    }

    pub fn arquivo(&self, caminho: &Path) -> Option<&ArquivoAlterado> {
        self.arquivos.iter().find(|a| a.caminho == caminho)
    }

    /// Por que uma operação não faz sentido agora, em palavras para o usuário.
    pub fn impede(&self, operacao: &OperacaoGit) -> Option<String> {
        use OperacaoGit as O;
        let se = |condicao: bool, motivo: &str| condicao.then(|| motivo.to_owned());
        let sem_branch = || se(self.branch.is_none(), "Você está num commit solto: crie ou troque de branch primeiro");
        let no_meio = || se(self.mesclando, "Há um merge pela metade: conclua com um commit ou cancele");
        let sem_remoto = || se(!self.tem_remoto, "O repositório não tem um remoto configurado");
        match operacao {
            O::Preparar(quais) | O::Retirar(quais) | O::Descartar(quais) => se(quais.is_empty(), "Nenhum arquivo"),
            O::Commit { mensagem, .. } => se(self.conflitos().next().is_some(), "Resolva os conflitos primeiro")
                .or_else(|| se(self.na_fila().next().is_none() && !self.mesclando, "A fila está vazia"))
                .or_else(|| se(mensagem.trim().is_empty(), "Escreva a mensagem do commit")),
            O::CriarBranch(nome) => se(nome.trim().is_empty(), "Dê um nome à branch")
                .or_else(|| se(self.branches.iter().any(|b| !b.remota && b.nome == nome.trim()), "Já existe")),
            O::TrocarBranch { .. } => no_meio(),
            O::ApagarBranch { nome, .. } => {
                se(self.branch.as_ref() == Some(nome), "É a branch atual: troque para outra antes")
            }
            O::Mesclar(nome) => no_meio()
                .or_else(sem_branch)
                .or_else(|| se(self.branch.as_ref() == Some(nome), "É a branch atual"))
                .or_else(|| {
                    let branch = self.branches.iter().find(|b| &b.nome == nome);
                    se(branch.is_some_and(|b| b.mesclada), "Tudo o que há nela já está na branch atual")
                }),
            O::CancelarMerge => se(!self.mesclando, "Nenhum merge em andamento"),
            O::Buscar => sem_remoto(),
            O::Puxar => sem_remoto()
                .or_else(sem_branch)
                .or_else(|| se(self.upstream.is_none(), "Esta branch ainda não está no remoto: envie-a primeiro"))
                .or_else(no_meio),
            O::Enviar => sem_remoto().or_else(sem_branch).or_else(|| {
                se(self.atras > 0 && self.adiante > 0, "O remoto tem commits que faltam aqui: mescle-os antes")
                    .or_else(|| se(self.upstream.is_some() && self.adiante == 0, "Nada a enviar"))
            }),
            O::Guardar { .. } => no_meio().or_else(|| se(self.arquivos.is_empty(), "Nenhuma alteração para guardar")),
            O::AplicarGuardado { .. } => no_meio(),
            O::ApagarGuardado(_) => None,
            O::DesfazerCommit => no_meio().or_else(|| match self.commits.as_slice() {
                [] => Some("Ainda não há commits".into()),
                [_] => Some("É o primeiro commit do repositório".into()),
                [ultimo, ..] => se(ultimo.enviado, "O último commit já foi enviado"),
            }),
        }
    }
}

/// O que se pode fazer com um repositório. Nenhuma opção força um envio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OperacaoGit {
    /// Põe na fila do próximo commit.
    Preparar(Vec<PathBuf>),
    Retirar(Vec<PathBuf>),
    /// Joga fora o que não está na fila; um arquivo novo é apagado.
    Descartar(Vec<PathBuf>),
    Commit {
        mensagem: String,
        /// Roda antes o que o projeto pede (`antes_do_commit`).
        preparo: bool,
    },
    /// Cria a partir do commit atual e troca para ela.
    CriarBranch(String),
    TrocarBranch {
        nome: String,
        remota: bool,
    },
    ApagarBranch {
        nome: String,
        /// Mesmo que se percam commits.
        forcar: bool,
    },
    Mesclar(String),
    CancelarMerge,
    Buscar,
    Puxar,
    Enviar,
    Guardar {
        mensagem: String,
    },
    AplicarGuardado {
        hash: String,
    },
    ApagarGuardado(String),
    /// Desfaz o commit e mantém as alterações na fila.
    DesfazerCommit,
}

impl OperacaoGit {
    /// Se apaga algo que não volta: pede confirmação.
    pub fn apaga(&self) -> bool {
        match self {
            Self::Descartar(_) | Self::ApagarGuardado(_) | Self::CancelarMerge => true,
            Self::ApagarBranch { forcar, .. } => *forcar,
            _ => false,
        }
    }

    /// O que dizer enquanto roda e quando dá certo.
    pub fn textos(&self) -> (String, String) {
        let arquivos = |quais: &[PathBuf]| match quais {
            [um] => um.display().to_string(),
            varios => format!("{} arquivos", varios.len()),
        };
        let par = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        match self {
            Self::Preparar(q) => (format!("Preparando {}", arquivos(q)), format!("Na fila: {}", arquivos(q))),
            Self::Retirar(q) => (format!("Retirando {}", arquivos(q)), format!("Fora da fila: {}", arquivos(q))),
            Self::Descartar(q) => (format!("Descartando {}", arquivos(q)), format!("Descartado: {}", arquivos(q))),
            Self::Commit { .. } => par("Fazendo o commit", "Commit feito"),
            Self::CriarBranch(n) => (format!("Criando {n}"), format!("Agora em {n}")),
            Self::TrocarBranch { nome, .. } => (format!("Trocando para {nome}"), format!("Agora em {nome}")),
            Self::ApagarBranch { nome, .. } => (format!("Apagando {nome}"), format!("Branch {nome} apagada")),
            Self::Mesclar(n) => (format!("Mesclando {n}"), format!("{n} mesclada")),
            Self::CancelarMerge => par("Cancelando o merge", "Merge cancelado"),
            Self::Buscar => par("Buscando no remoto", "Busca concluída"),
            Self::Puxar => par("Puxando do remoto", "Commits puxados"),
            Self::Enviar => par("Enviando ao remoto", "Commits enviados"),
            Self::Guardar { .. } => par("Guardando as alterações", "Alterações guardadas"),
            Self::AplicarGuardado { .. } => par("Aplicando as alterações guardadas", "Alterações aplicadas"),
            Self::ApagarGuardado(_) => par("Apagando as alterações guardadas", "Alterações guardadas apagadas"),
            Self::DesfazerCommit => par("Desfazendo o último commit", "Commit desfeito: as alterações estão na fila"),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn commit(enviado: bool) -> Commit {
        Commit { hash: "a".repeat(40), autor: "eu".into(), quando: 0, assunto: "x".into(), enviado }
    }

    #[test]
    fn um_commit_ja_enviado_nao_pode_ser_desfeito() {
        let mut repo = Repositorio { commits: vec![commit(false), commit(true)], ..Default::default() };
        assert_eq!(repo.impede(&OperacaoGit::DesfazerCommit), None);
        repo.commits.remove(0);
        repo.commits.push(commit(true));
        assert!(repo.impede(&OperacaoGit::DesfazerCommit).is_some());
    }

    #[test]
    fn um_merge_sem_conflitos_pode_ser_concluido_com_a_fila_vazia() {
        let fazer = OperacaoGit::Commit { mensagem: "m".into(), preparo: false };
        let mut repo = Repositorio::default();
        assert!(repo.impede(&fazer).is_some());
        repo.mesclando = true;
        assert_eq!(repo.impede(&fazer), None);
        repo.arquivos.push(ArquivoAlterado {
            caminho: "a".into(),
            de: None,
            fila: None,
            fora: Some(Mudanca::Modificado),
            conflito: true,
        });
        assert!(repo.impede(&fazer).is_some());
    }

    #[test]
    fn o_que_perde_trabalho_pede_confirmacao() {
        assert!(OperacaoGit::Descartar(vec!["a".into()]).apaga());
        assert!(OperacaoGit::ApagarBranch { nome: "x".into(), forcar: true }.apaga());
        assert!(!OperacaoGit::ApagarBranch { nome: "x".into(), forcar: false }.apaga());
        assert!(!OperacaoGit::DesfazerCommit.apaga());
    }
}
