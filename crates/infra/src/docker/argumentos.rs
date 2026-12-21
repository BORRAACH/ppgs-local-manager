//! Monta as linhas de comando do Docker. Só funções puras (a etiqueta da imagem
//! lê arquivos), para que os testes confiram o que será executado.

use std::fs;
use std::io;
use std::path::Path;

use ppgs_aplicacao::ErroDoMotor;
use ppgs_dominio::{Identificador, Projeto, Rede, RefInstancia, Sandbox};
use sha2::{Digest, Sha256};

pub const ROTULO: &str = "ppgs.gerenciador";
pub const ROTULO_SANDBOX: &str = "ppgs.sandbox";
pub const ROTULO_PROJETO: &str = "ppgs.projeto";
pub const ROTULO_INSTANCIA: &str = "ppgs.instancia";
pub const ROTULO_REDE: &str = "ppgs.rede";

/// A pasta pessoal do processo, dentro dos dados da instância.
pub const CASA: &str = ".casa";

type Args = Vec<String>;

fn args<const N: usize>(partes: [&str; N]) -> Args {
    partes.map(str::to_owned).to_vec()
}

#[derive(Clone, Copy)]
pub enum Dono<'a> {
    Sandbox(&'a Identificador),
    Instancia(&'a RefInstancia),
}

fn filtros(args: &mut Args, rotulos: &[(&str, &str)]) {
    for (nome, valor) in rotulos {
        args.extend(["--filter".into(), format!("label={nome}={valor}")]);
    }
}

pub fn ids_de_containers(dono: Dono<'_>) -> Args {
    let mut a = args(["ps", "--all", "--quiet", "--no-trunc"]);
    match dono {
        Dono::Sandbox(id) => filtros(&mut a, &[(ROTULO, "1"), (ROTULO_SANDBOX, id.como_str())]),
        Dono::Instancia(alvo) => filtros(
            &mut a,
            &[(ROTULO, "1"), (ROTULO_SANDBOX, alvo.sandbox.como_str()), (ROTULO_INSTANCIA, alvo.nome.como_str())],
        ),
    }
    a
}

pub fn ids_de_redes(id: &Identificador) -> Args {
    let mut a = args(["network", "ls", "--quiet", "--no-trunc"]);
    filtros(&mut a, &[(ROTULO, "1"), (ROTULO_SANDBOX, id.como_str())]);
    a
}

pub fn listar_containers() -> Args {
    let mut a = args(["ps", "--all", "--no-trunc", "--format", "json"]);
    filtros(&mut a, &[(ROTULO, "1")]);
    a
}

pub fn listar_redes() -> Args {
    let mut a = args(["network", "ls", "--no-trunc", "--format", "json"]);
    filtros(&mut a, &[(ROTULO, "1")]);
    a
}

pub fn eventos() -> Args {
    let mut a = args(["events", "--format", "json", "--filter", "type=container"]);
    filtros(&mut a, &[(ROTULO, "1")]);
    for evento in ["create", "start", "die", "destroy"] {
        a.extend(["--filter".into(), format!("event={evento}")]);
    }
    a
}

/// O endereço da máquina em uma rede nossa, que é o da ponte.
pub fn ponte(rede: &str) -> Args {
    args(["network", "inspect", "--format", "{{range .IPAM.Config}}{{println .Gateway}}{{end}}", rede])
}

/// O endereço de um container na rede do sandbox dele.
pub fn endereco(container: &str) -> Args {
    let formato = "{{range .NetworkSettings.Networks}}{{println .IPAddress}}{{end}}";
    args(["inspect", "--type", "container", "--format", formato, container])
}

pub fn logs(container: &str, desde: Option<&str>, seguir: bool) -> Args {
    let mut a = args(["logs", "--timestamps", "--tail", "5000"]);
    if seguir {
        a.push("--follow".into());
    }
    if let Some(desde) = desde {
        a.extend(["--since".into(), desde.into()]);
    }
    a.push(container.into());
    a
}

/// Sem projeto, é a rede de um ambiente: cada container diz o seu.
fn rotulos(a: &mut Args, sandbox: &Sandbox, projeto: Option<&Identificador>) {
    let rede = match sandbox.rede {
        Rede::Isolada => "isolada",
        Rede::ComInternet => "internet",
    };
    let projeto = projeto.map(|p| (ROTULO_PROJETO, p.como_str()));
    let fixos = [(ROTULO, "1"), (ROTULO_SANDBOX, sandbox.id.como_str()), (ROTULO_REDE, rede)];
    for (nome, valor) in fixos.into_iter().chain(projeto) {
        a.extend(["--label".into(), format!("{nome}={valor}")]);
    }
}

pub fn criar_rede(sandbox: &Sandbox) -> Args {
    let mut a = args(["network", "create", "--driver", "bridge"]);
    if sandbox.rede == Rede::Isolada {
        a.push("--internal".into());
    }
    rotulos(&mut a, sandbox, sandbox.projeto.as_ref());
    a.push(sandbox.id.to_string());
    a
}

/// A etiqueta carrega o resumo do que a imagem depende: mudou, a imagem é outra.
pub fn etiqueta_da_imagem(projeto: &Projeto) -> io::Result<String> {
    let mut resumo = Sha256::new();
    let dependencias = projeto.imagem.dependencias.iter().map(|d| projeto.raiz.join(d));
    for arquivo in std::iter::once(projeto.imagem.dockerfile.clone()).chain(dependencias) {
        let conteudo =
            fs::read(&arquivo).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", arquivo.display())))?;
        resumo.update((conteudo.len() as u64).to_le_bytes());
        resumo.update(conteudo);
    }
    let resumo: String = resumo.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect();
    Ok(format!("ppgs-gerenciador/{}:{resumo}", projeto.id))
}

fn texto(caminho: &Path) -> Result<&str, ErroDoMotor> {
    caminho.to_str().ok_or_else(|| ErroDoMotor::Falha(format!("caminho que não é UTF-8: {}", caminho.display())))
}

pub fn build(projeto: &Projeto, etiqueta: &str) -> Result<Args, ErroDoMotor> {
    let mut a = args(["build", "--tag", etiqueta, "--label"]);
    a.push(format!("{ROTULO}=1"));
    a.extend(["--file".into(), texto(&projeto.imagem.dockerfile)?.into(), texto(&projeto.raiz)?.into()]);
    Ok(a)
}

/// `--mount` separa os campos por vírgula; um caminho com vírgula viraria outro campo.
fn origem(caminho: &Path) -> Result<&str, ErroDoMotor> {
    let texto = texto(caminho)?;
    if texto.contains([',', '"']) {
        return Err(ErroDoMotor::Falha(format!("o Docker não monta caminhos com vírgula ou aspas: {texto}")));
    }
    Ok(texto)
}

pub struct Execucao<'a> {
    pub projeto: &'a Projeto,
    pub sandbox: &'a Sandbox,
    pub alvo: &'a RefInstancia,
    pub etiqueta: String,
    /// Os dados da instância na máquina.
    pub pasta: &'a Path,
    pub uid: u32,
    pub gid: u32,
}

impl Execucao<'_> {
    pub fn montar(&self) -> Result<Args, ErroDoMotor> {
        let Self { projeto, sandbox, alvo, .. } = self;
        let (execucao, limites) = (&projeto.execucao, projeto.limites);
        let mut a = args(["run", "--detach", "--init"]);
        let mut opcao = |nome: &str, valor: String| a.extend([nome.to_owned(), valor]);

        opcao("--name", format!("{}-{}", sandbox.id, alvo.nome));
        opcao("--hostname", alvo.nome.to_string());
        opcao("--network", sandbox.id.to_string());
        opcao("--label", format!("{ROTULO_INSTANCIA}={}", alvo.nome));
        opcao("--user", format!("{}:{}", self.uid, self.gid));
        opcao("--workdir", execucao.pasta_codigo.clone());

        opcao("--memory", format!("{}m", limites.memoria_mb));
        opcao("--memory-swap", format!("{}m", limites.memoria_mb));
        opcao("--cpus", limites.cpus.to_string());
        opcao("--pids-limit", "512".into());
        opcao("--cap-drop", "ALL".into());
        opcao("--security-opt", "no-new-privileges".into());
        opcao("--log-driver", "json-file".into());
        opcao("--log-opt", "max-size=10m".into());
        opcao("--log-opt", "max-file=2".into());

        opcao("--mount", format!("type=bind,src={},dst={},readonly", origem(&projeto.raiz)?, execucao.pasta_codigo));
        opcao("--mount", format!("type=bind,src={},dst={}", origem(self.pasta)?, execucao.pasta_dados));
        for oculto in &execucao.ocultar {
            let real = projeto.raiz.join(oculto);
            let destino = format!("{}/{}", execucao.pasta_codigo, origem(oculto)?);
            // O que não existe não há como (nem por que) esconder.
            if real.is_dir() {
                // Vazia e gravável: há programas que guardam o cache ao lado do código.
                opcao("--mount", format!("type=tmpfs,dst={destino},tmpfs-mode=1777"));
            } else if real.exists() {
                opcao("--mount", format!("type=bind,src=/dev/null,dst={destino},readonly"));
            }
        }

        opcao("--env", format!("HOME={}/{CASA}", execucao.pasta_dados));
        for (nome, valor) in &execucao.ambiente {
            opcao("--env", format!("{nome}={valor}"));
        }
        rotulos(&mut a, sandbox, Some(&projeto.id));
        a.push(self.etiqueta.clone());
        a.extend(execucao.comando.iter().cloned());
        Ok(a)
    }
}
