use std::net::SocketAddrV4;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

mod frame;
pub use frame::{LIMIT, check_size};

// Canonical MeldHop wire and mDNS identifiers (v0.6.0+).
pub const ALPN: &[u8] = b"meldhop/file/1";
pub const SERVER_NAME: &str = "receiver.meldhop.invalid";
pub const SECRET_LEN: usize = 32;
pub const INVITE_LIMIT: usize = 8192;
pub const RECEIVED: &[u8] = b"stored";
pub const SHARE_ALPN: &[u8] = b"meldhop/share/1";
pub const PAIR_ALPN: &[u8] = b"meldhop/pair/1";
pub const SHARE_SERVICE: &str = "_meldhop._udp.local.";
pub const SHARE_PORT: u16 = 46272;
pub const FRAME_LIMIT: usize = 262_144;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    PlayPause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    Mute,
    Status,
    Ring,
}

pub const CHUNK_SIZE: usize = 1024 * 1024;
pub const STREAM_LIMIT: u64 = 64 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub sha256: [u8; 32],
}
impl Manifest {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.id.len() == 32 && self.id.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid transfer id"
        );
        ensure!(self.size <= STREAM_LIMIT, "stream exceeds 64 GiB");
        validate_display_name(&self.name)
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Features {
    pub resume_v1: bool,
    pub browse: bool,
    pub phone_status: bool,
    pub media: bool,
    pub browse_write: bool,
    pub remote_control: bool,
    pub backfill_v1: bool,
    pub notifications: bool,
    pub contacts: bool,
    pub calls: bool,
    pub clipboard_image: bool,
    pub sync_v2: bool,
    pub sync_digest: bool,
    pub download_partial: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerConnectionState {
    Unpaired,
    Offline,
    Discovering,
    Connected,
    PermissionDenied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferLifecycle {
    Queued,
    Sending,
    AwaitingConfirmation,
    Paused,
    Delivered,
    Cancelled,
    Failed,
}

pub const CLIPBOARD_LIMIT: usize = 65_536;
pub const CLIPBOARD_IMAGE_LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Peer {
    pub name: String,
    pub certificate: Vec<u8>,
}

impl Peer {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.name.trim().is_empty()
                && self.name.len() <= 96
                && !self.name.chars().any(char::is_control),
            "invalid device name"
        );
        ensure!(
            !self.certificate.is_empty() && self.certificate.len() <= 2048,
            "invalid device certificate"
        );
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct RemoteRoot {
    pub id: String,
    pub name: String,
    pub writable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteEntry {
    pub id: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderListing {
    pub root_id: String,
    pub folder_id: Option<String>,
    pub entries: Vec<RemoteEntry>,
    pub free_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncMessage {
    pub msg_id: String,
    pub kind: String,
    pub direction: String,
    pub title: String,
    pub size_bytes: Option<u64>,
    pub arrived_epoch_s: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", deny_unknown_fields)]
pub enum ControlCommand {
    PointerMove {
        dx: i32,
        dy: i32,
    },
    PointerTap {
        button: u8,
    },
    Scroll {
        dx: i32,
        dy: i32,
    },
    Gesture {
        name: String,
    },
    KeyStroke {
        key: String,
        ctrl: bool,
        alt: bool,
        shift: bool,
    },
    TypeText {
        text: String,
    },
    SwitchWindow {
        forward: bool,
    },
    LaunchApp {
        app_id: String,
    },
    PowerAction {
        op: String,
    },
}

impl ControlCommand {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::PointerMove { dx, dy } | Self::Scroll { dx, dy } => {
                ensure!(
                    (-2000..=2000).contains(dx) && (-2000..=2000).contains(dy),
                    "delta out of bounds"
                );
            }
            Self::PointerTap { button } => ensure!(*button <= 2, "invalid mouse button"),
            Self::Gesture { name } => ensure!(
                matches!(
                    name.as_str(),
                    "back"
                        | "home"
                        | "recents"
                        | "next_slide"
                        | "prev_slide"
                        | "start_presentation"
                        | "end_presentation"
                        | "task_view"
                        | "zoom_in"
                        | "zoom_out"
                ),
                "unsupported gesture"
            ),
            Self::KeyStroke { key, .. } => {
                ensure!(
                    !key.is_empty() && key.len() <= 24 && !key.chars().any(char::is_control),
                    "invalid key token"
                );
            }
            Self::TypeText { text } => {
                ensure!(
                    !text.is_empty() && text.len() <= 256 && !text.contains('\0'),
                    "invalid input text"
                );
            }
            Self::SwitchWindow { .. } => {}
            Self::LaunchApp { app_id } => ensure!(
                matches!(
                    app_id.as_str(),
                    "browser" | "files" | "notepad" | "calculator" | "settings" | "camera"
                ),
                "app not in allowlist"
            ),
            Self::PowerAction { op } => ensure!(
                matches!(op.as_str(), "lock" | "sleep" | "shutdown" | "restart"),
                "unsupported power action"
            ),
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenFrame {
    pub ok: bool,
    pub width: u32,
    pub height: u32,
    pub jpeg_base64: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PhoneNotificationItem {
    pub id: String,
    pub app_name: String,
    pub package_name: String,
    pub title: String,
    pub masked_preview: String,
    pub is_sensitive: bool,
    pub timestamp_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PhoneTelemetry {
    pub battery_percent: i32,
    pub charging: bool,
    pub network_label: String,
    pub storage_free_bytes: u64,
    pub storage_total_bytes: u64,
    pub dnd_enabled: bool,
    pub can_toggle_dnd: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PhoneContactSummary {
    pub name: String,
    pub phone: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PhoneCallLogEntry {
    pub name: String,
    pub number: String,
    pub kind: String,
    pub duration_s: u64,
    pub timestamp_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PhoneSummaryPayload {
    pub telemetry: PhoneTelemetry,
    pub notifications: Vec<PhoneNotificationItem>,
    pub recent_calls: Vec<PhoneCallLogEntry>,
    pub contacts: Vec<PhoneContactSummary>,
    pub active_call_state: Option<String>,
    pub sms_supported: bool,
    pub restrictions: String,
}

pub fn is_sensitive_notification_text(text: &str) -> bool {
    if private_clip(text) {
        return true;
    }
    let lower = text.to_lowercase();
    [
        "2fa",
        "security",
        "pin",
        "bank",
        "balance",
        "private",
        "confidential",
        "ssn",
    ]
    .iter()
    .any(|m| lower.contains(m))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum Share {
    Capabilities,
    DeviceAction {
        action: Action,
    },
    StartControlSession,
    EndControlSession {
        session_id: String,
    },
    ControlInput {
        session_id: String,
        command: ControlCommand,
    },
    ScreenPreviewRequest {
        session_id: String,
    },
    Stream {
        manifest: Manifest,
    },
    Probe,
    Text {
        text: String,
    },
    SyncText {
        msg_id: String,
        text: String,
    },
    BackfillMessages {
        limit: u32,
    },
    File {
        name: String,
    },
    Clipboard {
        text: String,
    },
    ClipboardImage {
        name: String,
        sha256_hex: String,
    },
    DownloadHandoff {
        url: String,
        filename: Option<String>,
        bytes_done: u64,
        total_bytes: Option<u64>,
        resumable: bool,
    },
    DownloadPartial {
        url: String,
        filename: String,
        bytes_done: u64,
        total_bytes: u64,
        validator: String,
        sha256_hex: String,
    },
    FileDigest {
        root_id: String,
        file_id: String,
    },
    ListRoots,
    ListFolder {
        root_id: String,
        folder_id: Option<String>,
    },
    PullFile {
        root_id: String,
        file_id: String,
    },
    PullFileRange {
        root_id: String,
        file_id: String,
        offset: u64,
    },
    UploadFile {
        root_id: String,
        folder_id: Option<String>,
        name: String,
    },
    CreateFolder {
        root_id: String,
        folder_id: Option<String>,
        name: String,
    },
    RenameEntry {
        root_id: String,
        entry_id: String,
        new_name: String,
    },
    MoveEntry {
        root_id: String,
        entry_id: String,
        target_folder_id: Option<String>,
    },
    DeleteEntry {
        root_id: String,
        entry_id: String,
    },
    PhoneIntegrationSync,
    RequestSensitivePreview {
        item_id: String,
    },
    PhoneSetDnd {
        enabled: bool,
    },
    PhoneSendSms {
        address: String,
        body: String,
    },
}

fn validate_display_name(name: &str) -> Result<()> {
    ensure!(
        !name.trim().is_empty()
            && name.len() <= 255
            && name != "."
            && name != ".."
            && !name
                .chars()
                .any(|c| c.is_control() || matches!(c, '/' | '\\')),
        "invalid display filename"
    );
    Ok(())
}

fn validate_opaque_id(id: &str) -> Result<()> {
    ensure!(
        !id.is_empty() && id.len() <= 512 && !id.chars().any(char::is_control),
        "invalid remote identifier"
    );
    Ok(())
}

/// Sanitize an untrusted remote display filename for safe local creation inside a unique directory.
pub fn sanitize_local_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.');
    let mut name = if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "shared-file".to_string()
    } else {
        trimmed.to_string()
    };
    let stem = name.split('.').next().unwrap_or("");
    let reserved = matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if reserved {
        name.insert(0, '_');
    }
    if name.len() > 180 {
        let mut end = 180;
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        name.truncate(end);
        let trimmed_end = name.trim_end_matches(['.', ' ']).to_string();
        if trimmed_end.is_empty() {
            "shared-file".to_string()
        } else {
            trimmed_end
        }
    } else {
        name
    }
}

/// Exclude standalone codes and labelled secrets from clipboard sharing.
pub fn private_clip(text: &str) -> bool {
    let lower = text.to_lowercase();
    let markers = [
        "otp",
        "verification code",
        "one time",
        "one-time",
        "passcode",
        "password",
        "security code",
        "secret key",
        "auth code",
        "private key",
        "bearer ",
        "cvv",
        "pin:",
    ];
    let digits = text.chars().filter(|c| c.is_numeric()).count();
    markers.iter().any(|m| lower.contains(m))
        || ((4..=8).contains(&digits)
            && text
                .chars()
                .all(|c| c.is_numeric() || c.is_whitespace() || c == '-'))
        || text
            .split(|c: char| !c.is_numeric())
            .any(|s| (5..=8).contains(&s.chars().count()))
}

impl Share {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Stream { manifest } => manifest.validate()?,
            Self::DeviceAction { .. } | Self::Capabilities | Self::Probe | Self::ListRoots => {}
            Self::Text { text } => ensure!(
                !text.trim().is_empty() && text.len() <= 4096,
                "text must contain 1–4096 bytes"
            ),
            Self::SyncText { msg_id, text } => {
                validate_opaque_id(msg_id)?;
                ensure!(
                    !text.trim().is_empty() && text.len() <= 4096,
                    "text must contain 1–4096 bytes"
                );
            }
            Self::BackfillMessages { limit } => {
                ensure!((1..=200).contains(limit), "backfill limit must be 1–200");
            }
            Self::StartControlSession => {}
            Self::EndControlSession { session_id } | Self::ScreenPreviewRequest { session_id } => {
                validate_opaque_id(session_id)?;
            }
            Self::ControlInput {
                session_id,
                command,
            } => {
                validate_opaque_id(session_id)?;
                command.validate()?;
            }
            Self::Clipboard { text } => ensure!(
                !text.is_empty() && text.len() <= CLIPBOARD_LIMIT && !private_clip(text),
                "Clipboard is private, empty or exceeds 64 KiB"
            ),
            Self::ClipboardImage { name, sha256_hex } => {
                validate_display_name(name)?;
                ensure!(
                    sha256_hex.len() == 64
                        && sha256_hex
                            .bytes()
                            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                    "invalid clipboard image digest"
                );
            }
            Self::File { name } => validate_display_name(name)?,
            Self::DownloadHandoff {
                url,
                filename,
                bytes_done,
                total_bytes,
                ..
            } => {
                let lower = url.to_ascii_lowercase();
                ensure!(
                    (lower.starts_with("http://") || lower.starts_with("https://"))
                        && url.len() <= 2048
                        && !url.chars().any(|c| c.is_control() || c.is_whitespace()),
                    "invalid download URL"
                );
                if let Some(name) = filename {
                    validate_display_name(name)?;
                }
                if let Some(total) = total_bytes {
                    ensure!(bytes_done <= total, "downloaded bytes exceed total");
                }
            }
            Self::ListFolder { root_id, folder_id } => {
                validate_opaque_id(root_id)?;
                if let Some(id) = folder_id {
                    validate_opaque_id(id)?;
                }
            }
            Self::DownloadPartial {
                url,
                filename,
                bytes_done,
                total_bytes,
                validator,
                sha256_hex,
            } => {
                Self::DownloadHandoff {
                    url: url.clone(),
                    filename: Some(filename.clone()),
                    bytes_done: *bytes_done,
                    total_bytes: Some(*total_bytes),
                    resumable: true,
                }
                .validate()?;
                let host = url
                    .get(..8)
                    .filter(|prefix| prefix.eq_ignore_ascii_case("https://"))
                    .and_then(|_| url[8..].split(['/', '?', '#']).next())
                    .unwrap_or_default();
                ensure!(
                    !host.is_empty() && !host.contains('@') && !url.contains(['\\', '#']),
                    "invalid partial URL"
                );
                ensure!(
                    *bytes_done > 0 && bytes_done < total_bytes && *total_bytes <= STREAM_LIMIT,
                    "invalid partial size"
                );
                ensure!(strong_etag(validator), "strong ETag required");
                ensure!(
                    sha256_hex.len() == 64 && sha256_hex.bytes().all(|b| b.is_ascii_hexdigit()),
                    "invalid partial digest"
                );
            }
            Self::FileDigest { root_id, file_id }
            | Self::PullFile { root_id, file_id }
            | Self::PullFileRange {
                root_id, file_id, ..
            } => {
                validate_opaque_id(root_id)?;
                validate_opaque_id(file_id)?;
            }
            Self::UploadFile {
                root_id,
                folder_id,
                name,
            }
            | Self::CreateFolder {
                root_id,
                folder_id,
                name,
            } => {
                validate_opaque_id(root_id)?;
                if let Some(id) = folder_id {
                    validate_opaque_id(id)?;
                }
                validate_display_name(name)?;
            }
            Self::RenameEntry {
                root_id,
                entry_id,
                new_name,
            } => {
                validate_opaque_id(root_id)?;
                validate_opaque_id(entry_id)?;
                validate_display_name(new_name)?;
            }
            Self::MoveEntry {
                root_id,
                entry_id,
                target_folder_id,
            } => {
                validate_opaque_id(root_id)?;
                validate_opaque_id(entry_id)?;
                if let Some(id) = target_folder_id {
                    validate_opaque_id(id)?;
                }
            }
            Self::DeleteEntry { root_id, entry_id } => {
                validate_opaque_id(root_id)?;
                validate_opaque_id(entry_id)?;
            }
            Self::PhoneIntegrationSync | Self::PhoneSetDnd { .. } => {}
            Self::RequestSensitivePreview { item_id } => validate_opaque_id(item_id)?,
            Self::PhoneSendSms { address, body } => {
                ensure!(
                    !address.trim().is_empty() && address.len() <= 64,
                    "invalid recipient"
                );
                ensure!(
                    !body.trim().is_empty() && body.len() <= 1000 && !private_clip(body),
                    "SMS body empty, too long, or blocked sensitive code"
                );
            }
        }
        Ok(())
    }
}

// The invitation is a bearer credential. Avoid Debug and Display.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Invitation {
    pub version: u8,
    pub address: SocketAddrV4,
    pub certificate: Vec<u8>,
    pub secret: [u8; SECRET_LEN],
}

impl Invitation {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= INVITE_LIMIT, "oversized invitation");
        // A serde error can include input values. Keep credentials out of diagnostics.
        let invite: Self = serde_json::from_slice(bytes)
            .map_err(|_| anyhow::anyhow!("invalid invitation encoding"))?;
        ensure!(invite.version == 1, "unsupported invitation version");
        ensure!(
            !invite.address.ip().is_unspecified() && invite.address.port() != 0,
            "invitation requires a reachable address and port"
        );
        ensure!(!invite.certificate.is_empty(), "missing TLS certificate");
        Ok(invite)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invitation_is_bounded_and_versioned() {
        let mut invite = Invitation {
            version: 1,
            address: "127.0.0.1:42".parse().unwrap(),
            certificate: vec![1],
            secret: [2; SECRET_LEN],
        };
        assert!(Invitation::parse(&serde_json::to_vec(&invite).unwrap()).is_ok());
        invite.version = 2;
        assert!(Invitation::parse(&serde_json::to_vec(&invite).unwrap()).is_err());
        assert!(Invitation::parse(&vec![0; INVITE_LIMIT + 1]).is_err());
    }

    #[test]
    fn share_validation_and_filename_sanitization() {
        assert!(
            Share::Clipboard {
                text: "hello".into()
            }
            .validate()
            .is_ok()
        );
        assert!(Share::Clipboard { text: "".into() }.validate().is_err());
        assert!(Share::File { name: "..".into() }.validate().is_err());
        assert!(
            Share::File {
                name: "a/b.png".into()
            }
            .validate()
            .is_err()
        );
        assert!(
            Share::DownloadHandoff {
                url: "https://example.com/file.zip".into(),
                filename: Some("file.zip".into()),
                bytes_done: 100,
                total_bytes: Some(200),
                resumable: true,
            }
            .validate()
            .is_ok()
        );
        assert!(
            Share::DownloadHandoff {
                url: "ftp://example.com/file.zip".into(),
                filename: None,
                bytes_done: 0,
                total_bytes: None,
                resumable: false,
            }
            .validate()
            .is_err()
        );
        assert!(
            Share::DownloadHandoff {
                url: "https://example.com/file.zip".into(),
                filename: None,
                bytes_done: 300,
                total_bytes: Some(200),
                resumable: true,
            }
            .validate()
            .is_err()
        );
        assert_eq!(
            sanitize_local_filename("../../Screenshot_2026.png"),
            "Screenshot_2026.png"
        );
        assert_eq!(sanitize_local_filename("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_local_filename(".."), "shared-file");
    }
}

#[test]
fn manifest_limits_keep_v1_separate() {
    let mut m = Manifest {
        id: "0123456789abcdef".repeat(2),
        name: "x".into(),
        size: LIMIT,
        sha256: [0; 32],
    };
    for size in [LIMIT, LIMIT + 1, STREAM_LIMIT] {
        m.size = size;
        assert!(m.validate().is_ok());
    }
    assert!(check_size(LIMIT + 1).is_err());
    m.size += 1;
    assert!(m.validate().is_err());
    m.size = 1;
    m.id = "../bad".into();
    assert!(m.validate().is_err());
}

#[test]
fn synthetic_sensitive_clipboard_is_excluded() {
    for text in [
        "OTP 1234",
        "code 529810",
        "123-456",
        "Password: example",
        "८९१२३४",
        "one-time code",
    ] {
        assert!(Share::Clipboard { text: text.into() }.validate().is_err());
    }
    for text in ["review slides", "https://example.org/path"] {
        assert!(!private_clip(text));
    }
}

#[test]
fn features_backward_compat_and_state_models() {
    let legacy: Features = serde_json::from_str(r#"{"resume_v1":true,"browse":true}"#).unwrap();
    assert!(legacy.resume_v1);
    assert!(legacy.browse);
    assert!(!legacy.phone_status && !legacy.notifications && !legacy.contacts && !legacy.calls);
    assert!(!legacy.browse_write);
    assert!(!legacy.remote_control);
    assert!(!legacy.backfill_v1);

    let full = Features {
        resume_v1: true,
        browse: true,
        phone_status: true,
        media: true,
        browse_write: true,
        remote_control: true,
        backfill_v1: true,
        notifications: true,
        contacts: true,
        calls: true,
        clipboard_image: true,
        sync_v2: true,
        sync_digest: true,
        download_partial: true,
    };
    let round: Features = serde_json::from_str(&serde_json::to_string(&full).unwrap()).unwrap();
    assert_eq!(round, full);
    assert_eq!(
        serde_json::to_string(&PeerConnectionState::PermissionDenied).unwrap(),
        "\"permission_denied\""
    );
    assert_eq!(
        serde_json::to_string(&TransferLifecycle::AwaitingConfirmation).unwrap(),
        "\"awaiting_confirmation\""
    );
}

#[test]
fn control_commands_enforce_allowlists_and_bounds() {
    assert!(
        ControlCommand::PointerMove { dx: 120, dy: -45 }
            .validate()
            .is_ok()
    );
    assert!(
        ControlCommand::PointerMove { dx: 9000, dy: 0 }
            .validate()
            .is_err()
    );
    assert!(
        ControlCommand::LaunchApp {
            app_id: "notepad".into()
        }
        .validate()
        .is_ok()
    );
    assert!(
        ControlCommand::LaunchApp {
            app_id: "cmd.exe".into()
        }
        .validate()
        .is_err()
    );
    assert!(
        ControlCommand::PowerAction { op: "lock".into() }
            .validate()
            .is_ok()
    );
    assert!(
        ControlCommand::PowerAction {
            op: "format".into()
        }
        .validate()
        .is_err()
    );
    assert!(
        Share::ControlInput {
            session_id: "abc123".into(),
            command: ControlCommand::SwitchWindow { forward: true }
        }
        .validate()
        .is_ok()
    );
}

#[test]
fn phone_integration_masks_and_blocks_otp_sms() {
    assert!(is_sensitive_notification_text("Your bank balance is low"));
    assert!(is_sensitive_notification_text("OTP 492817"));
    assert!(!is_sensitive_notification_text("Lunch at 12:30?"));
    assert!(
        Share::RequestSensitivePreview {
            item_id: "item-1".into()
        }
        .validate()
        .is_ok()
    );
    assert!(
        Share::PhoneSendSms {
            address: "+15550199".into(),
            body: "OTP 492817".into()
        }
        .validate()
        .is_err()
    );
    assert!(
        Share::PhoneSendSms {
            address: "+15550199".into(),
            body: "Running 5 mins late".into()
        }
        .validate()
        .is_ok()
    );
}

#[test]
fn clipboard_image_and_private_clip_validation() {
    assert!(
        Share::ClipboardImage {
            name: "Clipboard-1.png".into(),
            sha256_hex: "0".repeat(64),
        }
        .validate()
        .is_ok()
    );
    assert!(
        Share::ClipboardImage {
            name: "../escape.png".into(),
            sha256_hex: "0".repeat(64),
        }
        .validate()
        .is_err()
    );
    assert!(
        Share::ClipboardImage {
            name: "Clipboard-1.png".into(),
            sha256_hex: "bad".into(),
        }
        .validate()
        .is_err()
    );
    assert!(
        Share::Clipboard {
            text: "Your verification code is 492817".into(),
        }
        .validate()
        .is_err()
    );
}

pub fn strong_etag(value: &str) -> bool {
    (3..=512).contains(&value.len())
        && value.starts_with('"')
        && value.ends_with('"')
        && value
            .bytes()
            .skip(1)
            .take(value.len() - 2)
            .all(|b| b.is_ascii_graphic() && b != b'"')
}

impl Features {
    pub fn phone_enabled(&self) -> bool {
        self.phone_status || self.notifications || self.calls || self.contacts
    }

    pub fn filter_summary(&self, data: &mut PhoneSummaryPayload) {
        let dnd = (data.telemetry.can_toggle_dnd, data.telemetry.dnd_enabled);
        if !self.phone_status {
            data.telemetry = PhoneTelemetry::default();
        }
        data.telemetry.can_toggle_dnd = self.notifications && dnd.0;
        data.telemetry.dnd_enabled = self.notifications && dnd.1;
        if !self.notifications {
            data.notifications.clear();
        }
        if !self.contacts {
            data.contacts.clear();
            for call in &mut data.recent_calls {
                call.name.clear();
            }
        }
        if !self.calls {
            data.recent_calls.clear();
            data.active_call_state = None;
        }
    }
}

#[test]
fn independent_phone_grants_filter_legacy_data() {
    for i in 0..16 {
        let f = Features {
            phone_status: i & 1 != 0,
            notifications: i & 2 != 0,
            contacts: i & 4 != 0,
            calls: i & 8 != 0,
            ..Default::default()
        };
        let mut data = PhoneSummaryPayload {
            telemetry: PhoneTelemetry {
                battery_percent: 77,
                can_toggle_dnd: true,
                ..Default::default()
            },
            contacts: vec![Default::default()],
            notifications: vec![Default::default()],
            recent_calls: vec![PhoneCallLogEntry {
                name: "Private".into(),
                ..Default::default()
            }],
            active_call_state: Some("Idle".into()),
            ..Default::default()
        };
        f.filter_summary(&mut data);
        assert_eq!(f.phone_enabled(), i != 0);
        assert_eq!(data.telemetry.battery_percent == 77, f.phone_status);
        assert_eq!(data.telemetry.can_toggle_dnd, f.notifications);
        assert_eq!(!data.notifications.is_empty(), f.notifications);
        assert_eq!(!data.contacts.is_empty(), f.contacts);
        assert_eq!(!data.recent_calls.is_empty(), f.calls);
        assert_eq!(data.active_call_state.is_some(), f.calls);
        if f.calls {
            assert_eq!(!data.recent_calls[0].name.is_empty(), f.contacts);
        }
    }
}

#[test]
fn partial_requires_strong_resource_identity() {
    for tag in ["", "W/\"abc\"", "yesterday", "\"x\r\nheader\"", "é"] {
        assert!(!strong_etag(tag));
    }
    let part = |url: &str, size| Share::DownloadPartial {
        url: url.into(),
        filename: "x".into(),
        bytes_done: size,
        total_bytes: 5,
        validator: "\"v1\"".into(),
        sha256_hex: "a".repeat(64),
    };
    assert!(part("https://host/x", 3).validate().is_ok());
    for url in ["http://host/x", "https://a@host/x", "https:///x"] {
        assert!(part(url, 3).validate().is_err());
    }
    for size in [0, 5, 6] {
        assert!(part("https://host/x", size).validate().is_err());
    }
}

#[cfg(test)]
mod protocol_contract_tests {
    use super::*;

    #[test]
    fn invitation_rejects_bad_fields_and_redacts_secret_in_errors() {
        let base = |version: u8, addr: &str, cert: Vec<u8>| Invitation {
            version,
            address: addr.parse().unwrap(),
            certificate: cert,
            secret: [0x5A; SECRET_LEN],
        };
        assert!(
            Invitation::parse(&serde_json::to_vec(&base(1, "0.0.0.0:46271", vec![1])).unwrap())
                .is_err()
        );
        assert!(
            Invitation::parse(&serde_json::to_vec(&base(1, "192.168.1.10:0", vec![1])).unwrap())
                .is_err()
        );
        assert!(
            Invitation::parse(&serde_json::to_vec(&base(1, "192.168.1.10:46271", vec![])).unwrap())
                .is_err()
        );

        let unknown = br#"{"version":1,"address":"192.168.1.10:46271","certificate":[1],"secret":[9,9],"extra":"nope"}"#;
        let err = Invitation::parse(unknown)
            .err()
            .expect("unknown field must fail")
            .to_string();
        assert_eq!(err, "invalid invitation encoding");
        assert!(!err.contains("9,9") && !err.contains("extra"));

        let bad_secret = br#"{"version":1,"address":"192.168.1.10:46271","certificate":[1],"secret":"super-secret-token"}"#;
        let err = Invitation::parse(bad_secret)
            .err()
            .expect("bad secret must fail")
            .to_string();
        assert!(!err.contains("super-secret-token"));
    }

    #[test]
    fn peer_validate_enforces_name_and_certificate_bounds() {
        let mk = |name: String, cert_len: usize| Peer {
            name,
            certificate: vec![1; cert_len],
        };
        assert!(mk("My PC".into(), 1).validate().is_ok());
        assert!(mk("a".repeat(96), 2048).validate().is_ok());
        assert!(mk("   ".into(), 1).validate().is_err());
        assert!(mk("a".repeat(97), 1).validate().is_err());
        assert!(mk("bad\nname".into(), 1).validate().is_err());
        assert!(mk("bad\0name".into(), 1).validate().is_err());
        assert!(mk("My PC".into(), 0).validate().is_err());
        assert!(mk("My PC".into(), 2049).validate().is_err());
    }

    #[test]
    fn sanitize_local_filename_covers_reserved_chars_and_utf8_bounds() {
        for reserved in [
            "CON",
            "PRN",
            "AUX",
            "NUL",
            "COM1",
            "COM9",
            "LPT1",
            "LPT9",
            "nul.tar.gz",
            "com3.txt",
        ] {
            let out = sanitize_local_filename(reserved);
            assert!(
                out.starts_with('_'),
                "expected prefix for {reserved}, got {out}"
            );
        }
        assert_eq!(
            sanitize_local_filename("a<b>c:d\"e|f?g*h\t.txt."),
            "a_b_c_d_e_f_g_h_.txt"
        );
        assert_eq!(sanitize_local_filename("   ...  "), "shared-file");
        assert_eq!(sanitize_local_filename(""), "shared-file");
        assert_eq!(sanitize_local_filename("."), "shared-file");
        assert_eq!(sanitize_local_filename("folder\\sub\\note.md"), "note.md");

        let multibyte = "é".repeat(120); // 240 bytes, 2 bytes per char
        let truncated = sanitize_local_filename(&multibyte);
        assert!(truncated.len() <= 180);
        assert!(truncated.chars().all(|c| c == 'é'));
        assert_eq!(truncated.len(), 180);

        let odd_boundary = format!("a{}", "é".repeat(100)); // byte 180 falls mid-char
        let truncated_odd = sanitize_local_filename(&odd_boundary);
        assert_eq!(truncated_odd.len(), 179);

        let trailing_dots = format!("{}.", "a".repeat(179));
        assert_eq!(sanitize_local_filename(&trailing_dots).len(), 179);
        assert!(!sanitize_local_filename(&format!("{} .txt", "a".repeat(179))).ends_with(' '));
    }

    #[test]
    fn manifest_validate_enforces_hex_and_display_name() {
        let valid_id = "0123456789abcdefABCDEF0123456789".to_string();
        let mk = |id: String, name: String| Manifest {
            id,
            name,
            size: 42,
            sha256: [0; 32],
        };
        assert!(mk(valid_id.clone(), "a".repeat(255)).validate().is_ok());
        assert!(mk("a".repeat(31), "ok.bin".into()).validate().is_err());
        assert!(mk("a".repeat(33), "ok.bin".into()).validate().is_err());
        assert!(mk("g".repeat(32), "ok.bin".into()).validate().is_err());
        assert!(mk(valid_id.clone(), "a".repeat(256)).validate().is_err());
        assert!(
            mk(valid_id.clone(), "sub/file.bin".into())
                .validate()
                .is_err()
        );
        assert!(mk(valid_id, "   ".into()).validate().is_err());
    }

    #[test]
    fn text_sync_text_and_backfill_bounds() {
        assert!(
            Share::Text {
                text: "a".repeat(4096)
            }
            .validate()
            .is_ok()
        );
        assert!(
            Share::Text {
                text: "a".repeat(4097)
            }
            .validate()
            .is_err()
        );
        assert!(
            Share::Text {
                text: " \n\t ".into()
            }
            .validate()
            .is_err()
        );

        assert!(
            Share::SyncText {
                msg_id: "m".repeat(512),
                text: "hello".into()
            }
            .validate()
            .is_ok()
        );
        assert!(
            Share::SyncText {
                msg_id: "m".repeat(513),
                text: "hello".into()
            }
            .validate()
            .is_err()
        );
        assert!(
            Share::SyncText {
                msg_id: "bad\nid".into(),
                text: "hello".into()
            }
            .validate()
            .is_err()
        );
        assert!(
            Share::SyncText {
                msg_id: "".into(),
                text: "hello".into()
            }
            .validate()
            .is_err()
        );
        assert!(
            Share::SyncText {
                msg_id: "id-1".into(),
                text: "a".repeat(4097)
            }
            .validate()
            .is_err()
        );

        assert!(Share::BackfillMessages { limit: 0 }.validate().is_err());
        assert!(Share::BackfillMessages { limit: 1 }.validate().is_ok());
        assert!(Share::BackfillMessages { limit: 200 }.validate().is_ok());
        assert!(Share::BackfillMessages { limit: 201 }.validate().is_err());
    }

    #[test]
    fn remote_fs_and_session_variants_validate_ids_and_names() {
        for ok in [
            Share::Capabilities,
            Share::Probe,
            Share::ListRoots,
            Share::StartControlSession,
            Share::PhoneIntegrationSync,
            Share::PhoneSetDnd { enabled: true },
            Share::DeviceAction {
                action: Action::PlayPause,
            },
            Share::EndControlSession {
                session_id: "s-1".into(),
            },
            Share::ScreenPreviewRequest {
                session_id: "s-1".into(),
            },
            Share::ListFolder {
                root_id: "r1".into(),
                folder_id: None,
            },
            Share::ListFolder {
                root_id: "r1".into(),
                folder_id: Some("f1".into()),
            },
            Share::FileDigest {
                root_id: "r1".into(),
                file_id: "f1".into(),
            },
            Share::PullFile {
                root_id: "r1".into(),
                file_id: "f1".into(),
            },
            Share::PullFileRange {
                root_id: "r1".into(),
                file_id: "f1".into(),
                offset: 1024,
            },
            Share::UploadFile {
                root_id: "r1".into(),
                folder_id: Some("f1".into()),
                name: "photo.jpg".into(),
            },
            Share::CreateFolder {
                root_id: "r1".into(),
                folder_id: None,
                name: "Exports".into(),
            },
            Share::RenameEntry {
                root_id: "r1".into(),
                entry_id: "e1".into(),
                new_name: "renamed.pdf".into(),
            },
            Share::MoveEntry {
                root_id: "r1".into(),
                entry_id: "e1".into(),
                target_folder_id: None,
            },
            Share::DeleteEntry {
                root_id: "r1".into(),
                entry_id: "e1".into(),
            },
        ] {
            assert!(ok.validate().is_ok(), "expected ok for {ok:?}");
        }

        let long_id = "x".repeat(513);
        for bad in [
            Share::EndControlSession {
                session_id: "".into(),
            },
            Share::ScreenPreviewRequest {
                session_id: "s\x07".into(),
            },
            Share::ListFolder {
                root_id: long_id.clone(),
                folder_id: None,
            },
            Share::ListFolder {
                root_id: "r1".into(),
                folder_id: Some("".into()),
            },
            Share::FileDigest {
                root_id: "".into(),
                file_id: "f1".into(),
            },
            Share::PullFile {
                root_id: "r1".into(),
                file_id: "f\n1".into(),
            },
            Share::PullFileRange {
                root_id: "r1".into(),
                file_id: long_id.clone(),
                offset: 0,
            },
            Share::UploadFile {
                root_id: "r1".into(),
                folder_id: None,
                name: "../escape.exe".into(),
            },
            Share::CreateFolder {
                root_id: "r1".into(),
                folder_id: Some("f\0".into()),
                name: "ok".into(),
            },
            Share::RenameEntry {
                root_id: "r1".into(),
                entry_id: "e1".into(),
                new_name: "a\\b".into(),
            },
            Share::MoveEntry {
                root_id: "r1".into(),
                entry_id: "e1".into(),
                target_folder_id: Some(long_id),
            },
            Share::DeleteEntry {
                root_id: "r1".into(),
                entry_id: "".into(),
            },
            Share::RequestSensitivePreview {
                item_id: "bad\rid".into(),
            },
        ] {
            assert!(bad.validate().is_err(), "expected err for {bad:?}");
        }
    }

    #[test]
    fn share_json_roundtrips_and_denies_unknown_fields() {
        let samples = vec![
            Share::Capabilities,
            Share::Stream {
                manifest: Manifest {
                    id: "ab".repeat(16),
                    name: "archive.tar".into(),
                    size: 1234,
                    sha256: [7; 32],
                },
            },
            Share::SyncText {
                msg_id: "msg-42".into(),
                text: "synced note".into(),
            },
            Share::DownloadPartial {
                url: "https://example.org/app.zip".into(),
                filename: "app.zip".into(),
                bytes_done: 512,
                total_bytes: 1024,
                validator: "\"etag-v1\"".into(),
                sha256_hex: "a".repeat(64),
            },
            Share::ControlInput {
                session_id: "sess-1".into(),
                command: ControlCommand::KeyStroke {
                    key: "Enter".into(),
                    ctrl: false,
                    alt: false,
                    shift: false,
                },
            },
            Share::PhoneSendSms {
                address: "+15550100".into(),
                body: "On my way".into(),
            },
        ];
        for item in samples {
            let encoded = serde_json::to_string(&item).unwrap();
            let decoded: Share = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded, item);
        }

        // Struct variants enforce deny_unknown_fields; internally tagged unit variants
        // such as Probe currently ignore extra fields in serde.
        assert!(
            serde_json::from_str::<Share>(r#"{"kind":"Text","text":"hi","unexpected":1}"#).is_err()
        );
        assert!(serde_json::from_str::<Share>(r#"{"kind":"Probe","unexpected":1}"#).is_ok());
        assert!(
            serde_json::from_str::<ControlCommand>(
                r#"{"cmd":"PointerTap","button":0,"extra":true}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<Manifest>(
                r#"{"id":"00000000000000000000000000000000","name":"a","size":1,"sha256":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0],"x":1}"#
            )
            .is_err()
        );
    }

    #[test]
    fn control_command_full_allowlist_and_bounds() {
        for ok in [
            ControlCommand::PointerMove {
                dx: -2000,
                dy: 2000,
            },
            ControlCommand::Scroll {
                dx: 2000,
                dy: -2000,
            },
            ControlCommand::PointerTap { button: 0 },
            ControlCommand::PointerTap { button: 2 },
            ControlCommand::KeyStroke {
                key: "k".repeat(24),
                ctrl: true,
                alt: false,
                shift: true,
            },
            ControlCommand::TypeText {
                text: "t".repeat(256),
            },
        ] {
            assert!(ok.validate().is_ok());
        }
        for gesture in [
            "back",
            "home",
            "recents",
            "next_slide",
            "prev_slide",
            "start_presentation",
            "end_presentation",
            "task_view",
            "zoom_in",
            "zoom_out",
        ] {
            assert!(
                ControlCommand::Gesture {
                    name: gesture.into()
                }
                .validate()
                .is_ok()
            );
        }
        for app_id in [
            "browser",
            "files",
            "notepad",
            "calculator",
            "settings",
            "camera",
        ] {
            assert!(
                ControlCommand::LaunchApp {
                    app_id: app_id.into()
                }
                .validate()
                .is_ok()
            );
        }
        for op in ["lock", "sleep", "shutdown", "restart"] {
            assert!(
                ControlCommand::PowerAction { op: op.into() }
                    .validate()
                    .is_ok()
            );
        }
        for bad in [
            ControlCommand::PointerMove { dx: -2001, dy: 0 },
            ControlCommand::Scroll { dx: 0, dy: 2001 },
            ControlCommand::PointerTap { button: 3 },
            ControlCommand::Gesture {
                name: "swipe_secret".into(),
            },
            ControlCommand::KeyStroke {
                key: "".into(),
                ctrl: false,
                alt: false,
                shift: false,
            },
            ControlCommand::KeyStroke {
                key: "k".repeat(25),
                ctrl: false,
                alt: false,
                shift: false,
            },
            ControlCommand::KeyStroke {
                key: "a\n".into(),
                ctrl: false,
                alt: false,
                shift: false,
            },
            ControlCommand::TypeText { text: "".into() },
            ControlCommand::TypeText {
                text: "t".repeat(257),
            },
            ControlCommand::TypeText {
                text: "hi\0there".into(),
            },
        ] {
            assert!(bad.validate().is_err());
        }
    }

    #[test]
    fn clipboard_sms_download_and_etag_boundaries() {
        assert!(
            Share::Clipboard {
                text: "a".repeat(CLIPBOARD_LIMIT)
            }
            .validate()
            .is_ok()
        );
        assert!(
            Share::Clipboard {
                text: "a".repeat(CLIPBOARD_LIMIT + 1)
            }
            .validate()
            .is_err()
        );
        for sensitive in [
            "Bearer token-value",
            "secret key backup",
            "private key material",
            "cvv is xyz",
            "PIN: abcd",
            "auth code ready",
            "security code sent",
            "passcode reset",
            "one time link",
        ] {
            assert!(
                private_clip(sensitive),
                "expected private_clip for {sensitive}"
            );
            assert!(is_sensitive_notification_text(sensitive));
        }
        for marker in [
            "2FA prompt",
            "security alert",
            "enter pin",
            "bank transfer",
            "current balance",
            "private note",
            "confidential doc",
            "SSN requested",
        ] {
            assert!(is_sensitive_notification_text(marker));
        }
        assert!(
            Share::ClipboardImage {
                name: "clip.png".into(),
                sha256_hex: "A".repeat(64),
            }
            .validate()
            .is_err()
        );

        assert!(
            Share::DownloadHandoff {
                url: "HTTP://example.com/a".into(),
                filename: None,
                bytes_done: 10,
                total_bytes: Some(10),
                resumable: false,
            }
            .validate()
            .is_ok()
        );
        assert!(
            Share::DownloadHandoff {
                url: format!("https://example.com/{}", "a".repeat(2040)),
                filename: None,
                bytes_done: 0,
                total_bytes: None,
                resumable: false,
            }
            .validate()
            .is_err()
        );
        assert!(
            Share::DownloadHandoff {
                url: "https://example.com/has space".into(),
                filename: None,
                bytes_done: 0,
                total_bytes: None,
                resumable: false,
            }
            .validate()
            .is_err()
        );
        assert!(
            Share::DownloadHandoff {
                url: "https://example.com/ok".into(),
                filename: Some("../bad".into()),
                bytes_done: 0,
                total_bytes: None,
                resumable: false,
            }
            .validate()
            .is_err()
        );

        let partial = |url: &str, validator: &str, total: u64, sha: &str| Share::DownloadPartial {
            url: url.into(),
            filename: "pkg.bin".into(),
            bytes_done: 1,
            total_bytes: total,
            validator: validator.into(),
            sha256_hex: sha.into(),
        };
        assert!(
            partial("https://host/a\\b", "\"v1\"", 2, &"a".repeat(64))
                .validate()
                .is_err()
        );
        assert!(
            partial("https://host/a#frag", "\"v1\"", 2, &"a".repeat(64))
                .validate()
                .is_err()
        );
        assert!(
            partial(
                "https://host/a",
                "\"v1\"",
                STREAM_LIMIT + 1,
                &"a".repeat(64)
            )
            .validate()
            .is_err()
        );
        assert!(
            partial("https://host/a", "\"v1\"", 2, &"z".repeat(64))
                .validate()
                .is_err()
        );

        assert!(!strong_etag("\"\""));
        assert!(strong_etag("\"a\""));
        assert!(strong_etag(&format!("\"{}\"", "a".repeat(510))));
        assert!(!strong_etag(&format!("\"{}\"", "a".repeat(511))));
        assert!(!strong_etag("\"a\"b\""));
        assert!(!strong_etag("\"a b\""));

        assert!(
            Share::PhoneSendSms {
                address: "a".repeat(65),
                body: "hello".into(),
            }
            .validate()
            .is_err()
        );
        assert!(
            Share::PhoneSendSms {
                address: "   ".into(),
                body: "hello".into(),
            }
            .validate()
            .is_err()
        );
        assert!(
            Share::PhoneSendSms {
                address: "+15550100".into(),
                body: "b".repeat(1001),
            }
            .validate()
            .is_err()
        );
        assert!(
            Share::PhoneSendSms {
                address: "+15550100".into(),
                body: " ".into(),
            }
            .validate()
            .is_err()
        );
    }
}
