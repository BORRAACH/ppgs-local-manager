//! As operações sobre os arquivos de um projeto, usadas pela CLI (direto) e pela GUI
//! (pelo executor).

use std::ops::Range;
use std::path::{Path, PathBuf};

use ppgs_dominio::{Consulta, Conteudo, Projeto};

use crate::portas::{ArquivosDoProjeto, ErroDeArquivo};

/// Mais linhas que isto em um arquivo só dizem que ele é um monte de dados.
const POR_ARQUIVO: usize = 50;
const NO_TOTAL: usize = 1_000;
/// Uma linha de um arquivo gerado pode ter o arquivo inteiro.
const MAIOR_TRECHO: usize = 200;
/// Quanto mostrar antes do que foi achado, numa linha que não cabe inteira.
const ANTES_DO_ACHADO: usize = 40;

/// Uma linha que tem o que se procura.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaAchada {
    /// A partir de 1, como nos editores.
    pub numero: usize,
    /// A linha sem o recuo, cortada se for longa.
    pub trecho: String,
    /// Onde está a primeira ocorrência no trecho, em bytes.
    pub faixa: Range<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Achados {
    pub arquivos: Vec<(PathBuf, Vec<LinhaAchada>)>,
    /// Há mais do que o que está aqui.
    pub cortado: bool,
}

impl Achados {
    pub fn linhas(&self) -> usize {
        self.arquivos.iter().map(|(_, linhas)| linhas.len()).sum()
    }
}

/// Grava um arquivo se ele ainda estiver como quem editou o viu (`None`: não existia).
/// Confere o disco agora, e não o que a tela lembra.
pub fn salvar(
    arquivos: &dyn ArquivosDoProjeto,
    projeto: &Projeto,
    caminho: &Path,
    base: Option<&Conteudo>,
    novo: &Conteudo,
) -> Result<(), ErroDeArquivo> {
    let atual = match arquivos.ler(projeto, caminho) {
        Ok(conteudo) => Some(conteudo),
        Err(ErroDeArquivo::NaoExiste) => None,
        Err(erro) => return Err(erro),
    };
    if atual.as_ref() == base { arquivos.gravar(projeto, caminho, novo) } else { Err(ErroDeArquivo::MudouPorFora) }
}

/// Procura em todos os arquivos de texto do projeto, menos nos que ele diz não serem
/// código (`local.observar.ignorar`).
pub fn buscar(arquivos: &dyn ArquivosDoProjeto, projeto: &Projeto, consulta: &Consulta) -> Result<Achados, String> {
    let mut achados = Achados::default();
    let mut total = 0;
    for caminho in arquivos.listar(projeto)? {
        if projeto.local.as_ref().is_some_and(|l| l.observar.ignora(&caminho)) {
            continue;
        }
        // O que não é texto, ou sumiu desde a listagem, não tem o que procurar.
        let Ok(conteudo) = arquivos.ler(projeto, &caminho) else { continue };
        let mut linhas = Vec::new();
        for (i, linha) in conteudo.texto.lines().enumerate() {
            let Some(primeira) = consulta.ocorrencias(linha).into_iter().next() else { continue };
            if linhas.len() == POR_ARQUIVO || total == NO_TOTAL {
                achados.cortado = true;
                break;
            }
            total += 1;
            linhas.push(cortar(i + 1, linha, primeira));
        }
        if !linhas.is_empty() {
            achados.arquivos.push((caminho, linhas));
        }
        if total == NO_TOTAL && achados.cortado {
            break;
        }
    }
    Ok(achados)
}

fn cortar(numero: usize, linha: &str, achada: Range<usize>) -> LinhaAchada {
    let recuo = linha.len() - linha.trim_start().len();
    // Quem procura por espaços pode achá-los no próprio recuo.
    let mut inicio = recuo.min(achada.start);
    let mut trecho = String::new();
    if achada.end - inicio > MAIOR_TRECHO {
        inicio = linha.floor_char_boundary(achada.start.saturating_sub(ANTES_DO_ACHADO)).max(inicio);
        trecho.push('…');
    }
    let marca = trecho.len();
    let fim = linha.floor_char_boundary(inicio + MAIOR_TRECHO);
    trecho.push_str(linha.get(inicio..fim).unwrap_or_default().trim_end());
    let no_trecho = |posicao: usize| (posicao.saturating_sub(inicio) + marca).min(trecho.len());
    LinhaAchada { numero, faixa: no_trecho(achada.start)..no_trecho(achada.end), trecho }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::falsos::{ArquivosFalsos, projeto};

    fn consulta(texto: &str) -> Consulta {
        Consulta { texto: texto.into(), diferencia_caixa: false }
    }

    #[test]
    fn salvar_recusa_o_que_mudou_desde_que_foi_lido() {
        let arquivos = ArquivosFalsos::com(&[("a.py", "um\n")]);
        let caminho = Path::new("a.py");
        let lido = arquivos.ler(&projeto(), caminho).unwrap();
        let novo = Conteudo::do_disco("dois\n".into());

        arquivos.mudar_por_fora("a.py", Some("outro\n"));
        let feito = salvar(&arquivos, &projeto(), caminho, Some(&lido), &novo);
        assert_eq!(feito, Err(ErroDeArquivo::MudouPorFora));
        assert_eq!(arquivos.texto("a.py").as_deref(), Some("outro\n"));

        arquivos.mudar_por_fora("a.py", None);
        assert_eq!(salvar(&arquivos, &projeto(), caminho, Some(&lido), &novo), Err(ErroDeArquivo::MudouPorFora));
        assert_eq!(salvar(&arquivos, &projeto(), caminho, None, &novo), Ok(()));
        assert_eq!(arquivos.texto("a.py").as_deref(), Some("dois\n"));
    }

    #[test]
    fn a_busca_diz_a_linha_e_deixa_de_fora_o_que_o_projeto_ignora() {
        let mut projeto = projeto();
        projeto.local.as_mut().unwrap().observar.ignorar = vec!["pedidos".into()];
        let arquivos = ArquivosFalsos::com(&[
            ("main.py", "import os\n\n    abrir_Mesa(1)  \n"),
            ("pedidos/1.json", "mesa"),
            ("vazio.py", ""),
        ]);
        let achados = buscar(&arquivos, &projeto, &consulta("mesa")).unwrap();
        let faixa = 6..10;
        let linha = LinhaAchada { numero: 3, trecho: "abrir_Mesa(1)".into(), faixa };
        assert_eq!(achados, Achados { arquivos: vec![("main.py".into(), vec![linha])], cortado: false });
    }

    #[test]
    fn a_busca_avisa_quando_ha_mais_do_que_mostra() {
        let muitas = "x\n".repeat(POR_ARQUIVO + 1);
        let exatas = "x\n".repeat(POR_ARQUIVO);
        let arquivos = ArquivosFalsos::com(&[("a", &muitas), ("b", &exatas)]);
        let achados = buscar(&arquivos, &projeto(), &consulta("x")).unwrap();
        assert_eq!((achados.linhas(), achados.cortado), (2 * POR_ARQUIVO, true));
        let arquivos = ArquivosFalsos::com(&[("b", &exatas)]);
        assert!(!buscar(&arquivos, &projeto(), &consulta("x")).unwrap().cortado);
    }

    #[test]
    fn numa_linha_enorme_o_trecho_mostra_o_que_foi_achado() {
        let linha = format!("{}agulha{}", "é".repeat(5_000), "ç".repeat(5_000));
        let arquivos = ArquivosFalsos::com(&[("a", &linha)]);
        let achados = buscar(&arquivos, &projeto(), &consulta("agulha")).unwrap();
        let LinhaAchada { trecho, faixa, .. } = &achados.arquivos[0].1[0];
        assert_eq!(&trecho[faixa.clone()], "agulha");
        assert!(trecho.len() <= MAIOR_TRECHO + "…".len());
    }
}
