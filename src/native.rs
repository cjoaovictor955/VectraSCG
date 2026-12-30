//! Alinha o vídeo SDL à moldura, preservando uma janela nativa com foco próprio.

#[cfg(windows)]
mod platform {
    use eframe::egui::Rect;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::{
        ffi::c_void,
        path::PathBuf,
        ptr,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, AtomicU8, Ordering},
            mpsc,
        },
        thread,
        time::Duration,
    };
    use windows_sys::Win32::{
        Foundation::{GetLastError, HWND, LPARAM, POINT, RECT, SetLastError},
        Graphics::Gdi::ClientToScreen,
        UI::WindowsAndMessaging::{
            EnumWindows, GWL_STYLE, GWLP_HWNDPARENT, GetClientRect, GetForegroundWindow,
            GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
            IsWindowVisible, SW_HIDE, SW_SHOWNA, SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW,
            SetWindowPos, ShowWindowAsync, WS_CAPTION, WS_CHILD, WS_POPUP, WS_THICKFRAME,
        },
    };

    pub struct EscapeHotkey {
        requested: Arc<AtomicU8>,
        available: Arc<AtomicBool>,
        view_available: Arc<AtomicBool>,
        stop: mpsc::Sender<()>,
        worker: Option<thread::JoinHandle<()>>,
    }

    impl EscapeHotkey {
        pub fn new(ctx: eframe::egui::Context) -> Self {
            use windows_sys::Win32::UI::{
                Input::KeyboardAndMouse::{
                    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_F8,
                },
                WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, WM_HOTKEY},
            };
            let requested = Arc::new(AtomicU8::new(0));
            let available = Arc::new(AtomicBool::new(false));
            let view_available = Arc::new(AtomicBool::new(false));
            let request = requested.clone();
            let registered = available.clone();
            let registered_view = view_available.clone();
            let (stop, rx) = mpsc::channel();
            let worker = thread::spawn(move || {
                let mut mask = 0u8;
                for index in 0..4 {
                    if unsafe {
                        RegisterHotKey(
                            ptr::null_mut(),
                            index + 1,
                            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                            u32::from(VK_F8) + index as u32,
                        )
                    } != 0
                    {
                        mask |= 1 << index;
                    }
                }
                registered.store(mask & 1 != 0, Ordering::SeqCst);
                registered_view.store(mask & 2 != 0, Ordering::SeqCst);
                ctx.request_repaint();
                if mask == 0 {
                    return;
                }
                loop {
                    let mut message = MSG::default();
                    while unsafe {
                        PeekMessageW(
                            &mut message,
                            ptr::null_mut(),
                            WM_HOTKEY,
                            WM_HOTKEY,
                            PM_REMOVE,
                        )
                    } != 0
                    {
                        if (1..=4).contains(&message.wParam) {
                            request.fetch_or(1 << (message.wParam - 1), Ordering::SeqCst);
                            ctx.request_repaint();
                        }
                    }
                    match rx.recv_timeout(Duration::from_millis(10)) {
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        _ => break,
                    }
                }
                for index in 0..4 {
                    if mask & (1 << index) != 0 {
                        unsafe {
                            UnregisterHotKey(ptr::null_mut(), index + 1);
                        }
                    }
                }
                registered.store(false, Ordering::SeqCst);
                registered_view.store(false, Ordering::SeqCst);
            });
            Self {
                requested,
                available,
                view_available,
                stop,
                worker: Some(worker),
            }
        }

        pub fn take_requested(&self) -> bool {
            self.requested.fetch_and(!1, Ordering::SeqCst) & 1 != 0
        }
        pub fn take_view_actions(&self) -> u8 {
            self.requested.fetch_and(1, Ordering::SeqCst) & !1
        }
        pub fn available(&self) -> bool {
            self.available.load(Ordering::SeqCst)
        }
        pub fn compact_available(&self) -> bool {
            self.view_available.load(Ordering::SeqCst)
        }
    }

    impl Drop for EscapeHotkey {
        fn drop(&mut self) {
            let _ = self.stop.send(());
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }

    pub fn pick_files(frame: &eframe::Frame) -> Result<Option<Vec<PathBuf>>, String> {
        use windows_sys::Win32::UI::Controls::Dialogs::{
            CommDlgExtendedError, GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_DONTADDTORECENT,
            OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        };
        let handle = frame.window_handle().map_err(|e| e.to_string())?;
        let parent = match handle.as_raw() {
            RawWindowHandle::Win32(window) => window.hwnd.get() as HWND,
            _ => return Err("Seletor de arquivos disponível no Windows.".into()),
        };
        let mut buffer = vec![0u16; 65536];
        let filter: Vec<u16> = "Todos os arquivos\0*.*\0\0".encode_utf16().collect();
        let title: Vec<u16> = "Copiar arquivos para o Android\0".encode_utf16().collect();
        let mut dialog = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: parent,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: buffer.as_mut_ptr(),
            nMaxFile: buffer.len() as u32,
            lpstrTitle: title.as_ptr(),
            Flags: OFN_EXPLORER
                | OFN_ALLOWMULTISELECT
                | OFN_FILEMUSTEXIST
                | OFN_PATHMUSTEXIST
                | OFN_NOCHANGEDIR
                | OFN_DONTADDTORECENT,
            ..Default::default()
        };
        // Chamada síncrona: frame/HWND, buffer, título e filtro vivem até seu retorno;
        // nMaxFile limita a escrita ao buffer UTF-16 alocado nesta função.
        if unsafe { GetOpenFileNameW(&mut dialog) } != 0 {
            return Ok(Some(dialog_paths(&buffer)));
        }
        let error = unsafe { CommDlgExtendedError() };
        if error == 0 {
            Ok(None)
        } else {
            Err(format!(
                "Não foi possível selecionar os arquivos (erro {error}). Tente selecionar menos itens."
            ))
        }
    }

    fn dialog_paths(buffer: &[u16]) -> Vec<PathBuf> {
        use std::os::windows::ffi::OsStringExt;
        let parts: Vec<_> = buffer
            .split(|value| *value == 0)
            .take_while(|part| !part.is_empty())
            .map(std::ffi::OsString::from_wide)
            .collect();
        match parts.as_slice() {
            [] => Vec::new(),
            [single] => vec![PathBuf::from(single)],
            [folder, files @ ..] => files
                .iter()
                .map(|file| PathBuf::from(folder).join(file))
                .collect(),
        }
    }

    struct Search<'a> {
        pid: u32,
        title: &'a str,
        found: HWND,
    }

    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> i32 {
        // EnumWindows chama este callback de forma síncrona; data vive até seu retorno.
        let search = unsafe { &mut *(data as *mut Search<'_>) };
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        if pid != search.pid {
            return 1;
        }
        let mut title = [0u16; 512];
        let len = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
        if len <= 0 {
            return 1;
        }
        // scrcpy/SDL cria uma janela oculta antes de inicializar o renderer; o primeiro
        // frame torna a janela visível. Incorporar antes disso captura um HWND transitório.
        if String::from_utf16_lossy(&title[..len as usize]) == search.title
            && unsafe { IsWindowVisible(hwnd) } != 0
        {
            search.found = hwnd;
            return 0;
        }
        1
    }

    struct FrameFollower {
        position: Arc<Mutex<Option<[i32; 2]>>>,
        failed: Arc<AtomicBool>,
        wake: Option<mpsc::SyncSender<()>>,
        worker: Option<thread::JoinHandle<()>>,
    }

    impl FrameFollower {
        fn new(hwnd: HWND, parent: HWND, pid: u32) -> Self {
            let position = Arc::new(Mutex::new(None::<[i32; 2]>));
            let failed = Arc::new(AtomicBool::new(false));
            let shared = position.clone();
            let failure = failed.clone();
            let (wake, rx) = mpsc::sync_channel(1);
            let child_handle = hwnd as usize;
            let parent_handle = parent as usize;
            let owner_pid = std::process::id();
            let worker = thread::spawn(move || {
                let hwnd = child_handle as HWND;
                let parent = parent_handle as HWND;
                let mut last = None;
                let mut tracking = false;
                loop {
                    // Sem vídeo na página, somente a retomada ou o fechamento do canal
                    // acorda esta thread. O sinal não carrega coordenadas antigas.
                    if tracking {
                        if let Err(mpsc::RecvTimeoutError::Disconnected) =
                            rx.recv_timeout(Duration::from_millis(10))
                        {
                            break;
                        }
                    } else if rx.recv().is_err() {
                        break;
                    }
                    let position = match shared.lock() {
                        Ok(position) => *position,
                        Err(_) => break,
                    };
                    tracking = position.is_some();
                    let Some([x, y]) = position else {
                        last = None;
                        continue;
                    };
                    // O loop nativo de mover a janela pode bloquear o redraw egui.
                    // Segue a moldura sem renderizar frames e sem roubar o foco.
                    unsafe {
                        let mut current_pid = 0;
                        let mut parent_pid = 0;
                        GetWindowThreadProcessId(hwnd, &mut current_pid);
                        GetWindowThreadProcessId(parent, &mut parent_pid);
                        if current_pid != pid || parent_pid != owner_pid {
                            break;
                        }
                        if IsIconic(parent) == 0
                            && IsWindowVisible(parent) != 0
                            && IsWindowVisible(hwnd) != 0
                        {
                            let mut screen = POINT { x, y };
                            if ClientToScreen(parent, &mut screen) == 0 {
                                break;
                            }
                            let next = [screen.x, screen.y];
                            if last != Some(next) {
                                if SetWindowPos(
                                    hwnd,
                                    ptr::null_mut(),
                                    screen.x,
                                    screen.y,
                                    0,
                                    0,
                                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                                ) == 0
                                {
                                    failure.store(true, Ordering::SeqCst);
                                    break;
                                }
                                last = Some(next);
                            }
                        }
                    }
                }
            });
            Self {
                position,
                failed,
                wake: Some(wake),
                worker: Some(worker),
            }
        }

        fn set_position(&self, next: Option<[i32; 2]>) -> Result<(), String> {
            let mut position = self
                .position
                .lock()
                .map_err(|_| "Falha ao atualizar a posição do vídeo")?;
            let resume = position.is_none() && next.is_some();
            *position = next;
            drop(position);
            // Se o canal já estiver cheio, o sinal pendente lerá a posição mais recente.
            if resume
                && let Some(wake) = &self.wake
                && let Err(mpsc::TrySendError::Disconnected(_)) = wake.try_send(())
            {
                return Err("O acompanhamento da moldura foi encerrado.".into());
            }
            Ok(())
        }
    }

    impl Drop for FrameFollower {
        fn drop(&mut self) {
            self.wake.take();
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }

    fn video_bounds(rect: Rect, scale: f32, client: RECT) -> Option<[i32; 4]> {
        // O recorte do egui_glow arredonda as quatro bordas. Arredondar o tamanho
        // separadamente pode deslocar a borda direita ou inferior em um pixel.
        if !scale.is_finite() || scale <= 0.0 || !rect.is_positive() || !rect.size().is_finite() {
            return None;
        }
        let pixel = |point: f32| (point * scale).round() as i32;
        let x = pixel(rect.min.x).max(0);
        let y = pixel(rect.min.y).max(0);
        let right = pixel(rect.max.x).min(client.right);
        let bottom = pixel(rect.max.y).min(client.bottom);
        if x >= right || y >= bottom {
            return None;
        }
        Some([x, y, right - x, bottom - y])
    }

    pub struct MirrorWindow {
        hwnd: HWND,
        pid: u32,
        parent: HWND,
        last_rect: Option<[i32; 4]>,
        visible: bool,
        follower: FrameFollower,
    }

    impl MirrorWindow {
        pub fn set_on_top(&self, pinned: bool) -> Result<(), String> {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE,
            };
            if !self.owns_window() {
                return Err("A janela de vídeo foi encerrada.".into());
            }
            // owns_window confere HWND, PID e owner; não reposiciona nem ativa o vídeo.
            if unsafe {
                SetWindowPos(
                    self.hwnd,
                    if pinned { HWND_TOPMOST } else { HWND_NOTOPMOST },
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                )
            } == 0
            {
                return Err("Não foi possível fixar a janela do celular.".into());
            }
            Ok(())
        }
        pub fn attach(
            pid: u32,
            title: &str,
            frame: &eframe::Frame,
        ) -> Result<Option<Self>, String> {
            let handle = frame.window_handle().map_err(|e| e.to_string())?;
            let parent = match handle.as_raw() {
                RawWindowHandle::Win32(window) => window.hwnd.get() as *mut c_void,
                _ => return Err("A integração da moldura exige uma janela Windows.".into()),
            };
            Self::attach_to_parent(pid, title, parent)
        }

        fn attach_to_parent(pid: u32, title: &str, parent: HWND) -> Result<Option<Self>, String> {
            let mut search = Search {
                pid,
                title,
                found: ptr::null_mut(),
            };
            // A pesquisa valida simultaneamente PID e título exclusivo da sessão.
            unsafe {
                EnumWindows(Some(visit), (&mut search as *mut Search<'_>) as LPARAM);
            }
            if search.found.is_null() {
                return Ok(None);
            }
            let hwnd = search.found;
            unsafe {
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                // SDL 3 compara GetForegroundWindow() ao HWND do vídeo para decidir
                // o foco. WS_CHILD torna essa comparação impossível e quebra teclas.
                let embedded = (style & !((WS_CAPTION | WS_THICKFRAME | WS_CHILD) as isize))
                    | WS_POPUP as isize;
                SetLastError(0);
                if SetWindowLongPtrW(hwnd, GWL_STYLE, embedded) == 0 && GetLastError() != 0 {
                    return Err(format!("Falha ao preparar moldura: {}", GetLastError()));
                }
                SetLastError(0);
                if SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, parent as isize) == 0
                    && GetLastError() != 0
                {
                    return Err(format!(
                        "O Windows recusou associar a tela (erro {}). Use os programas no mesmo nível de privilégio.",
                        GetLastError()
                    ));
                }
                ShowWindowAsync(hwnd, SW_HIDE);
            }
            Ok(Some(Self {
                hwnd,
                pid,
                parent,
                last_rect: None,
                visible: false,
                follower: FrameFollower::new(hwnd, parent, pid),
            }))
        }

        pub fn place(
            &mut self,
            rect: Rect,
            pixels_per_point: f32,
            show: bool,
        ) -> Result<(), String> {
            unsafe {
                if !self.owns_window() {
                    return Err("A janela de espelhamento foi encerrada.".into());
                }
                if self.follower.failed.load(Ordering::SeqCst) {
                    return Err("O Windows não conseguiu acompanhar a posição da moldura.".into());
                }
                let parent_hidden = IsIconic(self.parent) != 0 || IsWindowVisible(self.parent) == 0;
                let bounds = if !show || parent_hidden {
                    None
                } else {
                    let mut client = RECT::default();
                    if GetClientRect(self.parent, &mut client) == 0 {
                        return Err("Não foi possível medir a janela.".into());
                    }
                    video_bounds(rect, pixels_per_point, client)
                };
                // Ocultar preserva a geometria do renderer: não redimensiona para 1 × 1 nem usa (-32000, -32000).
                let Some([x, y, w, h]) = bounds else {
                    if parent_hidden {
                        let _ = self.release_input();
                    } else {
                        self.release_input()?;
                    }
                    self.follower.set_position(None)?;
                    if self.visible {
                        if IsWindowVisible(self.hwnd) != 0
                            && ShowWindowAsync(self.hwnd, SW_HIDE) == 0
                        {
                            return Err("Não foi possível ocultar a tela espelhada.".into());
                        }
                        self.visible = false;
                    }
                    return Ok(());
                };
                self.follower.set_position(Some([x, y]))?;
                let mut origin = POINT { x, y };
                if ClientToScreen(self.parent, &mut origin) == 0 {
                    return Err("Não foi possível localizar a moldura na tela.".into());
                }
                let position = [origin.x, origin.y, w, h];
                let mut child_rect = RECT::default();
                if self.last_rect != Some(position)
                    || GetClientRect(self.hwnd, &mut child_rect) == 0
                    || child_rect.right != w
                    || child_rect.bottom != h
                {
                    let mut flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
                    if self.last_rect.is_none() {
                        flags |= SWP_FRAMECHANGED;
                    }
                    if SetWindowPos(self.hwnd, ptr::null_mut(), origin.x, origin.y, w, h, flags)
                        == 0
                    {
                        return Err(format!(
                            "Não foi possível posicionar a tela: {}",
                            GetLastError()
                        ));
                    }
                    self.last_rect = Some(position);
                }
                if self.visible != show {
                    if ShowWindowAsync(self.hwnd, SW_SHOWNA) == 0 {
                        return Err("Não foi possível exibir a tela espelhada.".into());
                    }
                    self.visible = show;
                }
            }
            Ok(())
        }

        pub fn input_focused(&self) -> bool {
            self.owns_window() && unsafe { GetForegroundWindow() == self.hwnd }
        }

        pub fn app_focused(&self) -> bool {
            let foreground = unsafe { GetForegroundWindow() };
            (!foreground.is_null() && foreground == self.parent) || self.input_focused()
        }

        pub fn focus_input(&mut self) -> Result<(), String> {
            if !self.owns_window() || !self.visible {
                return Err("A tela precisa estar visível para receber o teclado.".into());
            }
            if unsafe { SetForegroundWindow(self.hwnd) } == 0 {
                return Err("Clique na imagem do Android para direcionar o teclado.".into());
            }
            Ok(())
        }

        pub fn release_input(&mut self) -> Result<(), String> {
            if !self.owns_window() {
                return Err("A janela de espelhamento foi encerrada.".into());
            }
            // A mudança real de janela em primeiro plano gera FOCUS_LOST no SDL,
            // que desativa o modo relativo e libera as teclas no Android.
            if self.input_focused() && unsafe { SetForegroundWindow(self.parent) } == 0 {
                return Err(
                    "Não foi possível devolver o foco ao PC. Pressione e solte Alt.".into(),
                );
            }
            Ok(())
        }

        fn owns_window(&self) -> bool {
            let mut pid = 0;
            unsafe {
                IsWindow(self.hwnd) != 0
                    && GetWindowThreadProcessId(self.hwnd, &mut pid) != 0
                    && pid == self.pid
            }
        }
    }

    impl Drop for MirrorWindow {
        fn drop(&mut self) {
            let _ = self.release_input();
            unsafe {
                if self.owns_window() {
                    ShowWindowAsync(self.hwnd, SW_HIDE);
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn file_dialog_preserves_unicode_and_multiple_paths() {
            let single: Vec<u16> = "C:\\Dados\\ação.apk\0\0".encode_utf16().collect();
            assert_eq!(
                dialog_paths(&single),
                vec![PathBuf::from("C:\\Dados\\ação.apk")]
            );
            let multiple: Vec<u16> = "C:\\Dados\0ação.apk\0outro arquivo.txt\0\0"
                .encode_utf16()
                .collect();
            assert_eq!(
                dialog_paths(&multiple),
                vec![
                    PathBuf::from("C:\\Dados\\ação.apk"),
                    PathBuf::from("C:\\Dados\\outro arquivo.txt")
                ]
            );
            assert!(dialog_paths(&[0, 0]).is_empty());
        }
        use std::{
            io::Read,
            process::Stdio,
            thread,
            time::{Duration, Instant},
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetParent, IsWindowVisible, WS_OVERLAPPEDWINDOW,
            WS_VISIBLE,
        };

        struct TestWindow(HWND);
        impl TestWindow {
            fn new(title: &str) -> Self {
                let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
                let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
                let hwnd = unsafe {
                    CreateWindowExW(
                        0,
                        class.as_ptr(),
                        title.as_ptr(),
                        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                        -30000,
                        -30000,
                        400,
                        600,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null(),
                    )
                };
                assert!(!hwnd.is_null());
                Self(hwnd)
            }
        }
        impl Drop for TestWindow {
            fn drop(&mut self) {
                unsafe {
                    DestroyWindow(self.0);
                }
            }
        }

        #[test]
        #[ignore = "Requer VECTRA_HARDWARE_SERIAL autorizado; espelha somente leitura por 8 segundos em janela fora da tela"]
        fn real_scrcpy_survives_embedding() {
            use std::sync::{Arc, Mutex};
            use winit::platform::windows::EventLoopBuilderExtWindows;
            let serial = std::env::var("VECTRA_HARDWARE_SERIAL")
                .expect("Informe explicitamente o aparelho para este teste físico");
            let tools = crate::bridge::Tools::discover();
            let scrcpy = tools.scrcpy.unwrap();
            let title = format!("Vectra-readonly-hardware-test-{}", std::process::id());
            let mut child = crate::process::command(&scrcpy)
                .env("ADB", tools.adb.unwrap())
                .current_dir(scrcpy.parent().unwrap())
                .args([
                    "--serial",
                    &serial,
                    "--window-title",
                    &title,
                    "--no-control",
                    "--no-audio",
                    "--no-clipboard-autosync",
                    "--window-borderless",
                    "--window-x=-30000",
                    "--window-y=-30000",
                    "--window-width=420",
                    "--window-height=800",
                    "--no-window-aspect-ratio-lock",
                    "--max-size=1080",
                    "--time-limit=12",
                ])
                .arg("--render-driver=opengl")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let mut stdout = child.stdout.take().unwrap();
            let mut stderr = child.stderr.take().unwrap();
            let (out_tx, out_rx) = std::sync::mpsc::channel();
            let (err_tx, err_rx) = std::sync::mpsc::channel();
            thread::spawn(move || {
                let mut text = String::new();
                let _ = stdout.read_to_string(&mut text);
                let _ = out_tx.send(text);
            });
            thread::spawn(move || {
                let mut text = String::new();
                let _ = stderr.read_to_string(&mut text);
                let _ = err_tx.send(text);
            });
            struct HardwareApp {
                pid: u32,
                title: String,
                mirror: Option<MirrorWindow>,
                started: Instant,
                outcome: Arc<Mutex<(Option<String>, usize)>>,
                child: Arc<Mutex<std::process::Child>>,
                closing: bool,
            }
            impl eframe::App for HardwareApp {
                fn update(&mut self, ctx: &eframe::egui::Context, frame: &mut eframe::Frame) {
                    ctx.request_repaint_after(Duration::from_millis(50));
                    if self.closing {
                        if self.child.lock().unwrap().try_wait().unwrap().is_some() {
                            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                        } else if self.started.elapsed() > Duration::from_secs(14) {
                            self.outcome.lock().unwrap().0 =
                                Some("scrcpy não encerrou no prazo".into());
                            let _ = self.child.lock().unwrap().kill();
                            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                        }
                        return;
                    }
                    let result = (|| {
                        if self.mirror.is_none() {
                            self.mirror = MirrorWindow::attach(self.pid, &self.title, frame)?;
                        }
                        if let Some(mirror) = &mut self.mirror {
                            mirror.place(
                                Rect::from_min_size(
                                    eframe::egui::pos2(10.0, 20.0),
                                    eframe::egui::vec2(250.0, 500.0),
                                ),
                                ctx.pixels_per_point(),
                                self.started.elapsed().as_secs() % 3 != 2,
                            )?;
                            self.outcome.lock().unwrap().1 += 1;
                        }
                        Ok::<(), String>(())
                    })();
                    if let Err(error) = result {
                        self.outcome.lock().unwrap().0 = Some(error);
                        self.closing = true;
                    }
                    if self.started.elapsed() > Duration::from_secs(8) {
                        self.closing = true;
                    }
                    if self.closing {
                        use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
                        if let Some(mirror) = &self.mirror {
                            unsafe {
                                PostMessageW(mirror.hwnd, WM_CLOSE, 0, 0);
                            }
                        }
                    }
                }
            }
            let outcome = Arc::new(Mutex::new((None, 0)));
            let captured = outcome.clone();
            let pid = child.id();
            let child = Arc::new(Mutex::new(child));
            let app_child = child.clone();
            let options = eframe::NativeOptions {
                viewport: eframe::egui::ViewportBuilder::default()
                    .with_position([-30000.0, -30000.0])
                    .with_inner_size([400.0, 650.0]),
                renderer: eframe::Renderer::Glow,
                event_loop_builder: Some(Box::new(|builder| {
                    builder.with_any_thread(true);
                })),
                ..Default::default()
            };
            let gui_result = eframe::run_native(
                "Vectra-physical-readonly-test",
                options,
                Box::new(move |_| {
                    Ok(Box::new(HardwareApp {
                        pid,
                        title,
                        mirror: None,
                        started: Instant::now(),
                        outcome: captured,
                        child: app_child,
                        closing: false,
                    }))
                }),
            );
            let _ = child.lock().unwrap().wait();
            let stdout = out_rx
                .recv_timeout(Duration::from_secs(2))
                .unwrap_or_else(|_| "stdout ainda aberto por subprocesso".into());
            let stderr = err_rx
                .recv_timeout(Duration::from_secs(2))
                .unwrap_or_else(|_| "stderr ainda aberto por subprocesso".into());
            let (failure, placed) = &*outcome.lock().unwrap();
            assert!(gui_result.is_ok(), "{gui_result:?}");
            assert!(
                failure.is_none() && *placed > 50,
                "Falha {failure:?}; frames de posicionamento={placed}\n{stdout}\n{stderr}"
            );
            let diagnostic = format!("{stdout}\n{stderr}");
            assert!(
                diagnostic.contains("Renderer: opengl") && diagnostic.contains("Texture"),
                "O teste precisa confirmar vídeo decodificado no renderer integrado: {diagnostic}"
            );
            let size = diagnostic
                .lines()
                .find_map(crate::bridge::VideoSize::from_diagnostic)
                .expect("O parser precisa reconhecer a resolução real informada pelo scrcpy");
            eprintln!(
                "Espelhamento real somente leitura {} × {} sobreviveu à incorporação e ciclos de ocultação ({placed} verificações).",
                size.width, size.height
            );
        }

        #[test]
        fn waits_for_the_first_visible_video_window_before_embedding() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOW, ShowWindow};
            let title = format!("Vectra-not-ready-test-{}", std::process::id());
            let parent = TestWindow::new("Vectra-ready-parent");
            let child = TestWindow::new(&title);
            unsafe {
                ShowWindow(child.0, SW_HIDE);
            }
            assert!(
                MirrorWindow::attach_to_parent(std::process::id(), &title, parent.0)
                    .unwrap()
                    .is_none()
            );
            assert!(unsafe { GetParent(child.0) }.is_null());
            unsafe {
                ShowWindow(child.0, SW_SHOW);
            }
            let mirror = MirrorWindow::attach_to_parent(std::process::id(), &title, parent.0)
                .unwrap()
                .unwrap();
            assert_eq!(unsafe { GetParent(child.0) }, parent.0);
            drop(mirror);
        }

        #[test]
        fn embeds_only_matching_window_and_updates_geometry() {
            let title = format!("Vectra-native-test-{}", std::process::id());
            let parent = TestWindow::new("Vectra-native-parent");
            let child = TestWindow::new(&title);
            assert!(
                MirrorWindow::attach_to_parent(u32::MAX, &title, parent.0)
                    .unwrap()
                    .is_none()
            );
            let mut mirror = MirrorWindow::attach_to_parent(std::process::id(), &title, parent.0)
                .unwrap()
                .unwrap();
            assert_eq!(unsafe { GetParent(child.0) }, parent.0);
            use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, WS_EX_TOPMOST};
            mirror.set_on_top(true).unwrap();
            assert_ne!(
                unsafe { GetWindowLongPtrW(child.0, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST,
                0
            );
            mirror.set_on_top(false).unwrap();
            assert_eq!(
                unsafe { GetWindowLongPtrW(child.0, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST,
                0
            );
            let rect = Rect::from_min_size(
                eframe::egui::pos2(5.0, 8.0),
                eframe::egui::vec2(100.0, 150.0),
            );
            mirror.place(rect, 1.5, true).unwrap();
            let mut client = RECT::default();
            unsafe {
                GetClientRect(child.0, &mut client);
            }
            assert_eq!((client.right, client.bottom), (150, 225));
            mirror.place(Rect::NOTHING, 1.5, false).unwrap();
            unsafe {
                GetClientRect(child.0, &mut client);
            }
            assert_eq!(
                (client.right, client.bottom),
                (150, 225),
                "Ocultar não deve redimensionar o renderer"
            );
            // ShowWindowAsync é processado pela fila da janela, como no loop egui.
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
            };
            let mut message = MSG::default();
            unsafe {
                while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            assert_eq!(unsafe { IsWindowVisible(child.0) }, 0);
            let style = unsafe { GetWindowLongPtrW(child.0, GWL_STYLE) };
            assert_eq!(
                style & WS_CHILD as isize,
                0,
                "SDL precisa manter seu HWND como janela principal para receber teclas"
            );
            assert_ne!(style & WS_POPUP as isize, 0);
            use windows_sys::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor};
            assert_eq!(unsafe { GetAncestor(child.0, GA_ROOT) }, child.0);
            mirror.pid = u32::MAX;
            assert!(
                mirror.place(rect, 1.5, true).is_err(),
                "Um handle reutilizado por outro processo não pertence à sessão"
            );
            drop(mirror);
        }

        #[test]
        fn follower_coalesces_resumes_and_disconnects_while_hidden() {
            let (wake, rx) = mpsc::sync_channel(1);
            let follower = FrameFollower {
                position: Arc::new(Mutex::new(None)),
                failed: Arc::new(AtomicBool::new(false)),
                wake: Some(wake),
                worker: None,
            };
            follower.set_position(None).unwrap();
            assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty));
            follower.set_position(Some([1, 2])).unwrap();
            follower.set_position(None).unwrap();
            follower.set_position(Some([3, 4])).unwrap();
            assert_eq!(rx.try_recv(), Ok(()));
            assert_eq!(*follower.position.lock().unwrap(), Some([3, 4]));
            follower.set_position(Some([5, 6])).unwrap();
            follower.set_position(None).unwrap();
            assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty));
            drop(follower);
            assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected));
        }

        #[test]
        fn empty_video_intersections_do_not_request_a_one_pixel_window() {
            let client = RECT {
                right: 400,
                bottom: 600,
                ..Default::default()
            };
            for (x, y) in [(-100.0, 20.0), (20.0, -100.0), (320.0, 0.0), (0.0, 480.0)] {
                let rect =
                    Rect::from_min_size(eframe::egui::pos2(x, y), eframe::egui::Vec2::splat(100.0));
                assert_eq!(video_bounds(rect, 1.25, client), None, "{rect:?}");
            }
        }

        #[test]
        fn video_rounds_each_edge_at_fractional_dpi_and_clips_to_the_host() {
            use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
            let title = format!("Vectra-dpi-{}", std::process::id());
            let parent = TestWindow::new("Vectra-dpi-host");
            let child = TestWindow::new(&title);
            let mut mirror = MirrorWindow::attach_to_parent(std::process::id(), &title, parent.0)
                .unwrap()
                .unwrap();
            for (x, y, expected) in [(5.0, 7.0, [6, 9, 127, 187]), (-4.0, -8.0, [0, 0, 121, 178])] {
                let rect =
                    Rect::from_min_size(eframe::egui::pos2(x, y), eframe::egui::vec2(101.0, 150.0));
                mirror.place(rect, 1.25, true).unwrap();
                let mut origin = POINT::default();
                let mut actual = RECT::default();
                // Os dois HWND de teste vivem até o fim da função. Os buffers são locais.
                unsafe {
                    assert_ne!(ClientToScreen(parent.0, &mut origin), 0);
                    assert_ne!(GetWindowRect(child.0, &mut actual), 0);
                }
                assert_eq!(
                    [
                        actual.left - origin.x,
                        actual.top - origin.y,
                        actual.right - actual.left,
                        actual.bottom - actual.top
                    ],
                    expected
                );
            }
        }

        #[test]
        fn video_follows_host_movement_without_an_egui_redraw() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, GetWindowRect, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
            };
            let title = format!("Vectra-follower-{}", std::process::id());
            let parent = TestWindow::new("Vectra-follower-host");
            let child = TestWindow::new(&title);
            let mut mirror = MirrorWindow::attach_to_parent(std::process::id(), &title, parent.0)
                .unwrap()
                .unwrap();
            mirror
                .place(
                    Rect::from_min_size(
                        eframe::egui::pos2(12.0, 15.0),
                        eframe::egui::vec2(100.0, 150.0),
                    ),
                    1.0,
                    true,
                )
                .unwrap();
            unsafe {
                SetWindowPos(
                    parent.0,
                    ptr::null_mut(),
                    -29000,
                    -28000,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            let mut target = POINT { x: 12, y: 15 };
            unsafe {
                ClientToScreen(parent.0, &mut target);
            }
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                let mut message = MSG::default();
                let mut actual = RECT::default();
                unsafe {
                    while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                    GetWindowRect(child.0, &mut actual);
                }
                if (actual.left, actual.top) == (target.x, target.y) {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "Vídeo não acompanhou a janela sem redraw"
                );
                thread::sleep(Duration::from_millis(5));
            }
        }

        #[test]
        fn minimizing_host_hides_video_without_shrinking_geometry() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_MINIMIZE, SW_RESTORE,
                ShowWindow, TranslateMessage,
            };
            let title = format!("Vectra-minimize-{}", std::process::id());
            let parent = TestWindow::new("Vectra-minimize-host");
            let child = TestWindow::new(&title);
            let mut mirror = MirrorWindow::attach_to_parent(std::process::id(), &title, parent.0)
                .unwrap()
                .unwrap();
            let rect = Rect::from_min_size(
                eframe::egui::pos2(5.0, 8.0),
                eframe::egui::vec2(100.0, 150.0),
            );
            mirror.place(rect, 1.5, true).unwrap();
            let mut client = RECT::default();
            unsafe {
                GetClientRect(child.0, &mut client);
            }
            assert_eq!((client.right, client.bottom), (150, 225));
            unsafe {
                ShowWindow(parent.0, SW_MINIMIZE);
            }
            let mut message = MSG::default();
            unsafe {
                while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            mirror.place(rect, 1.5, true).unwrap();
            unsafe {
                while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                GetClientRect(child.0, &mut client);
            }
            assert_eq!(unsafe { IsWindowVisible(child.0) }, 0);
            assert_eq!(
                (client.right, client.bottom),
                (150, 225),
                "Minimizar a janela principal não pode reduzir o vídeo para 1 × 1"
            );
            unsafe {
                ShowWindow(parent.0, SW_RESTORE);
                while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            mirror.place(rect, 1.5, true).unwrap();
            unsafe {
                while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            assert_ne!(unsafe { IsWindowVisible(child.0) }, 0);
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn pick_files(_: &eframe::Frame) -> Result<Option<Vec<std::path::PathBuf>>, String> {
        Err(
            "Arraste os arquivos para o painel Transferências ou informe um caminho absoluto."
                .into(),
        )
    }
    pub struct EscapeHotkey;
    impl EscapeHotkey {
        pub fn take_view_actions(&self) -> u8 {
            0
        }
        pub fn compact_available(&self) -> bool {
            false
        }
        pub fn new(_: eframe::egui::Context) -> Self {
            Self
        }
        pub fn take_requested(&self) -> bool {
            false
        }
        pub fn available(&self) -> bool {
            false
        }
    }
    pub struct MirrorWindow;
    impl MirrorWindow {
        pub fn set_on_top(&self, _: bool) -> Result<(), String> {
            Ok(())
        }
        pub fn input_focused(&self) -> bool {
            false
        }
        pub fn app_focused(&self) -> bool {
            false
        }
        pub fn focus_input(&mut self) -> Result<(), String> {
            Err("Clique na janela do scrcpy para digitar.".into())
        }
        pub fn release_input(&mut self) -> Result<(), String> {
            Err("Pressione e solte Alt na janela do scrcpy.".into())
        }
        pub fn attach(_: u32, _: &str, _: &eframe::Frame) -> Result<Option<Self>, String> {
            Ok(Some(Self))
        }
        pub fn place(&mut self, _: eframe::egui::Rect, _: f32, _: bool) -> Result<(), String> {
            Ok(())
        }
    }
}

pub use platform::{EscapeHotkey, MirrorWindow, pick_files};
