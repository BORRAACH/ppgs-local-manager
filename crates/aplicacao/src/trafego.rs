//! O que passou pela escuta de um ambiente, e o caminho de cada pedido dentro disso.

use std::collections::{BTreeMap, VecDeque};

use ppgs_dominio::{Ambiente, Conferencia, Falha, Identificador, Troca};
use serde_json::Value;

/// Um pedido ou uma reserva que o site enviou e o receptor guardou. Daí em diante não há
/// mais requisições: quem continua é o atendente, no PPGS System. Os tempos são os números
/// das trocas: microssegundos desde 1970.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvioSeguido {
    pub codigo: String,
    pub cliente: String,
    pub reserva: bool,
    pub recebido: u64,
    /// Quando o site soube o código. `None` se a resposta se perdeu.
    pub sabido: Option<u64>,
    /// Quantas vezes o site o enviou; a chave igual faz dele um só.
    pub vezes: usize,
}

impl EnvioSeguido {
    pub fn situacao(&self) -> &'static str {
        if self.sabido.is_some() { "Chegou" } else { "Chegou, sem o site saber" }
    }

    pub fn especie(&self) -> &'static str {
        if self.reserva { "Reserva" } else { "Pedido" }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Trafego {
    trocas: VecDeque<Troca>,
    /// O que se concluiu de cada troca, pelo número dela.
    conferidas: BTreeMap<u64, Conferencia>,
    envios: Vec<EnvioSeguido>,
    recebidas: u64,
}

fn caminho(troca: &Troca) -> &str {
    troca.caminho.split('?').next().unwrap_or_default()
}

/// Uma consulta ao cardápio que deu certo, ou a pergunta que o navegador faz antes de enviar:
/// acontecem o tempo todo e escondem o resto.
pub fn rotineira(troca: &Troca) -> bool {
    let consulta = || troca.metodo == "GET" && caminho(troca) == "/api/loja" && troca.deu_certo();
    troca.metodo == "OPTIONS" || consulta()
}

/// O corpo arrumado para ler, se for JSON; senão, como veio.
pub fn arrumar(corpo: &str) -> String {
    let lido = serde_json::from_str::<Value>(corpo).ok();
    lido.and_then(|v| serde_json::to_string_pretty(&v).ok()).unwrap_or_else(|| corpo.to_owned())
}

impl Trafego {
    pub const CAPACIDADE: usize = 2_000;

    pub fn trocas(&self) -> &VecDeque<Troca> {
        &self.trocas
    }

    /// Os pedidos e as reservas, do mais novo para o mais antigo.
    pub fn envios(&self) -> impl Iterator<Item = &EnvioSeguido> {
        self.envios.iter().rev()
    }

    /// Quantas trocas chegaram desde o começo; muda sempre que algo novo chega.
    pub fn recebidas(&self) -> u64 {
        self.recebidas
    }

    pub fn troca(&self, numero: u64) -> Option<&Troca> {
        self.trocas.iter().find(|t| t.numero == numero)
    }

    /// Se a troca cumpre o contrato da rota dela.
    pub fn conferencia(&self, numero: u64) -> &Conferencia {
        self.conferidas.get(&numero).unwrap_or(&Conferencia::SemContrato)
    }

    /// Confere tudo de novo: os contratos podem ter mudado.
    pub fn conferir(&mut self, ambiente: &Ambiente) {
        self.conferidas = self.trocas.iter().map(|t| (t.numero, ambiente.conferir_troca(t))).collect();
    }

    pub fn limpar(&mut self) {
        self.trocas.clear();
        self.conferidas.clear();
        self.envios.clear();
    }

    pub fn receber(&mut self, troca: Troca, conferencia: Conferencia) {
        self.conferidas.insert(troca.numero, conferencia);
        self.seguir(&troca);
        self.recebidas += 1;
        // Uma troca demorada é gravada depois de outras que começaram mais tarde.
        let posicao = self.trocas.iter().rposition(|t| t.numero < troca.numero).map_or(0, |p| p + 1);
        self.trocas.insert(posicao, troca);
        if self.trocas.len() > Self::CAPACIDADE
            && let Some(velha) = self.trocas.pop_front()
        {
            self.conferidas.remove(&velha.numero);
        }
    }

    /// Reconhece pela rota um pedido ou uma reserva que o receptor guardou.
    fn seguir(&mut self, troca: &Troca) {
        let reserva = match (troca.metodo.as_str(), caminho(troca)) {
            ("POST", "/api/pedidos") => false,
            ("POST", "/api/reservas") => true,
            _ => return,
        };
        let Some(resposta) = troca.resposta.as_ref().ok().filter(|r| r.codigo < 300) else { return };
        let ler = |corpo: &str| serde_json::from_str::<Value>(corpo).unwrap_or_default();
        let resposta = ler(&resposta.mensagem.corpo);
        let Some(codigo) = resposta.get("codigo").and_then(Value::as_str) else { return };
        let sabido = (troca.falha != Some(Falha::RespostaPerdida)).then_some(troca.numero);
        if let Some(envio) = self.envios.iter_mut().find(|e| e.codigo == codigo) {
            envio.vezes += 1;
            envio.sabido = envio.sabido.or(sabido);
            return;
        }
        let pedido = ler(&troca.pedido.corpo);
        self.envios.push(EnvioSeguido {
            codigo: codigo.to_owned(),
            cliente: pedido.pointer("/cliente/nome").and_then(Value::as_str).unwrap_or_default().to_owned(),
            reserva,
            recebido: troca.numero,
            sabido,
            vezes: 1,
        });
    }
}

/// `site → receptor`, para listas e para a CLI.
pub fn entre(de: &Identificador, para: &Identificador) -> String {
    format!("{de} → {para}")
}

/// O código da resposta, ou por que ela não veio, em poucas palavras.
pub fn desfecho(troca: &Troca) -> String {
    match &troca.resposta {
        Ok(r) if troca.falha == Some(Falha::RespostaPerdida) => format!("{} (perdida)", r.codigo),
        Ok(r) => r.codigo.to_string(),
        Err(_) => "sem resposta".into(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::falsos::troca;

    #[test]
    fn um_envio_repetido_continua_um_so_e_se_sabe_quando_a_resposta_chegou() {
        let mut trafego = Trafego::default();
        let site = r#"{"cliente":{"nome":"Ana"}}"#;
        let codigo = r#"{"codigo":"AB2CD"}"#;
        let perdida =
            Troca { falha: Some(Falha::RespostaPerdida), ..troca(1, "POST", "/api/pedidos", site, 201, codigo) };
        trafego.receber(perdida, Conferencia::SemContrato);
        assert_eq!(trafego.envios().next().unwrap().situacao(), "Chegou, sem o site saber");
        trafego.receber(troca(2, "POST", "/api/pedidos", site, 200, codigo), Conferencia::SemContrato);
        let reserva = troca(3, "POST", "/api/reservas", site, 201, r#"{"codigo":"R2345"}"#);
        trafego.receber(reserva, Conferencia::SemContrato);
        let [reserva, pedido] = trafego.envios().collect::<Vec<_>>()[..] else { panic!("um de cada") };
        assert_eq!((reserva.especie(), reserva.situacao()), ("Reserva", "Chegou"));
        assert_eq!((pedido.cliente.as_str(), pedido.situacao(), pedido.vezes), ("Ana", "Chegou", 2));
        assert_eq!((pedido.recebido, pedido.sabido), (1, Some(2)));
    }

    #[test]
    fn o_recusado_nao_conta_como_envio_e_as_trocas_ficam_na_ordem_em_que_comecaram() {
        let mut trafego = Trafego::default();
        trafego
            .receber(troca(5, "POST", "/api/pedidos", "{}", 400, r#"{"erro":"contrato"}"#), Conferencia::SemContrato);
        trafego.receber(troca(2, "POST", "/api/pedidos", "", 200, "isto não é JSON"), Conferencia::SemContrato);
        assert_eq!(trafego.envios().count(), 0);
        let numeros: Vec<_> = trafego.trocas().iter().map(|t| t.numero).collect();
        assert_eq!(numeros, [2, 5]);
    }
}
