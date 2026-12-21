use crate::Identificador;

/// Uma requisição e o que voltou dela, como a escuta as viu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Troca {
    /// Microssegundos desde 1970 em que começou; duas nunca têm o mesmo.
    pub numero: u64,
    pub duracao_ms: u64,
    pub de: Identificador,
    pub para: Identificador,
    pub metodo: String,
    pub caminho: String,
    pub pedido: Mensagem,
    /// O erro conta por que não houve resposta.
    pub resposta: Result<Resposta, String>,
    /// A falha provocada que agiu nesta troca.
    pub falha: Option<Falha>,
    /// A marca de quem a fez, se foi o gerenciador, e não o programa de `de`.
    pub avulsa: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mensagem {
    pub cabecalhos: Vec<(String, String)>,
    pub corpo: String,
    /// O corpo era maior do que se grava.
    pub cortado: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resposta {
    pub codigo: u16,
    pub mensagem: Mensagem,
}

/// Uma requisição que o gerenciador faz no lugar de um dos programas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requisicao {
    pub de: Identificador,
    /// Com quem falar, se `de` falar com mais de um.
    pub para: Option<Identificador>,
    pub metodo: String,
    pub caminho: String,
    /// O valor pode ter `${segredo}`, trocado só na hora de enviar.
    pub cabecalhos: Vec<(String, String)>,
    pub corpo: String,
}

impl Requisicao {
    pub const SEGREDO: &'static str = "segredo";
    const AUTORIZACAO: &'static str = "Bearer ${segredo}";

    /// Só o que muda a resposta: o resto dos cabeçalhos é de quem fez a original.
    const COPIADOS: [&'static str; 4] = ["content-type", "accept", "authorization", "origin"];

    /// A mesma requisição de uma troca gravada, com a senha que a gravação escondeu.
    pub fn de_troca(troca: &Troca) -> Result<Self, String> {
        if troca.pedido.cortado {
            return Err("O conteúdo era maior do que se grava: só há o começo dele".into());
        }
        let copiado = |nome: &str| Self::COPIADOS.iter().any(|c| nome.eq_ignore_ascii_case(c));
        let cabecalho = |(nome, valor): &(String, String)| {
            let valor = if valor == ESCONDIDO { Self::AUTORIZACAO.to_owned() } else { valor.clone() };
            copiado(nome).then(|| (nome.clone(), valor))
        };
        Ok(Self {
            de: troca.de.clone(),
            para: Some(troca.para.clone()),
            metodo: troca.metodo.clone(),
            caminho: troca.caminho.clone(),
            cabecalhos: troca.pedido.cabecalhos.iter().filter_map(cabecalho).collect(),
            corpo: troca.pedido.corpo.clone(),
        })
    }

    /// Se dá para enviar: um espaço ou uma quebra de linha no lugar errado viraria outra
    /// requisição.
    pub fn conferir(&self) -> Result<(), String> {
        if self.metodo.is_empty() || !self.metodo.chars().all(|c| c.is_ascii_uppercase()) {
            return Err("Use um método em maiúsculas, como GET ou POST".into());
        }
        if !self.caminho.starts_with('/') || self.caminho.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err("O caminho começa com / e não tem espaços, como /api/loja".into());
        }
        let do_nome = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
        for (nome, valor) in &self.cabecalhos {
            if nome.is_empty() || !nome.chars().all(do_nome) || valor.chars().any(char::is_control) {
                return Err(format!("O cabeçalho {nome:?} não é válido: use Nome: valor"));
            }
        }
        Ok(())
    }
}

impl Troca {
    pub fn deu_certo(&self) -> bool {
        let ruim = |r: &Resposta| r.codigo >= 400;
        let perdida = matches!(self.falha, Some(Falha::RespostaPerdida | Falha::ForaDoAr));
        !perdida && !self.resposta.as_ref().map_or(true, ruim)
    }
}

/// O que fica no lugar de uma senha.
pub const ESCONDIDO: &str = "(escondido)";

/// Os cabeçalhos que podem ir para o disco: os que carregam senhas perdem o valor.
pub fn mascarar(cabecalhos: &[(String, String)]) -> Vec<(String, String)> {
    const SECRETOS: [&str; 5] = ["authorization", "proxy-authorization", "cookie", "set-cookie", "x-api-key"];
    let secreto = |nome: &str| SECRETOS.iter().any(|s| nome.eq_ignore_ascii_case(s));
    let mascara = |(nome, valor): &(String, String)| {
        let valor = if secreto(nome) { ESCONDIDO.to_owned() } else { valor.clone() };
        (nome.clone(), valor)
    };
    cabecalhos.iter().map(mascara).collect()
}

/// Um problema que se provoca para ver como os programas reagem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Falha {
    ForaDoAr,
    Erro500,
    Demora,
    RespostaPerdida,
}

impl Falha {
    pub const TODAS: [Self; 4] = [Self::ForaDoAr, Self::Erro500, Self::Demora, Self::RespostaPerdida];

    /// O nome estável, para a CLI e o disco.
    pub fn nome(self) -> &'static str {
        match self {
            Self::ForaDoAr => "fora-do-ar",
            Self::Erro500 => "erro-500",
            Self::Demora => "demora",
            Self::RespostaPerdida => "resposta-perdida",
        }
    }

    pub fn de_nome(nome: &str) -> Option<Self> {
        Self::TODAS.into_iter().find(|f| f.nome() == nome)
    }

    pub fn rotulo(self) -> &'static str {
        match self {
            Self::ForaDoAr => "Servidor fora do ar",
            Self::Erro500 => "Erro 500",
            Self::Demora => "Demora de 12 s",
            Self::RespostaPerdida => "Resposta perdida",
        }
    }

    pub fn explicacao(self) -> &'static str {
        match self {
            Self::ForaDoAr => "A conexão se fecha sem resposta, e o servidor não vê o pedido.",
            Self::Erro500 => "Toda requisição recebe erro 500, sem chegar ao servidor.",
            Self::Demora => "O servidor atende, mas a resposta só sai depois de 12 segundos.",
            Self::RespostaPerdida => "O servidor atende, mas quem perguntou nunca recebe a resposta.",
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn repetir_uma_troca_usa_a_senha_sem_mostra_la_e_larga_o_que_e_do_navegador() {
        let par = |nome: &str, valor: &str| (nome.to_owned(), valor.to_owned());
        let cabecalhos = mascarar(&[
            par("authorization", "Bearer abc"),
            par("Cookie", "x=1"),
            par("User-Agent", "x"),
            par("Origin", "http://x"),
        ]);
        let id = |texto: &str| Identificador::novo(texto).unwrap();
        let mut troca = Troca {
            numero: 1,
            duracao_ms: 1,
            de: id("caixa"),
            para: id("servidor"),
            metodo: "GET".into(),
            caminho: "/api/pedidos".into(),
            pedido: Mensagem { cabecalhos, ..Mensagem::default() },
            resposta: Err(String::new()),
            falha: None,
            avulsa: None,
        };
        let repetida = Requisicao::de_troca(&troca).unwrap();
        assert_eq!(repetida.cabecalhos, [par("authorization", "Bearer ${segredo}"), par("Origin", "http://x")]);
        repetida.conferir().unwrap();
        troca.pedido.cortado = true;
        assert!(Requisicao::de_troca(&troca).is_err());
    }

    #[test]
    fn uma_requisicao_nao_consegue_esconder_outra() {
        let boa = Requisicao {
            de: Identificador::novo("site").unwrap(),
            para: None,
            metodo: "GET".into(),
            caminho: "/".into(),
            cabecalhos: Vec::new(),
            corpo: String::new(),
        };
        boa.conferir().unwrap();
        let ruins = [
            Requisicao { metodo: "get".into(), ..boa.clone() },
            Requisicao { caminho: "/ HTTP/1.1\r\nX: y".into(), ..boa.clone() },
            Requisicao { caminho: "http://api.exemplo.com/".into(), ..boa.clone() },
            Requisicao { cabecalhos: vec![("X".into(), "a\r\nY: b".into())], ..boa },
        ];
        assert!(ruins.iter().all(|r| r.conferir().is_err()));
    }

    #[test]
    fn senhas_nao_ficam_gravadas() {
        let par = |nome: &str, valor: &str| (nome.to_owned(), valor.to_owned());
        let limpos = mascarar(&[par("AUTHORIZATION", "Bearer abc"), par("Accept", "*/*")]);
        assert_eq!(limpos, [par("AUTHORIZATION", "(escondido)"), par("Accept", "*/*")]);
    }
}
