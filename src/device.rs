//! Consultas sob demanda. Nunca consulta contatos, conteúdo de apps ou identificadores pessoais.
use crate::process;
use std::{
    collections::BTreeSet,
    path::Path,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug)]
pub enum Query {
    Overview,
    Apps,
}

#[derive(Clone, Debug, Default)]
pub struct Overview {
    pub manufacturer: String,
    pub model: String,
    pub android: String,
    pub api: String,
    pub display_size: Option<[u16; 2]>,
    pub battery: Option<f32>,
    pub temperature: Option<f32>,
    pub charging: Option<bool>,
    pub ram: Option<(u64, u64)>,     // disponível, total em bytes
    pub storage: Option<(u64, u64)>, // disponível, total em bytes
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Launcher(String);
impl Launcher {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let (package, class) = value.split_once('/')?;
        let valid = |text: &str, inner: bool| {
            !text.is_empty()
                && text.len() <= 512
                && text.bytes().all(|b| {
                    b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || (inner && b == b'$')
                })
        };
        (valid(package, false) && package.contains('.') && valid(class, true))
            .then(|| Self(value.to_owned()))
    }
    pub fn component(&self) -> &str {
        &self.0
    }
    pub fn package(&self) -> &str {
        self.0.split_once('/').unwrap().0
    }
}

#[derive(Debug)]
pub enum Data {
    Overview(Box<Overview>),
    Apps(Vec<Launcher>),
}

pub fn query(
    adb: &Path,
    serial: &str,
    query: Query,
    cancelled: &dyn Fn() -> bool,
) -> Result<Data, String> {
    let started = Instant::now();
    let run = |args: &[&str]| {
        if cancelled() {
            return Err("Consulta cancelada.".into());
        }
        let remaining = Duration::from_secs(15)
            .checked_sub(started.elapsed())
            .ok_or("Consulta excedeu 15 segundos.")?;
        let mut all = vec!["-s", serial];
        all.extend_from_slice(args);
        process::run_cancelable(adb, &all, remaining.min(Duration::from_secs(5)), cancelled)
    };
    match query {
        Query::Apps => parse_apps(&run(&[
            "shell",
            "cmd",
            "package",
            "query-activities",
            "--components",
            "--user",
            "current",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.LAUNCHER",
        ])?)
        .map(Data::Apps),
        Query::Overview => {
            let mut info = Overview::default();
            // Script constante, sem qualquer interpolação de dados do usuário.
            let properties = run(&[
                "shell",
                "printf 'manufacturer='; getprop ro.product.manufacturer; printf '\\nmodel='; getprop ro.product.model; printf '\\nandroid='; getprop ro.build.version.release; printf '\\napi='; getprop ro.build.version.sdk; printf '\\n'; wm size 2>/dev/null || :",
            ]);
            match properties {
                Ok(text) => {
                    info.display_size = display_size(&text);
                    for line in text.lines() {
                        if let Some((key, value)) = line.trim().split_once('=') {
                            let value: String = value
                                .chars()
                                .filter(|c| !c.is_control())
                                .collect::<String>()
                                .trim()
                                .chars()
                                .take(120)
                                .collect();
                            match key.trim() {
                                "manufacturer" => info.manufacturer = value,
                                "model" => info.model = value,
                                "android" => info.android = value,
                                "api" => info.api = value,
                                _ => {}
                            }
                        }
                    }
                }
                Err(_) => info
                    .warnings
                    .push("Informações do sistema indisponíveis.".into()),
            }
            match run(&["shell", "dumpsys", "battery"]) {
                Ok(text) => parse_battery(&text, &mut info),
                Err(_) => info.warnings.push("Bateria indisponível.".into()),
            }
            match run(&["shell", "cat", "/proc/meminfo"]) {
                Ok(text) => info.ram = parse_memory(&text),
                Err(_) => info.warnings.push("Memória indisponível.".into()),
            }
            match run(&["shell", "df", "-k", "/sdcard"]) {
                Ok(text) => info.storage = parse_storage(&text),
                Err(_) => info.warnings.push("Armazenamento indisponível.".into()),
            }
            if cancelled() {
                return Err("Consulta cancelada.".into());
            }
            if info.manufacturer.is_empty()
                && info.model.is_empty()
                && info.display_size.is_none()
                && info.battery.is_none()
                && info.ram.is_none()
                && info.storage.is_none()
            {
                return Err("O Android não forneceu informações reconhecidas. Confira a conexão e as políticas do aparelho.".into());
            }
            Ok(Data::Overview(Box::new(info)))
        }
    }
}

// O Android pode informar uma resolução lógica diferente da física. Um
// override ilegível torna a escala incerta e deve bloquear os gestos.
fn display_size(text: &str) -> Option<[u16; 2]> {
    let field = |prefix| {
        text.lines()
            .find_map(|line| line.trim().strip_prefix(prefix))
    };
    let size = field("Override size:").or_else(|| field("Physical size:"))?;
    let (x, y) = size.trim().split_once('x')?;
    let sides = [x.parse::<u16>().ok()?, y.parse::<u16>().ok()?];
    sides.iter().all(|n| *n > 1).then_some(sides)
}

fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.trim().split_once(':'))
        .find_map(|(name, value)| (name == key).then(|| value.trim()))
}
fn parse_battery(text: &str, info: &mut Overview) {
    if value(text, "present") == Some("false") {
        info.battery = None;
        info.charging = None;
        info.temperature = None;
        return;
    }
    let level = value(text, "level").and_then(|v| v.parse::<f32>().ok());
    let scale = value(text, "scale").and_then(|v| v.parse::<f32>().ok());
    info.battery = level
        .zip(scale)
        .filter(|(l, s)| l.is_finite() && s.is_finite() && *s > 0.0 && *l >= 0.0 && l <= s)
        .map(|(l, s)| (l / s) * 100.0);
    info.temperature = value(text, "temperature")
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite() && (-1000.0..=1500.0).contains(v))
        .map(|v| v / 10.0);
    info.charging = value(text, "status").and_then(|v| match v {
        "2" => Some(true),
        "3" | "4" | "5" => Some(false),
        _ => None,
    });
}
fn parse_memory(text: &str) -> Option<(u64, u64)> {
    let kb = |name| {
        value(text, name)?
            .strip_suffix(" kB")?
            .trim()
            .parse::<u64>()
            .ok()?
            .checked_mul(1024)
    };
    let (available, total) = (kb("MemAvailable")?, kb("MemTotal")?);
    (total > 0 && available <= total).then_some((available, total))
}
fn parse_storage(text: &str) -> Option<(u64, u64)> {
    for line in text.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Filesystem") || trimmed.starts_with("Sist.") {
            continue;
        }
        let parts: Vec<_> = trimmed.split_whitespace().collect();
        if parts.len() < 6 || !parts.last().is_some_and(|path| path.starts_with('/')) {
            continue;
        }
        let Some(total) = parts[1]
            .parse::<u64>()
            .ok()
            .and_then(|v| v.checked_mul(1024))
        else {
            continue;
        };
        let Some(available) = parts[3]
            .parse::<u64>()
            .ok()
            .and_then(|v| v.checked_mul(1024))
        else {
            continue;
        };
        if total > 0 && available <= total {
            return Some((available, total));
        }
    }
    None
}
fn parse_apps(text: &str) -> Result<Vec<Launcher>, String> {
    if text.trim() == "No activities found" {
        return Ok(Vec::new());
    }
    let apps: BTreeSet<_> = text
        .lines()
        .filter_map(|line| Launcher::parse(line.trim()))
        .collect();
    if apps.is_empty() {
        return Err(
            "A lista de aplicativos não foi reconhecida ou foi recusada pelo Android.".into(),
        );
    }
    if apps.len() > 3000 {
        return Err("A lista excede 3.000 atividades. Use o lançador do Android.".into());
    }
    Ok(apps.into_iter().collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    General,
    Wifi,
    Bluetooth,
    Display,
    Sound,
    Battery,
    Storage,
    Apps,
    Accessibility,
    About,
}
impl Setting {
    pub const ALL: [Self; 10] = [
        Self::General,
        Self::Wifi,
        Self::Bluetooth,
        Self::Display,
        Self::Sound,
        Self::Battery,
        Self::Storage,
        Self::Apps,
        Self::Accessibility,
        Self::About,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::General => "Configurações",
            Self::Wifi => "Wi-Fi",
            Self::Bluetooth => "Bluetooth",
            Self::Display => "Tela",
            Self::Sound => "Som",
            Self::Battery => "Bateria",
            Self::Storage => "Armazenamento",
            Self::Apps => "Aplicativos",
            Self::Accessibility => "Acessibilidade",
            Self::About => "Sobre o Android",
        }
    }
    pub fn action(self) -> &'static str {
        match self {
            Self::General => "android.settings.SETTINGS",
            Self::Wifi => "android.settings.WIFI_SETTINGS",
            Self::Bluetooth => "android.settings.BLUETOOTH_SETTINGS",
            Self::Display => "android.settings.DISPLAY_SETTINGS",
            Self::Sound => "android.settings.SOUND_SETTINGS",
            Self::Battery => "android.intent.action.POWER_USAGE_SUMMARY",
            Self::Storage => "android.settings.INTERNAL_STORAGE_SETTINGS",
            Self::Apps => "android.settings.APPLICATION_SETTINGS",
            Self::Accessibility => "android.settings.ACCESSIBILITY_SETTINGS",
            Self::About => "android.settings.DEVICE_INFO_SETTINGS",
        }
    }
}

pub fn check_activity_result(output: &str) -> Result<(), String> {
    let mut confirmed = false;
    let mut failed = false;
    for raw_line in output.lines() {
        let lower = raw_line.trim().to_ascii_lowercase();
        if lower.is_empty() {
            continue;
        }
        if lower.starts_with("starting: intent")
            || lower.contains("current task has been brought to the front")
            || lower.contains("intent has been delivered")
        {
            confirmed = true;
            continue;
        }
        if [
            "error:",
            "exception",
            "permission denial",
            "unable to resolve",
            "does not exist",
        ]
        .iter()
        .any(|s| lower.contains(s))
        {
            failed = true;
        }
    }
    if failed {
        Err("O Android recusou a abertura. O aplicativo/tela pode estar indisponível, bloqueado ou exigir desbloqueio no aparelho.".into())
    } else if confirmed {
        Ok(())
    } else {
        Err("O Android não confirmou a abertura. Confira no aparelho.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_size_prefers_override_and_rejects_malformed_dimensions() {
        assert_eq!(
            display_size("Physical size: 1080x2340\r\n"),
            Some([1080, 2340])
        );
        assert_eq!(
            display_size("Physical size: 1440x3200\nOverride size: 720x1600"),
            Some([720, 1600])
        );
        for invalid in [
            "",
            "0x400",
            "65536x800",
            "400x600x800",
            "1080x1",
            "1080x2400 garbage",
        ] {
            assert_eq!(
                display_size(&format!(
                    "Physical size: 720x1600\nOverride size: {invalid}"
                )),
                None
            );
        }
    }
    #[test]
    fn absent_battery_does_not_report_empty_charge_or_zero_temperature() {
        let mut info = Overview::default();
        parse_battery(
            "present: false\nlevel: 0\nscale: 100\nstatus: 3\ntemperature: 0",
            &mut info,
        );
        assert_eq!(
            (info.battery, info.charging, info.temperature),
            (None, None, None)
        );
    }

    #[test]
    fn parsers_reject_fake_values_and_keep_unknown_as_unknown() {
        let mut info = Overview::default();
        parse_battery(
            "level: 40\nscale: 80\ntemperature: 325\nstatus: 2",
            &mut info,
        );
        assert_eq!(info.battery, Some(50.0));
        assert_eq!(info.temperature, Some(32.5));
        assert_eq!(info.charging, Some(true));
        parse_battery("level: 1e38\nscale: 1e38", &mut info);
        assert_eq!(info.battery, Some(100.0));
        parse_battery("level: NaN\nscale: 0\ntemperature: NaN", &mut info);
        assert!(info.battery.is_none() && info.temperature.is_none());
        assert_eq!(
            parse_memory("MemTotal: 100 kB\nMemAvailable: 30 kB"),
            Some((30720, 102400))
        );
        assert!(parse_memory("MemTotal: 10 kB\nMemAvailable: 30 kB").is_none());
        assert_eq!(
            parse_storage(
                "Filesystem 1K-blocks Used Available Use% Mounted on\n/dev/fuse 100 70 30 70% /sdcard"
            ),
            Some((30720, 102400))
        );
        assert!(parse_storage("/dev/fuse 10 0 90 0% /sdcard").is_none());
    }
    #[test]
    fn parses_fuse_storage_and_skips_trailing_noise() {
        assert_eq!(
            parse_storage(
                "Filesystem      1K-blocks     Used Available Use% Mounted on\nfuse             115343360 41943040  73400320  37% /storage/emulated\n/dev/block/zram0        -        -         -   - /dev/null"
            ),
            Some((73_400_320 * 1024, 115_343_360 * 1024))
        );
        assert_eq!(
            parse_storage(
                "Filesystem 1K-blocks Used Available Use% Mounted on\noverlay 200 120 80 60% /sdcard"
            ),
            Some((80 * 1024, 200 * 1024))
        );
    }
    #[test]
    fn launcher_input_cannot_escape_shell_or_start_a_service() {
        let apps =
            parse_apps("com.demo/.Main\ncom.demo/.Main\ncom.other/com.other.Main$Child").unwrap();
        assert_eq!(apps.len(), 2);
        for invalid in [
            "x/y;reboot",
            "com.demo/$(reboot)",
            "--user/0",
            "com.demo/.Main extra",
            "com.demo/../../a",
        ] {
            assert!(Launcher::parse(invalid).is_none());
        }
        assert!(parse_apps("Error: permission denied").is_err());
        assert!(parse_apps("No activities found").unwrap().is_empty());
        assert!(check_activity_result("Starting: Intent { x }\nError: Permission Denial").is_err());
        assert!(
            check_activity_result("Starting: Intent { cmp=com.exception.error/.Main }").is_ok()
        );
        assert!(check_activity_result("Starting: Intent { cmp=com.exception.error/.Main }\njava.lang.SecurityException: denied").is_err());
        assert!(check_activity_result("Starting: Intent { x }").is_ok());
    }
}
