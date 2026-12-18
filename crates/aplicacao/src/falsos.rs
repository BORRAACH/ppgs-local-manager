//! Um processo, uma área de trabalho, arquivos e um repositório de mentira, para os testes e
//! para o modo de demonstração. Os sandboxes têm o próprio: [`crate::motor_falso`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

use ppgs_dominio::{
    AreaDeTrabalho, ArquivoAlterado, Branch, Commit, Conteudo, Guardado, Identificador, Mudanca, OperacaoGit, Projeto,
    Repositorio,
};
#[cfg(test)]
use ppgs_dominio::{Execucao, ExecucaoLocal, Imagem, Limites, Observacao};

use crate::logs::Fluxo;
use crate::portas::{
    Acompanhamento, ArquivosDoProjeto, ErroDeArquivo, ErroDoGit, Janela, Janelas, LinhaBruta, Preferencias,
    ProcessoVisto, ProcessosLocais, RegistroLocal, RepositorioDePreferencias, Repositorios, Senha, Varredura,
};

fn trancar<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn area(numero: u32) -> AreaDeTrabalho {
    AreaDeTrabalho { seletor: numero.to_string(), nome: numero.to_string(), monitor: "eDP-1".into() }
}

type Ouvinte = (u64, Arc<dyn Fn(LinhaBruta) + Send + Sync>);

#[derive(Default)]
struct Mesa {
    registro: RegistroLocal,
    ultimo_pid: u32,
    arquivos: Varredura,
    linhas: Vec<LinhaBruta>,
    ouvintes: Vec<Ouvinte>,
    proximo_ouvinte: u64,
    /// Onde está a janela do processo que roda.
    janela: Option<AreaDeTrabalho>,
    /// Onde uma janela nova aparece.
    area_do_usuario: Option<AreaDeTrabalho>,
    inicios: usize,
    falha: Option<String>,
}

/// Um computador de mentira: roda um processo por vez e tem uma janela.
#[derive(Clone, Default)]
pub struct MaquinaFalsa(Arc<Mutex<Mesa>>);

impl MaquinaFalsa {
    pub fn nova() -> Self {
        let maquina = Self::default();
        trancar(&maquina.0).area_do_usuario = Some(area(1));
        maquina
    }

    /// O usuário muda a janela do programa para outra área.
    pub fn mover_janela(&self, para: AreaDeTrabalho) {
        trancar(&self.0).janela = Some(para);
    }

    pub fn janela(&self) -> Option<AreaDeTrabalho> {
        trancar(&self.0).janela.clone()
    }

    /// O processo termina sozinho: o usuário fechou a janela (0) ou ele caiu.
    pub fn encerrar(&self, codigo: i32) {
        let mut mesa = trancar(&self.0);
        mesa.registro.processo = ProcessoVisto::Encerrado { codigo: Some(codigo) };
        mesa.janela = None;
    }

    /// Altera um arquivo observado.
    pub fn editar(&self, caminho: &str) {
        let mut mesa = trancar(&self.0);
        let marca = (SystemTime::now(), mesa.arquivos.get(Path::new(caminho)).map_or(1, |(_, t)| t + 1));
        mesa.arquivos.insert(caminho.into(), marca);
    }

    /// Faz o próximo início falhar.
    pub fn falhar(&self, motivo: &str) {
        trancar(&self.0).falha = Some(motivo.to_owned());
    }

    /// Quantas vezes o programa foi iniciado.
    pub fn inicios(&self) -> usize {
        trancar(&self.0).inicios
    }

    pub fn escrever(&self, texto: &str) {
        let linha = LinhaBruta { quando: None, fluxo: Fluxo::Saida, texto: texto.to_owned() };
        let ouvintes: Vec<_> = {
            let mut mesa = trancar(&self.0);
            mesa.linhas.push(linha.clone());
            mesa.ouvintes.iter().map(|(_, o)| Arc::clone(o)).collect()
        };
        for ouvinte in ouvintes {
            ouvinte(linha.clone());
        }
    }
}

impl ProcessosLocais for MaquinaFalsa {
    fn iniciar(&self, _: &Projeto, continuacao: Option<&str>) -> Result<u32, String> {
        let pid = {
            let mut mesa = trancar(&self.0);
            if let Some(motivo) = mesa.falha.take() {
                return Err(motivo);
            }
            mesa.ultimo_pid += 1;
            mesa.inicios += 1;
            mesa.registro.processo = ProcessoVisto::Rodando { pid: mesa.ultimo_pid };
            let agora = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
            mesa.registro.iniciado_em = Some(agora.as_secs());
            mesa.janela = mesa.area_do_usuario.clone();
            if continuacao.is_none() {
                mesa.linhas.clear();
            }
            mesa.ultimo_pid
        };
        self.escrever(&continuacao.map_or_else(|| "[simulação] programa no ar".into(), |m| format!("── {m} ──")));
        Ok(pid)
    }

    fn parar(&self, _: &Projeto) -> Result<(), String> {
        let mut mesa = trancar(&self.0);
        if matches!(mesa.registro.processo, ProcessoVisto::Rodando { .. }) {
            mesa.registro.processo = ProcessoVisto::Parado;
            mesa.janela = None;
        }
        Ok(())
    }

    fn ver(&self, _: &Projeto) -> RegistroLocal {
        trancar(&self.0).registro.clone()
    }

    fn lembrar_area(&self, _: &Projeto, area: &AreaDeTrabalho) -> Result<(), String> {
        trancar(&self.0).registro.area = Some(area.clone());
        Ok(())
    }

    fn varrer(&self, _: &Projeto) -> Varredura {
        trancar(&self.0).arquivos.clone()
    }

    fn acompanhar_log(
        &self,
        _: &Identificador,
        seguir: bool,
        ao_receber: Box<dyn Fn(LinhaBruta) + Send + Sync>,
    ) -> Result<Acompanhamento, String> {
        let ouvinte: Arc<dyn Fn(LinhaBruta) + Send + Sync> = ao_receber.into();
        let (antigas, chave) = {
            let mut mesa = trancar(&self.0);
            mesa.proximo_ouvinte += 1;
            let chave = mesa.proximo_ouvinte;
            if seguir {
                mesa.ouvintes.push((chave, Arc::clone(&ouvinte)));
            }
            (mesa.linhas.clone(), chave)
        };
        antigas.into_iter().for_each(|linha| ouvinte(linha));
        let mesa = Arc::clone(&self.0);
        Ok(Acompanhamento::novo(move || trancar(&mesa).ouvintes.retain(|(c, _)| *c != chave)))
    }
}

impl Janelas for MaquinaFalsa {
    fn disponivel(&self) -> bool {
        trancar(&self.0).area_do_usuario.is_some()
    }

    fn do_processo(&self, pid: u32) -> Result<Vec<Janela>, String> {
        let mesa = trancar(&self.0);
        let janela = mesa.janela.clone().filter(|_| mesa.registro.processo == ProcessoVisto::Rodando { pid });
        Ok(janela.into_iter().map(|area| Janela { id: pid.to_string(), area, tamanho: 1 }).collect())
    }

    fn levar(&self, _: &Janela, area: &AreaDeTrabalho) -> Result<(), String> {
        trancar(&self.0).janela = Some(area.clone());
        Ok(())
    }
}

/// Preferências que não vão para o disco: a demonstração não mexe nas de verdade.
#[derive(Clone, Default)]
pub struct PreferenciasNaMemoria(Arc<Mutex<Preferencias>>);

impl PreferenciasNaMemoria {
    pub fn com(preferencias: Preferencias) -> Self {
        Self(Arc::new(Mutex::new(preferencias)))
    }
}

impl RepositorioDePreferencias for PreferenciasNaMemoria {
    fn ler(&self) -> Preferencias {
        trancar(&self.0).clone()
    }

    fn gravar(&self, preferencias: &Preferencias) -> Result<(), String> {
        *trancar(&self.0) = preferencias.clone();
        Ok(())
    }
}

/// Um repositório em memória, que obedece às operações mais comuns.
#[derive(Clone, Default)]
pub struct GitFalso {
    repositorio: Arc<Mutex<Repositorio>>,
    /// A senha que falta para falar com o remoto.
    senha: Arc<Mutex<Option<String>>>,
    pausa: Duration,
}

fn arquivo(caminho: &str, fila: Option<Mudanca>, fora: Option<Mudanca>) -> ArquivoAlterado {
    ArquivoAlterado { caminho: caminho.into(), de: None, fila, fora, conflito: false }
}

fn commit(numero: u32, quando: i64, assunto: &str, enviado: bool) -> Commit {
    Commit {
        hash: format!("{numero:07x}{}", "0".repeat(33)),
        autor: "Você".into(),
        quando,
        assunto: assunto.into(),
        enviado,
    }
}

impl GitFalso {
    pub fn novo() -> Self {
        let branch = |nome: &str, remota, atual, mesclada, assunto: &str| Branch {
            nome: nome.into(),
            remota,
            atual,
            upstream: (nome == "master").then(|| "origin/master".into()),
            mesclada,
            assunto: assunto.into(),
        };
        let repositorio = Repositorio {
            branch: Some("master".into()),
            upstream: Some("origin/master".into()),
            adiante: 1,
            atras: 0,
            mesclando: false,
            tem_remoto: true,
            arquivos: vec![
                arquivo("controllers/salaoController.py", Some(Mudanca::Modificado), None),
                arquivo("qml/pages/salao/Salao.qml", None, Some(Mudanca::Modificado)),
                arquivo("services/novoServico.py", None, Some(Mudanca::Novo)),
            ],
            branches: vec![
                branch("master", false, true, true, "Navega os cartões pelo teclado"),
                branch("mesas-no-mapa", false, false, false, "Desenha as mesas no mapa"),
                branch("origin/normaliza-eol", true, false, true, "Normaliza fins de linha"),
            ],
            commits: vec![
                commit(0x861_f90b, 1_765_900_000, "Navega os cartões da tela inicial pelo teclado", false),
                commit(0xab7_8f07, 1_765_800_000, "Atualiza o grafo de conhecimento", true),
                commit(0xecb_230d, 1_765_700_000, "Adiciona o uv.lock", true),
            ],
            guardados: vec![Guardado {
                hash: "f".repeat(40),
                quando: 1_765_850_000,
                texto: "Teste de cores do cardápio".into(),
            }],
        };
        Self { repositorio: Arc::new(Mutex::new(repositorio)), ..Self::default() }
    }

    pub fn demonstracao() -> Self {
        Self { pausa: Duration::from_millis(500), ..Self::novo() }
    }

    /// A chave SSH passa a ter esta senha, e o remoto a recusar acesso até ela ser dita.
    pub fn trancar_chave(&self, senha: &str) {
        *trancar(&self.senha) = Some(senha.into());
    }

    pub fn agora(&self) -> Repositorio {
        trancar(&self.repositorio).clone()
    }
}

impl Repositorios for GitFalso {
    fn ver(&self, _: &Projeto) -> Result<Repositorio, String> {
        Ok(self.agora())
    }

    fn destrancar(&self, _: &Path, senha: &Senha) -> Result<bool, String> {
        let certa = trancar(&self.senha).as_deref() == Some(senha.revelar());
        if certa {
            *trancar(&self.senha) = None;
        }
        Ok(certa)
    }

    fn diferenca(&self, _: &Projeto, caminho: &Path, _: bool) -> Result<String, String> {
        let nome = caminho.display();
        Ok(format!(
            "--- a/{nome}\n+++ b/{nome}\n@@ -1,3 +1,3 @@\n contexto\n-linha de antes\n+linha de agora\n contexto\n"
        ))
    }

    fn operar(&self, _: &Projeto, operacao: &OperacaoGit, _: &mut dyn FnMut(&str)) -> Result<(), ErroDoGit> {
        use OperacaoGit as O;
        thread::sleep(self.pausa);
        if matches!(operacao, O::Buscar | O::Puxar | O::Enviar) && trancar(&self.senha).is_some() {
            return Err(ErroDoGit::ChaveTrancada("/home/voce/.ssh/id_ed25519".into()));
        }
        let mut r = trancar(&self.repositorio);
        let em = |quais: &[PathBuf], a: &ArquivoAlterado| quais.contains(&a.caminho);
        match operacao {
            O::Preparar(quais) => r.arquivos.iter_mut().filter(|a| em(quais, a)).for_each(|a| {
                a.fila = a.fora.take().or(a.fila);
                a.conflito = false;
            }),
            O::Retirar(quais) => {
                r.arquivos.iter_mut().filter(|a| em(quais, a)).for_each(|a| a.fora = a.fila.take().or(a.fora));
            }
            O::Descartar(quais) => r.arquivos.retain(|a| !em(quais, a) || a.fila.is_some()),
            O::Commit { mensagem, .. } => {
                r.arquivos.retain(|a| a.fora.is_some());
                r.arquivos.iter_mut().for_each(|a| a.fila = None);
                let numero = 0x1000 + u32::try_from(r.commits.len()).unwrap_or_default();
                r.commits.insert(0, commit(numero, 1_765_950_000, mensagem, false));
                r.adiante += 1;
                r.mesclando = false;
            }
            O::CriarBranch(nome) | O::TrocarBranch { nome, .. } => {
                let nome = nome.strip_prefix("origin/").unwrap_or(nome).to_owned();
                r.branches.iter_mut().for_each(|b| b.atual = b.nome == nome);
                if !r.branches.iter().any(|b| b.atual) {
                    let nova = Branch {
                        nome: nome.clone(),
                        remota: false,
                        atual: true,
                        upstream: None,
                        mesclada: true,
                        assunto: String::new(),
                    };
                    r.branches.insert(0, nova);
                }
                r.upstream = r.branches.iter().find(|b| b.atual).and_then(|b| b.upstream.clone());
                r.branch = Some(nome);
            }
            O::ApagarBranch { nome, .. } => r.branches.retain(|b| &b.nome != nome),
            O::Mesclar(nome) => r.branches.iter_mut().filter(|b| &b.nome == nome).for_each(|b| b.mesclada = true),
            O::CancelarMerge => r.mesclando = false,
            O::Buscar => {}
            O::Puxar => r.atras = 0,
            O::Enviar => {
                r.adiante = 0;
                r.upstream = r.branch.as_ref().map(|b| format!("origin/{b}"));
                r.commits.iter_mut().for_each(|c| c.enviado = true);
            }
            O::Guardar { mensagem } => {
                r.arquivos.clear();
                let hash = format!("{:040x}", r.guardados.len());
                r.guardados.insert(0, Guardado { hash, quando: 1_765_950_000, texto: mensagem.clone() });
            }
            O::AplicarGuardado { hash } => {
                r.guardados.retain(|g| &g.hash != hash);
                r.arquivos.push(arquivo("qml/estilo/Colors.qml", None, Some(Mudanca::Modificado)));
            }
            O::ApagarGuardado(hash) => r.guardados.retain(|g| &g.hash != hash),
            O::DesfazerCommit => {
                r.commits.remove(0);
                r.adiante = r.adiante.saturating_sub(1);
                r.arquivos.push(arquivo("main.py", Some(Mudanca::Modificado), None));
            }
        }
        Ok(())
    }
}

/// Os arquivos de um projeto, em memória.
#[derive(Clone, Default)]
pub struct ArquivosFalsos(Arc<Mutex<BTreeMap<PathBuf, String>>>);

impl ArquivosFalsos {
    pub fn com(arquivos: &[(&str, &str)]) -> Self {
        Self(Arc::new(Mutex::new(arquivos.iter().map(|(c, t)| (c.into(), (*t).to_owned())).collect())))
    }

    pub fn demonstracao() -> Self {
        Self::com(&[
            ("README.md", "# PPGS System\n\nGestão de pedidos para pizzaria.\n"),
            (
                "config/malha.json",
                "{\n  \"porta\": 45000,\n  \"descoberta\": true,\n  \"nomes\": [\"caixa\", null]\n}\n",
            ),
            ("controllers/salaoController.py", SALAO_PY),
            ("main.py", "import sys\n\nfrom controllers.salaoController import SalaoController\n\nsys.exit(0)\n"),
            ("pyproject.toml", "[project]\nname = \"ppgs-system\"  # o nome do pacote\nversion = \"1.0\"\n"),
            ("qml/pages/salao/Salao.qml", SALAO_QML),
            ("services/novoServico.py", "class NovoServico:\n    pass\n"),
        ])
    }

    pub fn texto(&self, caminho: &str) -> Option<String> {
        trancar(&self.0).get(Path::new(caminho)).cloned()
    }

    /// Outro programa grava o arquivo; com `None`, o apaga.
    pub fn mudar_por_fora(&self, caminho: &str, texto: Option<&str>) {
        let mut arquivos = trancar(&self.0);
        match texto {
            Some(texto) => arquivos.insert(caminho.into(), texto.to_owned()),
            None => arquivos.remove(Path::new(caminho)),
        };
    }
}

impl ArquivosDoProjeto for ArquivosFalsos {
    fn listar(&self, _: &Projeto) -> Result<Vec<PathBuf>, String> {
        Ok(trancar(&self.0).keys().cloned().collect())
    }

    fn ler(&self, _: &Projeto, caminho: &Path) -> Result<Conteudo, ErroDeArquivo> {
        match trancar(&self.0).get(caminho) {
            Some(texto) if texto.contains('\0') => Err(ErroDeArquivo::NaoEhTexto),
            Some(texto) => Ok(Conteudo::do_disco(texto.clone())),
            None => Err(ErroDeArquivo::NaoExiste),
        }
    }

    fn gravar(&self, _: &Projeto, caminho: &Path, conteudo: &Conteudo) -> Result<(), ErroDeArquivo> {
        trancar(&self.0).insert(caminho.to_owned(), conteudo.para_o_disco());
        Ok(())
    }

    fn criar(&self, _: &Projeto, caminho: &Path) -> Result<(), ErroDeArquivo> {
        let mut arquivos = trancar(&self.0);
        if arquivos.contains_key(caminho) {
            return Err(ErroDeArquivo::Outro("já existe um arquivo com esse nome".into()));
        }
        arquivos.insert(caminho.to_owned(), String::new());
        Ok(())
    }
}

const SALAO_PY: &str = r#""""O salão: mesas e comandas."""
from PySide6.QtCore import QObject, Signal, Slot

CAPACIDADE = 42


class SalaoController(QObject):
    """Liga a tela do salão aos serviços."""

    mesaAberta = Signal(int)

    def __init__(self, servico):
        super().__init__()
        self._servico = servico

    @Slot(int, result=bool)
    def abrirMesa(self, numero: int) -> bool:
        # Uma mesa aberta duas vezes perderia a primeira comanda.
        if numero > CAPACIDADE or self._servico.aberta(numero):
            return False
        self._servico.abrir(numero, f"Mesa {numero}")
        self.mesaAberta.emit(numero)
        return True
"#;

const SALAO_QML: &str = r##"import QtQuick
import QtQuick.Controls

// O mapa das mesas
Item {
    id: salao
    property int colunas: 6
    readonly property color fundo: "#faf7f2"

    function abrir(numero) {
        return salaoController.abrirMesa(numero)
    }

    Button {
        text: qsTr("Abrir mesa")
        onClicked: salao.abrir(1)
    }
}
"##;

/// Um projeto qualquer, para os testes desta camada.
#[cfg(test)]
pub fn projeto() -> Projeto {
    Projeto {
        id: Identificador::novo("app").unwrap(),
        nome: "App".into(),
        descricao: String::new(),
        raiz: "/codigo".into(),
        imagem: Imagem { dockerfile: "/Dockerfile".into(), dependencias: Vec::new() },
        execucao: Execucao {
            comando: vec!["app".into()],
            pasta_codigo: "/app".into(),
            pasta_dados: "/dados".into(),
            ambiente: BTreeMap::new(),
            ocultar: Vec::new(),
        },
        limites: Limites::default(),
        local: Some(ExecucaoLocal {
            comando: vec!["app".into()],
            ambiente: BTreeMap::new(),
            observar: Observacao::default(),
        }),
        antes_do_commit: None,
    }
}
