use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use crate::texto::preencher;
use crate::{Cenario, Conferencia, Contrato, Identificador, Projeto, Requisicao, Troca};

/// Projetos que rodam juntos para conversar entre si, com uma escuta em cada ligação.
/// É sempre de teste: os dados são dele, e nada aqui alcança um servidor de verdade.
#[derive(Clone, Debug, PartialEq)]
pub struct Ambiente {
    pub id: Identificador,
    pub nome: String,
    pub descricao: String,
    pub servicos: Vec<Servico>,
    pub ligacoes: Vec<Ligacao>,
    /// O combinado para cada rota.
    pub contratos: Vec<Contrato>,
}

/// Um programa de um projeto dentro de um ambiente. O mesmo projeto pode ter mais de um.
#[derive(Clone, Debug, PartialEq)]
pub struct Servico {
    /// Como ele se chama no ambiente; em geral, o id do projeto.
    pub nome: Identificador,
    pub projeto: Identificador,
    /// O que rodar no lugar do comando do projeto.
    pub comando: Option<Comandos>,
    /// O serviço com quem divide a pasta de dados. Sem ele, a pasta é só deste.
    pub dados_de: Option<Identificador>,
    /// Com o que a pasta de dados começa: caminho dentro dela e conteúdo.
    pub arquivos: Vec<(PathBuf, String)>,
    /// O que muda nas variáveis do projeto. Pode usar [`Valores`] entre `${` e `}`.
    pub ambiente: BTreeMap<String, String>,
}

/// Um comando para cada [`Lugar`]: o Python de um container não é o desta máquina.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comandos {
    pub isolado: Vec<String>,
    pub maquina: Vec<String>,
}

impl Servico {
    /// Um projeto como ele é, com dados só dele.
    pub fn novo(projeto: Identificador) -> Self {
        Self {
            nome: projeto.clone(),
            projeto,
            comando: None,
            dados_de: None,
            arquivos: Vec::new(),
            ambiente: BTreeMap::new(),
        }
    }

    /// De quem é a pasta de dados que ele usa.
    pub fn dono_dos_dados(&self) -> &Identificador {
        self.dados_de.as_ref().unwrap_or(&self.nome)
    }

    /// A porta que o navegador abre. É a do comando do projeto: outro comando não a atende.
    pub fn porta(&self, projeto: &Projeto) -> Option<u16> {
        projeto.local.as_ref().filter(|_| self.comando.is_none())?.porta
    }

    /// O que o navegador abre.
    pub fn endereco(&self, projeto: &Projeto) -> Option<String> {
        self.porta(projeto).and_then(|_| projeto.local.as_ref()?.endereco())
    }
}

/// Por onde um serviço fala com outro. Uma por par: assim se sabe quem falou sem
/// precisar adivinhar pelo conteúdo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ligacao {
    pub de: Identificador,
    pub para: Identificador,
    /// Onde a escuta atende.
    pub porta: u16,
    pub destino: Destino,
    /// O caminho que só responde bem quando o destino está pronto para o resto.
    pub pronto: Option<String>,
}

impl Ligacao {
    /// A pergunta que diz se o destino já atende.
    pub fn consulta_de_prontidao(&self) -> Option<Requisicao> {
        Some(Requisicao {
            de: self.de.clone(),
            para: Some(self.para.clone()),
            metodo: "GET".into(),
            caminho: self.pronto.clone()?,
            cabecalhos: Vec::new(),
            corpo: String::new(),
        })
    }
}

/// Para onde a escuta repassa. Só existe destino nesta máquina: um ambiente de teste que
/// alcançasse a pizzaria de verdade mandaria para ela pedidos inventados.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destino {
    /// Um serviço do ambiente, na porta em que ele atende.
    Servico { nome: Identificador, porta: u16 },
    /// Algo que já roda nesta máquina.
    Porta(u16),
}

/// Onde os programas de um ambiente rodam.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lugar {
    /// Cada um em um container, numa rede que só alcança a escuta.
    #[default]
    Isolado,
    /// Direto nesta máquina, com as janelas deles.
    Maquina,
}

impl Lugar {
    pub const TODOS: [Self; 2] = [Self::Isolado, Self::Maquina];

    /// O nome estável, para o disco.
    pub fn nome(self) -> &'static str {
        match self {
            Self::Isolado => "isolado",
            Self::Maquina => "maquina",
        }
    }

    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Isolado => "Isolado",
            Self::Maquina => "Nesta máquina",
        }
    }
}

/// O que preenche as variáveis de um serviço.
#[derive(Clone, Copy, Debug)]
pub struct Valores<'a> {
    /// `${segredo}`: a senha entre os serviços, sorteada para cada ambiente.
    pub segredo: &'a str,
    /// `${dados}`: a pasta de dados do serviço, neste ambiente. Num container, é a que
    /// o projeto diz.
    pub dados: &'a Path,
    /// O endereço em que os programas acham a escuta.
    pub escuta: Ipv4Addr,
}

impl Ambiente {
    /// O nome que a escuta ocupa entre os programas do ambiente.
    pub const ESCUTA: &'static str = "escuta";

    /// Se a descrição fecha: portas, ligações e variáveis.
    pub fn conferir(&self) -> Result<(), String> {
        if self.servicos.is_empty() {
            return Err("diga ao menos um [[servico]]".into());
        }
        if self.ligacoes.is_empty() {
            return Err("diga ao menos uma [[ligacao]]: é por ela que se vê a conversa".into());
        }
        if Cenario::e_palco(&self.id) {
            return Err(format!("o id {} é reservado aos cenários de teste", self.id));
        }
        let mut vistos = Vec::new();
        for servico in &self.servicos {
            if vistos.contains(&&servico.nome) || servico.nome.como_str() == Self::ESCUTA {
                return Err(format!("o serviço {} está repetido ou tem nome reservado", servico.nome));
            }
            vistos.push(&servico.nome);
        }
        for servico in &self.servicos {
            let tem_dados = |dono: &Identificador| self.servico(dono).is_some_and(|d| d.dados_de.is_none());
            if let Some(dono) = servico.dados_de.as_ref().filter(|dono| !tem_dados(dono)) {
                return Err(format!(
                    "{} usa os dados de {dono}, que não é um serviço com dados próprios",
                    servico.nome
                ));
            }
        }
        let mut portas = Vec::new();
        for ligacao in &self.ligacoes {
            if !vistos.contains(&&ligacao.de) {
                return Err(format!("a ligação de {} não sai de nenhum serviço", ligacao.de));
            }
            if portas.contains(&ligacao.porta) || ligacao.destino == Destino::Porta(ligacao.porta) {
                return Err(format!("a porta {} está em mais de um lugar", ligacao.porta));
            }
            portas.push(ligacao.porta);
            if let Some(consulta) = ligacao.consulta_de_prontidao() {
                consulta.conferir()?;
            }
            if let Destino::Servico { nome, .. } = &ligacao.destino
                && (!vistos.contains(&nome) || *nome == ligacao.de)
            {
                return Err(format!("a ligação de {} não chega a outro serviço: {nome}", ligacao.de));
            }
        }
        let valores = Valores { segredo: "", dados: Path::new("/"), escuta: Ipv4Addr::LOCALHOST };
        self.servicos.iter().try_for_each(|s| self.variaveis(s, valores).map(drop))
    }

    pub fn servico(&self, nome: &Identificador) -> Option<&Servico> {
        self.servicos.iter().find(|s| s.nome == *nome)
    }

    /// Se uma troca é como o combinado.
    pub fn conferir_troca(&self, troca: &Troca) -> Conferencia {
        let contrato = self.contratos.iter().find(|c| c.fala_de(&troca.metodo, &troca.caminho));
        contrato.map(|c| c.conferir(troca)).unwrap_or_default()
    }

    /// Por onde um programa fala: com quem se disser, ou com o único que houver.
    pub fn ligacao(&self, de: &Identificador, para: Option<&Identificador>) -> Result<&Ligacao, String> {
        let mut daqui = self.ligacoes.iter().filter(|l| l.de == *de && para.is_none_or(|p| l.para == *p));
        match (daqui.next(), daqui.next()) {
            (Some(unica), None) => Ok(unica),
            (Some(_), Some(_)) => Err(format!("{de} fala com mais de um programa; diga com qual")),
            (None, _) => {
                Err(format!("{de} não fala com {} neste ambiente", para.map_or("ninguém", Identificador::como_str)))
            }
        }
    }

    fn variaveis(&self, servico: &Servico, valores: Valores<'_>) -> Result<BTreeMap<String, String>, String> {
        let achar = |nome: &str| match nome.split_once(':') {
            Some(("escuta", para)) => {
                let ligacao = self.ligacoes.iter().find(|l| l.de == servico.nome && l.para.como_str() == para);
                ligacao.map(|l| format!("http://{}:{}", valores.escuta, l.porta))
            }
            None if nome == "segredo" => Some(valores.segredo.to_owned()),
            None if nome == "dados" => Some(valores.dados.display().to_string()),
            _ => None,
        };
        let preencher = |(nome, texto): (&String, &String)| {
            preencher(texto, &achar).map(|v| (nome.clone(), v)).map_err(|e| format!("{}, {nome}: {e}", servico.nome))
        };
        servico.ambiente.iter().map(preencher).collect()
    }

    /// O projeto como ele roda dentro do ambiente.
    pub fn adaptar(
        &self,
        servico: &Servico,
        projeto: &Projeto,
        lugar: Lugar,
        valores: Valores<'_>,
    ) -> Result<Projeto, String> {
        let mut projeto = projeto.clone();
        match lugar {
            Lugar::Maquina => {
                let local = projeto.local.as_mut().ok_or_else(|| format!("{} não tem [local]", projeto.nome))?;
                local.ambiente.extend(self.variaveis(servico, valores)?);
                if let Some(comando) = &servico.comando {
                    local.comando.clone_from(&comando.maquina);
                    local.porta = None;
                }
            }
            Lugar::Isolado => {
                let dados = projeto.execucao.pasta_dados.clone();
                let variaveis = self.variaveis(servico, Valores { dados: Path::new(&dados), ..valores })?;
                projeto.execucao.ambiente.extend(variaveis);
                if let Some(comando) = &servico.comando {
                    projeto.execucao.comando.clone_from(&comando.isolado);
                }
            }
        }
        Ok(projeto)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn id(texto: &str) -> Identificador {
        Identificador::novo(texto).unwrap()
    }

    fn ambiente(variavel: &str) -> Ambiente {
        let servico = |nome: &str| Servico {
            ambiente: BTreeMap::from([("URL".into(), variavel.into())]),
            ..Servico::novo(id(nome))
        };
        let ligacao = |de: &str, porta| Ligacao {
            de: id(de),
            para: id("servidor"),
            porta,
            destino: Destino::Porta(1),
            pronto: None,
        };
        Ambiente {
            id: id("teste"),
            nome: "Teste".into(),
            descricao: String::new(),
            servicos: vec![servico("site"), servico("caixa")],
            ligacoes: vec![ligacao("site", 8787), ligacao("caixa", 8788)],
            contratos: Vec::new(),
        }
    }

    #[test]
    fn cada_servico_recebe_o_endereco_da_propria_escuta() {
        let ambiente = ambiente("${escuta:servidor}/api?t=${segredo}&d=${dados}");
        ambiente.conferir().unwrap();
        let valores = Valores { segredo: "abc", dados: Path::new("/d"), escuta: Ipv4Addr::new(172, 18, 0, 1) };
        let urls: Vec<_> =
            ambiente.servicos.iter().map(|s| ambiente.variaveis(s, valores).unwrap()["URL"].clone()).collect();
        assert_eq!(urls, ["http://172.18.0.1:8787/api?t=abc&d=/d", "http://172.18.0.1:8788/api?t=abc&d=/d"]);
    }

    #[test]
    fn uma_descricao_que_nao_fecha_e_recusada() {
        for ruim in ["${escuta:outro}", "${nada}", "${segredo"] {
            assert!(ambiente(ruim).conferir().is_err(), "{ruim}");
        }
        let mut repetida = ambiente("");
        repetida.ligacoes[1].porta = 8787;
        assert!(repetida.conferir().is_err());
        let mut em_circulo = ambiente("");
        em_circulo.ligacoes[0].destino = Destino::Porta(8787);
        assert!(em_circulo.conferir().is_err());
        let mut solta = ambiente("");
        solta.servicos.pop();
        assert!(solta.conferir().is_err());
    }

    #[test]
    fn um_servico_recebe_por_outro_e_divide_os_dados_so_com_quem_existe() {
        let com = |dados_de: &str, destino: &str| {
            let mut ambiente = ambiente("");
            ambiente.servicos.push(Servico { dados_de: Some(id(dados_de)), ..Servico::novo(id("receptor")) });
            ambiente.ligacoes[0].destino = Destino::Servico { nome: id(destino), porta: 8791 };
            ambiente.conferir()
        };
        assert_eq!(com("caixa", "receptor"), Ok(()));
        for (dados_de, destino) in
            [("outro", "receptor"), ("receptor", "receptor"), ("caixa", "outro"), ("caixa", "site")]
        {
            assert!(com(dados_de, destino).is_err(), "{dados_de}, {destino}");
        }
    }
}
