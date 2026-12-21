//! Todo o estado do gerenciador. Só muda por [`Sessao::executar`] e companhia
//! (um comando do usuário) e por [`Sessao::aplicar`] (um evento do mundo); as duas
//! devolvem os efeitos a realizar. Não há E/S aqui, por isso tudo é testável.

mod ambientes;
mod atualizacao;
mod cenarios;
mod editor;
mod git;
mod local;

use std::collections::{BTreeMap, HashMap, HashSet};

use ppgs_dominio::{
    Ambiente, Cenario, Estado, Identificador, Instancia, MAX_INSTANCIAS, PedidoDeSandbox, Projeto, RefInstancia,
    Sandbox, Sinal,
};

use crate::comandos::{Disponibilidade, Grupo, IdComando};
use crate::eventos::{Efeito, Evento, IdTarefa};
use crate::logs::{BufferDeLog, FonteDeLog};
use crate::portas::{EstadoObservado, Preferencias, ProjetoComDefeito, SandboxObservado, Tema};

pub use ambientes::EstadoDoAmbiente;
pub use atualizacao::Atualizacao;
pub use cenarios::{Rodando, Testes};
pub use editor::{BuscaNoProjeto, Documento, EstadoDoDocumento, EstadoDoEditor, TextoAberto};
pub use git::{Diferenca, EstadoDoGit, PedidoDeSenha};
pub use local::Local;

/// O que uma aba mostra.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Aba {
    Sandbox(Identificador),
    /// Um projeto na máquina: a execução e o Git dele.
    Projeto(Identificador),
    /// Projetos rodando juntos, e o que passa entre eles.
    Ambiente(Identificador),
}

/// O que uma tarefa ocupa; enquanto isso, ele não aceita outros comandos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ocupa {
    Sandbox(Identificador),
    /// A execução de um projeto na máquina.
    Local(Identificador),
    Git(Identificador),
    Ambiente(Identificador),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tom {
    Neutro,
    Sucesso,
    Erro,
}

/// Uma mensagem para o usuário.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aviso {
    pub tom: Tom,
    pub texto: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SituacaoDoMotor {
    Verificando,
    Disponivel(String),
    Indisponivel(String),
}

/// Um trabalho em andamento.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tarefa {
    pub titulo: String,
    pub mensagem: String,
    pub ocupa: Option<Ocupa>,
    /// O que dizer quando der certo.
    sucesso: String,
}

const SEM_PROJETO: &str = "Abra um projeto primeiro";

pub struct Sessao {
    motor: SituacaoDoMotor,
    projetos: Vec<Projeto>,
    defeitos: Vec<ProjetoComDefeito>,
    sandboxes: BTreeMap<Identificador, Sandbox>,
    abertos: Vec<Aba>,
    ativo: Option<Aba>,
    selecionada: Option<RefInstancia>,
    tarefas: BTreeMap<IdTarefa, Tarefa>,
    proxima_tarefa: u64,
    logs: HashMap<FonteDeLog, BufferDeLog>,
    seguindo: HashSet<FonteDeLog>,
    avisos: Vec<Aviso>,
    preferencias: Preferencias,
    com_janelas: bool,
    locais: BTreeMap<Identificador, Local>,
    git: BTreeMap<Identificador, EstadoDoGit>,
    editor: BTreeMap<Identificador, EstadoDoEditor>,
    senhas_pedidas: BTreeMap<IdTarefa, PedidoDeSenha>,
    atualizacao: Atualizacao,
    proxima_atualizacao: u64,
    ambientes: Vec<Ambiente>,
    estados_dos_ambientes: BTreeMap<Identificador, EstadoDoAmbiente>,
    trafegos_seguidos: HashSet<Identificador>,
    testes: Testes,
}

impl Default for Sessao {
    fn default() -> Self {
        Self {
            motor: SituacaoDoMotor::Verificando,
            projetos: Vec::new(),
            defeitos: Vec::new(),
            sandboxes: BTreeMap::new(),
            abertos: Vec::new(),
            ativo: None,
            selecionada: None,
            tarefas: BTreeMap::new(),
            proxima_tarefa: 0,
            logs: HashMap::new(),
            seguindo: HashSet::new(),
            avisos: Vec::new(),
            preferencias: Preferencias::default(),
            com_janelas: false,
            locais: BTreeMap::new(),
            git: BTreeMap::new(),
            editor: BTreeMap::new(),
            senhas_pedidas: BTreeMap::new(),
            atualizacao: Atualizacao::default(),
            proxima_atualizacao: 0,
            ambientes: Vec::new(),
            estados_dos_ambientes: BTreeMap::new(),
            trafegos_seguidos: HashSet::new(),
            testes: Testes::default(),
        }
    }
}

// ── Leitura ──────────────────────────────────────────────────────────────────

impl Sessao {
    pub fn motor(&self) -> &SituacaoDoMotor {
        &self.motor
    }

    pub fn projetos(&self) -> &[Projeto] {
        &self.projetos
    }

    pub fn projeto(&self, id: &Identificador) -> Option<&Projeto> {
        self.projetos.iter().find(|p| &p.id == id)
    }

    pub fn defeitos(&self) -> &[ProjetoComDefeito] {
        &self.defeitos
    }

    pub fn sandboxes(&self) -> impl Iterator<Item = &Sandbox> {
        self.sandboxes.values()
    }

    pub fn sandbox(&self, id: &Identificador) -> Option<&Sandbox> {
        self.sandboxes.get(id)
    }

    /// As abas, na ordem em que foram abertas.
    pub fn abas(&self) -> &[Aba] {
        &self.abertos
    }

    pub fn aba_ativa(&self) -> Option<&Aba> {
        self.ativo.as_ref()
    }

    /// O sandbox da aba ativa, se ela for de um.
    pub fn ativo(&self) -> Option<&Sandbox> {
        match self.ativo.as_ref()? {
            Aba::Sandbox(id) => self.sandboxes.get(id),
            _ => None,
        }
    }

    /// O projeto da aba ativa, se ela for de um.
    pub fn projeto_ativo(&self) -> Option<&Projeto> {
        match self.ativo.as_ref()? {
            Aba::Projeto(id) => self.projeto(id),
            _ => None,
        }
    }

    pub fn preferencias(&self) -> &Preferencias {
        &self.preferencias
    }

    pub fn selecionada(&self) -> Option<(&RefInstancia, &Instancia)> {
        let alvo = self.selecionada.as_ref()?;
        Some((alvo, self.instancia(alvo)?))
    }

    pub fn tarefas(&self) -> impl Iterator<Item = &Tarefa> {
        self.tarefas.values()
    }

    pub fn log(&self, fonte: &FonteDeLog) -> Option<&BufferDeLog> {
        self.logs.get(fonte)
    }

    /// O log que está em questão: o do projeto aberto, o do programa escolhido no ambiente ou
    /// o da instância selecionada.
    pub fn fonte(&self) -> Option<FonteDeLog> {
        if let Some((ambiente, servico)) = self.ambiente_ativo().zip(self.programa_escolhido()) {
            return Some(FonteDeLog::Servico { ambiente: ambiente.id.clone(), servico: servico.clone() });
        }
        match self.projeto_ativo() {
            Some(projeto) => Some(FonteDeLog::Local(projeto.id.clone())),
            None => self.selecionada().map(|(alvo, _)| FonteDeLog::Instancia(alvo.clone())),
        }
    }

    pub fn tomar_avisos(&mut self) -> Vec<Aviso> {
        std::mem::take(&mut self.avisos)
    }

    fn instancia(&self, alvo: &RefInstancia) -> Option<&Instancia> {
        self.sandboxes.get(&alvo.sandbox)?.instancia(&alvo.nome)
    }

    fn ocupado(&self, id: &Identificador) -> Option<&Tarefa> {
        self.tarefa_em(&Ocupa::Sandbox(id.clone()))
    }

    fn tarefa_em(&self, o_que: &Ocupa) -> Option<&Tarefa> {
        self.tarefas.values().find(|t| t.ocupa.as_ref() == Some(o_que))
    }

    /// Por que um comando não pode rodar agora, em palavras para o usuário.
    /// `None` quer dizer que pode.
    pub fn motivo_desabilitado(&self, id: IdComando) -> Option<String> {
        self.motivo_para(id, self.selecionada.as_ref())
    }

    /// O mesmo, se a instância selecionada fosse `alvo`.
    pub fn motivo_para(&self, id: IdComando, alvo: Option<&RefInstancia>) -> Option<String> {
        use IdComando as C;
        if id.espec().disponibilidade == Disponibilidade::Planejado {
            return Some("Ainda não está pronto".into());
        }
        match id {
            C::NovoSandbox => self.sem_motor().or_else(|| {
                self.projetos.is_empty().then(|| "Nenhum projeto cadastrado: crie um projeto.toml primeiro".into())
            }),
            C::AdicionarInstancia => self.sandbox_livre().err().or_else(|| {
                let sandbox = self.ativo()?;
                if sandbox.instancias.len() >= MAX_INSTANCIAS {
                    return Some(format!("O sandbox já tem o máximo de {MAX_INSTANCIAS} instâncias"));
                }
                let Some(projeto) = &sandbox.projeto else {
                    return Some("As instâncias deste sandbox vêm da descrição do ambiente".into());
                };
                self.projeto(projeto).is_none().then(|| format!("O projeto {projeto} não está mais cadastrado"))
            }),
            C::IniciarTodas => self.sandbox_livre().err().or_else(|| {
                self.alvos(Sinal::PedidoDeInicio).is_empty().then(|| "Nenhuma instância parada neste sandbox".into())
            }),
            C::PararTodas => self.sandbox_livre().err().or_else(|| {
                self.alvos(Sinal::PedidoDeParada).is_empty().then(|| "Nenhuma instância em execução".into())
            }),
            C::RemoverSandbox => self.sandbox_livre().err(),
            C::IniciarInstancia => self.instancia_aceita(alvo, Sinal::PedidoDeInicio),
            C::PararInstancia => self.instancia_aceita(alvo, Sinal::PedidoDeParada),
            C::ReiniciarInstancia => self.instancia_aceita(alvo, Sinal::PedidoDeReinicio),
            C::VerLogs if self.ambiente_ativo().is_some() => None,
            C::ExecutarCenarios => self.motivo_do_teste(),
            C::InterromperCenarios => self.motivo_para_nao_interromper(),
            C::VerTestes => {
                let nada = self.ambiente_ativo().is_none() && self.ativo().is_none();
                nada.then(|| "Abra um ambiente ou um sandbox primeiro".into())
            }
            C::VerTrafego => self.ambiente_ativo().is_none().then(|| "Nenhum ambiente aberto".into()),
            C::VerLogs | C::AbrirPastaDeDados => self.sem_selecao(alvo),
            C::SeguirFim => self.fonte().is_none().then(|| "Selecione uma instância ou abra um projeto".into()),
            C::CopiarLog | C::LimparLog => {
                let vazio = self.fonte().and_then(|f| self.logs.get(&f)).is_none_or(|b| b.linhas().is_empty());
                vazio.then(|| "O log está vazio".into())
            }
            C::FecharAba => self.ativo.is_none().then(|| "Nenhuma aba aberta".into()),
            C::AtualizarGerenciador => self.motivo_sem_atualizacao(),
            C::VerInstancias => self.ativo().is_none().then(|| "Nenhum sandbox aberto".into()),
            _ => match id.espec().grupo {
                Grupo::Local => self.motivo_local(id),
                Grupo::Git => self.motivo_git(id),
                Grupo::Arquivo => self.motivo_editor(id),
                Grupo::Ambiente => self.motivo_do_ambiente(id),
                _ if matches!(id, C::Localizar | C::IrParaLinha | C::FecharArquivo) => self.motivo_editor(id),
                _ if matches!(id, C::VerExecucao | C::VerGit | C::VerEditor) => {
                    self.projeto_ativo().is_none().then(|| SEM_PROJETO.into())
                }
                _ => None,
            },
        }
    }

    fn sem_motor(&self) -> Option<String> {
        match &self.motor {
            SituacaoDoMotor::Disponivel(_) => None,
            SituacaoDoMotor::Verificando => Some("Verificando o Docker…".into()),
            SituacaoDoMotor::Indisponivel(motivo) => Some(motivo.clone()),
        }
    }

    fn sem_selecao(&self, alvo: Option<&RefInstancia>) -> Option<String> {
        alvo.and_then(|a| self.instancia(a)).is_none().then(|| "Selecione uma instância primeiro".into())
    }

    /// O sandbox ativo, se puder receber comandos agora.
    fn sandbox_livre(&self) -> Result<&Sandbox, String> {
        let sandbox = self.ativo().ok_or("Nenhum sandbox aberto")?;
        if let Some(motivo) = self.sem_motor() {
            return Err(motivo);
        }
        match self.ocupado(&sandbox.id) {
            Some(tarefa) => Err(format!("Aguarde: {}", tarefa.titulo)),
            None => Ok(sandbox),
        }
    }

    fn instancia_aceita(&self, alvo: Option<&RefInstancia>, sinal: Sinal) -> Option<String> {
        self.sem_selecao(alvo).or_else(|| self.sandbox_livre().err()).or_else(|| {
            let instancia = self.instancia(alvo?)?;
            (!instancia.estado.aceita(sinal)).then(|| format!("A instância está: {}", instancia.estado.rotulo()))
        })
    }

    /// As instâncias do sandbox ativo que aceitam um sinal.
    fn alvos(&self, sinal: Sinal) -> Vec<RefInstancia> {
        self.ativo()
            .map(|s| s.instancias.iter().filter(|i| i.estado.aceita(sinal)).map(|i| s.referencia(&i.nome)).collect())
            .unwrap_or_default()
    }
}

// ── Comandos do usuário ──────────────────────────────────────────────────────

impl Sessao {
    pub fn com_preferencias(preferencias: Preferencias) -> Self {
        Self { preferencias, ..Self::default() }
    }

    pub fn mudar_tema(&mut self, tema: Tema) {
        self.preferencias.tema = tema;
    }

    /// Os efeitos com que o gerenciador começa.
    pub fn iniciar(&self) -> Vec<Efeito> {
        let mut efeitos = vec![Efeito::VerificarMotor, Efeito::CarregarProjetos];
        efeitos.extend(self.procurar_atualizacao());
        efeitos
    }

    /// Executa um comando sobre o sandbox ativo ou a instância selecionada. Um
    /// comando desabilitado não faz nada além de avisar o motivo. Os comandos só
    /// visuais (e os que abrem um diálogo) são da interface e não passam por aqui.
    pub fn executar(&mut self, id: IdComando) -> Vec<Efeito> {
        use IdComando as C;
        if let Some(motivo) = self.motivo_desabilitado(id) {
            self.avisar(Tom::Neutro, motivo);
            return Vec::new();
        }
        match id {
            C::AdicionarInstancia => self.adicionar_instancia(),
            C::IniciarTodas => self.operar(Sinal::PedidoDeInicio, self.alvos(Sinal::PedidoDeInicio)),
            C::PararTodas => self.operar(Sinal::PedidoDeParada, self.alvos(Sinal::PedidoDeParada)),
            C::RemoverSandbox => self.remover_sandbox(),
            C::IniciarInstancia => self.operar_selecionada(Sinal::PedidoDeInicio),
            C::PararInstancia => self.operar_selecionada(Sinal::PedidoDeParada),
            C::ReiniciarInstancia => self.operar_selecionada(Sinal::PedidoDeReinicio),
            C::VerLogs if self.ambiente_ativo().is_some() => self.seguir_log_do_programa(),
            C::VerLogs => self.seguir_log_da_selecionada(),
            C::LimparLog => {
                if let Some(buffer) = self.fonte().and_then(|fonte| self.logs.get_mut(&fonte)) {
                    buffer.limpar();
                }
                Vec::new()
            }
            C::FecharAba => {
                if let Some(aba) = self.ativo.clone() {
                    self.fechar(&aba);
                }
                Vec::new()
            }
            C::IrInicio => {
                self.ativo = None;
                self.selecionada = None;
                Vec::new()
            }
            C::Atualizar => {
                self.motor = SituacaoDoMotor::Verificando;
                let mut efeitos = self.iniciar();
                efeitos.extend(self.ver_repositorio());
                efeitos.extend(self.ver_editor());
                efeitos
            }
            _ => match id.espec().grupo {
                Grupo::Local => self.executar_local(id),
                Grupo::Git => self.executar_git(id),
                Grupo::Ambiente => self.executar_no_ambiente(id),
                _ if id == C::ExecutarCenarios => self.testar(None),
                _ if id == C::InterromperCenarios => self.interromper_testes(),
                _ if id == C::SalvarArquivo => self.salvar_arquivo(),
                _ => Vec::new(),
            },
        }
    }

    pub fn criar_sandbox(&mut self, pedido: PedidoDeSandbox) -> Vec<Efeito> {
        if let Some(motivo) = self.motivo_desabilitado(IdComando::NovoSandbox) {
            self.avisar(Tom::Erro, motivo);
            return Vec::new();
        }
        let Some(projeto) = self.projeto(&pedido.projeto).cloned() else {
            self.avisar(Tom::Erro, format!("O projeto {} não está cadastrado", pedido.projeto));
            return Vec::new();
        };
        let titulo = format!("Criando sandbox de {}", projeto.nome);
        let tarefa = self.nova_tarefa(titulo, "Sandbox criado".into(), None);
        vec![Efeito::CriarSandbox { tarefa, projeto: Box::new(projeto), pedido }]
    }

    /// Abre (ou volta para) a aba de um sandbox.
    pub fn abrir(&mut self, id: &Identificador) {
        let Some(sandbox) = self.sandboxes.get(id) else { return };
        let aba = Aba::Sandbox(id.clone());
        if self.ativo.as_ref() != Some(&aba) {
            self.selecionada = sandbox.instancias.first().map(|i| sandbox.referencia(&i.nome));
        }
        self.ativar(aba);
    }

    fn ativar(&mut self, aba: Aba) {
        if !self.abertos.contains(&aba) {
            self.abertos.push(aba.clone());
        }
        self.ativo = Some(aba);
    }

    /// Fecha a aba; o que ela mostra continua como está.
    pub fn fechar(&mut self, aba: &Aba) {
        let posicao = self.abertos.iter().position(|a| a == aba);
        self.abertos.retain(|a| a != aba);
        if self.ativo.as_ref() == Some(aba) {
            self.ativo = None;
            self.selecionada = None;
            match posicao.and_then(|p| self.abertos.get(p).or_else(|| self.abertos.last())).cloned() {
                Some(Aba::Sandbox(vizinha)) => self.abrir(&vizinha),
                Some(vizinha) => self.ativar(vizinha),
                None => {}
            }
        }
    }

    pub fn selecionar(&mut self, alvo: RefInstancia) {
        if self.instancia(&alvo).is_some() {
            self.selecionada = Some(alvo);
        }
    }

    /// Garante que o log da instância selecionada esteja chegando.
    pub fn seguir_log_da_selecionada(&mut self) -> Vec<Efeito> {
        match self.selecionada().map(|(alvo, _)| FonteDeLog::Instancia(alvo.clone())) {
            Some(fonte) if !self.logs.contains_key(&fonte) => self.seguir(fonte).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    pub fn avisar(&mut self, tom: Tom, texto: impl Into<String>) {
        self.avisos.push(Aviso { tom, texto: texto.into() });
    }

    fn seguir(&mut self, fonte: FonteDeLog) -> Option<Efeito> {
        if !self.seguindo.insert(fonte.clone()) {
            return None;
        }
        let desde = self.logs.entry(fonte.clone()).or_default().retomar();
        Some(Efeito::SeguirLogs { fonte, desde })
    }

    fn nova_tarefa(&mut self, titulo: String, sucesso: String, ocupa: Option<Ocupa>) -> IdTarefa {
        self.proxima_tarefa += 1;
        let id = IdTarefa(self.proxima_tarefa);
        self.tarefas.insert(id, Tarefa { titulo, mensagem: String::new(), ocupa, sucesso });
        id
    }

    fn adicionar_instancia(&mut self) -> Vec<Efeito> {
        let Some(sandbox) = self.ativo().cloned() else { return Vec::new() };
        let Some(projeto) = sandbox.projeto.as_ref().and_then(|p| self.projeto(p)).cloned() else { return Vec::new() };
        let nome = match sandbox.proximo_nome() {
            Ok(nome) => nome,
            Err(erro) => {
                self.avisar(Tom::Erro, erro.to_string());
                return Vec::new();
            }
        };
        let instancia = Instancia::nova(nome.clone(), projeto.id.clone());
        if let Some(atual) = self.sandboxes.get_mut(&sandbox.id) {
            atual.instancias.push(instancia.clone());
        }
        let titulo = format!("Adicionando {nome} a {}", sandbox.id);
        let tarefa = self.nova_tarefa(titulo, format!("{nome} adicionada"), Some(Ocupa::Sandbox(sandbox.id.clone())));
        vec![Efeito::CriarInstancia { tarefa, projeto: Box::new(projeto), sandbox, instancia }]
    }

    fn operar_selecionada(&mut self, sinal: Sinal) -> Vec<Efeito> {
        let alvos = self.selecionada.iter().cloned().collect();
        self.operar(sinal, alvos)
    }

    /// Leva cada alvo ao estado de transição e pede a operação ao motor.
    fn operar(&mut self, sinal: Sinal, alvos: Vec<RefInstancia>) -> Vec<Efeito> {
        let Some(sandbox) = alvos.first().map(|a| a.sandbox.clone()) else { return Vec::new() };
        for alvo in &alvos {
            self.sinalizar(alvo, sinal);
        }
        let quem = match alvos.as_slice() {
            [unica] => unica.nome.to_string(),
            varias => format!("{} instâncias de {sandbox}", varias.len()),
        };
        let (gerundio, feito) = match sinal {
            Sinal::PedidoDeInicio => ("Iniciando", "Início concluído"),
            Sinal::PedidoDeParada => ("Parando", "Parada concluída"),
            _ => ("Reiniciando", "Reinício concluído"),
        };
        let ocupa = Some(Ocupa::Sandbox(sandbox));
        let tarefa = self.nova_tarefa(format!("{gerundio} {quem}"), format!("{feito}: {quem}"), ocupa);
        vec![match sinal {
            Sinal::PedidoDeInicio => Efeito::Iniciar { tarefa, alvos },
            Sinal::PedidoDeParada => Efeito::Parar { tarefa, alvos },
            _ => Efeito::Reiniciar { tarefa, alvos },
        }]
    }

    fn remover_sandbox(&mut self) -> Vec<Efeito> {
        let Some(id) = self.ativo().map(|s| s.id.clone()) else { return Vec::new() };
        let ocupa = Some(Ocupa::Sandbox(id.clone()));
        let tarefa = self.nova_tarefa(format!("Removendo {id}"), format!("{id} removido"), ocupa);
        vec![Efeito::RemoverSandbox { tarefa, id }]
    }

    fn sinalizar(&mut self, alvo: &RefInstancia, sinal: Sinal) {
        if let Some(instancia) = self.sandboxes.get_mut(&alvo.sandbox).and_then(|s| s.instancia_mut(&alvo.nome))
            && let Ok(estado) = instancia.estado.transitar(sinal)
        {
            instancia.estado = estado;
        }
    }
}

// ── Eventos do mundo ─────────────────────────────────────────────────────────

impl Sessao {
    pub fn aplicar(&mut self, evento: Evento) -> Vec<Efeito> {
        match evento {
            Evento::MotorVerificado(Ok(versao)) => self.motor = SituacaoDoMotor::Disponivel(versao),
            Evento::MotorVerificado(Err(erro)) => self.motor = SituacaoDoMotor::Indisponivel(erro.to_string()),
            Evento::ProjetosCarregados { projetos, ambientes, cenarios } => {
                self.projetos.clear();
                self.defeitos.clear();
                for lido in projetos {
                    match lido {
                        Ok(projeto) => self.projetos.push(projeto),
                        Err(defeito) => self.defeitos.push(defeito),
                    }
                }
                let mut efeitos = self.vigiar_locais();
                self.testes.cenarios.clear();
                for lido in cenarios {
                    match lido {
                        Ok(cenario) => self.testes.cenarios.push(cenario),
                        Err(defeito) => self.defeitos.push(defeito),
                    }
                }
                let (bons, ruins): (Vec<_>, Vec<_>) = ambientes.into_iter().partition(Result::is_ok);
                self.defeitos.extend(ruins.into_iter().filter_map(Result::err));
                efeitos.extend(self.ambientes_carregados(bons.into_iter().flatten().collect()));
                return efeitos;
            }
            Evento::SandboxReservado { tarefa, sandbox } => {
                if let Some(tarefa) = self.tarefas.get_mut(&tarefa) {
                    tarefa.ocupa = Some(Ocupa::Sandbox(sandbox.id.clone()));
                    tarefa.sucesso = format!("Sandbox {} criado", sandbox.id);
                }
                let id = sandbox.id.clone();
                self.sandboxes.insert(id.clone(), sandbox);
                self.abrir(&id);
            }
            Evento::Progresso { tarefa, mensagem } => {
                if let Some(tarefa) = self.tarefas.get_mut(&tarefa) {
                    tarefa.mensagem = mensagem;
                }
            }
            Evento::SenhaPedida { tarefa, projeto, operacao, chave, recusada } => {
                let pedido = PedidoDeSenha { projeto, operacao, chave, recusada, conferindo: false };
                self.pedir_senha(tarefa, pedido);
            }
            Evento::ChaveDestrancada { tarefa } => self.chave_destrancada(tarefa),
            Evento::TarefaConcluida { tarefa, resultado } => return self.concluir(tarefa, resultado),
            Evento::Observado(observados) => return self.reconciliar(observados),
            Evento::Log { fonte, linha } => {
                if let Some(buffer) = self.logs.get_mut(&fonte) {
                    buffer.receber(linha);
                }
            }
            // Se a instância voltar a rodar, o próximo retrato retoma o log (`ajustar_logs`).
            Evento::LogEncerrado(fonte) => {
                self.seguindo.remove(&fonte);
            }
            Evento::JanelasVerificadas(disponivel) => self.com_janelas = disponivel,
            Evento::LocalVisto { projeto, registro } => return self.ver_local(&projeto, registro),
            Evento::ArquivosMudaram { projeto, mudanca, quando } => {
                return self.arquivos_mudaram(&projeto, mudanca, quando);
            }
            Evento::RepositorioVisto { projeto, visto } => return self.repositorio_visto(&projeto, visto),
            Evento::ArquivosListados { projeto, arquivos } => self.arquivos_listados(&projeto, arquivos),
            Evento::ArquivoLido { projeto, caminho, lido } => self.arquivo_lido(&projeto, &caminho, lido),
            Evento::ArquivoGravado { projeto, caminho, resultado } => {
                return self.arquivo_gravado(&projeto, &caminho, resultado);
            }
            Evento::ArquivoCriado { projeto, caminho, resultado } => {
                return self.arquivo_criado(&projeto, caminho, resultado);
            }
            Evento::BuscaConcluida { projeto, numero, achados } => self.busca_concluida(&projeto, numero, achados),
            Evento::AtualizacaoProcurada(achada) => self.atualizacao_procurada(achada),
            Evento::AtualizacaoAvancou { numero, avanco } => self.atualizacao_avancou(numero, avanco),
            Evento::AtualizacaoConcluida { numero, resultado } => self.atualizacao_concluida(numero, resultado),
            Evento::AmbienteVisto { ambiente, registro } => self.ambiente_visto(&ambiente, registro),
            Evento::TrocaVista { ambiente, troca } => self.troca_vista(&ambiente, *troca),
            Evento::RequisicaoEnviada { ambiente, marca } => self.requisicao_enviada(&ambiente, marca),
            Evento::CenarioAndou(andamento) => self.cenario_andou(andamento),
            Evento::CenarioTerminou(relatorio) => self.cenario_terminou(*relatorio),
            Evento::CenarioCriado(Ok(caminho)) => {
                self.avisar(Tom::Sucesso, format!("Teste criado em {}", caminho.display()));
                return vec![Efeito::CarregarProjetos];
            }
            Evento::CenarioCriado(Err(erro)) => self.avisar(Tom::Erro, format!("O teste não foi criado: {erro}")),
            Evento::Falhou(erro) => self.avisar(Tom::Erro, erro),
            Evento::DiferencaVista { projeto, arquivo, texto } => self.diferenca_vista(&projeto, &arquivo, texto),
        }
        Vec::new()
    }

    fn concluir(&mut self, id: IdTarefa, resultado: Result<(), String>) -> Vec<Efeito> {
        let Some(tarefa) = self.tarefas.remove(&id) else { return Vec::new() };
        self.senhas_pedidas.remove(&id);
        if self.testes_concluidos(id) {
            return Vec::new();
        }
        let efeitos = match &tarefa.ocupa {
            Some(Ocupa::Git(projeto)) => self.git_concluido(projeto, id, resultado.is_ok()),
            Some(Ocupa::Local(projeto)) => {
                self.local_concluido(projeto, resultado.is_ok());
                Vec::new()
            }
            Some(Ocupa::Ambiente(ambiente)) => self.ambiente_concluido(ambiente),
            _ => Vec::new(),
        };
        match resultado {
            Ok(()) => self.avisar(Tom::Sucesso, tarefa.sucesso),
            Err(erro) => {
                // O que ficou no meio do caminho volta ao último estado conhecido; o
                // retrato que vem em seguida corrige o resto.
                if let Some(Ocupa::Sandbox(sandbox)) = &tarefa.ocupa
                    && let Some(sandbox) = self.sandboxes.get_mut(sandbox)
                {
                    for instancia in &mut sandbox.instancias {
                        if let Ok(estado) = instancia.estado.transitar(Sinal::ParadaFalhou) {
                            instancia.estado = estado;
                        }
                    }
                }
                self.avisar(Tom::Erro, format!("{}: {erro}", tarefa.titulo));
            }
        }
        efeitos
    }

    /// Ajusta o que se sabe ao que o motor diz existir. Um sandbox ocupado por uma
    /// tarefa está mudando: nele, o que falta ainda pode aparecer.
    fn reconciliar(&mut self, observados: Vec<SandboxObservado>) -> Vec<Efeito> {
        let existem: HashSet<_> = observados.iter().map(|o| o.id.clone()).collect();
        let sumidos: Vec<_> =
            self.sandboxes.keys().filter(|id| !existem.contains(*id) && self.ocupado(id).is_none()).cloned().collect();
        for observado in observados {
            self.reconciliar_sandbox(observado);
        }
        for id in sumidos {
            self.fechar(&Aba::Sandbox(id.clone()));
            self.sandboxes.remove(&id);
        }
        if self.selecionada().is_none() {
            self.selecionada = self.ativo().and_then(|s| s.instancias.first().map(|i| s.referencia(&i.nome)));
        }
        self.ajustar_logs()
    }

    fn reconciliar_sandbox(&mut self, observado: SandboxObservado) {
        let ocupado = self.ocupado(&observado.id).is_some();
        let sandbox = self.sandboxes.entry(observado.id.clone()).or_insert_with(|| Sandbox {
            id: observado.id.clone(),
            projeto: observado.projeto,
            rede: observado.rede,
            instancias: Vec::new(),
        });
        let mut quedas = Vec::new();
        for vista in &observado.instancias {
            if sandbox.instancia(&vista.nome).is_none() {
                sandbox.instancias.push(Instancia::nova(vista.nome.clone(), vista.projeto.clone()));
            }
            let Some(instancia) = sandbox.instancia_mut(&vista.nome) else { continue };
            let sinal = match vista.estado {
                EstadoObservado::Rodando => Sinal::Rodando,
                // No meio de uma tarefa, "parada" pode ser só o intervalo de um reinício.
                _ if ocupado && matches!(instancia.estado, Estado::Criando | Estado::Executando) => continue,
                EstadoObservado::Criado => Sinal::Encerrou { codigo: 0 },
                EstadoObservado::Encerrado { codigo } => Sinal::Encerrou { codigo },
            };
            let antes = instancia.estado;
            if let Ok(estado) = antes.transitar(sinal) {
                instancia.estado = estado;
            }
            if let (Estado::Executando, Estado::Falhou { codigo }) = (antes, instancia.estado) {
                quedas.push(format!("{} de {} caiu com código {codigo}", vista.nome, observado.id));
            }
        }
        if !ocupado {
            sandbox.instancias.retain(|i| observado.instancias.iter().any(|v| v.nome == i.nome));
        }
        sandbox.instancias.sort_by(|a, b| a.nome.cmp(&b.nome));
        // O ambiente conta as próprias quedas; num cenário, elas fazem parte do teste.
        if Cenario::e_palco(&observado.id) || self.sandboxes.get(&observado.id).is_some_and(|s| self.do_ambiente(s)) {
            return;
        }
        for queda in quedas {
            self.avisar(Tom::Erro, queda);
        }
    }

    /// Larga o log do que sumiu e retoma o do que voltou a rodar.
    fn ajustar_logs(&mut self) -> Vec<Efeito> {
        let mut efeitos = Vec::new();
        let acompanhados: Vec<_> = self.logs.keys().cloned().collect();
        for fonte in acompanhados {
            let FonteDeLog::Instancia(alvo) = &fonte else { continue };
            match self.instancia(alvo).map(|i| i.estado) {
                None => {
                    self.logs.remove(&fonte);
                    if self.seguindo.contains(&fonte) {
                        efeitos.push(Efeito::DeixarDeSeguir(fonte));
                    }
                }
                Some(Estado::Executando) => efeitos.extend(self.seguir(fonte)),
                Some(_) => {}
            }
        }
        efeitos
    }
}

#[cfg(test)]
#[path = "sessao_testes.rs"]
mod testes;
