//! Atualizações de verdade, com o cargo, de um programa mínimo.

#![allow(clippy::unwrap_used, reason = "as funções de apoio também são teste")]

use std::cell::Cell;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use ppgs_aplicacao::{Atualizador, Avanco};
use ppgs_infra::AtualizacaoPeloCodigo;

const PROGRAMA: &str = r#"fn main() { println!("gerenciador {}", env!("PPGS_VERSAO")); }"#;

struct Cena {
    pasta: tempfile::TempDir,
}

impl Cena {
    fn nova() -> Self {
        let cena = Self { pasta: tempfile::tempdir().unwrap() };
        cena.escrever("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"apps/*\"]\n");
        cena.escrever("Cargo.lock", "version = 4\n\n[[package]]\nname = \"gerenciador\"\nversion = \"0.1.0\"\n");
        cena.escrever(
            "apps/gerenciador/Cargo.toml",
            "[package]\nname = \"gerenciador\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        );
        cena.escrever("apps/gerenciador/src/main.rs", PROGRAMA);
        for pasta in ["crates", "recursos"] {
            fs::create_dir(cena.projeto().join(pasta)).unwrap();
        }
        cena
    }

    fn projeto(&self) -> PathBuf {
        self.pasta.path().join("projeto")
    }

    fn instalado(&self) -> PathBuf {
        self.pasta.path().join("bin/gerenciador")
    }

    fn escrever(&self, caminho: &str, texto: &str) {
        let caminho = self.projeto().join(caminho);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, texto).unwrap();
    }

    fn atualizador(&self) -> AtualizacaoPeloCodigo {
        AtualizacaoPeloCodigo::do_instalado(self.projeto(), self.instalado(), self.pasta.path().join("dados"))
    }

    fn versao_instalada(&self) -> String {
        // Um processo que outro teste está criando pode segurar por um instante a cópia
        // recém-escrita, e o sistema não executa um arquivo aberto para escrita.
        let limite = Instant::now() + Duration::from_secs(5);
        let saida = loop {
            match Command::new(self.instalado()).output() {
                Err(erro) if erro.kind() == ErrorKind::ExecutableFileBusy && Instant::now() < limite => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                saida => break saida.unwrap(),
            }
        };
        String::from_utf8(saida.stdout).unwrap().trim().to_owned()
    }
}

#[test]
fn compila_troca_o_executavel_e_passa_a_estar_em_dia() {
    let c = Cena::nova();
    let nova = c.atualizador().procurar().unwrap().unwrap();
    let mut avancos: Vec<Avanco> = Vec::new();
    c.atualizador().instalar(&mut |a| avancos.push(a), &|| false).unwrap();
    assert_eq!(c.versao_instalada(), format!("gerenciador {nova}"));
    assert_eq!(c.atualizador().procurar(), Ok(None));
    assert!(avancos.is_sorted_by(|a, b| a.fracao <= b.fracao), "{avancos:?}");
    assert!((avancos.last().unwrap().fracao - 1.0).abs() < f32::EPSILON);

    // O que não entra no programa não é uma versão nova; o que entra, é.
    c.escrever("docs/leia.md", "x");
    c.escrever("crates/ui/src/app_testes.rs", "x");
    assert_eq!(c.atualizador().procurar(), Ok(None));
    c.escrever("crates/ui/src/app.rs", "x");
    assert!(c.atualizador().procurar().unwrap().is_some());
}

#[test]
fn codigo_que_nao_compila_diz_o_erro_e_deixa_a_instalada_como_estava() {
    let c = Cena::nova();
    c.atualizador().instalar(&mut |_| {}, &|| false).unwrap();
    let antes = c.versao_instalada();
    c.escrever("apps/gerenciador/src/main.rs", "fn main() { nao_existe(); }");
    let erro = c.atualizador().instalar(&mut |_| {}, &|| false).unwrap_err();
    assert!(erro.starts_with("error") && erro.contains("nao_existe"), "{erro}");
    assert!(erro.contains("compilacao.log"), "{erro}");
    assert_eq!(c.versao_instalada(), antes);
}

#[test]
fn desistir_encerra_a_compilacao_na_hora_e_nao_troca_nada() {
    let c = Cena::nova();
    c.escrever("apps/gerenciador/build.rs", "fn main() { std::thread::sleep(std::time::Duration::from_secs(60)); }");
    let inicio = Instant::now();
    let desistiu = Cell::new(false);
    let resultado = c.atualizador().instalar(&mut |_| {}, &|| {
        desistiu.set(desistiu.get() || inicio.elapsed() > Duration::from_secs(2));
        desistiu.get()
    });
    assert!(resultado.is_err());
    assert!(inicio.elapsed() < Duration::from_secs(20));
    assert!(!c.instalado().exists());
}

#[test]
fn uma_copia_compilada_a_mao_nao_se_atualiza() {
    let c = Cena::nova();
    let dados = c.pasta.path().join("dados");
    let erro = AtualizacaoPeloCodigo::nova(c.projeto(), c.instalado(), None, dados).procurar().unwrap_err();
    assert!(erro.contains("gerenciador-cli atualizar"), "{erro}");
}
