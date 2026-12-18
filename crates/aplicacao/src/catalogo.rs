//! O catálogo de ações do painel esquerdo, como dado: a interface só o desenha.

use crate::comandos::IdComando;

/// Cada família de ações tem um matiz, resolvido para cor pelo tema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Matiz {
    Verde,
    Azul,
    Laranja,
    Roxo,
}

/// Com o que o grupo lida: o painel mostra os do que está aberto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alvo {
    Sandbox,
    Projeto,
    /// Os dois têm log.
    Ambos,
}

#[derive(Clone, Copy, Debug)]
pub struct GrupoDeAcoes {
    pub alvo: Alvo,
    pub titulo: &'static str,
    pub matiz: Matiz,
    pub comandos: &'static [IdComando],
}

pub const CATALOGO: &[GrupoDeAcoes] = &[
    GrupoDeAcoes {
        alvo: Alvo::Projeto,
        titulo: "Na máquina",
        matiz: Matiz::Verde,
        comandos: &[
            IdComando::IniciarLocal,
            IdComando::PararLocal,
            IdComando::ReiniciarLocal,
            IdComando::AlternarReinicio,
        ],
    },
    GrupoDeAcoes {
        alvo: Alvo::Projeto,
        titulo: "Git",
        matiz: Matiz::Roxo,
        comandos: &[
            IdComando::PrepararTudo,
            IdComando::RetirarTudo,
            IdComando::FazerCommit,
            IdComando::DesfazerCommit,
            IdComando::NovaBranch,
            IdComando::GuardarAlteracoes,
            IdComando::Buscar,
            IdComando::Puxar,
            IdComando::Enviar,
            IdComando::CancelarMerge,
        ],
    },
    GrupoDeAcoes {
        alvo: Alvo::Projeto,
        titulo: "Editor",
        matiz: Matiz::Azul,
        comandos: &[
            IdComando::AbrirArquivo,
            IdComando::NovoArquivo,
            IdComando::SalvarArquivo,
            IdComando::Localizar,
            IdComando::IrParaLinha,
            IdComando::BuscarNoProjeto,
        ],
    },
    GrupoDeAcoes {
        alvo: Alvo::Sandbox,
        titulo: "Sandbox",
        matiz: Matiz::Verde,
        comandos: &[
            IdComando::NovoSandbox,
            IdComando::AdicionarInstancia,
            IdComando::IniciarTodas,
            IdComando::PararTodas,
            IdComando::RemoverSandbox,
        ],
    },
    GrupoDeAcoes {
        alvo: Alvo::Sandbox,
        titulo: "Instância selecionada",
        matiz: Matiz::Azul,
        comandos: &[
            IdComando::IniciarInstancia,
            IdComando::PararInstancia,
            IdComando::ReiniciarInstancia,
            IdComando::VerLogs,
            IdComando::AbrirPastaDeDados,
        ],
    },
    GrupoDeAcoes {
        alvo: Alvo::Ambos,
        titulo: "Logs",
        matiz: Matiz::Laranja,
        comandos: &[IdComando::SeguirFim, IdComando::CopiarLog, IdComando::LimparLog],
    },
    GrupoDeAcoes {
        alvo: Alvo::Sandbox,
        titulo: "Testes",
        matiz: Matiz::Roxo,
        comandos: &[IdComando::NovoCenario, IdComando::ExecutarCenarios],
    },
];
