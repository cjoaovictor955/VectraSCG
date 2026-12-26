//! Registro explícito em clientes locais; não concede sessão Android nem altera aprovações.
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const NAME: &str = "vectrascg_dev";
const LIMIT: u64 = 4 * 1024 * 1024;
static NEXT: AtomicU64 = AtomicU64::new(0);

#[derive(Clone)]
pub struct Setup {
    pub executable: PathBuf,
    pub workspace: PathBuf,
    home: PathBuf,
    codex_home: PathBuf,
}
impl Setup {
    pub fn local() -> Result<Self, String> {
        let home = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .ok_or("Perfil do usuário não encontrado.")?;
        let current = std::env::current_exe().map_err(|e| e.to_string())?;
        let parent = current
            .parent()
            .ok_or("Pasta do aplicativo indisponível.")?;
        let packaged = parent.join("VectraSCG-Dev-MCP.exe");
        let executable = if packaged.is_file() {
            packaged
        } else {
            parent.join("vectra-dev-mcp.exe")
        };
        if !executable.is_file() {
            return Err("Use o pacote developer com o executável MCP junto do aplicativo.".into());
        }
        let workspace = std::env::var_os("VECTRA_WORKSPACE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
        let codex_home = std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".codex"));
        let setup = Self {
            executable,
            workspace,
            home,
            codex_home,
        };
        Ok(setup)
    }
    fn validate(&self) -> Result<(), String> {
        if !self.executable.is_absolute() || !self.executable.is_file() {
            return Err("Executável de desenvolvimento ausente junto do aplicativo.".into());
        }
        if !self.home.is_absolute() || !self.codex_home.is_absolute() {
            return Err("Perfil e CODEX_HOME devem ser absolutos.".into());
        }
        crate::developer::Workspace::open(&self.workspace).map(|_| ())
    }
    pub fn config(&self) -> Value {
        json!({"mcpServers":{(NAME):{"command":self.executable,"args":["--workspace",self.workspace]}}})
    }
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    pub fn install_detected(&self) -> Result<String, String> {
        self.validate()?;
        let mut targets = Vec::new();
        if self.codex_home.is_dir() {
            targets.push(("Codex", self.codex_home.join("config.toml"), true));
        }
        let google = self.home.join(".gemini");
        if google.join("config").is_dir() || google.join("antigravity").is_dir() {
            targets.push((
                "Antigravity (App/CLI/IDE)",
                google.join("config/mcp_config.json"),
                false,
            ));
        }
        let legacy = google.join("antigravity/mcp_config.json");
        if legacy.is_file() {
            targets.push(("Antigravity legado", legacy, false));
        }
        if google.join("settings.json").is_file() {
            targets.push(("Gemini CLI", google.join("settings.json"), false));
        }
        if self.home.join(".claude").is_dir() || self.home.join(".claude.json").is_file() {
            targets.push(("Claude Code", self.home.join(".claude.json"), false));
        }
        if self.home.join(".cursor").is_dir() {
            targets.push(("Cursor IDE/CLI", self.home.join(".cursor/mcp.json"), false));
        }
        let mut report = Vec::new();
        let mut failed = false;
        for (client, path, toml) in targets {
            let outcome = self.install(&path, toml);
            report.push(format!(
                "{client}: {}",
                match outcome {
                    Ok(message) => message,
                    Err(error) => {
                        failed = true;
                        format!("não configurado — {error}")
                    }
                }
            ));
        }
        if report.is_empty() {
            report.push("Nenhum diretório de configuração conhecido detectado. Use Copiar configuração para outro cliente MCP stdio.".into());
        }
        report.push("Recarregue/reinicie os clientes configurados. Eles iniciarão o servidor e informarão sua identidade automaticamente. Aprovações do cliente e do Android permanecem manuais.".into());
        let report = report.join("\n");
        if failed { Err(report) } else { Ok(report) }
    }
    fn install(&self, path: &Path, toml: bool) -> Result<String, String> {
        check_links(path)?;
        let before = read_optional(path)?;
        let text = std::str::from_utf8(before.as_deref().unwrap_or_default())
            .map_err(|_| "Configuração não UTF-8; original preservado.")?
            .trim_start_matches('\u{feff}');
        let entry = &self.config()["mcpServers"][NAME];
        let output = if toml {
            let mut doc: toml_edit::DocumentMut = text
                .parse()
                .map_err(|_| "TOML inválido; original preservado.")?;
            if doc.get("mcp_servers").is_some_and(|item| !item.is_table()) {
                return Err("mcp_servers incompatível; original preservado.".into());
            }
            if let Some(existing) = doc.get("mcp_servers").and_then(|servers| servers.get(NAME)) {
                if existing.get("command").and_then(|v| v.as_str()) == self.executable.to_str()
                    && existing
                        .get("args")
                        .and_then(|v| v.as_array())
                        .is_some_and(|args| {
                            args.len() == 2
                                && args.get(0).and_then(|v| v.as_str()) == Some("--workspace")
                                && args.get(1).and_then(|v| v.as_str()) == self.workspace.to_str()
                        })
                {
                    return Ok("já cadastrado; preferências existentes preservadas.".into());
                }
                return Err("Já existe vectrascg_dev com outra configuração; nenhuma substituição automática.".into());
            }
            let mut server = toml_edit::Table::new();
            server["command"] = toml_edit::value(self.executable.to_string_lossy().as_ref());
            let mut args = toml_edit::Array::new();
            args.push("--workspace");
            args.push(self.workspace.to_string_lossy().as_ref());
            server["args"] = toml_edit::value(args);
            server["startup_timeout_sec"] = toml_edit::value(30);
            server["tool_timeout_sec"] = toml_edit::value(200);
            let servers = doc
                .entry("mcp_servers")
                .or_insert_with(|| {
                    let mut table = toml_edit::Table::new();
                    table.set_implicit(true);
                    toml_edit::Item::Table(table)
                })
                .as_table_mut()
                .ok_or("mcp_servers incompatível; original preservado.")?;
            servers.insert(NAME, toml_edit::Item::Table(server));
            doc.to_string()
        } else {
            let mut config: Value = if text.trim().is_empty() {
                json!({})
            } else {
                serde_json::from_str(text)
                    .map_err(|_| "JSON inválido ou com comentários; original preservado.")?
            };
            let object = config
                .as_object_mut()
                .ok_or("Configuração deve ser objeto JSON; original preservado.")?;
            let servers = object
                .entry("mcpServers")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .ok_or("mcpServers deve ser objeto; original preservado.")?;
            if let Some(existing) = servers.get(NAME) {
                if existing["command"] == entry["command"] && existing["args"] == entry["args"] {
                    return Ok("já cadastrado; preferências existentes preservadas.".into());
                }
                return Err("Já existe vectrascg_dev com outra configuração; nenhuma substituição automática.".into());
            }
            servers.insert(NAME.into(), entry.clone());
            serde_json::to_string_pretty(&config).map_err(|e| e.to_string())? + "\n"
        };
        write_config(path, before.as_deref(), output.as_bytes())?;
        Ok("cadastrado com backup do arquivo anterior, quando existente.".into())
    }
}

fn check_links(path: &Path) -> Result<(), String> {
    for ancestor in path.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(meta) if crate::fs_support::is_link(&meta) => {
                return Err("Configuração contém link/junção; original preservado.".into());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                return Err(
                    "Não foi possível conferir o caminho da configuração; original preservado."
                        .into(),
                );
            }
        }
    }
    Ok(())
}
fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Não foi possível ler a configuração.".into()),
    };
    let mut bytes = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Falha na leitura da configuração.")?;
    if bytes.len() as u64 > LIMIT {
        return Err("Configuração excede 4 MiB; original preservado.".into());
    }
    Ok(Some(bytes))
}
fn write_config(path: &Path, before: Option<&[u8]>, output: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("Caminho sem diretório pai.")?;
    fs::create_dir_all(parent).map_err(|_| "Não foi possível preparar o diretório.")?;
    let tag = format!(
        "vectra-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    );
    let name = path
        .file_name()
        .ok_or("Nome de configuração ausente.")?
        .to_string_lossy();
    let mut backup_path = None;
    if let Some(bytes) = before {
        let bak = parent.join(format!("{name}.{tag}.bak"));
        let backup_result = (|| -> std::io::Result<()> {
            let mut backup = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&bak)?;
            backup_path = Some(bak.clone());
            backup.write_all(bytes)?;
            backup.sync_all()
        })();
        if backup_result.is_err() {
            if let Some(bak) = &backup_path {
                let _ = fs::remove_file(bak);
            }
            return Err("Não foi possível gravar backup; nada alterado.".into());
        }
    }
    let temporary = parent.join(format!("{name}.{tag}.tmp"));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|_| {
            if let Some(bak) = &backup_path {
                let _ = fs::remove_file(bak);
            }
            "Não foi possível preparar arquivo temporário."
        })?;
    let result = (|| {
        file.write_all(output)
            .and_then(|_| file.sync_all())
            .map_err(|_| "Não foi possível gravar configuração temporária.")?;
        drop(file);
        check_links(path)?;
        if read_optional(path)?.as_deref() != before {
            return Err("Configuração mudou durante a operação; releia e tente novamente.".into());
        }
        crate::fs_support::replace_file(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
        if let Some(bak) = &backup_path {
            let _ = fs::remove_file(bak);
        }
    }
    result
}

/// Retorna Some apenas no modo de configuração explícito; stdout MCP não é utilizado.
pub fn cli() -> Option<Result<(), String>> {
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--configure-clients")) {
        return None;
    }
    Some((|| {
        let mut setup = Setup::local()?;
        let args: Vec<_> = std::env::args_os().skip(2).collect();
        if args.len() == 2 && args[0] == "--workspace" {
            setup.workspace = PathBuf::from(&args[1]);
        } else if !args.is_empty() {
            return Err("Uso: --configure-clients [--workspace CAMINHO_ABSOLUTO]".into());
        }
        let result = setup.install_detected()?;
        println!("{result}");
        Ok(())
    })())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn setup_preserves_other_servers_and_is_idempotent_for_all_formats() {
        let (fixture, workspace) = crate::developer::tests::fixture_workspace();
        let setup = Setup {
            executable: fixture.tools().adb.unwrap(),
            workspace: workspace.root().to_path_buf(),
            home: fixture.dir.clone(),
            codex_home: fixture.dir.join(".codex"),
        };
        for (relative, original) in [
            (
                ".codex/config.toml",
                "# preserve\nmodel='example'\n[mcp_servers.Roblox_Studio]\ncommand='existing'\n",
            ),
            (
                ".gemini/config/mcp_config.json",
                "{\"other\":true,\"mcpServers\":{\"existing\":{\"command\":\"keep\"}}}",
            ),
            (".claude.json", "{\"projects\":{\"keep\":{}}}"),
            (".cursor/mcp.json", "{}"),
            (".gemini/settings.json", "{\"theme\":\"dark\"}"),
        ] {
            let path = fixture.dir.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, original).unwrap();
        }
        let first = setup.install_detected().unwrap();
        assert!(!first.contains("não configurado"), "{first}");
        let toml = fs::read_to_string(fixture.dir.join(".codex/config.toml")).unwrap();
        assert!(toml.contains("# preserve") && toml.contains("Roblox_Studio"));
        let json: Value = serde_json::from_slice(
            &fs::read(fixture.dir.join(".gemini/config/mcp_config.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(json["other"], true);
        assert_eq!(json["mcpServers"]["existing"]["command"], "keep");
        assert_eq!(
            json["mcpServers"][NAME]["command"],
            setup.executable.to_string_lossy().as_ref()
        );
        assert_eq!(
            setup
                .install_detected()
                .unwrap()
                .matches("já cadastrado")
                .count(),
            5
        );
        assert_eq!(
            toml,
            fs::read_to_string(fixture.dir.join(".codex/config.toml")).unwrap()
        );
    }
    #[test]
    fn setup_reports_partial_failure_without_hiding_successful_registrations() {
        let (fixture, workspace) = crate::developer::tests::fixture_workspace();
        let setup = Setup {
            executable: fixture.tools().adb.unwrap(),
            workspace: workspace.root().to_path_buf(),
            home: fixture.dir.clone(),
            codex_home: fixture.dir.join(".codex"),
        };
        fs::create_dir_all(&setup.codex_home).unwrap();
        fs::write(setup.codex_home.join("config.toml"), "invalid = [").unwrap();
        fs::create_dir_all(setup.home.join(".cursor")).unwrap();
        let report = setup.install_detected().unwrap_err();
        assert!(
            report.contains("Codex: não configurado")
                && report.contains("Cursor IDE/CLI: cadastrado"),
            "{report}"
        );
        let config: Value =
            serde_json::from_slice(&fs::read(setup.home.join(".cursor/mcp.json")).unwrap())
                .unwrap();
        assert_eq!(
            config["mcpServers"][NAME]["command"],
            setup.executable.to_string_lossy().as_ref()
        );
        assert_eq!(
            fs::read_to_string(setup.codex_home.join("config.toml")).unwrap(),
            "invalid = ["
        );
    }
    #[test]
    fn setup_refuses_invalid_conflicting_and_changed_configurations() {
        let (fixture, workspace) = crate::developer::tests::fixture_workspace();
        let setup = Setup {
            executable: fixture.tools().adb.unwrap(),
            workspace: workspace.root().to_path_buf(),
            home: fixture.dir.clone(),
            codex_home: fixture.dir.join(".codex"),
        };
        let path = fixture.dir.join("config.json");
        for bytes in [
            b"broken".as_slice(),
            b"{\"mcpServers\":[]}",
            b"{\"mcpServers\":{\"vectrascg_dev\":{\"command\":\"other\"}}}",
        ] {
            fs::write(&path, bytes).unwrap();
            assert!(setup.install(&path, false).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        fs::write(&path, b"changed").unwrap();
        assert!(write_config(&path, Some(b"stale"), b"new").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"changed");
    }
    #[test]
    fn setup_toml_without_mcp_servers_uses_standard_table_and_stays_idempotent() {
        let (fixture, workspace) = crate::developer::tests::fixture_workspace();
        let setup = Setup {
            executable: fixture.tools().adb.unwrap(),
            workspace: workspace.root().to_path_buf(),
            home: fixture.dir.clone(),
            codex_home: fixture.dir.join(".codex"),
        };
        for initial in ["", "model = \"o3\"\n"] {
            let path = fixture.dir.join("fresh_codex.toml");
            fs::write(&path, initial).unwrap();
            let first = setup.install(&path, true).unwrap();
            assert!(first.contains("cadastrado"), "{first}");
            let saved = fs::read_to_string(&path).unwrap();
            assert!(
                saved.contains(&format!("[mcp_servers.{NAME}]"))
                    && !saved.contains("mcp_servers = {"),
                "{saved}"
            );
            let second = setup.install(&path, true).unwrap();
            assert!(second.contains("já cadastrado"), "{second}");
            assert_eq!(fs::read_to_string(&path).unwrap(), saved);
        }
    }
}
