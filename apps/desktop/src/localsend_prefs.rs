//! LocalSend-inspired discovery, receive-safety, web-share, and window settings
//! persisted in MeldHop's local SQLite `settings` table.

use std::{
    collections::HashSet,
    net::Ipv4Addr,
    path::{Path, PathBuf},
};

use anyhow::Result;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::storage;

pub const DEFAULT_PORT: u16 = 53317;
pub const DEFAULT_MULTICAST_GROUP: &str = "224.0.0.167";
const PREFS_KEY: &str = "localsend_prefs";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickSaveMode {
    #[default]
    Off,
    PairedOnly,
    Always,
}

impl QuickSaveMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::PairedOnly, Self::Always];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Ask first",
            Self::PairedOnly => "Favorites / paired only",
            Self::Always => "Auto-accept all",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Off => "Prompt before saving any incoming LAN transfer.",
            Self::PairedOnly => "Auto-save from favorited LocalSend devices without asking.",
            Self::Always => "Save incoming LAN files immediately (use carefully on shared Wi-Fi).",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SendMode {
    #[default]
    Single,
    Multiple,
    ViaLink,
}

impl SendMode {
    pub const ALL: [Self; 3] = [Self::Single, Self::Multiple, Self::ViaLink];

    pub fn label(self) -> &'static str {
        match self {
            Self::Single => "Single",
            Self::Multiple => "Multiple (1:N)",
            Self::ViaLink => "Via link (Web)",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalSendPrefs {
    pub alias: String,
    pub quick_save: QuickSaveMode,
    pub receive_pin: Option<String>,
    pub save_destination: Option<String>,
    pub auto_finish: bool,
    pub save_to_history: bool,
    pub verify_checksums: bool,
    pub create_checksums: bool,
    pub send_mode: SendMode,
    pub web_auto_accept: bool,
    pub web_allow_upload: bool,
    pub always_on_top: bool,
    pub save_window_placement: bool,
    pub window_pos: Option<[i32; 2]>,
    pub window_size: Option<[f32; 2]>,
    pub discovery_enabled: bool,
    // Existing profiles keep the original HTTP listener until explicitly switched.
    #[serde(default)]
    pub receive_https: bool,
    pub port: u16,
    pub multicast_group: String,
    pub interface_whitelist: Vec<String>,
    pub interface_blacklist: Vec<String>,
    pub favorites: Vec<String>,
}

impl Default for LocalSendPrefs {
    fn default() -> Self {
        Self {
            alias: default_device_alias(),
            quick_save: QuickSaveMode::Off,
            receive_pin: None,
            save_destination: None,
            auto_finish: false,
            save_to_history: true,
            verify_checksums: true,
            create_checksums: true,
            send_mode: SendMode::Single,
            web_auto_accept: false,
            web_allow_upload: true,
            always_on_top: false,
            save_window_placement: true,
            window_pos: None,
            window_size: None,
            discovery_enabled: true,
            receive_https: true,
            port: DEFAULT_PORT,
            multicast_group: DEFAULT_MULTICAST_GROUP.to_string(),
            interface_whitelist: Vec::new(),
            interface_blacklist: Vec::new(),
            favorites: Vec::new(),
        }
    }
}

impl LocalSendPrefs {
    pub fn protocol(&self) -> &'static str {
        if self.receive_https { "https" } else { "http" }
    }

    pub fn load(db: &Connection) -> Result<Self> {
        let Some(raw) = storage::get_setting(db, PREFS_KEY)? else {
            return Ok(Self::default());
        };
        let mut prefs = serde_json::from_str::<Self>(&raw).unwrap_or_default();
        prefs.sanitize();
        Ok(prefs)
    }

    pub fn save(&self, db: &Connection) -> Result<()> {
        storage::set_setting(db, PREFS_KEY, &serde_json::to_string(self)?)
    }

    pub fn sanitize(&mut self) {
        let trimmed = self.alias.trim();
        if trimmed.is_empty()
            || trimmed.chars().count() > 48
            || trimmed.chars().any(char::is_control)
        {
            self.alias = default_device_alias();
        } else {
            self.alias = trimmed.to_string();
        }
        if self.port < 1024 {
            self.port = DEFAULT_PORT;
        }
        if self
            .multicast_group
            .parse::<Ipv4Addr>()
            .ok()
            .is_none_or(|ip| !ip.is_multicast())
        {
            self.multicast_group = DEFAULT_MULTICAST_GROUP.to_string();
        }
        if let Some(pin) = &self.receive_pin {
            let p = pin.trim();
            if p.is_empty() || p.len() > 32 || p.chars().any(char::is_control) {
                self.receive_pin = None;
            } else {
                self.receive_pin = Some(p.to_string());
            }
        }
    }

    pub fn multicast_addr(&self) -> Ipv4Addr {
        self.multicast_group
            .parse::<Ipv4Addr>()
            .ok()
            .filter(|ip| ip.is_multicast())
            .unwrap_or_else(|| DEFAULT_MULTICAST_GROUP.parse().unwrap())
    }

    pub fn effective_receive_dir(&self, profile_root: &Path) -> PathBuf {
        if let Some(custom) = self.save_destination.as_deref() {
            let path = PathBuf::from(custom.trim());
            if path.is_absolute() && path.is_dir() {
                return path;
            }
        }
        profile_root.join("files")
    }

    pub fn is_favorite(&self, fingerprint: &str) -> bool {
        let fp = fingerprint.trim().to_ascii_uppercase();
        !fp.is_empty() && self.favorites.iter().any(|f| f.eq_ignore_ascii_case(&fp))
    }

    pub fn toggle_favorite(&mut self, fingerprint: &str) {
        let fp = fingerprint.trim().to_ascii_uppercase();
        if fp.is_empty() {
            return;
        }
        if let Some(pos) = self
            .favorites
            .iter()
            .position(|f| f.eq_ignore_ascii_case(&fp))
        {
            self.favorites.remove(pos);
        } else {
            self.favorites.push(fp);
        }
    }

    /// Returns true if an adapter name or IPv4 address passes allow/block lists.
    /// Entries may be interface names (case-insensitive substring) or IPv4 prefixes like `192.168.1.`.
    pub fn interface_allowed(&self, name: &str, ip: Ipv4Addr) -> bool {
        let ip_str = ip.to_string();
        let name_lower = name.to_ascii_lowercase();
        let matches = |pattern: &str| {
            let p = pattern.trim().to_ascii_lowercase();
            if p.is_empty() {
                return false;
            }
            if p.contains('*') {
                let prefix = p.trim_end_matches('*');
                return ip_str.starts_with(prefix) || name_lower.contains(prefix);
            }
            ip_str == p || ip_str.starts_with(&p) || name_lower.contains(&p)
        };
        if !self.interface_whitelist.is_empty()
            && !self.interface_whitelist.iter().any(|pat| matches(pat))
        {
            return false;
        }
        !self.interface_blacklist.iter().any(|pat| matches(pat))
    }

    pub fn whitelist_csv(&self) -> String {
        self.interface_whitelist.join(", ")
    }

    pub fn blacklist_csv(&self) -> String {
        self.interface_blacklist.join(", ")
    }

    pub fn set_whitelist_csv(&mut self, csv: &str) {
        self.interface_whitelist = split_csv(csv);
    }

    pub fn set_blacklist_csv(&mut self, csv: &str) {
        self.interface_blacklist = split_csv(csv);
    }
}

fn split_csv(raw: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64)
        .filter(|s| seen.insert(s.to_ascii_lowercase()))
        .map(str::to_string)
        .collect()
}

pub fn system_device_name() -> Option<String> {
    std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::env::var("HOSTNAME").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
}

pub fn default_device_alias() -> String {
    system_device_name().unwrap_or_else(random_alias)
}

pub fn random_alias() -> String {
    const ADJ: &[&str] = &[
        "Amber", "Brisk", "Calm", "Cobalt", "Crisp", "Ember", "Frost", "Harbor", "Lunar", "Maple",
        "Mist", "Nova", "Pine", "Quiet", "River", "Silver", "Solar", "Swift", "Timber", "Velvet",
    ];
    const NOUN: &[&str] = &[
        "Beacon", "Bridge", "Compass", "Drift", "Falcon", "Fjord", "Glider", "Lantern", "Lark",
        "Meadow", "Orbit", "Otter", "Pebble", "Quill", "Ridge", "Robin", "Sail", "Spark", "Spruce",
        "Wave",
    ];
    let seed = meldhop_transfer::random_token_hex(4).unwrap_or_else(|_| "1a2b3c4d".into());
    let n = u32::from_str_radix(&seed[..8.min(seed.len())], 16).unwrap_or(42);
    format!(
        "{} {}",
        ADJ[(n as usize) % ADJ.len()],
        NOUN[((n >> 8) as usize) % NOUN.len()]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_allow_and_block_lists() {
        let mut prefs = LocalSendPrefs::default();
        let wifi = Ipv4Addr::new(192, 168, 1, 20);
        let vpn = Ipv4Addr::new(10, 8, 0, 5);
        assert!(prefs.interface_allowed("Wi-Fi", wifi));
        prefs.set_blacklist_csv("10.8., vpn");
        assert!(prefs.interface_allowed("Wi-Fi", wifi));
        assert!(!prefs.interface_allowed("WireGuard VPN", vpn));
        prefs.set_whitelist_csv("192.168.1.*");
        assert!(prefs.interface_allowed("Wi-Fi", wifi));
        assert!(!prefs.interface_allowed("Ethernet", Ipv4Addr::new(192, 168, 2, 5)));
    }

    #[test]
    fn existing_http_profiles_can_opt_in_to_https() {
        assert_eq!(LocalSendPrefs::default().protocol(), "https");
        let mut existing: LocalSendPrefs = serde_json::from_str(r#"{"alias":"Phone"}"#).unwrap();
        assert_eq!(existing.protocol(), "http");
        existing.receive_https = true;
        let saved = serde_json::to_string(&existing).unwrap();
        assert_eq!(
            serde_json::from_str::<LocalSendPrefs>(&saved)
                .unwrap()
                .protocol(),
            "https"
        );
    }

    #[test]
    fn roundtrip_and_sanitize() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = storage::open_db(tmp.path())?;
        let mut prefs = LocalSendPrefs {
            quick_save: QuickSaveMode::PairedOnly,
            receive_pin: Some("1234".into()),
            port: 80,                          // sanitized back to default
            multicast_group: "1.2.3.4".into(), // not multicast
            ..Default::default()
        };
        prefs.toggle_favorite("abcd1234");
        prefs.sanitize();
        assert_eq!(prefs.port, DEFAULT_PORT);
        assert_eq!(prefs.multicast_group, DEFAULT_MULTICAST_GROUP);
        assert!(prefs.is_favorite("ABCD1234"));
        prefs.save(&db)?;
        let loaded = LocalSendPrefs::load(&db)?;
        assert_eq!(loaded.quick_save, QuickSaveMode::PairedOnly);
        assert_eq!(loaded.receive_pin.as_deref(), Some("1234"));
        assert!(loaded.is_favorite("abcd1234"));
        Ok(())
    }
}
