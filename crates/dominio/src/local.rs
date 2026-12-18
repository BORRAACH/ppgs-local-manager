use std::fmt;

/// Onde uma janela está: uma área de trabalho do ambiente gráfico.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AreaDeTrabalho {
    /// Como o ambiente a identifica; só o adaptador entende.
    pub seletor: String,
    /// O nome para pessoas: `3`, `chat`.
    pub nome: String,
    pub monitor: String,
}

impl fmt::Display for AreaDeTrabalho {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "workspace {}", self.nome)
    }
}

/// Em que área abrir o programa quando há uma lembrada.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OndeAbrir {
    #[default]
    Perguntar,
    Anterior,
    Atual,
}
