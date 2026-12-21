//! O texto de um arquivo do projeto: o que há nele, onde ele pode estar e como se
//! procura nele.

use std::ops::Range;
use std::path::{Component, Path};

/// O texto de um arquivo, com as quebras de linha que se editam (`\n`) e a lembrança de
/// como elas estão no disco.
#[derive(Clone, Debug, Default)]
pub struct Conteudo {
    pub texto: String,
    /// No disco, toda linha termina em `\r\n`.
    pub crlf: bool,
}

impl Conteudo {
    /// Quando as quebras são misturadas, o texto fica como está: gravá-lo de volta não
    /// pode mudar as linhas em que ninguém mexeu.
    pub fn do_disco(bruto: String) -> Self {
        let quebras = bruto.matches('\n').count();
        let crlf = quebras > 0 && bruto.matches("\r\n").count() == quebras;
        let texto = if crlf { bruto.replace("\r\n", "\n") } else { bruto };
        Self { texto, crlf }
    }

    pub fn para_o_disco(&self) -> String {
        if self.crlf { self.texto.replace('\n', "\r\n") } else { self.texto.clone() }
    }
}

/// Dois conteúdos são iguais quando dariam o mesmo arquivo: sem quebra de linha, tanto
/// faz como elas seriam.
impl PartialEq for Conteudo {
    fn eq(&self, outro: &Self) -> bool {
        if self.crlf == outro.crlf { self.texto == outro.texto } else { self.para_o_disco() == outro.para_o_disco() }
    }
}

impl Eq for Conteudo {}

/// O que se procura num texto.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Consulta {
    pub texto: String,
    /// `Mesa` e `mesa` são coisas diferentes.
    pub diferencia_caixa: bool,
}

impl Consulta {
    /// Onde estão as ocorrências, em bytes, sem que uma passe por cima da outra.
    pub fn ocorrencias(&self, texto: &str) -> Vec<Range<usize>> {
        if self.texto.is_empty() {
            return Vec::new();
        }
        if self.diferencia_caixa {
            return texto.match_indices(&self.texto).map(|(i, achado)| i..i + achado.len()).collect();
        }
        let mut achadas = Vec::new();
        let mut livre = 0;
        for (inicio, _) in texto.char_indices() {
            if inicio < livre {
                continue;
            }
            if let Some(tamanho) = texto.get(inicio..).and_then(|resto| self.comeca(resto)) {
                livre = inicio + tamanho;
                achadas.push(inicio..livre);
            }
        }
        achadas
    }

    /// Quantos bytes a consulta ocupa no começo de `texto`, se ele começar com ela. Letra
    /// a letra, porque uma maiúscula pode ter outro tamanho.
    fn comeca(&self, texto: &str) -> Option<usize> {
        let mut letras = texto.chars();
        let mut tamanho = 0;
        for procurada in self.texto.chars() {
            let letra = letras.next()?;
            if letra != procurada && !letra.to_lowercase().eq(procurada.to_lowercase()) {
                return None;
            }
            tamanho += letra.len_utf8();
        }
        Some(tamanho)
    }

    /// O texto com todas as ocorrências trocadas, e quantas eram.
    pub fn substituir_todas(&self, texto: &str, por: &str) -> (String, usize) {
        let achadas = self.ocorrencias(texto);
        let mut novo = String::with_capacity(texto.len());
        let mut copiado = 0;
        for achada in &achadas {
            novo.push_str(texto.get(copiado..achada.start).unwrap_or_default());
            novo.push_str(por);
            copiado = achada.end;
        }
        novo.push_str(texto.get(copiado..).unwrap_or_default());
        (novo, achadas.len())
    }
}

/// Por que um caminho não serve para um arquivo do projeto, em palavras para o usuário.
/// Só olha o que está escrito: aonde os links levam é com quem abre o arquivo.
pub fn impede_caminho(caminho: &Path) -> Option<&'static str> {
    if caminho.as_os_str().is_empty() {
        return Some("Diga o nome do arquivo");
    }
    if caminho.to_string_lossy().ends_with('/') {
        return Some("Falta o nome do arquivo depois da pasta");
    }
    if !caminho.components().all(|c| matches!(c, Component::Normal(_))) {
        return Some("O caminho é relativo à pasta do projeto e não sai dela");
    }
    let do_git = caminho.components().any(|c| c.as_os_str().eq_ignore_ascii_case(".git"));
    do_git.then_some("A pasta .git é do Git: mexer nela à mão pode estragar o repositório")
}

/// Troca cada `${nome}` pelo valor. Um nome desconhecido é erro: calado, o programa
/// receberia um endereço sem sentido.
pub fn preencher(texto: &str, achar: &dyn Fn(&str) -> Option<String>) -> Result<String, String> {
    let mut pronto = String::new();
    let mut resto = texto;
    while let Some((antes, depois)) = resto.split_once("${") {
        let (nome, seguinte) = depois.split_once('}').ok_or_else(|| format!("falta fechar a chave em {texto:?}"))?;
        pronto.push_str(antes);
        pronto.push_str(&achar(nome).ok_or_else(|| format!("${{{nome}}} não existe aqui"))?);
        resto = seguinte;
    }
    pronto.push_str(resto);
    Ok(pronto)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn consulta(texto: &str, diferencia_caixa: bool) -> Consulta {
        Consulta { texto: texto.into(), diferencia_caixa }
    }

    #[test]
    fn gravar_o_que_foi_lido_devolve_os_mesmos_bytes() {
        for bruto in ["a\r\nb\r\n", "a\nb\n", "a\r\nb\nc", "só uma", "", "a\rb\r\n"] {
            assert_eq!(Conteudo::do_disco(bruto.into()).para_o_disco(), bruto, "{bruto:?}");
        }
        assert_eq!(Conteudo::do_disco("a\r\nb".into()).texto, "a\nb");
        // Uma linha só, de um arquivo que tinha várias: relido, é o mesmo arquivo.
        assert_eq!(Conteudo { texto: "a".into(), crlf: true }, Conteudo::do_disco("a".into()));
    }

    #[test]
    fn procurar_sem_diferenciar_caixa_vale_para_acentos_e_devolve_posicoes_do_texto_original() {
        let texto = "AÇÃO e ação; İstanbul, ação";
        let achadas = consulta("ação", false).ocorrencias(texto);
        let trechos: Vec<_> = achadas.into_iter().map(|f| &texto[f]).collect();
        assert_eq!(trechos, ["AÇÃO", "ação", "ação"]);
        assert_eq!(consulta("ação", true).ocorrencias(texto).len(), 2);
        assert!(consulta("", false).ocorrencias(texto).is_empty());
    }

    #[test]
    fn substituir_nao_procura_de_novo_no_que_acabou_de_escrever() {
        assert_eq!(consulta("a", false).substituir_todas("aAb", "aa"), ("aaaab".into(), 2));
        assert_eq!(consulta("aa", true).substituir_todas("aaa", "x"), ("xa".into(), 1));
        assert_eq!(consulta("z", true).substituir_todas("é", "x"), ("é".into(), 0));
    }

    #[test]
    fn um_caminho_nao_sai_do_projeto_nem_entra_no_git() {
        for nao in ["", "/etc/passwd", "../fora.py", "a/../../fora", ".git/config", "sub/.GIT/hooks/x", "pasta/"] {
            assert!(impede_caminho(Path::new(nao)).is_some(), "{nao}");
        }
        for sim in ["main.py", "qml/pages/Nova.qml", ".gitignore", ".github/ci.yml"] {
            assert_eq!(impede_caminho(Path::new(sim)), None, "{sim}");
        }
    }
}
