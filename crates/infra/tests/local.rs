//! Processos de verdade, iniciados, vigiados e encerrados como o gerenciador faz.

#![allow(clippy::unwrap_used, reason = "as funções de apoio também são teste")]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use ppgs_aplicacao::{ProcessoVisto, ProcessosLocais};
use ppgs_dominio::{AreaDeTrabalho, Execucao, ExecucaoLocal, Identificador, Imagem, Limites, Observacao, Projeto};
use ppgs_infra::ProcessosNaMaquina;

struct Cena {
    pasta: tempfile::TempDir,
    processos: ProcessosNaMaquina,
}

impl Cena {
    fn nova() -> Self {
        let pasta = tempfile::tempdir().unwrap();
        fs::create_dir(pasta.path().join("projeto")).unwrap();
        let processos = ProcessosNaMaquina::novo(pasta.path().join("locais"));
        Self { pasta, processos }
    }

    /// Outro gerenciador sobre a mesma pasta: a CLI, ou a janela reaberta.
    fn outro(&self) -> ProcessosNaMaquina {
        ProcessosNaMaquina::novo(self.pasta.path().join("locais"))
    }

    fn raiz(&self) -> PathBuf {
        self.pasta.path().join("projeto")
    }

    fn projeto(&self, roteiro: &str) -> Projeto {
        Projeto {
            id: Identificador::novo("app").unwrap(),
            nome: "App".into(),
            descricao: String::new(),
            raiz: self.raiz(),
            imagem: Imagem { dockerfile: "/Dockerfile".into(), dependencias: Vec::new() },
            execucao: Execucao {
                comando: vec!["x".into()],
                pasta_codigo: "/app".into(),
                pasta_dados: "/dados".into(),
                ambiente: BTreeMap::new(),
                ocultar: Vec::new(),
            },
            limites: Limites::default(),
            local: Some(ExecucaoLocal {
                comando: vec!["sh".into(), "-c".into(), roteiro.into()],
                ambiente: BTreeMap::from([("SAUDACAO".into(), "olá; echo $HOME".into())]),
                porta: None,
                observar: Observacao { extensoes: vec!["py".into()], ignorar: vec!["dados".into()] },
            }),
            antes_do_commit: None,
        }
    }

    fn log(&self) -> Vec<String> {
        let (envio, linhas) = channel();
        let id = Identificador::novo("app").unwrap();
        self.processos.acompanhar_log(&id, false, Box::new(move |l| envio.send(l.texto).unwrap())).unwrap();
        linhas.iter().collect()
    }
}

fn esperar(o_que: &str, pronto: impl Fn() -> bool) {
    let limite = Instant::now() + Duration::from_secs(10);
    while !pronto() {
        assert!(Instant::now() < limite, "nunca aconteceu: {o_que}");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn roda_na_pasta_do_projeto_com_o_ambiente_dele_e_guarda_o_log() {
    let c = Cena::nova();
    let projeto = c.projeto("pwd; echo \"$SAUDACAO\"; echo erro >&2; exit 7");
    c.processos.iniciar(&projeto, None).unwrap();
    esperar("o fim", || c.processos.ver(&projeto).processo == ProcessoVisto::Encerrado { codigo: Some(7) });
    let raiz = c.raiz().canonicalize().unwrap().display().to_string();
    assert_eq!(c.log(), [raiz.as_str(), "olá; echo $HOME", "erro"]);

    // Quem não o iniciou não sabe o código, mas sabe que acabou.
    assert_eq!(c.outro().ver(&projeto).processo, ProcessoVisto::Encerrado { codigo: None });
}

#[test]
fn outro_gerenciador_reencontra_o_processo_e_pode_para_lo() {
    let c = Cena::nova();
    let projeto = c.projeto("sleep 60");
    let pid = c.processos.iniciar(&projeto, None).unwrap();
    let outro = c.outro();
    assert_eq!(outro.ver(&projeto).processo, ProcessoVisto::Rodando { pid });
    assert!(outro.iniciar(&projeto, None).unwrap_err().contains("já está rodando"));
    outro.parar(&projeto).unwrap();
    assert_eq!(c.processos.ver(&projeto).processo, ProcessoVisto::Parado, "parado a pedido não é queda");
    outro.parar(&projeto).unwrap();
}

#[test]
fn quem_ignora_o_pedido_de_encerrar_e_forcado_junto_com_os_filhos() {
    let c = Cena::nova();
    let projeto = c.projeto("trap '' TERM; sleep 60 & echo $!; while :; do sleep 0.1; done");
    c.processos.iniciar(&projeto, None).unwrap();
    esperar("o filho nascer", || !c.log().is_empty());
    let filho = c.log()[0].clone();
    c.processos.parar(&projeto).unwrap();
    assert_eq!(c.processos.ver(&projeto).processo, ProcessoVisto::Parado);
    esperar("o filho sumir", || fs::read_to_string(format!("/proc/{filho}/stat")).map_or(true, |s| s.contains(") Z")));
}

#[test]
fn um_pid_reaproveitado_por_outro_programa_nunca_e_encerrado() {
    let c = Cena::nova();
    let projeto = c.projeto("sleep 60");
    c.processos.iniciar(&projeto, None).unwrap();
    c.processos.parar(&projeto).unwrap();
    let mut alheio = Command::new("sleep").arg("60").stdin(Stdio::null()).spawn().unwrap();
    // A anotação aponta para o número do programa alheio, mas com outro início.
    let anotacao = format!(r#"{{"processo":{{"pid":{},"inicio":1,"boot":"x"}}}}"#, alheio.id());
    fs::write(c.pasta.path().join("locais/app/estado.json"), anotacao).unwrap();
    assert_eq!(c.processos.ver(&projeto).processo, ProcessoVisto::Encerrado { codigo: None });
    c.processos.parar(&projeto).unwrap();
    assert!(alheio.try_wait().unwrap().is_none(), "o programa alheio foi encerrado");
    alheio.kill().unwrap();
    alheio.wait().unwrap();
}

#[test]
fn um_reinicio_continua_o_log_e_um_inicio_comeca_outro() {
    let c = Cena::nova();
    let projeto = c.projeto("echo oi");
    let acabou = || matches!(c.processos.ver(&projeto).processo, ProcessoVisto::Encerrado { .. });
    let (envio, recebidas) = channel();
    let _seguindo = c.processos.acompanhar_log(&projeto.id, true, Box::new(move |l| _ = envio.send(l.texto))).unwrap();
    c.processos.iniciar(&projeto, None).unwrap();
    esperar("o primeiro", acabou);
    c.processos.iniciar(&projeto, Some("main.py mudou")).unwrap();
    esperar("o segundo", acabou);
    assert_eq!(c.log(), ["oi", "── reiniciado: main.py mudou ──", "oi"]);
    // Quem acompanha recebe tudo, mesmo quando o arquivo é trocado por outro.
    thread::sleep(Duration::from_millis(500));
    c.processos.iniciar(&projeto, None).unwrap();
    esperar("o terceiro", acabou);
    assert_eq!(c.log(), ["oi"]);
    let mut vistas = Vec::new();
    while let Ok(linha) = recebidas.recv_timeout(Duration::from_millis(700)) {
        vistas.push(linha);
    }
    assert_eq!(vistas, ["oi", "── reiniciado: main.py mudou ──", "oi", "oi"]);
}

#[test]
fn a_area_lembrada_sobrevive_ao_processo_e_ao_gerenciador() {
    let c = Cena::nova();
    let projeto = c.projeto("true");
    let area = AreaDeTrabalho { seletor: "3".into(), nome: "3".into(), monitor: "eDP-1".into() };
    c.processos.lembrar_area(&projeto, &area).unwrap();
    c.processos.iniciar(&projeto, None).unwrap();
    c.processos.parar(&projeto).unwrap();
    assert_eq!(c.outro().ver(&projeto).area, Some(area));
}

#[test]
fn um_programa_que_nao_existe_explica_o_que_fazer() {
    let c = Cena::nova();
    let mut projeto = c.projeto("");
    projeto.local.as_mut().unwrap().comando = vec![".venv/bin/python".into()];
    let erro = c.processos.iniciar(&projeto, None).unwrap_err();
    assert!(erro.contains("uv sync") && erro.contains(&*c.raiz().to_string_lossy()), "{erro}");
    assert_eq!(c.processos.ver(&projeto).processo, ProcessoVisto::Parado);
}

#[test]
fn a_varredura_ve_o_codigo_e_nao_os_dados() {
    let c = Cena::nova();
    let projeto = c.projeto("");
    let raiz = c.raiz();
    for pasta in ["dados", "sub"] {
        fs::create_dir(raiz.join(pasta)).unwrap();
    }
    for nome in ["main.py", "sub/b.py", "dados/c.py", "leia.md"] {
        fs::write(raiz.join(nome), "x").unwrap();
    }
    std::os::unix::fs::symlink(&raiz, raiz.join("sub/volta")).unwrap();
    let antes = c.processos.varrer(&projeto);
    assert_eq!(antes.keys().map(|c| c.to_str().unwrap()).collect::<Vec<_>>(), ["main.py", "sub/b.py"]);
    fs::write(raiz.join("sub/b.py"), "xy").unwrap();
    assert_ne!(c.processos.varrer(&projeto), antes);
}
