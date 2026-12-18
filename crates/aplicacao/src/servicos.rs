//! As operações de mais de um passo, usadas pela CLI (direto) e pela GUI (pelo
//! executor). Uma regra escrita aqui vale para as duas.

use ppgs_dominio::{Estado, Identificador, Instancia, PedidoDeSandbox, Projeto, RefInstancia, Sandbox, Sinal};

use crate::portas::{ErroDoMotor, EstadoObservado, MotorDeSandbox};

/// Cria o sandbox e todas as instâncias. Ou tudo fica de pé, ou nada sobra: uma
/// falha no meio desfaz o que esta chamada criou.
pub fn criar_sandbox(
    motor: &dyn MotorDeSandbox,
    projeto: &Projeto,
    pedido: &PedidoDeSandbox,
    ao_reservar: &mut dyn FnMut(&Sandbox),
    progresso: &mut dyn FnMut(&str),
) -> Result<Sandbox, ErroDoMotor> {
    motor.verificar()?;
    progresso("Preparando a imagem…");
    motor.preparar_imagem(projeto, progresso)?;

    let id = motor.reservar(projeto)?;
    let feito =
        Sandbox::do_pedido(id.clone(), pedido).map_err(|e| ErroDoMotor::Falha(e.to_string())).and_then(|sandbox| {
            ao_reservar(&sandbox);
            progresso("Criando a rede do sandbox…");
            motor.criar_sandbox(&sandbox)?;
            let total = sandbox.instancias.len();
            for (i, instancia) in sandbox.instancias.iter().enumerate() {
                progresso(&format!("Iniciando {} ({} de {total})…", instancia.nome, i + 1));
                motor.criar_instancia(projeto, &sandbox, instancia)?;
            }
            Ok(sandbox)
        });
    feito.map_err(|erro| match motor.remover_sandbox(&id) {
        Ok(()) => erro,
        Err(limpeza) => {
            ErroDoMotor::Falha(format!("{erro}\nAlém disso, o sandbox {id} não pôde ser desfeito: {limpeza}"))
        }
    })
}

pub fn adicionar_instancia(
    motor: &dyn MotorDeSandbox,
    projeto: &Projeto,
    sandbox: &Sandbox,
    instancia: &Instancia,
    progresso: &mut dyn FnMut(&str),
) -> Result<(), ErroDoMotor> {
    motor.preparar_imagem(projeto, progresso)?;
    progresso(&format!("Iniciando {}…", instancia.nome));
    motor.criar_instancia(projeto, sandbox, instancia)
}

/// O que fazer com cada alvo de uma lista.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operacao {
    Iniciar,
    Parar,
    Reiniciar,
}

/// Aplica a operação a todos os alvos, mesmo que um falhe, e junta os erros.
pub fn operar(
    motor: &dyn MotorDeSandbox,
    operacao: Operacao,
    alvos: &[RefInstancia],
    progresso: &mut dyn FnMut(&str),
) -> Result<(), ErroDoMotor> {
    let verbo = match operacao {
        Operacao::Iniciar => "Iniciando",
        Operacao::Parar => "Parando",
        Operacao::Reiniciar => "Reiniciando",
    };
    let mut erros = Vec::new();
    for alvo in alvos {
        progresso(&format!("{verbo} {}…", alvo.nome));
        let feito = match operacao {
            Operacao::Iniciar => motor.iniciar(alvo),
            Operacao::Parar => motor.parar(alvo),
            Operacao::Reiniciar => motor.parar(alvo).and_then(|()| motor.iniciar(alvo)),
        };
        if let Err(erro) = feito {
            erros.push(format!("{}: {erro}", alvo.nome));
        }
    }
    if erros.is_empty() { Ok(()) } else { Err(ErroDoMotor::Falha(erros.join("\n"))) }
}

/// Os sandboxes como estão agora, para quem não mantém uma sessão (a CLI).
pub fn listar(motor: &dyn MotorDeSandbox) -> Result<Vec<Sandbox>, ErroDoMotor> {
    let observados = motor.listar()?;
    let estado = |visto| {
        let sinal = match visto {
            EstadoObservado::Rodando => Sinal::Rodando,
            EstadoObservado::Criado => Sinal::Encerrou { codigo: 0 },
            EstadoObservado::Encerrado { codigo } => Sinal::Encerrou { codigo },
        };
        Estado::Criando.transitar(sinal).unwrap_or(Estado::Criando)
    };
    let converter = |o: crate::SandboxObservado| {
        let mut instancias: Vec<_> =
            o.instancias.into_iter().map(|i| Instancia { nome: i.nome, estado: estado(i.estado) }).collect();
        instancias.sort_by(|a, b| a.nome.cmp(&b.nome));
        Sandbox { id: o.id, projeto: o.projeto, rede: o.rede, instancias }
    };
    Ok(observados.into_iter().map(converter).collect())
}

pub fn procurar(motor: &dyn MotorDeSandbox, id: &Identificador) -> Result<Sandbox, ErroDoMotor> {
    listar(motor)?
        .into_iter()
        .find(|s| &s.id == id)
        .ok_or_else(|| ErroDoMotor::Falha(format!("o sandbox {id} não existe (veja com: listar)")))
}
