//! As operações de Git, usadas pela CLI (direto) e pela GUI (pelo executor).

use ppgs_dominio::{OperacaoGit, Projeto};

use crate::portas::{ErroDoGit, Repositorios};

/// Confere a operação contra o repositório como ele está agora, e não como a tela o
/// viu, e só então a roda.
pub fn operar(
    repositorios: &dyn Repositorios,
    projeto: &Projeto,
    operacao: &OperacaoGit,
    progresso: &mut dyn FnMut(&str),
) -> Result<(), ErroDoGit> {
    match repositorios.ver(projeto)?.impede(operacao) {
        Some(motivo) => Err(motivo.into()),
        None => repositorios.operar(projeto, operacao, progresso),
    }
}
