//! O adaptador inteiro contra um `docker` de mentira: confere o que seria
//! executado e como as respostas são entendidas.

#![allow(clippy::unwrap_used, reason = "as funções de apoio também são teste")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use ppgs_aplicacao::{ErroDoMotor, EstadoObservado, MotorDeSandbox, servicos};
use ppgs_dominio::{
    Execucao, Identificador, Imagem, Instancia, Limites, PedidoDeSandbox, Projeto, Rede, RefInstancia, Sandbox,
};
use ppgs_infra::Docker;

const ROTULOS: &str =
    "ppgs.gerenciador=1,ppgs.instancia=maquina-a,ppgs.projeto=app,ppgs.rede=internet,ppgs.sandbox=app-7";

struct Cena {
    pasta: tempfile::TempDir,
    motor: Docker,
}

impl Cena {
    fn nova() -> Self {
        let pasta = tempfile::tempdir().unwrap();
        for sub in ["respostas", "erros", "projeto/segredos"] {
            fs::create_dir_all(pasta.path().join(sub)).unwrap();
        }
        fs::write(pasta.path().join("projeto/chave"), "real").unwrap();
        fs::write(pasta.path().join("projeto/Dockerfile"), "FROM scratch").unwrap();
        let roteiro = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/docker-falso.sh");
        let motor = Docker::com_programa(
            "sh".into(),
            vec![roteiro.into(), pasta.path().into()],
            pasta.path().join("sandboxes"),
        );
        Self { pasta, motor }
    }

    fn responder(&self, nome: &str, texto: &str) {
        fs::write(self.pasta.path().join("respostas").join(nome), texto).unwrap();
    }

    fn falhar(&self, nome: &str, texto: &str) {
        fs::write(self.pasta.path().join("erros").join(nome), texto).unwrap();
    }

    fn chamadas(&self, comeco: &str) -> Vec<String> {
        let todas = fs::read_to_string(self.pasta.path().join("chamadas.txt")).unwrap_or_default();
        todas.lines().filter(|l| l.starts_with(comeco)).map(str::to_owned).collect()
    }

    fn dados(&self) -> PathBuf {
        self.pasta.path().join("sandboxes")
    }

    fn projeto(&self) -> Projeto {
        let raiz = self.pasta.path().join("projeto");
        Projeto {
            id: Identificador::novo("app").unwrap(),
            nome: "App".into(),
            descricao: String::new(),
            imagem: Imagem { dockerfile: raiz.join("Dockerfile"), dependencias: Vec::new() },
            raiz,
            execucao: Execucao {
                comando: vec!["python".into(), "main.py".into()],
                pasta_codigo: "/app".into(),
                pasta_dados: "/dados".into(),
                ambiente: BTreeMap::from([("MODO".into(), "teste; rm -rf /".into())]),
                ocultar: vec!["segredos".into(), "chave".into(), "nao-existe".into()],
            },
            limites: Limites::default(),
            local: None,
            antes_do_commit: None,
        }
    }

    fn criar(&self, quantidade: usize, rede: Rede) -> Result<ppgs_dominio::Sandbox, ErroDoMotor> {
        let projeto = self.projeto();
        let pedido = PedidoDeSandbox { projeto: projeto.id.clone(), quantidade, rede };
        servicos::criar_sandbox(&self.motor, &projeto, &pedido, &mut |_| {}, &mut |_| {})
    }
}

#[test]
fn a_instancia_nasce_isolada_com_codigo_somente_leitura_e_segredos_escondidos() {
    let cena = Cena::nova();
    cena.criar(2, Rede::Isolada).unwrap();

    assert!(cena.chamadas("network create").concat().contains("--internal"));
    let execucoes = cena.chamadas("run");
    assert_eq!(execucoes.len(), 2);
    let raiz = cena.pasta.path().join("projeto");
    let primeira = execucoes.first().unwrap();
    for esperado in [
        format!("src={},dst=/app,readonly", raiz.display()),
        format!("src={}/app-1/maquina-a,dst=/dados ", cena.dados().display()),
        "type=tmpfs,dst=/app/segredos,tmpfs-mode=1777".into(),
        "src=/dev/null,dst=/app/chave,readonly".into(),
        "--cap-drop ALL".into(),
        "--label ppgs.gerenciador=1".into(),
        "MODO=teste; rm -rf /".into(),
    ] {
        assert!(primeira.contains(&esperado), "faltou {esperado:?} em {primeira}");
    }
    assert!(!primeira.contains("nao-existe"));
    assert!(!primeira.contains("--user 0:"), "não pode rodar como root: {primeira}");
}

#[test]
fn a_internet_so_e_liberada_a_pedido() {
    let cena = Cena::nova();
    cena.criar(1, Rede::ComInternet).unwrap();
    assert!(!cena.chamadas("network create").concat().contains("--internal"));
}

#[test]
fn a_imagem_so_e_construida_quando_falta_ou_muda() {
    let cena = Cena::nova();
    cena.criar(1, Rede::Isolada).unwrap();
    cena.responder("image-ls", "sha256:abc\n");
    cena.criar(1, Rede::Isolada).unwrap();
    let construcoes = cena.chamadas("build");
    assert_eq!(construcoes.len(), 1);

    let etiqueta = |chamadas: Vec<String>| chamadas.last().unwrap().clone();
    let antes = etiqueta(cena.chamadas("image ls"));
    fs::write(cena.pasta.path().join("projeto/Dockerfile"), "FROM outra").unwrap();
    cena.motor.preparar_imagem(&cena.projeto(), &mut |_| {}).unwrap();
    assert_ne!(antes, etiqueta(cena.chamadas("image ls")));
}

#[test]
fn uma_instancia_que_nao_sobe_desfaz_tudo_inclusive_os_dados() {
    let cena = Cena::nova();
    cena.falhar("run", "docker: Error response from daemon: falta memória");
    cena.responder("ps", "");
    let erro = cena.criar(2, Rede::Isolada).unwrap_err();
    assert!(erro.to_string().contains("falta memória"));
    assert_eq!(fs::read_dir(cena.dados()).unwrap().count(), 0);
}

#[test]
fn na_rede_de_um_ambiente_cada_container_diz_o_proprio_projeto() {
    let cena = Cena::nova();
    let id = |texto: &str| Identificador::novo(texto).unwrap();
    let sandbox = Sandbox { id: id("conversa"), projeto: None, rede: Rede::Isolada, instancias: Vec::new() };
    cena.motor.criar_sandbox(&sandbox).unwrap();
    assert!(!cena.chamadas("network create").concat().contains("ppgs.projeto"));
    cena.motor.criar_instancia(&cena.projeto(), &sandbox, &Instancia::nova(id("app"), id("app")), &id("app")).unwrap();
    assert!(cena.chamadas("run").concat().contains("--label ppgs.projeto=app"));

    // Desfazer para refazer não pode levar os dados junto.
    cena.responder("ps", "aaa\n");
    cena.motor.desfazer_instancia(&sandbox.referencia(&id("app"))).unwrap();
    assert_eq!(cena.chamadas("rm"), ["rm --force --volumes aaa"]);
    assert!(cena.dados().join("conversa/app").is_dir());
}

#[test]
fn um_comando_dentro_da_instancia_devolve_o_codigo_e_nao_passa_do_limite() {
    let cena = Cena::nova();
    let alvo = RefInstancia { sandbox: Identificador::novo("a").unwrap(), nome: Identificador::novo("b").unwrap() };
    cena.responder("ps", "aaa\n");
    cena.responder("exec", "dentro\n");
    let comando = ["ls", "a b; rm"].map(str::to_owned);
    let saida = cena.motor.executar(&alvo, &comando, Duration::from_secs(5)).unwrap();
    assert_eq!((saida.codigo, saida.texto.as_str()), (0, "dentro\n"));
    assert_eq!(cena.chamadas("exec"), ["exec aaa ls a b; rm"]);
    let erro = cena.motor.executar(&alvo, &["demorar".into()], Duration::from_millis(50)).unwrap_err();
    assert!(erro.to_string().contains("não terminou"), "{erro}");
}

#[test]
fn os_enderecos_vem_da_rede_e_do_container_com_o_nosso_rotulo() {
    let cena = Cena::nova();
    let alvo = RefInstancia { sandbox: Identificador::novo("a").unwrap(), nome: Identificador::novo("b").unwrap() };
    assert!(cena.motor.endereco_da_maquina(&alvo.sandbox).is_err(), "a rede não existe");
    cena.responder("network-ls", "rrr\n");
    cena.responder("network-inspect", "fd00::1\n172.20.0.1\n");
    assert_eq!(cena.motor.endereco_da_maquina(&alvo.sandbox).unwrap().to_string(), "172.20.0.1");
    assert!(cena.chamadas("network ls").concat().contains("label=ppgs.gerenciador=1"));
    cena.responder("ps", "aaa\n");
    cena.responder("inspect", "\n");
    assert!(cena.motor.endereco(&alvo).unwrap_err().to_string().contains("não está rodando"));
    cena.responder("inspect", "172.20.0.2\n");
    assert_eq!(cena.motor.endereco(&alvo).unwrap().to_string(), "172.20.0.2");
}

#[test]
fn remover_toca_so_no_que_tem_o_rotulo_do_sandbox() {
    let cena = Cena::nova();
    let sandbox = cena.criar(1, Rede::Isolada).unwrap();
    cena.responder("ps", "aaa\nbbb\n");
    cena.responder("network-ls", "rrr\n");
    cena.motor.remover_sandbox(&sandbox.id).unwrap();

    let buscas = [cena.chamadas("ps --all --quiet"), cena.chamadas("network ls --quiet")].concat();
    assert!(!buscas.is_empty());
    for busca in buscas {
        assert!(busca.contains("label=ppgs.gerenciador=1") && busca.contains("label=ppgs.sandbox=app-1"), "{busca}");
    }
    assert_eq!(cena.chamadas("rm"), ["rm --force --volumes aaa bbb"]);
    assert_eq!(cena.chamadas("network rm"), ["network rm rrr"]);
    assert!(!cena.dados().join("app-1").exists());
}

#[test]
fn listar_junta_redes_e_containers_e_mostra_sandbox_sem_instancia() {
    let cena = Cena::nova();
    cena.responder("ps", &format!(r#"{{"State":"exited","Status":"Exited (1) 5 seconds ago","Labels":"{ROTULOS}"}}"#));
    cena.responder(
        "network-ls",
        &format!(
            "{{\"Labels\":\"{ROTULOS}\"}}\n{{\"Labels\":\"ppgs.gerenciador=1,ppgs.projeto=app,ppgs.rede=isolada,ppgs.sandbox=app-8\"}}"
        ),
    );
    let sandboxes = cena.motor.listar().unwrap();
    let [com, sem] = sandboxes.as_slice() else { panic!("{sandboxes:?}") };
    assert_eq!(com.rede, Rede::ComInternet);
    assert_eq!(com.instancias.first().unwrap().estado, EstadoObservado::Encerrado { codigo: 1 });
    assert!(sem.instancias.is_empty());
}

#[test]
fn um_id_com_dados_deixados_para_tras_nao_e_reaproveitado() {
    let cena = Cena::nova();
    fs::create_dir_all(cena.dados().join("app-1/maquina-a")).unwrap();
    assert_eq!(cena.motor.reservar(&cena.projeto()).unwrap().como_str(), "app-2");
}

#[test]
fn descartar_o_acompanhamento_mata_o_processo_do_log() {
    let cena = Cena::nova();
    let sandbox = cena.criar(1, Rede::Isolada).unwrap();
    cena.responder("ps", "aaa\n");
    cena.responder("logs", "2026-12-18T14:00:00.000000001Z olá\n");
    let alvo = sandbox.referencia(&sandbox.instancias.first().unwrap().nome);
    let ((linhas, recebidas), (fim, encerrado)) = (channel(), channel());
    let acompanhamento = cena
        .motor
        .acompanhar_logs(
            &alvo,
            None,
            true,
            Box::new(move |l| linhas.send(l).unwrap()),
            Box::new(move || fim.send(()).unwrap()),
        )
        .unwrap();
    assert_eq!(recebidas.recv_timeout(Duration::from_secs(10)).unwrap().texto, "olá");
    let inicio = Instant::now();
    drop(acompanhamento);
    encerrado.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(inicio.elapsed() < Duration::from_secs(10));
}

#[test]
fn os_problemas_comuns_do_docker_dizem_o_que_fazer() {
    let cena = Cena::nova();
    cena.falhar(
        "version",
        "permission denied while trying to connect to the docker API at unix:///var/run/docker.sock",
    );
    let Err(ErroDoMotor::Indisponivel(texto)) = cena.motor.verificar() else { panic!() };
    assert!(texto.contains("usermod"));
    cena.falhar(
        "version",
        "Cannot connect to the Docker daemon at unix:///var/run/docker.sock. Is the docker daemon running?",
    );
    let Err(ErroDoMotor::Indisponivel(texto)) = cena.motor.verificar() else { panic!() };
    assert!(texto.contains("systemctl"));
    let ausente = Docker::com_programa("/nao/existe/docker".into(), Vec::new(), cena.dados());
    let Err(ErroDoMotor::Indisponivel(texto)) = ausente.verificar() else { panic!() };
    assert!(texto.contains("não está instalado"));
}
