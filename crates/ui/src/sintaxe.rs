//! As cores do código: um analisador pequeno, que só separa o que se lê de relance.
//! Não entende a linguagem; num caso raro, uma cor sai errada, e nada mais depende dela.

use std::ops::Range;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linguagem {
    Python,
    /// QML e JavaScript: o que muda entre os dois não muda as cores.
    Qml,
    Json,
    Toml,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Palavra,
    Texto,
    /// Números e constantes como `True` e `null`.
    Valor,
    Comentario,
    /// Classes, funções definidas, propriedades e chaves.
    Nome,
}

pub type Trecho = (Range<usize>, Tipo);

const DO_PYTHON: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "case", "class", "continue", "def", "del", "elif", "else",
    "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "match", "nonlocal", "not",
    "or", "pass", "raise", "return", "try", "while", "with", "yield",
];
const DO_QML: &[&str] = &[
    "alias",
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "default",
    "delete",
    "do",
    "else",
    "export",
    "extends",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "let",
    "new",
    "of",
    "on",
    "pragma",
    "property",
    "readonly",
    "required",
    "return",
    "signal",
    "switch",
    "this",
    "throw",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
];
const CONSTANTES: &[&str] = &["False", "None", "True", "false", "inf", "nan", "null", "true", "undefined"];

impl Linguagem {
    pub fn de(caminho: &Path) -> Option<Self> {
        match caminho.extension()?.to_str()? {
            "py" | "pyi" => Some(Self::Python),
            "qml" | "js" | "mjs" => Some(Self::Qml),
            "json" => Some(Self::Json),
            "toml" | "lock" => Some(Self::Toml),
            _ => None,
        }
    }

    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Python => "Python",
            Self::Qml => "QML e JavaScript",
            Self::Json => "JSON",
            Self::Toml => "TOML",
        }
    }

    fn palavras(self) -> &'static [&'static str] {
        match self {
            Self::Python => DO_PYTHON,
            Self::Qml => DO_QML,
            Self::Json | Self::Toml => &[],
        }
    }

    fn aspas(self) -> &'static [char] {
        match self {
            Self::Python | Self::Toml => &['"', '\''],
            Self::Qml => &['"', '\'', '`'],
            Self::Json => &['"'],
        }
    }
}

struct Leitor<'a> {
    texto: &'a str,
    posicao: usize,
}

impl<'a> Leitor<'a> {
    fn resto(&self) -> &'a str {
        self.texto.get(self.posicao..).unwrap_or_default()
    }

    /// Anda até antes de `marca`, ou até o fim.
    fn ate(&mut self, marca: &str) {
        self.posicao += self.resto().find(marca).unwrap_or(self.resto().len());
    }

    fn enquanto(&mut self, serve: impl Fn(char) -> bool) -> &'a str {
        let resto = self.resto();
        let fim = resto.find(|c| !serve(c)).unwrap_or(resto.len());
        self.posicao += fim;
        resto.get(..fim).unwrap_or_default()
    }

    /// Passa por um texto entre aspas. Um que não fecha termina na linha, a menos que
    /// seja dos que podem ter várias.
    fn texto_entre(&mut self, aspa: char, linguagem: Linguagem) {
        let tripla = String::from(aspa).repeat(3);
        let tem_tripla = matches!(linguagem, Linguagem::Python | Linguagem::Toml);
        let (fim, varias_linhas) = if tem_tripla && self.resto().starts_with(&tripla) {
            (tripla, true)
        } else {
            (String::from(aspa), aspa == '`')
        };
        let com_escape = !(linguagem == Linguagem::Toml && aspa == '\'');
        self.posicao += fim.len();
        while let Some(letra) = self.resto().chars().next() {
            if self.resto().starts_with(&fim) {
                self.posicao += fim.len();
                return;
            }
            if letra == '\n' && !varias_linhas {
                return;
            }
            self.posicao += letra.len_utf8();
            if letra == '\\' && com_escape {
                self.posicao += self.resto().chars().next().map_or(0, char::len_utf8);
            }
        }
    }
}

fn de_nome(letra: char) -> bool {
    letra.is_alphanumeric() || letra == '_'
}

/// Os trechos coloridos, em ordem e sem se sobrepor. O que fica entre eles é comum.
pub fn analisar(linguagem: Linguagem, texto: &str) -> Vec<Trecho> {
    let mut leitor = Leitor { texto, posicao: 0 };
    let mut trechos = Vec::new();
    let mut comeco_de_linha = true;
    // Depois de `def`, `class` e `function` vem um nome.
    let mut definindo = false;
    while let Some(letra) = leitor.resto().chars().next() {
        let inicio = leitor.posicao;
        let no_comeco = comeco_de_linha;
        comeco_de_linha = letra == '\n' || (comeco_de_linha && letra.is_whitespace());
        let comentario = match linguagem {
            Linguagem::Python | Linguagem::Toml => letra == '#',
            Linguagem::Qml => leitor.resto().starts_with("//"),
            Linguagem::Json => false,
        };
        let tipo = if comentario {
            leitor.ate("\n");
            Some(Tipo::Comentario)
        } else if linguagem == Linguagem::Qml && leitor.resto().starts_with("/*") {
            leitor.ate("*/");
            leitor.posicao = (leitor.posicao + 2).min(texto.len());
            Some(Tipo::Comentario)
        } else if linguagem.aspas().contains(&letra) {
            leitor.texto_entre(letra, linguagem);
            let chave = matches!(linguagem, Linguagem::Json | Linguagem::Toml) && e_chave(linguagem, leitor.resto());
            Some(if chave { Tipo::Nome } else { Tipo::Texto })
        } else if letra.is_ascii_digit() {
            leitor.enquanto(|c| de_nome(c) || c == '.');
            Some(Tipo::Valor)
        } else if de_nome(letra) {
            let palavra = leitor.enquanto(de_nome);
            let aspa = leitor.resto().chars().next().filter(|c| matches!(c, '"' | '\''));
            let prefixo = palavra.len() <= 2 && palavra.chars().all(|c| "rbfuRBFU".contains(c));
            if let (Linguagem::Python, true, Some(aspa)) = (linguagem, prefixo, aspa) {
                leitor.texto_entre(aspa, linguagem);
                Some(Tipo::Texto)
            } else {
                let tipo = da_palavra(linguagem, palavra, leitor.resto(), no_comeco, definindo);
                definindo = matches!(palavra, "def" | "class" | "function");
                tipo
            }
        } else if linguagem == Linguagem::Python && letra == '@' && no_comeco {
            leitor.posicao += 1;
            leitor.enquanto(|c| de_nome(c) || c == '.');
            Some(Tipo::Nome)
        } else if linguagem == Linguagem::Toml && letra == '[' && no_comeco {
            leitor.enquanto(|c| c != '\n' && c != '#');
            Some(Tipo::Nome)
        } else {
            leitor.posicao += letra.len_utf8();
            None
        };
        trechos.extend(tipo.map(|tipo| (inicio..leitor.posicao, tipo)));
    }
    trechos
}

fn e_chave(linguagem: Linguagem, depois: &str) -> bool {
    depois.trim_start_matches([' ', '\t']).starts_with(if linguagem == Linguagem::Toml { '=' } else { ':' })
}

fn da_palavra(linguagem: Linguagem, palavra: &str, depois: &str, no_comeco: bool, definindo: bool) -> Option<Tipo> {
    let propriedade = match linguagem {
        Linguagem::Qml => no_comeco && e_chave(linguagem, depois) && palavra != "default",
        Linguagem::Toml => no_comeco && (e_chave(linguagem, depois) || depois.starts_with(['.', '-'])),
        Linguagem::Python | Linguagem::Json => false,
    };
    if propriedade || definindo {
        Some(Tipo::Nome)
    } else if CONSTANTES.contains(&palavra) {
        Some(Tipo::Valor)
    } else if linguagem.palavras().contains(&palavra) {
        Some(Tipo::Palavra)
    } else {
        let classe = matches!(linguagem, Linguagem::Python | Linguagem::Qml);
        (classe && palavra.starts_with(char::is_uppercase)).then_some(Tipo::Nome)
    }
}

/// Junta as cores com os destaques da busca: pedaços em ordem, que cobrem o texto
/// inteiro, com o tipo e o número da ocorrência de cada um.
pub fn pedacos(
    tamanho: usize,
    trechos: &[Trecho],
    achadas: &[Range<usize>],
) -> Vec<(Range<usize>, Option<Tipo>, Option<usize>)> {
    let mut trechos = trechos.iter().peekable();
    let mut achadas = achadas.iter().enumerate().peekable();
    let mut pedacos = Vec::new();
    let mut inicio = 0;
    while inicio < tamanho {
        while trechos.next_if(|(faixa, _)| faixa.end <= inicio).is_some() {}
        while achadas.next_if(|(_, faixa)| faixa.end <= inicio).is_some() {}
        let mut fim = tamanho;
        let mut dentro = |faixa: &Range<usize>| {
            let dentro = faixa.start <= inicio;
            fim = fim.min(if dentro { faixa.end } else { faixa.start });
            dentro
        };
        let tipo = trechos.peek().filter(|(faixa, _)| dentro(faixa)).map(|(_, tipo)| *tipo);
        let achada = achadas.peek().filter(|(_, faixa)| dentro(faixa)).map(|(i, _)| *i);
        // Um trecho vazio não pode prender a volta no lugar.
        fim = fim.max(inicio + 1);
        pedacos.push((inicio..fim, tipo, achada));
        inicio = fim;
    }
    pedacos
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ler(linguagem: Linguagem, texto: &str) -> Vec<(&str, Tipo)> {
        analisar(linguagem, texto).into_iter().map(|(faixa, tipo)| (&texto[faixa], tipo)).collect()
    }

    #[test]
    fn python_com_textos_de_varias_linhas_e_prefixos() {
        let texto =
            "@Slot(int)\ndef abrir(x):  # \"nada\"\n    '''dois\n    'def' '''\n    return rf\"\\\"{x}\" + None";
        assert_eq!(
            ler(Linguagem::Python, texto),
            [
                ("@Slot", Tipo::Nome),
                ("def", Tipo::Palavra),
                ("abrir", Tipo::Nome),
                ("# \"nada\"", Tipo::Comentario),
                ("'''dois\n    'def' '''", Tipo::Texto),
                ("return", Tipo::Palavra),
                ("rf\"\\\"{x}\"", Tipo::Texto),
                ("None", Tipo::Valor),
            ]
        );
    }

    #[test]
    fn qml_com_propriedades_e_comentarios_em_bloco() {
        let texto = "Item {\n  id: a /* id: b\n */\n  x: y ? 1.5 : `a\nb`\n}";
        assert_eq!(
            ler(Linguagem::Qml, texto),
            [
                ("Item", Tipo::Nome),
                ("id", Tipo::Nome),
                ("/* id: b\n */", Tipo::Comentario),
                ("x", Tipo::Nome),
                ("1.5", Tipo::Valor),
                ("`a\nb`", Tipo::Texto),
            ]
        );
    }

    #[test]
    fn json_e_toml_distinguem_a_chave_do_valor() {
        let json = [("\"a\"", Tipo::Nome), ("\"b\"", Tipo::Texto), ("true", Tipo::Valor)];
        assert_eq!(ler(Linguagem::Json, "{\"a\" : [\"b\", true]}"), json);
        let toml = [
            ("[a.b] ", Tipo::Nome),
            ("# c", Tipo::Comentario),
            ("nome", Tipo::Nome),
            ("'c:\\'", Tipo::Texto),
            ("n", Tipo::Nome),
            ("2", Tipo::Valor),
        ];
        assert_eq!(ler(Linguagem::Toml, "[a.b] # c\nnome = 'c:\\'\nn = 2"), toml);
    }

    /// Enquanto se digita, o código está quase sempre pela metade.
    #[test]
    fn um_texto_cortado_em_qualquer_ponto_ainda_se_analisa() {
        let texto = "/* ã */ \"é\\\" '''ç\\ `a${b}` [x] @d 1e-3 f'ü' # ó\r\n class Ção: \"\"\" ";
        for (corte, _) in texto.char_indices().chain([(texto.len(), ' ')]) {
            for linguagem in [Linguagem::Python, Linguagem::Qml, Linguagem::Json, Linguagem::Toml] {
                let texto = &texto[..corte];
                let mut antes = 0;
                for (faixa, _) in analisar(linguagem, texto) {
                    assert!(faixa.start >= antes && faixa.end > faixa.start, "{linguagem:?} {corte}");
                    assert!(texto.get(faixa.clone()).is_some(), "{linguagem:?} {corte}");
                    antes = faixa.end;
                }
            }
        }
    }

    #[test]
    fn os_pedacos_cobrem_o_texto_e_marcam_as_ocorrencias_no_meio_das_cores() {
        let trechos = [(2..6, Tipo::Texto)];
        let achadas = [0..1, 4..8];
        assert_eq!(
            pedacos(10, &trechos, &achadas),
            [
                (0..1, None, Some(0)),
                (1..2, None, None),
                (2..4, Some(Tipo::Texto), None),
                (4..6, Some(Tipo::Texto), Some(1)),
                (6..8, None, Some(1)),
                (8..10, None, None),
            ]
        );
        assert!(pedacos(0, &[], &[]).is_empty());
    }
}
