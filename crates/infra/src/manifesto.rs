//! Lê os `projeto.toml`. O formato está documentado no README.

use std::collections::BTreeMap;
use std::fs;
use std::num::NonZeroU16;
use std::path::{Component, Path, PathBuf};

use ppgs_aplicacao::{ProjetoComDefeito, RepositorioDeProjetos};
use ppgs_dominio::{AntesDoCommit, Execucao, ExecucaoLocal, Identificador, Imagem, Limites, Observacao, Projeto};
use serde::Deserialize;

pub const NOME_DO_ARQUIVO: &str = "projeto.toml";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifesto {
    id: String,
    nome: String,
    #[serde(default)]
    descricao: String,
    raiz: PathBuf,
    imagem: ImagemEscrita,
    execucao: ExecucaoEscrita,
    #[serde(default)]
    limites: LimitesEscritos,
    local: Option<LocalEscrito>,
    antes_do_commit: Option<AntesDoCommitEscrito>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LocalEscrito {
    comando: Vec<String>,
    #[serde(default)]
    ambiente: BTreeMap<String, String>,
    porta: Option<NonZeroU16>,
    #[serde(default)]
    observar: ObservarEscrito,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ObservarEscrito {
    extensoes: Vec<String>,
    #[serde(default)]
    ignorar: Vec<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AntesDoCommitEscrito {
    rotulo: String,
    comando: Vec<String>,
    #[serde(default)]
    incluir: Vec<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImagemEscrita {
    dockerfile: PathBuf,
    #[serde(default)]
    dependencias: Vec<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExecucaoEscrita {
    comando: Vec<String>,
    #[serde(default = "pasta_codigo")]
    pasta_codigo: String,
    #[serde(default = "pasta_dados")]
    pasta_dados: String,
    #[serde(default)]
    ambiente: BTreeMap<String, String>,
    #[serde(default)]
    ocultar: Vec<PathBuf>,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LimitesEscritos {
    memoria_mb: u32,
    cpus: f32,
}

impl Default for LimitesEscritos {
    fn default() -> Self {
        let Limites { memoria_mb, cpus } = Limites::default();
        Self { memoria_mb, cpus }
    }
}

fn pasta_codigo() -> String {
    "/app".into()
}

fn pasta_dados() -> String {
    "/dados".into()
}

/// Um caminho que fica dentro da raiz do projeto: relativo e sem `..`.
fn interno(caminho: &Path) -> Result<(), String> {
    if caminho.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
        Ok(())
    } else {
        Err(format!("{} precisa ser um caminho relativo, dentro do projeto", caminho.display()))
    }
}

pub fn ler(arquivo: &Path) -> Result<Projeto, String> {
    let texto = fs::read_to_string(arquivo).map_err(|e| e.to_string())?;
    let manifesto: Manifesto = toml::from_str(&texto).map_err(|e| e.to_string())?;
    let pasta = arquivo.parent().unwrap_or(Path::new("."));

    // `join` mantém um caminho absoluto como está.
    let raiz = pasta.join(&manifesto.raiz);
    let raiz = raiz.canonicalize().map_err(|e| format!("raiz {}: {e}", raiz.display()))?;
    let dockerfile = pasta.join(&manifesto.imagem.dockerfile);
    let dockerfile = dockerfile.canonicalize().map_err(|e| format!("dockerfile {}: {e}", dockerfile.display()))?;

    let Manifesto { id, nome, descricao, imagem, execucao, limites, local, antes_do_commit, .. } = manifesto;
    imagem.dependencias.iter().chain(&execucao.ocultar).try_for_each(|c| interno(c))?;
    if let Some(local) = &local {
        local.observar.ignorar.iter().try_for_each(|c| interno(c))?;
    }
    if let Some(antes) = &antes_do_commit {
        antes.incluir.iter().try_for_each(|c| interno(c))?;
    }
    for (nome, comando) in [
        ("execucao.comando", Some(&execucao.comando)),
        ("local.comando", local.as_ref().map(|l| &l.comando)),
        ("antes_do_commit.comando", antes_do_commit.as_ref().map(|a| &a.comando)),
    ] {
        if comando.is_some_and(Vec::is_empty) {
            return Err(format!("{nome} está vazio"));
        }
    }
    for destino in [&execucao.pasta_codigo, &execucao.pasta_dados] {
        if !destino.starts_with('/') || destino == "/" {
            return Err(format!("{destino:?} precisa ser um caminho absoluto dentro da instância"));
        }
    }
    if limites.memoria_mb < 64 || limites.cpus.is_nan() || limites.cpus <= 0.0 {
        return Err("limites: use ao menos 64 MB de memória e mais de 0 CPU".into());
    }
    Ok(Projeto {
        id: Identificador::novo(id).map_err(|e| e.to_string())?,
        nome,
        descricao,
        raiz,
        imagem: Imagem { dockerfile, dependencias: imagem.dependencias },
        execucao: Execucao {
            comando: execucao.comando,
            pasta_codigo: execucao.pasta_codigo,
            pasta_dados: execucao.pasta_dados,
            ambiente: execucao.ambiente,
            ocultar: execucao.ocultar,
        },
        limites: Limites { memoria_mb: limites.memoria_mb, cpus: limites.cpus },
        local: local.map(|LocalEscrito { comando, ambiente, porta, observar }| ExecucaoLocal {
            comando,
            ambiente,
            porta: porta.map(NonZeroU16::get),
            observar: Observacao { extensoes: observar.extensoes, ignorar: observar.ignorar },
        }),
        antes_do_commit: antes_do_commit.map(|AntesDoCommitEscrito { rotulo, comando, incluir }| AntesDoCommit {
            rotulo,
            comando,
            incluir,
        }),
    })
}

/// Os projetos que existem como `<pasta>/<qualquer nome>/projeto.toml`.
pub struct ProjetosEmPastas {
    pastas: Vec<PathBuf>,
}

impl ProjetosEmPastas {
    pub fn novo(pastas: Vec<PathBuf>) -> Self {
        Self { pastas }
    }
}

impl RepositorioDeProjetos for ProjetosEmPastas {
    fn listar(&self) -> Vec<Result<Projeto, ProjetoComDefeito>> {
        let mut arquivos: Vec<PathBuf> = Vec::new();
        for pasta in &self.pastas {
            let Ok(entradas) = fs::read_dir(pasta) else { continue };
            let mut daqui: Vec<_> =
                entradas.flatten().map(|e| e.path().join(NOME_DO_ARQUIVO)).filter(|p| p.is_file()).collect();
            daqui.sort();
            arquivos.extend(daqui);
        }
        let mut vistos: Vec<Identificador> = Vec::new();
        let mut lidos = Vec::new();
        for caminho in arquivos {
            let lido = ler(&caminho).and_then(|projeto| {
                if vistos.contains(&projeto.id) {
                    return Err(format!("o id {} já é de outro projeto", projeto.id));
                }
                vistos.push(projeto.id.clone());
                Ok(projeto)
            });
            lidos.push(lido.map_err(|motivo| ProjetoComDefeito { caminho, motivo }));
        }
        lidos
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn escrever(pasta: &Path, nome: &str, conteudo: &str) {
        let pasta = pasta.join(nome);
        fs::create_dir_all(&pasta).unwrap();
        fs::write(pasta.join("Dockerfile"), "FROM scratch").unwrap();
        fs::write(pasta.join(NOME_DO_ARQUIVO), conteudo).unwrap();
    }

    fn manifesto(id: &str, extra: &str) -> String {
        format!(
            "id = \"{id}\"\nnome = \"X\"\nraiz = \".\"\n[imagem]\ndockerfile = \"Dockerfile\"\n[execucao]\ncomando = [\"x\"]\n{extra}"
        )
    }

    #[test]
    fn um_manifesto_com_defeito_nao_esconde_os_outros() {
        let pasta = tempfile::tempdir().unwrap();
        escrever(pasta.path(), "a", &manifesto("bom", ""));
        escrever(pasta.path(), "b", "isto não é toml");
        escrever(pasta.path(), "c", &manifesto("bom", ""));
        let lidos = ProjetosEmPastas::novo(vec![pasta.path().into(), "/nao/existe".into()]).listar();
        let [Ok(bom), Err(ilegivel), Err(repetido)] = lidos.as_slice() else { panic!("{lidos:?}") };
        assert!(bom.raiz.is_absolute());
        assert!(ilegivel.caminho.ends_with("b/projeto.toml"));
        assert!(repetido.motivo.contains("já é de outro"));
    }

    #[test]
    fn caminhos_que_escapam_do_projeto_sao_recusados() {
        let pasta = tempfile::tempdir().unwrap();
        for ruim in
            ["ocultar = [\"../fora\"]", "ocultar = [\"/etc\"]", "pasta_dados = \"dados\"", "pasta_codigo = \"/\""]
        {
            escrever(pasta.path(), "p", &manifesto("p", ruim));
            assert!(ler(&pasta.path().join("p").join(NOME_DO_ARQUIVO)).is_err(), "{ruim} deveria ser recusado");
        }
    }

    #[test]
    fn os_manifestos_deste_repositorio_tem_formato_valido() {
        let projetos = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../projetos");
        for pasta in fs::read_dir(projetos).unwrap() {
            let arquivo = pasta.unwrap().path().join(NOME_DO_ARQUIVO);
            let lido = toml::from_str::<Manifesto>(&fs::read_to_string(&arquivo).unwrap());
            assert!(lido.is_ok(), "{}: {:?}", arquivo.display(), lido.err());
        }
    }
}
