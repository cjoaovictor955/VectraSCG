//! Instalação local sob demanda. O worker só usa o script e manifesto deste build.
use crate::{bridge::Tools, fs_support::is_link, process, tool_integrity};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub fn install(cancelled: &dyn Fn() -> bool) -> Result<Tools, String> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err("A instalação automática exige Windows x64.".into());
    }
    let exe = std::env::current_exe().map_err(|_| "Não foi possível localizar o aplicativo.")?;
    let root = exe.parent().ok_or("Pasta do aplicativo indisponível.")?;
    if std::env::var_os("VECTRA_TOOL_DIR")
        .is_some_and(|dir| Path::new(&dir) != root.join("tools/scrcpy"))
    {
        return Err("VECTRA_TOOL_DIR aponta para outra pasta. Corrija a distribuição nessa pasta ou remova a variável e reinicie o app.".into());
    }
    install_in(root, cancelled)
}

const SCRIPT: &str = include_str!("../scripts/Install-Tools.ps1");
const WRITE_ERROR: &str = "Sem acesso para instalar. Extraia o aplicativo em uma pasta local com permissão de escrita e espaço livre.";
const EXISTING: &str = "A pasta tools/scrcpy contém arquivos não verificados. Preserve ou renomeie a pasta e tente novamente.";

struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        // Exclusiva desta execução, inclusive quando o PowerShell é interrompido.
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn install_in(root: &Path, cancelled: &dyn Fn() -> bool) -> Result<Tools, String> {
    let tools = root.join("tools");
    let destination = tools.join("scrcpy");
    for dir in [root, &tools, &destination] {
        match fs::symlink_metadata(dir) {
            Ok(meta) if !meta.is_dir() || is_link(&meta) => return Err(WRITE_ERROR.into()),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(WRITE_ERROR.into()),
            _ => {}
        }
    }
    if destination.exists()
        && fs::read_dir(&destination)
            .map_err(|_| WRITE_ERROR)?
            .next()
            .is_some()
    {
        return Tools::from_directory(&destination).ok_or_else(|| EXISTING.into());
    }
    let powershell = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .map(|dir| dir.join("System32/WindowsPowerShell/v1.0/powershell.exe"))
        .filter(|path| path.is_absolute() && path.is_file())
        .ok_or("Windows PowerShell indisponível. Extraia o pacote portátil completo.")?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Relógio inválido.")?
        .as_nanos();
    let path = root.join(format!(".vectra-install-{}-{nonce}", std::process::id()));
    fs::create_dir(&path).map_err(|_| WRITE_ERROR)?;
    let stage = Staging(path);
    let script = stage.0.join("Install-Tools.ps1");
    // BOM para que o Windows PowerShell 5.1 leia o script em UTF-8.
    fs::File::create_new(&script)
        .and_then(|mut f| {
            f.write_all(b"\xef\xbb\xbf")
                .and_then(|_| f.write_all(SCRIPT.as_bytes()))
        })
        .and_then(|_| fs::File::create_new(stage.0.join("scrcpy-5.0.1.sha256")))
        .and_then(|mut f| f.write_all(tool_integrity::MANIFEST.as_bytes()))
        .map_err(|_| WRITE_ERROR)?;
    let args = [
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-File",
        script.to_str().ok_or(WRITE_ERROR)?,
        "-Embedded",
    ];
    process::run_cancelable(&powershell, &args, Duration::from_secs(150), cancelled)
        .map_err(|error| installation_error(&error, cancelled()))?;
    Tools::from_directory(&destination).ok_or_else(|| {
        "A verificação final do ADB e do scrcpy falhou. Extraia o pacote completo em uma pasta limpa.".into()
    })
}

// A saída bruta do PowerShell pode conter caminhos locais e detalhes de rede.
fn installation_error(error: &str, cancelled: bool) -> &'static str {
    if cancelled {
        "Instalação interrompida."
    } else if error.contains("VECTRA_HASH_FAILED") {
        "O SHA-256 do download divergiu. O pacote foi recusado."
    } else if error.contains("VECTRA_DOWNLOAD_FAILED") || error.starts_with("Tempo limite") {
        "Falha no download. Confira a conexão com o GitHub e tente novamente."
    } else {
        "Falha na instalação. Verifique a permissão de escrita, o espaço livre e a política do PowerShell ou extraia o pacote portátil completo."
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::test_support::Fixture;

    #[test]
    fn preserves_unverified_tools_and_unrelated_files() {
        let fixture = Fixture::new();
        let dir = fixture.dir.join("tools/scrcpy");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("adb.exe"), b"existing").unwrap();
        assert_eq!(install_in(&fixture.dir, &|| false).unwrap_err(), EXISTING);
        assert_eq!(fs::read(dir.join("adb.exe")).unwrap(), b"existing");
    }

    #[test]
    fn cancellation_leaves_no_installer_or_payload() {
        let fixture = Fixture::new();
        let root = fixture.dir.join("Aplicação [teste] & arquivos");
        fs::create_dir(&root).unwrap();
        assert_eq!(
            install_in(&root, &|| true).unwrap_err(),
            "Instalação interrompida."
        );
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    }

    #[test]
    #[ignore = "baixa o pacote oficial do GitHub em uma pasta temporária"]
    fn downloads_and_verifies_official_bundle_once() {
        let fixture = Fixture::new();
        let root = fixture.dir.join("Aplicação [teste] & arquivos");
        let dir = root.join("tools/scrcpy");
        fs::create_dir_all(&dir).unwrap();
        install_in(&root, &|| false).unwrap();
        assert!(tool_integrity::verified(&dir));
        let modified = || {
            fs::metadata(dir.join("adb.exe"))
                .unwrap()
                .modified()
                .unwrap()
        };
        let first = modified();
        install_in(&root, &|| false).unwrap();
        assert_eq!(modified(), first);
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    }
}
