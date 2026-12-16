//! Incremental folder sync with conflict preservation, version archiving, exclusions, and safe deletion.
use crate::{
    net::{AppEvent, Events, TransportKind, classify_transport},
    storage::{self, SyncPair},
};
use anyhow::{Context, Result, bail, ensure};
use nexrelay_protocol::{Peer, RemoteEntry, Share, sanitize_local_filename};
use nexrelay_transfer::trusted::{self, Identity};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    future::Future,
    net::Ipv4Addr,
    path::{Component, Path, PathBuf},
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

const VERSIONS_DIR: &str = ".nexrelay-versions";
const TRASH_DIR: &str = ".trash";
const MIN_FREE_MARGIN_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct VersionedFile {
    pub archived_rel: String,
    pub original_rel: String,
    pub timestamp_label: String,
    pub size: u64,
    pub is_trash: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SyncReport {
    pub copied_to_pc: usize,
    pub uploaded_to_phone: usize,
    pub archived_versions: usize,
    pub trashed: usize,
    pub conflicts_kept: usize,
}

impl SyncReport {
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.copied_to_pc > 0 {
            parts.push(format!("{} pulled to PC", self.copied_to_pc));
        }
        if self.uploaded_to_phone > 0 {
            parts.push(format!("{} uploaded to phone", self.uploaded_to_phone));
        }
        if self.conflicts_kept > 0 {
            parts.push(format!("{} conflict copies kept", self.conflicts_kept));
        }
        if self.archived_versions > 0 {
            parts.push(format!("{} archived versions", self.archived_versions));
        }
        if self.trashed > 0 {
            parts.push(format!("{} moved to safe trash", self.trashed));
        }
        if parts.is_empty() {
            "Already up to date".to_string()
        } else {
            parts.join(" · ")
        }
    }
}

pub fn default_backup_folder() -> PathBuf {
    if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        let pics = profile.join("Pictures").join("NexRelay Sync");
        return pics;
    }
    PathBuf::from("NexRelay Sync")
}

fn child(dir: &Path, name: &str) -> Result<PathBuf> {
    let safe = sanitize_local_filename(name);
    ensure!(
        safe == name
            && name.encode_utf16().count() <= 240
            && Path::new(name).components().count() == 1,
        "invalid entry name"
    );
    let path = dir.join(safe);
    ensure!(path.parent() == Some(dir), "invalid folder");
    Ok(path)
}

fn safe_dir(path: &Path) -> Result<PathBuf> {
    use std::os::windows::fs::MetadataExt;
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_dir() && (meta.file_attributes() & 0x400) == 0,
        "Linked or unavailable folder"
    );
    Ok(path.canonicalize()?)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn mtime_ms(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn safe_rel_path(raw: &str) -> Result<PathBuf> {
    let p = Path::new(raw);
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_str().context("non-UTF8 path segment")?;
                let safe = sanitize_local_filename(s);
                ensure!(
                    safe == s && s.encode_utf16().count() <= 240,
                    "invalid relative segment"
                );
                out.push(safe);
            }
            _ => bail!("invalid relative path"),
        }
    }
    ensure!(!out.as_os_str().is_empty(), "empty relative path");
    Ok(out)
}

fn publish(staged: &Path, folder: &Path, name: &str) -> Result<PathBuf> {
    let path = child(folder, name)?;
    for index in 0..10000 {
        let dest = if index == 0 {
            path.clone()
        } else {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let ext = path
                .extension()
                .map(|v| format!(".{}", v.to_string_lossy()))
                .unwrap_or_default();
            child(folder, &format!("{stem} ({index}){ext}"))?
        };
        match fs::hard_link(staged, &dest) {
            Ok(()) => return Ok(dest),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&dest)
            {
                Ok(_) => {
                    fs::copy(staged, &dest)?;
                    return Ok(dest);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            },
        }
    }
    bail!("No available version name")
}

pub fn conflict_copy_name(name: &str, folder_check: &dyn Fn(&str) -> bool) -> Result<String> {
    let stem = Path::new(name)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let ext = Path::new(name)
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for index in 1..10000 {
        let candidate = format!("{stem} (conflict {index}){ext}");
        let safe = sanitize_local_filename(&candidate);
        if safe == candidate && !folder_check(&candidate) {
            return Ok(candidate);
        }
    }
    bail!("No available conflict copy name")
}

pub fn should_exclude(rel_path: &str, exclusions: &str) -> bool {
    let normalized = rel_path.replace('\\', "/");
    if normalized == VERSIONS_DIR
        || normalized.starts_with(&format!("{VERSIONS_DIR}/"))
        || normalized.split('/').any(|seg| seg == VERSIONS_DIR)
    {
        return true;
    }
    let name = normalized.rsplit('/').next().unwrap_or(&normalized);
    let lower_name = name.to_ascii_lowercase();
    let lower_rel = normalized.to_ascii_lowercase();
    for raw_pat in exclusions.split([',', ';', '\n']) {
        let pat = raw_pat.trim().to_ascii_lowercase();
        if pat.is_empty() {
            continue;
        }
        if let Some(suffix) = pat.strip_prefix('*') {
            if lower_name.ends_with(suffix) || lower_rel.ends_with(suffix) {
                return true;
            }
        } else if let Some(prefix) = pat.strip_suffix('*') {
            if lower_name.starts_with(prefix) || lower_rel.starts_with(prefix) {
                return true;
            }
        } else if lower_name == pat || lower_rel == pat || lower_rel.split('/').any(|s| s == pat) {
            return true;
        }
    }
    false
}

fn archive_local_file(
    pc_root: &Path,
    rel_path: &Path,
    existing: &Path,
    trash: bool,
) -> Result<PathBuf> {
    let safe_root = safe_dir(pc_root)?;
    let canonical = existing.canonicalize()?;
    ensure!(
        canonical.starts_with(&safe_root),
        "Archive path escaped sync root"
    );
    let ts = now_ms().to_string();
    let base = if trash {
        safe_root.join(VERSIONS_DIR).join(TRASH_DIR).join(ts)
    } else {
        safe_root.join(VERSIONS_DIR).join(ts)
    };
    let dest = base.join(rel_path);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::rename(&canonical, &dest).is_err() {
        fs::copy(&canonical, &dest)?;
        fs::remove_file(&canonical)?;
    }
    Ok(dest)
}

pub fn list_versions(pc_folder: &Path) -> Result<Vec<VersionedFile>> {
    if !pc_folder.is_dir() {
        return Ok(Vec::new());
    }
    let root = safe_dir(pc_folder)?;
    let archive_root = root.join(VERSIONS_DIR);
    if !archive_root.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in walkdir::WalkDir::new(&archive_root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(&archive_root) else {
            continue;
        };
        let archived_rel = rel.to_string_lossy().replace('\\', "/");
        let mut parts = archived_rel.splitn(3, '/');
        let (is_trash, timestamp_label, original_rel) =
            match (parts.next(), parts.next(), parts.next()) {
                (Some(TRASH_DIR), Some(ts), Some(orig)) => (true, ts.to_string(), orig.to_string()),
                (Some(ts), Some(orig), None) => (false, ts.to_string(), orig.to_string()),
                (Some(ts), Some(first), Some(rest)) => {
                    (false, ts.to_string(), format!("{first}/{rest}"))
                }
                _ => continue,
            };
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        out.push(VersionedFile {
            archived_rel,
            original_rel,
            timestamp_label,
            size,
            is_trash,
        });
    }
    out.sort_by(|a, b| b.timestamp_label.cmp(&a.timestamp_label));
    Ok(out)
}

pub fn restore_version(pc_folder: &Path, archived_rel: &str) -> Result<PathBuf> {
    let root = safe_dir(pc_folder)?;
    let archive_root = root.join(VERSIONS_DIR);
    let safe_arch = safe_rel_path(archived_rel)?;
    let src = archive_root.join(&safe_arch);
    let canon_src = src.canonicalize()?;
    ensure!(
        canon_src.starts_with(&archive_root),
        "Archive path outside versions folder"
    );
    ensure!(canon_src.is_file(), "Archived version not found");

    let norm = archived_rel.replace('\\', "/");
    let orig_str = if let Some(rest) = norm.strip_prefix(&format!("{TRASH_DIR}/")) {
        rest.split_once('/').map(|(_, p)| p).unwrap_or(rest)
    } else {
        norm.split_once('/').map(|(_, p)| p).unwrap_or(&norm)
    };
    let rel = safe_rel_path(orig_str)?;
    let target_parent = match rel.parent() {
        Some(p) if !p.as_os_str().is_empty() => {
            let dir = root.join(p);
            fs::create_dir_all(&dir)?;
            let canon = safe_dir(&dir)?;
            ensure!(
                canon.starts_with(&root),
                "Restore destination outside sync root"
            );
            canon
        }
        _ => root.clone(),
    };
    let file_name = rel
        .file_name()
        .and_then(|s| s.to_str())
        .context("invalid restore filename")?;
    publish(&canon_src, &target_parent, file_name)
}

fn current(db: &Connection, pair: i64, entry: &RemoteEntry, dir: &Path) -> Result<bool> {
    let Some(modified) = entry.modified_ms.filter(|m| *m > 0) else {
        return Ok(false);
    };
    let name: Option<String> = db
        .query_row(
            "SELECT local FROM backup WHERE pair=?1 AND token=?2 AND modified=?3 AND size=?4",
            params![pair, entry.id, modified, entry.size],
            |r| r.get(0),
        )
        .optional()?;
    Ok(name.is_some_and(|n| {
        let base_name = Path::new(&n)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&n);
        child(dir, base_name)
            .ok()
            .and_then(|p| fs::symlink_metadata(p).ok())
            .is_some_and(|m| m.is_file() && m.len() == entry.size)
    }))
}

fn record_baseline(
    db: &Connection,
    pair: i64,
    token: &str,
    modified_ms: u64,
    size: u64,
    rel: &str,
) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO backup(pair, token, modified, size, local) VALUES(?1,?2,?3,?4,?5)",
        params![pair, token, modified_ms as i64, size as i64, rel],
    )?;
    Ok(())
}

fn read_baseline_map(db: &Connection, pair: i64) -> Result<HashMap<String, (String, u64, u64)>> {
    let mut stmt = db.prepare("SELECT token, modified, size, local FROM backup WHERE pair = ?1")?;
    let mut out = HashMap::new();
    let rows = stmt.query_map([pair], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<i64>>(1)?.unwrap_or(0) as u64,
            r.get::<_, i64>(2)? as u64,
            r.get::<_, String>(3)?,
        ))
    })?;
    for row in rows {
        let (token, modified, size, local) = row?;
        out.insert(local, (token, modified, size));
    }
    Ok(out)
}

fn ready(db: &Connection, pair: &SyncPair, stop: &AtomicBool) -> Result<()> {
    ensure!(
        !stop.load(Ordering::Relaxed)
            && db.query_row(
                "SELECT EXISTS(SELECT 1 FROM sync_pairs WHERE id=?1 AND paused=0 AND phone_root_id=?2 AND pc_folder=?3)",
                params![pair.id, pair.phone_root_id, pair.pc_folder],
                |r| r.get::<_, bool>(0),
            )?,
        "Sync paused or removed"
    );
    Ok(())
}

#[derive(Clone, Debug)]
struct RemoteIndexedEntry {
    folder_id: Option<String>,
    entry: RemoteEntry,
}

#[derive(Clone, Debug)]
struct LocalIndexedFile {
    full_path: PathBuf,
    size: u64,
    modified_ms: u64,
}

type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

trait SyncPeerBackend: Send + Sync {
    fn list_folder<'a>(
        &'a self,
        root_id: &'a str,
        folder_id: Option<&'a str>,
    ) -> BoxFut<'a, Result<nexrelay_protocol::FolderListing>>;

    fn pull_file<'a>(
        &'a self,
        root_id: &'a str,
        file_id: &'a str,
        destination: &'a Path,
        stop: &'a AtomicBool,
    ) -> BoxFut<'a, Result<u64>>;

    fn create_folder<'a>(
        &'a self,
        root_id: &'a str,
        folder_id: Option<&'a str>,
        name: &'a str,
    ) -> BoxFut<'a, Result<()>>;

    fn upload_file<'a>(
        &'a self,
        root_id: &'a str,
        folder_id: Option<&'a str>,
        name: &'a str,
        source: &'a Path,
        stop: &'a AtomicBool,
    ) -> BoxFut<'a, Result<()>>;
}

struct QuicSyncBackend {
    identity: Identity,
    peer: Peer,
    hint: Option<Ipv4Addr>,
}

impl SyncPeerBackend for QuicSyncBackend {
    fn list_folder<'a>(
        &'a self,
        root_id: &'a str,
        folder_id: Option<&'a str>,
    ) -> BoxFut<'a, Result<nexrelay_protocol::FolderListing>> {
        Box::pin(async move {
            let (listing, _) =
                trusted::list_folder(&self.identity, &self.peer, root_id, folder_id, self.hint)
                    .await?;
            Ok(listing)
        })
    }

    fn pull_file<'a>(
        &'a self,
        root_id: &'a str,
        file_id: &'a str,
        destination: &'a Path,
        stop: &'a AtomicBool,
    ) -> BoxFut<'a, Result<u64>> {
        Box::pin(async move {
            let (bytes, _) = trusted::pull_file(
                &self.identity,
                &self.peer,
                root_id,
                file_id,
                destination,
                self.hint,
                Some(stop),
                None,
            )
            .await?;
            Ok(bytes)
        })
    }

    fn create_folder<'a>(
        &'a self,
        root_id: &'a str,
        folder_id: Option<&'a str>,
        name: &'a str,
    ) -> BoxFut<'a, Result<()>> {
        Box::pin(async move {
            let op = Share::CreateFolder {
                root_id: root_id.to_string(),
                folder_id: folder_id.map(str::to_string),
                name: name.to_string(),
            };
            let _: serde_json::Value =
                trusted::query(&self.identity, &self.peer, self.hint, &op).await?;
            Ok(())
        })
    }

    fn upload_file<'a>(
        &'a self,
        root_id: &'a str,
        folder_id: Option<&'a str>,
        name: &'a str,
        source: &'a Path,
        stop: &'a AtomicBool,
    ) -> BoxFut<'a, Result<()>> {
        Box::pin(async move {
            trusted::upload_file_to_root(
                &self.identity,
                &self.peer,
                root_id,
                folder_id,
                name,
                source,
                self.hint,
                Some(stop),
                None,
            )
            .await?;
            Ok(())
        })
    }
}

async fn walk_remote_tree(
    backend: &dyn SyncPeerBackend,
    db: &std::sync::Mutex<Connection>,
    pair: &SyncPair,
    stop: &AtomicBool,
) -> Result<(
    BTreeMap<String, RemoteIndexedEntry>,
    HashMap<String, Option<String>>,
    Option<u64>,
)> {
    let mut stack = vec![(None::<String>, String::new(), 0usize)];
    let mut seen_ids = HashSet::new();
    let mut files = BTreeMap::new();
    let mut folder_ids = HashMap::new();
    let mut remote_free = None;
    folder_ids.insert(String::new(), None);

    while let Some((folder_id, rel_prefix, depth)) = stack.pop() {
        {
            let guard = db.lock().map_err(|_| anyhow::anyhow!("db poisoned"))?;
            ready(&guard, pair, stop)?;
        }
        ensure!(depth <= 32, "Remote folder nested too deeply");
        let listing = backend
            .list_folder(&pair.phone_root_id, folder_id.as_deref())
            .await?;
        ensure!(
            listing.root_id == pair.phone_root_id && listing.folder_id == folder_id,
            "Wrong remote folder"
        );
        if remote_free.is_none() {
            remote_free = listing.free_bytes;
        }
        for entry in listing.entries {
            {
                let guard = db.lock().map_err(|_| anyhow::anyhow!("db poisoned"))?;
                ready(&guard, pair, stop)?;
            }
            ensure!(
                seen_ids.insert(entry.id.clone()) && seen_ids.len() <= 50_000,
                "Duplicate or oversized remote folder tree"
            );
            let safe_name = sanitize_local_filename(&entry.name);
            ensure!(safe_name == entry.name, "Unsafe remote filename");
            let rel_path = if rel_prefix.is_empty() {
                entry.name.clone()
            } else {
                format!("{rel_prefix}/{safe_name}")
            };
            if should_exclude(&rel_path, &pair.exclusions) {
                continue;
            }
            if entry.is_dir {
                folder_ids.insert(rel_path.clone(), Some(entry.id.clone()));
                stack.push((Some(entry.id), rel_path, depth + 1));
            } else {
                files.insert(
                    rel_path.clone(),
                    RemoteIndexedEntry {
                        folder_id: folder_id.clone(),
                        entry,
                    },
                );
            }
        }
    }
    Ok((files, folder_ids, remote_free))
}

fn walk_local_tree(target: &Path, pair: &SyncPair) -> Result<BTreeMap<String, LocalIndexedFile>> {
    use std::os::windows::fs::MetadataExt;
    let safe_root = safe_dir(target)?;
    let mut files = BTreeMap::new();
    for entry in walkdir::WalkDir::new(&safe_root)
        .follow_links(false)
        .max_depth(32)
        .into_iter()
    {
        let entry = entry?;
        let meta = fs::symlink_metadata(entry.path())?;
        if (meta.file_attributes() & 0x400) != 0 {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(&safe_root) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel_str.is_empty() || should_exclude(&rel_str, &pair.exclusions) {
            continue;
        }
        if meta.is_file() {
            files.insert(
                rel_str.clone(),
                LocalIndexedFile {
                    full_path: entry.path().to_path_buf(),
                    size: meta.len(),
                    modified_ms: mtime_ms(&meta),
                },
            );
        }
    }
    Ok(files)
}

async fn ensure_remote_parent(
    backend: &dyn SyncPeerBackend,
    pair: &SyncPair,
    rel_path: &str,
    folder_ids: &mut HashMap<String, Option<String>>,
) -> Result<Option<String>> {
    let mut parts: Vec<&str> = rel_path.split('/').collect();
    parts.pop();
    if parts.is_empty() {
        return Ok(None);
    }
    let mut cur_rel = String::new();
    let mut cur_id: Option<String> = None;
    for seg in parts {
        let next_rel = if cur_rel.is_empty() {
            seg.to_string()
        } else {
            format!("{cur_rel}/{seg}")
        };
        if let Some(existing) = folder_ids.get(&next_rel) {
            cur_id = existing.clone();
            cur_rel = next_rel;
            continue;
        }
        backend
            .create_folder(&pair.phone_root_id, cur_id.as_deref(), seg)
            .await?;
        let listing = backend
            .list_folder(&pair.phone_root_id, cur_id.as_deref())
            .await?;
        let created = listing
            .entries
            .into_iter()
            .find(|e| e.is_dir && e.name == seg)
            .context("Created remote folder missing from listing")?;
        cur_id = Some(created.id.clone());
        folder_ids.insert(next_rel.clone(), cur_id.clone());
        cur_rel = next_rel;
    }
    Ok(cur_id)
}

fn check_pc_storage_limit(
    target: &Path,
    incoming_bytes: u64,
    synced_total: u64,
    max_mb: i64,
) -> Result<()> {
    if max_mb > 0 {
        let cap = (max_mb as u64).saturating_mul(1024 * 1024);
        ensure!(
            synced_total.saturating_add(incoming_bytes) <= cap,
            "Sync cap ({max_mb} MB) reached"
        );
    }
    if let Some((free, _total)) = crate::roots::disk_space(target) {
        ensure!(
            free >= incoming_bytes.saturating_add(MIN_FREE_MARGIN_BYTES),
            "Insufficient free PC storage"
        );
    }
    Ok(())
}

fn check_phone_storage_limit(
    remote_free: Option<u64>,
    incoming_bytes: u64,
    synced_total: u64,
    max_mb: i64,
) -> Result<()> {
    if max_mb > 0 {
        let cap = (max_mb as u64).saturating_mul(1024 * 1024);
        ensure!(
            synced_total.saturating_add(incoming_bytes) <= cap,
            "Sync cap ({max_mb} MB) reached"
        );
    }
    if let Some(free) = remote_free {
        ensure!(
            free >= incoming_bytes.saturating_add(MIN_FREE_MARGIN_BYTES),
            "Insufficient free phone storage"
        );
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn pull_remote_to_pc(
    backend: &dyn SyncPeerBackend,
    db: &std::sync::Mutex<Connection>,
    pair: &SyncPair,
    target: &Path,
    remote: &RemoteIndexedEntry,
    dest_dir: &Path,
    dest_name: &str,
    rel_key: &str,
    stop: &AtomicBool,
) -> Result<u64> {
    let stage = tempfile::tempdir_in(dest_dir)?;
    let staged_file = stage.path().join("incoming");
    let size = backend
        .pull_file(&pair.phone_root_id, &remote.entry.id, &staged_file, stop)
        .await?;
    let guard = db.lock().map_err(|_| anyhow::anyhow!("db poisoned"))?;
    ready(&guard, pair, stop)?;
    ensure!(
        safe_dir(dest_dir)? == dest_dir && (remote.entry.size == 0 || size == remote.entry.size),
        "File or folder changed during pull"
    );
    let published = publish(&staged_file, dest_dir, dest_name)?;
    let mod_ms = remote.entry.modified_ms.unwrap_or(0);
    let stored_rel = published
        .strip_prefix(target)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| rel_key.to_string());
    if stored_rel == rel_key {
        record_baseline(&guard, pair.id, &remote.entry.id, mod_ms, size, &stored_rel)?;
    }
    Ok(size)
}

async fn run_sync_with_backend(
    backend: &dyn SyncPeerBackend,
    db: &std::sync::Mutex<Connection>,
    pair: &SyncPair,
    stop: &AtomicBool,
    events: &Events,
) -> Result<SyncReport> {
    {
        let guard = db.lock().map_err(|_| anyhow::anyhow!("db poisoned"))?;
        ready(&guard, pair, stop)?;
    }
    let target = safe_dir(Path::new(&pair.pc_folder))?;
    let (remote_files, mut folder_ids, remote_free) =
        walk_remote_tree(backend, db, pair, stop).await?;
    let local_files = walk_local_tree(&target, pair)?;
    let baseline = {
        let guard = db.lock().map_err(|_| anyhow::anyhow!("db poisoned"))?;
        read_baseline_map(&guard, pair.id)?
    };

    let mut report = SyncReport::default();
    let mut transferred_bytes = 0u64;

    let want_pull = matches!(pair.direction.as_str(), "Phone -> PC" | "Two-way");
    let want_push = matches!(pair.direction.as_str(), "PC -> Phone" | "Two-way");

    // 1. Safe deletion handling for previously tracked files removed on source side
    if pair.safe_delete && matches!(pair.direction.as_str(), "Phone -> PC" | "Two-way") {
        let guard = db.lock().map_err(|_| anyhow::anyhow!("db poisoned"))?;
        for (rel, local) in &local_files {
            ready(&guard, pair, stop)?;
            if baseline.contains_key(rel) && !remote_files.contains_key(rel) {
                let rel_pb = safe_rel_path(rel)?;
                archive_local_file(&target, &rel_pb, &local.full_path, true)?;
                guard.execute(
                    "DELETE FROM backup WHERE pair = ?1 AND local = ?2",
                    params![pair.id, rel],
                )?;
                report.trashed += 1;
            }
        }
    }

    // Re-scan local after safe-delete pass if needed
    let local_files = if report.trashed > 0 {
        walk_local_tree(&target, pair)?
    } else {
        local_files
    };

    // 2. Pull remote-only files (or reconcile matching paths)
    if want_pull {
        for (rel, remote) in &remote_files {
            {
                let guard = db.lock().map_err(|_| anyhow::anyhow!("db poisoned"))?;
                ready(&guard, pair, stop)?;
            }
            let rel_pb = safe_rel_path(rel)?;
            let dest_dir = match rel_pb.parent() {
                Some(p) if !p.as_os_str().is_empty() => {
                    let dir = target.join(p);
                    if !dir.try_exists()? {
                        fs::create_dir_all(&dir)?;
                    }
                    let safe = safe_dir(&dir)?;
                    ensure!(safe.starts_with(&target), "Outside sync root");
                    safe
                }
                _ => target.clone(),
            };

            if let Some(local) = local_files.get(rel) {
                let remote_mod = remote.entry.modified_ms.unwrap_or(0);
                let same_size = local.size == remote.entry.size;
                let close_mtime = local.modified_ms.abs_diff(remote_mod) <= 2_000;
                let is_curr = {
                    let guard = db.lock().map_err(|_| anyhow::anyhow!("db poisoned"))?;
                    current(&guard, pair.id, &remote.entry, &dest_dir)?
                };
                if same_size && (close_mtime || is_curr) {
                    continue;
                }
                // Conflict resolution when both files differ
                match pair.conflict_policy.as_str() {
                    "Keep PC" => {
                        if want_push {
                            check_phone_storage_limit(
                                remote_free,
                                local.size,
                                transferred_bytes,
                                pair.max_mb,
                            )?;
                            let name = conflict_copy_name(&remote.entry.name, &|cand| {
                                let test_rel = rel
                                    .rsplit_once('/')
                                    .map(|(p, _)| format!("{p}/{cand}"))
                                    .unwrap_or_else(|| cand.to_string());
                                remote_files.contains_key(&test_rel)
                            })?;
                            backend
                                .upload_file(
                                    &pair.phone_root_id,
                                    remote.folder_id.as_deref(),
                                    &name,
                                    &local.full_path,
                                    stop,
                                )
                                .await?;
                            transferred_bytes += local.size;
                            report.uploaded_to_phone += 1;
                            report.conflicts_kept += 1;
                        }
                    }
                    "Keep newer" => {
                        if remote_mod > local.modified_ms {
                            check_pc_storage_limit(
                                &target,
                                remote.entry.size,
                                transferred_bytes,
                                pair.max_mb,
                            )?;
                            archive_local_file(&target, &rel_pb, &local.full_path, false)?;
                            report.archived_versions += 1;
                            let size = pull_remote_to_pc(
                                backend,
                                db,
                                pair,
                                &target,
                                remote,
                                &dest_dir,
                                &remote.entry.name,
                                rel,
                                stop,
                            )
                            .await?;
                            transferred_bytes += size;
                            report.copied_to_pc += 1;
                        } else if want_push {
                            check_phone_storage_limit(
                                remote_free,
                                local.size,
                                transferred_bytes,
                                pair.max_mb,
                            )?;
                            let name = conflict_copy_name(&remote.entry.name, &|cand| {
                                let test_rel = rel
                                    .rsplit_once('/')
                                    .map(|(p, _)| format!("{p}/{cand}"))
                                    .unwrap_or_else(|| cand.to_string());
                                remote_files.contains_key(&test_rel)
                            })?;
                            backend
                                .upload_file(
                                    &pair.phone_root_id,
                                    remote.folder_id.as_deref(),
                                    &name,
                                    &local.full_path,
                                    stop,
                                )
                                .await?;
                            transferred_bytes += local.size;
                            report.uploaded_to_phone += 1;
                        }
                    }
                    "Keep phone" => {
                        check_pc_storage_limit(
                            &target,
                            remote.entry.size,
                            transferred_bytes,
                            pair.max_mb,
                        )?;
                        archive_local_file(&target, &rel_pb, &local.full_path, false)?;
                        report.archived_versions += 1;
                        let size = pull_remote_to_pc(
                            backend,
                            db,
                            pair,
                            &target,
                            remote,
                            &dest_dir,
                            &remote.entry.name,
                            rel,
                            stop,
                        )
                        .await?;
                        transferred_bytes += size;
                        report.copied_to_pc += 1;
                    }
                    _ => {
                        // Default: Keep both without overwriting either file
                        let is_curr = {
                            let guard = db.lock().map_err(|_| anyhow::anyhow!("db poisoned"))?;
                            current(&guard, pair.id, &remote.entry, &dest_dir)?
                        };
                        if is_curr {
                            continue;
                        }
                        check_pc_storage_limit(
                            &target,
                            remote.entry.size,
                            transferred_bytes,
                            pair.max_mb,
                        )?;
                        let size = pull_remote_to_pc(
                            backend,
                            db,
                            pair,
                            &target,
                            remote,
                            &dest_dir,
                            &remote.entry.name,
                            rel,
                            stop,
                        )
                        .await?;
                        transferred_bytes += size;
                        report.copied_to_pc += 1;
                        report.conflicts_kept += 1;
                    }
                }
            } else {
                // Missing locally
                if pair.safe_delete && pair.direction == "Two-way" && baseline.contains_key(rel) {
                    continue;
                }
                check_pc_storage_limit(&target, remote.entry.size, transferred_bytes, pair.max_mb)?;
                let size = pull_remote_to_pc(
                    backend,
                    db,
                    pair,
                    &target,
                    remote,
                    &dest_dir,
                    &remote.entry.name,
                    rel,
                    stop,
                )
                .await?;
                transferred_bytes += size;
                report.copied_to_pc += 1;
            }
            events.send(AppEvent::Backup(report.summary(), false));
        }
    }

    // 3. Push local-only (or PC->Phone updated) files
    if want_push {
        for (rel, local) in &local_files {
            {
                let guard = db.lock().map_err(|_| anyhow::anyhow!("db poisoned"))?;
                ready(&guard, pair, stop)?;
            }
            let parent_id = ensure_remote_parent(backend, pair, rel, &mut folder_ids).await?;
            let file_name = local
                .full_path
                .file_name()
                .and_then(|s| s.to_str())
                .context("invalid local file name")?;
            if let Some(remote) = remote_files.get(rel) {
                if pair.direction == "Two-way" {
                    // Already reconciled during pass 2 above.
                    continue;
                }
                let remote_mod = remote.entry.modified_ms.unwrap_or(0);
                if local.size == remote.entry.size
                    && local.modified_ms.abs_diff(remote_mod) <= 2_000
                {
                    continue;
                }
                match pair.conflict_policy.as_str() {
                    "Keep phone" => continue,
                    "Keep newer" if remote_mod >= local.modified_ms => continue,
                    _ => {
                        check_phone_storage_limit(
                            remote_free,
                            local.size,
                            transferred_bytes,
                            pair.max_mb,
                        )?;
                        let upload_name = conflict_copy_name(file_name, &|cand| {
                            let test_rel = rel
                                .rsplit_once('/')
                                .map(|(p, _)| format!("{p}/{cand}"))
                                .unwrap_or_else(|| cand.to_string());
                            remote_files.contains_key(&test_rel)
                        })?;
                        backend
                            .upload_file(
                                &pair.phone_root_id,
                                parent_id.as_deref(),
                                &upload_name,
                                &local.full_path,
                                stop,
                            )
                            .await?;
                        transferred_bytes += local.size;
                        report.uploaded_to_phone += 1;
                        report.conflicts_kept += 1;
                    }
                }
            } else {
                check_phone_storage_limit(remote_free, local.size, transferred_bytes, pair.max_mb)?;
                backend
                    .upload_file(
                        &pair.phone_root_id,
                        parent_id.as_deref(),
                        file_name,
                        &local.full_path,
                        stop,
                    )
                    .await?;
                let guard = db.lock().map_err(|_| anyhow::anyhow!("db poisoned"))?;
                record_baseline(
                    &guard,
                    pair.id,
                    &format!("local:{rel}"),
                    local.modified_ms,
                    local.size,
                    rel,
                )?;
                transferred_bytes += local.size;
                report.uploaded_to_phone += 1;
            }
            events.send(AppEvent::Backup(report.summary(), false));
        }
    }

    Ok(report)
}

async fn backup(
    peer: Peer,
    hint: Option<Ipv4Addr>,
    base: PathBuf,
    pair: SyncPair,
    stop: Arc<AtomicBool>,
    events: Events,
) -> Result<SyncReport> {
    if pair.network_pref == "direct"
        && let Some(ip) = hint
        && classify_transport(ip) == TransportKind::LocalWifi
    {
        bail!(
            "Network preference is set to Direct Hotspot / Ethernet only (current link is Wi-Fi)"
        );
    }
    let db = std::sync::Mutex::new(storage::open_db(&base)?);
    let identity: Identity = storage::read_credential("identity")?.context("missing identity")?;
    let backend = QuicSyncBackend {
        identity,
        peer,
        hint,
    };
    run_sync_with_backend(&backend, &db, &pair, &stop, &events).await
}

pub fn start(
    runtime: &tokio::runtime::Runtime,
    peer: Peer,
    hint: Option<Ipv4Addr>,
    base: PathBuf,
    pair: SyncPair,
    events: Events,
) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    runtime.spawn(async move {
        let status = match backup(peer, hint, base, pair, flag, events.clone()).await {
            Ok(report) => format!("Sync complete · {}", report.summary()),
            Err(e) => format!("Sync stopped · {e}"),
        };
        events.send(AppEvent::Backup(status, true));
    });
    stop
}

#[test]
fn copies_versions_without_overwriting_and_rejects_traversal() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let folder = tmp.path();
    fs::write(folder.join("original.txt"), b"keep me")?;
    let src = folder.join("staged");
    fs::write(&src, b"incoming")?;
    let dest = publish(&src, folder, "original.txt")?;
    assert_eq!(fs::read(&dest)?, b"incoming");
    assert_eq!(fs::read(folder.join("original.txt"))?, b"keep me");
    assert!(publish(&src, folder, "../other").is_err());
    assert!(publish(&src, folder, "C:stream").is_err());
    let db = storage::open_db(folder)?;
    let mut entry = RemoteEntry {
        id: "abc".into(),
        name: "original.txt".into(),
        is_dir: false,
        size: 8,
        modified_ms: Some(123),
    };
    db.execute(
        "INSERT INTO backup VALUES(1,'abc',123,8,?1)",
        [dest.file_name().unwrap().to_string_lossy()],
    )?;
    assert!(current(&db, 1, &entry, folder)?);
    entry.modified_ms = Some(124);
    assert!(!current(&db, 1, &entry, folder)?);
    Ok(())
}

#[cfg(test)]
struct LocalMockBackend {
    phone_root: PathBuf,
    revoked: AtomicBool,
}

#[cfg(test)]
impl SyncPeerBackend for LocalMockBackend {
    fn list_folder<'a>(
        &'a self,
        root_id: &'a str,
        folder_id: Option<&'a str>,
    ) -> BoxFut<'a, Result<nexrelay_protocol::FolderListing>> {
        let root_id = root_id.to_string();
        let folder = folder_id.map(str::to_string);
        Box::pin(async move {
            ensure!(
                !self.revoked.load(Ordering::Relaxed),
                "Phone permission revoked"
            );
            let base = match &folder {
                Some(rel) => self.phone_root.join(rel),
                None => self.phone_root.clone(),
            };
            let mut entries = Vec::new();
            for item in fs::read_dir(&base)? {
                let item = item?;
                let meta = item.metadata()?;
                let name = item.file_name().to_string_lossy().to_string();
                let id = match &folder {
                    Some(rel) => format!("{rel}/{name}"),
                    None => name.clone(),
                };
                entries.push(RemoteEntry {
                    id,
                    name,
                    is_dir: meta.is_dir(),
                    size: if meta.is_file() { meta.len() } else { 0 },
                    modified_ms: Some(mtime_ms(&meta)),
                });
            }
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(nexrelay_protocol::FolderListing {
                root_id,
                folder_id: folder,
                entries,
                free_bytes: Some(1024 * 1024 * 1024),
                total_bytes: Some(4 * 1024 * 1024 * 1024),
            })
        })
    }

    fn pull_file<'a>(
        &'a self,
        _root_id: &'a str,
        file_id: &'a str,
        destination: &'a Path,
        stop: &'a AtomicBool,
    ) -> BoxFut<'a, Result<u64>> {
        let file_id = file_id.to_string();
        Box::pin(async move {
            ensure!(!stop.load(Ordering::Relaxed), "Paused");
            ensure!(
                !self.revoked.load(Ordering::Relaxed),
                "Phone permission revoked"
            );
            let src = self.phone_root.join(&file_id);
            fs::copy(&src, destination)?;
            Ok(fs::metadata(destination)?.len())
        })
    }

    fn create_folder<'a>(
        &'a self,
        _root_id: &'a str,
        folder_id: Option<&'a str>,
        name: &'a str,
    ) -> BoxFut<'a, Result<()>> {
        let folder = folder_id.map(str::to_string);
        let name = name.to_string();
        Box::pin(async move {
            ensure!(
                !self.revoked.load(Ordering::Relaxed),
                "Phone permission revoked"
            );
            let base = match folder {
                Some(rel) => self.phone_root.join(rel),
                None => self.phone_root.clone(),
            };
            fs::create_dir_all(base.join(name))?;
            Ok(())
        })
    }

    fn upload_file<'a>(
        &'a self,
        _root_id: &'a str,
        folder_id: Option<&'a str>,
        name: &'a str,
        source: &'a Path,
        stop: &'a AtomicBool,
    ) -> BoxFut<'a, Result<()>> {
        let folder = folder_id.map(str::to_string);
        let name = name.to_string();
        Box::pin(async move {
            ensure!(!stop.load(Ordering::Relaxed), "Paused");
            ensure!(
                !self.revoked.load(Ordering::Relaxed),
                "Phone permission revoked"
            );
            let base = match folder {
                Some(rel) => self.phone_root.join(rel),
                None => self.phone_root.clone(),
            };
            fs::copy(source, base.join(name))?;
            Ok(())
        })
    }
}

#[tokio::test]
async fn two_way_sync_conflicts_exclusions_versions_and_revocation() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db_dir = tmp.path().join("db");
    let pc_dir = tmp.path().join("pc_sync");
    let phone_dir = tmp.path().join("phone_root");
    fs::create_dir_all(&db_dir)?;
    fs::create_dir_all(&pc_dir)?;
    fs::create_dir_all(phone_dir.join("sub"))?;

    let db = std::sync::Mutex::new(storage::open_db(&db_dir)?);
    {
        let guard = db.lock().unwrap();
        storage::insert_sync_pair_with_options(
            &guard,
            pc_dir.to_str().unwrap(),
            "root1",
            "Camera",
            "Two-way",
            "Keep both",
            "*.tmp, *.bak",
            10,
            "any",
            true,
        )?;
    }
    let pair = {
        let guard = db.lock().unwrap();
        storage::list_sync_pairs(&guard)?[0].clone()
    };

    fs::write(phone_dir.join("sub/shot.png"), b"phone-shot")?;
    fs::write(phone_dir.join("skip.tmp"), b"ignored-temp")?;
    fs::create_dir_all(pc_dir.join("pc_notes"))?;
    fs::write(pc_dir.join("pc_notes/todo.txt"), b"upload-from-pc")?;
    fs::write(pc_dir.join("shared.txt"), b"pc-version")?;
    fs::write(phone_dir.join("shared.txt"), b"phone-version-different-len")?;

    let backend = LocalMockBackend {
        phone_root: phone_dir.clone(),
        revoked: AtomicBool::new(false),
    };
    let (tx, _rx) = std::sync::mpsc::channel();
    let events = Events(tx, eframe::egui::Context::default());
    let stop = AtomicBool::new(false);

    let report = run_sync_with_backend(&backend, &db, &pair, &stop, &events).await?;
    assert_eq!(report.copied_to_pc, 2); // sub/shot.png + conflict copy of shared.txt
    assert_eq!(report.uploaded_to_phone, 1); // pc_notes/todo.txt uploaded to phone
    assert_eq!(report.conflicts_kept, 1);
    assert_eq!(
        fs::read(phone_dir.join("pc_notes/todo.txt"))?,
        b"upload-from-pc"
    );
    assert!(pc_dir.join("sub/shot.png").is_file());
    assert!(!pc_dir.join("skip.tmp").exists());
    // Default Keep both preserved both PC original and phone copy!
    assert_eq!(fs::read(pc_dir.join("shared.txt"))?, b"pc-version");
    assert_eq!(
        fs::read(pc_dir.join("shared (1).txt"))?,
        b"phone-version-different-len"
    );

    // Safe deletion: removing sub/shot.png from phone moves PC copy into .nexrelay-versions/.trash & restores cleanly.
    fs::remove_file(phone_dir.join("sub/shot.png"))?;
    let report2 = run_sync_with_backend(&backend, &db, &pair, &stop, &events).await?;
    assert_eq!(report2.trashed, 1);
    assert!(!pc_dir.join("sub/shot.png").exists());
    let versions = list_versions(&pc_dir)?;
    assert_eq!(versions.len(), 1);
    assert!(versions[0].is_trash);
    let restored = restore_version(&pc_dir, &versions[0].archived_rel)?;
    assert_eq!(fs::read(&restored)?, b"phone-shot");

    // Permission loss aborts sync cleanly without altering remaining files.
    backend.revoked.store(true, Ordering::Relaxed);
    assert!(
        run_sync_with_backend(&backend, &db, &pair, &stop, &events)
            .await
            .is_err()
    );
    Ok(())
}
