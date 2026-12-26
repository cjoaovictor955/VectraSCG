//! Capacidades de desenvolvimento disponíveis apenas no executável MCP e workspace explícito.
use crate::{mcp, process};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Component, Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

pub enum Action {
    Files(String),
    Read(String),
    Search {
        path: String,
        query: String,
        case_sensitive: bool,
    },
    Write {
        path: String,
        content: String,
        expected: String,
    },
    Cargo {
        command: String,
        release: bool,
    },
}
pub struct Workspace {
    root: PathBuf,
}
fn is_excluded_component(name_lower: &str) -> bool {
    [".git", "target", "dist", "tools", ".build-tools"].contains(&name_lower)
        || name_lower.starts_with(".env")
        || name_lower.contains(':')
}

impl Workspace {
    pub fn open(path: &Path) -> Result<Self, String> {
        if !path.is_absolute() {
            return Err("O workspace deve ser um caminho absoluto.".into());
        }
        let root = path.canonicalize().map_err(|e| e.to_string())?;
        if !root.join("Cargo.toml").is_file() || !root.join("src").is_dir() {
            return Err("Selecione a raiz do projeto Rust com Cargo.toml e src/.".into());
        }
        Ok(Self { root })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    fn resolve(&self, relative: &str) -> Result<PathBuf, String> {
        let relative = Path::new(relative);
        if relative.is_absolute() {
            return Err("Use caminho relativo ao workspace.".into());
        }
        let mut path = self.root.clone();
        for component in relative.components() {
            let Component::Normal(name) = component else {
                return Err("Caminho com navegação ou prefixo não permitido.".into());
            };
            let name_text = name.to_string_lossy().to_lowercase();
            let stem = name_text
                .split('.')
                .next()
                .unwrap_or_default()
                .trim_end_matches(' ');
            // Win32 normaliza pontos/espaços finais e reconhece nomes de dispositivos.
            if name_text.ends_with(['.', ' '])
                || name_text.chars().any(|c| c < ' ' || "<>:\"|?*".contains(c))
                || ["con", "prn", "aux", "nul", "conin$", "conout$"].contains(&stem)
                || ["com", "lpt"].iter().any(|prefix| {
                    stem.strip_prefix(prefix).is_some_and(|suffix| {
                        matches!(
                            suffix,
                            "0" | "1"
                                | "2"
                                | "3"
                                | "4"
                                | "5"
                                | "6"
                                | "7"
                                | "8"
                                | "9"
                                | "¹"
                                | "²"
                                | "³"
                        )
                    })
                })
            {
                return Err("Nome de arquivo incompatível com caminhos Windows seguros.".into());
            }
            if is_excluded_component(&name_text) {
                return Err("Cache, ferramentas, entregas, segredos e metadados Git não pertencem à área editável MCP.".into());
            }
            path.push(name);
            match fs::symlink_metadata(&path) {
                Ok(metadata) => {
                    if crate::fs_support::is_link(&metadata) {
                        return Err(
                            "Links e junções não são acessados pelo MCP de desenvolvimento.".into(),
                        );
                    }
                    // Expande nomes curtos NTFS 8.3 (ex.: ENV~1, BUILD-~1) para validar os nomes reais.
                    let canonical = fs::canonicalize(&path).map_err(|e| e.to_string())?;
                    let stripped = canonical
                        .strip_prefix(&self.root)
                        .map_err(|_| "Caminho escapou do workspace.".to_owned())?;
                    for real in stripped.components() {
                        if let Component::Normal(real_name) = real
                            && is_excluded_component(&real_name.to_string_lossy().to_lowercase())
                        {
                            return Err("Cache, ferramentas, entregas, segredos e metadados Git não pertencem à área editável MCP.".into());
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(path)
    }
    pub fn execute(&self, action: Action, cancelled: &dyn Fn() -> bool) -> Result<Value, String> {
        if cancelled() {
            return Err("Operação de desenvolvimento cancelada.".into());
        }
        let result = match action {
            Action::Files(path) => {
                let target = self.resolve(&path)?;
                let mut files = Vec::new();
                for entry in fs::read_dir(target).map_err(|e| e.to_string())? {
                    if cancelled() {
                        return Err("Listagem cancelada.".into());
                    }
                    let entry = entry.map_err(|e| e.to_string())?;
                    let entry_path = entry.path();
                    let metadata = fs::symlink_metadata(&entry_path).map_err(|e| e.to_string())?;
                    if crate::fs_support::is_link(&metadata) {
                        continue;
                    }
                    let Some(relative_str) = entry_path
                        .strip_prefix(&self.root)
                        .ok()
                        .and_then(|p| p.to_str())
                    else {
                        continue;
                    };
                    let relative = relative_str.replace('\\', "/");
                    if self.resolve(&relative).is_err() {
                        continue;
                    }
                    files.push(json!({"path":relative,"directory":metadata.is_dir(),"bytes":metadata.len()}));
                    if files.len() > 5000 {
                        return Err(
                            "Diretório excede 5.000 entradas; selecione uma subpasta.".into()
                        );
                    }
                }
                files.sort_by_key(|entry| entry["path"].as_str().unwrap_or("").to_owned());
                json!({"workspace":self.root.display().to_string(),"files":files})
            }
            Action::Search {
                path,
                query,
                case_sensitive,
            } => {
                if query.is_empty() || query.len() > 256 {
                    return Err("Busca deve conter entre 1 e 256 bytes.".into());
                }
                let bytes = read_source(&self.resolve(&path)?)?;
                let content =
                    std::str::from_utf8(&bytes).map_err(|_| "Arquivo não é texto UTF-8.")?;
                let needle = if case_sensitive {
                    query.clone()
                } else {
                    query.to_lowercase()
                };
                let mut matches = Vec::new();
                let mut count = 0usize;
                for (index, line) in content.lines().enumerate() {
                    if cancelled() {
                        return Err("Busca cancelada.".into());
                    }
                    let found = if case_sensitive {
                        line.contains(&needle)
                    } else {
                        line.to_lowercase().contains(&needle)
                    };
                    if found {
                        count += 1;
                        if matches.len() < 50 {
                            matches.push(json!({"line":index+1,"text":line.chars().take(240).collect::<String>(),"clipped":line.chars().count()>240}));
                        }
                    }
                }
                json!({"path":path,"sha256":hash(&bytes),"total_matches":count,"truncated":count>matches.len(),"matches":matches})
            }
            Action::Read(path) => {
                let bytes = read_source(&self.resolve(&path)?)?;
                let content =
                    std::str::from_utf8(&bytes).map_err(|_| "Arquivo não é texto UTF-8.")?;
                json!({"path":path,"sha256":hash(&bytes),"content":content})
            }
            Action::Write {
                path,
                content,
                expected,
            } => {
                if content.len() > 2 * 1024 * 1024 {
                    return Err("Arquivo excede 2 MiB.".into());
                }
                let target = self.resolve(&path)?;
                if target == self.root {
                    return Err("Informe um arquivo relativo dentro do workspace.".into());
                }
                verify_revision(&target, &expected)?;
                let parent = target.parent().ok_or("Arquivo sem diretório pai.")?;
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                static COUNTER: AtomicU64 = AtomicU64::new(0);
                let temporary = parent.join(format!(
                    ".vectra-mcp-{}-{}.tmp",
                    std::process::id(),
                    COUNTER.fetch_add(1, Ordering::SeqCst)
                ));
                let mut created = false;
                let result = (|| {
                    use std::io::Write;
                    let mut file = fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&temporary)
                        .map_err(|e| e.to_string())?;
                    created = true;
                    file.write_all(content.as_bytes())
                        .and_then(|_| file.sync_all())
                        .map_err(|e| e.to_string())?;
                    drop(file);
                    self.resolve(&path)?;
                    verify_revision(&target, &expected)?;
                    if cancelled() {
                        return Err("Escrita cancelada antes da substituição.".into());
                    }
                    crate::fs_support::replace_file(&temporary, &target)
                })();
                if result.is_err() && created {
                    let _ = fs::remove_file(&temporary);
                }
                result?;
                json!({"path":path,"written":true,"sha256":hash(content.as_bytes()),"note":"Controle otimista de revisão; coordene edições concorrentes com outras IAs/IDE."})
            }
            Action::Cargo { command, release } => {
                let cargo = cargo_path()
                    .ok_or("Cargo não encontrado. Prepare o toolchain do desenvolvedor e PATH.")?;
                let mut args = match command.as_str() {
                    "check" | "test" | "build" => vec![command.as_str(), "--locked"],
                    "clippy" => vec![
                        "clippy",
                        "--locked",
                        "--all-targets",
                        "--",
                        "-D",
                        "warnings",
                    ],
                    "fmt" => vec!["fmt"],
                    _ => return Err("Comando Cargo não permitido.".into()),
                };
                if release && matches!(command.as_str(), "build" | "check" | "test") {
                    args.push("--release");
                }
                let output = process::run_workspace(&cargo, &args, &self.root, cancelled)?;
                json!({"command":command,"output":output,"exit_code":0})
            }
        };
        Ok(mcp::text_result(result))
    }
}
fn read_source(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Caminho não aponta para um arquivo regular.".into());
    }
    let mut bytes = Vec::new();
    file.take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Err("Arquivo excede 2 MiB.".into());
    }
    Ok(bytes)
}
fn verify_revision(path: &Path, expected: &str) -> Result<(), String> {
    if expected == "missing"
        && matches!(fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    {
        return Ok(());
    }
    if hash(&read_source(path)?) != expected {
        return Err("O arquivo mudou. Leia novamente e forneça o sha256 atual; nenhuma alteração foi aplicada.".into());
    }
    Ok(())
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn cargo_path() -> Option<PathBuf> {
    // A ferramenta pertence ao usuário em execução. Não grave o perfil do compilador no pacote.
    let mut candidates = Vec::new();
    if let Some(home) = std::env::var_os("CARGO_HOME") {
        candidates.push(
            PathBuf::from(home)
                .join("bin")
                .join(format!("cargo{}", std::env::consts::EXE_SUFFIX)),
        );
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        candidates.push(PathBuf::from(home).join(".cargo/bin/cargo.exe"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(
            std::env::split_paths(&path)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(format!("cargo{}", std::env::consts::EXE_SUFFIX))),
        );
    }
    candidates
        .into_iter()
        .find(|p| p.is_absolute() && p.is_file())
}
pub fn encode_frame(image: &eframe::egui::ColorImage) -> Result<Value, String> {
    crate::image_io::encode_rgba(image)
        .map(|bytes| mcp::outcome_result(crate::automation::Outcome::Image(bytes)))
}

pub fn from_args() -> Result<Arc<Workspace>, String> {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--mcp-worker") {
        args.remove(0);
    }
    if args.len() != 2 || args[0] != "--workspace" {
        return Err("Uso exclusivo do desenvolvedor: VectraSCG-Dev-MCP.exe --workspace CAMINHO_ABSOLUTO_DO_PROJETO".into());
    }
    Workspace::open(Path::new(&args[1])).map(Arc::new)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn fixture_workspace() -> (crate::test_support::Fixture, Arc<Workspace>) {
        let fixture = crate::test_support::Fixture::new();
        fs::create_dir(fixture.dir.join("src")).unwrap();
        fs::write(
            fixture.dir.join("Cargo.toml"),
            "[package]\nname='mcp-fixture'\nversion='0.1.0'\nedition='2024'\n",
        )
        .unwrap();
        let workspace = Arc::new(Workspace::open(&fixture.dir).unwrap());
        (fixture, workspace)
    }
    #[test]
    fn edits_are_scoped_revision_checked_and_preserve_conflicting_changes() {
        let (fixture, workspace) = fixture_workspace();
        fs::write(fixture.dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        let data = workspace
            .execute(Action::Read("src/main.rs".into()), &|| false)
            .unwrap();
        let revision = data["structuredContent"]["sha256"]
            .as_str()
            .unwrap()
            .to_owned();
        workspace
            .execute(
                Action::Write {
                    path: "src/main.rs".into(),
                    content: "fn main() { println!(\"Olá\"); }\n".into(),
                    expected: revision.clone(),
                },
                &|| false,
            )
            .unwrap();
        let saved = fs::read(fixture.dir.join("src/main.rs")).unwrap();
        assert!(
            workspace
                .execute(
                    Action::Write {
                        path: "src/main.rs".into(),
                        content: "stale".into(),
                        expected: revision
                    },
                    &|| false
                )
                .is_err()
        );
        assert_eq!(fs::read(fixture.dir.join("src/main.rs")).unwrap(), saved);
        for invalid in [
            "../outside",
            ".git/config",
            ".env",
            "target/log",
            "tools/adb.exe",
            "dist/package.zip",
            "C:/outside",
            "src/file:stream",
            ".. /outside",
            "src/CON.txt",
            "src/CON .txt",
            "src/com1",
            "src/COM0.rs",
            "src/LPT0",
            "src/CONIN$.txt",
            "src/CONOUT$",
            "src/filename.",
            "src/file\0name",
        ] {
            assert!(workspace.resolve(invalid).is_err(), "{invalid}");
        }
        assert!(
            workspace
                .execute(
                    Action::Write {
                        path: "".into(),
                        content: "x".into(),
                        expected: "missing".into()
                    },
                    &|| false
                )
                .is_err()
        );
        workspace
            .execute(
                Action::Write {
                    path: "src/new.rs".into(),
                    content: "pub const VALUE: u8 = 2;".into(),
                    expected: "missing".into(),
                },
                &|| false,
            )
            .unwrap();
        assert!(
            workspace
                .execute(
                    Action::Write {
                        path: "src/new.rs".into(),
                        content: "no".into(),
                        expected: "missing".into()
                    },
                    &|| false
                )
                .is_err()
        );
        assert!(
            workspace
                .execute(
                    Action::Write {
                        path: "src/cancel.rs".into(),
                        content: "no".into(),
                        expected: "missing".into()
                    },
                    &|| true
                )
                .is_err()
        );
        assert!(!fixture.dir.join("src/cancel.rs").exists());
        #[cfg(windows)]
        {
            use std::os::windows::ffi::{OsStrExt, OsStringExt};
            use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
            let secret = fixture.dir.join(".env.local");
            fs::write(&secret, "SECRET=1\n").unwrap();
            let wide: Vec<u16> = secret.as_os_str().encode_wide().chain(Some(0)).collect();
            let mut buf = vec![0u16; 1024];
            let len =
                unsafe { GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
            if len > 0 && (len as usize) < buf.len() {
                let short = PathBuf::from(std::ffi::OsString::from_wide(&buf[..len as usize]));
                if let Some(alias) = short.file_name().and_then(|n| n.to_str())
                    && alias != ".env.local"
                {
                    assert!(workspace.resolve(alias).is_err(), "{alias}");
                }
            }
        }
    }
    #[test]
    fn preview_png_encodes_only_the_supplied_renderer_pixels() {
        use base64::Engine;
        let image = eframe::egui::ColorImage::new(
            [2, 1],
            vec![eframe::egui::Color32::RED, eframe::egui::Color32::GREEN],
        );
        let output = encode_frame(&image).unwrap();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(output["content"][0]["data"].as_str().unwrap())
            .unwrap();
        let reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        assert_eq!((reader.info().width, reader.info().height), (2, 1));
        assert_eq!(output["content"][0]["mimeType"], "image/png");
    }
    #[test]
    fn source_search_is_literal_bounded_utf8_and_respects_workspace_rules() {
        let (fixture, workspace) = fixture_workspace();
        fs::write(
            fixture.dir.join("src/main.rs"),
            (0..60).map(|_| "// ÁRVORE [a-z]\n").collect::<String>(),
        )
        .unwrap();
        let v = workspace
            .execute(
                Action::Search {
                    path: "src/main.rs".into(),
                    query: "árvore".into(),
                    case_sensitive: false,
                },
                &|| false,
            )
            .unwrap();
        assert_eq!(v["structuredContent"]["total_matches"], 60);
        assert_eq!(
            v["structuredContent"]["matches"].as_array().unwrap().len(),
            50
        );
        assert_eq!(v["structuredContent"]["truncated"], true);
        assert_eq!(v["structuredContent"]["matches"][0]["line"], 1);
        let v = workspace
            .execute(
                Action::Search {
                    path: "src/main.rs".into(),
                    query: "[a-z]".into(),
                    case_sensitive: true,
                },
                &|| false,
            )
            .unwrap();
        assert_eq!(v["structuredContent"]["total_matches"], 60);
        for path in ["../Cargo.toml", ".env", "target/private.rs"] {
            assert!(
                workspace
                    .execute(
                        Action::Search {
                            path: path.into(),
                            query: "x".into(),
                            case_sensitive: true
                        },
                        &|| false
                    )
                    .is_err()
            );
        }
    }
}
