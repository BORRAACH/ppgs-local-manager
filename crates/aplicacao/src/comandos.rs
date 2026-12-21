//! O registro de comandos. Menus, atalhos, paleta, botões e CLI nascem desta
//! tabela; um painel nunca muda o estado por outro caminho.

/// Se um recurso já funciona. O que é planejado aparece na interface com o selo
/// "Em breve", nunca como se estivesse pronto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disponibilidade {
    Pronto,
    Planejado,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grupo {
    Sandbox,
    Instancia,
    Log,
    Local,
    Git,
    Arquivo,
    Ambiente,
    Teste,
    Visao,
    Aplicativo,
}

impl Grupo {
    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Sandbox => "Sandbox",
            Self::Instancia => "Instância",
            Self::Log => "Logs",
            Self::Local => "Na máquina",
            Self::Git => "Git",
            Self::Arquivo => "Editor",
            Self::Ambiente => "Ambiente",
            Self::Teste => "Testes",
            Self::Visao => "Exibir",
            Self::Aplicativo => "Aplicativo",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Atalho {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// O nome da tecla como o egui a chama: `K`, `F5`, `1`.
    pub tecla: &'static str,
}

impl Atalho {
    const fn ctrl(tecla: &'static str) -> Option<Self> {
        Some(Self { ctrl: true, shift: false, alt: false, tecla })
    }
    const fn ctrl_shift(tecla: &'static str) -> Option<Self> {
        Some(Self { ctrl: true, shift: true, alt: false, tecla })
    }
    const fn so(tecla: &'static str) -> Option<Self> {
        Some(Self { ctrl: false, shift: false, alt: false, tecla })
    }

    pub fn rotulo(&self) -> String {
        let mut partes = Vec::new();
        if self.ctrl {
            partes.push("Ctrl");
        }
        if self.alt {
            partes.push("Alt");
        }
        if self.shift {
            partes.push("Shift");
        }
        partes.push(self.tecla);
        partes.join("+")
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EspecComando {
    pub id: IdComando,
    /// O nome estável, para documentação e automação.
    pub nome: &'static str,
    pub rotulo: &'static str,
    /// Nome do ícone Lucide em `recursos/icones`.
    pub icone: &'static str,
    pub grupo: Grupo,
    pub atalho: Option<Atalho>,
    pub disponibilidade: Disponibilidade,
    /// O subcomando da CLI que faz o mesmo (`local iniciar`). `None` só para o que é puramente visual.
    pub cli: Option<&'static str>,
}

macro_rules! comandos {
    ($($variante:ident: $nome:literal, $rotulo:literal, $icone:literal, $grupo:ident, $atalho:expr, $disp:ident, $cli:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum IdComando { $($variante,)* }

        pub const COMANDOS: &[EspecComando] = &[$(EspecComando {
            id: IdComando::$variante, nome: $nome, rotulo: $rotulo, icone: $icone, grupo: Grupo::$grupo,
            atalho: $atalho, disponibilidade: Disponibilidade::$disp, cli: $cli,
        },)*];

        impl IdComando {
            pub fn espec(self) -> &'static EspecComando {
                match self { $(Self::$variante => {
                    const ESPEC: EspecComando = EspecComando {
                        id: IdComando::$variante, nome: $nome, rotulo: $rotulo, icone: $icone, grupo: Grupo::$grupo,
                        atalho: $atalho, disponibilidade: Disponibilidade::$disp, cli: $cli,
                    };
                    &ESPEC
                })* }
            }
        }
    };
}

comandos! {
    NovoSandbox: "sandbox.novo", "Novo sandbox…", "plus", Sandbox, Atalho::ctrl("N"), Pronto, Some("subir");
    AdicionarInstancia: "sandbox.adicionar_instancia", "Adicionar instância", "copy-plus", Sandbox, Atalho::ctrl("I"), Pronto, Some("adicionar");
    IniciarTodas: "sandbox.iniciar_todas", "Iniciar todas", "play", Sandbox, None, Pronto, Some("iniciar");
    PararTodas: "sandbox.parar_todas", "Parar todas", "square", Sandbox, None, Pronto, Some("parar");
    RemoverSandbox: "sandbox.remover", "Remover sandbox…", "trash-2", Sandbox, None, Pronto, Some("remover");
    FecharAba: "sandbox.fechar_aba", "Fechar aba", "x", Visao, Atalho::ctrl_shift("W"), Pronto, None;

    IniciarInstancia: "instancia.iniciar", "Iniciar instância", "play", Instancia, None, Pronto, Some("iniciar");
    PararInstancia: "instancia.parar", "Parar instância", "square", Instancia, None, Pronto, Some("parar");
    ReiniciarInstancia: "instancia.reiniciar", "Reiniciar instância", "rotate-cw", Instancia, Atalho::ctrl("R"), Pronto, Some("reiniciar");
    VerLogs: "instancia.ver_logs", "Ver logs", "scroll-text", Instancia, Atalho::ctrl("L"), Pronto, Some("logs");
    AbrirPastaDeDados: "instancia.abrir_dados", "Abrir pasta de dados", "folder-open", Instancia, None, Pronto, Some("dados");

    SeguirFim: "log.seguir_fim", "Seguir o fim do log", "arrow-down-to-line", Log, Atalho::so("End"), Pronto, None;
    CopiarLog: "log.copiar", "Copiar log filtrado", "copy", Log, Atalho::ctrl("E"), Pronto, Some("logs");
    LimparLog: "log.limpar", "Limpar a tela de log", "eraser", Log, None, Pronto, None;

    IniciarLocal: "local.iniciar", "Iniciar projeto", "play", Local, None, Pronto, Some("local iniciar");
    PararLocal: "local.parar", "Parar projeto", "square", Local, None, Pronto, Some("local parar");
    ReiniciarLocal: "local.reiniciar", "Reiniciar projeto", "rotate-cw", Local, None, Pronto, Some("local reiniciar");
    AlternarReinicio: "local.reinicio_automatico", "Reinício automático", "refresh-cw", Local, None, Pronto, Some("local vigiar");
    AbrirNoNavegador: "local.abrir_no_navegador", "Abrir no navegador", "globe", Local, None, Pronto, Some("local abrir");

    FazerCommit: "git.commit", "Fazer commit", "git-commit-horizontal", Git, Atalho::ctrl("Enter"), Pronto, Some("git commit");
    PrepararTudo: "git.preparar_tudo", "Pôr tudo na fila", "list-plus", Git, None, Pronto, Some("git preparar");
    RetirarTudo: "git.retirar_tudo", "Esvaziar a fila", "list-minus", Git, None, Pronto, Some("git retirar");
    NovaBranch: "git.nova_branch", "Nova branch…", "git-branch-plus", Git, None, Pronto, Some("git criar-branch");
    Buscar: "git.buscar", "Buscar no remoto", "cloud-download", Git, None, Pronto, Some("git buscar");
    Puxar: "git.puxar", "Puxar do remoto", "download", Git, None, Pronto, Some("git puxar");
    Enviar: "git.enviar", "Enviar ao remoto", "upload", Git, None, Pronto, Some("git enviar");
    GuardarAlteracoes: "git.guardar", "Guardar alterações…", "archive", Git, None, Pronto, Some("git guardar");
    DesfazerCommit: "git.desfazer_commit", "Desfazer o último commit", "undo-2", Git, None, Pronto, Some("git desfazer-commit");
    CancelarMerge: "git.cancelar_merge", "Cancelar o merge…", "circle-x", Git, None, Pronto, Some("git cancelar-merge");

    AbrirArquivo: "arquivo.abrir", "Abrir arquivo…", "file-text", Arquivo, Atalho::ctrl("O"), Pronto, Some("arquivo ver");
    NovoArquivo: "arquivo.novo", "Novo arquivo…", "file-plus", Arquivo, None, Pronto, Some("arquivo criar");
    SalvarArquivo: "arquivo.salvar", "Salvar arquivo", "save", Arquivo, Atalho::ctrl("S"), Pronto, Some("arquivo salvar");
    BuscarNoProjeto: "arquivo.buscar", "Buscar no projeto", "folder-search", Arquivo, Atalho::ctrl_shift("F"), Pronto, Some("arquivo buscar");

    IniciarAmbiente: "ambiente.iniciar", "Iniciar ambiente", "play", Ambiente, None, Pronto, Some("ambiente iniciar");
    PararAmbiente: "ambiente.parar", "Parar ambiente", "square", Ambiente, None, Pronto, Some("ambiente parar");
    AbrirAmbiente: "ambiente.abrir", "Abrir o site no navegador", "globe", Ambiente, None, Pronto, Some("ambiente abrir");
    EnviarRequisicao: "ambiente.enviar", "Enviar requisição…", "upload", Ambiente, None, Pronto, Some("ambiente enviar");
    ApagarTrafego: "ambiente.apagar_trafego", "Apagar o tráfego gravado…", "eraser", Ambiente, None, Pronto, Some("ambiente apagar");

    ExecutarCenarios: "teste.executar", "Executar cenários", "list-checks", Teste, Atalho::ctrl("T"), Pronto, Some("testar");
    InterromperCenarios: "teste.interromper", "Interromper os testes", "circle-stop", Teste, None, Pronto, None;

    IrInicio: "visao.inicio", "Ir para o início", "house", Visao, Atalho::ctrl("H"), Pronto, None;
    VerInstancias: "visao.instancias", "Ver instâncias", "boxes", Visao, Atalho::ctrl("1"), Pronto, None;
    VerExecucao: "visao.execucao", "Ver execução", "monitor", Visao, Atalho::ctrl("2"), Pronto, None;
    VerGit: "visao.git", "Ver o Git", "git-branch", Visao, Atalho::ctrl("G"), Pronto, None;
    VerEditor: "visao.editor", "Ver o editor", "file-text", Visao, Atalho::ctrl("3"), Pronto, None;
    VerTrafego: "visao.trafego", "Ver o tráfego", "server", Visao, Atalho::ctrl("4"), Pronto, None;
    VerTestes: "visao.testes", "Ver os testes", "flask-conical", Visao, Atalho::ctrl("5"), Pronto, None;
    Localizar: "visao.localizar", "Localizar e substituir no arquivo", "search", Visao, Atalho::ctrl("F"), Pronto, None;
    IrParaLinha: "visao.ir_para_linha", "Ir para a linha…", "arrow-right-to-line", Visao, Atalho::ctrl("J"), Pronto, None;
    FecharArquivo: "visao.fechar_arquivo", "Fechar arquivo", "x", Visao, Atalho::ctrl("W"), Pronto, None;
    AlternarAcoes: "visao.painel_acoes", "Mostrar ou ocultar as ações", "panel-left", Visao, Atalho::ctrl("B"), Pronto, None;
    AlternarDetalhes: "visao.painel_detalhes", "Mostrar ou ocultar os detalhes", "info", Visao, Atalho::ctrl("D"), Pronto, None;

    Paleta: "app.paleta", "Buscar ações e comandos", "search", Aplicativo, Atalho::ctrl("K"), Pronto, None;
    Atualizar: "app.atualizar", "Verificar o Docker e os projetos", "refresh-cw", Aplicativo, Atalho::so("F5"), Pronto, Some("verificar");
    AtualizarGerenciador: "app.atualizar_gerenciador", "Atualizar o gerenciador…", "download", Aplicativo, None, Pronto, Some("atualizar");
    AlternarTema: "app.tema", "Trocar o tema", "moon", Aplicativo, None, Pronto, None;
    Sair: "app.sair", "Sair", "log-out", Aplicativo, Atalho::ctrl("Q"), Pronto, None;
}

#[cfg(test)]
mod testes {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn dois_comandos_nao_disputam_o_mesmo_atalho_nem_o_mesmo_nome() {
        let (mut atalhos, mut nomes) = (HashSet::new(), HashSet::new());
        for comando in COMANDOS {
            assert!(nomes.insert(comando.nome), "nome repetido: {}", comando.nome);
            if let Some(atalho) = comando.atalho {
                assert!(atalhos.insert(atalho), "atalho repetido: {} ({})", atalho.rotulo(), comando.nome);
            }
        }
    }
}
