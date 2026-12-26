// Subsistema console preserva stdin/stdout quando iniciado pelo cliente MCP.
fn main() -> eframe::Result {
    if let Some(result) = vectra_scg::setup::cli() {
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(2);
        }
        return Ok(());
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--mcp-worker")) {
        vectra_scg::desktop::run(true)
    } else {
        if let Err(error) = vectra_scg::supervisor::run() {
            eprintln!("{error}");
            std::process::exit(2);
        }
        Ok(())
    }
}
