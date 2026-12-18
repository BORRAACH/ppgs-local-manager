//! As janelas pelo `hyprctl`. Fora do Hyprland, diz que não está disponível, e o
//! resto do gerenciador segue sem essa parte.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use ppgs_aplicacao::{Janela, Janelas};
use ppgs_dominio::AreaDeTrabalho;
use serde::Deserialize;

pub struct Hyprland {
    executavel: PathBuf,
    dentro: bool,
}

#[derive(Deserialize)]
struct Cliente {
    address: String,
    pid: i64,
    size: (i64, i64),
    workspace: Workspace,
    monitor: i64,
}

#[derive(Deserialize)]
struct Workspace {
    id: i64,
    name: String,
}

#[derive(Deserialize)]
struct Monitor {
    id: i64,
    name: String,
}

impl Default for Hyprland {
    fn default() -> Self {
        Self::com_programa("hyprctl".into(), std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some())
    }
}

impl Hyprland {
    /// Com outro executável no lugar do `hyprctl`; os testes usam um roteiro.
    pub fn com_programa(executavel: PathBuf, dentro: bool) -> Self {
        Self { executavel, dentro }
    }

    fn rodar(&self, args: &[&str]) -> Result<String, String> {
        let saida = Command::new(&self.executavel)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|erro| format!("hyprctl: {erro}"))?;
        let texto = String::from_utf8_lossy(&saida.stdout).trim().to_owned();
        if saida.status.success() { Ok(texto) } else { Err(format!("hyprctl: {texto}")) }
    }

    fn consultar<T: serde::de::DeserializeOwned>(&self, o_que: &str) -> Result<T, String> {
        serde_json::from_str(&self.rodar(&["-j", o_que])?).map_err(|erro| format!("hyprctl {o_que}: {erro}"))
    }

    fn despachar(&self, acao: &str) -> Result<(), String> {
        match self.rodar(&["dispatch", acao])?.as_str() {
            "ok" => Ok(()),
            outra => Err(format!("hyprctl: {outra}")),
        }
    }
}

/// O texto entre aspas, como a configuração em Lua o espera.
fn lua(texto: &str) -> String {
    let mut citado = String::from("\"");
    for c in texto.chars() {
        match c {
            '"' | '\\' => citado.extend(['\\', c]),
            c if c.is_control() => {}
            c => citado.push(c),
        }
    }
    citado + "\""
}

/// Como o Hyprland aponta um workspace: pelo número, ou pelo nome se não tiver um.
fn seletor(workspace: &Workspace) -> String {
    if workspace.id > 0 {
        workspace.id.to_string()
    } else if workspace.name.starts_with("special") {
        workspace.name.clone()
    } else {
        format!("name:{}", workspace.name)
    }
}

impl Janelas for Hyprland {
    fn disponivel(&self) -> bool {
        self.dentro && self.rodar(&["version"]).is_ok()
    }

    fn do_processo(&self, pid: u32) -> Result<Vec<Janela>, String> {
        let clientes: Vec<Cliente> = self.consultar("clients")?;
        let mut dele = clientes.into_iter().filter(|c| c.pid == i64::from(pid)).peekable();
        if dele.peek().is_none() {
            return Ok(Vec::new());
        }
        let monitores: Vec<Monitor> = self.consultar("monitors")?;
        let nome = |id| monitores.iter().find(|m| m.id == id).map(|m| m.name.clone()).unwrap_or_default();
        let converter = |c: Cliente| Janela {
            id: c.address,
            tamanho: c.size.0.unsigned_abs() * c.size.1.unsigned_abs(),
            area: AreaDeTrabalho { seletor: seletor(&c.workspace), nome: c.workspace.name, monitor: nome(c.monitor) },
        };
        Ok(dele.map(converter).collect())
    }

    fn levar(&self, janela: &Janela, area: &AreaDeTrabalho) -> Result<(), String> {
        let existentes: Vec<Workspace> = self.consultar("workspaces")?;
        let ja_existia = existentes.iter().any(|w| seletor(w) == area.seletor);
        let (workspace, window) = (lua(&area.seletor), lua(&format!("address:{}", janela.id)));
        self.despachar(&format!(
            "hl.dsp.window.move({{ workspace = {workspace}, follow = false, window = {window} }})"
        ))
        // As versões com configuração em hyprlang não entendem Lua.
        .or_else(|erro| {
            let alvo = format!("{},address:{}", area.seletor, janela.id);
            match self.rodar(&["dispatch", "movetoworkspacesilent", &alvo])?.as_str() {
                "ok" => Ok(()),
                _ => Err(erro),
            }
        })?;
        // Um workspace que acabou de nascer aparece no monitor de onde a janela saiu. Um
        // que já existia fica onde o usuário o pôs.
        if !ja_existia && area.monitor != janela.area.monitor {
            let monitores: Vec<Monitor> = self.consultar("monitors")?;
            if monitores.iter().any(|m| m.name == area.monitor) {
                let monitor = lua(&area.monitor);
                self.despachar(&format!("hl.dsp.workspace.move({{ workspace = {workspace}, monitor = {monitor} }})"))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_seletor_serve_para_numero_nome_e_workspace_especial() {
        let s = |id, name: &str| seletor(&Workspace { id, name: name.into() });
        assert_eq!(s(3, "3"), "3");
        assert_eq!(s(-1337, "chat"), "name:chat");
        assert_eq!(s(-98, "special:magic"), "special:magic");
    }

    #[test]
    fn um_nome_estranho_nao_escapa_das_aspas() {
        assert_eq!(lua("a\" }) os.exit() --\\\n"), "\"a\\\" }) os.exit() --\\\\\"");
    }
}
