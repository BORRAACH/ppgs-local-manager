//! O adaptador de arquivos contra pastas e repositórios de verdade.

#![allow(clippy::unwrap_used, clippy::panic, reason = "as funções de apoio também são teste")]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

use ppgs_aplicacao::{ArquivosDoProjeto, ErroDeArquivo, servicos_arquivos};
use ppgs_dominio::{Conteudo, Execucao, Identificador, Imagem, Limites, Projeto};
use ppgs_infra::{ArquivosNaPasta, GitPelaLinhaDeComando};

struct Cena {
    arquivos: ArquivosNaPasta,
    pasta: tempfile::TempDir,
    projeto: Projeto,
}

fn nova() -> Cena {
    let pasta = tempfile::tempdir().unwrap();
    let raiz = pasta.path().join("projeto");
    fs::create_dir(&raiz).unwrap();
    let projeto = Projeto {
        id: Identificador::novo("app").unwrap(),
        nome: "App".into(),
        descricao: String::new(),
        raiz,
        imagem: Imagem { dockerfile: "/Dockerfile".into(), dependencias: Vec::new() },
        execucao: Execucao {
            comando: vec!["x".into()],
            pasta_codigo: "/app".into(),
            pasta_dados: "/dados".into(),
            ambiente: BTreeMap::new(),
            ocultar: vec!["segredos".into()],
        },
        limites: Limites::default(),
        local: None,
        antes_do_commit: None,
    };
    let git = GitPelaLinhaDeComando::novo(pasta.path().join("execucao"));
    Cena { arquivos: ArquivosNaPasta::novo(git), pasta, projeto }
}

impl Cena {
    fn escrever(&self, caminho: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let caminho = self.projeto.raiz.join(caminho);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(&caminho, bytes).unwrap();
        caminho
    }

    fn git(&self, args: &[&str]) {
        assert!(Command::new("git").arg("-C").arg(&self.projeto.raiz).args(args).status().unwrap().success());
    }

    fn listar(&self) -> Vec<String> {
        self.arquivos.listar(&self.projeto).unwrap().iter().map(|c| c.display().to_string()).collect()
    }

    fn ler(&self, caminho: &str) -> Result<Conteudo, ErroDeArquivo> {
        self.arquivos.ler(&self.projeto, Path::new(caminho))
    }

    fn gravar(&self, caminho: &str, texto: &str) -> Result<(), ErroDeArquivo> {
        self.arquivos.gravar(&self.projeto, Path::new(caminho), &Conteudo::do_disco(texto.into()))
    }
}

#[test]
fn num_repositorio_a_lista_segue_o_git() {
    let c = nova();
    c.git(&["init", "--quiet"]);
    c.escrever(".gitignore", ".venv\nchave.json\n");
    c.escrever(".venv/lib.py", "");
    c.escrever("chave.json", "");
    c.escrever("pasta/ação com espaço.py", "");
    let apagado = c.escrever("apagado.py", "");
    c.git(&["add", "."]);
    fs::remove_file(apagado).unwrap();
    c.escrever("novo.py", "");
    assert_eq!(c.listar(), [".gitignore", "novo.py", "pasta/ação com espaço.py"]);
}

#[test]
fn fora_de_um_repositorio_a_lista_deixa_de_fora_o_que_o_projeto_esconde() {
    let c = nova();
    c.escrever("a/b.py", "");
    c.escrever("segredos/x", "");
    symlink(&c.projeto.raiz, c.projeto.raiz.join("circulo")).unwrap();
    assert_eq!(c.listar(), ["a/b.py"]);
}

#[test]
fn gravar_mantem_as_permissoes_as_quebras_de_linha_e_os_links() {
    let c = nova();
    let script = c.escrever("rodar.sh", "a\r\nb\r\n");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o750)).unwrap();
    symlink("rodar.sh", c.projeto.raiz.join("atalho.sh")).unwrap();

    let mut conteudo = c.ler("atalho.sh").unwrap();
    assert_eq!(conteudo.texto, "a\nb\n");
    conteudo.texto.push_str("c\n");
    c.arquivos.gravar(&c.projeto, Path::new("atalho.sh"), &conteudo).unwrap();

    assert_eq!(fs::read(&script).unwrap(), b"a\r\nb\r\nc\r\n");
    assert_eq!(fs::metadata(&script).unwrap().permissions().mode() & 0o777, 0o750);
    assert!(c.projeto.raiz.join("atalho.sh").is_symlink(), "o link continua sendo um link");
    assert_eq!(fs::read_dir(&c.projeto.raiz).unwrap().count(), 2, "nenhum temporário ficou para trás");
}

#[test]
fn nenhum_caminho_sai_do_projeto() {
    let c = nova();
    let fora = c.pasta.path().join("fora.txt");
    fs::write(&fora, "intocado").unwrap();
    symlink(c.pasta.path(), c.projeto.raiz.join("pasta")).unwrap();
    symlink(&fora, c.projeto.raiz.join("link.txt")).unwrap();
    symlink(c.pasta.path().join("nada.txt"), c.projeto.raiz.join("quebrado.txt")).unwrap();
    c.escrever(".git/config", "intocado");
    symlink(".git/config", c.projeto.raiz.join("disfarce")).unwrap();

    for caminho in ["link.txt", "pasta/fora.txt", "pasta/novo.txt", "../fora.txt", "quebrado.txt", "disfarce"] {
        assert!(c.ler(caminho).is_err(), "ler {caminho}");
        assert!(c.gravar(caminho, "x").is_err(), "gravar {caminho}");
        assert!(c.arquivos.criar(&c.projeto, Path::new(caminho)).is_err(), "criar {caminho}");
    }
    assert!(c.arquivos.criar(&c.projeto, fora.as_path()).is_err());
    assert_eq!(fs::read_to_string(&fora).unwrap(), "intocado");
    assert_eq!(fs::read_to_string(c.projeto.raiz.join(".git/config")).unwrap(), "intocado");
    assert!(!c.pasta.path().join("nada.txt").exists() && !c.pasta.path().join("novo.txt").exists());
}

#[test]
fn o_que_nao_da_para_editar_sem_estragar_e_recusado() {
    let c = nova();
    c.escrever("imagem.png", b"\x89PNG\0\0");
    c.escrever("latin1.txt", b"a\xe7\xe3o");
    c.escrever("enorme.json", "x".repeat(1024 * 1024 + 1));
    c.escrever("no_limite.json", "x".repeat(1024 * 1024));
    fs::create_dir(c.projeto.raiz.join("pasta")).unwrap();
    assert_eq!(c.ler("imagem.png"), Err(ErroDeArquivo::NaoEhTexto));
    assert_eq!(c.ler("latin1.txt"), Err(ErroDeArquivo::NaoEhTexto));
    assert!(matches!(c.ler("enorme.json"), Err(ErroDeArquivo::GrandeDemais(_))));
    assert!(c.ler("no_limite.json").is_ok());
    assert_eq!(c.ler("nada.txt"), Err(ErroDeArquivo::NaoExiste));
    assert!(c.ler("pasta").is_err() && c.gravar("pasta", "x").is_err());
    assert!(c.projeto.raiz.join("pasta").is_dir());
}

#[test]
fn criar_faz_as_pastas_que_faltam_e_nao_toca_no_que_existe() {
    let c = nova();
    c.arquivos.criar(&c.projeto, Path::new("a/b/novo.py")).unwrap();
    assert_eq!(c.ler("a/b/novo.py").unwrap().texto, "");
    c.gravar("a/b/novo.py", "texto").unwrap();
    assert!(c.arquivos.criar(&c.projeto, Path::new("a/b/novo.py")).is_err());
    assert!(c.arquivos.criar(&c.projeto, Path::new("a/b/novo.py/outro")).is_err());
    assert_eq!(c.ler("a/b/novo.py").unwrap().texto, "texto");
}

#[test]
fn salvar_nao_passa_por_cima_do_que_outro_programa_gravou() {
    let c = nova();
    let caminho = c.escrever("a.py", "um\n");
    let lido = c.ler("a.py").unwrap();
    fs::write(&caminho, "de fora\n").unwrap();
    let novo = Conteudo::do_disco("daqui\n".into());
    let salvar = |base| servicos_arquivos::salvar(&c.arquivos, &c.projeto, Path::new("a.py"), Some(base), &novo);
    assert_eq!(salvar(&lido), Err(ErroDeArquivo::MudouPorFora));
    assert_eq!(fs::read_to_string(&caminho).unwrap(), "de fora\n");
    assert_eq!(salvar(&c.ler("a.py").unwrap()), Ok(()));
    assert_eq!(fs::read_to_string(&caminho).unwrap(), "daqui\n");
}
