use std::{
    fmt,
    net::{IpAddr, SocketAddr},
};

/// Somente IP literal e porta explícita: evita opções ADB, URLs e comandos no endereço.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Endpoint(SocketAddr);

impl Endpoint {
    pub fn parse(input: &str) -> Result<Self, String> {
        let socket: SocketAddr = input.trim().parse().map_err(|_| {
            "Informe IP:porta, por exemplo 192.168.1.20:37123. Para IPv6, use [endereço]:porta."
                .to_owned()
        })?;
        let socket = canonical_socket(socket);
        let ip = socket.ip();
        if matches!(ip, IpAddr::V6(ip) if ip.to_ipv4_mapped().is_some()) {
            return Err("Use o endereço IPv4 sem índice de interface.".into());
        }
        if socket.port() == 0
            || ip.is_unspecified()
            || ip.is_loopback()
            || ip.is_multicast()
            || matches!(ip, IpAddr::V4(ip) if ip.is_broadcast())
        {
            return Err("Use o IP unicast do celular e uma porta entre 1 e 65535.".into());
        }
        Ok(Self(socket))
    }

    pub(crate) fn same_host(&self, other: &Self) -> bool {
        match (self.0, other.0) {
            (SocketAddr::V4(a), SocketAddr::V4(b)) => a.ip() == b.ip(),
            (SocketAddr::V6(a), SocketAddr::V6(b)) => {
                a.ip() == b.ip() && a.scope_id() == b.scope_id()
            }
            _ => false,
        }
    }

    pub fn connection_prefix(&self) -> String {
        let mut address = self.to_string();
        if let Some(separator) = address.rfind(':') {
            address.truncate(separator + 1);
        }
        address
    }
}

impl fmt::Display for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

pub struct PairingCode(String);

impl PairingCode {
    pub(crate) fn is_valid(input: &str) -> bool {
        input.len() == 6 && input.bytes().all(|b| b.is_ascii_digit())
    }

    pub fn parse(input: String) -> Result<Self, String> {
        let code = Self(input);
        if !Self::is_valid(&code.0) {
            return Err("O código de pareamento deve ter exatamente 6 dígitos.".into());
        }
        Ok(code)
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Drop for PairingCode {
    fn drop(&mut self) {
        crate::ai::scrub_string(&mut self.0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkKind {
    Wifi,
    BluetoothPan,
    Other,
}

impl NetworkKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Wifi => "Wi-Fi / IP",
            Self::BluetoothPan => "Bluetooth PAN / IP",
            Self::Other => "Rede ADB / IP",
        }
    }
}

#[derive(Default)]
pub struct RecentNetworks {
    entries: Vec<(Endpoint, NetworkKind)>,
}

impl RecentNetworks {
    const LIMIT: usize = 6;

    pub fn record(&mut self, serial: &str, kind: NetworkKind) {
        let Ok(endpoint) = Endpoint::parse(serial) else {
            return;
        };
        self.remove(&endpoint);
        self.entries.insert(0, (endpoint, kind));
        self.entries.truncate(Self::LIMIT);
    }

    pub fn entries(&self) -> &[(Endpoint, NetworkKind)] {
        &self.entries
    }

    pub(crate) fn remove(&mut self, endpoint: &Endpoint) {
        self.entries.retain(|(saved, _)| saved != endpoint);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

pub enum NetworkAction {
    Pair {
        endpoint: Endpoint,
        code: PairingCode,
    },
    Connect {
        endpoint: Endpoint,
        kind: NetworkKind,
    },
    Disconnect {
        serial: String,
    },
    EnableTcp {
        usb_serial: String,
    },
    DisableTcp {
        serial: String,
    },
}

#[derive(Debug)]
pub struct NetworkOutcome {
    pub message: String,
    pub select: Option<String>,
}

pub fn is_network_serial(serial: &str) -> bool {
    serial.contains(':') || serial.contains("._adb-") || serial.ends_with("._tcp")
}

fn canonical_socket(socket: SocketAddr) -> SocketAddr {
    // Recriar um IPv6 com SocketAddr::new apagaria a interface de endereços como fe80::1%3.
    if let SocketAddr::V6(v6) = socket
        && v6.scope_id() == 0
        && let Some(ip) = v6.ip().to_ipv4_mapped()
    {
        return SocketAddr::new(IpAddr::V4(ip), v6.port());
    }
    socket
}

pub(crate) fn canonical_serial(serial: &str) -> String {
    let trimmed = serial.trim();
    match trimmed.parse::<SocketAddr>() {
        Ok(socket) => canonical_socket(socket).to_string(),
        Err(_) => trimmed.to_owned(),
    }
}

pub(crate) fn same_address(actual: &str, expected: &str) -> bool {
    match (actual.parse::<SocketAddr>(), expected.parse::<SocketAddr>()) {
        (Ok(actual), Ok(expected)) => canonical_socket(actual) == canonical_socket(expected),
        _ => actual == expected,
    }
}
pub fn check_connect_response(output: &str, endpoint: &Endpoint) -> Result<(), String> {
    let response = output.trim();
    let address = response
        .strip_prefix("connected to ")
        .or_else(|| response.strip_prefix("already connected to "));
    if address.is_some_and(|actual| same_address(actual, &endpoint.to_string())) {
        Ok(())
    } else {
        Err(format!(
            "ADB não confirmou a conexão: {}. Confira IP, porta de conexão, autorização e rede.",
            response
        ))
    }
}
pub fn check_pair_response(output: &str, endpoint: &Endpoint) -> Result<(), String> {
    // adb pair sem código no argv imprime este prompt no mesmo stdout da resposta.
    let response = output
        .trim()
        .strip_prefix("Enter pairing code:")
        .unwrap_or(output.trim())
        .trim();
    let tail = response
        .strip_prefix("Successfully paired to ")
        .ok_or("Pareamento não confirmado para o destino solicitado.")?;
    let (address, guid) = match tail.split_once(" [guid=") {
        Some((address, guid)) => (address, Some(guid)),
        None => (tail, None),
    };
    if !same_address(address, &endpoint.to_string())
        || guid.is_some_and(|guid| {
            !guid.strip_suffix(']').is_some_and(|g| {
                !g.is_empty() && !g.chars().any(|c| c.is_whitespace() || c == '[' || c == ']')
            })
        })
    {
        return Err("Pareamento não confirmado para o destino solicitado.".into());
    }
    Ok(())
}
pub fn check_disconnect_response(output: &str, serial: &str) -> Result<(), String> {
    if output
        .trim()
        .strip_prefix("disconnected ")
        .is_some_and(|actual| same_address(actual, serial))
    {
        Ok(())
    } else {
        Err(format!(
            "Desconexão do transporte selecionado não confirmada: {}",
            output.trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoints_require_explicit_valid_unicast_ip_and_port() {
        assert_eq!(
            Endpoint::parse("192.168.1.20:5555").unwrap().to_string(),
            "192.168.1.20:5555"
        );
        assert!(Endpoint::parse("[fd00::1]:37001").is_ok());
        for invalid in [
            "",
            "--help",
            "host:5555",
            "192.168.1.1",
            "0.0.0.0:5555",
            "127.0.0.1:5037",
            "224.0.0.1:5555",
            "255.255.255.255:5555",
            "192.168.1.1:0",
            "192.168.1.1:65536",
            "192.168.1.1:5555;reboot",
            "[::1]:5555",
            "[::ffff:127.0.0.1]:5555",
            "[::ffff:0.0.0.0]:5555",
            "[::ffff:224.0.0.1]:5555",
            "[::ffff:255.255.255.255]:5555",
        ] {
            assert!(Endpoint::parse(invalid).is_err(), "{invalid}");
        }
    }
    #[test]
    fn rejects_failed_connect_even_when_adb_exits_zero() {
        let endpoint = Endpoint::parse("192.168.1.20:5555").unwrap();
        assert!(check_connect_response("connected to 192.168.1.20:5555", &endpoint).is_ok());
        assert!(
            check_connect_response("already connected to 192.168.1.20:5555", &endpoint).is_ok()
        );
        for output in [
            "failed to connect to 192.168.1.20:5555",
            "cannot connect",
            "connected to 192.168.1.21:5555",
        ] {
            assert!(check_connect_response(output, &endpoint).is_err());
        }
    }
    #[test]
    fn confirmations_match_the_exact_destination_and_accept_canonical_ipv6() {
        let endpoint = Endpoint::parse("[fd00::1]:37001").unwrap();
        assert!(
            check_connect_response("connected to [FD00:0:0:0:0:0:0:1]:37001", &endpoint).is_ok()
        );
        assert!(
            check_pair_response(
                "Enter pairing code: Successfully paired to [fd00::1]:37001 [guid=test-device]",
                &endpoint
            )
            .is_ok()
        );
        assert!(
            check_pair_response(
                "Successfully paired to [FD00:0:0:0:0:0:0:1]:37001",
                &endpoint
            )
            .is_ok()
        );
        for response in [
            "Successfully paired to [fd00::2]:37001 [guid=test-device]",
            "failed: Successfully paired to [fd00::1]:37001",
            "Successfully paired to [fd00::1]:37001 [guid=]",
            "Successfully paired to [fd00::1]:37001 [guid=test]\nfailed",
            "Successfully paired to [fd00::1]:37001 extra",
        ] {
            assert!(
                check_pair_response(response, &endpoint).is_err(),
                "{response}"
            );
        }
        assert!(
            check_disconnect_response("disconnected [FD00:0:0:0:0:0:0:1]:37001", "[fd00::1]:37001")
                .is_ok()
        );
        assert!(
            check_disconnect_response(
                "disconnected adb-test._adb-tls-connect._tcp",
                "adb-test._adb-tls-connect._tcp"
            )
            .is_ok()
        );
        for response in [
            "disconnected everything",
            "disconnected [fd00::2]:37001",
            "disconnected [fd00::1]:37001\nfailed",
        ] {
            assert!(check_disconnect_response(response, "[fd00::1]:37001").is_err());
        }
    }
    #[test]
    fn recent_networks_remember_valid_destinations_once_in_recency_order() {
        let mut recent = RecentNetworks::default();
        for host in 10..=17 {
            recent.record(&format!("192.168.1.{host}:5555"), NetworkKind::Wifi);
        }
        assert_eq!(recent.entries().len(), 6);
        assert_eq!(
            recent.entries().last().unwrap().0.to_string(),
            "192.168.1.12:5555"
        );

        recent.record(" [fd00::1]:37001 ", NetworkKind::Wifi);
        recent.record("127.0.0.1:5555", NetworkKind::Wifi);
        recent.record("[FD00:0:0:0:0:0:0:1]:37001", NetworkKind::BluetoothPan);
        assert_eq!(recent.entries().len(), 6);
        assert_eq!(
            recent.entries()[0],
            (
                Endpoint::parse("[fd00::1]:37001").unwrap(),
                NetworkKind::BluetoothPan
            )
        );
        assert_eq!(recent.entries()[1].0.to_string(), "192.168.1.17:5555");

        recent.clear();
        assert!(recent.entries().is_empty());
    }

    #[test]
    fn removing_a_recent_address_preserves_other_ports_and_interfaces() {
        let mut recent = RecentNetworks::default();
        recent.record("[fe80::1%3]:5555", NetworkKind::Wifi);
        recent.record("[fe80::1%3]:5556", NetworkKind::Wifi);
        recent.record("[fe80::1%4]:5556", NetworkKind::BluetoothPan);
        let remove = Endpoint::parse("[FE80:0:0:0:0:0:0:1%3]:5556").unwrap();
        recent.remove(&remove);
        recent.remove(&remove);
        assert_eq!(
            recent.entries(),
            &[
                (
                    Endpoint::parse("[fe80::1%4]:5556").unwrap(),
                    NetworkKind::BluetoothPan
                ),
                (
                    Endpoint::parse("[fe80::1%3]:5555").unwrap(),
                    NetworkKind::Wifi
                ),
            ]
        );
    }

    #[test]
    fn host_comparison_ignores_only_the_port() {
        let pair = Endpoint::parse("[fe80::1%3]:37123").unwrap();
        assert!(pair.same_host(&Endpoint::parse("[FE80::1%3]:37555").unwrap()));
        assert!(!pair.same_host(&Endpoint::parse("[fe80::1%4]:37555").unwrap()));
        assert!(!pair.same_host(&Endpoint::parse("[fe80::2%3]:37555").unwrap()));
        assert!(
            Endpoint::parse("[::ffff:192.168.1.20]:5555")
                .unwrap()
                .same_host(&Endpoint::parse("192.168.1.20:38457").unwrap())
        );
    }

    #[test]
    fn pairing_code_never_accepts_commands_or_extra_characters() {
        assert!(PairingCode::parse("012345".into()).is_ok());
        for invalid in ["", "12345", "1234567", "12345a", "１２３４５６", "12345\n"] {
            assert!(PairingCode::parse(invalid.into()).is_err());
        }
    }

    #[test]
    fn ipv4_mapped_endpoints_and_serials_canonicalize_consistently() {
        let mapped = Endpoint::parse("[::ffff:192.168.1.20]:5555").unwrap();
        assert_eq!(mapped.to_string(), "192.168.1.20:5555");
        assert!(same_address(
            "[::ffff:192.168.1.20]:5555",
            "192.168.1.20:5555"
        ));
        assert!(check_connect_response("connected to [::ffff:192.168.1.20]:5555", &mapped).is_ok());
        assert_eq!(
            canonical_serial("[FD00:0:0:0:0:0:0:1]:37001"),
            "[fd00::1]:37001"
        );
        assert_eq!(
            canonical_serial("[::ffff:192.168.1.20]:5555"),
            "192.168.1.20:5555"
        );
        assert_eq!(
            canonical_serial("adb-test._adb-tls-connect._tcp"),
            "adb-test._adb-tls-connect._tcp"
        );
    }

    #[test]
    fn ipv6_scope_identifies_the_interface_for_adb_and_recent_addresses() {
        let first = Endpoint::parse("[fe80::1%3]:37001").unwrap();
        assert_eq!(first.to_string(), "[fe80::1%3]:37001");
        assert_eq!(canonical_serial("[FE80::1%3]:37001"), first.to_string());
        assert!(check_connect_response("connected to [fe80::1%4]:37001", &first).is_err());
        assert!(check_pair_response("Successfully paired to [fe80::1]:37001", &first).is_err());
        assert!(
            check_disconnect_response("disconnected [FE80::1%3]:37001", &first.to_string()).is_ok()
        );
        assert!(Endpoint::parse("[::ffff:192.168.1.20%3]:5555").is_err());
        assert!(!same_address(
            "[::ffff:192.168.1.20%3]:5555",
            "192.168.1.20:5555"
        ));

        let mut recent = RecentNetworks::default();
        recent.record("[fe80::1%3]:37001", NetworkKind::Wifi);
        recent.record("[fe80::1%4]:37001", NetworkKind::BluetoothPan);
        assert_eq!(recent.entries().len(), 2);
    }

    #[test]
    fn reusing_pairing_ip_requires_an_explicit_new_connection_port() {
        for (pairing, prefix) in [
            ("192.168.1.20:37123", "192.168.1.20:"),
            ("[::ffff:192.168.1.20]:37123", "192.168.1.20:"),
            ("[FD00::1]:37123", "[fd00::1]:"),
            ("[fe80::1%7]:37123", "[fe80::1%7]:"),
        ] {
            let endpoint = Endpoint::parse(pairing).unwrap();
            assert_eq!(endpoint.connection_prefix(), prefix);
            assert!(Endpoint::parse(prefix).is_err());
            assert!(Endpoint::parse(&format!("{prefix}38457")).is_ok());
        }
    }
}
