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

    /// O que sobra de um título: `Pedido às 20h` vira `pedido-as-20h`. `None` sem letras.
    pub fn de_titulo(titulo: &str) -> Option<Self> {
        const ACENTOS: [(&str, char); 7] =
            [("áàâãä", 'a'), ("éèêë", 'e'), ("íìîï", 'i'), ("óòôõö", 'o'), ("úùûü", 'u'), ("ç", 'c'), ("ñ", 'n')];
        // Folga para quem põe algo na frente.
        const MAIOR: usize = 32;
        let sem_acento = |c: char| ACENTOS.iter().find(|(com, _)| com.contains(c)).map_or(c, |(_, sem)| *sem);
        let mut nome = String::new();
        for c in titulo.to_lowercase().chars().map(sem_acento) {
            if c.is_ascii_alphanumeric() {
                nome.push(c);
            } else if !nome.is_empty() && !nome.ends_with('-') {
                nome.push('-');
            }
        }
        nome.truncate(MAIOR);
        let nome = nome.trim_end_matches('-');
        nome.contains(|c: char| c.is_ascii_lowercase()).then(|| Self::novo(nome).ok()).flatten()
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
    fn um_titulo_vira_nome_de_arquivo() {
        let de = |titulo: &str| Identificador::de_titulo(titulo).map(|id| id.to_string());
        assert_eq!(de("  Pedido às 20h, de novo!").as_deref(), Some("pedido-as-20h-de-novo"));
        assert_eq!(de(&"a ".repeat(60)).map(|n| n.len()), Some(31));
        assert_eq!((de("123"), de("…")), (None, None));
    }

    #[test]
    fn recusa_o_que_seria_perigoso_num_caminho_ou_comando() {
        for ruim in ["", "..", "a/b", "-rf", "a b", "Maiúscula", "a;b", "fim-", &"x".repeat(41)] {
            assert!(Identificador::novo(ruim).is_err(), "{ruim:?} deveria ser recusado");
        }
        assert!(Identificador::novo("ppgs-system-1").is_ok());
    }
}
