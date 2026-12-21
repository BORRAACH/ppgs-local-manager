use std::fmt;

use crate::Identificador;

/// Uma execução do software dentro de um sandbox.
#[derive(Clone, Debug, PartialEq)]
pub struct Instancia {
    pub nome: Identificador,
    /// O projeto que ela roda: num sandbox de ambiente, cada uma roda o seu.
    pub projeto: Identificador,
    pub estado: Estado,
}

impl Instancia {
    pub fn nova(nome: Identificador, projeto: Identificador) -> Self {
        Self { nome, projeto, estado: Estado::Criando }
    }
}

/// Aponta uma instância sem carregá-la.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RefInstancia {
    pub sandbox: Identificador,
    pub nome: Identificador,
}

impl fmt::Display for RefInstancia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.sandbox, self.nome)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estado {
    /// Sendo criada ou iniciada.
    Criando,
    Executando,
    Parando,
    /// Terminou porque alguém pediu, ou por conta própria com código 0.
    Parada,
    /// Terminou sem ninguém pedir. O código é o de saída do processo.
    Falhou {
        codigo: i32,
    },
}

/// O que acontece com uma instância.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sinal {
    PedidoDeInicio,
    PedidoDeParada,
    PedidoDeReinicio,
    /// O pedido de parada não foi cumprido: o processo continua lá.
    ParadaFalhou,
    /// O motor viu o processo rodando.
    Rodando,
    /// O motor viu o processo terminado.
    Encerrou {
        codigo: i32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a instância está {} e não aceita {sinal:?}", estado.rotulo())]
pub struct TransicaoInvalida {
    pub estado: Estado,
    pub sinal: Sinal,
}

/// 128 + SIGTERM: alguém pediu para parar.
const ENCERRADO_A_PEDIDO: i32 = 143;

impl Estado {
    /// O próximo estado. Pedidos impossíveis são recusados; observações do motor
    /// são sempre aceitas, porque ele é a fonte da verdade.
    pub fn transitar(self, sinal: Sinal) -> Result<Self, TransicaoInvalida> {
        match (self, sinal) {
            (Self::Parada | Self::Falhou { .. }, Sinal::PedidoDeInicio) => Ok(Self::Criando),
            (Self::Executando | Self::Parada | Self::Falhou { .. }, Sinal::PedidoDeReinicio) => Ok(Self::Criando),
            (Self::Executando, Sinal::PedidoDeParada) => Ok(Self::Parando),
            (Self::Parando, Sinal::ParadaFalhou) => Ok(Self::Executando),
            // Ainda rodando depois do pedido de parada: a parada não terminou.
            (Self::Parando, Sinal::Rodando) => Ok(Self::Parando),
            (_, Sinal::Rodando) => Ok(Self::Executando),
            (Self::Parando, Sinal::Encerrou { .. }) => Ok(Self::Parada),
            (_, Sinal::Encerrou { codigo: 0 | ENCERRADO_A_PEDIDO }) => Ok(Self::Parada),
            // Já parada a pedido: o código de saída (137, por exemplo) não a torna uma falha.
            (Self::Parada, Sinal::Encerrou { .. }) => Ok(Self::Parada),
            (_, Sinal::Encerrou { codigo }) => Ok(Self::Falhou { codigo }),
            (estado, sinal) => Err(TransicaoInvalida { estado, sinal }),
        }
    }

    pub fn aceita(self, sinal: Sinal) -> bool {
        self.transitar(sinal).is_ok()
    }

    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Criando => "Iniciando",
            Self::Executando => "Em execução",
            Self::Parando => "Parando",
            Self::Parada => "Parada",
            Self::Falhou { .. } => "Falhou",
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn parar_a_pedido_nao_e_falha_mas_cair_sozinha_e() {
        let parando = Estado::Executando.transitar(Sinal::PedidoDeParada).unwrap();
        assert_eq!(parando.transitar(Sinal::Encerrou { codigo: 137 }), Ok(Estado::Parada));
        assert_eq!(Estado::Executando.transitar(Sinal::Encerrou { codigo: 137 }), Ok(Estado::Falhou { codigo: 137 }));
    }

    #[test]
    fn observar_de_novo_o_fim_de_uma_parada_nao_a_transforma_em_falha() {
        assert_eq!(Estado::Parada.transitar(Sinal::Encerrou { codigo: 137 }), Ok(Estado::Parada));
    }

    #[test]
    fn pedidos_sem_sentido_sao_recusados() {
        assert!(Estado::Parada.transitar(Sinal::PedidoDeParada).is_err());
        assert!(Estado::Executando.transitar(Sinal::PedidoDeInicio).is_err());
        assert!(Estado::Criando.transitar(Sinal::PedidoDeParada).is_err());
    }

    #[test]
    fn uma_instancia_que_falhou_pode_ser_iniciada_de_novo() {
        let estado = Estado::Falhou { codigo: 1 }.transitar(Sinal::PedidoDeInicio).unwrap();
        assert_eq!(estado.transitar(Sinal::Rodando), Ok(Estado::Executando));
    }
}
