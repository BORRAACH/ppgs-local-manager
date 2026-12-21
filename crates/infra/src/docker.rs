//! O motor Docker, pela linha de comando (docs/adr/0002). Duas regras valem em
//! todo lugar: argumentos vão separados, nunca por um shell; e só se toca no que
//! tem o rótulo deste gerenciador.

mod argumentos;
mod processo;
mod respostas;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::net::Ipv4Addr;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::time::Duration;

use ppgs_aplicacao::{Acompanhamento, ErroDoMotor, Fluxo, LinhaBruta, MotorDeSandbox, Saida, SandboxObservado};
use ppgs_dominio::{Identificador, Instancia, Projeto, RefInstancia, Sandbox};

use argumentos::Dono;
use processo::Programa;

use crate::pastas;

pub struct Docker {
    programa: Programa,
    /// Uma pasta por sandbox, e dentro dela uma por instância.
    sandboxes: PathBuf,
}

fn falha(contexto: &str, erro: impl std::fmt::Display) -> ErroDoMotor {
    ErroDoMotor::Falha(format!("{contexto}: {erro}"))
}

impl Docker {
    pub fn novo(sandboxes: PathBuf) -> Self {
        Self::com_programa("docker".into(), Vec::new(), sandboxes)
    }

    /// Com outro executável no lugar do `docker`; os testes usam um roteiro.
    pub fn com_programa(executavel: PathBuf, iniciais: Vec<OsString>, sandboxes: PathBuf) -> Self {
        Self { programa: Programa { executavel, iniciais }, sandboxes }
    }

    fn pasta(&self, alvo: &RefInstancia) -> PathBuf {
        self.sandboxes.join(alvo.sandbox.como_str()).join(alvo.nome.como_str())
    }

    /// Os ids dos containers de um dono. Passar sempre por aqui garante que um
    /// container alheio com o mesmo nome nunca seja tocado.
    fn containers(&self, dono: Dono<'_>) -> Result<Vec<String>, ErroDoMotor> {
        let saida = self.programa.rodar(&argumentos::ids_de_containers(dono))?;
        Ok(saida.split_whitespace().map(str::to_owned).collect())
    }

    fn container(&self, alvo: &RefInstancia) -> Result<String, ErroDoMotor> {
        self.containers(Dono::Instancia(alvo))?
            .into_iter()
            .next()
            .ok_or_else(|| ErroDoMotor::Falha(format!("a instância {alvo} não existe mais no Docker")))
    }

    fn remover_containers(&self, dono: Dono<'_>) -> Result<(), ErroDoMotor> {
        let ids = self.containers(dono)?;
        if ids.is_empty() {
            return Ok(());
        }
        let mut args = vec!["rm".to_owned(), "--force".into(), "--volumes".into()];
        args.extend(ids);
        self.programa.rodar(&args).map(|_| ())
    }
}

impl MotorDeSandbox for Docker {
    fn verificar(&self) -> Result<String, ErroDoMotor> {
        let saida = self.programa.rodar(&["version".into(), "--format".into(), "{{.Server.Version}}".into()])?;
        Ok(format!("Docker {}", saida.trim()))
    }

    fn preparar_imagem(&self, projeto: &Projeto, progresso: &mut dyn FnMut(&str)) -> Result<(), ErroDoMotor> {
        let etiqueta = argumentos::etiqueta_da_imagem(projeto).map_err(|e| falha("imagem", e))?;
        let procura = ["image", "ls", "--quiet", &etiqueta].map(str::to_owned);
        if !self.programa.rodar(&procura)?.trim().is_empty() {
            return Ok(());
        }
        progresso("Construindo a imagem (a primeira vez demora alguns minutos)…");
        self.programa.construir(&argumentos::build(projeto, &etiqueta)?, progresso)
    }

    fn reservar(&self, projeto: &Projeto) -> Result<Identificador, ErroDoMotor> {
        fs::create_dir_all(&self.sandboxes).map_err(|e| falha("pasta de sandboxes", e))?;
        let usados: Vec<_> = self.listar()?.into_iter().map(|s| s.id).collect();
        for n in 1..1000 {
            let id =
                Identificador::novo(format!("{}-{n}", projeto.id)).map_err(|e| ErroDoMotor::Falha(e.to_string()))?;
            if usados.contains(&id) {
                continue;
            }
            // Criar a pasta é a reserva: só um processo consegue.
            match fs::create_dir(self.sandboxes.join(id.como_str())) {
                Ok(()) => return Ok(id),
                Err(erro) if erro.kind() == ErrorKind::AlreadyExists => {}
                Err(erro) => return Err(falha("pasta do sandbox", erro)),
            }
        }
        Err(ErroDoMotor::Falha(format!("há sandboxes demais de {}", projeto.id)))
    }

    fn criar_sandbox(&self, sandbox: &Sandbox) -> Result<(), ErroDoMotor> {
        self.programa.rodar(&argumentos::criar_rede(sandbox)).map(|_| ())
    }

    fn preparar_dados(&self, alvo: &RefInstancia, arquivos: &[(PathBuf, String)]) -> Result<(), ErroDoMotor> {
        pastas::semear(&self.pasta(alvo), arquivos).map_err(ErroDoMotor::Falha)
    }

    fn criar_instancia(
        &self,
        projeto: &Projeto,
        sandbox: &Sandbox,
        instancia: &Instancia,
        dono: &Identificador,
    ) -> Result<(), ErroDoMotor> {
        let alvo = sandbox.referencia(&instancia.nome);
        let pasta = self.pasta(&sandbox.referencia(dono));
        fs::create_dir_all(pasta.join(argumentos::CASA)).map_err(|e| falha("pasta de dados", e))?;
        let posse = fs::metadata(&pasta).map_err(|e| falha("pasta de dados", e))?;
        let etiqueta = argumentos::etiqueta_da_imagem(projeto).map_err(|e| falha("imagem", e))?;
        let args = argumentos::Execucao {
            projeto,
            sandbox,
            alvo: &alvo,
            etiqueta,
            pasta: &pasta,
            uid: posse.uid(),
            gid: posse.gid(),
        }
        .montar()?;
        self.programa.rodar(&args).map(|_| ()).inspect_err(|_| {
            // `docker run` pode falhar depois de criar o container.
            if let Err(erro) = self.remover_containers(Dono::Instancia(&alvo)) {
                log::warn!("sobra de {alvo} não removida: {erro}");
            }
        })
    }

    fn desfazer_instancia(&self, alvo: &RefInstancia) -> Result<(), ErroDoMotor> {
        self.remover_containers(Dono::Instancia(alvo))
    }

    fn endereco_da_maquina(&self, sandbox: &Identificador) -> Result<Ipv4Addr, ErroDoMotor> {
        let redes = self.programa.rodar(&argumentos::ids_de_redes(sandbox))?;
        let rede = redes.split_whitespace().next();
        let rede = rede.ok_or_else(|| ErroDoMotor::Falha(format!("a rede de {sandbox} não existe mais no Docker")))?;
        respostas::ipv4(&self.programa.rodar(&argumentos::ponte(rede))?)
            .ok_or_else(|| ErroDoMotor::Falha(format!("a rede de {sandbox} não tem endereço IPv4")))
    }

    fn endereco(&self, alvo: &RefInstancia) -> Result<Ipv4Addr, ErroDoMotor> {
        respostas::ipv4(&self.programa.rodar(&argumentos::endereco(&self.container(alvo)?))?)
            .ok_or_else(|| ErroDoMotor::Falha(format!("{alvo} não está rodando")))
    }

    fn iniciar(&self, alvo: &RefInstancia) -> Result<(), ErroDoMotor> {
        self.programa.rodar(&["start".into(), self.container(alvo)?]).map(|_| ())
    }

    fn parar(&self, alvo: &RefInstancia) -> Result<(), ErroDoMotor> {
        self.programa.rodar(&["stop".into(), "-t".into(), "10".into(), self.container(alvo)?]).map(|_| ())
    }

    fn executar(&self, alvo: &RefInstancia, comando: &[String], limite: Duration) -> Result<Saida, ErroDoMotor> {
        let mut args = vec!["exec".to_owned(), self.container(alvo)?];
        args.extend(comando.iter().cloned());
        self.programa.rodar_ate(&args, limite)
    }

    fn remover_sandbox(&self, id: &Identificador) -> Result<(), ErroDoMotor> {
        self.remover_containers(Dono::Sandbox(id))?;
        for rede in self.programa.rodar(&argumentos::ids_de_redes(id))?.split_whitespace() {
            self.programa.rodar(&["network".into(), "rm".into(), rede.to_owned()])?;
        }
        match fs::remove_dir_all(self.sandboxes.join(id.como_str())) {
            Err(erro) if erro.kind() != ErrorKind::NotFound => Err(falha("dados do sandbox", erro)),
            _ => Ok(()),
        }
    }

    fn listar(&self) -> Result<Vec<SandboxObservado>, ErroDoMotor> {
        let redes = self.programa.rodar(&argumentos::listar_redes())?;
        let containers = self.programa.rodar(&argumentos::listar_containers())?;
        let mut sandboxes: BTreeMap<Identificador, SandboxObservado> = BTreeMap::new();
        for rede in respostas::redes(&redes) {
            sandboxes.insert(rede.id.clone(), rede);
        }
        for (sandbox, instancia) in respostas::containers(&containers) {
            let id = sandbox.id.clone();
            sandboxes.entry(id).or_insert(sandbox).instancias.push(instancia);
        }
        Ok(sandboxes.into_values().collect())
    }

    fn acompanhar_logs(
        &self,
        alvo: &RefInstancia,
        desde: Option<&str>,
        seguir: bool,
        ao_receber: Box<dyn Fn(LinhaBruta) + Send + Sync>,
        ao_encerrar: Box<dyn FnOnce() + Send>,
    ) -> Result<Acompanhamento, ErroDoMotor> {
        let args = argumentos::logs(&self.container(alvo)?, desde, seguir);
        self.programa.acompanhar(
            &args,
            move |fluxo, linha| ao_receber(respostas::linha_de_log(fluxo, linha)),
            ao_encerrar,
        )
    }

    fn observar(
        &self,
        ao_mudar: Box<dyn Fn() + Send + Sync>,
        ao_encerrar: Box<dyn FnOnce() + Send>,
    ) -> Result<Acompanhamento, ErroDoMotor> {
        let ao_receber = move |fluxo, _: &str| {
            if fluxo == Fluxo::Saida {
                ao_mudar();
            }
        };
        self.programa.acompanhar(&argumentos::eventos(), ao_receber, ao_encerrar)
    }

    fn pasta_de_dados(&self, alvo: &RefInstancia) -> Option<PathBuf> {
        Some(self.pasta(alvo)).filter(|p| p.is_dir())
    }
}
