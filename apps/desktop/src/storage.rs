use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail};
use meldhop_protocol::{Peer, sanitize_local_filename};
use meldhop_transfer::trusted::peer_id;

pub fn profile_dir(base: &Path, peer: &Peer) -> Result<PathBuf> {
    let id = peer_id(peer);
    let db = open_db(base)?;
    let root = if get_setting(&db, "legacy_peer")?.as_deref() == Some(&id) {
        base.to_owned()
    } else {
        base.join("devices").join(id)
    };
    fs::create_dir_all(root.join("files"))?;
    Ok(root)
}
pub fn enroll(peer: &Peer) -> Result<()> {
    peer.validate()?;
    let db = open_db(&app_root()?)?;
    let id = peer_id(peer);
    save_credential(&format!("trusted-{id}"), peer)?;
    db.execute("INSERT OR IGNORE INTO trusted(id) VALUES(?1)", [&id])?;
    save_credential("phone", peer)
}
pub fn profiles() -> Result<Vec<Peer>> {
    let db = open_db(&app_root()?)?;
    let mut q = db.prepare("SELECT id FROM trusted ORDER BY rowid")?;
    let mut peers = Vec::new();
    for id in q.query_map([], |r| r.get::<_, String>(0))? {
        let id = id?;
        if let Some(p) = read_credential::<Peer>(&format!("trusted-{id}"))?
            && peer_id(&p) == id
        {
            peers.push(p);
        }
    }
    Ok(peers)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerPermissions {
    pub allow_browse: bool,
    pub allow_browse_write: bool,
    pub allow_media_controls: bool,
    pub allow_remote_control: bool,
    pub allow_phone_status: bool,
    pub allow_phone_contacts: bool,
    pub allow_phone_calls: bool,
    pub allow_phone_notifications: bool,
}

impl Default for PeerPermissions {
    fn default() -> Self {
        Self {
            allow_browse: true,
            allow_browse_write: false,
            allow_media_controls: true,
            allow_remote_control: false,
            allow_phone_status: false,
            allow_phone_contacts: false,
            allow_phone_calls: false,
            allow_phone_notifications: false,
        }
    }
}

pub fn read_peer_permissions(db: &Connection) -> Result<PeerPermissions> {
    let flag = |key: &str, default: bool| -> Result<bool> {
        Ok(match get_setting(db, key)?.as_deref() {
            Some("true") => true,
            Some("false") => false,
            _ => default,
        })
    };
    let defaults = PeerPermissions::default();
    Ok(PeerPermissions {
        allow_browse: flag("perm_browse", defaults.allow_browse)?,
        allow_browse_write: flag("perm_browse_write", defaults.allow_browse_write)?,
        allow_media_controls: flag("perm_media_controls", defaults.allow_media_controls)?,
        allow_remote_control: flag("perm_remote_control", defaults.allow_remote_control)?,
        allow_phone_status: flag("perm_phone_status", false)?,
        allow_phone_contacts: flag("perm_phone_contacts", false)?,
        allow_phone_calls: flag("perm_phone_calls", false)?,
        allow_phone_notifications: flag(
            "perm_phone_notifications",
            defaults.allow_phone_notifications,
        )?,
    })
}

pub fn write_peer_permissions(db: &Connection, perms: &PeerPermissions) -> Result<()> {
    let put = |k: &str, v: bool| set_setting(db, k, if v { "true" } else { "false" });
    put("perm_browse", perms.allow_browse)?;
    put("perm_browse_write", perms.allow_browse_write)?;
    put("perm_media_controls", perms.allow_media_controls)?;
    put("perm_remote_control", perms.allow_remote_control)?;
    put("perm_phone_status", perms.allow_phone_status)?;
    put("perm_phone_calls", perms.allow_phone_calls)?;
    put("perm_phone_contacts", perms.allow_phone_contacts)?;
    put("perm_phone_notifications", perms.allow_phone_notifications)?;
    Ok(())
}

pub fn reset_peer_scope_on_forget(db: &Connection) -> Result<()> {
    db.execute_batch(
        "DELETE FROM settings WHERE key IN (
            'auto_sync','shared_clipboard','manual_peer_ip','phone_status','remote_control',
            'perm_browse','perm_browse_write','perm_media_controls','perm_remote_control','perm_phone_status','perm_phone_calls','perm_phone_contacts','perm_phone_notifications'
        );
        DELETE FROM shared_roots;
        DELETE FROM root_nodes;
        UPDATE sync_pairs SET paused=1;",
    )?;
    Ok(())
}

pub fn migrate_legacy_catalog_entry(catalog: &Connection, peer: &Peer) -> Result<String> {
    let id = peer_id(peer);
    if get_setting(catalog, "legacy_peer")?.is_none() {
        set_setting(catalog, "legacy_peer", &id)?;
    }
    catalog.execute("INSERT OR IGNORE INTO trusted(id) VALUES(?1)", [&id])?;
    Ok(id)
}

pub fn rename_peer(peer: &Peer, new_name: &str) -> Result<Peer> {
    let trimmed = new_name.trim();
    anyhow::ensure!(
        !trimmed.is_empty()
            && trimmed.chars().count() <= 64
            && !trimmed.chars().any(|c| c.is_control()),
        "Device name must be 1–64 printable characters."
    );
    let mut updated = peer.clone();
    updated.name = trimmed.to_string();
    let id = peer_id(peer);
    save_credential(&format!("trusted-{id}"), &updated)?;
    let active_is_this =
        read_credential::<Peer>("phone")?.is_some_and(|p| p.certificate == peer.certificate);
    if active_is_this {
        save_credential("phone", &updated)?;
    }
    Ok(updated)
}

pub fn forget(peer: &Peer) -> Result<()> {
    let id = peer_id(peer);
    let root = app_root()?;
    let db = open_db(&root)?;
    let profile = open_db(&profile_dir(&root, peer)?)?;
    reset_peer_scope_on_forget(&profile)?;
    db.execute("DELETE FROM trusted WHERE id=?1", [&id])?;
    delete_credential(&format!("trusted-{id}"))?;
    delete_credential(&format!("hint-{id}"))?;
    let active_is_this =
        read_credential::<Peer>("phone")?.is_some_and(|p| p.certificate == peer.certificate);
    if active_is_this {
        if let Some(next_peer) = profiles()?.into_iter().next() {
            save_credential("phone", &next_peer)?;
        } else {
            delete_credential("phone")?;
            delete_credential("peer_hint_ip")?;
        }
    }
    Ok(())
}
pub fn remember_ip(peer: &Peer, ip: std::net::Ipv4Addr) {
    let _ = save_credential(&format!("hint-{}", peer_id(peer)), &ip.to_string());
}

use rusqlite::{Connection, OptionalExtension, params};

pub const CREDENTIAL_SERVICE: &str = "MeldHop";
pub const LEGACY_CREDENTIAL_SERVICE: &str = "NexRelay";

pub fn credential(name: &str) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new(CREDENTIAL_SERVICE, name)?)
}

fn legacy_credential(name: &str) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new(LEGACY_CREDENTIAL_SERVICE, name)?)
}

pub fn read_credential<T: serde::de::DeserializeOwned>(name: &str) -> Result<Option<T>> {
    match credential(name)?.get_secret() {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(keyring::Error::NoEntry) => match legacy_credential(name)?.get_secret() {
            Ok(bytes) => {
                let parsed: T = serde_json::from_slice(&bytes)?;
                let _ = credential(name).and_then(|entry| Ok(entry.set_secret(&bytes)?));
                Ok(Some(parsed))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(error.into()),
        },
        Err(error) => Err(error.into()),
    }
}

pub fn save_credential(name: &str, value: &impl serde::Serialize) -> Result<()> {
    credential(name)?.set_secret(&serde_json::to_vec(value)?)?;
    Ok(())
}

pub fn delete_credential(name: &str) -> Result<()> {
    match credential(name)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(error) => return Err(error.into()),
    }
    match legacy_credential(name)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemCategory {
    Screenshot,
    Photo,
    Video,
    Document,
    Link,
    Note,
    Clipboard,
    File,
}

impl ItemCategory {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Screenshot => "Screenshot",
            Self::Photo => "Photo",
            Self::Video => "Video",
            Self::Document => "Document",
            Self::Link => "Link",
            Self::Note => "Note",
            Self::Clipboard => "Clipboard",
            Self::File => "File",
        }
    }
}

#[derive(Clone, Debug)]
pub struct InboxItem {
    pub id: i64,
    pub title: String,
    pub sender: String,
    pub arrived: String,
    pub file: Option<PathBuf>,
    pub kind: String,
    pub direction: String,
    pub size_bytes: Option<i64>,
    pub receipt: String,
    pub receipt_detail: Option<String>,
    pub pinned: bool,
    pub saved: bool,
}

impl InboxItem {
    pub fn category(&self) -> ItemCategory {
        if self.kind == "clipboard" {
            return ItemCategory::Clipboard;
        }
        if self.file.is_some() || self.kind == "file" {
            let lower = self.title.to_ascii_lowercase();
            let ext = Path::new(&lower)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let is_image = matches!(
                ext,
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "heic" | "bmp"
            );
            let is_video = matches!(ext, "mp4" | "mkv" | "mov" | "webm" | "avi" | "m4v");
            let is_doc = matches!(
                ext,
                "pdf" | "doc" | "docx" | "txt" | "md" | "rtf" | "csv" | "xlsx" | "pptx" | "odt"
            );
            if is_image && lower.contains("screenshot") {
                ItemCategory::Screenshot
            } else if is_image {
                ItemCategory::Photo
            } else if is_video {
                ItemCategory::Video
            } else if is_doc {
                ItemCategory::Document
            } else {
                ItemCategory::File
            }
        } else if self.kind == "download" || self.link_url().is_some() {
            ItemCategory::Link
        } else {
            ItemCategory::Note
        }
    }

    pub fn link_url(&self) -> Option<&str> {
        let trimmed = self.title.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            return Some(trimmed);
        }
        if self.kind == "download" && trimmed.ends_with(')') {
            for prefix in [" (https://", " (http://"] {
                if let Some(pos) = lower.rfind(prefix) {
                    let start = pos + 2;
                    let end = trimmed.len() - 1;
                    if start < end {
                        return Some(&trimmed[start..end]);
                    }
                }
            }
        }
        None
    }

    pub fn is_sending(&self) -> bool {
        matches!(self.receipt.as_str(), "sending" | "awaiting_confirmation")
    }

    pub fn is_awaiting_confirmation(&self) -> bool {
        self.receipt == "awaiting_confirmation"
    }

    pub fn is_failed(&self) -> bool {
        self.receipt == "failed"
    }

    pub fn delivery_status_label(&self) -> &'static str {
        match self.receipt.as_str() {
            "queued" => "Queued · waiting for device",
            "sending" => "Sending",
            "awaiting_confirmation" => "Waiting for receiver confirmation",
            "failed" => {
                if self
                    .receipt_detail
                    .as_deref()
                    .is_some_and(|d| d.to_ascii_lowercase().contains("cancel"))
                {
                    "Cancelled"
                } else {
                    "Connection lost"
                }
            }
            "delivered" | "confirmed" => "Delivered",
            _ => "Unknown status",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ClipboardEntry {
    pub id: i64,
    pub pinned: bool,
    pub direction: String,
    pub text: String,
    pub peer_name: String,
    pub created_at: String,
    pub file_path: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SyncPair {
    pub id: i64,
    pub pc_folder: String,
    pub phone_folder_name: String,
    pub phone_root_id: String,
    pub direction: String,
    pub paused: bool,
    pub conflict_policy: String,
    pub exclusions: String,
    pub max_mb: i64,
    pub network_pref: String,
    pub safe_delete: bool,
}

#[derive(Clone, Debug)]
pub struct DownloadHandoffEntry {
    pub id: i64,
    pub direction: String,
    pub url: String,
    pub filename: Option<String>,
    pub bytes_done: i64,
    pub total_bytes: Option<i64>,
    pub resumable: bool,
    pub status: String,
    pub created_at: String,
}

/// Resolves the storage root for `inbox.sqlite3`, settings, and received files.
/// Uses `<exe_dir>/data` when `<exe_dir>/portable.txt` exists; otherwise `<local_app_data>/MeldHop`.
pub fn resolve_app_root(exe_dir: Option<&Path>, local_app_data: Option<&Path>) -> Result<PathBuf> {
    if let Some(dir) = exe_dir.filter(|dir| dir.join("portable.txt").is_file()) {
        return Ok(dir.join("data"));
    }
    let local = local_app_data.context("missing LOCALAPPDATA")?;
    Ok(local.join("MeldHop"))
}

fn copy_dir_missing_filtered(src: &Path, dst: &Path, skip_db_root: bool) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if skip_db_root
            && (name_str == "inbox.sqlite3"
                || name_str == "inbox.sqlite3-wal"
                || name_str == "inbox.sqlite3-shm")
        {
            continue;
        }
        let target = dst.join(&name);
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            copy_dir_missing_filtered(&entry.path(), &target, false)?;
        } else if file_type.is_file() && !target.exists() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Idempotently copies existing NexRelay user database, trusted device storage,
/// and received files into `<local_app_data>/MeldHop` when `MeldHop/inbox.sqlite3`
/// does not exist yet. Database files are copied last so interrupted runs resume cleanly.
pub fn migrate_legacy_root(legacy_dir: &Path, new_dir: &Path) -> Result<bool> {
    if !legacy_dir.join("inbox.sqlite3").is_file() || new_dir.join("inbox.sqlite3").exists() {
        return Ok(false);
    }
    copy_dir_missing_filtered(legacy_dir, new_dir, true)?;
    for suffix in ["inbox.sqlite3-wal", "inbox.sqlite3-shm", "inbox.sqlite3"] {
        let src = legacy_dir.join(suffix);
        let dst = new_dir.join(suffix);
        if src.is_file() && !dst.exists() {
            fs::copy(&src, &dst)?;
        }
    }
    Ok(true)
}

pub fn app_root() -> Result<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let portable = exe_dir
        .as_deref()
        .is_some_and(|dir| dir.join("portable.txt").is_file());
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let root = resolve_app_root(exe_dir.as_deref(), local_app_data.as_deref())?;
    if !portable && let Some(local) = local_app_data.as_deref() {
        let _ = migrate_legacy_root(&local.join("NexRelay"), &root);
    }
    fs::create_dir_all(root.join("files"))?;
    Ok(root)
}

pub fn open_db(root: &Path) -> Result<Connection> {
    initialize_db(Connection::open(root.join("inbox.sqlite3"))?)
}

pub(crate) fn initialize_db(db: Connection) -> Result<Connection> {
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS clip_pins(clip INTEGER PRIMARY KEY);
        CREATE TABLE IF NOT EXISTS sync_pending(
            pair INTEGER NOT NULL, rel TEXT NOT NULL, pc TEXT NOT NULL, phone TEXT NOT NULL,
            sibling TEXT NOT NULL, upload INTEGER NOT NULL, PRIMARY KEY(pair,rel));
        CREATE TABLE IF NOT EXISTS sync_content(
            pair INTEGER NOT NULL, rel TEXT NOT NULL, pc TEXT NOT NULL, phone TEXT NOT NULL,
            PRIMARY KEY(pair,rel));
        CREATE TABLE IF NOT EXISTS backup(pair INTEGER, token TEXT, modified INTEGER,size INTEGER,local TEXT,PRIMARY KEY(pair,token));
        CREATE TABLE IF NOT EXISTS flags(item INTEGER PRIMARY KEY, pinned INTEGER DEFAULT 0, saved INTEGER DEFAULT 0, hidden INTEGER DEFAULT 0);
        CREATE TABLE IF NOT EXISTS trusted(id TEXT PRIMARY KEY);
        CREATE TABLE IF NOT EXISTS root_nodes(id TEXT PRIMARY KEY,root TEXT,path TEXT,UNIQUE(root,path));
        CREATE TABLE IF NOT EXISTS shared_roots(id TEXT PRIMARY KEY,path TEXT UNIQUE NOT NULL);
        CREATE TABLE IF NOT EXISTS inbox (
            id INTEGER PRIMARY KEY,
            title TEXT NOT NULL,
            sender TEXT NOT NULL,
            arrived TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            file TEXT,
            kind TEXT NOT NULL DEFAULT 'file',
            direction TEXT NOT NULL DEFAULT 'received',
            size_bytes INTEGER,
            receipt TEXT NOT NULL DEFAULT 'confirmed'
        );
        CREATE TABLE IF NOT EXISTS clipboard_history (
            id INTEGER PRIMARY KEY,
            direction TEXT NOT NULL,
            text TEXT NOT NULL,
            peer_name TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TABLE IF NOT EXISTS sync_pairs (
            id INTEGER PRIMARY KEY,
            pc_folder TEXT NOT NULL,
            phone_root_id TEXT NOT NULL,
            phone_folder_name TEXT NOT NULL,
            direction TEXT NOT NULL,
            paused INTEGER NOT NULL DEFAULT 0,
            conflict_policy TEXT NOT NULL DEFAULT 'Keep newer',
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TABLE IF NOT EXISTS download_handoffs (
            id INTEGER PRIMARY KEY,
            direction TEXT NOT NULL,
            url TEXT NOT NULL,
            filename TEXT,
            bytes_done INTEGER NOT NULL DEFAULT 0,
            total_bytes INTEGER,
            resumable INTEGER NOT NULL DEFAULT 0,
            status TEXT NOT NULL DEFAULT 'handed_off',
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );",
    )?;

    // Non-destructive column migration for pre-existing M3 inbox tables.
    let existing_cols = existing_columns(&db, "inbox")?;
    for (col, decl) in [
        ("kind", "TEXT NOT NULL DEFAULT 'file'"),
        ("direction", "TEXT NOT NULL DEFAULT 'received'"),
        ("size_bytes", "INTEGER"),
        ("receipt", "TEXT NOT NULL DEFAULT 'confirmed'"),
        ("receipt_detail", "TEXT"),
        ("msg_id", "TEXT"),
    ] {
        if !existing_cols.iter().any(|c| c == col) {
            db.execute(&format!("ALTER TABLE inbox ADD COLUMN {col} {decl}"), [])?;
        }
    }
    let root_cols = existing_columns(&db, "shared_roots")?;
    if !root_cols.iter().any(|c| c == "writable") {
        db.execute(
            "ALTER TABLE shared_roots ADD COLUMN writable INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    let clip_cols = existing_columns(&db, "clipboard_history")?;
    if !clip_cols.iter().any(|c| c == "file_path") {
        db.execute(
            "ALTER TABLE clipboard_history ADD COLUMN file_path TEXT",
            [],
        )?;
    }
    let sync_cols = existing_columns(&db, "sync_pairs")?;
    for (col, decl) in [
        (
            "exclusions",
            "TEXT NOT NULL DEFAULT '*.tmp,*.part,Thumbs.db,.DS_Store'",
        ),
        ("max_mb", "INTEGER NOT NULL DEFAULT 0"),
        ("network_pref", "TEXT NOT NULL DEFAULT 'any'"),
        ("safe_delete", "INTEGER NOT NULL DEFAULT 0"),
    ] {
        if !sync_cols.iter().any(|c| c == col) {
            db.execute(
                &format!("ALTER TABLE sync_pairs ADD COLUMN {col} {decl}"),
                [],
            )?;
        }
    }
    db.execute(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_inbox_msg_id ON inbox(msg_id) WHERE msg_id IS NOT NULL",
        [],
    )?;
    Ok(db)
}

fn existing_columns(db: &Connection, table: &str) -> Result<Vec<String>> {
    let mut stmt = db.prepare(&format!("PRAGMA table_info({table})"))?;
    let cols = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(cols)
}

pub fn get_setting(db: &Connection, key: &str) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()?)
}

pub fn set_setting(db: &Connection, key: &str, value: &str) -> Result<()> {
    db.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn insert_inbox_item(
    db: &Connection,
    title: &str,
    sender: &str,
    file: Option<&Path>,
    kind: &str,
    direction: &str,
    size_bytes: Option<i64>,
    receipt: &str,
) -> Result<i64> {
    insert_inbox_item_with_msg_id(
        db, title, sender, file, kind, direction, size_bytes, receipt, None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn insert_inbox_item_with_msg_id(
    db: &Connection,
    title: &str,
    sender: &str,
    file: Option<&Path>,
    kind: &str,
    direction: &str,
    size_bytes: Option<i64>,
    receipt: &str,
    msg_id: Option<&str>,
) -> Result<i64> {
    if let Some(mid) = msg_id
        && let Some(existing) = db
            .query_row("SELECT id FROM inbox WHERE msg_id = ?1", [mid], |r| {
                r.get::<_, i64>(0)
            })
            .optional()?
    {
        return Ok(existing);
    }
    db.execute(
        "INSERT INTO inbox(title, sender, file, kind, direction, size_bytes, receipt, msg_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            title,
            sender,
            file.map(|p| p.to_string_lossy().into_owned()),
            kind,
            direction,
            size_bytes,
            receipt,
            msg_id
        ],
    )?;
    Ok(db.last_insert_rowid())
}

pub fn new_message_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{ts:024x}{n:08x}")
}

pub fn inbox_msg_id(db: &Connection, id: i64) -> Result<Option<String>> {
    Ok(db
        .query_row("SELECT msg_id FROM inbox WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .flatten())
}

pub fn list_backfill_messages(
    db: &Connection,
    limit: u32,
) -> Result<Vec<meldhop_protocol::SyncMessage>> {
    let mut stmt = db.prepare(
        "SELECT COALESCE(msg_id, 'row-' || id), kind, direction, title, size_bytes, CAST(strftime('%s', arrived) AS INTEGER)
         FROM inbox
         WHERE receipt IN ('confirmed', 'delivered') AND kind = 'text'
         ORDER BY id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit.clamp(1, 200)], |r| {
        Ok(meldhop_protocol::SyncMessage {
            msg_id: r.get(0)?,
            kind: r.get(1)?,
            direction: r.get(2)?,
            title: r.get(3)?,
            size_bytes: r.get::<_, Option<i64>>(4)?.map(|v| v.max(0) as u64),
            arrived_epoch_s: r.get::<_, Option<i64>>(5)?.unwrap_or(0),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn merge_backfill_messages(
    db: &Connection,
    peer_name: &str,
    msgs: &[meldhop_protocol::SyncMessage],
) -> Result<usize> {
    let mut inserted = 0usize;
    let tx = db.unchecked_transaction()?;
    for msg in msgs {
        let exists_msg: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM inbox WHERE msg_id = ?1)",
            [&msg.msg_id],
            |r| r.get(0),
        )?;
        if exists_msg {
            continue;
        }
        let local_dir = if msg.direction == "sent" {
            "received"
        } else {
            "sent"
        };
        if msg.kind != "text"
            || msg.msg_id.trim().is_empty()
            || !matches!(msg.direction.as_str(), "sent" | "received")
        {
            continue;
        }
        let sender = if local_dir == "received" {
            peer_name
        } else {
            "My PC"
        };
        tx.execute(
            "INSERT INTO inbox(title, sender, file, kind, direction, size_bytes, receipt, msg_id)
             VALUES (?1, ?2, NULL, ?3, ?4, ?5, 'delivered', ?6)",
            params![
                &msg.title,
                sender,
                &msg.kind,
                local_dir,
                msg.size_bytes.map(|v| v as i64),
                &msg.msg_id
            ],
        )?;
        inserted += 1;
    }
    tx.commit()?;
    Ok(inserted)
}

pub fn update_inbox_receipt(
    db: &Connection,
    id: i64,
    receipt: &str,
    detail: Option<&str>,
) -> Result<()> {
    db.execute(
        "UPDATE inbox SET receipt = ?1, receipt_detail = ?2 WHERE id = ?3",
        params![receipt, detail, id],
    )?;
    Ok(())
}

pub fn fail_stale_sending_items(db: &Connection) -> Result<()> {
    db.execute(
        "UPDATE inbox
         SET receipt = 'failed',
             receipt_detail = COALESCE(receipt_detail, 'Transfer interrupted before completion.')
         WHERE receipt IN ('sending', 'awaiting_confirmation')",
        [],
    )?;
    Ok(())
}

pub fn list_inbox(db: &Connection) -> Result<std::sync::Arc<[InboxItem]>> {
    let mut stmt = db.prepare(
        "SELECT id, title, sender, datetime(arrived, 'localtime'), file, kind, direction, size_bytes, receipt, receipt_detail, coalesce(pinned,0), coalesce(saved,0)
         FROM inbox LEFT JOIN flags ON id=item WHERE coalesce(hidden,0)=0 ORDER BY coalesce(pinned,0) DESC,id DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(InboxItem {
            id: row.get(0)?,
            title: row.get(1)?,
            sender: row.get(2)?,
            arrived: row.get(3)?,
            file: row.get::<_, Option<String>>(4)?.map(PathBuf::from),
            kind: row.get(5)?,
            direction: row.get(6)?,
            size_bytes: row.get(7)?,
            receipt: row.get(8)?,
            receipt_detail: row.get(9)?,
            pinned: row.get(10)?,
            saved: row.get(11)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn insert_clipboard(
    db: &Connection,
    direction: &str,
    text: &str,
    peer_name: &str,
) -> Result<()> {
    insert_clipboard_with_file(db, direction, text, peer_name, None)
}

pub fn insert_clipboard_with_file(
    db: &Connection,
    direction: &str,
    text: &str,
    peer_name: &str,
    file_path: Option<&Path>,
) -> Result<()> {
    db.execute(
        "INSERT INTO clipboard_history(direction, text, peer_name, file_path) VALUES (?1, ?2, ?3, ?4)",
        params![
            direction,
            text,
            peer_name,
            file_path.map(|p| p.to_string_lossy().to_string())
        ],
    )?;
    Ok(())
}

pub fn list_clipboard(db: &Connection) -> Result<Vec<ClipboardEntry>> {
    db.execute("DELETE FROM clipboard_history WHERE created_at<datetime('now','-7 days') AND id NOT IN (SELECT clip FROM clip_pins)",[])?;
    let mut stmt = db.prepare(
        "SELECT direction, text, peer_name, datetime(created_at, 'localtime'), id, clip IS NOT NULL AS pinned, file_path
         FROM clipboard_history LEFT JOIN clip_pins ON clip=id ORDER BY pinned DESC,id DESC LIMIT 100",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(ClipboardEntry {
            id: row.get(4)?,
            pinned: row.get(5)?,
            direction: row.get(0)?,
            text: row.get(1)?,
            peer_name: row.get(2)?,
            created_at: row.get(3)?,
            file_path: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[allow(clippy::too_many_arguments)]
pub fn insert_sync_pair_with_options(
    db: &Connection,
    pc_folder: &str,
    phone_root_id: &str,
    phone_folder_name: &str,
    direction: &str,
    conflict_policy: &str,
    exclusions: &str,
    max_mb: i64,
    network_pref: &str,
    safe_delete: bool,
) -> Result<()> {
    db.execute(
        "INSERT INTO sync_pairs(pc_folder, phone_root_id, phone_folder_name, direction, conflict_policy, exclusions, max_mb, network_pref, safe_delete)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            pc_folder,
            phone_root_id,
            phone_folder_name,
            direction,
            conflict_policy,
            exclusions,
            max_mb.max(0),
            network_pref,
            i64::from(safe_delete)
        ],
    )?;
    Ok(())
}

pub fn list_sync_pairs(db: &Connection) -> Result<Vec<SyncPair>> {
    let mut stmt = db.prepare(
        "SELECT id, pc_folder, phone_folder_name, direction, paused, conflict_policy, phone_root_id,
                exclusions, max_mb, network_pref, safe_delete
         FROM sync_pairs ORDER BY id DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(SyncPair {
            id: row.get(0)?,
            pc_folder: row.get(1)?,
            phone_folder_name: row.get(2)?,
            direction: row.get(3)?,
            paused: row.get::<_, i64>(4)? != 0,
            conflict_policy: row.get(5)?,
            phone_root_id: row.get(6)?,
            exclusions: row.get(7)?,
            max_mb: row.get(8)?,
            network_pref: row.get(9)?,
            safe_delete: row.get::<_, i64>(10)? != 0,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn set_sync_pair_paused(db: &Connection, id: i64, paused: bool) -> Result<()> {
    db.execute(
        "UPDATE sync_pairs SET paused = ?1 WHERE id = ?2",
        params![i64::from(paused), id],
    )?;
    Ok(())
}

pub fn delete_sync_pair(db: &Connection, id: i64) -> Result<()> {
    db.execute("DELETE FROM sync_pending WHERE pair=?1", [id])?;
    db.execute("DELETE FROM sync_content WHERE pair=?1", [id])?;
    db.execute("DELETE FROM backup WHERE pair=?1", [id])?;
    db.execute("DELETE FROM sync_pairs WHERE id = ?1", params![id])?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn insert_download_handoff(
    db: &Connection,
    direction: &str,
    url: &str,
    filename: Option<&str>,
    bytes_done: i64,
    total_bytes: Option<i64>,
    resumable: bool,
    status: &str,
) -> Result<()> {
    db.execute(
        "INSERT INTO download_handoffs(direction, url, filename, bytes_done, total_bytes, resumable, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            direction,
            url,
            filename,
            bytes_done,
            total_bytes,
            i64::from(resumable),
            status
        ],
    )?;
    Ok(())
}

pub fn list_download_handoffs(db: &Connection) -> Result<Vec<DownloadHandoffEntry>> {
    let mut stmt = db.prepare(
        "SELECT id, direction, url, filename, bytes_done, total_bytes, resumable, status, datetime(created_at, 'localtime')
         FROM download_handoffs ORDER BY id DESC LIMIT 100",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(DownloadHandoffEntry {
            id: row.get(0)?,
            direction: row.get(1)?,
            url: row.get(2)?,
            filename: row.get(3)?,
            bytes_done: row.get(4)?,
            total_bytes: row.get(5)?,
            resumable: row.get::<_, i64>(6)? != 0,
            status: row.get(7)?,
            created_at: row.get(8)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn update_download_handoff(
    db: &Connection,
    id: i64,
    bytes_done: i64,
    total_bytes: Option<i64>,
    resumable: bool,
    status: &str,
) -> Result<()> {
    db.execute(
        "UPDATE download_handoffs SET bytes_done = ?1, total_bytes = ?2, resumable = ?3, status = ?4 WHERE id = ?5",
        params![bytes_done, total_bytes, i64::from(resumable), status, id],
    )?;
    Ok(())
}

pub fn unique_file_destination(
    base_dir: &Path,
    raw_name: &str,
) -> Result<(tempfile::TempDir, PathBuf)> {
    fs::create_dir_all(base_dir)?;
    let dir = tempfile::tempdir_in(base_dir)?;
    let safe = sanitize_local_filename(raw_name);
    let path = dir.path().join(safe);
    Ok((dir, path))
}

pub fn open_local_file(path: &Path) -> Result<()> {
    Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .context("launch explorer")?;
    Ok(())
}

pub fn reveal_local_file(path: &Path) -> Result<()> {
    let arg = format!("/select,{}", path.display());
    Command::new("explorer.exe")
        .arg(arg)
        .spawn()
        .context("reveal in explorer")?;
    Ok(())
}

pub fn open_validated_url(url: &str) -> Result<()> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://"))
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        bail!("only http:// or https:// links can be opened");
    }
    Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", trimmed])
        .spawn()
        .context("open URL in browser")?;
    Ok(())
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item(title: &str, kind: &str, file: Option<&str>, receipt: &str) -> InboxItem {
        InboxItem {
            id: 1,
            title: title.to_string(),
            sender: "Pixel 8".to_string(),
            arrived: "2026-12-10 00:00:00".to_string(),
            file: file.map(PathBuf::from),
            kind: kind.to_string(),
            direction: "sent".to_string(),
            size_bytes: None,
            receipt: receipt.to_string(),
            receipt_detail: None,
            pinned: false,
            saved: false,
        }
    }

    #[test]
    fn categorizes_timeline_items_correctly() {
        assert_eq!(
            sample_item("Screenshot_2026.png", "file", Some("a.png"), "delivered").category(),
            ItemCategory::Screenshot
        );
        assert_eq!(
            sample_item("IMG_1234.jpg", "file", Some("b.jpg"), "delivered").category(),
            ItemCategory::Photo
        );
        assert_eq!(
            sample_item("report.pdf", "file", Some("c.pdf"), "delivered").category(),
            ItemCategory::Document
        );
        assert_eq!(
            sample_item("clip.mp4", "file", Some("d.mp4"), "delivered").category(),
            ItemCategory::Video
        );
        assert_eq!(
            sample_item("archive.zip", "file", Some("e.zip"), "delivered").category(),
            ItemCategory::File
        );
        assert_eq!(
            sample_item("https://example.com/docs", "text", None, "delivered").category(),
            ItemCategory::Link
        );
        assert_eq!(
            sample_item("Buy groceries", "text", None, "delivered").category(),
            ItemCategory::Note
        );
        assert_eq!(
            sample_item("https://example.com", "clipboard", None, "delivered").category(),
            ItemCategory::Clipboard
        );
        let dl = sample_item(
            "Download: archive.zip (https://example.com/archive.zip)",
            "download",
            None,
            "delivered",
        );
        assert_eq!(dl.category(), ItemCategory::Link);
        assert_eq!(dl.link_url(), Some("https://example.com/archive.zip"));
    }

    #[test]
    fn receipt_transitions_and_stale_recovery_work() {
        let dir = tempfile::tempdir().unwrap();
        let db = open_db(dir.path()).unwrap();
        let id1 = insert_inbox_item(
            &db,
            "note.txt",
            "Pixel 8",
            None,
            "file",
            "sent",
            Some(12),
            "sending",
        )
        .unwrap();
        let id2 = insert_inbox_item(
            &db,
            "hello",
            "Pixel 8",
            None,
            "text",
            "sent",
            Some(5),
            "sending",
        )
        .unwrap();

        update_inbox_receipt(&db, id1, "awaiting_confirmation", None).unwrap();
        let items_mid = list_inbox(&db).unwrap();
        let first_mid = items_mid.iter().find(|i| i.id == id1).unwrap();
        assert_eq!(
            first_mid.delivery_status_label(),
            "Waiting for receiver confirmation"
        );
        update_inbox_receipt(&db, id1, "delivered", None).unwrap();
        let items = list_inbox(&db).unwrap();
        assert_eq!(items.len(), 2);
        let first = items.iter().find(|i| i.id == id1).unwrap();
        assert_eq!(first.delivery_status_label(), "Delivered");
        let second = items.iter().find(|i| i.id == id2).unwrap();
        assert_eq!(second.delivery_status_label(), "Sending");

        fail_stale_sending_items(&db).unwrap();
        let items_after = list_inbox(&db).unwrap();
        let second_after = items_after.iter().find(|i| i.id == id2).unwrap();
        assert_eq!(second_after.delivery_status_label(), "Connection lost");
        assert!(second_after.receipt_detail.is_some());
    }

    #[test]
    fn resolve_app_root_respects_portable_marker() {
        let exe_dir = tempfile::tempdir().unwrap();
        let local_app_data = tempfile::tempdir().unwrap();

        // Standard mode uses LOCALAPPDATA\MeldHop when portable.txt is absent.
        assert_eq!(
            resolve_app_root(Some(exe_dir.path()), Some(local_app_data.path())).unwrap(),
            local_app_data.path().join("MeldHop")
        );

        // A directory named portable.txt must not trigger portable mode.
        fs::create_dir(exe_dir.path().join("portable.txt")).unwrap();
        assert_eq!(
            resolve_app_root(Some(exe_dir.path()), Some(local_app_data.path())).unwrap(),
            local_app_data.path().join("MeldHop")
        );
        fs::remove_dir(exe_dir.path().join("portable.txt")).unwrap();

        // When portable.txt is a file beside the executable, store data under ./data.
        fs::write(exe_dir.path().join("portable.txt"), "portable\n").unwrap();
        assert_eq!(
            resolve_app_root(Some(exe_dir.path()), Some(local_app_data.path())).unwrap(),
            exe_dir.path().join("data")
        );
        assert_eq!(
            resolve_app_root(Some(exe_dir.path()), None).unwrap(),
            exe_dir.path().join("data")
        );

        // Without portable.txt and without LOCALAPPDATA, resolution fails cleanly.
        assert!(resolve_app_root(None, None).is_err());
    }

    #[test]
    fn migrate_legacy_root_copies_database_files_idempotently() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy = tmp.path().join("NexRelay");
        let modern = tmp.path().join("MeldHop");
        fs::create_dir_all(legacy.join("files")).unwrap();
        fs::create_dir_all(legacy.join("devices/peer1/files")).unwrap();
        fs::write(legacy.join("inbox.sqlite3"), b"sqlite-legacy").unwrap();
        fs::write(legacy.join("files/photo.png"), b"png-bytes").unwrap();
        fs::write(legacy.join("devices/peer1/files/doc.pdf"), b"pdf-bytes").unwrap();

        assert!(migrate_legacy_root(&legacy, &modern).unwrap());
        assert_eq!(
            fs::read(modern.join("inbox.sqlite3")).unwrap(),
            b"sqlite-legacy"
        );
        assert_eq!(
            fs::read(modern.join("files/photo.png")).unwrap(),
            b"png-bytes"
        );
        assert_eq!(
            fs::read(modern.join("devices/peer1/files/doc.pdf")).unwrap(),
            b"pdf-bytes"
        );

        // Second run is idempotent and preserves edits in MeldHop without overwriting.
        fs::write(modern.join("inbox.sqlite3"), b"sqlite-updated").unwrap();
        assert!(!migrate_legacy_root(&legacy, &modern).unwrap());
        assert_eq!(
            fs::read(modern.join("inbox.sqlite3")).unwrap(),
            b"sqlite-updated"
        );
    }

    #[test]
    fn migrate_legacy_root_recovers_after_partial_interruption() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy = tmp.path().join("NexRelay");
        let modern = tmp.path().join("MeldHop");
        fs::create_dir_all(legacy.join("files")).unwrap();
        fs::create_dir_all(modern.join("files")).unwrap();
        fs::write(legacy.join("inbox.sqlite3"), b"sqlite-legacy").unwrap();
        fs::write(legacy.join("inbox.sqlite3-wal"), b"wal-legacy").unwrap();
        fs::write(legacy.join("files/a.png"), b"a").unwrap();
        fs::write(legacy.join("files/b.png"), b"b").unwrap();
        // Simulate interrupted prior run: one file copied, database not yet finalized.
        fs::write(modern.join("files/a.png"), b"a-partial").unwrap();

        assert!(migrate_legacy_root(&legacy, &modern).unwrap());
        assert_eq!(fs::read(modern.join("files/a.png")).unwrap(), b"a-partial");
        assert_eq!(fs::read(modern.join("files/b.png")).unwrap(), b"b");
        assert_eq!(
            fs::read(modern.join("inbox.sqlite3-wal")).unwrap(),
            b"wal-legacy"
        );
        assert_eq!(
            fs::read(modern.join("inbox.sqlite3")).unwrap(),
            b"sqlite-legacy"
        );
    }
}

pub fn mark_item(db: &Connection, id: i64, pin: bool, save: bool, hide: bool) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO flags(item,pinned,saved,hidden) VALUES(?1,?2,?3,?4)",
        params![id, pin, save, hide],
    )?;
    Ok(())
}
#[test]
fn histories_and_flags_are_scoped_by_certificate() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let a = meldhop_transfer::trusted::Identity::create("Same name".into())?.peer;
    let b = meldhop_transfer::trusted::Identity::create("Same name".into())?.peer;
    let legacy = open_db(tmp.path())?;
    let id = insert_inbox_item(
        &legacy,
        "hello",
        "Same name",
        None,
        "text",
        "received",
        None,
        "delivered",
    )?;
    set_setting(&legacy, "legacy_peer", &peer_id(&a))?;
    mark_item(&legacy, id, true, true, false)?;
    drop(legacy);
    let first = open_db(&profile_dir(tmp.path(), &a)?)?;
    let second = open_db(&profile_dir(tmp.path(), &b)?)?;
    assert!(list_inbox(&second)?.is_empty());
    let items = list_inbox(&first)?;
    assert_eq!(items.len(), 1);
    assert!(items[0].pinned && items[0].saved);
    mark_item(&first, id, false, true, false)?;
    let saved = list_inbox(&first)?;
    assert!(!saved[0].pinned && saved[0].saved);
    mark_item(&first, id, false, false, true)?;
    assert!(list_inbox(&first)?.is_empty());
    Ok(())
}

pub fn change_clipboard(db: &Connection, id: Option<i64>) -> Result<Vec<ClipboardEntry>> {
    if let Some(id) = id {
        if db.execute("DELETE FROM clip_pins WHERE clip=?1", [id])? == 0 {
            db.execute("INSERT INTO clip_pins VALUES(?1)", [id])?;
        }
    } else {
        let tx = db.unchecked_transaction()?;
        tx.execute_batch("DELETE FROM clip_pins; DELETE FROM clipboard_history;")?;
        tx.commit()?;
    }
    list_clipboard(db)
}

#[test]
fn clip_expiry_and_pin() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = open_db(tmp.path())?;
    insert_clipboard(&db, "sent", "keep", "peer")?;
    change_clipboard(&db, Some(db.last_insert_rowid()))?;
    let img_path = tmp.path().join("clip.png");
    insert_clipboard_with_file(&db, "received", "Image · clip.png", "peer", Some(&img_path))?;
    insert_clipboard(&db, "sent", "expire", "peer")?;
    db.execute(
        "UPDATE clipboard_history SET created_at=datetime('now','-8 days')",
        [],
    )?;
    let history = list_clipboard(&db)?;
    assert_eq!(history.len(), 1);
    assert!(history[0].pinned);
    assert!(history[0].file_path.is_none());
    insert_clipboard_with_file(&db, "received", "Image · clip.png", "peer", Some(&img_path))?;
    let with_img = list_clipboard(&db)?;
    assert_eq!(
        with_img
            .iter()
            .filter_map(|e| e.file_path.as_deref())
            .count(),
        1
    );
    assert!(change_clipboard(&db, None)?.is_empty());
    Ok(())
}

#[test]
fn two_peer_permissions_and_forget_isolation() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let a = meldhop_transfer::trusted::Identity::create("Pixel".into())?.peer;
    let b = meldhop_transfer::trusted::Identity::create("Nord".into())?.peer;
    let catalog = open_db(tmp.path())?;
    insert_inbox_item(
        &catalog,
        "legacy photo",
        "Pixel",
        None,
        "file",
        "received",
        Some(12),
        "delivered",
    )?;
    let migrated_id = migrate_legacy_catalog_entry(&catalog, &a)?;
    assert_eq!(migrated_id, peer_id(&a));
    catalog.execute(
        "INSERT OR IGNORE INTO trusted(id) VALUES(?1)",
        [&peer_id(&b)],
    )?;

    let dir_a = profile_dir(tmp.path(), &a)?;
    let dir_b = profile_dir(tmp.path(), &b)?;
    assert_eq!(dir_a, tmp.path());
    assert_ne!(dir_a, dir_b);

    let db_a = open_db(&dir_a)?;
    let db_b = open_db(&dir_b)?;
    assert_eq!(read_peer_permissions(&db_a)?, PeerPermissions::default());
    write_peer_permissions(
        &db_a,
        &PeerPermissions {
            allow_browse: false,
            allow_browse_write: false,
            allow_media_controls: false,
            allow_remote_control: true,
            allow_phone_notifications: true,
            allow_phone_contacts: true,
            ..Default::default()
        },
    )?;
    let grants = read_peer_permissions(&db_a)?;
    assert!(grants.allow_phone_contacts && grants.allow_phone_notifications);
    assert!(!grants.allow_phone_status && !grants.allow_phone_calls);
    assert_eq!(read_peer_permissions(&db_b)?, PeerPermissions::default());
    assert!(!read_peer_permissions(&db_a)?.allow_browse);
    assert!(read_peer_permissions(&db_a)?.allow_remote_control);
    assert!(read_peer_permissions(&db_b)?.allow_browse);
    assert!(!read_peer_permissions(&db_b)?.allow_remote_control);

    reset_peer_scope_on_forget(&db_a)?;
    assert_eq!(read_peer_permissions(&db_a)?, PeerPermissions::default());
    assert_eq!(list_inbox(&db_a)?.len(), 1);
    Ok(())
}

#[test]
fn peer_history_survives_restart_and_replayed_receipts() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let sent = tmp.path().join("sent");
    let received = tmp.path().join("received");
    fs::create_dir_all(&sent)?;
    fs::create_dir_all(&received)?;
    let source = open_db(&sent)?;
    let id = new_message_id();
    let row = insert_inbox_item_with_msg_id(
        &source,
        "hello",
        "PC",
        None,
        "text",
        "sent",
        Some(5),
        "queued",
        Some(&id),
    )?;
    assert!(list_backfill_messages(&source, 50)?.is_empty());
    update_inbox_receipt(&source, row, "confirmed", None)?;
    drop(source);
    let messages = list_backfill_messages(&open_db(&sent)?, 50)?;
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].msg_id, id);
    assert_eq!(
        merge_backfill_messages(&open_db(&received)?, "PC", &messages)?,
        1
    );
    let reopened = open_db(&received)?;
    assert_eq!(merge_backfill_messages(&reopened, "PC", &messages)?, 0);
    assert_eq!(list_inbox(&reopened)?.len(), 1);
    Ok(())
}

#[test]
fn backfill_dedup_prevents_duplicates_on_reconnect() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let pc_dir = tmp.path().join("pc");
    let phone_dir = tmp.path().join("phone");
    fs::create_dir_all(&pc_dir)?;
    fs::create_dir_all(&phone_dir)?;
    let pc = open_db(&pc_dir)?;
    let phone = open_db(&phone_dir)?;
    let mid = "0123456789abcdef0123456789abcdef";
    insert_inbox_item_with_msg_id(
        &phone,
        "Bring chargers",
        "My Phone",
        None,
        "text",
        "sent",
        Some(14),
        "delivered",
        Some(mid),
    )?;
    insert_inbox_item_with_msg_id(
        &phone,
        "Bring chargers",
        "My Phone",
        None,
        "text",
        "sent",
        Some(14),
        "delivered",
        Some(mid),
    )?;
    assert_eq!(list_inbox(&phone)?.len(), 1);

    let batch = list_backfill_messages(&phone, 50)?;
    assert_eq!(batch.len(), 1);
    assert_eq!(merge_backfill_messages(&pc, "My Nord", &batch)?, 1);
    assert_eq!(merge_backfill_messages(&pc, "My Nord", &batch)?, 0);
    assert_eq!(list_inbox(&pc)?.len(), 1);
    assert_eq!(list_inbox(&pc)?[0].direction, "received");
    let mut repeated = batch;
    repeated[0].msg_id = "fedcba9876543210fedcba9876543210".into();
    assert_eq!(merge_backfill_messages(&pc, "My Nord", &repeated)?, 1);
    assert_eq!(merge_backfill_messages(&pc, "My Nord", &repeated)?, 0);
    repeated[0].kind = "clipboard".into();
    repeated[0].msg_id = "00000000000000000000000000000000".into();
    assert_eq!(merge_backfill_messages(&pc, "My Nord", &repeated)?, 0);
    insert_inbox_item(
        &pc,
        "private",
        "PC",
        None,
        "clipboard",
        "sent",
        None,
        "delivered",
    )?;
    assert_eq!(list_backfill_messages(&pc, 50)?.len(), 2);
    Ok(())
}
