//! A parte da sessão que cuida dos projetos rodando direto na máquina.

use std::time::Instant;

use ppgs_dominio::{AreaDeTrabalho, Estado, Identificador, OndeAbrir, Projeto, Sinal};

use super::{Aba, Ocupa, SEM_PROJETO, Sessao, Tom};
use crate::comandos::IdComando;
use crate::eventos::Efeito;
use crate::logs::FonteDeLog;
use crate::portas::{PreferenciasLocais, ProcessoVisto, RegistroLocal};
use crate::servicos_locais::{ArquivosMudados, FreioDeReinicio};

/// A execução de um projeto na máquina.
#[derive(Clone, Debug)]
pub struct Local {
    pub estado: Estado,
    pub registro: RegistroLocal,
    /// Por que o reinício automático parou, se parou.
    pub suspenso: Option<String>,
    freio: FreioDeReinicio,
    /// Mudou algo enquanto uma tarefa ocupava o projeto.
    pendente: Option<(ArquivosMudados, Instant)>,
}

impl Default for Local {
    fn default() -> Self {
        Self {
            estado: Estado::Parada,
            registro: RegistroLocal::default(),
            suspenso: None,
            freio: FreioDeReinicio::default(),
            pendente: None,
        }
    }
}

impl Local {
    fn soltar_freio(&mut self) {
        self.suspenso = None;
        self.freio.soltar();
    }

    fn sinalizar(&mut self, sinal: Sinal) {
        if let Ok(estado) = self.estado.transitar(sinal) {
            self.estado = estado;
        }
    }
}

impl Sessao {
    pub fn local(&self, projeto: &Identificador) -> Option<&Local> {
        self.locais.get(projeto)
    }

    /// Se dá para saber onde as janelas estão e levá-las a outra área.
    pub fn com_janelas(&self) -> bool {
        self.com_janelas
    }

    /// Abre (ou volta para) a aba de um projeto.
    pub fn abrir_projeto(&mut self, id: &Identificador) -> Vec<Efeito> {
        let Some(projeto) = self.projeto(id) else { return Vec::new() };
        let roda_aqui = projeto.local.is_some();
        self.selecionada = None;
        self.ativar(Aba::Projeto(id.clone()));
        let mut efeitos = self.ver_repositorio();
        if roda_aqui {
            efeitos.extend(self.seguir(FonteDeLog::Local(id.clone())));
        }
        efeitos
    }

    /// A área a oferecer antes de iniciar o projeto aberto, quando há uma lembrada e
    /// o usuário ainda não escolheu o que fazer com ela.
    pub fn pergunta_de_area(&self) -> Option<&AreaDeTrabalho> {
        let projeto = self.projeto_ativo()?;
        let pergunta = self.preferencias.local(&projeto.id).ao_iniciar == OndeAbrir::Perguntar;
        self.locais.get(&projeto.id)?.registro.area.as_ref().filter(|_| pergunta && self.com_janelas)
    }

    /// Inicia o projeto aberto onde foi pedido. Com `lembrar`, a resposta vale para
    /// as próximas vezes.
    pub fn iniciar_local(&mut self, onde: OndeAbrir, lembrar: bool) -> Vec<Efeito> {
        if let Some(motivo) = self.motivo_desabilitado(IdComando::IniciarLocal) {
            self.avisar(Tom::Neutro, motivo);
            return Vec::new();
        }
        let Some(projeto) = self.projeto_ativo().cloned() else { return Vec::new() };
        if lembrar {
            self.preferir_area(&projeto.id, onde);
        }
        let local = self.locais.entry(projeto.id.clone()).or_default();
        local.soltar_freio();
        local.sinalizar(Sinal::PedidoDeInicio);
        let destino = local.registro.area.clone().filter(|_| onde == OndeAbrir::Anterior && self.com_janelas);
        if let Some(log) = self.logs.get_mut(&FonteDeLog::Local(projeto.id.clone())) {
            log.limpar();
        }
        let (titulo, sucesso) = (format!("Iniciando {}", projeto.nome), format!("{} iniciado", projeto.nome));
        let tarefa = self.nova_tarefa(titulo, sucesso, Some(Ocupa::Local(projeto.id.clone())));
        vec![Efeito::IniciarLocal { tarefa, projeto: Box::new(projeto), destino }]
    }

    pub fn preferir_area(&mut self, projeto: &Identificador, onde: OndeAbrir) {
        self.preferencias.locais.entry(projeto.clone()).or_default().ao_iniciar = onde;
    }

    pub fn preferencias_do_projeto(&self, projeto: &Identificador) -> PreferenciasLocais {
        self.preferencias.local(projeto)
    }

    pub(super) fn motivo_local(&self, id: IdComando) -> Option<String> {
        let Some(projeto) = self.projeto_ativo() else { return Some(SEM_PROJETO.into()) };
        let Some(local) = &projeto.local else {
            return Some("Este projeto não diz como rodar na máquina: falta [local] no projeto.toml".into());
        };
        if id == IdComando::AlternarReinicio {
            return None;
        }
        if id == IdComando::AbrirNoNavegador && local.porta.is_none() {
            return Some("Este projeto não abre no navegador: ele não tem local.porta no projeto.toml".into());
        }
        if let Some(tarefa) = self.tarefa_em(&Ocupa::Local(projeto.id.clone())) {
            return Some(format!("Aguarde: {}", tarefa.titulo));
        }
        let estado = self.locais.get(&projeto.id).map_or(Estado::Parada, |l| l.estado);
        if id == IdComando::AbrirNoNavegador {
            return (estado != Estado::Executando).then(|| "Inicie o projeto primeiro".into());
        }
        let sinal = match id {
            IdComando::IniciarLocal => Sinal::PedidoDeInicio,
            IdComando::PararLocal => Sinal::PedidoDeParada,
            _ => Sinal::PedidoDeReinicio,
        };
        let parado = matches!(estado, Estado::Parada | Estado::Falhou { .. });
        let serve = estado.aceita(sinal) && !(id == IdComando::ReiniciarLocal && parado);
        (!serve).then(|| format!("O projeto está: {}", estado.rotulo().to_lowercase()))
    }

    pub(super) fn executar_local(&mut self, id: IdComando) -> Vec<Efeito> {
        let Some(projeto) = self.projeto_ativo().cloned() else { return Vec::new() };
        match id {
            IdComando::IniciarLocal => {
                let onde = self.preferencias.local(&projeto.id).ao_iniciar;
                self.iniciar_local(onde, false)
            }
            IdComando::PararLocal => {
                self.locais.entry(projeto.id.clone()).or_default().sinalizar(Sinal::PedidoDeParada);
                let (titulo, sucesso) = (format!("Parando {}", projeto.nome), format!("{} parado", projeto.nome));
                let tarefa = self.nova_tarefa(titulo, sucesso, Some(Ocupa::Local(projeto.id.clone())));
                vec![Efeito::PararLocal { tarefa, projeto: Box::new(projeto) }]
            }
            IdComando::ReiniciarLocal => {
                self.locais.entry(projeto.id.clone()).or_default().soltar_freio();
                let sucesso = format!("{} reiniciado", projeto.nome);
                vec![self.reiniciar_local(projeto, "reinício pedido".into(), sucesso)]
            }
            IdComando::AlternarReinicio => {
                self.preferencias.locais.entry(projeto.id.clone()).or_default().reinicio_automatico ^= true;
                self.locais.entry(projeto.id).or_default().soltar_freio();
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn reiniciar_local(&mut self, projeto: Projeto, motivo: String, sucesso: String) -> Efeito {
        self.locais.entry(projeto.id.clone()).or_default().sinalizar(Sinal::PedidoDeReinicio);
        let ocupa = Some(Ocupa::Local(projeto.id.clone()));
        let tarefa = self.nova_tarefa(format!("Reiniciando {}", projeto.nome), sucesso, ocupa);
        Efeito::ReiniciarLocal { tarefa, projeto: Box::new(projeto), motivo }
    }

    /// Os projetos foram relidos: vigia os que rodam na máquina e larga os que sumiram.
    pub(super) fn vigiar_locais(&mut self) -> Vec<Efeito> {
        let sumidas: Vec<_> = self
            .abertos
            .iter()
            .filter(|aba| matches!(aba, Aba::Projeto(id) if self.projeto(id).is_none()))
            .cloned()
            .collect();
        for aba in sumidas {
            self.fechar(&aba);
        }
        vec![Efeito::VigiarLocais(self.projetos.iter().filter(|p| p.local.is_some()).cloned().collect())]
    }

    pub(super) fn ver_local(&mut self, id: &Identificador, registro: RegistroLocal) -> Vec<Efeito> {
        let ocupado = self.tarefa_em(&Ocupa::Local(id.clone())).is_some();
        let local = self.locais.entry(id.clone()).or_default();
        let antes = local.estado;
        match registro.processo {
            ProcessoVisto::Rodando { .. } => local.sinalizar(Sinal::Rodando),
            // No meio de uma tarefa, "parado" pode ser só o intervalo de um reinício.
            _ if ocupado => {}
            ProcessoVisto::Parado => local.sinalizar(Sinal::Encerrou { codigo: 0 }),
            ProcessoVisto::Encerrado { codigo } => local.sinalizar(Sinal::Encerrou { codigo: codigo.unwrap_or(0) }),
        }
        local.registro = registro;
        let caiu = match (antes, local.estado) {
            (Estado::Executando | Estado::Criando, Estado::Falhou { codigo }) => Some(codigo),
            _ => None,
        };
        let pendente = if ocupado { None } else { local.pendente.take() };
        if let Some(codigo) = caiu {
            let nome = self.projeto(id).map_or(id.como_str(), |p| p.nome.as_str()).to_owned();
            let automatico = self.preferencias.local(id).reinicio_automatico;
            let depois = if automatico { " Ele volta quando um arquivo mudar." } else { "" };
            self.avisar(Tom::Erro, format!("{nome} caiu com código {codigo}. Veja o log.{depois}"));
        }
        match pendente {
            Some((mudanca, quando)) => self.arquivos_mudaram(id, mudanca, quando),
            None => Vec::new(),
        }
    }

    /// Reinicia o que está rodando, ou o que caiu. O que o usuário parou (ou fechou
    /// pela janela) continua parado.
    pub(super) fn arquivos_mudaram(
        &mut self,
        id: &Identificador,
        mudanca: ArquivosMudados,
        quando: Instant,
    ) -> Vec<Efeito> {
        let ocupado = self.tarefa_em(&Ocupa::Local(id.clone())).is_some();
        let automatico = self.preferencias.local(id).reinicio_automatico;
        let Some(projeto) = self.projeto(id).cloned() else { return Vec::new() };
        let Some(local) = self.locais.get_mut(id) else { return Vec::new() };
        if !automatico || local.suspenso.is_some() {
            return Vec::new();
        }
        if ocupado {
            local.pendente = Some((mudanca, quando));
            return Vec::new();
        }
        if !matches!(local.estado, Estado::Executando | Estado::Falhou { .. }) {
            return Vec::new();
        }
        if !local.freio.permite(quando) {
            let motivo = format!("{mudanca}, depois de {} reinícios em um minuto", FreioDeReinicio::MAXIMO);
            local.suspenso = Some(motivo.clone());
            self.avisar(
                Tom::Erro,
                format!(
                    "O reinício automático foi suspenso: {motivo}. Se é o próprio programa que grava esse arquivo, \
                     inclua-o em local.observar.ignorar no projeto.toml. Reinicie para retomar."
                ),
            );
            return Vec::new();
        }
        let sucesso = format!("{} reiniciado: {mudanca}", projeto.nome);
        vec![self.reiniciar_local(projeto, mudanca.to_string(), sucesso)]
    }

    pub(super) fn local_concluido(&mut self, id: &Identificador, deu_certo: bool) {
        if let Some(local) = self.locais.get_mut(id).filter(|_| !deu_certo) {
            local.sinalizar(Sinal::ParadaFalhou);
        }
    }
}
