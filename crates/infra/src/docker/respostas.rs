//! Lê o que o Docker responde. Uma linha que não dá para entender é ignorada com
//! aviso no log: um container estranho não pode esconder os outros.

use std::net::Ipv4Addr;

use crate::texto::sem_cores;
use ppgs_aplicacao::{EstadoObservado, Fluxo, InstanciaObservada, LinhaBruta, SandboxObservado};
use ppgs_dominio::{Identificador, Rede};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::argumentos::{ROTULO_INSTANCIA, ROTULO_PROJETO, ROTULO_REDE, ROTULO_SANDBOX};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Container {
    state: String,
    status: String,
    labels: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RedeDoDocker {
    labels: String,
}

fn linhas<T: DeserializeOwned>(saida: &str) -> impl Iterator<Item = T> {
    saida.lines().filter(|l| !l.trim().is_empty()).filter_map(|linha| {
        serde_json::from_str(linha).inspect_err(|erro| log::warn!("resposta do Docker ignorada: {erro}")).ok()
    })
}

/// Um rótulo na lista `a=b,c=d`. Os nossos valores não têm vírgula nem `=`.
fn rotulo<'a>(rotulos: &'a str, nome: &str) -> Option<&'a str> {
    rotulos.split(',').find_map(|r| r.split_once('=').filter(|(n, _)| *n == nome)).map(|(_, valor)| valor)
}

fn sandbox(rotulos: &str) -> Option<SandboxObservado> {
    Some(SandboxObservado {
        id: Identificador::novo(rotulo(rotulos, ROTULO_SANDBOX)?).ok()?,
        projeto: rotulo(rotulos, ROTULO_PROJETO).and_then(|p| Identificador::novo(p).ok()),
        rede: if rotulo(rotulos, ROTULO_REDE) == Some("internet") { Rede::ComInternet } else { Rede::Isolada },
        instancias: Vec::new(),
    })
}

pub fn redes(saida: &str) -> Vec<SandboxObservado> {
    linhas::<RedeDoDocker>(saida).filter_map(|r| sandbox(&r.labels)).collect()
}

pub fn containers(saida: &str) -> Vec<(SandboxObservado, InstanciaObservada)> {
    linhas::<Container>(saida)
        .filter_map(|c| {
            let nome = Identificador::novo(rotulo(&c.labels, ROTULO_INSTANCIA)?).ok()?;
            let estado = match c.state.as_str() {
                "created" => EstadoObservado::Criado,
                "exited" | "dead" => EstadoObservado::Encerrado { codigo: codigo_de_saida(&c.status) },
                // running, paused, restarting e removing: o processo ainda está lá.
                _ => EstadoObservado::Rodando,
            };
            let sandbox = sandbox(&c.labels)?;
            let projeto = sandbox.projeto.clone()?;
            Some((sandbox, InstanciaObservada { nome, projeto, estado }))
        })
        .collect()
}

/// O código em `Exited (143) 2 minutes ago`. Sem código legível, algo deu errado.
fn codigo_de_saida(status: &str) -> i32 {
    status
        .split_once('(')
        .and_then(|(_, resto)| resto.split_once(')'))
        .and_then(|(codigo, _)| codigo.parse().ok())
        .unwrap_or(-1)
}

/// O primeiro endereço IPv4 de uma resposta com um por linha.
pub fn ipv4(saida: &str) -> Option<Ipv4Addr> {
    saida.split_whitespace().find_map(|texto| texto.parse().ok())
}

/// Separa a data que `--timestamps` põe na frente de cada linha.
pub fn linha_de_log(fluxo: Fluxo, linha: &str) -> LinhaBruta {
    let (quando, texto) = match linha.split_once(' ') {
        Some((data, texto)) if parece_data(data) => (Some(data.to_owned()), texto),
        None if parece_data(linha) => (Some(linha.to_owned()), ""),
        _ => (None, linha),
    };
    LinhaBruta { quando, fluxo, texto: sem_cores(texto) }
}

fn parece_data(texto: &str) -> bool {
    texto.len() >= 20 && texto.starts_with(|c: char| c.is_ascii_digit()) && texto.ends_with('Z') && texto.contains('T')
}

#[cfg(test)]
mod testes {
    use super::*;

    const ROTULOS: &str =
        "ppgs.gerenciador=1,ppgs.instancia=maquina-a,ppgs.projeto=app,ppgs.rede=isolada,ppgs.sandbox=app-1";

    fn container(state: &str, status: &str, labels: &str) -> String {
        serde_json::json!({"ID": "x", "Names": "app-1-maquina-a", "State": state, "Status": status, "Labels": labels})
            .to_string()
    }

    #[test]
    fn le_estado_e_codigo_de_saida() {
        let saida = [
            container("running", "Up 3 minutes", ROTULOS),
            container("exited", "Exited (137) 2 minutes ago", ROTULOS),
            container("created", "Created", ROTULOS),
        ]
        .join("\n");
        let estados: Vec<_> = containers(&saida).into_iter().map(|(_, i)| i.estado).collect();
        assert_eq!(
            estados,
            [EstadoObservado::Rodando, EstadoObservado::Encerrado { codigo: 137 }, EstadoObservado::Criado]
        );
    }

    #[test]
    fn uma_linha_estranha_nao_esconde_as_outras() {
        let saida = format!(
            "lixo\n{}\n{}",
            container("running", "Up", "ppgs.gerenciador=1,ppgs.sandbox=../../etc"),
            container("running", "Up", ROTULOS)
        );
        assert_eq!(containers(&saida).len(), 1);
    }

    #[test]
    fn a_linha_de_log_perde_a_data_e_as_cores_mas_nao_o_texto() {
        let linha = linha_de_log(Fluxo::Saida, "2026-12-18T14:00:00.000000001Z \u{1b}[31mcomanda nº 5\u{1b}[0m");
        assert_eq!(linha.quando.as_deref(), Some("2026-12-18T14:00:00.000000001Z"));
        assert_eq!(linha.texto, "comanda nº 5");
        assert_eq!(linha_de_log(Fluxo::Erro, "sem data aqui").texto, "sem data aqui");
    }
}
