//! `testar`: roda os cenários e termina com erro se algum não passar.

use std::fs;
use std::path::PathBuf;

use clap::Args;
use ppgs_aplicacao::cenarios::{self, Bancada};
use ppgs_aplicacao::{Ambientes, Andamento, Relatorio, RepositorioDeCenarios, RepositorioDeProjetos, Situacao};
use ppgs_dominio::{Cenario, Palco};
use ppgs_infra::{CenariosEmPastas, Docker, Pastas};

use crate::{Resultado, mostrar, progresso, texto};

#[derive(Args)]
pub struct Testar {
    /// Os cenários a rodar, pelo nome do arquivo; sem nenhum, todos
    cenarios: Vec<String>,
    /// Só mostra quais existem
    #[arg(long)]
    listar: bool,
    /// Grava o resultado neste arquivo, no formato JUnit
    #[arg(long, value_name = "ARQUIVO")]
    junit: Option<PathBuf>,
}

pub fn cenarios(pastas: &Pastas) -> CenariosEmPastas {
    CenariosEmPastas::novo(pastas.projetos(), pastas.descricoes_de_ambientes())
}

pub fn executar(pastas: &Pastas, projetos: &dyn RepositorioDeProjetos, pedido: &Testar) -> Resultado {
    let escolhidos = cenarios::escolher(cenarios(pastas).listar(), &pedido.cenarios)?;
    if pedido.listar {
        escolhidos.iter().for_each(|c| println!("{}\t{}\t{}", c.id, de_quem(c), c.nome));
        return Ok(());
    }
    if escolhidos.is_empty() {
        return Err("nenhum cenário descrito ainda (veja docs/cenarios.md)".into());
    }
    let ambientes = crate::ambiente::ambientes(pastas)?;
    let motor = Docker::novo(pastas.sandboxes());
    let projetos: Vec<_> = projetos.listar().into_iter().flatten().collect();
    let descritos: Vec<_> = ambientes.listar().into_iter().flatten().collect();
    let bancada = Bancada {
        motor: &motor,
        ambientes: &ambientes,
        projetos: &projetos,
        descritos: &descritos,
        // Ctrl+C encerra o processo; o que ficar de pé a próxima vez desfaz.
        desistiu: &|| false,
    };
    let mut relatorios = Vec::new();
    for cenario in &escolhidos {
        mostrar(&format!("{} ({})", cenario.nome, cenario.id));
        let mut contar = |andamento| match andamento {
            Andamento::Preparando(texto) => progresso(&texto),
            Andamento::Passo(i) => progresso(cenario.passos.get(i).map_or("", |p| &p.nome)),
        };
        let relatorio = cenarios::executar(&bancada, cenario, &mut contar);
        mostrar(&resumo(&relatorio));
        relatorios.push(relatorio);
    }
    if let Some(arquivo) = &pedido.junit {
        fs::write(arquivo, cenarios::junit(&relatorios)).map_err(|e| format!("{}: {}", arquivo.display(), texto(e)))?;
    }
    let ruins: Vec<_> = relatorios.iter().filter(|r| !r.passou()).map(|r| r.cenario.como_str()).collect();
    if ruins.is_empty() {
        return Ok(());
    }
    Err(format!("{} de {} cenários não passaram: {}", ruins.len(), relatorios.len(), ruins.join(", ")))
}

fn de_quem(cenario: &Cenario) -> &str {
    match &cenario.palco {
        Palco::Ambiente(id) | Palco::Sandbox { projeto: id, .. } => id.como_str(),
    }
}

fn resumo(relatorio: &Relatorio) -> String {
    let mut linhas = Vec::new();
    for (nome, situacao, duracao) in &relatorio.passos {
        let segundos = duracao.as_secs_f64();
        linhas.push(match situacao {
            Situacao::Passou => format!("  passou\t{nome} ({segundos:.1} s)"),
            Situacao::Pulado => format!("  pulado\t{nome}"),
            Situacao::Falhou(motivo) => {
                format!("  FALHOU\t{nome} ({segundos:.1} s)\n\t{}", motivo.replace('\n', "\n\t"))
            }
        });
    }
    linhas.extend(relatorio.erro.as_ref().map(|erro| format!("  ERRO\t{erro}")));
    linhas.extend(relatorio.mantido.as_ref().map(|id| format!("  Ficou parado para investigar: {id}")));
    linhas.join("\n")
}
