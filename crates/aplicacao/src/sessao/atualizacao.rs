//! A atualização do próprio gerenciador: oferecer, acompanhar e saber quando reabrir.

use super::{Sessao, Tom};
use crate::eventos::Efeito;
use crate::portas::Avanco;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Atualizacao {
    /// A que está aberta é a mais recente, até onde se sabe.
    #[default]
    EmDia,
    /// Esta cópia não tem como se atualizar, e por quê.
    Indisponivel(String),
    Disponivel(String),
    EmAndamento {
        numero: u64,
        versao: String,
        avanco: Avanco,
    },
    /// A nova já está no lugar: falta fechar esta e abrir a outra.
    Instalada,
    Falhou {
        versao: String,
        erro: String,
    },
}

impl Sessao {
    pub fn atualizacao(&self) -> &Atualizacao {
        &self.atualizacao
    }

    /// Se há uma versão nova esperando o usuário decidir.
    pub fn tem_atualizacao(&self) -> bool {
        matches!(self.atualizacao, Atualizacao::Disponivel(_) | Atualizacao::Falhou { .. })
    }

    pub fn atualizando(&self) -> bool {
        matches!(self.atualizacao, Atualizacao::EmAndamento { .. } | Atualizacao::Instalada)
    }

    pub(super) fn motivo_sem_atualizacao(&self) -> Option<String> {
        match &self.atualizacao {
            Atualizacao::EmDia => Some("O gerenciador já está na versão mais recente".into()),
            Atualizacao::Indisponivel(motivo) => Some(motivo.clone()),
            _ => None,
        }
    }

    /// O que se perderia ao fechar o gerenciador agora.
    pub fn motivo_para_nao_reabrir(&self) -> Option<String> {
        match self.nao_salvos().as_slice() {
            [] => self.tarefas.values().next().map(|t| format!("Aguarde: {}", t.titulo)),
            [(_, arquivo)] => Some(format!("Salve antes o arquivo {}", arquivo.display())),
            varios => Some(format!("Salve antes os {} arquivos alterados no editor", varios.len())),
        }
    }

    /// Se a versão nova está no lugar e nada se perde ao fechar esta.
    pub fn pode_reabrir(&self) -> bool {
        self.atualizacao == Atualizacao::Instalada && self.motivo_para_nao_reabrir().is_none()
    }

    /// Olha de novo se o código mudou.
    pub fn procurar_atualizacao(&self) -> Vec<Efeito> {
        if self.atualizando() { Vec::new() } else { vec![Efeito::ProcurarAtualizacao] }
    }

    pub fn instalar_atualizacao(&mut self) -> Vec<Efeito> {
        let (Atualizacao::Disponivel(versao) | Atualizacao::Falhou { versao, .. }) = &self.atualizacao else {
            return Vec::new();
        };
        let versao = versao.clone();
        if let Some(motivo) = self.motivo_para_nao_reabrir() {
            self.avisar(Tom::Neutro, motivo);
            return Vec::new();
        }
        self.proxima_atualizacao += 1;
        let numero = self.proxima_atualizacao;
        self.atualizacao = Atualizacao::EmAndamento { numero, versao, avanco: Avanco::default() };
        vec![Efeito::InstalarAtualizacao { numero }]
    }

    pub fn desistir_da_atualizacao(&mut self) -> Vec<Efeito> {
        let Atualizacao::EmAndamento { numero, versao, .. } = &self.atualizacao else { return Vec::new() };
        let numero = *numero;
        self.atualizacao = Atualizacao::Disponivel(versao.clone());
        self.avisar(Tom::Neutro, "Atualização cancelada");
        vec![Efeito::DesistirDaAtualizacao { numero }]
    }

    pub(super) fn atualizacao_procurada(&mut self, achada: Result<Option<String>, String>) {
        if self.atualizando() {
            return;
        }
        let nova = match achada {
            // O mesmo código falharia de novo: o erro continua à mão até ele mudar.
            Ok(Some(nova)) if matches!(&self.atualizacao, Atualizacao::Falhou { versao, .. } if *versao == nova) => {
                return;
            }
            Ok(Some(nova)) => Atualizacao::Disponivel(nova),
            Ok(None) => Atualizacao::EmDia,
            Err(motivo) => Atualizacao::Indisponivel(motivo),
        };
        self.atualizacao = nova;
    }

    pub(super) fn atualizacao_avancou(&mut self, de: u64, novo: Avanco) {
        if let Atualizacao::EmAndamento { numero, avanco, .. } = &mut self.atualizacao
            && *numero == de
        {
            *avanco = novo;
        }
    }

    pub(super) fn atualizacao_concluida(&mut self, de: u64, resultado: Result<(), String>) {
        let Atualizacao::EmAndamento { numero, versao, .. } = &self.atualizacao else { return };
        // De uma tentativa cancelada.
        if *numero != de {
            return;
        }
        self.atualizacao = match resultado {
            Ok(()) => Atualizacao::Instalada,
            Err(erro) => Atualizacao::Falhou { versao: versao.clone(), erro },
        };
    }
}
