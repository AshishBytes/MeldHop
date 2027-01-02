//! Connection diagnostics and redacted report export for desktop troubleshooting.
use std::{
    fmt::Write as _,
    fs,
    io::{ErrorKind, Write as _},
    net::{Ipv4Addr, SocketAddrV4, UdpSocket},
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail};
use meldhop_protocol::SHARE_PORT;

use crate::{net::LocalInterface, system::FirewallStatus};

const MDNS_MULTICAST: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const MDNS_PORT: u16 = 5353;
const MAX_ERROR_LINES: usize = 20;
const MAX_SANITIZED_LEN: usize = 512;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoctorStatus {
    Ok,
    Warn,
    Fail,
}

impl DoctorStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Warn => "Warning",
            Self::Fail => "Issue",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoctorCheck {
    pub name: String,
    pub status: DoctorStatus,
    pub detail: String,
    pub hint: Option<String>,
}

pub struct RedactedReportContext<'a> {
    pub app_version: &'a str,
    pub install_mode: &'a str,
    pub ifaces: &'a [LocalInterface],
    pub firewall: &'a FirewallStatus,
    pub checks: &'a [DoctorCheck],
    pub peer_id: Option<&'a str>,
    pub peer_name: Option<&'a str>,
    pub recent_errors: &'a [&'a str],
}

pub fn detect_install_mode() -> &'static str {
    let exe = std::env::current_exe().ok();
    detect_install_mode_for_exe(exe.as_deref())
}

pub fn detect_install_mode_for_exe(exe_path: Option<&Path>) -> &'static str {
    if exe_path
        .and_then(Path::parent)
        .is_some_and(|dir| dir.join("portable.txt").is_file())
    {
        "portable"
    } else {
        "installer/standard"
    }
}

pub fn run_connection_doctor(
    ifaces: &[LocalInterface],
    manual_ip: Option<&str>,
    firewall: &FirewallStatus,
) -> Vec<DoctorCheck> {
    let mut checks = vec![
        check_interfaces(ifaces),
        check_firewall(firewall),
        probe_udp_and_multicast(ifaces),
    ];
    if let Some(raw) = manual_ip.map(str::trim).filter(|s| !s.is_empty()) {
        checks.push(check_manual_peer(ifaces, raw));
    }
    checks
}

fn check_interfaces(ifaces: &[LocalInterface]) -> DoctorCheck {
    if ifaces.is_empty() {
        return DoctorCheck {
            name: "Network adapters".into(),
            status: DoctorStatus::Fail,
            detail: "No active non-loopback IPv4 adapter was detected.".into(),
            hint: Some(
                "Connect this PC to Wi-Fi, Ethernet, a phone hotspot, or USB tethering, then re-run."
                    .into(),
            ),
        };
    }

    let preferred_ip = crate::net::preferred_pair_ip(ifaces);
    let preferred = preferred_ip.and_then(|ip| ifaces.iter().find(|i| i.ip == ip));
    let virtual_count = ifaces.iter().filter(|i| i.is_virtual()).count();
    let physical_count = ifaces.len().saturating_sub(virtual_count);

    if physical_count == 0 || preferred.is_some_and(LocalInterface::is_virtual) {
        let name = preferred
            .map(|i| i.name.as_str())
            .unwrap_or("virtual adapter");
        return DoctorCheck {
            name: "Network adapters".into(),
            status: DoctorStatus::Warn,
            detail: format!(
                "Only virtual adapters are available ({virtual_count} found); preferred is \"{name}\"."
            ),
            hint: Some(
                "WSL, Hyper-V, Docker, and VPN adapters cannot reach phones directly. Connect to Wi-Fi, Ethernet, or a phone hotspot and select that adapter."
                    .into(),
            ),
        };
    }

    let detail = if let Some(iface) = preferred {
        let masked = redact_ipv4(iface.ip);
        if virtual_count > 0 {
            format!(
                "Using \"{}\" ({}, {masked}); {virtual_count} virtual adapter(s) ranked lower.",
                iface.name,
                iface.kind_label()
            )
        } else {
            format!(
                "Using \"{}\" ({}, {masked}).",
                iface.name,
                iface.kind_label()
            )
        }
    } else {
        format!("{physical_count} active adapter(s) available.")
    };

    DoctorCheck {
        name: "Network adapters".into(),
        status: DoctorStatus::Ok,
        detail,
        hint: None,
    }
}

fn check_firewall(firewall: &FirewallStatus) -> DoctorCheck {
    match firewall {
        FirewallStatus::Ok => DoctorCheck {
            name: "Windows Firewall".into(),
            status: DoctorStatus::Ok,
            detail: "No blocking inbound UDP rule was found for this executable.".into(),
            hint: None,
        },
        FirewallStatus::PrivateOnly => DoctorCheck {
            name: "Windows Firewall".into(),
            status: DoctorStatus::Warn,
            detail: "Inbound UDP is only allowed on Private networks.".into(),
            hint: Some(
                "Mobile hotspots and USB tethering often default to Public. Allow Public networks in Windows Defender Firewall if pairing or discovery times out."
                    .into(),
            ),
        },
        FirewallStatus::Blocked { profiles } => DoctorCheck {
            name: "Windows Firewall".into(),
            status: DoctorStatus::Fail,
            detail: format!("An inbound UDP Block rule matches this executable ({profiles})."),
            hint: Some(
                "Open Windows Defender Firewall → Advanced settings → Inbound Rules and allow or delete the Block rule for this app."
                    .into(),
            ),
        },
    }
}

fn probe_udp_and_multicast(ifaces: &[LocalInterface]) -> DoctorCheck {
    let sock = match UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) {
        Ok(s) => s,
        Err(err) => {
            return DoctorCheck {
                name: "Local UDP & mDNS multicast".into(),
                status: DoctorStatus::Fail,
                detail: format!(
                    "Could not bind an ephemeral local UDP socket ({:?}).",
                    err.kind()
                ),
                hint: Some(
                    "Check local firewall/security software or restart the network adapter.".into(),
                ),
            };
        }
    };
    let _ = sock.set_nonblocking(true);

    let preferred = crate::net::preferred_pair_ip(ifaces)
        .filter(|ip| !ip.is_loopback() && !ip.is_unspecified());
    let join_result = match preferred {
        Some(ip) => sock
            .join_multicast_v4(&MDNS_MULTICAST, &ip)
            .map(|()| ip)
            .or_else(|err| {
                if err.kind() == ErrorKind::AddrNotAvailable {
                    sock.join_multicast_v4(&MDNS_MULTICAST, &Ipv4Addr::UNSPECIFIED)
                        .map(|()| Ipv4Addr::UNSPECIFIED)
                } else {
                    Err(err)
                }
            }),
        None => sock
            .join_multicast_v4(&MDNS_MULTICAST, &Ipv4Addr::UNSPECIFIED)
            .map(|()| Ipv4Addr::UNSPECIFIED),
    };

    let (mut status, mut detail, mut hint) = match join_result {
        Ok(joined_on) => {
            let _ = sock.leave_multicast_v4(&MDNS_MULTICAST, &joined_on);
            (
                DoctorStatus::Ok,
                "Ephemeral UDP bind and mDNS multicast join (224.0.0.251) succeeded.".to_string(),
                None,
            )
        }
        Err(err) => (
            DoctorStatus::Warn,
            format!(
                "Ephemeral UDP bind succeeded, but mDNS multicast join failed ({:?}).",
                err.kind()
            ),
            Some(
                "Automatic discovery may be blocked on this network. Use a manual peer IP or connect via hotspot/USB tether."
                    .into(),
            ),
        ),
    };

    match UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, MDNS_PORT)) {
        Ok(probe) => {
            drop(probe);
            detail.push_str(" UDP 5353 is free.");
        }
        Err(err) if err.kind() == ErrorKind::AddrInUse => {
            detail.push_str(
                " UDP 5353 is currently shared/in use by another service (normal on Windows).",
            );
        }
        Err(err) => {
            if status == DoctorStatus::Ok {
                status = DoctorStatus::Warn;
            }
            let _ = write!(detail, " UDP 5353 probe returned {:?}.", err.kind());
            if hint.is_none() {
                hint = Some(
                    "If automatic discovery stays offline, enter the phone's IPv4 address manually."
                        .into(),
                );
            }
        }
    }

    DoctorCheck {
        name: "Local UDP & mDNS multicast".into(),
        status,
        detail,
        hint,
    }
}

fn check_manual_peer(ifaces: &[LocalInterface], raw_ip: &str) -> DoctorCheck {
    let Ok(peer_ip) = raw_ip.parse::<Ipv4Addr>() else {
        return DoctorCheck {
            name: "Manual peer route".into(),
            status: DoctorStatus::Fail,
            detail: "Manual peer IP is not a valid IPv4 address.".into(),
            hint: Some(
                "Clear the manual IP field to use automatic discovery, or enter a dotted IPv4 address."
                    .into(),
            ),
        };
    };

    if peer_ip.is_unspecified()
        || peer_ip.is_multicast()
        || peer_ip.is_broadcast()
        || peer_ip.is_loopback()
    {
        return DoctorCheck {
            name: "Manual peer route".into(),
            status: DoctorStatus::Warn,
            detail: "Manual peer IP is not a LAN unicast address.".into(),
            hint: Some("Enter the phone's Wi-Fi, hotspot, or USB tether IPv4 address.".into()),
        };
    }

    let masked = redact_ipv4(peer_ip);
    let peer_oct = peer_ip.octets();
    let same_subnet = ifaces.iter().any(|i| {
        if i.is_virtual() {
            return false;
        }
        let local = i.ip.octets();
        local[0] == peer_oct[0] && local[1] == peer_oct[1] && local[2] == peer_oct[2]
    });

    let sock = match UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) {
        Ok(s) => s,
        Err(err) => {
            return DoctorCheck {
                name: "Manual peer route".into(),
                status: DoctorStatus::Fail,
                detail: format!(
                    "Could not create a UDP socket to check {masked}:{SHARE_PORT} ({:?}).",
                    err.kind()
                ),
                hint: Some("Check local network health and firewall settings.".into()),
            };
        }
    };
    let _ = sock.set_nonblocking(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));
    let _ = sock.set_write_timeout(Some(Duration::from_millis(200)));

    if let Err(err) = sock.connect(SocketAddrV4::new(peer_ip, SHARE_PORT)) {
        return DoctorCheck {
            name: "Manual peer route".into(),
            status: DoctorStatus::Fail,
            detail: format!(
                "No OS UDP route to {masked}:{SHARE_PORT} ({:?}).",
                err.kind()
            ),
            hint: Some(
                "Confirm both devices are on the same Wi-Fi, hotspot, or USB tether network."
                    .into(),
            ),
        };
    }

    if same_subnet {
        DoctorCheck {
            name: "Manual peer route".into(),
            status: DoctorStatus::Ok,
            detail: format!(
                "Local route exists to {masked}:{SHARE_PORT} (same /24 subnet); UDP cannot confirm the peer app is listening without a handshake."
            ),
            hint: Some(
                "If probes still time out, check router AP/client isolation (guest/public Wi-Fi often blocks direct device-to-device UDP) or switch to a phone hotspot or USB tether."
                    .into(),
            ),
        }
    } else {
        DoctorCheck {
            name: "Manual peer route".into(),
            status: DoctorStatus::Warn,
            detail: format!(
                "OS route exists to {masked}:{SHARE_PORT}, but it is outside the /24 subnet of active physical adapters."
            ),
            hint: Some(
                "Verify the manual IP matches your phone's current network. Separate VLANs or AP/client isolation can block direct UDP traffic."
                    .into(),
            ),
        }
    }
}

pub fn mask_identifier(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return "none".to_string();
    }
    let hex = meldhop_transfer::sha256_hex(trimmed.as_bytes());
    format!("id:{}", &hex[..8])
}

pub fn subnet_class(ip: Ipv4Addr) -> &'static str {
    let [a, b, ..] = ip.octets();
    if ip.is_loopback() {
        "loopback"
    } else if a == 10 {
        "RFC1918 10/8"
    } else if a == 172 && (16..=31).contains(&b) {
        "RFC1918 172.16/12"
    } else if a == 192 && b == 168 {
        "RFC1918 192.168/16"
    } else if a == 169 && b == 254 {
        "link-local 169.254/16"
    } else if a == 100 && (64..=127).contains(&b) {
        "CGNAT 100.64/10"
    } else {
        "other"
    }
}

pub fn redact_ipv4(ip: Ipv4Addr) -> String {
    if ip == Ipv4Addr::UNSPECIFIED || ip == Ipv4Addr::LOCALHOST || ip == MDNS_MULTICAST {
        return ip.to_string();
    }
    let [a, b, ..] = ip.octets();
    if a == 10 || (a == 172 && (16..=31).contains(&b)) || (a == 100 && (64..=127).contains(&b)) {
        format!("{a}.{b}.*.*")
    } else if a == 192 && b == 168 {
        "192.168.*.*".to_string()
    } else if a == 169 && b == 254 {
        "169.254.*.*".to_string()
    } else if a == 127 {
        "127.*.*.*".to_string()
    } else {
        "<redacted-ip>".to_string()
    }
}

pub fn format_utc_timestamp(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let secs_of_day = unix_secs % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Howard Hinnant's civil_from_days algorithm (proleptic Gregorian calendar).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

pub fn sanitize_text(input: &str) -> String {
    let mut s = input.to_string();
    if let Ok(profile) = std::env::var("USERPROFILE")
        && !profile.is_empty()
    {
        s = replace_ascii_case_insensitive(&s, &profile, "%USERPROFILE%");
    }
    s = redact_pair_payloads(&s);
    s = redact_mh1_tokens(&s);
    s = redact_urls(&s);
    s = redact_share_paths(&s);
    s = redact_auth_headers(&s);
    s = redact_kv_secrets(&s);
    s = redact_user_paths(&s);
    s = redact_ipv4_in_text(&s);
    let cleaned: String = s
        .chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect();
    truncate_chars(cleaned.trim(), MAX_SANITIZED_LEN)
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(3)).collect();
    out.push_str("...");
    out
}

fn replace_ascii_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() || !needle.is_ascii() {
        return haystack.replace(needle, replacement);
    }
    let lower_hay = haystack.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(haystack.len());
    let mut cursor = 0;
    while let Some(rel) = lower_hay[cursor..].find(&lower_needle) {
        let start = cursor + rel;
        out.push_str(&haystack[cursor..start]);
        out.push_str(replacement);
        cursor = start + needle.len();
    }
    out.push_str(&haystack[cursor..]);
    out
}

fn redact_pair_payloads(input: &str) -> String {
    const PREFIX: &str = "meldhop-pair:";
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(rel) = lower[cursor..].find(PREFIX) {
        let start = cursor + rel;
        out.push_str(&input[cursor..start]);
        out.push_str("[REDACTED_PAIR_PAYLOAD]");
        let mut end = start + PREFIX.len();
        let rest = &input[end..];
        if rest.starts_with('{') {
            let mut depth = 0usize;
            let mut in_str = false;
            let mut escape = false;
            for (offset, ch) in rest.char_indices() {
                end = start + PREFIX.len() + offset + ch.len_utf8();
                if in_str {
                    if escape {
                        escape = false;
                    } else if ch == '\\' {
                        escape = true;
                    } else if ch == '"' {
                        in_str = false;
                    }
                    continue;
                }
                match ch {
                    '"' => in_str = true,
                    '{' => depth += 1,
                    '}' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
            }
        } else {
            for (offset, ch) in rest.char_indices() {
                if ch.is_whitespace() || matches!(ch, '"' | '\'' | ')' | '>' | ']' | ',') {
                    end = start + PREFIX.len() + offset;
                    break;
                }
                end = start + PREFIX.len() + offset + ch.len_utf8();
            }
        }
        cursor = end;
    }
    out.push_str(&input[cursor..]);
    out
}

fn redact_mh1_tokens(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(rel) = input[cursor..].find("MH1.") {
        let start = cursor + rel;
        out.push_str(&input[cursor..start]);
        let prev_ok = start == 0
            || !input[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric());
        if !prev_ok {
            out.push_str("MH1.");
            cursor = start + 4;
            continue;
        }
        out.push_str("[REDACTED_TOKEN]");
        let mut end = start + 4;
        for (offset, ch) in input[end..].char_indices() {
            if !(ch.is_ascii_alphanumeric()
                || matches!(ch, '-' | '_' | '.' | '~' | '=' | '+' | '/'))
            {
                end = start + 4 + offset;
                break;
            }
            end = start + 4 + offset + ch.len_utf8();
        }
        cursor = end;
    }
    out.push_str(&input[cursor..]);
    out
}

fn redact_urls(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while cursor < input.len() {
        let slice = &lower[cursor..];
        let next = ["https://", "http://", "wss://", "ws://"]
            .into_iter()
            .filter_map(|scheme| slice.find(scheme).map(|pos| (pos, scheme.len())))
            .min_by_key(|&(pos, _)| pos);
        let Some((rel, scheme_len)) = next else {
            out.push_str(&input[cursor..]);
            break;
        };
        let start = cursor + rel;
        out.push_str(&input[cursor..start]);
        out.push_str("[REDACTED_URL]");
        let rest = &input[start + scheme_len..];
        let mut end = input.len();
        for (offset, ch) in rest.char_indices() {
            if ch.is_whitespace() || matches!(ch, '"' | '\'' | ')' | '>' | ']' | ',' | ';') {
                end = start + scheme_len + offset;
                break;
            }
        }
        cursor = end;
    }
    out
}

fn redact_share_paths(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while let Some(rel) = input[cursor..].find("/s/") {
        let start = cursor + rel;
        let prev = input[..start].chars().next_back();
        let boundary = prev.is_none_or(|c| {
            c.is_whitespace() || matches!(c, '"' | '\'' | '(' | '[' | ':' | ',' | '=')
        });
        out.push_str(&input[cursor..start]);
        if !boundary {
            out.push_str("/s/");
            cursor = start + 3;
            continue;
        }
        out.push_str("/s/[REDACTED_TOKEN]");
        let rest = &input[start + 3..];
        let mut end = input.len();
        for (offset, ch) in rest.char_indices() {
            if ch.is_whitespace() || matches!(ch, '"' | '\'' | ')' | '>' | ']' | ',' | ';' | '#') {
                end = start + 3 + offset;
                break;
            }
        }
        cursor = end;
    }
    out.push_str(&input[cursor..]);
    out
}

fn redact_auth_headers(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while cursor < input.len() {
        let slice = &lower[cursor..];
        let next = ["authorization:", "bearer "]
            .into_iter()
            .filter_map(|kw| slice.find(kw).map(|pos| (pos, kw)))
            .min_by_key(|&(pos, _)| pos);
        let Some((rel, kw)) = next else {
            out.push_str(&input[cursor..]);
            break;
        };
        let start = cursor + rel;
        out.push_str(&input[cursor..start]);
        if kw == "authorization:" {
            out.push_str("Authorization: [REDACTED]");
            let rest = &input[start + kw.len()..];
            let end = rest
                .find('\n')
                .map_or(input.len(), |off| start + kw.len() + off);
            cursor = end;
        } else {
            out.push_str("Bearer [REDACTED]");
            let rest = &input[start + kw.len()..];
            let mut end = input.len();
            for (offset, ch) in rest.char_indices() {
                if ch.is_whitespace() || matches!(ch, '"' | '\'' | ',' | ';' | ')' | ']') {
                    end = start + kw.len() + offset;
                    break;
                }
            }
            cursor = end;
        }
    }
    out
}

fn redact_kv_secrets(input: &str) -> String {
    const KEYS: &[&str] = &[
        "private_key",
        "certificate",
        "invitation",
        "password",
        "passwd",
        "secret",
        "invite",
        "token",
        "auth",
        "pin",
        "fp",
    ];
    let lower = input.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let prev_is_word = i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if !prev_is_word && let Some(&key) = KEYS.iter().find(|k| lower[i..].starts_with(**k)) {
            let mut j = i + key.len();
            let quoted_key = i > 0 && bytes[i - 1] == b'"' && j < bytes.len() && bytes[j] == b'"';
            if quoted_key {
                j += 1;
            }
            while quoted_key && j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            let sep_ok = if quoted_key {
                j < bytes.len() && bytes[j] == b':'
            } else {
                j < bytes.len() && bytes[j] == b'='
            };
            if sep_ok {
                let sep = bytes[j] as char;
                out.push_str(&input[i..i + key.len()]);
                if quoted_key {
                    out.push('"');
                }
                out.push(sep);
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    out.push(bytes[j] as char);
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let quote = bytes[j];
                    out.push(quote as char);
                    out.push_str("[REDACTED]");
                    out.push(quote as char);
                    j += 1;
                    let mut escape = false;
                    while j < bytes.len() {
                        let b = bytes[j];
                        j += 1;
                        if escape {
                            escape = false;
                        } else if b == b'\\' {
                            escape = true;
                        } else if b == quote {
                            break;
                        }
                    }
                } else {
                    out.push_str("[REDACTED]");
                    while j < bytes.len()
                        && !bytes[j].is_ascii_whitespace()
                        && !matches!(
                            bytes[j],
                            b'&' | b',' | b';' | b')' | b'}' | b']' | b'"' | b'\''
                        )
                    {
                        j += 1;
                    }
                }
                i = j;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn redact_user_paths(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        // Windows drive path: C:\Users\<name> or C:/Users/<name>
        if i + 9 <= bytes.len()
            && bytes[i].is_ascii_alphabetic()
            && bytes[i + 1] == b':'
            && matches!(bytes[i + 2], b'\\' | b'/')
            && lower[i + 3..].starts_with("users")
            && matches!(bytes[i + 8], b'\\' | b'/')
        {
            out.push_str("%USERPROFILE%");
            let mut j = i + 9;
            while j < bytes.len()
                && !matches!(
                    bytes[j],
                    b'\\' | b'/' | b'"' | b'\'' | b',' | b';' | b')' | b']'
                )
                && !bytes[j].is_ascii_whitespace()
            {
                j += 1;
            }
            i = j;
            continue;
        }
        // POSIX home path: /home/<name> or /Users/<name>
        let prev_is_path_char =
            i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if !prev_is_path_char {
            let prefix_len = if lower[i..].starts_with("/home/") {
                Some(6)
            } else if lower[i..].starts_with("/users/") {
                Some(7)
            } else {
                None
            };
            if let Some(len) = prefix_len {
                out.push_str("%USERPROFILE%");
                let mut j = i + len;
                while j < bytes.len()
                    && !matches!(
                        bytes[j],
                        b'/' | b'\\' | b'"' | b'\'' | b',' | b';' | b')' | b']'
                    )
                    && !bytes[j].is_ascii_whitespace()
                {
                    j += 1;
                }
                i = j;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn redact_ipv4_in_text(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        let prev_blocked = i > 0 && (bytes[i - 1].is_ascii_digit() || bytes[i - 1] == b'.');
        if !prev_blocked && bytes[i].is_ascii_digit() {
            let mut end = i;
            while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
                end += 1;
            }
            let raw_candidate = &input[i..end];
            let candidate = raw_candidate.trim_end_matches('.');
            let trailing_dots = raw_candidate.len() - candidate.len();
            if candidate.matches('.').count() == 3
                && let Ok(ip) = candidate.parse::<Ipv4Addr>()
            {
                out.push_str(&redact_ipv4(ip));
                i = end - trailing_dots;
                continue;
            }
            out.push_str(raw_candidate);
            i = end;
            continue;
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn build_redacted_report(ctx: &RedactedReportContext<'_>) -> String {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let ts = format_utc_timestamp(now_secs);

    let redact_with_peer = |raw: &str| -> String {
        let mut text = raw.to_string();
        if let Some(name) = ctx
            .peer_name
            .map(str::trim)
            .filter(|n| n.chars().count() >= 2)
        {
            text = replace_ascii_case_insensitive(&text, name, &mask_identifier(name));
        }
        if let Some(id) = ctx.peer_id.map(str::trim).filter(|n| !n.is_empty()) {
            text = replace_ascii_case_insensitive(&text, id, &mask_identifier(id));
        }
        sanitize_text(&text)
    };

    let mut out = String::new();
    let _ = writeln!(out, "# MeldHop Redacted Diagnostics Report");
    let _ = writeln!(
        out,
        "Note: IP host octets, public IPs, device names, peer IDs, pairing payloads, tokens, URLs, and user folder paths are redacted."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "- version: {}", ctx.app_version);
    let _ = writeln!(out, "- os: {}", std::env::consts::OS);
    let _ = writeln!(out, "- arch: {}", std::env::consts::ARCH);
    let _ = writeln!(out, "- timestamp_utc: {ts}");
    let _ = writeln!(out, "- install_mode: {}", ctx.install_mode);
    let _ = writeln!(
        out,
        "- active_peer: {}",
        ctx.peer_id
            .map(mask_identifier)
            .unwrap_or_else(|| "none".into())
    );
    let firewall_label = match ctx.firewall {
        FirewallStatus::Ok => "Ok".to_string(),
        FirewallStatus::PrivateOnly => "PrivateOnly".to_string(),
        FirewallStatus::Blocked { profiles } => format!("Blocked ({})", sanitize_text(profiles)),
    };
    let _ = writeln!(out, "- firewall: {firewall_label}");

    let _ = writeln!(out);
    let _ = writeln!(out, "## Network Interfaces");
    if ctx.ifaces.is_empty() {
        let _ = writeln!(out, "- (none detected)");
    } else {
        for iface in ctx.ifaces {
            let name = redact_with_peer(&iface.name);
            let _ = writeln!(
                out,
                "- \"{name}\" | kind={} | virtual={} | hotspot={} | subnet={} | ip={}",
                iface.kind_label(),
                iface.is_virtual(),
                iface.likely_hotspot,
                subnet_class(iface.ip),
                redact_ipv4(iface.ip),
            );
        }
    }

    let _ = writeln!(out);
    let _ = writeln!(out, "## Connection Doctor");
    if ctx.checks.is_empty() {
        let _ = writeln!(out, "- (checks not run)");
    } else {
        for check in ctx.checks {
            let name = redact_with_peer(&check.name);
            let detail = redact_with_peer(&check.detail);
            let _ = writeln!(out, "- [{}] {name}: {detail}", check.status.label());
            if let Some(hint) = &check.hint {
                let _ = writeln!(out, "  hint: {}", redact_with_peer(hint));
            }
        }
    }

    let _ = writeln!(out);
    let _ = writeln!(out, "## Recent Errors");
    let errors: Vec<String> = ctx
        .recent_errors
        .iter()
        .map(|e| redact_with_peer(e))
        .filter(|e| !e.is_empty())
        .take(MAX_ERROR_LINES)
        .collect();
    if errors.is_empty() {
        let _ = writeln!(out, "- (none)");
    } else {
        for err in errors {
            let _ = writeln!(out, "- {err}");
        }
    }

    out
}

fn reject_symlink_or_reparse(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                bail!("Refusing to overwrite a symbolic link.");
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                    bail!("Refusing to overwrite a reparse point.");
                }
            }
            if !meta.file_type().is_file() {
                bail!("Destination path is not a regular file.");
            }
            Ok(())
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err).context("Could not inspect destination path"),
    }
}

pub fn export_redacted_report(path: &Path, report: &str) -> Result<()> {
    if path.as_os_str().is_empty() {
        bail!("Destination path is empty.");
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .context("Destination path has no parent directory.")?;
    let parent_meta = fs::metadata(parent).context("Destination directory is unavailable")?;
    if !parent_meta.is_dir() {
        bail!("Destination parent is not a directory.");
    }

    reject_symlink_or_reparse(path)?;

    let mut tmp = tempfile::NamedTempFile::new_in(parent)
        .context("Could not create temporary report file")?;
    tmp.write_all(report.as_bytes())
        .context("Could not write diagnostics report")?;
    tmp.flush().context("Could not flush diagnostics report")?;
    tmp.as_file()
        .sync_all()
        .context("Could not sync diagnostics report")?;

    reject_symlink_or_reparse(path)?;

    tmp.persist(path)
        .map_err(|err| err.error)
        .context("Could not finalize diagnostics report")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redaction_strips_pair_payload_tokens_paths_and_private_ips() {
        let sample = concat!(
            r#"Pair meldhop-pair:{"ip":"10.249.110.51","port":46272,"secret":"supersecret123"} "#,
            "failed at http://192.168.43.1:53317/api/v2?token=tok123 ",
            "link /s/AbCdEf123456?pin=9988 ",
            r#"file C:\Users\ashis\AppData\Local\MeldHop\inbox.sqlite3 "#,
            "posix /home/alice/.config/meldhop ",
            "peer 172.24.160.1:46272 pub 203.0.113.7. ",
            r#"Bearer mysecrettoken "password":"pw123" "#,
            "MH1.abcdefgh12345 ",
            "v0.6.0 exit code 5",
        );
        let out = sanitize_text(sample);
        for leaked in [
            "supersecret123",
            "10.249.110.51",
            "192.168.43.1",
            "tok123",
            "AbCdEf123456",
            "9988",
            "ashis",
            "alice",
            "172.24.160.1",
            "203.0.113.7",
            "mysecrettoken",
            "pw123",
            "abcdefgh12345",
        ] {
            assert!(!out.contains(leaked), "leaked `{leaked}` in `{out}`");
        }
        assert!(out.contains("[REDACTED_PAIR_PAYLOAD]"), "{out}");
        assert!(out.contains("[REDACTED_URL]"), "{out}");
        assert!(out.contains("/s/[REDACTED_TOKEN]"), "{out}");
        assert!(
            out.contains("%USERPROFILE%\\AppData\\Local\\MeldHop"),
            "{out}"
        );
        assert!(out.contains("%USERPROFILE%/.config/meldhop"), "{out}");
        assert!(out.contains("172.24.*.*:46272"), "{out}");
        assert!(out.contains("<redacted-ip>"), "{out}");
        assert!(out.contains("Bearer [REDACTED]"), "{out}");
        assert!(out.contains("\"password\":\"[REDACTED]\""), "{out}");
        assert!(out.contains("v0.6.0 exit code 5"), "{out}");
    }

    #[test]
    fn build_redacted_report_masks_peer_name_id_and_ips() {
        let ifaces = vec![LocalInterface {
            name: "Ethernet 2".into(),
            ip: Ipv4Addr::new(10, 249, 110, 51),
            likely_hotspot: false,
        }];
        let firewall = FirewallStatus::Blocked {
            profiles: "Private, Public".into(),
        };
        let checks = run_connection_doctor(&ifaces, None, &firewall);
        let raw_peer_id = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let raw_peer_name = "Alice Nord";
        let raw_err = r#"Timeout contacting Alice Nord at 10.249.110.100:46272 with meldhop-pair:{"s":"xyz"} from C:\Users\Alice\tmp"#;
        let report = build_redacted_report(&RedactedReportContext {
            app_version: "0.6.0",
            install_mode: "portable",
            ifaces: &ifaces,
            firewall: &firewall,
            checks: &checks,
            peer_id: Some(raw_peer_id),
            peer_name: Some(raw_peer_name),
            recent_errors: &[raw_err],
        });
        assert!(report.contains("0.6.0"));
        assert!(report.contains("portable"));
        assert!(report.contains("Blocked (Private, Public)"));
        assert!(report.contains(&mask_identifier(raw_peer_id)));
        assert!(report.contains("10.249.*.*"));
        assert!(report.contains("RFC1918 10/8"));
        for leaked in [
            "10.249.110.51",
            "10.249.110.100",
            raw_peer_id,
            raw_peer_name,
            "xyz",
            r"\Alice\",
        ] {
            assert!(!report.contains(leaked), "leaked `{leaked}` in:\n{report}");
        }
    }

    #[test]
    fn doctor_warns_on_virtual_only_and_blocked_firewall() {
        let ifaces = vec![LocalInterface {
            name: "vEthernet (WSL)".into(),
            ip: Ipv4Addr::new(172, 24, 160, 1),
            likely_hotspot: false,
        }];
        let firewall = FirewallStatus::Blocked {
            profiles: "Private, Public".into(),
        };
        let checks = run_connection_doctor(&ifaces, None, &firewall);
        assert_eq!(checks[0].name, "Network adapters");
        assert_eq!(checks[0].status, DoctorStatus::Warn);
        assert_eq!(checks[1].name, "Windows Firewall");
        assert_eq!(checks[1].status, DoctorStatus::Fail);
        assert_eq!(checks[2].name, "Local UDP & mDNS multicast");
    }

    #[test]
    fn doctor_flags_private_only_and_manual_ip_isolation_hint() {
        let ifaces = vec![LocalInterface {
            name: "Wi-Fi".into(),
            ip: Ipv4Addr::new(192, 168, 1, 10),
            likely_hotspot: false,
        }];
        let checks =
            run_connection_doctor(&ifaces, Some("192.168.43.1"), &FirewallStatus::PrivateOnly);
        assert_eq!(checks[0].status, DoctorStatus::Ok);
        assert_eq!(checks[1].status, DoctorStatus::Warn);
        let manual = checks
            .iter()
            .find(|c| c.name == "Manual peer route")
            .expect("manual peer check");
        assert_eq!(manual.status, DoctorStatus::Warn);
        assert!(manual.detail.contains("192.168.*.*"));
        assert!(manual.hint.as_deref().unwrap_or("").contains("isolation"));

        let bad = run_connection_doctor(&ifaces, Some("not-an-ip"), &FirewallStatus::Ok);
        assert_eq!(bad.last().unwrap().status, DoctorStatus::Fail);
    }

    #[test]
    fn export_redacted_report_writes_file_and_refuses_symlink() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let out = dir.path().join("meldhop-diagnostics.txt");
        export_redacted_report(&out, "first report\n")?;
        assert_eq!(fs::read_to_string(&out)?, "first report\n");
        export_redacted_report(&out, "second report\n")?;
        assert_eq!(fs::read_to_string(&out)?, "second report\n");

        let secret = dir.path().join("secret.txt");
        fs::write(&secret, "keep me")?;
        let link = dir.path().join("link.txt");
        #[cfg(windows)]
        {
            match std::os::windows::fs::symlink_file(&secret, &link) {
                Ok(()) => {
                    assert!(export_redacted_report(&link, "overwrite").is_err());
                    assert_eq!(fs::read_to_string(&secret)?, "keep me");
                }
                Err(err) if err.raw_os_error() == Some(1314) => {
                    // Symlink creation requires Developer Mode or elevated privileges on Windows.
                }
                Err(err) => return Err(err.into()),
            }
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&secret, &link)?;
            assert!(export_redacted_report(&link, "overwrite").is_err());
            assert_eq!(fs::read_to_string(&secret)?, "keep me");
        }
        Ok(())
    }

    #[test]
    fn format_utc_timestamp_matches_known_dates() {
        assert_eq!(format_utc_timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc_timestamp(1_767_225_600), "2026-01-01T00:00:00Z");
    }
}
