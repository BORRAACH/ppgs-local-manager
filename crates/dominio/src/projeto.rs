use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::Identificador;

/// Um software gerenciado, como descrito no seu `projeto.toml`.
#[derive(Clone, Debug, PartialEq)]
pub struct Projeto {
    pub id: Identificador,
    pub nome: String,
    pub descricao: String,
    /// Onde está o código na máquina. É montado somente leitura nas instâncias.
    pub raiz: PathBuf,
    pub imagem: Imagem,
    pub execucao: Execucao,
    pub limites: Limites,
    /// Como rodá-lo direto na máquina, fora de sandbox.
    pub local: Option<ExecucaoLocal>,
    pub antes_do_commit: Option<AntesDoCommit>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Imagem {
    /// Caminho absoluto do Dockerfile.
    pub dockerfile: PathBuf,
    /// Arquivos do projeto, relativos à raiz, que a imagem copia. Quando um deles
    /// (ou o Dockerfile) muda, a imagem é refeita.
    pub dependencias: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Execucao {
    pub comando: Vec<String>,
    /// Onde o código aparece dentro da instância.
    pub pasta_codigo: String,
    /// Onde ficam os dados graváveis, um por instância.
    pub pasta_dados: String,
    pub ambiente: BTreeMap<String, String>,
    /// Caminhos do projeto que a instância não deve enxergar (dados reais, chaves).
    pub ocultar: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limites {
    pub memoria_mb: u32,
    pub cpus: f32,
}

impl Default for Limites {
    fn default() -> Self {
        Self { memoria_mb: 768, cpus: 1.0 }
    }
}

/// A execução direta na máquina, com a janela e os dados de verdade.
#[derive(Clone, Debug, PartialEq)]
pub struct ExecucaoLocal {
    /// Um programa com `/` no nome é relativo à raiz do projeto.
    pub comando: Vec<String>,
    pub ambiente: BTreeMap<String, String>,
    /// Onde ele atende, se for feito para o navegador, e não para uma janela própria.
    pub porta: Option<u16>,
    pub observar: Observacao,
}

impl ExecucaoLocal {
    /// O endereço para abrir no navegador. `localhost`, e não um IP: só nele as páginas
    /// sem HTTPS podem usar tudo o que o navegador oferece.
    pub fn endereco(&self) -> Option<String> {
        self.porta.map(|porta| format!("http://localhost:{porta}"))
    }
}

/// Quais arquivos, ao mudar, pedem um reinício.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Observacao {
    /// Extensões sem o ponto (`py`) ou nomes inteiros (`qmldir`).
    pub extensoes: Vec<String>,
    /// Um nome solto (`logs`) vale em qualquer pasta; um caminho (`data/cardapio`)
    /// vale só a partir da raiz.
    pub ignorar: Vec<PathBuf>,
}

impl Observacao {
    /// Se um arquivo ou pasta, relativo à raiz, deve ser deixado de lado.
    pub fn ignora(&self, relativo: &Path) -> bool {
        self.ignorar.iter().any(|regra| {
            if regra.components().count() > 1 {
                relativo.starts_with(regra)
            } else {
                relativo.components().any(|c| matches!(c, Component::Normal(nome) if nome == regra.as_os_str()))
            }
        })
    }

    pub fn observa(&self, relativo: &Path) -> bool {
        let serve = |parte: Option<&std::ffi::OsStr>| {
            parte.and_then(|p| p.to_str()).is_some_and(|p| self.extensoes.iter().any(|e| e == p))
        };
        (serve(relativo.extension()) || serve(relativo.file_name())) && !self.ignora(relativo)
    }
}

/// Algo que o projeto pede para rodar antes de um commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AntesDoCommit {
    /// O texto da caixa na tela de commit.
    pub rotulo: String,
    pub comando: Vec<String>,
    /// O que o comando muda e deve entrar no commit.
    pub incluir: Vec<PathBuf>,
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_o_codigo_pede_reinicio_e_nao_os_dados_que_o_proprio_programa_grava() {
        let observar = Observacao {
            extensoes: vec!["py".into(), "json".into(), "qmldir".into()],
            ignorar: vec!["pedidos".into(), "data/cardapio".into(), "Config/estilo.json".into()],
        };
        for sim in ["main.py", "Config/fontes.py", "qml/estilo/qmldir", "docs/cardapio/x.json", "data/outro.json"] {
            assert!(observar.observa(Path::new(sim)), "{sim}");
        }
        for nao in
            ["pedidos/1.json", "docker/pedidos/a.json", "data/cardapio/pizzas.json", "Config/estilo.json", "a.md"]
        {
            assert!(!observar.observa(Path::new(nao)), "{nao}");
        }
    }
}
