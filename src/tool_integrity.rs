//! Manifesto conferido contra o ZIP oficial e incorporado ao binário.
use crate::fs_support::is_link;
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path};

pub(crate) const MANIFEST: &str = include_str!("../scripts/scrcpy-5.0.1.sha256");

fn matches_file(path: &Path, expected: &str) -> std::io::Result<bool> {
    let meta = fs::symlink_metadata(path)?;
    if is_link(&meta) || !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
        return Ok(false);
    }
    let mut file = fs::File::open(path)?.take(meta.len());
    let mut sha = Sha256::new();
    let mut buf = [0u8; 32 * 1024];
    loop {
        let count = file.read(&mut buf)?;
        if count == 0 {
            break;
        }
        sha.update(&buf[..count]);
    }
    Ok(file.limit() == 0 && format!("{:x}", sha.finalize()) == expected)
}

pub fn verified(dir: &Path) -> bool {
    if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && !is_link(&m)) {
        return false;
    }
    // Não aceite DLLs ou outros arquivos colocados ao lado do pacote portátil.
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries {
        let Ok(entry) = entry else { return false };
        let name = entry.file_name();
        if name != "vectra-tools-version.txt"
            && !MANIFEST
                .lines()
                .any(|row| row.split_once("  ").is_some_and(|(_, file)| name == file))
        {
            return false;
        }
    }
    MANIFEST.lines().all(|line| {
        line.split_once("  ")
            .is_some_and(|(hash, file)| matches_file(&dir.join(file), hash).unwrap_or(false))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_changed_bytes_and_missing_files() {
        let fixture = crate::test_support::Fixture::new();
        let path = fixture.dir.join("sample.bin");
        let expected = format!("{:x}", Sha256::digest(b"known"));
        fs::write(&path, b"known").unwrap();
        assert!(matches_file(&path, &expected).unwrap());
        fs::write(&path, b"other").unwrap();
        assert!(!matches_file(&path, &expected).unwrap());
        assert!(!verified(&fixture.dir));
        for file in ["adb.exe", "scrcpy.exe", "scrcpy-server", "SDL3.dll"] {
            assert!(
                MANIFEST
                    .lines()
                    .any(|row| row.split_once("  ").unwrap().1 == file)
            );
        }
    }
}
