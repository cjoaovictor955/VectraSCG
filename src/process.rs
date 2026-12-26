use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

pub fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_remove("ADB_SERVER_SOCKET")
        .env_remove("ANDROID_ADB_SERVER_ADDRESS")
        .env_remove("SCRCPY_SERVER_PATH")
        .env_remove("ANDROID_SERIAL")
        .env_remove("ANDROID_ADB_SERVER_PORT");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Evita janelas de terminal transitórias ao chamar ADB e scrcpy.
        cmd.creation_flags(0x0800_0000);
    }
    cmd.stdin(Stdio::null());
    cmd
}

fn read_limited(stream: impl Read, cancel: &AtomicBool) -> io::Result<Vec<u8>> {
    read_bounded(stream, cancel, 256 * 1024)
}

fn read_bounded(mut stream: impl Read, cancel: &AtomicBool, limit: usize) -> io::Result<Vec<u8>> {
    let mut output = Vec::new();
    let mut block = [0; 8192];
    let mut exceeded = false;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Leitura cancelada",
            ));
        }
        let count = stream.read(&mut block)?;
        if count == 0 {
            break;
        }
        if output.len() + count <= limit {
            output.extend_from_slice(&block[..count]);
        } else {
            exceeded = true;
        }
    }
    if exceeded {
        Err(io::Error::other(if limit == 256 * 1024 {
            "Resposta excedeu o limite de 256 KiB".into()
        } else {
            format!("Resposta excedeu o limite de {limit} bytes")
        }))
    } else {
        Ok(output)
    }
}

struct PipeTasks {
    cancel: Arc<AtomicBool>,
    cancel_on_drop: bool,
    threads: Vec<thread::JoinHandle<()>>,
    #[cfg(windows)]
    readers: Vec<std::os::windows::io::OwnedHandle>,
    #[cfg(windows)]
    input: Option<std::os::windows::io::OwnedHandle>,
}

impl Default for PipeTasks {
    fn default() -> Self {
        Self {
            cancel: Arc::new(AtomicBool::new(false)),
            cancel_on_drop: true,
            threads: Vec::new(),
            #[cfg(windows)]
            readers: Vec::new(),
            #[cfg(windows)]
            input: None,
        }
    }
}

impl Drop for PipeTasks {
    fn drop(&mut self) {
        if !self.cancel_on_drop {
            return;
        }
        self.cancel.store(true, Ordering::SeqCst);
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            let cleanup = Instant::now();
            // O cancelamento por handle cobre os pipes assíncronos do Windows.
            // As duplicatas mantêm os pipes válidos durante CancelIoEx.
            while self.threads.iter().any(|t| !t.is_finished()) {
                for pipe in self.readers.iter().chain(self.input.iter()) {
                    // Cancela apenas operações destes pipes; nenhum processo descendente.
                    unsafe {
                        windows_sys::Win32::System::IO::CancelIoEx(
                            pipe.as_raw_handle(),
                            std::ptr::null(),
                        );
                    }
                }
                if cleanup.elapsed() >= Duration::from_millis(100) {
                    break;
                }
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
}

#[cfg(test)]
pub fn run(program: &Path, args: &[&str], timeout: Duration) -> Result<String, String> {
    run_with_input(program, args, timeout, None)
}

#[cfg(test)]
pub fn run_with_input(
    program: &Path,
    args: &[&str],
    timeout: Duration,
    input: Option<&[u8]>,
) -> Result<String, String> {
    run_controlled(program, args, timeout, input, &|| false)
}

pub fn run_cancelable(
    program: &Path,
    args: &[&str],
    timeout: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Result<String, String> {
    run_controlled(program, args, timeout, None, cancelled)
}

pub fn run_with_input_cancelable(
    program: &Path,
    args: &[&str],
    timeout: Duration,
    input: &[u8],
    cancelled: &dyn Fn() -> bool,
) -> Result<String, String> {
    run_controlled(program, args, timeout, Some(input), cancelled)
}

fn run_controlled(
    program: &Path,
    args: &[&str],
    timeout: Duration,
    input: Option<&[u8]>,
    cancelled: &dyn Fn() -> bool,
) -> Result<String, String> {
    run_bytes(program, args, timeout, input, cancelled, 256 * 1024, None)
        .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned())
}

pub fn capture_png(
    program: &Path,
    serial: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, String> {
    let bytes = run_bytes(
        program,
        &["-s", serial, "exec-out", "screencap", "-p"],
        Duration::from_secs(10),
        None,
        cancelled,
        16 * 1024 * 1024,
        None,
    )?;
    crate::image_io::validate_png(&bytes, cancelled)?;
    Ok(bytes)
}

fn format_failure_detail(stderr: &[u8], stdout: &[u8]) -> String {
    let raw = if !String::from_utf8_lossy(stderr).trim().is_empty() {
        stderr
    } else {
        stdout
    };
    if raw.starts_with(b"\x89PNG\r\n\x1a\n")
        || raw
            .iter()
            .take(512)
            .any(|&b| b == 0 || (b < 0x20 && !matches!(b, b'\n' | b'\r' | b'\t')))
    {
        return format!("saída binária omitida ({} bytes)", raw.len());
    }
    let text = String::from_utf8_lossy(raw);
    let trimmed = text.trim();
    const MAX_DETAIL_BYTES: usize = 1024;
    if trimmed.len() <= MAX_DETAIL_BYTES {
        trimmed.to_owned()
    } else {
        let mut cut = MAX_DETAIL_BYTES;
        while !trimmed.is_char_boundary(cut) {
            cut -= 1;
        }
        format!("{}...", trimmed[..cut].trim_end())
    }
}

fn run_bytes(
    program: &Path,
    args: &[&str],
    timeout: Duration,
    input: Option<&[u8]>,
    cancelled: &dyn Fn() -> bool,
    output_limit: usize,
    cwd: Option<&Path>,
) -> Result<Vec<u8>, String> {
    let start = Instant::now();
    // Uma sessão invalidada não deve iniciar outro cliente ADB durante a cópia.
    if cancelled() {
        return Err("Operação cancelada.".into());
    }
    let mut cmd = command(program);
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
        workspace_environment(&mut cmd, program);
    }
    let mut child = cmd
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Não foi possível executar {}: {e}", program.display()))?;
    let stdout = child.stdout.take().ok_or("Saída indisponível")?;
    let stderr = child.stderr.take().ok_or("Diagnóstico indisponível")?;
    enum Completed {
        Output(io::Result<Vec<u8>>),
        Diagnostic(io::Result<Vec<u8>>),
        Input(io::Result<()>),
    }
    let (tx, rx) = mpsc::channel();
    let mut pipes = PipeTasks::default();
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        let duplicates = (|| -> io::Result<()> {
            pipes.readers.push(stdout.as_handle().try_clone_to_owned()?);
            pipes.readers.push(stderr.as_handle().try_clone_to_owned()?);
            pipes.input = child
                .stdin
                .as_ref()
                .map(|stdin| stdin.as_handle().try_clone_to_owned())
                .transpose()?;
            Ok(())
        })();
        if let Err(error) = duplicates {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("Não foi possível preparar os pipes: {error}"));
        }
    }
    let out_tx = tx.clone();
    let cancel = pipes.cancel.clone();
    pipes.threads.push(thread::spawn(move || {
        let _ = out_tx.send(Completed::Output(read_bounded(
            stdout,
            &cancel,
            output_limit,
        )));
    }));
    let err_tx = tx.clone();
    let cancel = pipes.cancel.clone();
    pipes.threads.push(thread::spawn(move || {
        let _ = err_tx.send(Completed::Diagnostic(read_limited(stderr, &cancel)));
    }));
    let mut input_result = Some(Ok(()));
    if let Some(input) = input {
        input_result = None;
        let input = input.to_vec();
        let stdin = child.stdin.take();
        let cancel = pipes.cancel.clone();
        pipes.threads.push(thread::spawn(move || {
            let result = stdin
                .ok_or_else(|| io::Error::other("Entrada indisponível"))
                .and_then(|mut stdin| {
                    let mut pending = input.as_slice();
                    while !pending.is_empty() {
                        if cancel.load(Ordering::SeqCst) {
                            return Err(io::Error::new(
                                io::ErrorKind::Interrupted,
                                "Escrita cancelada",
                            ));
                        }
                        match stdin.write(pending) {
                            Ok(0) => {
                                return Err(io::Error::new(
                                    io::ErrorKind::WriteZero,
                                    "Pipe fechado",
                                ));
                            }
                            Ok(n) => pending = &pending[n..],
                            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                            Err(e) => return Err(e),
                        }
                    }
                    Ok(())
                });
            let _ = tx.send(Completed::Input(result));
        }));
    } else {
        drop(tx);
    }
    let mut output = None;
    let mut diagnostic = None;
    let mut status = None;
    let result = loop {
        if cancelled() {
            break Err("Operação cancelada.".to_owned());
        }
        if status.is_none() {
            match child.try_wait() {
                Ok(next) => status = next,
                Err(e) => break Err(format!("Erro ao acompanhar processo: {e}")),
            }
        }
        if status.is_some() && output.is_some() && diagnostic.is_some() && input_result.is_some() {
            break Ok(());
        }
        let remaining = timeout.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            break Err(
                "Tempo limite da operação excedido. Confira conexão e autorização.".to_owned(),
            );
        }
        // O mesmo prazo cobre stdin, o processo e EOF nos dois pipes. Um descendente
        // pode herdar os pipes; join() aqui bloquearia mesmo após matar o cliente ADB.
        match rx.recv_timeout(remaining.min(Duration::from_millis(20))) {
            Ok(Completed::Output(value)) => output = Some(value),
            Ok(Completed::Diagnostic(value)) => diagnostic = Some(value),
            Ok(Completed::Input(value)) => {
                input_result = Some(value);
                // O filho só recebe EOF quando todas as cópias do escritor fecham.
                #[cfg(windows)]
                {
                    pipes.input = None;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if output.is_none() || diagnostic.is_none() || input_result.is_none() {
                    break Err("Falha na comunicação com os pipes do processo.".to_owned());
                }
                thread::sleep(remaining.min(Duration::from_millis(20)));
            }
        }
    };
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    } else {
        pipes.cancel_on_drop = false;
    }
    drop(pipes);
    result?;
    let mut stdout = output.unwrap().map_err(|e| e.to_string())?;
    let stderr = diagnostic.unwrap().map_err(|e| e.to_string())?;
    let status = status.unwrap();
    if !status.success() {
        if cwd.is_some() {
            return Err(format!(
                "Cargo recusado ({status}):\n{}\n{}",
                String::from_utf8_lossy(&stdout).trim(),
                String::from_utf8_lossy(&stderr).trim()
            ));
        }
        let detail = format_failure_detail(&stderr, &stdout);
        return Err(format!("Operação recusada ({status}): {detail}"));
    }
    input_result
        .unwrap()
        .map_err(|e| format!("Não foi possível enviar a entrada ao ADB: {e}"))?;
    if cwd.is_some() {
        stdout.extend_from_slice(b"\n");
        stdout.extend_from_slice(&stderr);
    }
    Ok(stdout)
}

pub fn run_workspace(
    program: &Path,
    args: &[&str],
    cwd: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<String, String> {
    run_bytes(
        program,
        args,
        Duration::from_secs(180),
        None,
        cancelled,
        256 * 1024,
        Some(cwd),
    )
    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn workspace_environment(cmd: &mut Command, cargo: &Path) {
    let mut paths: Vec<_> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    if let Some(bin) = cargo.parent() {
        paths.insert(0, bin.to_path_buf());
    }
    #[cfg(windows)]
    if !paths.iter().any(|bin| bin.join("gcc.exe").is_file())
        && let Some(programs) = std::env::var_os("ProgramFiles")
        && let Ok(entries) = std::fs::read_dir(Path::new(&programs).join("JetBrains"))
    {
        // Reutiliza o linker local como o empacotador; só altera o ambiente do filho.
        let mut bins: Vec<_> = entries
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("CLion"))
            .map(|entry| entry.path().join("bin/mingw/bin"))
            .filter(|bin| bin.join("gcc.exe").is_file())
            .collect();
        bins.sort();
        if let Some(bin) = bins.pop() {
            paths.insert(0, bin);
        }
    }
    if let Ok(path) = std::env::join_paths(paths) {
        cmd.env("PATH", path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_request_is_rejected_before_launching_a_program() {
        // Caminho inexistente: tentar spawn produziria outro erro, não cancelamento.
        let error = run_cancelable(
            Path::new("programa-que-nao-deve-ser-iniciado-vectra.exe"),
            &[],
            Duration::from_secs(1),
            &|| true,
        )
        .unwrap_err();
        assert_eq!(error, "Operação cancelada.");
    }
    #[test]
    fn bounds_subprocess_output() {
        let cancel = AtomicBool::new(false);
        assert_eq!(read_limited(&b"ok"[..], &cancel).unwrap(), b"ok");
        assert!(read_limited(vec![0; 256 * 1024 + 1].as_slice(), &cancel).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn cancelling_pipe_read_releases_reader_even_when_the_writer_is_alive() {
        let fixture = crate::test_support::Fixture::new();
        let mut child = command(&fixture.tools().adb.unwrap())
            .arg("--sleep")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let mut pipes = PipeTasks::default();
        use std::os::windows::io::AsHandle;
        pipes
            .readers
            .push(stdout.as_handle().try_clone_to_owned().unwrap());
        let cancel = pipes.cancel.clone();
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        struct NotifyRead {
            pipe: std::process::ChildStdout,
            ready: Option<mpsc::Sender<()>>,
        }
        impl Read for NotifyRead {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                if let Some(ready) = self.ready.take() {
                    let _ = ready.send(());
                }
                self.pipe.read(buffer)
            }
        }
        pipes.threads.push(thread::spawn(move || {
            let result = read_limited(
                NotifyRead {
                    pipe: stdout,
                    ready: Some(ready_tx),
                },
                &cancel,
            );
            let _ = tx.send(result.is_err());
        }));
        ready_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        drop(pipes);
        let released = rx.recv_timeout(Duration::from_secs(1));
        let still_alive = child.try_wait().unwrap().is_none();
        let _ = child.kill();
        let _ = child.wait();
        assert!(still_alive);
        assert_eq!(
            released,
            Ok(true),
            "O cancelamento deve liberar a thread sem depender de EOF"
        );
    }

    #[test]
    fn deadline_includes_blocked_stdin_and_inherited_output_pipes() {
        let fixture = crate::test_support::Fixture::new();
        let adb = fixture.tools().adb.unwrap();
        for (args, input) in [
            (vec!["--sleep"], Some(vec![b'x'; 1024 * 1024])),
            (vec!["--inherit-output"], None),
        ] {
            let start = Instant::now();
            let error = run_with_input(&adb, &args, Duration::from_millis(200), input.as_deref())
                .unwrap_err();
            assert!(error.contains("Tempo limite"), "{error}");
            assert!(start.elapsed() < Duration::from_secs(3));
        }
    }

    #[test]
    fn subprocess_has_deadline_and_preserves_error_diagnostic() {
        let fixture = crate::test_support::Fixture::new();
        let adb = fixture.tools().adb.unwrap();
        let start = Instant::now();
        let error = run(&adb, &["--sleep"], Duration::from_millis(150)).unwrap_err();
        assert!(error.contains("Tempo limite"));
        assert!(start.elapsed() < Duration::from_secs(3));
        let error = run(&adb, &["--fail"], Duration::from_secs(2)).unwrap_err();
        assert!(error.contains("autorização recusada"));
        let error =
            run_workspace(&adb, &["--workspace-fail"], &fixture.dir, &|| false).unwrap_err();
        assert!(
            error.contains("assertion failed: fixture") && error.contains("test failed"),
            "{error}"
        );
        assert!(
            run(&adb, &["--large-output"], Duration::from_secs(3))
                .unwrap_err()
                .contains("256 KiB")
        );
    }

    #[test]
    fn binary_failure_output_is_summarized_without_dumping_raw_bytes() {
        let png_bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDRbroken-stream";
        let summary = format_failure_detail(b"", png_bytes);
        assert!(summary.contains("saída binária omitida"));
        assert!(!summary.contains("IHDR"));
        assert_eq!(
            format_failure_detail(b"stderr diagnostic\n", png_bytes),
            "stderr diagnostic"
        );
    }
}
