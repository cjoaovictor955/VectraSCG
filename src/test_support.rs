use crate::bridge::{Device, DeviceState, Tools, Transport};
use std::{
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

pub struct Fixture {
    pub dir: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        static HELPER: OnceLock<(Vec<u8>, std::fs::Permissions)> = OnceLock::new();
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/usb-test-fixtures");
        std::fs::create_dir_all(&root).unwrap();
        let fixture = loop {
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = root.join(format!("session-{}-{id}", std::process::id()));
            match std::fs::create_dir(&dir) {
                Ok(()) => break Self { dir },
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("Falha ao criar sessão USB simulada: {e}"),
            }
        };
        let adb = fixture
            .dir
            .join(format!("adb{}", std::env::consts::EXE_SUFFIX));
        let (bytes, permissions) = HELPER.get_or_init(|| {
            let compiler = PathBuf::from(env!("CARGO"))
                .with_file_name(format!("rustc{}", std::env::consts::EXE_SUFFIX));
            let output = std::process::Command::new(compiler)
                .arg("--edition=2024")
                .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/usb_helper.rs"))
                .arg("-o")
                .arg(&adb)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            (
                std::fs::read(&adb).unwrap(),
                std::fs::metadata(&adb).unwrap().permissions(),
            )
        });
        if !adb.exists() {
            std::fs::write(&adb, bytes).unwrap();
            std::fs::set_permissions(&adb, permissions.clone()).unwrap();
        }
        let scrcpy = fixture
            .dir
            .join(format!("scrcpy{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(adb, scrcpy).unwrap();
        fixture
    }

    pub fn tools(&self) -> Tools {
        Tools {
            adb: Some(
                self.dir
                    .join(format!("adb{}", std::env::consts::EXE_SUFFIX)),
            ),
            scrcpy: Some(
                self.dir
                    .join(format!("scrcpy{}", std::env::consts::EXE_SUFFIX)),
            ),
        }
    }

    pub fn device(&self) -> Device {
        Device {
            serial: "VECTRA-TEST".into(),
            model: "Android de teste (simulado)".into(),
            product: String::new(),
            state: DeviceState::Ready,
            transport: Transport::Usb,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // O teste de pipes deixa um neto de curta duração com o executável aberto no Windows.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
        loop {
            match std::fs::remove_dir_all(&self.dir) {
                Ok(()) => return,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
                Err(e)
                    if cfg!(windows)
                        && matches!(e.raw_os_error(), Some(5 | 32 | 145))
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                Err(e) => {
                    eprintln!("Falha ao limpar sessão simulada {:?}: {e}", self.dir);
                    return;
                }
            }
        }
    }
}

#[test]
fn fixture_removes_its_own_session_and_preserves_concurrent_sessions() {
    let first = Fixture::new();
    let second = Fixture::new();
    let dir = first.dir.clone();
    drop(first);
    assert!(!dir.exists());
    assert!(second.tools().adb.unwrap().is_file());
}
