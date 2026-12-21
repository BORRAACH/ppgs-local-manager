//! Os cenários de teste em TOML, ao lado do projeto ou do ambiente que eles testam
//! (docs/cenarios.md).

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use ppgs_aplicacao::{ProjetoComDefeito, RepositorioDeCenarios};
use ppgs_dominio::{Acao, Cenario, Espera, Falha, Identificador, Palco, Passo, Rede, Requisicao};
use serde::{Deserialize, Serialize};

const PASTA: &str = "cenarios";
const NENHUMA: &str = "nenhuma";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Escrito {
    nome: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    instancias: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rede: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ao_terminar: Option<String>,
    passo: Vec<PassoEscrito>,
}

/// Cada passo tem uma ação só, e os campos que ela usa.
#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
struct PassoEscrito {
    nome: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    iniciar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reiniciar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    esperar_log: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    executar: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    provocar_falha: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    requisitar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    esperar_requisicao: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    em: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    saida_contem: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    de: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    para: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    codigo: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sem_resposta: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resposta_contem: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    no_contrato: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    limite_s: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    corpo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cabecalhos: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    guardar: Option<BTreeMap<String, String>>,
}

fn id(texto: String) -> Result<Identificador, String> {
    Identificador::novo(texto).map_err(|e| e.to_string())
}

fn rota(texto: &str) -> Result<(String, String), String> {
    let (metodo, caminho) = texto.split_once(' ').ok_or_else(|| format!("{texto:?}: use \"POST /caminho\""))?;
    Ok((metodo.to_owned(), caminho.trim().to_owned()))
}

impl PassoEscrito {
    /// Os campos que só servem a algumas ações, para dizer quando um está sobrando: calado,
    /// o passo conferiria menos do que parece.
    fn sobrando(&self, aceitos: &[&str]) -> Option<&'static str> {
        let presentes = [
            ("em", self.em.is_some()),
            ("saida_contem", self.saida_contem.is_some()),
            ("de", self.de.is_some()),
            ("para", self.para.is_some()),
            ("codigo", self.codigo.is_some()),
            ("sem_resposta", self.sem_resposta.is_some()),
            ("resposta_contem", self.resposta_contem.is_some()),
            ("no_contrato", self.no_contrato.is_some()),
            ("corpo", self.corpo.is_some()),
            ("cabecalhos", self.cabecalhos.is_some()),
            ("guardar", self.guardar.is_some()),
        ];
        presentes.into_iter().find(|(nome, presente)| *presente && !aceitos.contains(nome)).map(|(nome, _)| nome)
    }

    fn espera(&self) -> Espera {
        Espera {
            codigo: self.codigo,
            sem_resposta: self.sem_resposta.unwrap_or_default(),
            resposta_contem: self.resposta_contem.clone(),
            no_contrato: self.no_contrato.unwrap_or(true),
            guardar: self.guardar.clone().unwrap_or_default(),
        }
    }

    /// A ação escrita e os outros campos que ela usa.
    fn acoes(&self) -> Result<Vec<(Acao, Vec<&'static str>)>, String> {
        const DA_RESPOSTA: [&str; 5] = ["codigo", "sem_resposta", "resposta_contem", "no_contrato", "guardar"];
        let com_resposta = |mais: &[&'static str]| [&DA_RESPOSTA[..], mais].concat();
        let outro = |campo: &Option<String>| campo.clone().map(id).transpose();
        let mut acoes = Vec::new();
        if let Some(quem) = outro(&self.iniciar)? {
            acoes.push((Acao::Iniciar(quem), Vec::new()));
        }
        if let Some(quem) = outro(&self.parar)? {
            acoes.push((Acao::Parar(quem), Vec::new()));
        }
        if let Some(quem) = outro(&self.reiniciar)? {
            acoes.push((Acao::Reiniciar(quem), Vec::new()));
        }
        if let Some(texto) = self.esperar_log.clone() {
            let em = self.em.clone().filter(|em| em != "todas").map(id).transpose()?;
            acoes.push((Acao::EsperarLog { texto, em }, vec!["em"]));
        }
        if let Some(comando) = self.executar.clone() {
            let em = outro(&self.em)?.ok_or("diga em qual programa: em = \"…\"")?;
            let saida_contem = self.saida_contem.clone();
            acoes.push((Acao::Executar { comando, em, saida_contem }, vec!["em", "saida_contem"]));
        }
        if let Some(falha) = &self.provocar_falha {
            let pedida = Falha::de_nome(falha);
            if pedida.is_none() && falha != NENHUMA {
                return Err(format!("a falha {falha:?} não existe"));
            }
            acoes.push((Acao::ProvocarFalha(pedida), Vec::new()));
        }
        if let Some(texto) = &self.requisitar {
            let (metodo, caminho) = rota(texto)?;
            let requisicao = Requisicao {
                de: outro(&self.de)?.ok_or("diga no lugar de quem: de = \"…\"")?,
                para: outro(&self.para)?,
                metodo,
                caminho,
                cabecalhos: self.cabecalhos.clone().unwrap_or_default().into_iter().collect(),
                corpo: self.corpo.clone().unwrap_or_default(),
            };
            let aceitos = com_resposta(&["de", "para", "cabecalhos", "corpo"]);
            acoes.push((Acao::Requisitar { requisicao, espera: self.espera() }, aceitos));
        }
        if let Some(texto) = &self.esperar_requisicao {
            let (metodo, caminho) = rota(texto)?;
            let acao = Acao::EsperarRequisicao { de: outro(&self.de)?, metodo, caminho, espera: self.espera() };
            acoes.push((acao, com_resposta(&["de"])));
        }
        Ok(acoes)
    }

    fn ler(&self) -> Result<Passo, String> {
        let mut acoes = self.acoes()?.into_iter();
        let (Some((acao, aceitos)), None) = (acoes.next(), acoes.next()) else {
            return Err("cada passo tem exatamente uma ação".into());
        };
        if let Some(campo) = self.sobrando(&aceitos) {
            return Err(format!("{campo} não se usa nesta ação"));
        }
        let limite = self.limite_s.map_or(Passo::LIMITE, Duration::from_secs);
        Ok(Passo { nome: self.nome.clone(), acao, limite })
    }

    /// O caminho de volta, para os passos que a interface sabe criar.
    fn de(passo: &Passo) -> Result<Self, String> {
        let Acao::Requisitar { requisicao, espera } = &passo.acao else {
            return Err("só se criam passos que fazem uma requisição".into());
        };
        let cheio = |mapa: BTreeMap<String, String>| Some(mapa).filter(|m| !m.is_empty());
        Ok(Self {
            nome: passo.nome.clone(),
            requisitar: Some(format!("{} {}", requisicao.metodo, requisicao.caminho)),
            de: Some(requisicao.de.to_string()),
            para: requisicao.para.as_ref().map(ToString::to_string),
            cabecalhos: cheio(requisicao.cabecalhos.iter().cloned().collect()),
            corpo: Some(requisicao.corpo.clone()).filter(|c| !c.is_empty()),
            codigo: espera.codigo,
            sem_resposta: espera.sem_resposta.then_some(true),
            resposta_contem: espera.resposta_contem.clone(),
            no_contrato: (!espera.no_contrato).then_some(false),
            guardar: cheio(espera.guardar.clone()),
            limite_s: (passo.limite != Passo::LIMITE).then_some(passo.limite.as_secs()),
            ..Self::default()
        })
    }
}

fn interpretar(texto: &str, nome: &str, dono: &Dono) -> Result<Cenario, String> {
    let lido: Escrito = toml::from_str(texto).map_err(|e| e.to_string())?;
    let palco = match dono {
        Dono::Ambiente(ambiente) => {
            if lido.instancias.is_some() || lido.rede.is_some() {
                return Err("instancias e rede são de um cenário de projeto: aqui, quem diz é o ambiente".into());
            }
            Palco::Ambiente(ambiente.clone())
        }
        Dono::Projeto(projeto) => Palco::Sandbox {
            projeto: projeto.clone(),
            instancias: lido.instancias.unwrap_or(1),
            rede: match lido.rede.as_deref() {
                None | Some("isolada") => Rede::Isolada,
                Some("internet") => Rede::ComInternet,
                Some(outra) => return Err(format!("rede {outra:?}: use \"isolada\" ou \"internet\"")),
            },
        },
    };
    let manter = match lido.ao_terminar.as_deref() {
        None | Some("remover") => false,
        Some("manter") => true,
        Some(outro) => return Err(format!("ao_terminar {outro:?}: use \"remover\" ou \"manter\"")),
    };
    let passo =
        |(i, p): (usize, &PassoEscrito)| p.ler().map_err(|erro| format!("passo {} ({}): {erro}", i + 1, p.nome));
    let passos = lido.passo.iter().enumerate().map(passo).collect::<Result<_, _>>()?;
    let cenario = Cenario { id: id(nome.to_owned())?, nome: lido.nome, palco, manter, passos };
    cenario.conferir()?;
    Ok(cenario)
}

/// De quem é uma pasta de cenários.
#[derive(Clone)]
enum Dono {
    Projeto(Identificador),
    Ambiente(Identificador),
}

pub struct CenariosEmPastas {
    projetos: Vec<PathBuf>,
    ambientes: Vec<PathBuf>,
}

impl CenariosEmPastas {
    /// As pastas em que os projetos e os ambientes estão descritos.
    pub fn novo(projetos: Vec<PathBuf>, ambientes: Vec<PathBuf>) -> Self {
        Self { projetos, ambientes }
    }

    /// As pastas `<descrições>/<projeto ou ambiente>/cenarios` que existem.
    fn pastas(&self) -> Vec<(PathBuf, Dono)> {
        let dentro = |raizes: &[PathBuf], dono: fn(Identificador) -> Dono| {
            let mut achadas = Vec::new();
            for entrada in raizes.iter().filter_map(|r| fs::read_dir(r).ok()).flatten().flatten() {
                let pasta = entrada.path().join(PASTA);
                let nome = entrada.file_name().into_string().ok().and_then(|n| Identificador::novo(n).ok());
                if let Some(nome) = nome.filter(|_| pasta.is_dir()) {
                    achadas.push((pasta, dono(nome)));
                }
            }
            achadas.sort_by(|(a, _), (b, _)| a.cmp(b));
            achadas
        };
        [dentro(&self.ambientes, Dono::Ambiente), dentro(&self.projetos, Dono::Projeto)].concat()
    }

    /// Ao lado da descrição do ambiente, que é onde os outros dele estão.
    fn pasta_do_ambiente(&self, ambiente: &Identificador) -> Option<PathBuf> {
        let nome = format!("{ambiente}.toml");
        let descrito = self.ambientes.iter().find(|pasta| pasta.join(&nome).is_file())?;
        Some(descrito.join(ambiente.como_str()).join(PASTA))
    }
}

impl RepositorioDeCenarios for CenariosEmPastas {
    fn listar(&self) -> Vec<Result<Cenario, ProjetoComDefeito>> {
        let mut vistos: Vec<Identificador> = Vec::new();
        let mut lidos = Vec::new();
        for (pasta, dono) in self.pastas() {
            let entradas = fs::read_dir(&pasta).into_iter().flatten().flatten().map(|e| e.path());
            let mut arquivos: Vec<_> = entradas.filter(|p| p.extension().is_some_and(|e| e == "toml")).collect();
            arquivos.sort();
            for caminho in arquivos {
                let nome = caminho.file_stem().unwrap_or_default().to_string_lossy();
                let texto = fs::read_to_string(&caminho).map_err(|e| e.to_string());
                let lido = texto.and_then(|texto| interpretar(&texto, &nome, &dono)).and_then(|cenario| {
                    // O nome é o da linha de comando e o do sandbox: um só para todos.
                    if vistos.contains(&cenario.id) {
                        return Err(format!("já há outro cenário chamado {}", cenario.id));
                    }
                    vistos.push(cenario.id.clone());
                    Ok(cenario)
                });
                lidos.push(lido.map_err(|motivo| ProjetoComDefeito { caminho: caminho.clone(), motivo }));
            }
        }
        lidos
    }

    fn criar(&self, cenario: &Cenario) -> Result<PathBuf, String> {
        let Palco::Ambiente(ambiente) = &cenario.palco else {
            return Err("só se criam cenários de um ambiente".into());
        };
        let pasta = self.pasta_do_ambiente(ambiente).ok_or_else(|| format!("{ambiente}.toml não foi encontrado"))?;
        let escrito = Escrito {
            nome: cenario.nome.clone(),
            instancias: None,
            rede: None,
            ao_terminar: cenario.manter.then(|| "manter".to_owned()),
            passo: cenario.passos.iter().map(PassoEscrito::de).collect::<Result<_, _>>()?,
        };
        let texto = toml::to_string_pretty(&escrito).map_err(|e| e.to_string())?;
        let caminho = pasta.join(format!("{}.toml", cenario.id));
        let contexto = |erro: std::io::Error| match erro.kind() {
            ErrorKind::AlreadyExists => format!("{} já existe", caminho.display()),
            _ => format!("{}: {erro}", caminho.display()),
        };
        fs::create_dir_all(&pasta).map_err(contexto)?;
        let novo = OpenOptions::new().write(true).create_new(true).open(&caminho);
        novo.and_then(|mut arquivo| arquivo.write_all(texto.as_bytes())).map_err(contexto)?;
        Ok(caminho)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn do_ambiente(passos: &str) -> Result<Cenario, String> {
        let dono = Dono::Ambiente(Identificador::novo("pedidos").unwrap());
        interpretar(&format!("nome = \"Teste\"\n{passos}"), "teste", &dono)
    }

    #[test]
    fn o_formato_do_documento_e_lido() {
        // O exemplo de docs/cenarios.md: se um mudar sem o outro, este teste avisa.
        let documento = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/cenarios.md"));
        let documento = documento.unwrap();
        let exemplos: Vec<_> =
            documento.split("```toml\n").skip(1).map(|e| e.split("```").next().unwrap_or_default()).collect();
        assert!(exemplos.len() >= 2);
        for exemplo in exemplos {
            let nome = Identificador::novo("app").unwrap();
            let dono = if exemplo.contains("requisitar") { Dono::Ambiente(nome) } else { Dono::Projeto(nome) };
            interpretar(exemplo, "exemplo", &dono).unwrap_or_else(|erro| panic!("{erro}\n{exemplo}"));
        }
    }

    #[test]
    fn um_passo_ambiguo_ou_com_campo_sobrando_e_recusado() {
        let passo = |campos: &str| do_ambiente(&format!("[[passo]]\nnome = \"p\"\n{campos}"));
        assert!(passo("parar = \"site\"").is_ok());
        for (ruim, motivo) in [
            ("", "exatamente uma ação"),
            ("parar = \"a\"\niniciar = \"a\"", "exatamente uma ação"),
            ("parar = \"a\"\nsaida_contem = \"x\"", "saida_contem não se usa"),
            ("executar = [\"ls\"]", "em = "),
            ("provocar_falha = \"inventada\"", "não existe"),
            ("requisitar = \"/api\"\nde = \"a\"", "POST /caminho"),
            ("esperar_requisicao = \"GET /a\"\ncorpo = \"x\"", "corpo não se usa"),
            ("sumir = true", "unknown field"),
        ] {
            let erro = passo(ruim).unwrap_err();
            assert!(erro.contains(motivo), "{ruim}: {erro}");
        }
    }

    #[test]
    fn um_cenario_criado_e_lido_igual_e_nunca_cobre_outro() {
        let pasta = tempfile::tempdir().unwrap();
        fs::write(pasta.path().join("pedidos.toml"), "").unwrap();
        let cenarios = CenariosEmPastas::novo(Vec::new(), vec![pasta.path().to_path_buf()]);
        let texto = "[[passo]]\nnome = \"p\"\nrequisitar = \"POST /api\"\nde = \"site\"\ncodigo = 201\n\
                     cabecalhos = { Accept = \"*/*\" }\ncorpo = \"{\\\"a\\\":\\n1}\"\nguardar = { c = \"/c\" }";
        let cenario = do_ambiente(texto).unwrap();
        let caminho = cenarios.criar(&cenario).unwrap();
        assert_eq!(caminho, pasta.path().join("pedidos/cenarios/teste.toml"));
        assert_eq!(cenarios.listar(), [Ok(cenario.clone())]);
        assert!(cenarios.criar(&cenario).unwrap_err().contains("já existe"));
    }

    #[test]
    fn os_cenarios_deste_repositorio_tem_formato_valido() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let lidos = CenariosEmPastas::novo(vec![raiz.join("projetos")], vec![raiz.join("ambientes")]).listar();
        assert!(!lidos.is_empty() && lidos.iter().all(Result::is_ok), "{lidos:#?}");
    }
}
