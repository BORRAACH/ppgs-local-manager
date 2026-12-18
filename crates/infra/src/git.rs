//! O Git pela linha de comando, como o Docker (docs/adr/0002 e 0004). Os argumentos
//! vão separados, os caminhos vão por stdin e entre NULs, e o Git nunca pede senha: sem
//! terminal, uma pergunta o travaria para sempre. A da chave SSH quem pede é o
//! gerenciador (veja `ssh.rs`).

mod respostas;

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io::{ErrorKind, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;

use ppgs_aplicacao::{ErroDoGit, Repositorios, Senha};
use ppgs_dominio::{AntesDoCommit, Mudanca, OperacaoGit, Projeto, Repositorio};

use crate::ssh::{self, Chaveiro};

/// Quantos commits o histórico mostra.
const HISTORICO: usize = 200;
/// Uma diferença maior que isto é cortada.
const MAIOR_DIFERENCA: usize = 400 * 1024;
/// Faz `*` e `:` num caminho valerem por si. Só onde há caminhos do usuário: alguns
/// comandos, como o `stash`, dependem por dentro do significado especial.
const CAMINHOS_LITERAIS: (&str, &str) = ("GIT_LITERAL_PATHSPECS", "1");
/// Variáveis que fariam o `git` olhar para outro repositório.
const DE_OUTRO_REPOSITORIO: [&str; 4] = ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"];

pub struct GitPelaLinhaDeComando {
    chaveiro: Chaveiro,
    perguntar_no_terminal: bool,
}

impl GitPelaLinhaDeComando {
    /// `pasta` guarda o soquete do agente SSH, se for preciso um.
    pub fn novo(pasta: PathBuf) -> Self {
        Self { chaveiro: Chaveiro::novo(pasta), perguntar_no_terminal: false }
    }

    /// Com um terminal, o próprio `ssh` pergunta a senha da chave nele.
    #[must_use]
    pub fn perguntando_no_terminal(self, sim: bool) -> Self {
        Self { perguntar_no_terminal: sim, ..self }
    }

    /// Os arquivos do repositório e os novos que o Git não ignora, em ordem. `None` se a
    /// raiz do projeto não for a de um repositório.
    pub(crate) fn arquivos(&self, projeto: &Projeto) -> Option<Resultado<BTreeSet<PathBuf>>> {
        let git = self.em(projeto);
        git.conferir().ok()?;
        let args = ["ls-files", "--cached", "--others", "--exclude-standard", "-z"];
        Some(git.saida(&args, b"").map(|saida| {
            let nomes = saida.split(|b| *b == 0).filter(|nome| !nome.is_empty());
            nomes.map(|nome| OsStr::from_bytes(nome).into()).collect()
        }))
    }

    fn em<'a>(&'a self, projeto: &'a Projeto) -> Git<'a> {
        Git { raiz: &projeto.raiz, contexto: self }
    }
}

/// Um `git` pronto para rodar numa pasta.
struct Git<'a> {
    raiz: &'a Path,
    contexto: &'a GitPelaLinhaDeComando,
}

type Resultado<T = (), E = String> = Result<T, E>;

impl Git<'_> {
    fn comando(&self) -> Command {
        let mut comando = Command::new("git");
        comando
            .arg("-C")
            .arg(self.raiz)
            .args(["-c", "color.ui=false", "-c", "core.quotepath=false", "-c", "advice.detachedHead=false"])
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_EDITOR", "true")
            .stdin(Stdio::null());
        for variavel in DE_OUTRO_REPOSITORIO {
            comando.env_remove(variavel);
        }
        comando
    }

    fn executar(mut comando: Command, entrada: &[u8]) -> Resultado<Output> {
        comando.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut filho = comando.spawn().map_err(|erro| match erro.kind() {
            ErrorKind::NotFound => "O Git não está instalado. No Arch: sudo pacman -S git".to_owned(),
            _ => format!("não foi possível executar o Git: {erro}"),
        })?;
        let stdin = filho.stdin.take();
        thread::scope(|escopo| {
            // Em outra thread: com muita entrada e muita saída, um esperaria pelo outro.
            escopo.spawn(move || stdin.map(|mut s| s.write_all(entrada)));
            filho.wait_with_output().map_err(|erro| erro.to_string())
        })
    }

    fn saida(&self, args: &[&str], entrada: &[u8]) -> Resultado<Vec<u8>> {
        let mut comando = self.comando();
        comando.args(args);
        let saida = Self::executar(comando, entrada)?;
        if saida.status.success() { Ok(saida.stdout) } else { Err(explicar(&saida)) }
    }

    fn rodar(&self, args: &[&str]) -> Resultado {
        self.saida(args, b"").map(|_| ())
    }

    fn texto(&self, args: &[&str]) -> Resultado<String> {
        Ok(String::from_utf8_lossy(&self.saida(args, b"")?).trim_end().to_owned())
    }

    /// Se o comando termina com 0; serve às perguntas de sim ou não.
    fn responde_sim(&self, args: &[&str]) -> bool {
        self.saida(args, b"").is_ok()
    }

    fn com_caminhos(&self, args: &[&str], caminhos: &[PathBuf]) -> Resultado {
        if caminhos.is_empty() {
            return Ok(());
        }
        let mut entrada = Vec::new();
        for caminho in caminhos {
            entrada.extend_from_slice(caminho.as_os_str().as_bytes());
            entrada.push(0);
        }
        let mut args = args.to_vec();
        args.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
        let mut comando = self.comando();
        comando.env(CAMINHOS_LITERAIS.0, CAMINHOS_LITERAIS.1).args(args);
        let saida = Self::executar(comando, &entrada)?;
        if saida.status.success() { Ok(()) } else { Err(explicar(&saida)) }
    }

    /// Um comando que fala com o remoto. Quando ele recusa o acesso por causa de uma
    /// chave com senha, o erro diz qual é.
    fn remoto(&self, args: &[&str]) -> Resultado<(), ErroDoGit> {
        let saida = self.falar_com_o_remoto(args, "")?;
        if saida.status.success() {
            return Ok(());
        }
        if self.contexto.perguntar_no_terminal || !recusou_a_chave(&saida) {
            return Err(explicar(&saida).into());
        }
        // O ssh só conta que chave o servidor aceitou quando conta tudo. Repetir não faz
        // mal: nada chegou a começar.
        let detalhada = self.falar_com_o_remoto(args, "-v")?;
        if detalhada.status.success() {
            return Ok(());
        }
        let trancada = ssh::aceitas(&String::from_utf8_lossy(&detalhada.stderr)).find(|chave| ssh::tem_senha(chave));
        Err(trancada.map_or_else(|| explicar(&saida).into(), ErroDoGit::ChaveTrancada))
    }

    /// O ssh desiste de uma conexão que parou e, sem um terminal, falha em vez de
    /// perguntar.
    fn falar_com_o_remoto(&self, args: &[&str], mais: &str) -> Resultado<Output> {
        let configurado = self.texto(&["config", "core.sshCommand"]).ok().filter(|c| !c.is_empty());
        let ssh = std::env::var("GIT_SSH_COMMAND").ok().or(configurado).unwrap_or_else(|| "ssh".into());
        let calado = if self.contexto.perguntar_no_terminal { "" } else { "-o BatchMode=yes" };
        let opcoes = "-o ConnectTimeout=10 -o ServerAliveInterval=10 -o ServerAliveCountMax=3";
        let mut comando = self.comando();
        comando.env("GIT_SSH_COMMAND", format!("{ssh} {calado} {opcoes} {mais}")).args(args);
        if let Some(soquete) = self.contexto.chaveiro.soquete() {
            comando.env("SSH_AUTH_SOCK", soquete);
        }
        Self::executar(comando, b"")
    }

    /// Recusa uma pasta que só está dentro de um repositório: mexeríamos no de fora.
    fn conferir(&self) -> Resultado {
        let topo = self.texto(&["rev-parse", "--show-toplevel"]).map_err(|erro| {
            if erro.contains("pacman") { erro } else { "Esta pasta não é um repositório Git".to_owned() }
        })?;
        let raiz = self.raiz.canonicalize().map_err(|e| e.to_string())?;
        if Path::new(&topo) == raiz { Ok(()) } else { Err(format!("O repositório Git é outro: {topo}")) }
    }

    fn mesclando(&self) -> bool {
        self.responde_sim(&["rev-parse", "--quiet", "--verify", "MERGE_HEAD"])
    }

    fn situacao(&self) -> Resultado<Repositorio> {
        let args = ["--no-optional-locks", "status", "--porcelain=v2", "--branch", "--untracked-files=all", "-z"];
        Ok(respostas::situacao(&self.saida(&args, b"")?))
    }

    fn ver(&self) -> Resultado<Repositorio> {
        self.conferir()?;
        let mut repositorio = self.situacao()?;
        repositorio.mesclando = self.mesclando();
        repositorio.tem_remoto = !self.texto(&["remote"])?.is_empty();
        let guardados = self.saida(&["stash", "list", "-z", "--format=%H%x1f%ct%x1f%gs"], b"")?;
        repositorio.guardados = respostas::guardados(&guardados);

        let refs = ["refs/heads", "refs/remotes"];
        let formato = "--format=%(refname)%00%(HEAD)%00%(upstream:short)%00%(subject)";
        let branches = self.saida(&[&["for-each-ref", formato], &refs[..]].concat(), b"")?;
        // Um repositório recém-criado ainda não tem HEAD.
        if !self.responde_sim(&["rev-parse", "--quiet", "--verify", "HEAD"]) {
            return Ok(repositorio);
        }
        let mescladas = self.texto(&[&["for-each-ref", "--merged=HEAD", "--format=%(refname)"], &refs[..]].concat())?;
        repositorio.branches = respostas::branches(&branches, &mescladas);

        let limite = format!("--max-count={HISTORICO}");
        let commits = self.saida(&["log", "-z", &limite, "--format=%H%x1f%an%x1f%ct%x1f%s", "HEAD"], b"")?;
        let por_enviar = self.texto(&["rev-list", &limite, "HEAD", "--not", "--remotes"])?;
        repositorio.commits = respostas::commits(&commits, &por_enviar);
        Ok(repositorio)
    }

    fn diferenca(&self, caminho: &Path, da_fila: bool) -> Resultado<String> {
        self.conferir()?;
        let rodar = |args: &[&str], alvo: &[&Path]| {
            let mut comando = self.comando();
            comando.env(CAMINHOS_LITERAIS.0, CAMINHOS_LITERAIS.1);
            comando.args(["--no-optional-locks", "diff", "--no-ext-diff"]).args(args).arg("--").args(alvo);
            Self::executar(comando, b"")
        };
        let mut saida = rodar(if da_fila { &["--cached"] } else { &[] }, &[caminho])?;
        if !da_fila && saida.status.success() && saida.stdout.is_empty() {
            // Um arquivo novo não aparece no `diff`: compara com nada. Aí o código 1 só
            // quer dizer que há diferença.
            saida = rodar(&["--no-index"], &[Path::new("/dev/null"), caminho])?;
            if saida.status.code() != Some(1) {
                return Ok(String::new());
            }
        } else if !saida.status.success() {
            return Err(explicar(&saida));
        }
        let cortada = saida.stdout.len() > MAIOR_DIFERENCA;
        saida.stdout.truncate(MAIOR_DIFERENCA);
        let mut texto = String::from_utf8_lossy(&saida.stdout).into_owned();
        if cortada {
            texto.push_str("\n… (diferença cortada: grande demais para mostrar)\n");
        }
        Ok(texto)
    }

    /// Um nome que o Git aceita e que nunca seria lido como opção.
    fn nome_de_branch(&self, nome: &str) -> Resultado {
        let valido = !nome.starts_with('-') && self.responde_sim(&["check-ref-format", &format!("refs/heads/{nome}")]);
        if valido { Ok(()) } else { Err(format!("{nome:?} não serve como nome de branch")) }
    }

    fn retirar(&self, caminhos: &[PathBuf]) -> Resultado {
        let situacao = self.situacao()?;
        let mut todos = caminhos.to_vec();
        // Um arquivo renomeado são dois na fila: o nome novo e a remoção do antigo.
        todos.extend(caminhos.iter().filter_map(|c| situacao.arquivo(c)?.de.clone()));
        self.com_caminhos(&["reset", "--quiet"], &todos)
    }

    fn descartar(&self, caminhos: &[PathBuf]) -> Resultado {
        let situacao = self.situacao()?;
        let (mut novos, mut mudados) = (Vec::new(), Vec::new());
        for caminho in caminhos {
            match situacao.arquivo(caminho) {
                Some(a) if a.conflito => {
                    return Err(format!("{} está em conflito: resolva ou cancele o merge", caminho.display()));
                }
                Some(a) if a.fila.is_none() && a.fora == Some(Mudanca::Novo) => novos.push(caminho.clone()),
                Some(a) if a.fora.is_some() => mudados.push(caminho.clone()),
                _ => return Err(format!("{} não tem alterações fora da fila", caminho.display())),
            }
        }
        self.com_caminhos(&["restore", "--worktree"], &mudados)?;
        for novo in novos {
            let caminho = self.raiz.join(&novo);
            std::fs::remove_file(&caminho).map_err(|erro| format!("{}: {erro}", novo.display()))?;
        }
        Ok(())
    }

    fn preparo(&self, antes: &AntesDoCommit, progresso: &mut dyn FnMut(&str)) -> Resultado {
        let (programa, args) = antes.comando.split_first().ok_or("antes_do_commit.comando está vazio")?;
        progresso(&format!("Rodando {}…", antes.comando.join(" ")));
        let mut comando = Command::new(programa);
        comando.args(args).current_dir(self.raiz).stdin(Stdio::null());
        let saida = comando.output().map_err(|erro| match erro.kind() {
            ErrorKind::NotFound => {
                format!("{programa} não foi encontrado; desmarque a caixa para fazer o commit sem ele")
            }
            _ => format!("{programa}: {erro}"),
        })?;
        if !saida.status.success() {
            let erro = String::from_utf8_lossy(if saida.stderr.is_empty() { &saida.stdout } else { &saida.stderr });
            return Err(format!("O commit não foi feito, porque {programa} falhou: {}", erro.trim()));
        }
        let existem: Vec<_> = antes.incluir.iter().filter(|c| self.raiz.join(c).exists()).cloned().collect();
        self.com_caminhos(&["add", "--all"], &existem)
    }

    fn apagar_branch(&self, nome: &str, forcar: bool) -> Resultado {
        self.nome_de_branch(nome)?;
        let referencia = format!("refs/heads/{nome}");
        // O `-d` do Git compara com o upstream, e não com a branch atual; aqui a pergunta
        // é se algum commit se perderia.
        if !forcar && !self.responde_sim(&["merge-base", "--is-ancestor", &referencia, "HEAD"]) {
            return Err(format!("{nome} tem commits que não estão na branch atual e se perderiam"));
        }
        self.rodar(&["branch", "-D", "--", nome])
    }

    fn mesclar(&self, nome: &str) -> Resultado {
        self.nome_de_branch(nome)?;
        self.rodar(&["merge", "--no-edit", nome]).map_err(|erro| {
            if !self.mesclando() {
                return erro;
            }
            let conflitos: Vec<_> = self
                .situacao()
                .map(|s| s.conflitos().map(|a| a.caminho.display().to_string()).collect())
                .unwrap_or_default();
            format!("Há conflitos em {}. Resolva e faça o commit, ou cancele o merge", conflitos.join(", "))
        })
    }

    fn enviar(&self) -> Resultado<(), ErroDoGit> {
        if self.situacao()?.upstream.is_some() {
            return self.remoto(&["push"]);
        }
        let remotos = self.texto(&["remote"])?;
        let remoto = remotos.lines().find(|r| *r == "origin").or_else(|| remotos.lines().next());
        let remoto = remoto.ok_or_else(|| "O repositório não tem um remoto".to_owned())?;
        self.remoto(&["push", "--set-upstream", remoto, "HEAD"])
    }

    /// Onde está agora o guardado com este hash: a posição muda a cada um que entra ou sai.
    fn guardado(&self, hash: &str) -> Resultado<String> {
        let lista = self.texto(&["stash", "list", "--format=%H"])?;
        let posicao = lista.lines().position(|h| h == hash).ok_or("Essas alterações guardadas não existem mais")?;
        Ok(format!("stash@{{{posicao}}}"))
    }

    fn aplicar_guardado(&self, hash: &str) -> Resultado {
        let guardado = self.guardado(hash)?;
        // Com `--index` a fila volta como estava; se não der, volta tudo fora da fila.
        if self.rodar(&["stash", "pop", "--index", &guardado]).is_ok() {
            return Ok(());
        }
        if self.situacao()?.conflitos().next().is_some() {
            return Err("Há conflitos: resolva-os. As alterações continuam guardadas".into());
        }
        self.rodar(&["stash", "pop", &guardado]).map_err(|erro| {
            let em_conflito = self.situacao().is_ok_and(|s| s.conflitos().next().is_some());
            if em_conflito { "Há conflitos: resolva-os. As alterações continuam guardadas".into() } else { erro }
        })
    }

    fn desfazer_commit(&self) -> Resultado {
        if !self.texto(&["for-each-ref", "--contains=HEAD", "--format=%(refname)", "refs/remotes"])?.is_empty() {
            return Err("O último commit já foi enviado".into());
        }
        self.rodar(&["reset", "--soft", "HEAD~1"])
    }
}

impl Repositorios for GitPelaLinhaDeComando {
    fn ver(&self, projeto: &Projeto) -> Resultado<Repositorio> {
        self.em(projeto).ver()
    }

    fn diferenca(&self, projeto: &Projeto, caminho: &Path, da_fila: bool) -> Resultado<String> {
        self.em(projeto).diferenca(caminho, da_fila)
    }

    fn destrancar(&self, chave: &Path, senha: &Senha) -> Resultado<bool> {
        self.chaveiro.destrancar(chave, senha)
    }

    fn operar(
        &self,
        projeto: &Projeto,
        operacao: &OperacaoGit,
        progresso: &mut dyn FnMut(&str),
    ) -> Resultado<(), ErroDoGit> {
        use OperacaoGit as O;
        let git = self.em(projeto);
        git.conferir()?;
        let feito = match operacao {
            O::Buscar => return git.remoto(&["fetch", "--all", "--prune", "--quiet"]),
            O::Puxar => return git.remoto(&["pull", "--ff-only", "--quiet"]),
            O::Enviar => return git.enviar(),
            O::Preparar(caminhos) => git.com_caminhos(&["add", "--all"], caminhos),
            O::Retirar(caminhos) => git.retirar(caminhos),
            O::Descartar(caminhos) => git.descartar(caminhos),
            O::Commit { mensagem, preparo } => {
                if let Some(antes) = projeto.antes_do_commit.as_ref().filter(|_| *preparo) {
                    git.preparo(antes, progresso)?;
                }
                progresso("Gravando o commit…");
                git.saida(&["commit", "--quiet", "--file=-"], mensagem.trim().as_bytes()).map(|_| ())
            }
            O::CriarBranch(nome) => {
                let nome = nome.trim();
                git.nome_de_branch(nome)?;
                git.rodar(&["switch", "--quiet", "--create", nome])
            }
            O::TrocarBranch { nome, remota } => {
                git.nome_de_branch(nome)?;
                git.rodar(&["switch", "--quiet", if *remota { "--track" } else { "--no-guess" }, nome])
            }
            O::ApagarBranch { nome, forcar } => git.apagar_branch(nome, *forcar),
            O::Mesclar(nome) => git.mesclar(nome),
            O::CancelarMerge => git.rodar(&["merge", "--abort"]),
            O::Guardar { mensagem } => {
                let mut args = vec!["stash", "push", "--quiet", "--include-untracked"];
                if !mensagem.trim().is_empty() {
                    args.extend(["--message", mensagem.trim()]);
                }
                git.rodar(&args)
            }
            O::AplicarGuardado { hash } => git.aplicar_guardado(hash),
            O::ApagarGuardado(hash) => git.rodar(&["stash", "drop", "--quiet", &git.guardado(hash)?]),
            O::DesfazerCommit => git.desfazer_commit(),
        };
        feito.map_err(ErroDoGit::from)
    }
}

/// Se o servidor não aceitou nenhuma chave, ou aceitou uma que ninguém destrancou.
fn recusou_a_chave(saida: &Output) -> bool {
    String::from_utf8_lossy(&saida.stderr).contains("Permission denied (publickey")
}

/// O erro do Git, com o que fazer nos casos mais comuns.
fn explicar(saida: &Output) -> String {
    let erro = String::from_utf8_lossy(if saida.stderr.is_empty() { &saida.stdout } else { &saida.stderr });
    let erro = erro.trim();
    let minusculo = erro.to_lowercase();
    let contem = |partes: &[&str]| partes.iter().any(|p| minusculo.contains(p));
    if contem(&["permission denied (publickey", "could not read username", "authentication failed"]) {
        format!("O remoto recusou o acesso. Confira se a sua chave SSH está cadastrada nele.\n{erro}")
    } else if contem(&["could not resolve host", "connection timed out", "network is unreachable"]) {
        format!("Não foi possível alcançar o remoto. Confira a conexão.\n{erro}")
    } else if contem(&["user.email", "please tell me who you are"]) {
        "O Git não sabe quem você é. Rode: git config --global user.name e user.email".into()
    } else if contem(&["index.lock"]) {
        format!("Outro Git está usando o repositório. Se não houver nenhum, apague o arquivo citado.\n{erro}")
    } else if contem(&["[rejected]", "non-fast-forward", "not possible to fast-forward"]) {
        "O remoto e a sua branch seguiram caminhos diferentes: busque e mescle a branch remota antes".into()
    } else if erro.is_empty() {
        "o Git falhou sem dizer por quê".into()
    } else {
        erro.to_owned()
    }
}
