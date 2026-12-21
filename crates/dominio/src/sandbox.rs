use crate::{Estado, Identificador, IdentificadorInvalido, Instancia, RefInstancia};

/// Um limite que evita derrubar a máquina por engano de digitação.
pub const MAX_INSTANCIAS: usize = 8;

/// O que as instâncias de um sandbox alcançam.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rede {
    /// Só umas às outras. Nem a internet, nem a rede local de verdade.
    #[default]
    Isolada,
    /// Também a internet e, por ela, a rede local.
    ComInternet,
}

impl Rede {
    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Isolada => "Isolada",
            Self::ComInternet => "Com internet",
        }
    }
}

/// Uma rede isolada com uma ou mais instâncias dentro.
#[derive(Clone, Debug, PartialEq)]
pub struct Sandbox {
    pub id: Identificador,
    /// O projeto de todas as instâncias, e das que se adicionarem. `None` no sandbox de um
    /// ambiente, em que quem diz o que roda é a descrição dele.
    pub projeto: Option<Identificador>,
    pub rede: Rede,
    pub instancias: Vec<Instancia>,
}

/// O que se pede ao criar um sandbox.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PedidoDeSandbox {
    pub projeto: Identificador,
    pub quantidade: usize,
    pub rede: Rede,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PedidoInvalido {
    #[error("peça de 1 a {MAX_INSTANCIAS} instâncias (foram pedidas {0})")]
    Quantidade(usize),
    #[error("o sandbox já tem o máximo de {MAX_INSTANCIAS} instâncias")]
    Cheio,
    #[error(transparent)]
    Nome(#[from] IdentificadorInvalido),
}

impl Sandbox {
    /// Monta o sandbox pedido, com as instâncias ainda por criar.
    pub fn do_pedido(id: Identificador, pedido: &PedidoDeSandbox) -> Result<Self, PedidoInvalido> {
        if !(1..=MAX_INSTANCIAS).contains(&pedido.quantidade) {
            return Err(PedidoInvalido::Quantidade(pedido.quantidade));
        }
        let mut sandbox = Self { id, projeto: Some(pedido.projeto.clone()), rede: pedido.rede, instancias: Vec::new() };
        for _ in 0..pedido.quantidade {
            let nome = sandbox.proximo_nome()?;
            sandbox.instancias.push(Instancia::nova(nome, pedido.projeto.clone()));
        }
        Ok(sandbox)
    }

    /// O primeiro nome livre: `maquina-a`, `maquina-b`…, como no compose do PPGS-System.
    pub fn proximo_nome(&self) -> Result<Identificador, PedidoInvalido> {
        if self.instancias.len() >= MAX_INSTANCIAS {
            return Err(PedidoInvalido::Cheio);
        }
        for letra in 'a'..='z' {
            let nome = Identificador::novo(format!("maquina-{letra}"))?;
            if self.instancia(&nome).is_none() {
                return Ok(nome);
            }
        }
        Err(PedidoInvalido::Cheio)
    }

    pub fn instancia(&self, nome: &Identificador) -> Option<&Instancia> {
        self.instancias.iter().find(|i| &i.nome == nome)
    }

    pub fn instancia_mut(&mut self, nome: &Identificador) -> Option<&mut Instancia> {
        self.instancias.iter_mut().find(|i| &i.nome == nome)
    }

    pub fn referencia(&self, nome: &Identificador) -> RefInstancia {
        RefInstancia { sandbox: self.id.clone(), nome: nome.clone() }
    }

    pub fn em_execucao(&self) -> usize {
        self.instancias.iter().filter(|i| i.estado == Estado::Executando).count()
    }

    pub fn com_falha(&self) -> usize {
        self.instancias.iter().filter(|i| matches!(i.estado, Estado::Falhou { .. })).count()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pedido(quantidade: usize) -> PedidoDeSandbox {
        PedidoDeSandbox { projeto: Identificador::novo("app").unwrap(), quantidade, rede: Rede::Isolada }
    }

    #[test]
    fn instancias_nascem_com_nomes_distintos_e_o_nome_de_uma_removida_volta_a_servir() {
        let mut sandbox = Sandbox::do_pedido(Identificador::novo("app-1").unwrap(), &pedido(3)).unwrap();
        let nomes: Vec<_> = sandbox.instancias.iter().map(|i| i.nome.to_string()).collect();
        assert_eq!(nomes, ["maquina-a", "maquina-b", "maquina-c"]);
        sandbox.instancias.remove(1);
        assert_eq!(sandbox.proximo_nome().unwrap().como_str(), "maquina-b");
    }

    #[test]
    fn quantidade_fora_do_limite_e_recusada() {
        let id = Identificador::novo("app-1").unwrap();
        assert!(Sandbox::do_pedido(id.clone(), &pedido(0)).is_err());
        assert!(Sandbox::do_pedido(id.clone(), &pedido(MAX_INSTANCIAS + 1)).is_err());
        let cheio = Sandbox::do_pedido(id, &pedido(MAX_INSTANCIAS)).unwrap();
        assert_eq!(cheio.proximo_nome(), Err(PedidoInvalido::Cheio));
    }
}
