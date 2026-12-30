//! Comandos tipados: o console nunca executa shell arbitrário.
use crate::device::{Launcher, Setting};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Back,
    Home,
    Recents,
    Power,
    VolumeUp,
    VolumeDown,
    Up,
    Down,
    Left,
    Right,
    Tab,
    Enter,
    Escape,
    /// KEYCODE_DEL do Android é Backspace, que apaga antes do cursor.
    Delete,
    ForwardDelete,
    Wake,
    Mute,
    PlayPause,
    Next,
    Previous,
    StopMedia,
}

impl Key {
    pub fn code(self) -> &'static str {
        match self {
            Self::Back => "4",
            Self::Home => "3",
            Self::Recents => "187",
            Self::Power => "26",
            Self::VolumeUp => "24",
            Self::VolumeDown => "25",
            Self::Up => "19",
            Self::Down => "20",
            Self::Left => "21",
            Self::Right => "22",
            Self::Tab => "61",
            Self::Enter => "66",
            Self::Escape => "111",
            Self::Delete => "67",
            Self::ForwardDelete => "112",
            Self::Wake => "224",
            Self::Mute => "164",
            Self::PlayPause => "85",
            Self::Next => "87",
            Self::Previous => "88",
            Self::StopMedia => "86",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceCommand {
    KeyboardSettings,
    Settings(Setting),
    Launch(Launcher),
    Key(Key),
    Tap(u16, u16),
    Swipe {
        from: (u16, u16),
        to: (u16, u16),
        duration: u16,
    },
    Text(String),
}

impl DeviceCommand {
    pub fn opens_activity(&self) -> bool {
        matches!(
            self,
            Self::KeyboardSettings | Self::Settings(_) | Self::Launch(_)
        )
    }
    pub fn arguments(&self) -> Vec<String> {
        if let Self::Settings(setting) = self {
            return [
                "shell",
                "am",
                "start",
                "--user",
                "current",
                "-a",
                setting.action(),
            ]
            .map(str::to_owned)
            .to_vec();
        }
        if let Self::Launch(app) = self {
            // O componente é validado; aspas também preservam classes internas com '$'.
            return vec![
                "shell".into(),
                "am".into(),
                "start".into(),
                "--user".into(),
                "current".into(),
                "-n".into(),
                format!("'{}'", app.component()),
            ];
        }
        if matches!(self, Self::KeyboardSettings) {
            return [
                "shell",
                "am",
                "start",
                "-a",
                "android.settings.HARD_KEYBOARD_SETTINGS",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect();
        }
        let mut args = vec!["shell".into(), "input".into()];
        match self {
            Self::KeyboardSettings | Self::Settings(_) | Self::Launch(_) => {
                unreachable!("ação tratada antes dos comandos de toque")
            }
            Self::Key(key) => args.extend(["keyevent".into(), key.code().into()]),
            Self::Tap(x, y) => args.extend(["tap".into(), x.to_string(), y.to_string()]),
            Self::Swipe { from, to, duration } => args.extend([
                "swipe".into(),
                from.0.to_string(),
                from.1.to_string(),
                to.0.to_string(),
                to.1.to_string(),
                duration.to_string(),
            ]),
            Self::Text(text) => {
                // adb shell recompõe os argumentos no aparelho: quote POSIX é necessário.
                let escaped = text.replace(' ', "%s").replace('\'', "'\"'\"'");
                args.extend(["text".into(), format!("'{escaped}'")]);
            }
        }
        args
    }
}

pub fn parse(input: &str) -> Result<DeviceCommand, String> {
    // Limite antes de dividir ou copiar mensagens da interface, IA e MCP.
    if input.len() > 2048 || input.chars().any(char::is_control) {
        return Err("Use um comando por vez, sem caracteres de controle (até 2048 bytes).".into());
    }
    let input = input.trim();
    let (verb, tail) = input.split_once(char::is_whitespace).unwrap_or((input, ""));
    if verb == "texto" {
        let text = tail.trim();
        if text.is_empty() || text.len() > 1000 {
            return Err("Use texto seguido de 1 a 1000 caracteres.".into());
        }
        if !text.is_ascii() || text.chars().any(char::is_control) || text.contains('%') {
            return Err("Neste console, use texto ASCII sem % ou quebras de linha. Para acentos e emojis, use o teclado/colar na tela espelhada.".into());
        }
        return Ok(DeviceCommand::Text(text.into()));
    }
    let parts: Vec<&str> = tail.split_whitespace().collect();
    if verb == "teclado" && parts.is_empty() {
        return Ok(DeviceCommand::KeyboardSettings);
    }
    let key = match verb {
        "voltar" => Some(Key::Back),
        "inicio" => Some(Key::Home),
        "recentes" => Some(Key::Recents),
        "energia" => Some(Key::Power),
        "volume+" => Some(Key::VolumeUp),
        "volume-" => Some(Key::VolumeDown),
        "cima" => Some(Key::Up),
        "baixo" => Some(Key::Down),
        "esquerda" => Some(Key::Left),
        "direita" => Some(Key::Right),
        "tab" => Some(Key::Tab),
        "enter" => Some(Key::Enter),
        "esc" => Some(Key::Escape),
        "apagar" | "backspace" => Some(Key::Delete),
        "delete" => Some(Key::ForwardDelete),
        "acordar" => Some(Key::Wake),
        "mudo" => Some(Key::Mute),
        "reproduzir" => Some(Key::PlayPause),
        "proxima" => Some(Key::Next),
        "anterior" => Some(Key::Previous),
        "parar-midia" => Some(Key::StopMedia),
        _ => None,
    };
    if let Some(key) = key {
        return if parts.is_empty() {
            Ok(DeviceCommand::Key(key))
        } else {
            Err("Esse comando não aceita argumentos.".into())
        };
    }
    let number = |index: usize| -> Result<u16, String> {
        parts
            .get(index)
            .and_then(|p| p.parse().ok())
            .ok_or_else(|| "As coordenadas devem ser inteiros entre 0 e 65535.".into())
    };
    match verb {
        "toque" if parts.len() == 2 => Ok(DeviceCommand::Tap(number(0)?, number(1)?)),
        "arraste" if parts.len() == 4 || parts.len() == 5 => {
            let duration = if parts.len() == 5 { number(4)? } else { 300 };
            if !(50..=5000).contains(&duration) {
                return Err("A duração deve ficar entre 50 e 5000 ms.".into());
            }
            Ok(DeviceCommand::Swipe { from: (number(0)?, number(1)?), to: (number(2)?, number(3)?), duration })
        }
        _ => Err("Comando inválido. Use voltar, inicio, recentes, energia, acordar, volume+, volume-, mudo, reproduzir, anterior, proxima, parar-midia, teclado, cima, baixo, esquerda, direita, tab, enter, esc, apagar (backspace), delete, toque X Y, arraste X1 Y1 X2 Y2 [ms] ou texto MENSAGEM.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_settings_is_a_fixed_action_without_shell_parameters() {
        let command = parse("teclado").unwrap();
        assert_eq!(command, DeviceCommand::KeyboardSettings);
        assert_eq!(
            command.arguments(),
            [
                "shell",
                "am",
                "start",
                "-a",
                "android.settings.HARD_KEYBOARD_SETTINGS"
            ]
        );
        assert!(parse("teclado ; reboot").is_err());
    }

    #[test]
    fn keyboard_commands_send_one_fixed_android_keyevent() {
        for (verb, key, code) in [
            ("cima", Key::Up, "19"),
            ("baixo", Key::Down, "20"),
            ("esquerda", Key::Left, "21"),
            ("direita", Key::Right, "22"),
            ("tab", Key::Tab, "61"),
            ("enter", Key::Enter, "66"),
            ("apagar", Key::Delete, "67"),
            ("backspace", Key::Delete, "67"),
            ("esc", Key::Escape, "111"),
            ("delete", Key::ForwardDelete, "112"),
        ] {
            let command = parse(verb).unwrap();
            assert_eq!(command, DeviceCommand::Key(key), "{verb}");
            assert_eq!(
                command.arguments(),
                ["shell", "input", "keyevent", code],
                "{verb}"
            );
            assert!(!command.opens_activity(), "{verb}");
        }
    }

    #[test]
    fn keyboard_commands_reject_arguments_and_raw_keycodes() {
        for input in [
            "cima 2",
            "direita;reboot",
            "tab enter",
            "esc\nvoltar",
            "delete ; reboot",
            "keyevent 19",
            "19",
        ] {
            assert!(parse(input).is_err(), "{input}");
        }
    }

    #[test]
    fn navigation_and_gestures() {
        assert_eq!(parse("reproduzir"), Ok(DeviceCommand::Key(Key::PlayPause)));
        assert_eq!(parse("mudo"), Ok(DeviceCommand::Key(Key::Mute)));
        assert!(parse("proxima ; reboot").is_err());
        assert_eq!(parse("voltar"), Ok(DeviceCommand::Key(Key::Back)));
        assert_eq!(parse("toque 10 20"), Ok(DeviceCommand::Tap(10, 20)));
        assert_eq!(
            parse("arraste 10 20 30 40"),
            Ok(DeviceCommand::Swipe {
                from: (10, 20),
                to: (30, 40),
                duration: 300
            })
        );
    }

    #[test]
    fn bounds_input_before_tokenization_and_trimming() {
        for input in ["voltar\n", "\rtexto exemplo", "inicio\0", "voltar\t"] {
            assert!(parse(input).is_err());
        }
        assert!(parse(&format!("inicio{}", " ".repeat(2048))).is_err());
        assert!(parse(&format!("texto {}", "x".repeat(1000))).is_ok());
    }

    #[test]
    fn rejects_shell_and_invalid_coordinates() {
        for input in [
            "shell rm -rf /",
            "voltar extra",
            "toque -1 0",
            "toque 65536 0",
            "toque 1 2;reboot",
            "arraste 0 0 1 1 0",
            "arraste 0 0 1 1 5001",
            "texto olá",
            "texto %s",
            "texto a\nb",
        ] {
            assert!(parse(input).is_err(), "{input}");
        }
    }

    #[test]
    fn remote_text_remains_one_quoted_argument() {
        let command = parse("texto it's $(reboot); & safe").unwrap();
        assert_eq!(
            command.arguments(),
            [
                "shell",
                "input",
                "text",
                "'it'\"'\"'s%s$(reboot);%s&%ssafe'"
            ]
        );
        assert!(parse(&format!("texto {}", "a".repeat(1001))).is_err());
    }
}
