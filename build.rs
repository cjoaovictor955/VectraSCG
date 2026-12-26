use std::{env, path::PathBuf, process::Command};

fn find_windres() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("windres"),
        PathBuf::from(r"C:\Program Files\JetBrains\CLion 2026.2\bin\mingw\bin\windres.exe"),
    ];
    candidates
        .into_iter()
        .find(|candidate| Command::new(candidate).arg("--version").output().is_ok())
}

fn main() {
    println!("cargo:rerun-if-changed=assets/vectrascg.rc");
    println!("cargo:rerun-if-changed=assets/vectrascg.ico");
    println!("cargo:rerun-if-changed=assets/vectrascg-64.rgba");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let Some(windres) = find_windres() else {
        return;
    };
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR ausente"));
    let obj = out_dir.join("vectrascg_res.o");
    let status = Command::new(&windres)
        .args([
            "--input",
            "assets/vectrascg.rc",
            "--output-format=coff",
            "--output",
        ])
        .arg(&obj)
        .status()
        .expect("Falha ao executar windres para o ícone do aplicativo");
    assert!(status.success(), "windres falhou com status {status}");
    println!("cargo:rustc-link-arg-bins={}", obj.display());
}
