//! A parte da sessão que cuida dos cenários de teste: quais há, qual roda e como terminaram.

use std::collections::BTreeMap;

use ppgs_dominio::{Cenario, Identificador, Palco};

use super::{Sessao, Tom};
use crate::cenarios::{Andamento, Relatorio, de_troca};
use crate::eventos::{Efeito, IdTarefa};

/// O que se sabe dos cenários.
#[derive(Debug, Default)]
pub struct Testes {
    pub(super) cenarios: Vec<Cenario>,
    relatorios: BTreeMap<Identificador, Relatorio>,
    rodando: Option<Rodando>,
}

/// Os cenários em andamento. Um de cada vez: eles sobem programas inteiros.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rodando {
    tarefa: IdTarefa,
    /// Os que ainda não terminaram; o primeiro é o que está rodando.
    pub fila: Vec<Identificador>,
    /// Como terminaram os outros desta vez.
    passaram: usize,
    falharam: usize,
    pub andamento: Option<Andamento>,
    pub interrompendo: bool,
}

impl Sessao {
    /// Os cenários da aba aberta: os do ambiente, ou os do projeto do sandbox.
    pub fn cenarios(&self) -> Vec<&Cenario> {
        let da_aba = |palco: &Palco| match palco {
            Palco::Ambiente(id) => self.ambiente_ativo().is_some_and(|a| a.id == *id),
            Palco::Sandbox { projeto, .. } => self.ativo().is_some_and(|s| s.projeto.as_ref() == Some(projeto)),
        };
        self.testes.cenarios.iter().filter(|c| da_aba(&c.palco)).collect()
    }

    /// Como o cenário terminou da última vez, desde que o gerenciador abriu.
    pub fn relatorio(&self, cenario: &Identificador) -> Option<&Relatorio> {
        self.testes.relatorios.get(cenario)
    }

    pub fn testando(&self) -> Option<&Rodando> {
        self.testes.rodando.as_ref()
    }

    /// Por que não dá para rodar um cenário agora.
    pub fn motivo_para_nao_testar(&self) -> Option<String> {
        let ocupado = || self.testando().is_some().then(|| "Espere os testes que estão rodando".to_owned());
        self.sem_motor().or_else(ocupado)
    }

    pub(super) fn motivo_do_teste(&self) -> Option<String> {
        let nenhum = || {
            let sem_aba = self.ambiente_ativo().is_none() && self.ativo().is_none();
            match (sem_aba, self.cenarios().is_empty()) {
                (true, _) => Some("Abra um ambiente ou um sandbox primeiro".to_owned()),
                (_, true) => Some("Nenhum cenário descrito aqui ainda".to_owned()),
                _ => None,
            }
        };
        nenhum().or_else(|| self.motivo_para_nao_testar())
    }

    pub(super) fn motivo_para_nao_interromper(&self) -> Option<String> {
        match self.testando() {
            None => Some("Nenhum teste está rodando".into()),
            Some(r) => r.interrompendo.then(|| "Já está parando: falta encerrar os programas".into()),
        }
    }

    /// Roda um cenário da aba, ou todos.
    pub fn testar(&mut self, so_este: Option<&Identificador>) -> Vec<Efeito> {
        if let Some(motivo) = self.motivo_do_teste() {
            self.avisar(Tom::Neutro, motivo);
            return Vec::new();
        }
        let escolhidos = self.cenarios().into_iter().filter(|c| so_este.is_none_or(|id| c.id == *id));
        let cenarios: Vec<Cenario> = escolhidos.cloned().collect();
        let titulo = match cenarios.as_slice() {
            [] => return Vec::new(),
            [um] => format!("Testando: {}", um.nome),
            varios => format!("Testando {} cenários", varios.len()),
        };
        let tarefa = self.nova_tarefa(titulo, String::new(), None);
        let fila: Vec<_> = cenarios.iter().map(|c| c.id.clone()).collect();
        for id in &fila {
            self.testes.relatorios.remove(id);
        }
        self.testes.rodando =
            Some(Rodando { tarefa, fila, passaram: 0, falharam: 0, andamento: None, interrompendo: false });
        let (projetos, ambientes) = (self.projetos.clone(), self.ambientes.clone());
        vec![Efeito::ExecutarCenarios { tarefa, cenarios, projetos, ambientes }]
    }

    pub(super) fn interromper_testes(&mut self) -> Vec<Efeito> {
        let Some(rodando) = &mut self.testes.rodando else { return Vec::new() };
        rodando.interrompendo = true;
        vec![Efeito::InterromperCenarios(rodando.tarefa)]
    }

    pub(super) fn cenario_andou(&mut self, andamento: Andamento) {
        if let Some(rodando) = &mut self.testes.rodando {
            rodando.andamento = Some(andamento);
        }
    }

    pub(super) fn cenario_terminou(&mut self, relatorio: Relatorio) {
        if let Some(rodando) = &mut self.testes.rodando {
            rodando.fila.retain(|id| *id != relatorio.cenario);
            rodando.andamento = None;
            if relatorio.passou() {
                rodando.passaram += 1;
            } else if !relatorio.interrompido {
                rodando.falharam += 1;
            }
        }
        self.testes.relatorios.insert(relatorio.cenario.clone(), relatorio);
    }

    /// Conta o resultado, se a tarefa que acabou for a dos testes.
    pub(super) fn testes_concluidos(&mut self, tarefa: IdTarefa) -> bool {
        let Some(fim) = self.testes.rodando.take_if(|r| r.tarefa == tarefa) else { return false };
        let total = fim.passaram + fim.falharam;
        let (tom, texto) = match (fim.interrompendo, fim.falharam) {
            (_, 1..) => {
                (Tom::Erro, format!("{} de {total} cenários não passaram. Veja o motivo em Testes.", fim.falharam))
            }
            (true, 0) => (Tom::Neutro, "Testes interrompidos".to_owned()),
            (false, 0) if total == 1 => (Tom::Sucesso, "O cenário passou".to_owned()),
            (false, 0) => (Tom::Sucesso, format!("Os {total} cenários passaram")),
        };
        self.avisar(tom, texto);
        true
    }

    /// Por que uma troca do ambiente aberto não pode virar teste com este nome.
    pub fn motivo_para_nao_criar_teste(&self, nome: &str, troca: u64) -> Option<String> {
        self.teste_de(nome, troca).err()
    }

    fn teste_de(&self, nome: &str, troca: u64) -> Result<Cenario, String> {
        let ambiente = self.ambiente_ativo().ok_or("Abra um ambiente primeiro")?;
        let trafego = self.estado_do_ambiente(&ambiente.id).map(|e| &e.trafego);
        let troca = trafego.and_then(|t| t.troca(troca)).ok_or("Esta requisição não está mais gravada")?;
        let cenario = de_troca(&ambiente.id, nome, troca)?;
        if self.testes.cenarios.iter().any(|c| c.id == cenario.id) {
            return Err(format!("Já existe um cenário chamado {}", cenario.id));
        }
        Ok(cenario)
    }

    pub fn criar_teste(&mut self, nome: &str, troca: u64) -> Vec<Efeito> {
        match self.teste_de(nome, troca) {
            Ok(cenario) => vec![Efeito::CriarCenario(Box::new(cenario))],
            Err(motivo) => {
                self.avisar(Tom::Erro, motivo);
                Vec::new()
            }
        }
    }
}
