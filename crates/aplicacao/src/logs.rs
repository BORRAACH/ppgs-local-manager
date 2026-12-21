//! O log de um programa em memória, com tamanho limitado.

use std::collections::VecDeque;

use ppgs_dominio::{Identificador, RefInstancia};

use crate::portas::LinhaBruta;

/// De onde vem um log.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FonteDeLog {
    Instancia(RefInstancia),
    /// Um projeto rodando direto na máquina.
    Local(Identificador),
    /// Um programa dentro de um ambiente.
    Servico {
        ambiente: Identificador,
        servico: Identificador,
    },
}

impl std::fmt::Display for FonteDeLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Instancia(alvo) => alvo.fmt(f),
            Self::Local(projeto) => projeto.fmt(f),
            Self::Servico { ambiente, servico } => write!(f, "{ambiente}/{servico}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fluxo {
    Saida,
    Erro,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nivel {
    Info,
    Aviso,
    Erro,
}

impl Nivel {
    /// Palpite pelo texto. O fluxo de erro não entra na conta: muito programa
    /// escreve mensagem comum nele.
    pub fn do_texto(texto: &str) -> Self {
        let texto = texto.to_lowercase();
        let contem = |palavras: &[&str]| palavras.iter().any(|p| texto.contains(p));
        if contem(&["traceback", "erro", "exception", "exceção", "crítico", "critical", "fatal", "panic"]) {
            Self::Erro
        } else if contem(&["aviso", "warn", "falha", "não foi possível"]) {
            Self::Aviso
        } else {
            Self::Info
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDeLog {
    /// Posição desde o começo do acompanhamento; não muda quando linhas antigas saem.
    pub numero: u64,
    pub quando: Option<String>,
    pub fluxo: Fluxo,
    pub nivel: Nivel,
    pub texto: String,
}

#[derive(Clone, Debug, Default)]
pub struct BufferDeLog {
    linhas: VecDeque<LinhaDeLog>,
    recebidas: u64,
    /// A data da linha mais recente, para retomar sem repetir.
    ultima: Option<String>,
    /// Linhas até esta data já foram vistas num acompanhamento anterior.
    marco: Option<String>,
}

impl BufferDeLog {
    pub const CAPACIDADE: usize = 20_000;
    /// Uma linha maior que isto é cortada: um despejo binário não pode travar a tela.
    const MAIOR_LINHA: usize = 4096;

    /// Retoma o acompanhamento; devolve a partir de quando pedir as linhas.
    pub fn retomar(&mut self) -> Option<String> {
        self.marco.clone_from(&self.ultima);
        self.marco.clone()
    }

    pub fn receber(&mut self, linha: LinhaBruta) {
        if let (Some(marco), Some(quando)) = (&self.marco, &linha.quando)
            && quando <= marco
        {
            return;
        }
        if linha.quando > self.ultima {
            self.ultima.clone_from(&linha.quando);
        }
        let mut texto = linha.texto;
        if texto.len() > Self::MAIOR_LINHA {
            let corte = (0..=Self::MAIOR_LINHA).rev().find(|i| texto.is_char_boundary(*i)).unwrap_or(0);
            texto.truncate(corte);
            texto.push_str(" … (linha cortada)");
        }
        self.recebidas += 1;
        let nivel = Nivel::do_texto(&texto);
        self.linhas.push_back(LinhaDeLog {
            numero: self.recebidas,
            quando: linha.quando,
            fluxo: linha.fluxo,
            nivel,
            texto,
        });
        if self.linhas.len() > Self::CAPACIDADE {
            self.linhas.pop_front();
        }
    }

    pub fn limpar(&mut self) {
        self.linhas.clear();
    }

    pub fn linhas(&self) -> &VecDeque<LinhaDeLog> {
        &self.linhas
    }

    /// Quantas linhas chegaram desde o começo; muda sempre que algo novo chega.
    pub fn recebidas(&self) -> u64 {
        self.recebidas
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn linha(quando: &str, texto: &str) -> LinhaBruta {
        LinhaBruta { quando: Some(quando.into()), fluxo: Fluxo::Saida, texto: texto.into() }
    }

    #[test]
    fn retomar_nao_repete_o_que_ja_chegou() {
        let mut buffer = BufferDeLog::default();
        buffer.receber(linha("2026-01-01T10:00:01", "a"));
        buffer.receber(linha("2026-01-01T10:00:02", "b"));
        assert_eq!(buffer.retomar().as_deref(), Some("2026-01-01T10:00:02"));
        for (quando, texto) in [("2026-01-01T10:00:02", "b"), ("2026-01-01T10:00:03", "c")] {
            buffer.receber(linha(quando, texto));
        }
        let textos: Vec<_> = buffer.linhas().iter().map(|l| l.texto.as_str()).collect();
        assert_eq!(textos, ["a", "b", "c"]);
    }

    #[test]
    fn o_buffer_nao_cresce_sem_limite_e_corta_linha_gigante_sem_quebrar_acento() {
        let mut buffer = BufferDeLog::default();
        for i in 0..BufferDeLog::CAPACIDADE + 10 {
            buffer.receber(linha("2026", &i.to_string()));
        }
        assert_eq!(buffer.linhas().len(), BufferDeLog::CAPACIDADE);
        buffer.receber(linha("2026", &"ã".repeat(BufferDeLog::MAIOR_LINHA)));
        assert!(buffer.linhas().back().unwrap().texto.len() < BufferDeLog::MAIOR_LINHA + 64);
    }
}
