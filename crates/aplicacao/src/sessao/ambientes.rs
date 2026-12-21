//! A parte da sessão que cuida dos ambientes: os programas que rodam juntos e o que passa
//! entre eles.

use ppgs_dominio::{Ambiente, Estado, Falha, Identificador, Lugar, Requisicao, Sandbox, Troca};

use super::{Aba, Ocupa, Sessao, Tom};
use crate::comandos::IdComando;
use crate::eventos::Efeito;
use crate::logs::FonteDeLog;
use crate::portas::RegistroDoAmbiente;
use crate::trafego::Trafego;

/// O que se sabe de um ambiente agora.
#[derive(Clone, Debug, Default)]
pub struct EstadoDoAmbiente {
    pub registro: RegistroDoAmbiente,
    pub trafego: Trafego,
    /// O programa cujo log está em questão.
    programa: Option<Identificador>,
    /// Onde o usuário quer rodá-lo da próxima vez.
    escolhido: Option<Lugar>,
    /// A marca da última requisição avulsa, para a tela a mostrar quando ela aparecer.
    pub enviada: Option<u64>,
}

impl Sessao {
    pub fn ambientes(&self) -> &[Ambiente] {
        &self.ambientes
    }

    pub fn ambiente(&self, id: &Identificador) -> Option<&Ambiente> {
        self.ambientes.iter().find(|a| &a.id == id)
    }

    /// O ambiente da aba ativa, se ela for de um.
    pub fn ambiente_ativo(&self) -> Option<&Ambiente> {
        match self.ativo.as_ref()? {
            Aba::Ambiente(id) => self.ambiente(id),
            _ => None,
        }
    }

    pub fn estado_do_ambiente(&self, id: &Identificador) -> Option<&EstadoDoAmbiente> {
        self.estados_dos_ambientes.get(id)
    }

    /// Como o ambiente está, contando a tarefa em andamento.
    pub fn situacao_do_ambiente(&self, id: &Identificador) -> Estado {
        if self.tarefa_em(&Ocupa::Ambiente(id.clone())).is_some() {
            return Estado::Criando;
        }
        self.estado_do_ambiente(id).map_or(Estado::Parada, |e| e.registro.estado())
    }

    /// O endereço que o ambiente abre no navegador: o do primeiro serviço que tem um.
    pub fn endereco_do_ambiente(&self) -> Option<(&Identificador, String)> {
        self.ambiente_ativo()?.servicos.iter().find_map(|s| Some((&s.nome, s.endereco(self.projeto(&s.projeto)?)?)))
    }

    /// Se este sandbox é onde um ambiente conhecido roda isolado.
    pub fn do_ambiente(&self, sandbox: &Sandbox) -> bool {
        sandbox.projeto.is_none() && self.ambiente(&sandbox.id).is_some()
    }

    /// Onde o ambiente roda, ou vai rodar.
    pub fn lugar_do_ambiente(&self, id: &Identificador) -> Lugar {
        let Some(estado) = self.estado_do_ambiente(id) else { return Lugar::default() };
        let escolhido = estado.escolhido.filter(|_| !estado.registro.algo_roda());
        escolhido.unwrap_or(estado.registro.lugar)
    }

    pub fn escolher_lugar(&mut self, lugar: Lugar) {
        if let Some(ambiente) = self.ambiente_ativo().map(|a| a.id.clone()) {
            self.estados_dos_ambientes.entry(ambiente).or_default().escolhido = Some(lugar);
        }
    }

    /// Larga os logs dos programas: ao começar de novo, eles são outros.
    fn largar_logs_do_ambiente(&mut self, id: &Identificador) -> Vec<Efeito> {
        let deles = |fonte: &&FonteDeLog| matches!(fonte, FonteDeLog::Servico { ambiente, .. } if ambiente == id);
        let fontes: Vec<_> = self.seguindo.iter().filter(deles).cloned().collect();
        for fonte in &fontes {
            self.seguindo.remove(fonte);
            self.logs.remove(fonte);
        }
        fontes.into_iter().map(Efeito::DeixarDeSeguir).collect()
    }

    pub(super) fn ambiente_concluido(&mut self, id: &Identificador) -> Vec<Efeito> {
        self.largar_logs_do_ambiente(id)
    }

    /// Abre (ou volta para) a aba de um ambiente.
    pub fn abrir_ambiente(&mut self, id: &Identificador) -> Vec<Efeito> {
        if self.ambiente(id).is_none() {
            return Vec::new();
        }
        self.selecionada = None;
        self.ativar(Aba::Ambiente(id.clone()));
        if self.trafegos_seguidos.insert(id.clone()) {
            return vec![Efeito::SeguirTrafego(id.clone())];
        }
        Vec::new()
    }

    /// O programa do ambiente aberto cujo log se vê: o escolhido ou o primeiro serviço.
    pub fn programa_escolhido(&self) -> Option<&Identificador> {
        let ambiente = self.ambiente_ativo()?;
        let escolhido = self.estado_do_ambiente(&ambiente.id).and_then(|e| e.programa.as_ref());
        escolhido.or_else(|| ambiente.servicos.first().map(|s| &s.nome))
    }

    pub fn escolher_programa(&mut self, programa: Identificador) {
        if let Some(ambiente) = self.ambiente_ativo().map(|a| a.id.clone()) {
            self.estados_dos_ambientes.entry(ambiente).or_default().programa = Some(programa);
        }
    }

    /// Garante que o log do programa escolhido esteja chegando.
    pub fn seguir_log_do_programa(&mut self) -> Vec<Efeito> {
        match self.fonte() {
            Some(fonte @ FonteDeLog::Servico { .. }) => self.seguir(fonte).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn motivo_do_ambiente(&self, id: IdComando) -> Option<String> {
        let Some(ambiente) = self.ambiente_ativo() else { return Some("Abra um ambiente primeiro".into()) };
        if let Some(tarefa) = self.tarefa_em(&Ocupa::Ambiente(ambiente.id.clone())) {
            return Some(format!("Aguarde: {}", tarefa.titulo));
        }
        let vazio = EstadoDoAmbiente::default();
        let EstadoDoAmbiente { registro, trafego, .. } = self.estado_do_ambiente(&ambiente.id).unwrap_or(&vazio);
        let motivo = match id {
            IdComando::IniciarAmbiente if registro.estado() == Estado::Executando => "O ambiente já está rodando",
            IdComando::IniciarAmbiente if self.lugar_do_ambiente(&ambiente.id) == Lugar::Isolado => {
                return self.sem_motor().map(|motivo| format!("{motivo}. Sem ele, escolha \"Nesta máquina\""));
            }
            IdComando::PararAmbiente if !registro.algo_roda() => "O ambiente está parado",
            IdComando::AbrirAmbiente => match self.endereco_do_ambiente() {
                None => "Nenhum projeto deste ambiente abre no navegador",
                Some((servico, _)) if !registro.roda(servico) => "Inicie o ambiente primeiro",
                Some(_) => return None,
            },
            IdComando::EnviarRequisicao if !registro.escuta_roda() => "Inicie o ambiente primeiro",
            IdComando::ApagarTrafego if trafego.trocas().is_empty() => "Nada foi gravado ainda",
            _ => return None,
        };
        Some(motivo.into())
    }

    pub(super) fn executar_no_ambiente(&mut self, id: IdComando) -> Vec<Efeito> {
        let Some(ambiente) = self.ambiente_ativo().cloned() else { return Vec::new() };
        let ocupa = Some(Ocupa::Ambiente(ambiente.id.clone()));
        match id {
            IdComando::IniciarAmbiente => {
                let lugar = self.lugar_do_ambiente(&ambiente.id);
                let projetos = ambiente.servicos.iter().filter_map(|s| self.projeto(&s.projeto).cloned()).collect();
                let (titulo, sucesso) = (format!("Iniciando {}", ambiente.nome), format!("{} no ar", ambiente.nome));
                let tarefa = self.nova_tarefa(titulo, sucesso, ocupa);
                vec![Efeito::IniciarAmbiente { tarefa, lugar, ambiente: Box::new(ambiente), projetos }]
            }
            IdComando::PararAmbiente => {
                let (titulo, sucesso) = (format!("Parando {}", ambiente.nome), format!("{} parado", ambiente.nome));
                let tarefa = self.nova_tarefa(titulo, sucesso, ocupa);
                vec![Efeito::PararAmbiente { tarefa, ambiente: Box::new(ambiente) }]
            }
            IdComando::ApagarTrafego => {
                if let Some(estado) = self.estados_dos_ambientes.get_mut(&ambiente.id) {
                    estado.trafego.limpar();
                }
                vec![Efeito::ApagarTrafego(ambiente.id)]
            }
            _ => Vec::new(),
        }
    }

    /// Passa a provocar uma falha no ambiente aberto, ou nenhuma.
    pub fn provocar(&mut self, falha: Option<Falha>) -> Vec<Efeito> {
        let Some(ambiente) = self.ambiente_ativo().map(|a| a.id.clone()) else { return Vec::new() };
        if let Some(estado) = self.estados_dos_ambientes.get_mut(&ambiente) {
            estado.registro.falha = falha;
        }
        vec![Efeito::Provocar { ambiente, falha }]
    }

    /// Por que uma requisição não pode ser enviada agora.
    pub fn motivo_para_nao_enviar(&self, requisicao: &Requisicao) -> Option<String> {
        let sem_ligacao = || self.ambiente_ativo()?.ligacao(&requisicao.de, requisicao.para.as_ref()).err();
        let motivo = self.motivo_desabilitado(IdComando::EnviarRequisicao);
        motivo.or_else(sem_ligacao).or_else(|| requisicao.conferir().err())
    }

    /// Faz uma requisição no lugar de um programa do ambiente aberto.
    pub fn enviar_requisicao(&mut self, requisicao: Requisicao) -> Vec<Efeito> {
        if let Some(motivo) = self.motivo_para_nao_enviar(&requisicao) {
            self.avisar(Tom::Erro, motivo);
            return Vec::new();
        }
        let Some(ambiente) = self.ambiente_ativo().cloned() else { return Vec::new() };
        let titulo = format!("Enviando {} {}", requisicao.metodo, requisicao.caminho);
        let tarefa = self.nova_tarefa(titulo, "Requisição enviada".into(), None);
        vec![Efeito::EnviarRequisicao { tarefa, ambiente: Box::new(ambiente), requisicao }]
    }

    pub(super) fn requisicao_enviada(&mut self, ambiente: &Identificador, marca: u64) {
        self.estados_dos_ambientes.entry(ambiente.clone()).or_default().enviada = Some(marca);
    }

    pub(super) fn ambientes_carregados(&mut self, lidos: Vec<Ambiente>) -> Vec<Efeito> {
        self.ambientes = lidos;
        for ambiente in &self.ambientes {
            if let Some(estado) = self.estados_dos_ambientes.get_mut(&ambiente.id) {
                estado.trafego.conferir(ambiente);
            }
        }
        let sumidas: Vec<_> = self
            .abertos
            .iter()
            .filter(|aba| matches!(aba, Aba::Ambiente(id) if self.ambiente(id).is_none()))
            .cloned()
            .collect();
        sumidas.iter().for_each(|aba| self.fechar(aba));
        vec![Efeito::VigiarAmbientes(self.ambientes.clone())]
    }

    pub(super) fn ambiente_visto(&mut self, id: &Identificador, registro: RegistroDoAmbiente) {
        let ocupado = self.tarefa_em(&Ocupa::Ambiente(id.clone())).is_some();
        let estado = self.estados_dos_ambientes.entry(id.clone()).or_default();
        let antes = std::mem::replace(&mut estado.registro, registro);
        if ocupado {
            return;
        }
        let mut quedas = Vec::new();
        for (servico, visto) in &estado.registro.programas {
            if let Estado::Falhou { codigo } = visto
                && antes.roda(servico)
            {
                quedas.push(format!("{servico} caiu com código {codigo}. Veja o log dele no modo Logs."));
            }
        }
        quedas.into_iter().for_each(|queda| self.avisar(Tom::Erro, queda));
    }

    pub(super) fn troca_vista(&mut self, ambiente: &Identificador, troca: Troca) {
        let conferencia = self.ambiente(ambiente).map(|a| a.conferir_troca(&troca)).unwrap_or_default();
        self.estados_dos_ambientes.entry(ambiente.clone()).or_default().trafego.receber(troca, conferencia);
    }
}
