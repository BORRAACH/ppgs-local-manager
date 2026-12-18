use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use ppgs_aplicacao::{Preferencias, PreferenciasLocais, RepositorioDePreferencias, Tema};
use ppgs_dominio::{Identificador, OndeAbrir};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Arquivo {
    tema: TemaEscrito,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    locais: BTreeMap<String, LocalEscrito>,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct LocalEscrito {
    ao_iniciar: OndeEscrito,
    reinicio_automatico: bool,
}

impl Default for LocalEscrito {
    fn default() -> Self {
        PreferenciasLocais::default().into()
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum OndeEscrito {
    #[default]
    Perguntar,
    WorkspaceAnterior,
    WorkspaceAtual,
}

impl From<PreferenciasLocais> for LocalEscrito {
    fn from(local: PreferenciasLocais) -> Self {
        let ao_iniciar = match local.ao_iniciar {
            OndeAbrir::Perguntar => OndeEscrito::Perguntar,
            OndeAbrir::Anterior => OndeEscrito::WorkspaceAnterior,
            OndeAbrir::Atual => OndeEscrito::WorkspaceAtual,
        };
        Self { ao_iniciar, reinicio_automatico: local.reinicio_automatico }
    }
}

impl From<LocalEscrito> for PreferenciasLocais {
    fn from(local: LocalEscrito) -> Self {
        let ao_iniciar = match local.ao_iniciar {
            OndeEscrito::Perguntar => OndeAbrir::Perguntar,
            OndeEscrito::WorkspaceAnterior => OndeAbrir::Anterior,
            OndeEscrito::WorkspaceAtual => OndeAbrir::Atual,
        };
        Self { ao_iniciar, reinicio_automatico: local.reinicio_automatico }
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum TemaEscrito {
    #[default]
    Sistema,
    Claro,
    Escuro,
}

/// As preferências em `config.toml`.
pub struct PreferenciasEmToml {
    caminho: PathBuf,
}

impl PreferenciasEmToml {
    pub fn nova(pasta: &std::path::Path) -> Self {
        Self { caminho: pasta.join("config.toml") }
    }
}

impl RepositorioDePreferencias for PreferenciasEmToml {
    fn ler(&self) -> Preferencias {
        let Ok(texto) = fs::read_to_string(&self.caminho) else { return Preferencias::default() };
        let arquivo: Arquivo = toml::from_str(&texto).unwrap_or_else(|erro| {
            log::warn!("{} ilegível, usando o padrão: {erro}", self.caminho.display());
            Arquivo::default()
        });
        let tema = match arquivo.tema {
            TemaEscrito::Sistema => Tema::Sistema,
            TemaEscrito::Claro => Tema::Claro,
            TemaEscrito::Escuro => Tema::Escuro,
        };
        let locais = arquivo.locais.into_iter().filter_map(|(id, l)| Some((Identificador::novo(id).ok()?, l.into())));
        Preferencias { tema, locais: locais.collect() }
    }

    fn gravar(&self, preferencias: &Preferencias) -> Result<(), String> {
        let tema = match preferencias.tema {
            Tema::Sistema => TemaEscrito::Sistema,
            Tema::Claro => TemaEscrito::Claro,
            Tema::Escuro => TemaEscrito::Escuro,
        };
        let locais = preferencias.locais.iter().map(|(id, local)| (id.to_string(), (*local).into())).collect();
        let texto = toml::to_string(&Arquivo { tema, locais }).map_err(|e| e.to_string())?;
        if let Some(pasta) = self.caminho.parent() {
            fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
        }
        // Temporário e troca: fechar no meio da escrita não deixa meio arquivo.
        let temporario = self.caminho.with_extension("toml.tmp");
        fs::write(&temporario, texto)
            .and_then(|()| fs::rename(&temporario, &self.caminho))
            .map_err(|e| format!("{}: {e}", self.caminho.display()))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn as_escolhas_de_cada_projeto_sobrevivem_a_gravar_e_ler() {
        let pasta = tempfile::tempdir().unwrap();
        let repositorio = PreferenciasEmToml::nova(pasta.path());
        assert_eq!(repositorio.ler(), Preferencias::default());
        let local = PreferenciasLocais { ao_iniciar: OndeAbrir::Anterior, reinicio_automatico: false };
        let locais = BTreeMap::from([(Identificador::novo("ppgs-system").unwrap(), local)]);
        let preferencias = Preferencias { tema: Tema::Escuro, locais };
        repositorio.gravar(&preferencias).unwrap();
        assert_eq!(repositorio.ler(), preferencias);
    }

    #[test]
    fn um_arquivo_antigo_so_com_o_tema_continua_valendo() {
        let pasta = tempfile::tempdir().unwrap();
        fs::write(pasta.path().join("config.toml"), "tema = \"claro\"\n").unwrap();
        let lidas = PreferenciasEmToml::nova(pasta.path()).ler();
        assert_eq!(lidas, Preferencias { tema: Tema::Claro, ..Default::default() });
    }
}
