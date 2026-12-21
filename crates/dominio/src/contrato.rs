//! O que as mensagens entre os programas precisam ter. É o bastante de JSON Schema para
//! descrevê-las; uma palavra-chave que não se conhece é recusada ao ler, porque ignorá-la
//! faria uma mensagem errada passar por certa (docs/adr/0009).

use std::collections::BTreeMap;
use std::fmt;

use regex_lite::Regex;
use serde_json::{Map, Value};

use crate::{Mensagem, Troca};

/// O combinado para uma rota.
#[derive(Clone, Debug, PartialEq)]
pub struct Contrato {
    pub metodo: String,
    /// Com `{nome}` no lugar do que varia: `/api/pedidos/{codigo}/recibo`.
    pub caminho: String,
    pub pedido: Option<Esquema>,
    /// Por código. Um código de sucesso fora desta lista quebra o contrato.
    pub respostas: BTreeMap<u16, Esquema>,
}

/// Como uma mensagem deve ser.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Esquema {
    tipos: Vec<Tipo>,
    um_de: Option<Vec<Value>>,
    obrigatorios: Vec<String>,
    campos: BTreeMap<String, Esquema>,
    /// Aceita campos que não estão em `campos`.
    fechado: bool,
    itens: Option<Box<Esquema>>,
    menos_itens: Option<usize>,
    menor_texto: Option<usize>,
    padrao: Option<Padrao>,
    minimo: Option<f64>,
    todos: Vec<Esquema>,
    /// Se cumpre o primeiro, precisa cumprir o segundo.
    condicao: Option<Box<(Esquema, Esquema)>>,
}

#[derive(Clone, Debug)]
struct Padrao(Regex);

impl PartialEq for Padrao {
    fn eq(&self, outro: &Self) -> bool {
        self.0.as_str() == outro.0.as_str()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tipo {
    Nulo,
    Logico,
    Inteiro,
    Numero,
    Texto,
    Lista,
    Objeto,
}

impl Tipo {
    fn de_nome(nome: &str) -> Option<Self> {
        Some(match nome {
            "null" => Self::Nulo,
            "boolean" => Self::Logico,
            "integer" => Self::Inteiro,
            "number" => Self::Numero,
            "string" => Self::Texto,
            "array" => Self::Lista,
            "object" => Self::Objeto,
            _ => return None,
        })
    }

    fn de_valor(valor: &Value) -> Self {
        match valor {
            Value::Null => Self::Nulo,
            Value::Bool(_) => Self::Logico,
            // `2.0` também é inteiro, como no JSON Schema.
            Value::Number(n) if n.as_f64().is_some_and(|n| n.fract() == 0.0) => Self::Inteiro,
            Value::Number(_) => Self::Numero,
            Value::String(_) => Self::Texto,
            Value::Array(_) => Self::Lista,
            Value::Object(_) => Self::Objeto,
        }
    }

    fn aceita(self, visto: Self) -> bool {
        self == visto || (self == Self::Numero && visto == Self::Inteiro)
    }

    fn rotulo(self) -> &'static str {
        match self {
            Self::Nulo => "nulo",
            Self::Logico => "verdadeiro ou falso",
            Self::Inteiro => "número inteiro",
            Self::Numero => "número",
            Self::Texto => "texto",
            Self::Lista => "lista",
            Self::Objeto => "objeto",
        }
    }
}

/// Onde uma mensagem não é como o combinado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quebra {
    pub lado: Lado,
    /// O campo, como `itens[0].preco`. Vazio quando é a mensagem inteira.
    pub onde: String,
    pub motivo: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lado {
    Pedido,
    Resposta,
}

impl fmt::Display for Quebra {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let lado = match self.lado {
            Lado::Pedido => "pedido",
            Lado::Resposta => "resposta",
        };
        match self.onde.as_str() {
            "" => write!(f, "{lado}: {}", self.motivo),
            onde => write!(f, "{lado}, {onde}: {}", self.motivo),
        }
    }
}

/// O que se concluiu de uma troca.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Conferencia {
    /// Nenhum contrato fala desta rota, ou não houve o que conferir.
    #[default]
    SemContrato,
    Cumpre,
    Quebra(Vec<Quebra>),
}

impl Esquema {
    /// Lê um esquema. O erro diz qual parte dele não serve.
    pub fn ler(valor: &Value) -> Result<Self, String> {
        let Value::Object(partes) = valor else { return Err("um esquema é um objeto JSON".into()) };
        let mut lido = Self::default();
        for (palavra, valor) in partes {
            lido.ler_palavra(palavra, valor, partes).map_err(|erro| format!("{palavra}: {erro}"))?;
        }
        Ok(lido)
    }

    fn ler_palavra(&mut self, palavra: &str, valor: &Value, partes: &Map<String, Value>) -> Result<(), String> {
        let textos = || match valor {
            Value::String(um) => Ok(vec![um.clone()]),
            Value::Array(varios) => {
                let texto = |v: &Value| v.as_str().map(str::to_owned).ok_or("só aceita textos");
                varios.iter().map(texto).collect()
            }
            _ => Err("só aceita textos"),
        };
        let tamanho = || valor.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or("use um número a partir de 0");
        match palavra {
            // Só para quem lê o arquivo.
            "$schema" | "$id" | "$comment" | "title" | "description" | "examples" => {}
            "type" => {
                let tipo = |nome: String| Tipo::de_nome(&nome).ok_or_else(|| format!("o tipo {nome:?} não existe"));
                self.tipos = textos()?.into_iter().map(tipo).collect::<Result<_, _>>()?;
            }
            "const" => self.um_de = Some(vec![valor.clone()]),
            "enum" => self.um_de = Some(valor.as_array().ok_or("use uma lista")?.clone()),
            "required" => self.obrigatorios = textos()?,
            "properties" => {
                for (nome, campo) in valor.as_object().ok_or("use um objeto")? {
                    let campo = Self::ler(campo).map_err(|erro| format!("{nome}: {erro}"))?;
                    self.campos.insert(nome.clone(), campo);
                }
            }
            "additionalProperties" => self.fechado = !valor.as_bool().ok_or("só aceita true ou false")?,
            "items" => self.itens = Some(Box::new(Self::ler(valor)?)),
            "minItems" => self.menos_itens = Some(tamanho()?),
            "minLength" => self.menor_texto = Some(tamanho()?),
            "minimum" => self.minimo = Some(valor.as_f64().ok_or("use um número")?),
            "pattern" => {
                let texto = valor.as_str().ok_or("use um texto")?;
                self.padrao = Some(Padrao(Regex::new(texto).map_err(|erro| erro.to_string())?));
            }
            "allOf" => {
                let todos = valor.as_array().ok_or("use uma lista")?;
                self.todos = todos.iter().map(Self::ler).collect::<Result<_, _>>()?;
            }
            "if" => {
                let entao = partes.get("then").ok_or("falta o then")?;
                self.condicao = Some(Box::new((Self::ler(valor)?, Self::ler(entao)?)));
            }
            "then" if partes.contains_key("if") => {}
            _ => return Err("o gerenciador não sabe conferir isto".into()),
        }
        Ok(())
    }

    /// Cada lugar em que o valor não é como o esquema diz, com o motivo.
    pub fn conferir(&self, valor: &Value) -> Vec<(String, String)> {
        let mut achados = Vec::new();
        self.conferir_em(valor, "", &mut achados);
        achados
    }

    fn conferir_em(&self, valor: &Value, onde: &str, achados: &mut Vec<(String, String)>) {
        let mut achar = |motivo: String| achados.push((onde.to_owned(), motivo));
        let visto = Tipo::de_valor(valor);
        if !self.tipos.is_empty() && !self.tipos.iter().any(|t| t.aceita(visto)) {
            let nomes: Vec<_> = self.tipos.iter().map(|t| t.rotulo()).collect();
            achar(format!("deveria ser {}, mas veio {}", nomes.join(" ou "), visto.rotulo()));
            // O resto se refere ao tipo certo: só repetiria o mesmo problema.
            return;
        }
        if let Some(aceitos) = &self.um_de
            && !aceitos.contains(valor)
        {
            let nomes: Vec<_> = aceitos.iter().map(Value::to_string).collect();
            achar(format!("{valor} não é aceito aqui; use {}", nomes.join(", ")));
        }
        match valor {
            Value::String(texto) => {
                if self.menor_texto.is_some_and(|menor| texto.chars().count() < menor) {
                    achar(if texto.is_empty() { "está vazio".into() } else { format!("{texto:?} é curto demais") });
                }
                if let Some(Padrao(padrao)) = &self.padrao
                    && !padrao.is_match(texto)
                {
                    achar(format!("{texto:?} não segue o formato {}", padrao.as_str()));
                }
            }
            Value::Number(numero) => {
                if let Some(minimo) = self.minimo
                    && numero.as_f64().is_some_and(|n| n < minimo)
                {
                    achar(format!("{numero} é menor que {minimo}"));
                }
            }
            Value::Array(itens) => {
                if let Some(menos) = self.menos_itens
                    && itens.len() < menos
                {
                    achar(format!("tem {} itens; precisa de pelo menos {menos}", itens.len()));
                }
                if let Some(esquema) = &self.itens {
                    for (i, item) in itens.iter().enumerate() {
                        esquema.conferir_em(item, &format!("{onde}[{i}]"), achados);
                    }
                }
            }
            Value::Object(campos) => {
                let dentro = |nome: &str| if onde.is_empty() { nome.to_owned() } else { format!("{onde}.{nome}") };
                for nome in self.obrigatorios.iter().filter(|nome| !campos.contains_key(*nome)) {
                    achados.push((dentro(nome), "falta".into()));
                }
                for (nome, campo) in campos {
                    match self.campos.get(nome) {
                        Some(esquema) => esquema.conferir_em(campo, &dentro(nome), achados),
                        None if self.fechado => achados.push((dentro(nome), "não faz parte do contrato".into())),
                        None => {}
                    }
                }
            }
            Value::Null | Value::Bool(_) => {}
        }
        for esquema in &self.todos {
            esquema.conferir_em(valor, onde, achados);
        }
        if let Some(condicao) = &self.condicao
            && condicao.0.conferir(valor).is_empty()
        {
            condicao.1.conferir_em(valor, onde, achados);
        }
    }
}

/// Se um caminho segue o modelo, em que `{nome}` vale por um pedaço qualquer.
fn caminho_segue(modelo: &str, caminho: &str) -> bool {
    let caminho = caminho.split('?').next().unwrap_or_default();
    let (mut modelo, mut caminho) = (modelo.split('/'), caminho.split('/'));
    loop {
        match (modelo.next(), caminho.next()) {
            (None, None) => return true,
            (Some(m), Some(c)) if m == c || (m.starts_with('{') && m.ends_with('}') && !c.is_empty()) => {}
            _ => return false,
        }
    }
}

fn conferir_mensagem(esquema: &Esquema, mensagem: &Mensagem, lado: Lado) -> Vec<Quebra> {
    let quebra = |onde, motivo| Quebra { lado, onde, motivo };
    match serde_json::from_str::<Value>(&mensagem.corpo) {
        Ok(valor) => esquema.conferir(&valor).into_iter().map(|(onde, motivo)| quebra(onde, motivo)).collect(),
        Err(_) => vec![quebra(String::new(), "o conteúdo não é JSON".into())],
    }
}

impl Contrato {
    pub fn fala_de(&self, metodo: &str, caminho: &str) -> bool {
        self.metodo == metodo && caminho_segue(&self.caminho, caminho)
    }

    /// Compara uma troca desta rota com o combinado. O que veio cortado na gravação, ou não
    /// chegou a vir, não dá para conferir.
    pub fn conferir(&self, troca: &Troca) -> Conferencia {
        let mut quebras = Vec::new();
        let mut conferiu = false;
        if let Some(esquema) = self.pedido.as_ref().filter(|_| !troca.pedido.cortado) {
            conferiu = true;
            quebras.extend(conferir_mensagem(esquema, &troca.pedido, Lado::Pedido));
        }
        if let Ok(resposta) = &troca.resposta {
            match self.respostas.get(&resposta.codigo) {
                Some(esquema) if !resposta.mensagem.cortado => {
                    conferiu = true;
                    quebras.extend(conferir_mensagem(esquema, &resposta.mensagem, Lado::Resposta));
                }
                None if resposta.codigo < 400 => {
                    conferiu = true;
                    let motivo = format!("o código {} não faz parte do contrato", resposta.codigo);
                    quebras.push(Quebra { lado: Lado::Resposta, onde: String::new(), motivo });
                }
                _ => {}
            }
        }
        match (conferiu, quebras.is_empty()) {
            (false, _) => Conferencia::SemContrato,
            (true, true) => Conferencia::Cumpre,
            (true, false) => Conferencia::Quebra(quebras),
        }
    }
}

#[cfg(test)]
mod testes {
    use serde_json::json;

    use super::*;

    fn pedido() -> Esquema {
        Esquema::ler(&json!({
            "type": "object",
            "required": ["tipo", "itens"],
            "properties": {
                "tipo": { "enum": ["entrega", "mesa"] },
                "codigo": { "type": "string", "pattern": "^[A-Z0-9]{5}$" },
                "itens": {
                    "type": "array", "minItems": 1,
                    "items": { "type": "object", "required": ["nome"], "properties": {
                        "nome": { "type": "string", "minLength": 1 },
                        "qtd": { "type": "integer", "minimum": 1 },
                        "preco": { "type": "number" }
                    } }
                }
            },
            "if": { "properties": { "tipo": { "const": "entrega" } } },
            "then": { "required": ["endereco"] }
        }))
        .unwrap()
    }

    #[test]
    fn cada_problema_diz_em_que_campo_esta() {
        let bom = json!({ "tipo": "mesa", "codigo": "AB2CD", "itens": [{ "nome": "Pizza", "qtd": 2.0, "preco": 5 }] });
        assert_eq!(pedido().conferir(&bom), []);
        let ruim = json!({ "tipo": "entrega", "codigo": "ab", "itens": [{ "qtd": 0, "preco": "5" }, { "nome": "" }] });
        let achados = pedido().conferir(&ruim);
        let onde: Vec<_> = achados.iter().map(|(onde, _)| onde.as_str()).collect();
        assert_eq!(onde, ["codigo", "itens[0].nome", "itens[0].preco", "itens[0].qtd", "itens[1].nome", "endereco"]);
        assert_eq!(achados[2].1, "deveria ser número, mas veio texto");
        assert_eq!(pedido().conferir(&json!([])).len(), 1);
    }

    #[test]
    fn o_que_nao_se_sabe_conferir_e_recusado_ao_ler() {
        for ruim in [
            json!({ "oneOf": [] }),
            json!({ "type": "texto" }),
            json!({ "properties": { "a": { "format": "email" } } }),
            json!({ "pattern": "[" }),
            json!({ "if": {} }),
            json!({ "then": {} }),
            json!(true),
        ] {
            assert!(Esquema::ler(&ruim).is_err(), "{ruim}");
        }
    }

    #[test]
    fn o_caminho_de_uma_rota_aceita_o_que_varia() {
        let modelo = "/api/pedidos/{codigo}/recibo";
        assert!(
            caminho_segue(modelo, "/api/pedidos/AB2CD/recibo") && caminho_segue("/api/pedidos", "/api/pedidos?x=1")
        );
        for outro in
            ["/api/pedidos", "/api/pedidos//recibo", "/api/pedidos/AB2CD/recibo/mais", "/api/pedidos/AB2CD/outra"]
        {
            assert!(!caminho_segue(modelo, outro), "{outro}");
        }
    }
}
