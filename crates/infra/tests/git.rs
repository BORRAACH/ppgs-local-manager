//! O adaptador do Git contra repositórios de verdade, em pastas temporárias, com um
//! remoto que é só outra pasta.

#![allow(clippy::unwrap_used, clippy::panic, reason = "as funções de apoio também são teste")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use ppgs_aplicacao::{ErroDoGit, Repositorios, Senha, servicos_git};
use ppgs_dominio::{
    AntesDoCommit, Execucao, Identificador, Imagem, Limites, Mudanca, OperacaoGit as O, Projeto, Repositorio,
};
use ppgs_infra::GitPelaLinhaDeComando;

fn git(pasta: &Path, args: &[&str]) -> String {
    let saida = Command::new("git").arg("-C").arg(pasta).args(args).output().unwrap();
    assert!(saida.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&saida.stderr));
    String::from_utf8_lossy(&saida.stdout).trim().to_owned()
}

fn configurar(pasta: &Path) {
    for (chave, valor) in [("user.name", "Teste"), ("user.email", "t@exemplo.invalid"), ("commit.gpgsign", "false")] {
        git(pasta, &["config", chave, valor]);
    }
}

struct Cena {
    git: GitPelaLinhaDeComando,
    pasta: tempfile::TempDir,
    projeto: Projeto,
}

impl Cena {
    /// Um repositório com um commit, já enviado a um remoto.
    fn nova() -> Self {
        let pasta = tempfile::tempdir().unwrap();
        let raiz = pasta.path().join("projeto");
        fs::create_dir(&raiz).unwrap();
        git(pasta.path(), &["init", "--quiet", "--bare", "--initial-branch=master", "remoto.git"]);
        git(&raiz, &["init", "--quiet", "--initial-branch=master"]);
        configurar(&raiz);
        fs::write(raiz.join("main.py"), "um\ndois\ntres\n").unwrap();
        git(&raiz, &["add", "."]);
        git(&raiz, &["commit", "--quiet", "-m", "Primeiro"]);
        git(&raiz, &["remote", "add", "origin", "../remoto.git"]);
        git(&raiz, &["push", "--quiet", "-u", "origin", "master"]);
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
                ocultar: Vec::new(),
            },
            limites: Limites::default(),
            local: None,
            antes_do_commit: None,
        };
        Self { git: GitPelaLinhaDeComando::novo(pasta.path().join("execucao")), pasta, projeto }
    }

    fn raiz(&self) -> &Path {
        &self.projeto.raiz
    }

    fn escrever(&self, nome: &str, texto: &str) -> PathBuf {
        let caminho = self.raiz().join(nome);
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        fs::write(caminho, texto).unwrap();
        nome.into()
    }

    fn ver(&self) -> Repositorio {
        self.git.ver(&self.projeto).unwrap()
    }

    fn operar_de_fato(&self, operacao: &O) -> Result<(), ErroDoGit> {
        servicos_git::operar(&self.git, &self.projeto, operacao, &mut |_| {})
    }

    fn tentar(&self, operacao: &O) -> Result<(), String> {
        self.operar_de_fato(operacao).map_err(|erro| erro.to_string())
    }

    fn operar(&self, operacao: O) {
        self.tentar(&operacao).unwrap_or_else(|erro| panic!("{operacao:?}: {erro}"));
    }

    fn commit(&self, mensagem: &str) {
        let todos = self.ver().fora_da_fila().map(|a| a.caminho.clone()).collect();
        self.operar(O::Preparar(todos));
        self.operar(O::Commit { mensagem: mensagem.into(), preparo: false });
    }

    /// Alguém envia um commit ao remoto a partir de outra cópia.
    fn colega_envia(&self, nome: &str, texto: &str) {
        let copia = self.pasta.path().join("colega");
        git(self.pasta.path(), &["clone", "--quiet", "remoto.git", "colega"]);
        configurar(&copia);
        fs::write(copia.join(nome), texto).unwrap();
        git(&copia, &["add", "."]);
        git(&copia, &["commit", "--quiet", "-m", "Do colega"]);
        git(&copia, &["push", "--quiet"]);
    }
}

#[test]
fn nomes_com_espaco_acento_e_cara_de_opcao_passam_pela_fila_e_pelo_commit() {
    let c = Cena::nova();
    let nomes = ["--all", "cardápio de série.json", ":(top)magia.py", "pasta nova/a*b.txt", "com\nquebra.txt"];
    let caminhos: Vec<_> = nomes.iter().map(|n| c.escrever(n, "x\n")).collect();
    c.escrever("fica de fora.txt", "x\n");
    assert_eq!(c.ver().fora_da_fila().count(), nomes.len() + 1);
    c.operar(O::Preparar(caminhos.clone()));
    let visto = c.ver();
    for caminho in &caminhos {
        assert_eq!(visto.arquivo(caminho).unwrap().fila, Some(Mudanca::Novo), "{caminho:?}");
        assert!(c.git.diferenca(&c.projeto, caminho, true).unwrap().contains("+x"), "{caminho:?}");
    }
    c.operar(O::Retirar(vec![caminhos[0].clone()]));
    assert_eq!(c.ver().na_fila().count(), nomes.len() - 1);
    c.operar(O::Commit { mensagem: "Título\n\n# não é comentário".into(), preparo: false });
    assert_eq!(git(c.raiz(), &["log", "-1", "--format=%B"]), "Título\n\n# não é comentário");
    let sobrou: Vec<_> = c.ver().arquivos.into_iter().map(|a| a.caminho).collect();
    assert_eq!(sobrou, [PathBuf::from("--all"), "fica de fora.txt".into()]);
}

#[test]
fn um_arquivo_preparado_e_editado_de_novo_aparece_dos_dois_lados() {
    let c = Cena::nova();
    let main = c.escrever("main.py", "UM\ndois\ntres\n");
    c.operar(O::Preparar(vec![main.clone()]));
    c.escrever("main.py", "UM\ndois\nTRES\n");
    let visto = c.ver();
    let arquivo = visto.arquivo(&main).unwrap();
    assert_eq!((arquivo.fila, arquivo.fora), (Some(Mudanca::Modificado), Some(Mudanca::Modificado)));
    let lado = |da_fila| c.git.diferenca(&c.projeto, &main, da_fila).unwrap();
    assert!(lado(true).contains("+UM") && !lado(true).contains("+TRES"));
    assert!(lado(false).contains("+TRES") && !lado(false).contains("+UM"));

    // Descartar joga fora só o que não está na fila.
    c.operar(O::Descartar(vec![main]));
    assert_eq!(fs::read_to_string(c.raiz().join("main.py")).unwrap(), "UM\ndois\ntres\n");
}

#[test]
fn descartar_apaga_o_arquivo_novo_pedido_e_nenhum_outro() {
    let c = Cena::nova();
    let novo = c.escrever("novo.txt", "conteúdo\n");
    c.escrever("outro.txt", "conteúdo\n");
    assert!(c.git.diferenca(&c.projeto, &novo, false).unwrap().contains("+conteúdo"));
    c.operar(O::Descartar(vec![novo.clone()]));
    assert!(!c.raiz().join(novo).exists());
    assert!(c.raiz().join("outro.txt").exists());
    assert!(c.tentar(&O::Descartar(vec!["main.py".into()])).is_err(), "nada a descartar nele");
}

#[test]
fn retirar_um_renomeado_desfaz_os_dois_lados() {
    let c = Cena::nova();
    git(c.raiz(), &["mv", "main.py", "principal.py"]);
    let visto = c.ver();
    let arquivo = visto.na_fila().next().unwrap().clone();
    assert_eq!((arquivo.fila, arquivo.de), (Some(Mudanca::Renomeado), Some("main.py".into())));
    c.operar(O::Retirar(vec![arquivo.caminho]));
    assert_eq!(c.ver().na_fila().count(), 0);
}

#[test]
fn enviar_puxar_e_o_aviso_quando_os_caminhos_se_separam() {
    let c = Cena::nova();
    assert!(c.tentar(&O::Enviar).unwrap_err().contains("Nada a enviar"));
    c.escrever("a.txt", "a\n");
    c.commit("Meu");
    assert_eq!((c.ver().adiante, c.ver().commits[0].enviado), (1, false));
    c.operar(O::Enviar);
    assert_eq!((c.ver().adiante, c.ver().commits[0].enviado), (0, true));

    c.colega_envia("b.txt", "b\n");
    c.operar(O::Buscar);
    assert_eq!(c.ver().atras, 1);
    c.operar(O::Puxar);
    assert!(c.raiz().join("b.txt").exists());

    c.escrever("c.txt", "c\n");
    c.commit("Outro meu");
    git(&c.pasta.path().join("colega"), &["commit", "--quiet", "--allow-empty", "-m", "Mais um"]);
    git(&c.pasta.path().join("colega"), &["push", "--quiet"]);
    let erro = c.tentar(&O::Enviar).unwrap_err();
    assert!(erro.contains("caminhos diferentes"), "{erro}");
    let erro = c.tentar(&O::Puxar).unwrap_err();
    assert!(erro.contains("caminhos diferentes") || erro.to_lowercase().contains("fast-forward"), "{erro}");
    assert_eq!(c.ver().commits[0].assunto, "Outro meu", "puxar não pode mexer no que é seu");
}

#[test]
fn uma_branch_nova_e_enviada_com_o_mesmo_nome_e_as_remotas_podem_ser_abertas() {
    let c = Cena::nova();
    c.operar(O::CriarBranch("tela/mapa".into()));
    c.escrever("mapa.qml", "x\n");
    c.commit("Mapa");
    c.operar(O::Enviar);
    assert_eq!(c.ver().upstream.as_deref(), Some("origin/tela/mapa"));
    c.operar(O::TrocarBranch { nome: "master".into(), remota: false });
    c.operar(O::ApagarBranch { nome: "tela/mapa".into(), forcar: true });
    let visto = c.ver();
    assert!(visto.branches.iter().any(|b| b.remota && b.nome == "origin/tela/mapa"));
    assert!(!visto.branches.iter().any(|b| b.nome.contains("HEAD")));
    c.operar(O::TrocarBranch { nome: "origin/tela/mapa".into(), remota: true });
    assert_eq!(c.ver().branch.as_deref(), Some("tela/mapa"));
}

#[test]
fn apagar_uma_branch_com_commits_so_dela_precisa_ser_forcado() {
    let c = Cena::nova();
    c.operar(O::CriarBranch("ideia".into()));
    c.escrever("ideia.txt", "x\n");
    c.commit("Ideia");
    let ideia = |forcar| O::ApagarBranch { nome: "ideia".into(), forcar };
    assert!(c.tentar(&ideia(true)).unwrap_err().contains("branch atual"));
    c.operar(O::TrocarBranch { nome: "master".into(), remota: false });
    assert!(!c.ver().branches.iter().find(|b| b.nome == "ideia").unwrap().mesclada);
    assert!(c.tentar(&ideia(false)).unwrap_err().contains("se perderiam"));
    c.operar(O::Mesclar("ideia".into()));
    c.operar(ideia(false));
    assert_eq!(c.ver().branches.len(), 1);
}

#[test]
fn nomes_de_branch_perigosos_ou_invalidos_sao_recusados() {
    let c = Cena::nova();
    for nome in ["-D", "--orphan", "a b", "a..b", "@{-1}", "fim/"] {
        assert!(c.tentar(&O::CriarBranch(nome.into())).is_err(), "{nome}");
        assert!(c.tentar(&O::ApagarBranch { nome: nome.into(), forcar: true }).is_err(), "{nome}");
    }
    assert_eq!(c.ver().branches.len(), 1);
}

#[test]
fn um_conflito_pode_ser_resolvido_ou_o_merge_cancelado() {
    let c = Cena::nova();
    c.operar(O::CriarBranch("lado".into()));
    c.escrever("main.py", "do lado\n");
    c.commit("Lado");
    c.operar(O::TrocarBranch { nome: "master".into(), remota: false });
    c.escrever("main.py", "daqui\n");
    c.commit("Daqui");

    let erro = c.tentar(&O::Mesclar("lado".into())).unwrap_err();
    assert!(erro.contains("main.py"), "{erro}");
    let visto = c.ver();
    assert!(visto.mesclando && visto.conflitos().count() == 1);
    assert!(c.tentar(&O::TrocarBranch { nome: "lado".into(), remota: false }).is_err());
    assert!(c.tentar(&O::Descartar(vec!["main.py".into()])).is_err());
    c.operar(O::CancelarMerge);
    assert_eq!(fs::read_to_string(c.raiz().join("main.py")).unwrap(), "daqui\n");
    assert!(!c.ver().mesclando);

    assert!(c.tentar(&O::Mesclar("lado".into())).is_err());
    let main = c.escrever("main.py", "os dois\n");
    let fechar = O::Commit { mensagem: "Junta".into(), preparo: false };
    assert!(c.tentar(&fechar).unwrap_err().contains("conflitos"));
    c.operar(O::Preparar(vec![main]));
    c.operar(fechar);
    let visto = c.ver();
    assert!(!visto.mesclando && visto.arquivos.is_empty());
}

#[test]
fn os_guardados_sao_achados_pelo_hash_mesmo_quando_mudam_de_posicao() {
    let c = Cena::nova();
    for nome in ["primeiro", "segundo"] {
        c.escrever(&format!("{nome}.txt"), "x\n");
        c.operar(O::Guardar { mensagem: format!("{nome}: teste") });
    }
    assert!(c.ver().arquivos.is_empty());
    let guardados = c.ver().guardados;
    let textos: Vec<_> = guardados.iter().map(|g| g.texto.as_str()).collect();
    assert_eq!(textos, ["segundo: teste", "primeiro: teste"]);
    let [segundo, primeiro] = [&guardados[0], &guardados[1]].map(|g| g.hash.clone());
    c.operar(O::ApagarGuardado(segundo.clone()));
    c.operar(O::AplicarGuardado { hash: primeiro });
    assert!(c.raiz().join("primeiro.txt").exists() && !c.raiz().join("segundo.txt").exists());
    assert!(c.ver().guardados.is_empty());
    assert!(c.tentar(&O::ApagarGuardado(segundo)).unwrap_err().contains("não existem mais"));
}

#[test]
fn desfazer_o_commit_mantem_as_alteracoes_e_recusa_um_ja_enviado() {
    let c = Cena::nova();
    c.escrever("a.txt", "a\n");
    c.commit("Cedo demais");
    c.operar(O::DesfazerCommit);
    let visto = c.ver();
    assert_eq!((visto.commits[0].assunto.as_str(), visto.na_fila().count()), ("Primeiro", 1));
    c.operar(O::Commit { mensagem: "Agora sim".into(), preparo: false });
    c.operar(O::Enviar);
    assert!(c.tentar(&O::DesfazerCommit).unwrap_err().contains("já foi enviado"));
}

#[test]
fn o_preparo_entra_no_commit_e_se_falhar_o_commit_nao_acontece() {
    let mut c = Cena::nova();
    let preparo = |comando: &str| {
        Some(AntesDoCommit {
            rotulo: "Grafo".into(),
            comando: vec!["sh".into(), "-c".into(), comando.into()],
            incluir: vec!["grafo".into()],
        })
    };
    let main = c.escrever("main.py", "novo\n");
    c.escrever("rascunho.txt", "não entra\n");
    c.operar(O::Preparar(vec![main]));
    let fazer = O::Commit { mensagem: "Com grafo".into(), preparo: true };

    c.projeto.antes_do_commit = preparo("echo deu ruim >&2; exit 3");
    assert!(c.tentar(&fazer).unwrap_err().contains("deu ruim"));
    assert_eq!(c.ver().commits[0].assunto, "Primeiro");

    c.projeto.antes_do_commit = preparo("mkdir -p grafo && echo ok > grafo/g.json");
    c.operar(fazer);
    let arquivos = git(c.raiz(), &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(arquivos.lines().collect::<Vec<_>>(), ["grafo/g.json", "main.py"]);
}

#[test]
fn uma_pasta_dentro_de_outro_repositorio_nao_e_tratada_como_um() {
    let mut c = Cena::nova();
    let dentro = c.raiz().join("dentro");
    fs::create_dir(&dentro).unwrap();
    c.projeto.raiz = dentro;
    assert!(c.git.ver(&c.projeto).unwrap_err().contains("é outro"));
    assert!(c.tentar(&O::CriarBranch("x".into())).is_err());
    c.projeto.raiz = c.pasta.path().to_path_buf();
    assert!(c.git.ver(&c.projeto).unwrap_err().contains("não é um repositório"));
}

#[test]
fn um_repositorio_sem_commits_e_um_commit_solto_podem_ser_vistos() {
    let mut c = Cena::nova();
    git(c.raiz(), &["switch", "--quiet", "--detach"]);
    let visto = c.ver();
    assert_eq!((visto.branch, visto.commits.len()), (None, 1));

    let vazio = c.pasta.path().join("vazio");
    git(c.pasta.path(), &["init", "--quiet", "--initial-branch=principal", "vazio"]);
    configurar(&vazio);
    c.projeto.raiz = vazio;
    let novo = c.escrever("a.txt", "a\n");
    let visto = c.ver();
    assert_eq!((visto.branch.as_deref(), visto.commits.len(), visto.arquivos.len()), (Some("principal"), 0, 1));
    c.operar(O::Preparar(vec![novo.clone()]));
    c.operar(O::Retirar(vec![novo.clone()]));
    c.operar(O::Preparar(vec![novo]));
    c.operar(O::Commit { mensagem: "Começo".into(), preparo: false });
    assert_eq!(c.ver().commits.len(), 1);
}

const SSHD: &str = "/usr/bin/sshd";

impl Cena {
    /// Troca o remoto por um `sshd` de verdade, que fala por um pipe em vez de uma porta
    /// e só aceita uma chave. Devolve a chave.
    fn remoto_por_ssh(&self, senha: &str) -> PathBuf {
        let pasta = self.pasta.path();
        let gerar = |nome: &str, senha: &str| {
            let chave = pasta.join(nome);
            let saida = Command::new("ssh-keygen")
                .args(["-q", "-t", "ed25519", "-N", senha, "-f"])
                .arg(&chave)
                .output()
                .unwrap();
            assert!(saida.status.success());
            chave
        };
        let (servidor, chave) = (gerar("servidor", ""), gerar("minha chave", senha));
        fs::copy(chave.with_extension("pub"), pasta.join("autorizadas")).unwrap();
        let p = pasta.display();
        let sshd = format!(
            "HostKey {}\nAuthorizedKeysFile {p}/autorizadas\nStrictModes no\nUsePAM no\nPidFile none\n\
             PasswordAuthentication no\nKbdInteractiveAuthentication no\n",
            servidor.display()
        );
        fs::write(pasta.join("sshd.conf"), sshd).unwrap();
        let ssh = format!(
            "Host remoto\n  ProxyCommand {SSHD} -i -f {p}/sshd.conf\n  IdentityFile \"{}\"\n  IdentitiesOnly yes\n  \
             StrictHostKeyChecking no\n  UserKnownHostsFile /dev/null\n  LogLevel ERROR\n",
            chave.display()
        );
        fs::write(pasta.join("ssh.conf"), ssh).unwrap();
        git(self.raiz(), &["config", "core.sshCommand", &format!("ssh -F {p}/ssh.conf")]);
        git(self.raiz(), &["remote", "set-url", "origin", &format!("ssh://remoto{p}/remoto.git")]);
        chave
    }
}

#[test]
fn uma_chave_ssh_com_senha_e_pedida_pelo_nome_e_destrancada_uma_vez_so() {
    if !Path::new(SSHD).exists() {
        eprintln!("sem {SSHD}: teste pulado");
        return;
    }
    let c = Cena::nova();
    let chave = c.remoto_por_ssh("pizza çom espaço");
    c.escrever("main.py", "um\n");
    c.commit("Por enviar");

    assert_eq!(c.operar_de_fato(&O::Enviar), Err(ErroDoGit::ChaveTrancada(chave.clone())));
    assert_eq!(c.git.destrancar(&chave, &Senha::nova("errada".into())), Ok(false));
    assert_eq!(c.operar_de_fato(&O::Enviar), Err(ErroDoGit::ChaveTrancada(chave.clone())));
    assert_eq!(c.git.destrancar(&chave, &Senha::nova("pizza çom espaço".into())), Ok(true));
    c.operar(O::Enviar);
    c.operar(O::Buscar);
    assert_eq!(c.ver().adiante, 0);
}

#[test]
fn uma_chave_que_o_remoto_nao_aceita_e_so_um_erro() {
    if !Path::new(SSHD).exists() {
        eprintln!("sem {SSHD}: teste pulado");
        return;
    }
    let c = Cena::nova();
    c.remoto_por_ssh("com senha");
    fs::write(c.pasta.path().join("autorizadas"), "").unwrap();
    assert!(matches!(c.operar_de_fato(&O::Buscar), Err(ErroDoGit::Outro(erro)) if erro.contains("recusou o acesso")));
}
