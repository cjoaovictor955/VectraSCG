//! Cópias explícitas PC → Android, separadas do worker de controle e sem instalar APKs.
use crate::process;
use std::{
    collections::{HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Destination {
    #[default]
    Downloads,
    Pictures,
    Documents,
}
impl Destination {
    pub fn label(self) -> &'static str {
        match self {
            Self::Downloads => "Downloads",
            Self::Pictures => "Imagens",
            Self::Documents => "Documentos",
        }
    }
    pub fn path(self) -> &'static str {
        match self {
            Self::Downloads => "/sdcard/Download/VectraSCG",
            Self::Pictures => "/sdcard/Pictures/VectraSCG",
            Self::Documents => "/sdcard/Documents/VectraSCG",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Queued,
    Preparing,
    Sending,
    Done,
    Cancelled,
    Failed,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Queued => "Na fila",
            Self::Preparing => "Preparando",
            Self::Sending => "Copiando",
            Self::Done => "Concluído",
            Self::Cancelled => "Cancelado",
            Self::Failed => "Falhou",
        }
    }
    pub fn active(self) -> bool {
        matches!(self, Self::Queued | Self::Preparing | Self::Sending)
    }
}

#[derive(Clone, Debug)]
pub struct Transfer {
    pub id: u64,
    pub title: String,
    pub status: Status,
    pub files: usize,
    pub done: usize,
    pub bytes: u64,
    pub copied: u64,
    push_time: Duration,
    pub destination: String,
    pub detail: String,
    cancelled: Arc<AtomicBool>,
}

impl Transfer {
    pub fn cancellation_requested(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    fn confirm_push(&mut self, bytes: u64, elapsed: Duration) {
        self.done += 1;
        self.copied += bytes;
        self.push_time += elapsed;
    }

    /// Bytes por segundo das chamadas push confirmadas, sem incluir fila ou pausas.
    pub(crate) fn confirmed_rate(&self) -> Option<u64> {
        if self.copied == 0 {
            return None;
        }
        let rate =
            (u128::from(self.copied) * 1_000_000_000).checked_div(self.push_time.as_nanos())?;
        u64::try_from(rate).ok()
    }
}

#[derive(Default)]
pub(crate) struct TransferSummary {
    pub active: usize,
    pub done: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub files: usize,
    pub copied: u64,
    pub can_control: bool,
}

impl TransferSummary {
    pub fn from_rows(rows: &VecDeque<Transfer>) -> Self {
        let mut summary = Self::default();
        for row in rows {
            match row.status {
                Status::Queued | Status::Preparing | Status::Sending => {
                    summary.active += 1;
                    summary.can_control = summary.can_control || !row.cancellation_requested();
                }
                Status::Done => summary.done += 1,
                Status::Failed => summary.failed += 1,
                Status::Cancelled => summary.cancelled += 1,
            }
            // Falhas e cancelamentos também podem ter cópias já confirmadas.
            summary.files = summary.files.saturating_add(row.done);
            summary.copied = summary.copied.saturating_add(row.copied);
        }
        summary
    }
}

#[derive(Default, Debug)]
pub struct Store {
    epoch: Arc<AtomicU64>,
    rows: Mutex<Arc<VecDeque<Transfer>>>,
    pending: AtomicBool,
    paused: AtomicBool,
    resumed: Condvar,
}
impl Store {
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }
    pub fn set_paused(&self, paused: bool) {
        let rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        if paused
            && !rows
                .iter()
                .any(|row| row.status.active() && !row.cancellation_requested())
        {
            return;
        }
        self.paused.store(paused, Ordering::SeqCst);
        if !paused {
            self.resumed.notify_one();
        }
    }
    fn wait_for_resume(&self, cancelled: &dyn Fn() -> bool, deadline: Option<Instant>) {
        let mut rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        while self.is_paused() && !cancelled() {
            // A mudança de geração é atômica e pode anteceder a destruição da sessão.
            let timeout = deadline
                .map(|end| end.saturating_duration_since(Instant::now()))
                .unwrap_or(Duration::MAX)
                .min(Duration::from_secs(1));
            (rows, _) = self
                .resumed
                .wait_timeout(rows, timeout)
                .unwrap_or_else(|e| e.into_inner());
        }
    }
    pub fn acknowledge(&self) {
        let _rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        self.pending.store(false, Ordering::SeqCst);
    }
    pub fn cancel(&self, id: u64) -> bool {
        let rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        let changed = rows
            .iter()
            .find(|row| row.id == id && row.status.active())
            .is_some_and(|row| !row.cancelled.swap(true, Ordering::SeqCst));
        if changed {
            self.resumed.notify_one();
        }
        changed
    }
    pub fn cancel_all(&self) {
        let rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        self.epoch.fetch_add(1, Ordering::SeqCst);
        // A marcação usa a mesma trava da publicação para não atingir lotes futuros.
        for row in rows.iter().filter(|row| row.status.active()) {
            row.cancelled.store(true, Ordering::SeqCst);
        }
        self.paused.store(false, Ordering::SeqCst);
        self.resumed.notify_one();
    }
    pub fn clear_finished(&self) {
        let mut rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        if rows.iter().any(|row| !row.status.active()) {
            Arc::make_mut(&mut rows).retain(|row| row.status.active());
        }
    }
    pub fn snapshot(&self) -> Arc<VecDeque<Transfer>> {
        let rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        self.pending.store(false, Ordering::SeqCst);
        Arc::clone(&rows)
    }
    fn edit(&self, id: u64, edit: impl FnOnce(&mut Transfer)) {
        let mut rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = rows.iter().position(|row| row.id == id) {
            // Um leitor pode percorrer a versão anterior sem manter a trava.
            edit(&mut Arc::make_mut(&mut rows)[index]);
            if self.is_paused()
                && !rows[index].status.active()
                && !rows.iter().any(|row| row.status.active())
            {
                self.paused.store(false, Ordering::SeqCst);
            }
        }
    }
}

type Notify = Arc<dyn Fn(Arc<Store>) + Send + Sync>;
struct Job {
    id: u64,
    paths: Vec<PathBuf>,
    target: Destination,
    epoch: u64,
    cancelled: Arc<AtomicBool>,
}
pub struct FileQueue {
    tx: Option<mpsc::SyncSender<Job>>,
    pub store: Arc<Store>,
    stopping: Arc<AtomicBool>,
    next: AtomicU64,
    notify: Notify,
    worker: Option<thread::JoinHandle<()>>,
}

fn notify(store: &Arc<Store>, callback: &Notify) {
    if !store.pending.swap(true, Ordering::SeqCst) {
        callback(store.clone());
    }
}

impl FileQueue {
    pub fn new(
        adb: PathBuf,
        serial: String,
        generation: u64,
        deadline: Option<Instant>,
        token: Arc<AtomicU64>,
        callback: Notify,
    ) -> Self {
        let (tx, rx) = mpsc::sync_channel::<Job>(16);
        let store = Arc::new(Store::default());
        let epoch = store.epoch.clone();
        let stopping = Arc::new(AtomicBool::new(false));
        let (state, cancel_epoch, stop, emit) = (
            store.clone(),
            epoch.clone(),
            stopping.clone(),
            callback.clone(),
        );
        let worker = thread::spawn(move || {
            loop {
                if stop.load(Ordering::SeqCst) {
                    for job in rx.try_iter() {
                        state.edit(job.id, |row| {
                            row.status = Status::Cancelled;
                            row.detail = "Sessão encerrada.".into();
                        });
                    }
                    notify(&state, &emit);
                    break;
                }
                let Ok(job) = rx.recv() else { break };
                let cancelled = || {
                    stop.load(Ordering::SeqCst)
                        || token.load(Ordering::SeqCst) != generation
                        || cancel_epoch.load(Ordering::SeqCst) != job.epoch
                        || job.cancelled.load(Ordering::SeqCst)
                        || deadline.is_some_and(|deadline| Instant::now() >= deadline)
                };
                let result = copy_job(&adb, &serial, &job, &cancelled, deadline, &state, &emit);
                state.edit(job.id, |row| match result {
                    Ok(()) => {
                        row.status = Status::Done;
                        row.detail = "Cópia confirmada pelo ADB. Originais preservados no PC.".into();
                    }
                    Err(_) if cancelled() => {
                        row.status = Status::Cancelled;
                        row.detail = "Cancelado. Arquivos já copiados ou parciais podem permanecer no destino.".into();
                    }
                    Err(error) => {
                        row.status = Status::Failed;
                        row.detail = error.chars().take(1200).collect();
                    }
                });
                notify(&state, &emit);
            }
        });
        Self {
            tx: Some(tx),
            store,
            stopping,
            next: AtomicU64::new(1),
            notify: callback,
            worker: Some(worker),
        }
    }

    pub fn enqueue(&self, paths: Vec<PathBuf>, target: Destination) -> Result<(), String> {
        if paths.is_empty() || paths.len() > 512 {
            return Err("Selecione entre 1 e 512 arquivos/pastas por envio.".into());
        }
        if self.stopping.load(Ordering::SeqCst) {
            return Err("A sessão de transferência foi encerrada.".into());
        }
        let tx = self
            .tx
            .as_ref()
            .ok_or("A sessão de transferência foi encerrada.")?;
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let title = if paths.len() == 1 {
            paths[0]
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            format!("{} itens selecionados", paths.len())
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        let epoch;
        {
            let mut rows = self.store.rows.lock().unwrap_or_else(|e| e.into_inner());
            let rows = Arc::make_mut(&mut rows);
            if rows.len() >= 50
                && let Some(index) = rows.iter().position(|row| !row.status.active())
            {
                rows.remove(index);
            }
            // Captura a geração de cancelamento antes de publicar a linha para a UI.
            epoch = self.store.epoch.load(Ordering::SeqCst);
            rows.push_back(Transfer {
                id,
                title,
                status: Status::Queued,
                files: 0,
                done: 0,
                bytes: 0,
                copied: 0,
                push_time: Duration::ZERO,
                destination: target.path().into(),
                detail: "Aguardando preparação.".into(),
                cancelled: cancelled.clone(),
            });
        }
        let result = tx.try_send(Job {
            id,
            paths,
            target,
            epoch,
            cancelled,
        });
        if result.is_err() {
            self.store.edit(id, |row| {
                row.status = Status::Failed;
                row.detail = "Fila cheia. Aguarde ou cancele os envios pendentes.".into();
            });
        }
        notify(&self.store, &self.notify);
        result.map_err(|_| "A fila de transferências está ocupada.".into())
    }
    pub fn cancel_all(&self) {
        self.store.cancel_all();
    }
}
impl Drop for FileQueue {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::SeqCst);
        self.cancel_all();
        // Fechar o único emissor acorda o worker mesmo com a fila vazia.
        self.tx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct Upload {
    source: PathBuf,
    relative: String,
    bytes: u64,
    modified: Option<SystemTime>,
}
impl Upload {
    fn verify_source(&self) -> Result<(), String> {
        let metadata = fs::symlink_metadata(&self.source)
            .map_err(|e| format!("Não foi possível conferir {}: {e}", self.source.display()))?;
        if !metadata.is_file() || crate::fs_support::is_link(&metadata) {
            return Err(
                "O arquivo de origem foi substituído por um link ou outro tipo; cópia recusada."
                    .into(),
            );
        }
        if metadata.len() != self.bytes || metadata.modified().ok() != self.modified {
            return Err("O arquivo mudou de tamanho ou data de modificação desde a preparação do envio. Confira o destino e envie novamente.".into());
        }
        Ok(())
    }
}
#[derive(Default)]
struct Plan {
    files: Vec<Upload>,
    directories: Vec<String>,
    bytes: u64,
}
fn component(path: &Path) -> Result<String, String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Nome de arquivo inválido para o Android.")?;
    if name.is_empty()
        || matches!(name, "." | "..")
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\'))
    {
        return Err("Nome de arquivo não permitido.".into());
    }
    Ok(name.into())
}
fn walk(
    source: &Path,
    relative: String,
    depth: usize,
    plan: &mut Plan,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    if cancelled() {
        return Err("Cancelado.".into());
    }
    if depth > 32 || plan.files.len() + plan.directories.len() >= 10000 {
        return Err(
            "O envio excede 10.000 entradas ou 32 níveis de pastas. Divida o envio.".into(),
        );
    }
    let metadata = fs::symlink_metadata(source)
        .map_err(|e| format!("Não foi possível ler {}: {e}", source.display()))?;
    if crate::fs_support::is_link(&metadata) {
        return Err(
            "Links simbólicos e junções não são copiados. Selecione os arquivos reais.".into(),
        );
    }
    if metadata.is_dir() {
        plan.directories.push(relative.clone());
        let mut names = HashSet::new();
        for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let name = component(&path)?;
            if !names.insert(name.to_lowercase()) {
                return Err("Uma pasta contém nomes que diferem apenas por maiúsculas/minúsculas. Renomeie-os antes de copiar ao armazenamento compartilhado do Android.".into());
            }
            walk(
                &path,
                format!("{relative}/{name}"),
                depth + 1,
                plan,
                cancelled,
            )?;
        }
    } else if metadata.is_file() {
        plan.bytes = plan
            .bytes
            .checked_add(metadata.len())
            .ok_or("Tamanho total excedido.")?;
        plan.files.push(Upload {
            source: source.to_path_buf(),
            relative,
            bytes: metadata.len(),
            modified: metadata.modified().ok(),
        });
    } else {
        return Err("Somente arquivos comuns e pastas podem ser copiados.".into());
    }
    Ok(())
}

fn prepare(paths: &[PathBuf], cancelled: &dyn Fn() -> bool) -> Result<Plan, String> {
    let mut plan = Plan::default();
    let mut names = HashSet::new();
    let mut seen = HashSet::new();
    for source in paths {
        if !source.is_absolute() {
            return Err("O caminho do arquivo precisa ser absoluto.".into());
        }
        if !seen.insert(source) {
            continue;
        }
        let original = component(source)?;
        let mut name = original.clone();
        let mut suffix = 2;
        while !names.insert(name.to_lowercase()) {
            name = format!("{suffix}-{original}");
            suffix += 1;
        }
        walk(source, name, 0, &mut plan, cancelled)?;
    }
    Ok(plan)
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

fn directory_batches(
    root: &str,
    directories: Vec<String>,
    mut send: impl FnMut(&[String]) -> Result<(), String>,
) -> Result<(), String> {
    // Materialize só o grupo atual de argumentos escapados, mesmo em árvores grandes.
    let mut batch = Vec::with_capacity(directories.len().min(64));
    let mut bytes = 0;
    for directory in directories {
        let path = quote(&format!("{root}/{directory}"));
        let len = path.len() + 1; // Inclui o separador recomposto pelo ADB.
        if len > 16_000 {
            return Err(
                "Caminho de destino excessivamente longo. Divida a estrutura de pastas.".into(),
            );
        }
        if batch.len() == 64 || bytes + len > 16_000 {
            send(&batch)?;
            batch.clear();
            bytes = 0;
        }
        bytes += len;
        batch.push(path);
    }
    if !batch.is_empty() {
        send(&batch)?;
    }
    Ok(())
}

fn copy_job(
    adb: &Path,
    serial: &str,
    job: &Job,
    cancelled: &dyn Fn() -> bool,
    deadline: Option<Instant>,
    state: &Arc<Store>,
    emit: &Notify,
) -> Result<(), String> {
    let update = |edit: &dyn Fn(&mut Transfer)| {
        state.edit(job.id, edit);
        notify(state, emit);
    };
    let checkpoint = || -> Result<(), String> {
        if state.is_paused() && !cancelled() {
            let mut detail = "Fila pausada.".to_owned();
            state.edit(job.id, |row| std::mem::swap(&mut row.detail, &mut detail));
            notify(state, emit);
            state.wait_for_resume(cancelled, deadline);
            state.edit(job.id, |row| row.detail = detail);
            notify(state, emit);
        }
        if cancelled() {
            return Err("Cancelado.".into());
        }
        Ok(())
    };
    checkpoint()?;
    update(&|row| {
        row.status = Status::Preparing;
        row.detail = "Verificando arquivos e pastas.".into();
    });
    let plan = prepare(&job.paths, cancelled)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    // Uma pasta exclusiva por lote evita sobrescrever arquivos existentes no Android.
    let root = format!(
        "{}/envio-{stamp}-{}-{}",
        job.target.path(),
        std::process::id(),
        job.id
    );
    update(&|row| {
        row.files = plan.files.len();
        row.bytes = plan.bytes;
        row.destination.clone_from(&root);
        row.status = Status::Sending;
        row.detail = "Preparando destino no Android.".into();
    });
    let run =
        |args: &[&str]| process::run_cancelable(adb, args, Duration::from_secs(1200), cancelled);
    checkpoint()?;
    run(&[
        "-s",
        serial,
        "shell",
        "mkdir",
        "-p",
        &quote(job.target.path()),
    ])?;
    // mkdir sem -p exige um lote novo, mesmo se relógio/PID/contador coincidirem.
    checkpoint()?;
    run(&["-s", serial, "shell", "mkdir", &quote(&root)])?;
    directory_batches(&root, plan.directories, |batch| {
        let mut args = vec!["-s", serial, "shell", "mkdir", "-p"];
        args.extend(batch.iter().map(String::as_str));
        checkpoint()?;
        run(&args)?;
        Ok(())
    })?;
    for file in &plan.files {
        checkpoint()?;
        let file_error = |error: String| format!("Falha em “{}”. {error}", file.relative);
        file.verify_source().map_err(file_error)?;
        let source = file
            .source
            .to_str()
            .ok_or("O caminho contém caracteres não suportados pelo ADB.")?;
        let destination = format!("{root}/{}", file.relative);
        update(&|row| {
            row.detail = format!("Copiando {}", file.relative);
        });
        let started = Instant::now();
        run(&["-s", serial, "push", source, &destination]).map_err(file_error)?;
        let elapsed = started.elapsed();
        file.verify_source().map_err(file_error)?;
        update(&|row| row.confirm_push(file.bytes, elapsed));
    }
    Ok(())
}

pub fn size_label(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GiB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history_fixture(count: u64) -> Store {
        let store = Store::default();
        Arc::make_mut(&mut store.rows.lock().unwrap()).extend((0..count).map(|id| Transfer {
            id,
            title: format!("Arquivo de exemplo {id}.png"),
            status: Status::Sending,
            files: 1,
            done: 0,
            bytes: 8000,
            copied: 0,
            push_time: Duration::ZERO,
            destination: format!("/sdcard/Download/VectraSCG/teste-{id}"),
            detail: "Transferência de teste da fila de arquivos.".into(),
            cancelled: Arc::new(AtomicBool::new(false)),
        }));
        store
    }

    #[test]
    fn average_rate_uses_total_confirmed_bytes_and_push_time() {
        let store = history_fixture(1);
        assert_eq!(store.snapshot()[0].confirmed_rate(), None);
        store.edit(0, |row| {
            row.files = 3;
            row.confirm_push(1000, Duration::from_millis(500));
            row.confirm_push(5000, Duration::from_secs(1));
            row.status = Status::Failed;
        });
        let rows = store.snapshot();
        assert_eq!((rows[0].done, rows[0].copied), (2, 6000));
        assert_eq!(rows[0].confirmed_rate(), Some(4000));
    }

    #[test]
    fn zero_bytes_or_unmeasurable_push_time_have_no_rate() {
        let store = history_fixture(2);
        store.edit(0, |row| row.confirm_push(0, Duration::from_secs(1)));
        store.edit(1, |row| row.confirm_push(8000, Duration::ZERO));
        assert!(
            store
                .snapshot()
                .iter()
                .all(|row| row.confirmed_rate().is_none())
        );
    }

    #[test]
    fn summary_counts_partial_results_and_respects_cancellation() {
        let store = history_fixture(4);
        store.edit(0, |row| {
            row.confirm_push(8000, Duration::from_secs(2));
            row.status = Status::Done;
        });
        store.edit(1, |row| {
            row.files = 2;
            row.confirm_push(100, Duration::from_secs(1));
            row.status = Status::Failed;
        });
        store.edit(2, |row| row.status = Status::Cancelled);
        assert!(store.cancel(3));
        let summary = TransferSummary::from_rows(&store.snapshot());
        assert_eq!(
            (
                summary.active,
                summary.done,
                summary.failed,
                summary.cancelled
            ),
            (1, 1, 1, 1)
        );
        assert_eq!((summary.files, summary.copied), (2, 8100));
        assert!(!summary.can_control);
        store.clear_finished();
        let summary = TransferSummary::from_rows(&store.snapshot());
        assert_eq!((summary.active, summary.files, summary.copied), (1, 0, 0));
    }

    #[test]
    fn directory_batches_count_escaped_bytes_and_stop_on_error() {
        let mut sizes = Vec::new();
        directory_batches(
            "r",
            vec!["a".repeat(15995), "b".into(), "'".into()],
            |batch| {
                sizes.push(batch.iter().map(|path| path.len() + 1).sum::<usize>());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(sizes, [16000, 16]);
        assert!(directory_batches("r", vec!["a".repeat(15996)], |_| panic!("oversized")).is_err());
        let mut calls = 0;
        let result = directory_batches("r", vec!["a".into(); 130], |batch| {
            calls += 1;
            assert_eq!(batch.len(), 64);
            Err("cancelled".into())
        });
        assert_eq!(result, Err("cancelled".into()));
        assert_eq!(calls, 1);
    }

    #[test]
    fn stable_transfer_snapshots_invalidate_on_edit_and_keep_live_cancellation() {
        let store = history_fixture(1);
        let before = store.snapshot();
        assert!(Arc::ptr_eq(&before, &store.snapshot()));
        assert!(store.cancel(0));
        assert!(before[0].cancellation_requested());
        store.edit(0, |row| row.status = Status::Cancelled);
        let after = store.snapshot();
        assert!(!Arc::ptr_eq(&before, &after));
        assert_eq!(before[0].status, Status::Sending);
        assert_eq!(after[0].status, Status::Cancelled);
        store.clear_finished();
        assert!(store.snapshot().is_empty());
    }

    #[test]
    #[ignore = "Medição optativa em release, sem Android"]
    fn measure_ownership_transfer_snapshot() {
        use std::hint::black_box;
        let store = history_fixture(50);
        black_box(store.snapshot());
        let legacy = || {
            let rows = store.rows.lock().unwrap();
            store.pending.store(false, Ordering::SeqCst);
            rows.iter().cloned().collect::<Vec<_>>()
        };
        assert_eq!(
            legacy().iter().map(|r| r.id).collect::<Vec<_>>(),
            store.snapshot().iter().map(|r| r.id).collect::<Vec<_>>()
        );
        let mut before = Vec::new();
        let mut after = Vec::new();
        for _ in 0..9 {
            let start = Instant::now();
            for _ in 0..1000 {
                black_box(legacy());
            }
            before.push(start.elapsed().as_nanos() / 1000);
            let start = Instant::now();
            for _ in 0..1000 {
                black_box(store.snapshot());
            }
            after.push(start.elapsed().as_nanos() / 1000);
        }
        before.sort_unstable();
        after.sort_unstable();
        println!(
            "50 linhas, ns/snapshot. Antes mediana {} máximo {}. Depois mediana {} máximo {}.",
            before[4], before[8], after[4], after[8]
        );
    }
    #[test]
    fn planned_files_reject_same_size_edits_and_non_file_replacements() {
        let fixture = crate::test_support::Fixture::new();
        let source = fixture.dir.join("source.bin");
        fs::write(&source, b"abcd").unwrap();
        let plan = prepare(std::slice::from_ref(&source), &|| false).unwrap();
        let file = &plan.files[0];
        assert!(file.verify_source().is_ok());
        let modified = file.modified.unwrap() + Duration::from_secs(5);
        fs::write(&source, b"wxyz").unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&source)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert!(file.verify_source().unwrap_err().contains("mudou"));
        fs::remove_file(&source).unwrap();
        fs::create_dir(&source).unwrap();
        assert!(file.verify_source().is_err());
    }
    #[test]
    fn exclusive_batches_and_batched_directories_protect_existing_data() {
        let fixture = crate::test_support::Fixture::new();
        let folder = fixture.dir.join("pastas");
        fs::create_dir(&folder).unwrap();
        for index in 0..100 {
            fs::create_dir(folder.join(format!("pasta-{index}"))).unwrap();
        }
        let file = folder.join("amostra.txt");
        fs::write(&file, b"safe").unwrap();
        let queue = FileQueue::new(
            fixture.tools().adb.unwrap(),
            fixture.device().serial,
            1,
            None,
            Arc::new(AtomicU64::new(1)),
            Arc::new(|_| {}),
        );
        queue.enqueue(vec![folder], Destination::Downloads).unwrap();
        assert_eq!(
            wait(&queue, |row| !row.status.active()).status,
            Status::Done
        );
        let log = fs::read_to_string(fixture.dir.join("mkdir.log")).unwrap();
        assert_eq!(
            log.lines().count(),
            4,
            "Duas preparações e dois lotes de até 64 diretórios"
        );
        assert!(!log.lines().nth(1).unwrap().contains("|-p|"));
        fs::write(fixture.dir.join("mkdir-conflict"), "").unwrap();
        queue.enqueue(vec![file], Destination::Downloads).unwrap();
        assert_eq!(
            wait(&queue, |row| row.id == 2 && !row.status.active()).status,
            Status::Failed
        );
        assert_eq!(
            fs::read_to_string(fixture.dir.join("push.log"))
                .unwrap()
                .lines()
                .count(),
            1,
            "O lote recusado não deve copiar sobre o destino existente"
        );
    }

    #[test]
    fn timer_cancels_uploads_even_if_the_bridge_has_not_polled_again() {
        let fixture = crate::test_support::Fixture::new();
        let file = fixture.dir.join("timer.txt");
        fs::write(&file, b"safe").unwrap();
        fs::write(fixture.dir.join("push-slow"), "").unwrap();
        let started = Instant::now();
        let queue = FileQueue::new(
            fixture.tools().adb.unwrap(),
            fixture.device().serial,
            1,
            Some(started + Duration::from_millis(300)),
            Arc::new(AtomicU64::new(1)),
            Arc::new(|_| {}),
        );
        queue.enqueue(vec![file], Destination::Downloads).unwrap();
        assert_eq!(
            wait(&queue, |row| !row.status.active()).status,
            Status::Cancelled
        );
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(!fixture.dir.join("push.log").exists());
    }
    fn wait(queue: &FileQueue, predicate: impl Fn(&Transfer) -> bool) -> Transfer {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(row) = queue
                .store
                .snapshot()
                .iter()
                .find(|row| predicate(row))
                .cloned()
            {
                return row;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Transferência não respondeu no prazo"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn queue_paused_after_first_file(
        fixture: &crate::test_support::Fixture,
        deadline: Option<Instant>,
    ) -> FileQueue {
        let pause_once = AtomicBool::new(true);
        let queue = FileQueue::new(
            fixture.tools().adb.unwrap(),
            fixture.device().serial,
            1,
            deadline,
            Arc::new(AtomicU64::new(1)),
            Arc::new(move |store| {
                if store
                    .snapshot()
                    .iter()
                    .any(|row| row.done == 1 && row.status.active())
                    && pause_once.swap(false, Ordering::SeqCst)
                {
                    store.set_paused(true);
                }
            }),
        );
        let first = fixture.dir.join("primeiro.txt");
        let second = fixture.dir.join("segundo.txt");
        fs::write(&first, b"abc").unwrap();
        fs::write(&second, b"defg").unwrap();
        queue
            .enqueue(vec![first, second], Destination::Downloads)
            .unwrap();
        let paused = wait(&queue, |row| row.detail == "Fila pausada.");
        assert_eq!((paused.done, paused.copied), (1, 3));
        assert!(paused.push_time > Duration::ZERO);
        assert_eq!(
            fs::read_to_string(fixture.dir.join("push.log"))
                .unwrap()
                .lines()
                .count(),
            1
        );
        queue
    }

    #[test]
    fn paused_queue_resumes_without_replaying_confirmed_files() {
        let fixture = crate::test_support::Fixture::new();
        let queue = queue_paused_after_first_file(&fixture, None);
        queue.store.set_paused(false);
        let row = wait(&queue, |row| !row.status.active());
        assert_eq!((row.status, row.done, row.copied), (Status::Done, 2, 7));
        assert_eq!(
            fs::read_to_string(fixture.dir.join("push.log"))
                .unwrap()
                .lines()
                .count(),
            2
        );
    }

    #[test]
    fn paused_queue_checks_changed_sources_before_resuming() {
        let fixture = crate::test_support::Fixture::new();
        let queue = queue_paused_after_first_file(&fixture, None);
        fs::write(fixture.dir.join("segundo.txt"), b"alterado").unwrap();
        queue.store.set_paused(false);
        let row = wait(&queue, |row| !row.status.active());
        assert_eq!((row.status, row.done, row.copied), (Status::Failed, 1, 3));
        assert!(row.detail.contains("segundo.txt"));
        assert_eq!(
            fs::read_to_string(fixture.dir.join("push.log"))
                .unwrap()
                .lines()
                .count(),
            1
        );
    }

    #[test]
    fn cancellation_and_expiration_wake_a_paused_queue() {
        for expire in [false, true] {
            let fixture = crate::test_support::Fixture::new();
            let deadline = expire.then(|| Instant::now() + Duration::from_secs(2));
            let queue = queue_paused_after_first_file(&fixture, deadline);
            if !expire {
                assert!(queue.store.cancel(1));
            }
            let row = wait(&queue, |row| !row.status.active());
            assert_eq!((row.status, row.done), (Status::Cancelled, 1));
            assert!(!queue.store.is_paused());
        }
    }
    #[test]
    fn copies_apk_as_data_and_reports_real_completion_without_deleting_source() {
        let fixture = crate::test_support::Fixture::new();
        let file = fixture.dir.join("ação ' teste.apk");
        fs::write(&file, b"arquivo de teste").unwrap();
        let token = Arc::new(AtomicU64::new(1));
        let queue = FileQueue::new(
            fixture.tools().adb.unwrap(),
            fixture.device().serial,
            1,
            None,
            token,
            Arc::new(|_| {}),
        );
        queue
            .enqueue(vec![file.clone()], Destination::Downloads)
            .unwrap();
        let row = wait(&queue, |row| !row.status.active());
        assert_eq!(row.status, Status::Done, "{}", row.detail);
        assert_eq!((row.done, row.files, row.copied), (1, 1, 16));
        assert_eq!(fs::read(&file).unwrap(), b"arquivo de teste");
        let received = fixture
            .dir
            .join("received")
            .join(row.destination.trim_start_matches('/'))
            .join(file.file_name().unwrap());
        assert_eq!(fs::read(received).unwrap(), b"arquivo de teste");
        assert!(
            !fs::read_to_string(fixture.dir.join("push.log"))
                .unwrap()
                .contains("install")
        );
    }
    #[test]
    fn cancellation_stops_current_client_and_next_batch_can_proceed() {
        let fixture = crate::test_support::Fixture::new();
        let file = fixture.dir.join("sample.txt");
        fs::write(&file, b"test").unwrap();
        fs::write(fixture.dir.join("push-slow"), "").unwrap();
        let token = Arc::new(AtomicU64::new(7));
        let queue = FileQueue::new(
            fixture.tools().adb.unwrap(),
            fixture.device().serial,
            7,
            None,
            token,
            Arc::new(|_| {}),
        );
        queue
            .enqueue(vec![file.clone()], Destination::Documents)
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while !fixture.dir.join("push-running").exists() {
            assert!(std::time::Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        queue.store.clear_finished();
        assert_eq!(
            queue.store.snapshot().len(),
            1,
            "Limpar histórico deve preservar o envio ativo"
        );
        queue.store.cancel_all();
        let row = wait(&queue, |row| row.status == Status::Cancelled);
        assert_eq!(row.done, 0);
        queue.store.clear_finished();
        assert!(queue.store.snapshot().is_empty());
        assert!(!fixture.dir.join("push.log").exists());
        fs::remove_file(fixture.dir.join("push-slow")).unwrap();
        queue.enqueue(vec![file], Destination::Documents).unwrap();
        assert_eq!(
            wait(&queue, |row| row.id == 2 && !row.status.active()).status,
            Status::Done
        );
    }
    #[test]
    fn cancelling_one_current_or_queued_batch_preserves_the_other_batches() {
        let fixture = crate::test_support::Fixture::new();
        let first = fixture.dir.join("atual.txt");
        let second = fixture.dir.join("cancelado.txt");
        let third = fixture.dir.join("mantido.txt");
        for file in [&first, &second, &third] {
            fs::write(file, b"conteudo").unwrap();
        }
        fs::write(fixture.dir.join("push-slow-file"), "atual.txt").unwrap();
        let queue = FileQueue::new(
            fixture.tools().adb.unwrap(),
            fixture.device().serial,
            1,
            None,
            Arc::new(AtomicU64::new(1)),
            Arc::new(|_| {}),
        );
        queue.enqueue(vec![first], Destination::Downloads).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !fixture.dir.join("push-running").exists() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
        queue.enqueue(vec![second], Destination::Downloads).unwrap();
        queue.enqueue(vec![third], Destination::Downloads).unwrap();
        assert!(queue.store.cancel(2));
        assert!(
            !queue.store.cancel(2),
            "Não solicita o mesmo cancelamento duas vezes"
        );
        assert!(queue.store.snapshot().iter().any(|row| {
            row.id == 2 && row.status == Status::Queued && row.cancellation_requested()
        }));
        assert!(queue.store.cancel(1));
        for id in [1, 2] {
            let row = wait(&queue, |row| row.id == id && !row.status.active());
            assert_eq!(row.status, Status::Cancelled);
            assert_eq!(row.copied, 0);
        }
        let row = wait(&queue, |row| row.id == 3 && !row.status.active());
        assert_eq!(row.status, Status::Done, "{}", row.detail);
        assert_eq!(row.copied, 8);
        assert!(!queue.store.cancel(3));
        assert!(!queue.store.cancel(100));
        let log = fs::read_to_string(fixture.dir.join("push.log")).unwrap();
        assert_eq!(log.lines().count(), 1);
        assert!(log.contains("mantido.txt"));
    }
    #[test]
    fn changed_generation_and_copy_errors_never_report_success() {
        let fixture = crate::test_support::Fixture::new();
        let file = fixture.dir.join("sample.txt");
        fs::write(&file, b"test").unwrap();
        let token = Arc::new(AtomicU64::new(1));
        let queue = FileQueue::new(
            fixture.tools().adb.unwrap(),
            fixture.device().serial,
            1,
            None,
            token.clone(),
            Arc::new(|_| {}),
        );
        fs::write(fixture.dir.join("push-fail"), "").unwrap();
        queue
            .enqueue(vec![file.clone()], Destination::Pictures)
            .unwrap();
        let failed = wait(&queue, |row| row.id == 1 && !row.status.active());
        assert_eq!(failed.status, Status::Failed);
        assert!(failed.detail.contains("sample.txt"));
        assert!(failed.detail.contains("espaço insuficiente"));
        token.store(2, Ordering::SeqCst);
        queue.enqueue(vec![file], Destination::Pictures).unwrap();
        assert_eq!(
            wait(&queue, |row| row.id == 2 && !row.status.active()).status,
            Status::Cancelled
        );
        assert!(!fixture.dir.join("push.log").exists());
    }
    #[test]
    fn prepares_folders_and_disambiguates_duplicate_names_without_modifying_sources() {
        let fixture = crate::test_support::Fixture::new();
        let a = fixture.dir.join("a");
        let b = fixture.dir.join("b");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        fs::write(a.join("ação ' teste.apk"), b"first").unwrap();
        fs::write(b.join("ação ' teste.apk"), b"second").unwrap();
        fs::write(a.join("foto.PNG"), b"a").unwrap();
        fs::write(b.join("FOTO.png"), b"b").unwrap();
        let case_plan = prepare(&[a.join("foto.PNG"), b.join("FOTO.png")], &|| false).unwrap();
        assert_eq!(case_plan.files[1].relative, "2-FOTO.png");
        fs::remove_file(a.join("foto.PNG")).unwrap();
        fs::remove_file(b.join("FOTO.png")).unwrap();
        let plan = prepare(
            &[
                a.join("ação ' teste.apk"),
                b.join("ação ' teste.apk"),
                a.clone(),
            ],
            &|| false,
        )
        .unwrap();
        assert_eq!(plan.files.len(), 3);
        assert_eq!(plan.bytes, 16);
        assert!(
            plan.files
                .iter()
                .any(|file| file.relative == "2-ação ' teste.apk")
        );
        assert!(plan.directories.contains(&"a".into()));
        assert!(prepare(&[PathBuf::from("relative.txt")], &|| false).is_err());
        assert!(prepare(&[a], &|| true).is_err());
        assert_eq!(quote("/sdcard/a'b"), "'/sdcard/a'\"'\"'b'");
    }
}
