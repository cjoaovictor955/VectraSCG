use crate::{
    commands::{DeviceCommand, Key},
    process,
};
use std::{path::Path, time::Duration};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    #[default]
    Hid,
    Touch,
}

impl InputMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hid => "Mouse e teclado físicos (UHID)",
            Self::Touch => "Toque direto (SDK / permissão Android)",
        }
    }
    pub fn scrcpy_arguments(self) -> [&'static str; 4] {
        match self {
            Self::Hid => [
                "--mouse=uhid",
                "--keyboard=uhid",
                "--mouse-bind=++++:++++",
                "--shortcut-mod=lalt",
            ],
            Self::Touch => [
                "--mouse=sdk",
                "--keyboard=sdk",
                "--mouse-bind=bhsn:++++",
                "--shortcut-mod=lalt",
            ],
        }
    }
}

pub const PERMISSION_HELP: &str = "Se ocorrer INJECT_EVENTS ao simular toques/teclas: no Xiaomi/Redmi/POCO, ative manualmente Opções do desenvolvedor > Depuração USB (configurações de segurança), confirme no aparelho, reinicie-o e reconecte o Wi-Fi. É uma opção diferente de Depuração USB e também afeta o modo Wi-Fi. Outra opção é reconectar no modo Mouse e teclado físicos (UHID). O VectraSCG não pode conceder essa permissão por você.";

pub fn is_permission_denied(error: &str) -> bool {
    error.contains("INJECT_EVENTS") || error.contains("Injecting input events requires")
}

pub fn friendly_error(error: &str) -> String {
    if is_permission_denied(error) {
        PERMISSION_HELP.into()
    } else {
        error.to_owned()
    }
}

// HID Consumer Control: uma tecla de 16 bits por relatório. Mapeamentos conferidos
// no Generic.kl do Android 15 e na tabela hid-input do kernel Linux.
const CONSUMER: &[u8] = &[
    5, 12, 9, 1, 161, 1, 21, 0, 38, 255, 3, 25, 0, 42, 255, 3, 117, 16, 149, 1, 129, 0, 192,
];
const KEYBOARD: &[u8] = &[
    5, 1, 9, 6, 161, 1, 5, 7, 21, 0, 38, 255, 0, 25, 0, 41, 255, 117, 8, 149, 1, 129, 0, 192,
];
const SYSTEM: &[u8] = &[
    5, 1, 9, 128, 161, 1, 21, 0, 37, 3, 25, 128, 41, 131, 117, 2, 149, 1, 129, 0, 117, 6, 149, 1,
    129, 3, 192,
];

pub fn hid_script(key: Key) -> String {
    // A página Keyboard/Keypad (0x07) usa um byte neste descritor.
    let keyboard = |usage: u8| (KEYBOARD, vec![usage]);
    let consumer = |usage: u16| (CONSUMER, usage.to_le_bytes().to_vec());
    let (descriptor, pressed) = match key {
        Key::Enter => keyboard(0x28),
        Key::Escape => keyboard(0x29),
        Key::Delete => keyboard(0x2a),
        Key::Tab => keyboard(0x2b),
        Key::ForwardDelete => keyboard(0x4c),
        Key::Right => keyboard(0x4f),
        Key::Left => keyboard(0x50),
        Key::Down => keyboard(0x51),
        Key::Up => keyboard(0x52),
        Key::Wake => (SYSTEM, vec![3]),
        Key::Back => consumer(0x224),
        Key::Home => consumer(0x223),
        Key::Recents => consumer(0x29f),
        Key::VolumeUp => consumer(0xe9),
        Key::VolumeDown => consumer(0xea),
        Key::Power => consumer(0x30),
        Key::Mute => consumer(0xe2),
        Key::PlayPause => consumer(0xcd),
        Key::Next => consumer(0xb5),
        Key::Previous => consumer(0xb6),
        Key::StopMedia => consumer(0xb7),
    };
    let released = vec![0u8; pressed.len()];
    // O utilitário nativo aguarda o registro no InputReader antes do primeiro evento.
    // Cada execução mantém o dispositivo vivo até enviar também a liberação da tecla.
    format!(
        "{{\"id\":1,\"command\":\"register\",\"name\":\"VectraSCG Navigation\",\"vid\":0,\"pid\":0,\"bus\":\"usb\",\"descriptor\":{descriptor:?}}}\n\
         {{\"id\":1,\"command\":\"delay\",\"duration\":500}}\n\
         {{\"id\":1,\"command\":\"report\",\"report\":{pressed:?}}}\n\
         {{\"id\":1,\"command\":\"delay\",\"duration\":50}}\n\
         {{\"id\":1,\"command\":\"report\",\"report\":{released:?}}}\n\
         {{\"id\":1,\"command\":\"delay\",\"duration\":100}}\n"
    )
}

#[cfg(test)]
pub fn prepare_hid(adb: &Path, serial: &str) -> Result<(), String> {
    prepare_hid_cancelable(adb, serial, &|| false)
}

pub fn prepare_hid_cancelable(
    adb: &Path,
    serial: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let error = "O Android não disponibilizou UHID para este PC. Use Toque direto e habilite a permissão de controle nas configurações do aparelho. UHID pode ser indisponível em versões antigas ou por política do fabricante.";
    let tool = process::run_cancelable(
        adb,
        &["-s", serial, "shell", "which", "hid"],
        Duration::from_secs(5),
        cancelled,
    )
    .map_err(|_| error.to_owned())?;
    if !tool.ends_with("/hid") {
        return Err(error.into());
    }
    process::run_cancelable(
        adb,
        &["-s", serial, "shell", "test", "-w", "/dev/uhid"],
        Duration::from_secs(5),
        cancelled,
    )
    .map_err(|_| error.to_owned())?;
    Ok(())
}

pub fn send_hid_key(
    adb: &Path,
    serial: &str,
    command: &DeviceCommand,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    let DeviceCommand::Key(key) = command else {
        return Err("No modo UHID, navegue com o mouse/teclado na tela espelhada. Comandos por coordenadas e texto do console usam a API de toque: selecione Toque direto e conceda a permissão Android para utilizá-los.".into());
    };
    let script = hid_script(*key);
    process::run_with_input_cancelable(
        adb,
        &["-s", serial, "shell", "hid", "-"],
        Duration::from_secs(5),
        script.as_bytes(),
        cancelled,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_modifier_preserves_right_alt_for_altgr_typing() {
        for mode in [InputMode::Hid, InputMode::Touch] {
            let args = mode.scrcpy_arguments();
            assert!(args.contains(&"--shortcut-mod=lalt"));
            assert!(!args.iter().any(|arg| arg.contains("ralt")));
        }
    }
    #[test]
    fn back_and_home_use_real_hid_usages_and_release_keys() {
        let back = hid_script(Key::Back);
        assert!(back.contains("\"report\":[36, 2]"));
        assert!(back.contains("\"report\":[0, 0]"));
        assert!(hid_script(Key::Home).contains("\"report\":[35, 2]"));
        assert!(hid_script(Key::Recents).contains("\"report\":[159, 2]"));
        assert!(!back.contains("keyevent"));
    }
    #[test]
    fn keyboard_navigation_presses_and_releases_one_hid_usage() {
        use serde_json::{Value, json};
        for (key, usage) in [
            (Key::Enter, 40),
            (Key::Escape, 41),
            (Key::Delete, 42),
            (Key::Tab, 43),
            (Key::ForwardDelete, 76),
            (Key::Right, 79),
            (Key::Left, 80),
            (Key::Down, 81),
            (Key::Up, 82),
        ] {
            let events: Vec<Value> = hid_script(key)
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            assert_eq!(events[0]["command"], "register", "{key:?}");
            assert_eq!(events[0]["descriptor"], json!(KEYBOARD), "{key:?}");
            let reports: Vec<_> = events
                .iter()
                .filter(|event| event["command"] == "report")
                .collect();
            assert_eq!(
                reports,
                [
                    &json!({"id":1,"command":"report","report":[usage]}),
                    &json!({"id":1,"command":"report","report":[0]}),
                ],
                "{key:?}"
            );
        }
    }
    #[test]
    fn media_keys_use_consumer_reports_with_release() {
        for (key, usage) in [
            (Key::PlayPause, 205),
            (Key::Next, 181),
            (Key::Previous, 182),
            (Key::StopMedia, 183),
            (Key::Mute, 226),
        ] {
            let script = hid_script(key);
            assert!(script.contains(&format!("\"report\":[{usage}, 0]")));
            assert!(script.contains("\"report\":[0, 0]"));
            assert!(!script.contains("keyevent"));
        }
    }
    #[test]
    fn permission_error_explains_required_action_without_raw_stack_trace() {
        let raw = "exit 255 java.lang.SecurityException: Injecting input events requires INJECT_EVENTS at InputShellCommand.java:158";
        let friendly = friendly_error(raw);
        assert!(friendly.contains("configurações de segurança"));
        assert!(friendly.contains("Wi-Fi"));
        assert!(!friendly.contains("InputShellCommand.java"));
        assert_eq!(friendly_error("cabo desconectado"), "cabo desconectado");
    }

    #[test]
    #[ignore = "Requer Android explicitamente selecionado; envia um único comando Voltar por HID"]
    fn real_hid_back_uses_authorized_android() {
        let serial = std::env::var("VECTRA_HARDWARE_SERIAL")
            .expect("Selecione explicitamente o aparelho autorizado");
        let tools = crate::bridge::Tools::discover();
        let adb = tools.adb.unwrap();
        prepare_hid(&adb, &serial).expect("UHID deve estar disponível no aparelho selecionado");
        let script = hid_script(Key::Back).replace("\"duration\":500", "\"duration\":2000");
        let sender_adb = adb.clone();
        let sender_serial = serial.clone();
        let sender = std::thread::spawn(move || {
            process::run_with_input(
                &sender_adb,
                &["-s", &sender_serial, "shell", "hid", "-"],
                Duration::from_secs(5),
                Some(script.as_bytes()),
            )
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            let devices = process::run(
                &adb,
                &["-s", &serial, "shell", "dumpsys", "input"],
                Duration::from_secs(2),
            )
            .unwrap();
            if devices.contains("VectraSCG Navigation") {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "O InputReader não registrou o dispositivo HID"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        sender.join().unwrap().unwrap();
        eprintln!(
            "Periférico UHID confirmado no InputReader do Android; relatório Voltar enviado por Wi-Fi."
        );
    }
}
