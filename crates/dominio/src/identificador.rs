use std::fmt;

/// Nome curto e seguro: minúsculas sem acento, dígitos e hífen. Vira nome de
/// container, de rede e de pasta, então o que passa por aqui nunca contém `/`,
/// `..`, espaço nem começa com `-` (que um comando leria como opção).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Identificador(String);

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error(
    "identificador inválido: {0:?} (use de 1 a 40 letras minúsculas, dígitos e hífens, começando por letra ou dígito)"
)]
pub struct IdentificadorInvalido(pub String);

impl Identificador {
    pub const TAMANHO_MAXIMO: usize = 40;

    pub fn novo(texto: impl Into<String>) -> Result<Self, IdentificadorInvalido> {
        let texto = texto.into();
        let valido = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if texto.is_empty()
            || texto.len() > Self::TAMANHO_MAXIMO
            || texto.starts_with('-')
            || texto.ends_with('-')
            || !texto.chars().all(valido)
        {
            return Err(IdentificadorInvalido(texto));
        }
        Ok(Self(texto))
    }

    pub fn como_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Identificador {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn recusa_o_que_seria_perigoso_num_caminho_ou_comando() {
        for ruim in ["", "..", "a/b", "-rf", "a b", "Maiúscula", "a;b", "fim-", &"x".repeat(41)] {
            assert!(Identificador::novo(ruim).is_err(), "{ruim:?} deveria ser recusado");
        }
        assert!(Identificador::novo("ppgs-system-1").is_ok());
    }
}
