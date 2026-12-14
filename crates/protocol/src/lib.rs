use std::net::SocketAddrV4;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

mod frame;
pub use frame::{LIMIT, check_size};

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
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub enum Action {PlayPause,Next,Previous,VolumeUp,VolumeDown,Mute,Status,Ring}

pub const CHUNK_SIZE:usize=1024*1024;
pub const STREAM_LIMIT:u64=64*1024*1024*1024;

#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {pub id:String,pub name:String,pub size:u64,pub sha256:[u8;32]}
impl Manifest{
    pub fn validate(&self)->Result<()>{
        ensure!(self.id.len()==32 && self.id.bytes().all(|b|b.is_ascii_hexdigit()),"invalid transfer id");
        ensure!(self.size<=STREAM_LIMIT,"stream exceeds 64 GiB");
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
    pub clipboard_image: bool,
    pub sync_v2: bool,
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
#[serde(deny_unknown_fields)]
pub struct RemoteRoot {
    pub id: String,
    pub name: String,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FolderListing {
    pub root_id: String,
    pub folder_id: Option<String>,
    pub entries: Vec<RemoteEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum Share {
    Capabilities,
    DeviceAction{action:Action},
    Stream{manifest:Manifest},
    Probe,
    Text {
        text: String,
    },
    File {
        name: String,
    },
    Clipboard {
        text: String,
    },
    DownloadHandoff {
        url: String,
        filename: Option<String>,
        bytes_done: u64,
        total_bytes: Option<u64>,
        resumable: bool,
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
pub fn private_clip(text:&str)->bool{
    let lower=text.to_lowercase();
    let markers=["otp","verification code","one time","one-time","passcode","password","security code","secret key","auth code","private key","bearer ","cvv","pin:"];
    let digits=text.chars().filter(|c|c.is_numeric()).count();
    markers.iter().any(|m|lower.contains(m)) ||
        ((4..=8).contains(&digits) && text.chars().all(|c|c.is_numeric()||c.is_whitespace()||c=='-')) ||
        text.split(|c:char|!c.is_numeric()).any(|s|(5..=8).contains(&s.chars().count()))
}

impl Share {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Stream{manifest}=>manifest.validate()?,
            Self::DeviceAction{..} | Self::Capabilities | Self::Probe | Self::ListRoots => {}
            Self::Text { text } => ensure!(
                !text.trim().is_empty() && text.len() <= 4096,
                "text must contain 1–4096 bytes"
            ),
            Self::Clipboard { text } => ensure!(
                !text.is_empty() && text.len() <= CLIPBOARD_LIMIT && !private_clip(text),
                "Clipboard is private, empty or exceeds 64 KiB"
            ),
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
            Self::PullFile { root_id, file_id } => {
                validate_opaque_id(root_id)?;
                validate_opaque_id(file_id)?;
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
fn manifest_limits_keep_v1_separate(){
    let mut m=Manifest{id:"0123456789abcdef".repeat(2),name:"x".into(),size:LIMIT,sha256:[0;32]};
    for size in [LIMIT, LIMIT+1, STREAM_LIMIT] {m.size=size;assert!(m.validate().is_ok());}
    assert!(check_size(LIMIT+1).is_err());
    m.size+=1;assert!(m.validate().is_err());
    m.size=1;m.id="../bad".into();assert!(m.validate().is_err());
}

#[test]
fn synthetic_sensitive_clipboard_is_excluded(){
    for text in ["OTP 1234","code 529810","123-456","Password: example","८९१२३४","one-time code"]{
        assert!(Share::Clipboard{text:text.into()}.validate().is_err());
    }
    for text in ["review slides","https://example.org/path"]{assert!(!private_clip(text));}
}

#[test]
fn features_backward_compat_and_state_models() {
    let legacy: Features = serde_json::from_str(r#"{"resume_v1":true,"browse":true}"#).unwrap();
    assert!(legacy.resume_v1);
    assert!(legacy.browse);
    assert!(!legacy.phone_status);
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
        clipboard_image: true,
        sync_v2: true,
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
