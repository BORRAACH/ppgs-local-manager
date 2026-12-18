//! Tarefas do repositório: `cargo xtask ci`, `camadas`, `recursos`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs};

use serde_json::Value;
use sha2::{Digest, Sha256};

type Resultado = Result<(), String>;

/// O que cada crate do workspace pode usar do próprio workspace. Um crate novo só
/// passa depois de entrar aqui, o que obriga a pensar em que camada ele fica.
const CAMADAS: &[(&str, &[&str])] = &[
    ("ppgs-dominio", &[]),
    ("ppgs-aplicacao", &["ppgs-dominio"]),
    ("ppgs-infra", &["ppgs-dominio", "ppgs-aplicacao"]),
    ("ppgs-ui", &["ppgs-dominio", "ppgs-aplicacao"]),
    ("gerenciador", &["ppgs-aplicacao", "ppgs-infra", "ppgs-ui"]),
    ("gerenciador-cli", &["ppgs-dominio", "ppgs-aplicacao", "ppgs-infra"]),
    ("xtask", &[]),
];

/// Só estes podem conhecer o egui.
const COM_EGUI: &[&str] = &["ppgs-ui", "gerenciador"];

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().map_or_else(|| ".".into(), Path::to_path_buf)
}

fn main() -> ExitCode {
    let resultado = match env::args().nth(1).as_deref() {
        Some("ci") => ci(),
        Some("camadas") => camadas(),
        Some("recursos") => recursos(),
        _ => Err("uso: cargo xtask <ci | camadas | recursos>".into()),
    };
    match resultado {
        Ok(()) => ExitCode::SUCCESS,
        Err(erro) => {
            eprintln!("{erro}");
            ExitCode::FAILURE
        }
    }
}

fn cargo(args: &[&str]) -> Command {
    let mut comando = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    comando.args(args).current_dir(raiz());
    comando
}

fn ci() -> Resultado {
    for args in [
        &["fmt", "--all", "--check"] as &[&str],
        &["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"],
        &["test", "--workspace", "--locked"],
    ] {
        println!("── cargo {}", args.join(" "));
        let estado = cargo(args).status().map_err(|e| e.to_string())?;
        if !estado.success() {
            return Err(format!("falhou: cargo {}", args.join(" ")));
        }
    }
    camadas()?;
    recursos()
}

/// Confere as dependências diretas declaradas contra [`CAMADAS`].
fn camadas() -> Resultado {
    let saida = cargo(&["metadata", "--format-version", "1", "--no-deps"]).output().map_err(|e| e.to_string())?;
    if !saida.status.success() {
        return Err(String::from_utf8_lossy(&saida.stderr).into_owned());
    }
    let dados: Value = serde_json::from_slice(&saida.stdout).map_err(|e| e.to_string())?;
    let pacotes = lista(&dados, "packages");
    let membros: BTreeSet<_> = pacotes.iter().map(|p| texto(p, "name")).collect();
    let mut erros = Vec::new();
    for pacote in pacotes {
        let nome = texto(pacote, "name");
        let Some((_, permitidas)) = CAMADAS.iter().find(|(n, _)| *n == nome) else {
            erros.push(format!("{nome}: crate sem camada; inclua-o em CAMADAS (xtask/src/main.rs)"));
            continue;
        };
        for dependencia in lista(pacote, "dependencies").iter().map(|d| texto(d, "name")) {
            if membros.contains(dependencia) && !permitidas.contains(&dependencia) {
                erros.push(format!("{nome} não pode depender de {dependencia}"));
            }
            let do_egui = dependencia.starts_with("egui") || dependencia == "eframe";
            if do_egui && !COM_EGUI.contains(&nome) {
                erros.push(format!("{nome} não pode conhecer o egui ({dependencia})"));
            }
        }
    }
    concluir("camadas", &erros)
}

fn lista<'a>(valor: &'a Value, chave: &str) -> &'a [Value] {
    valor.get(chave).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn texto<'a>(valor: &'a Value, chave: &str) -> &'a str {
    valor.get(chave).and_then(Value::as_str).unwrap_or_default()
}

/// Confere que cada arquivo de terceiros está em `ATRIBUICAO.md` com o SHA-256 certo.
/// As linhas têm a forma `| recursos/… | origem | licença | sha256 |`.
fn recursos() -> Resultado {
    let raiz = raiz();
    let documento = fs::read_to_string(raiz.join("ATRIBUICAO.md")).map_err(|e| format!("ATRIBUICAO.md: {e}"))?;
    let mut registrados = BTreeMap::new();
    for linha in documento.lines() {
        let colunas: Vec<_> = linha.trim_matches('|').split('|').map(|c| c.trim().trim_matches('`')).collect();
        if let [arquivo, _, _, resumo] = colunas.as_slice()
            && arquivo.starts_with("recursos/")
        {
            registrados.insert((*arquivo).to_owned(), (*resumo).to_owned());
        }
    }
    let mut erros = Vec::new();
    for pasta in ["recursos/fontes", "recursos/icones"] {
        for entrada in fs::read_dir(raiz.join(pasta)).map_err(|e| format!("{pasta}: {e}"))? {
            let caminho = entrada.map_err(|e| e.to_string())?.path();
            let nome = format!("{pasta}/{}", caminho.file_name().unwrap_or_default().to_string_lossy());
            let conteudo = fs::read(&caminho).map_err(|e| format!("{nome}: {e}"))?;
            let resumo: String = Sha256::digest(conteudo).iter().map(|b| format!("{b:02x}")).collect();
            match registrados.remove(&nome) {
                None => erros.push(format!("{nome} não está em ATRIBUICAO.md ({resumo})")),
                Some(esperado) if esperado != resumo => erros.push(format!("{nome} mudou: agora é {resumo}")),
                Some(_) => {}
            }
        }
    }
    erros.extend(registrados.into_keys().map(|nome| format!("{nome} está em ATRIBUICAO.md mas não existe")));
    concluir("recursos", &erros)
}

fn concluir(nome: &str, erros: &[String]) -> Resultado {
    if erros.is_empty() {
        println!("── {nome}: ok");
        Ok(())
    } else {
        Err(format!("{nome}:\n  {}", erros.join("\n  ")))
    }
}
