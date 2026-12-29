use std::net::SocketAddrV4;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

mod frame;
pub use frame::{LIMIT, check_size};

// Intentional legacy wire/mDNS identifiers preserved for protocol backward compatibility.
pub const ALPN: &[u8] = b"nexrelay/file/1";
pub const SERVER_NAME: &str = "receiver.nexrelay.invalid";
pub const SECRET_LEN: usize = 32;
pub const INVITE_LIMIT: usize = 8192;
pub const RECEIVED: &[u8] = b"stored";
pub const SHARE_ALPN: &[u8] = b"nexrelay/share/1";
pub const PAIR_ALPN: &[u8] = b"nexrelay/pair/1";
pub const SHARE_SERVICE: &str = "_nexrelay._udp.local.";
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
