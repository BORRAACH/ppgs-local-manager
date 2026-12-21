//! Um cenário de teste: o que pôr de pé e os passos, em ordem, até o primeiro que falhar.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::texto::preencher;
use crate::{Falha, Identificador, Rede, Requisicao};

#[derive(Clone, Debug, PartialEq)]
pub struct Cenario {
    /// O nome do arquivo, sem a extensão.
    pub id: Identificador,
    pub nome: String,
    pub palco: Palco,
    /// Deixar tudo como terminou, e não só quando falhar.
    pub manter: bool,
    pub passos: Vec<Passo>,
}

/// Onde os passos acontecem. É sempre novo e só do cenário, e nunca alcança a rede de
/// verdade sem que ele peça.
#[derive(Clone, Debug, PartialEq)]
pub enum Palco {
    /// Os programas de um ambiente, em containers.
    Ambiente(Identificador),
    /// Instâncias iguais de um projeto.
    Sandbox { projeto: Identificador, instancias: usize, rede: Rede },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Passo {
    pub nome: String,
    pub acao: Acao,
    pub limite: Duration,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    Iniciar(Identificador),
    Parar(Identificador),
    Reiniciar(Identificador),
    /// O texto aparece no log, desde o começo do cenário; sem `em`, no de todos.
    EsperarLog {
        texto: String,
        em: Option<Identificador>,
    },
    /// Um comando dentro de um dos programas, que precisa terminar com código 0.
    Executar {
        comando: Vec<String>,
        em: Identificador,
        saida_contem: Option<String>,
    },
    ProvocarFalha(Option<Falha>),
    /// O gerenciador faz a requisição no lugar do programa `de`.
    Requisitar {
        requisicao: Requisicao,
        espera: Espera,
    },
    /// Um dos programas faz a requisição. Cada uma serve a um passo só.
    EsperarRequisicao {
        de: Option<Identificador>,
        metodo: String,
        caminho: String,
        espera: Espera,
    },
}

/// O que se espera de uma requisição e da resposta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Espera {
    pub codigo: Option<u16>,
    /// Quem perguntou fica sem resposta.
    pub sem_resposta: bool,
    /// Um trecho da resposta.
    pub resposta_contem: Option<String>,
    /// As mensagens cumprem o contrato da rota, se houver um.
    pub no_contrato: bool,
    /// Guarda partes da resposta para os próximos passos: o nome e o JSON Pointer dela.
    pub guardar: BTreeMap<String, String>,
}

impl Default for Espera {
    fn default() -> Self {
        Self { codigo: None, sem_resposta: false, resposta_contem: None, no_contrato: true, guardar: BTreeMap::new() }
    }
}

/// O que os passos anteriores guardaram.
pub type Guardados = BTreeMap<String, String>;

impl Cenario {
    /// Como começa o nome do que um cenário põe de pé.
    const PREFIXO: &'static str = "cenario-";
    /// O nome que já começa guardado, com o dia seguinte: uma reserva de data fixa venceria.
    pub const AMANHA: &'static str = "amanha";

    /// O nome do sandbox e dos dados dele.
    pub fn id_do_palco(&self) -> Result<Identificador, String> {
        Identificador::novo(format!("{}{}", Self::PREFIXO, self.id)).map_err(|e| e.to_string())
    }

    /// Se um sandbox com este nome é de um cenário.
    pub fn e_palco(sandbox: &Identificador) -> bool {
        // `cenario-1` pode ser o primeiro sandbox de um projeto chamado `cenario`.
        let resto = sandbox.como_str().strip_prefix(Self::PREFIXO);
        resto.is_some_and(|r| !r.chars().all(|c| c.is_ascii_digit()))
    }

    pub fn conferir(&self) -> Result<(), String> {
        if !Self::e_palco(&self.id_do_palco().map_err(|_| "o nome do arquivo é longo demais: use até 32 letras")?) {
            return Err("o nome do arquivo precisa ter alguma letra".into());
        }
        if self.passos.is_empty() {
            return Err("diga ao menos um [[passo]]".into());
        }
        let mut guardados = BTreeSet::from([Self::AMANHA]);
        for passo in &self.passos {
            passo.conferir(&self.palco, &guardados).map_err(|erro| format!("{}: {erro}", passo.nome))?;
            if let Some(espera) = passo.espera() {
                guardados.extend(espera.guardar.keys().map(String::as_str));
            }
        }
        Ok(())
    }
}

impl Passo {
    /// Quanto esperar quando o cenário não diz.
    pub const LIMITE: Duration = Duration::from_secs(30);

    pub fn espera(&self) -> Option<&Espera> {
        match &self.acao {
            Acao::Requisitar { espera, .. } | Acao::EsperarRequisicao { espera, .. } => Some(espera),
            _ => None,
        }
    }

    fn conferir(&self, palco: &Palco, guardados: &BTreeSet<&str>) -> Result<(), String> {
        let de_ambiente =
            matches!(self.acao, Acao::ProvocarFalha(_) | Acao::Requisitar { .. } | Acao::EsperarRequisicao { .. });
        if de_ambiente && matches!(palco, Palco::Sandbox { .. }) {
            return Err("requisições e falhas só existem em um cenário de ambiente".into());
        }
        if let Acao::Executar { comando, .. } = &self.acao
            && comando.is_empty()
        {
            return Err("diga o comando a executar".into());
        }
        if let Acao::Requisitar { requisicao, .. } = &self.acao {
            requisicao.conferir()?;
        }
        if let Some(espera) = self.espera() {
            if espera.sem_resposta && (espera.codigo.is_some() || !espera.guardar.is_empty()) {
                return Err("sem resposta, não há código nem o que guardar".into());
            }
            let reservados = [Requisicao::SEGREDO, Cenario::AMANHA];
            if let Some(nome) = reservados.into_iter().find(|nome| espera.guardar.contains_key(*nome)) {
                return Err(format!("{nome:?} é um nome reservado"));
            }
        }
        // Com qualquer valor: aqui só interessa se o nome existe.
        self.preencher_com(&|nome| guardados.contains(nome).then(String::new)).map(drop)
    }

    /// O mesmo passo com `${nome}` trocado pelo que foi guardado.
    pub fn preencher(&self, guardados: &Guardados) -> Result<Self, String> {
        self.preencher_com(&|nome| guardados.get(nome).cloned())
    }

    fn preencher_com(&self, achar: &dyn Fn(&str) -> Option<String>) -> Result<Self, String> {
        let mut passo = self.clone();
        let em = |texto: &mut String| preencher(texto, achar).map(|pronto| *texto = pronto);
        match &mut passo.acao {
            Acao::Iniciar(_) | Acao::Parar(_) | Acao::Reiniciar(_) | Acao::ProvocarFalha(_) => {}
            Acao::EsperarLog { texto, .. } => em(texto)?,
            Acao::Executar { comando, saida_contem, .. } => {
                comando.iter_mut().chain(saida_contem).try_for_each(em)?;
            }
            Acao::Requisitar { requisicao, espera } => {
                em(&mut requisicao.caminho)?;
                em(&mut requisicao.corpo)?;
                espera.resposta_contem.iter_mut().try_for_each(em)?;
            }
            Acao::EsperarRequisicao { caminho, espera, .. } => {
                em(caminho)?;
                espera.resposta_contem.iter_mut().try_for_each(em)?;
            }
        }
        Ok(passo)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn id(texto: &str) -> Identificador {
        Identificador::novo(texto).unwrap()
    }

    fn passo(acao: Acao) -> Passo {
        Passo { nome: "passo".into(), acao, limite: Duration::from_secs(1) }
    }

    fn cenario(palco: Palco, passos: Vec<Passo>) -> Cenario {
        Cenario { id: id("pedido"), nome: "Pedido".into(), palco, manter: false, passos }
    }

    fn envio() -> Passo {
        let requisicao = Requisicao {
            de: id("site"),
            para: None,
            metodo: "POST".into(),
            caminho: "/api/pedidos".into(),
            cabecalhos: Vec::new(),
            corpo: "{}".into(),
        };
        let guardar = BTreeMap::from([("codigo".to_owned(), "/codigo".to_owned())]);
        passo(Acao::Requisitar { requisicao, espera: Espera { guardar, ..Espera::default() } })
    }

    fn confirmacao() -> Passo {
        let caminho = "/api/pedidos/${codigo}/recibo".to_owned();
        passo(Acao::EsperarRequisicao { de: None, metodo: "POST".into(), caminho, espera: Espera::default() })
    }

    #[test]
    fn um_passo_usa_o_que_um_anterior_guardou() {
        let palco = Palco::Ambiente(id("a"));
        cenario(palco.clone(), vec![envio(), confirmacao()]).conferir().unwrap();
        let fora_de_ordem = cenario(palco, vec![confirmacao(), envio()]).conferir().unwrap_err();
        assert!(fora_de_ordem.contains("${codigo}"), "{fora_de_ordem}");
        let pronto = confirmacao().preencher(&BTreeMap::from([("codigo".into(), "AB2CD".into())])).unwrap();
        assert!(
            matches!(pronto.acao, Acao::EsperarRequisicao { caminho, .. } if caminho == "/api/pedidos/AB2CD/recibo")
        );
    }

    #[test]
    fn um_cenario_que_nao_tem_como_rodar_e_recusado() {
        let sandbox = Palco::Sandbox { projeto: id("app"), instancias: 1, rede: Rede::Isolada };
        assert!(cenario(sandbox, vec![envio()]).conferir().unwrap_err().contains("cenário de ambiente"));
        assert!(cenario(Palco::Ambiente(id("a")), Vec::new()).conferir().is_err());
        let mut numerico = cenario(Palco::Ambiente(id("a")), vec![envio()]);
        numerico.id = id("12");
        assert!(numerico.conferir().is_err(), "colidiria com os sandboxes de um projeto chamado cenario");
        assert!(!Cenario::e_palco(&id("cenario-12")) && !Cenario::e_palco(&id("app-1")));
    }
}
