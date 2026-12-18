//! A parte da sessão que cuida dos arquivos abertos no editor. O texto digitado mora
//! aqui, e não na tela: é por ele que se sabe o que falta salvar.

use std::path::{Path, PathBuf};

use ppgs_dominio::{Consulta, Conteudo, Identificador, Projeto, impede_caminho};

use super::{SEM_PROJETO, Sessao, Tom};
use crate::comandos::IdComando;
use crate::eventos::Efeito;
use crate::portas::ErroDeArquivo;
use crate::servicos_arquivos::Achados;

/// O texto de um arquivo aberto, o que há no disco e a distância entre os dois.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextoAberto {
    atual: Conteudo,
    /// Como o arquivo estava no disco quando o vimos. `None` se ele sumiu de lá.
    base: Option<Conteudo>,
    /// O que apareceu no disco enquanto havia algo por salvar aqui.
    fora: Option<Conteudo>,
    /// O que está sendo gravado agora.
    gravando: Option<Conteudo>,
}

impl TextoAberto {
    fn novo(conteudo: Conteudo) -> Self {
        Self { base: Some(conteudo.clone()), atual: conteudo, fora: None, gravando: None }
    }

    pub fn texto(&self) -> &str {
        &self.atual.texto
    }

    pub fn nao_salvo(&self) -> bool {
        self.base.as_ref() != Some(&self.atual)
    }

    /// Alguém apagou o arquivo: salvar o cria de novo.
    pub fn sumiu(&self) -> bool {
        self.base.is_none() && self.fora.is_none()
    }

    /// Há uma versão no disco que não é a que se abriu, e falta dizer qual fica.
    pub fn em_conflito(&self) -> bool {
        self.fora.is_some()
    }

    /// O arquivo foi lido de novo: sem nada por salvar, o texto o acompanha.
    fn conferir(&mut self, no_disco: Option<Conteudo>) {
        if no_disco == self.base || no_disco.as_ref() == Some(&self.atual) {
            self.base = no_disco;
            self.fora = None;
            return;
        }
        match no_disco {
            Some(novo) if self.nao_salvo() => self.fora = Some(novo),
            Some(novo) => {
                self.base = Some(novo.clone());
                self.atual = novo;
            }
            None => {
                self.base = None;
                self.fora = None;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EstadoDoDocumento {
    Abrindo,
    /// Não dá para editar aqui, e por quê.
    Recusado(ErroDeArquivo),
    Aberto(TextoAberto),
}

/// Um arquivo aberto no editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Documento {
    pub caminho: PathBuf,
    pub estado: EstadoDoDocumento,
}

impl Documento {
    pub fn aberto(&self) -> Option<&TextoAberto> {
        match &self.estado {
            EstadoDoDocumento::Aberto(texto) => Some(texto),
            _ => None,
        }
    }

    fn aberto_mut(&mut self) -> Option<&mut TextoAberto> {
        match &mut self.estado {
            EstadoDoDocumento::Aberto(texto) => Some(texto),
            _ => None,
        }
    }

    pub fn nao_salvo(&self) -> bool {
        self.aberto().is_some_and(TextoAberto::nao_salvo)
    }
}

/// A última busca no projeto todo. Sem resultado, ainda está a caminho.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuscaNoProjeto {
    pub consulta: Consulta,
    pub achados: Option<Result<Achados, String>>,
    numero: u64,
}

/// O editor de um projeto.
#[derive(Clone, Debug, Default)]
pub struct EstadoDoEditor {
    /// `None` até a primeira listagem.
    pub arquivos: Option<Result<Vec<PathBuf>, String>>,
    pub busca: Option<BuscaNoProjeto>,
    documentos: Vec<Documento>,
    ativo: Option<PathBuf>,
    pub(super) listando: bool,
    /// Quantas respostas faltam da última releitura.
    pub(super) lendo: usize,
    buscas: u64,
}

impl EstadoDoEditor {
    /// Os arquivos abertos, na ordem das abas.
    pub fn documentos(&self) -> &[Documento] {
        &self.documentos
    }

    pub fn documento(&self, caminho: &Path) -> Option<&Documento> {
        self.documentos.iter().find(|d| d.caminho == caminho)
    }

    /// O arquivo que está na tela.
    pub fn ativo(&self) -> Option<&Documento> {
        self.documento(self.ativo.as_ref()?)
    }

    fn texto_mut(&mut self, caminho: &Path) -> Option<&mut TextoAberto> {
        self.documentos.iter_mut().find(|d| d.caminho == caminho)?.aberto_mut()
    }
}

// ── Leitura ──────────────────────────────────────────────────────────────────

impl Sessao {
    pub fn editor(&self, projeto: &Identificador) -> Option<&EstadoDoEditor> {
        self.editor.get(projeto)
    }

    /// O editor do projeto aberto, se já foi usado.
    pub fn editor_ativo(&self) -> Option<&EstadoDoEditor> {
        self.editor(&self.projeto_ativo()?.id)
    }

    /// O que se perderia ao fechar o gerenciador agora: o projeto e o arquivo.
    pub fn nao_salvos(&self) -> Vec<(&Identificador, &Path)> {
        let do_projeto = |(id, editor)| -> Vec<(&Identificador, &Path)> {
            let editor: &EstadoDoEditor = editor;
            editor.documentos.iter().filter(|d| d.nao_salvo()).map(|d| (id, d.caminho.as_path())).collect()
        };
        self.editor.iter().flat_map(do_projeto).collect()
    }

    pub(super) fn motivo_editor(&self, id: IdComando) -> Option<String> {
        use IdComando as C;
        if self.projeto_ativo().is_none() {
            return Some(SEM_PROJETO.into());
        }
        if matches!(id, C::AbrirArquivo | C::NovoArquivo | C::BuscarNoProjeto) {
            return None;
        }
        let Some(documento) = self.editor_ativo().and_then(EstadoDoEditor::ativo) else {
            return Some("Nenhum arquivo aberto no editor".into());
        };
        let Some(texto) = documento.aberto() else {
            return (id != C::FecharArquivo).then(|| "Este arquivo não está aberto para edição".into());
        };
        if matches!(id, C::SalvarArquivo | C::FecharArquivo) && texto.gravando.is_some() {
            return Some("Aguarde: o arquivo está sendo salvo".into());
        }
        if id != C::SalvarArquivo {
            return None;
        }
        if texto.em_conflito() {
            return Some("O arquivo mudou por fora: escolha antes qual versão fica".into());
        }
        (!texto.nao_salvo()).then(|| "Não há alterações para salvar".into())
    }

    /// Por que não dá para criar um arquivo com este caminho no projeto aberto.
    pub fn motivo_para_criar(&self, caminho: &str) -> Option<String> {
        let caminho = Path::new(caminho);
        if let Some(motivo) = impede_caminho(caminho) {
            return Some(motivo.into());
        }
        let Some(Ok(arquivos)) = self.editor_ativo().and_then(|e| e.arquivos.as_ref()) else { return None };
        arquivos.iter().any(|a| a == caminho).then(|| "Já existe um arquivo com esse nome".into())
    }
}

// ── Pedidos do usuário ───────────────────────────────────────────────────────

impl Sessao {
    fn editor_do_aberto(&mut self) -> Option<(Box<Projeto>, &mut EstadoDoEditor)> {
        let projeto = self.projeto_ativo()?.clone();
        let editor = self.editor.entry(projeto.id.clone()).or_default();
        Some((Box::new(projeto), editor))
    }

    /// Lista os arquivos do projeto aberto e confere no disco os que estão abertos, a
    /// menos que isso já esteja a caminho.
    pub fn ver_editor(&mut self) -> Vec<Efeito> {
        let Some((projeto, editor)) = self.editor_do_aberto() else { return Vec::new() };
        let id = projeto.id.clone();
        let mut efeitos = Vec::new();
        if !std::mem::replace(&mut editor.listando, true) {
            efeitos.push(Efeito::ListarArquivos(projeto));
        }
        if editor.lendo == 0 {
            efeitos.extend(self.reler_arquivos(&id));
        }
        efeitos
    }

    /// Lê de novo os arquivos abertos de um projeto.
    pub(super) fn reler_arquivos(&mut self, id: &Identificador) -> Option<Efeito> {
        let projeto = Box::new(self.projeto(id)?.clone());
        let editor = self.editor.get_mut(id)?;
        let caminhos: Vec<_> = editor.documentos.iter().map(|d| d.caminho.clone()).collect();
        editor.lendo += caminhos.len();
        (!caminhos.is_empty()).then_some(Efeito::LerArquivos { projeto, caminhos })
    }

    /// Abre um arquivo do projeto aberto, ou volta para ele.
    pub fn abrir_arquivo(&mut self, caminho: PathBuf) -> Vec<Efeito> {
        let Some((projeto, editor)) = self.editor_do_aberto() else { return Vec::new() };
        editor.ativo = Some(caminho.clone());
        match editor.documentos.iter_mut().find(|d| d.caminho == caminho) {
            Some(Documento { estado: EstadoDoDocumento::Aberto(_) | EstadoDoDocumento::Abrindo, .. }) => {
                return Vec::new();
            }
            // O que o impedia pode ter mudado.
            Some(documento) => documento.estado = EstadoDoDocumento::Abrindo,
            None => editor.documentos.push(Documento { caminho: caminho.clone(), estado: EstadoDoDocumento::Abrindo }),
        }
        editor.lendo += 1;
        vec![Efeito::LerArquivos { projeto, caminhos: vec![caminho] }]
    }

    /// Fecha um arquivo. Quem chama já confirmou, se havia algo por salvar.
    pub fn fechar_arquivo(&mut self, caminho: &Path) {
        let Some((_, editor)) = self.editor_do_aberto() else { return };
        let Some(posicao) = editor.documentos.iter().position(|d| d.caminho == caminho) else { return };
        editor.documentos.remove(posicao);
        if editor.ativo.as_deref() == Some(caminho) {
            let vizinho = editor.documentos.get(posicao).or_else(|| editor.documentos.last());
            editor.ativo = vizinho.map(|d| d.caminho.clone());
        }
    }

    /// O usuário mudou o texto de um arquivo aberto.
    pub fn escrever(&mut self, caminho: &Path, texto: String) {
        let aberto = self.editor_do_aberto().and_then(|(_, editor)| editor.texto_mut(caminho));
        if let Some(aberto) = aberto.filter(|a| a.atual.texto != texto) {
            aberto.atual.texto = texto;
        }
    }

    pub(super) fn salvar_arquivo(&mut self) -> Vec<Efeito> {
        let Some((projeto, editor)) = self.editor_do_aberto() else { return Vec::new() };
        let Some(caminho) = editor.ativo.clone() else { return Vec::new() };
        let Some(aberto) = editor.texto_mut(&caminho) else { return Vec::new() };
        aberto.gravando = Some(aberto.atual.clone());
        vec![Efeito::GravarArquivo { projeto, caminho, base: aberto.base.clone(), novo: aberto.atual.clone() }]
    }

    /// Resolve um arquivo que mudou aqui e por fora. Ficar com o daqui não grava nada:
    /// só deixa salvar por cima.
    pub fn resolver_conflito(&mut self, caminho: &Path, usar_o_do_disco: bool) {
        let aberto = self.editor_do_aberto().and_then(|(_, editor)| editor.texto_mut(caminho));
        let Some(aberto) = aberto else { return };
        let Some(fora) = aberto.fora.take() else { return };
        aberto.base = Some(fora.clone());
        if usar_o_do_disco {
            aberto.atual = fora;
        }
    }

    pub fn criar_arquivo(&mut self, caminho: &str) -> Vec<Efeito> {
        if let Some(motivo) = self.motivo_para_criar(caminho) {
            self.avisar(Tom::Neutro, motivo);
            return Vec::new();
        }
        let Some(projeto) = self.projeto_ativo().cloned() else { return Vec::new() };
        vec![Efeito::CriarArquivo { projeto: Box::new(projeto), caminho: caminho.into() }]
    }

    pub fn buscar_no_projeto(&mut self, consulta: Consulta) -> Vec<Efeito> {
        let Some((projeto, editor)) = self.editor_do_aberto() else { return Vec::new() };
        if consulta.texto.is_empty() {
            editor.busca = None;
            return Vec::new();
        }
        editor.buscas += 1;
        let numero = editor.buscas;
        editor.busca = Some(BuscaNoProjeto { consulta: consulta.clone(), achados: None, numero });
        vec![Efeito::BuscarNoProjeto { projeto, numero, consulta }]
    }
}

// ── Eventos do mundo ─────────────────────────────────────────────────────────

impl Sessao {
    pub(super) fn arquivos_listados(&mut self, id: &Identificador, arquivos: Result<Vec<PathBuf>, String>) {
        let editor = self.editor.entry(id.clone()).or_default();
        editor.listando = false;
        editor.arquivos = Some(arquivos);
    }

    pub(super) fn arquivo_lido(&mut self, id: &Identificador, caminho: &Path, lido: Result<Conteudo, ErroDeArquivo>) {
        let Some(editor) = self.editor.get_mut(id) else { return };
        editor.lendo = editor.lendo.saturating_sub(1);
        let Some(documento) = editor.documentos.iter_mut().find(|d| d.caminho == caminho) else { return };
        match (&mut documento.estado, lido) {
            // A gravação a caminho vai dizer como ele ficou.
            (EstadoDoDocumento::Aberto(aberto), _) if aberto.gravando.is_some() => {}
            (EstadoDoDocumento::Aberto(aberto), Ok(conteudo)) => aberto.conferir(Some(conteudo)),
            (EstadoDoDocumento::Aberto(aberto), Err(ErroDeArquivo::NaoExiste)) => aberto.conferir(None),
            // Ilegível agora, mas o que se escreveu aqui continua valendo.
            (EstadoDoDocumento::Aberto(aberto), Err(_)) if aberto.nao_salvo() => {}
            (estado, Ok(conteudo)) => *estado = EstadoDoDocumento::Aberto(TextoAberto::novo(conteudo)),
            (estado, Err(erro)) => *estado = EstadoDoDocumento::Recusado(erro),
        }
    }

    pub(super) fn arquivo_gravado(
        &mut self,
        id: &Identificador,
        caminho: &Path,
        resultado: Result<(), ErroDeArquivo>,
    ) -> Vec<Efeito> {
        let Some(editor) = self.editor.get_mut(id) else { return Vec::new() };
        let Some(aberto) = editor.texto_mut(caminho) else { return Vec::new() };
        let gravado = aberto.gravando.take();
        let nome = caminho.display();
        match resultado {
            Ok(()) => {
                // O que se digitou durante a gravação continua por salvar.
                aberto.base = gravado;
                self.avisar(Tom::Sucesso, format!("{nome} salvo"));
                Vec::new()
            }
            Err(erro) => {
                let mudou = erro == ErroDeArquivo::MudouPorFora;
                self.avisar(Tom::Erro, format!("Não foi possível salvar {nome}: {erro}"));
                if mudou { self.reler_arquivos(id).into_iter().collect() } else { Vec::new() }
            }
        }
    }

    pub(super) fn arquivo_criado(
        &mut self,
        id: &Identificador,
        caminho: PathBuf,
        resultado: Result<(), ErroDeArquivo>,
    ) -> Vec<Efeito> {
        if let Err(erro) = resultado {
            self.avisar(Tom::Erro, format!("Não foi possível criar {}: {erro}", caminho.display()));
            return Vec::new();
        }
        self.avisar(Tom::Sucesso, format!("{} criado", caminho.display()));
        // Se o usuário já foi para outra aba, ela não muda sozinha.
        if self.projeto_ativo().is_none_or(|p| &p.id != id) {
            return Vec::new();
        }
        let mut efeitos = self.abrir_arquivo(caminho);
        efeitos.extend(self.ver_editor());
        efeitos
    }

    pub(super) fn busca_concluida(&mut self, id: &Identificador, numero: u64, achados: Result<Achados, String>) {
        let busca = self.editor.get_mut(id).and_then(|e| e.busca.as_mut());
        if let Some(busca) = busca.filter(|b| b.numero == numero) {
            busca.achados = Some(achados);
        }
    }
}
