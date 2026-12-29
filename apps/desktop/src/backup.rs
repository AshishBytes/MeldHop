//! Incremental folder sync with conflict preservation, version archiving, exclusions, and safe deletion.
use crate::{
    net::{AppEvent, Events, TransportKind, classify_transport},
    storage::{self, SyncPair},
};
use anyhow::{Context, Result, bail, ensure};
use meldhop_protocol::{Peer, RemoteEntry, Share, sanitize_local_filename};
use meldhop_transfer::sha256_file_hex;
use meldhop_transfer::trusted::{self, Identity};
use rusqlite::{Connection, params};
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

const VERSIONS_DIR: &str = ".meldhop-versions";
const LEGACY_VERSIONS_DIR: &str = ".nexrelay-versions";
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
        let modern = profile.join("Pictures").join("MeldHop Sync");
        let legacy = profile.join("Pictures").join("NexRelay Sync");
        if !modern.exists() && legacy.exists() {
            return legacy;
        }
        return modern;
    }
    PathBuf::from("MeldHop Sync")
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
    if normalized
        .split('/')
        .any(|p| p.starts_with(".meldhop-stage-") || p.starts_with(".nexrelay-stage-"))
        || normalized == VERSIONS_DIR
        || normalized.starts_with(&format!("{VERSIONS_DIR}/"))
        || normalized.split('/').any(|seg| seg == VERSIONS_DIR)
        || normalized == LEGACY_VERSIONS_DIR
        || normalized.starts_with(&format!("{LEGACY_VERSIONS_DIR}/"))
        || normalized.split('/').any(|seg| seg == LEGACY_VERSIONS_DIR)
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

// Never infer content identity from legacy timestamps or provider IDs.
#[derive(Debug, PartialEq)]
struct Baseline {
    pc: String,
    phone: String,
}

fn baselines(db: &Connection, pair: i64) -> Result<HashMap<String, Baseline>> {
    let mut stmt = db.prepare("SELECT rel,pc,phone FROM sync_content WHERE pair=?1")?;
    let rows = stmt.query_map([pair], |r| {
        Ok((
            r.get(0)?,
            Baseline {
                pc: r.get(1)?,
                phone: r.get(2)?,
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn checkpoint(db: &Connection, pair: i64, rel: &str, pc: &str, phone: &str) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO sync_content(pair,rel,pc,phone) VALUES(?1,?2,?3,?4)",
        params![pair, rel, pc, phone],
    )?;
    Ok(())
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
    fn digest<'a>(&'a self, root: &'a str, id: &'a str) -> BoxFut<'a, Result<String>>;
    fn list_folder<'a>(
        &'a self,
        root_id: &'a str,
        folder_id: Option<&'a str>,
    ) -> BoxFut<'a, Result<meldhop_protocol::FolderListing>>;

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
    fn digest<'a>(&'a self, root: &'a str, id: &'a str) -> BoxFut<'a, Result<String>> {
        Box::pin(async move {
            let digest: String = trusted::query(
                &self.identity,
                &self.peer,
                self.hint,
                &Share::FileDigest {
                    root_id: root.into(),
                    file_id: id.into(),
                },
            )
            .await?;
            ensure!(
                digest.len() == 64 && digest.bytes().all(|c| c.is_ascii_hexdigit()),
                "Invalid phone digest"
            );
            Ok(digest)
        })
    }

    fn list_folder<'a>(
        &'a self,
        root_id: &'a str,
        folder_id: Option<&'a str>,
    ) -> BoxFut<'a, Result<meldhop_protocol::FolderListing>> {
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
    let mut seen_paths = HashSet::new();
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
            ensure!(
                seen_paths.insert(rel_path.to_lowercase()),
                "Ambiguous phone filenames on Windows"
            );
            if entry.is_dir {
                folder_ids.insert(rel_path.clone(), Some(entry.id.clone()));
                stack.push((Some(entry.id), rel_path, depth + 1));
            } else {
                files.insert(rel_path.clone(), RemoteIndexedEntry { entry });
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

#[derive(Debug, PartialEq)]
enum Decision {
    Skip,
    Pull,
    Push,
    PreserveBoth,
    ArchiveAndPull,
    Trash,
}

fn decide(
    pair: &SyncPair,
    old: Option<&Baseline>,
    pc: &str,
    phone: &str,
    pc_time: u64,
    phone_time: u64,
) -> Decision {
    use Decision::*;
    let pull = pair.direction != "PC -> Phone";
    let push = pair.direction != "Phone -> PC";
    if pc == phone || old.is_some_and(|v| v.pc == pc && v.phone == phone) {
        return Skip;
    }
    if phone.is_empty() {
        if pull && pair.safe_delete && old.is_some_and(|v| v.pc == pc && v.phone == pc) {
            return Trash;
        }
        return if push { Push } else { Skip };
    }
    if pc.is_empty() {
        let deleted =
            push && pair.safe_delete && old.is_some_and(|v| v.pc == phone && v.phone == phone);
        return if pull && !deleted { Pull } else { Skip };
    }
    // Only a common ancestor proves the destination is safe to replace.
    if let Some(v) = old.filter(|v| v.pc == v.phone) {
        if pc == v.pc && pull {
            return ArchiveAndPull;
        }
        if phone == v.phone && push {
            return Push;
        }
    }
    match pair.conflict_policy.as_str() {
        "Keep phone" => {
            if pull {
                ArchiveAndPull
            } else {
                Skip
            }
        }
        "Keep PC" => {
            if push {
                Push
            } else {
                Skip
            }
        }
        "Keep newer" | "keep_newer" if phone_time > pc_time && pc_time != 0 => {
            if pull {
                ArchiveAndPull
            } else {
                Skip
            }
        }
        "Keep newer" | "keep_newer" if pc_time > phone_time && phone_time != 0 => {
            if push {
                Push
            } else {
                Skip
            }
        }
        _ if pull => PreserveBoth,
        _ => Push,
    }
}

// Record the chosen sibling before publication. On a lost acknowledgement
// the next scan can verify that exact copy without generating another name.
fn pending_copy(
    db: &Connection,
    pair: i64,
    rel: &str,
    record: &Baseline,
    sibling: &str,
    upload: bool,
) -> Result<()> {
    db.execute("INSERT OR REPLACE INTO sync_pending(pair,rel,pc,phone,sibling,upload) VALUES(?1,?2,?3,?4,?5,?6)",
        params![pair,rel,record.pc,record.phone,sibling,upload])?;
    Ok(())
}

async fn recover_copies(
    backend: &dyn SyncPeerBackend,
    db: &std::sync::Mutex<Connection>,
    pair: &SyncPair,
    stop: &AtomicBool,
    local: &BTreeMap<String, LocalIndexedFile>,
    remote: &BTreeMap<String, RemoteIndexedEntry>,
) -> Result<()> {
    let lock = || db.lock().map_err(|_| anyhow::anyhow!("db poisoned"));
    let pending = {
        let guard = lock()?;
        let mut stmt =
            guard.prepare("SELECT rel,pc,phone,sibling,upload FROM sync_pending WHERE pair=?1")?;
        stmt.query_map([pair.id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                Baseline {
                    pc: r.get(1)?,
                    phone: r.get(2)?,
                },
                r.get::<_, String>(3)?,
                r.get::<_, bool>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (rel, original, path, upload) in pending {
        {
            let guard = lock()?;
            ready(&guard, pair, stop)?;
        }
        let confirmed = if upload {
            if let Some(entry) = remote.get(&path) {
                backend.digest(&pair.phone_root_id, &entry.entry.id).await? == original.pc
            } else {
                false
            }
        } else if let Some(entry) = local.get(&path) {
            sha256_file_hex(&entry.full_path)? == original.phone
        } else {
            false
        };
        let mut guard = lock()?;
        ready(&guard, pair, stop)?;
        let tx = guard.transaction()?;
        if confirmed {
            checkpoint(&tx, pair.id, &rel, &original.pc, &original.phone)?;
            let (pc, phone) = if upload {
                ("", original.pc.as_str())
            } else {
                (original.phone.as_str(), "")
            };
            checkpoint(&tx, pair.id, &path, pc, phone)?;
        }
        tx.execute(
            "DELETE FROM sync_pending WHERE pair=?1 AND rel=?2",
            params![pair.id, rel],
        )?;
        tx.commit()?;
    }
    Ok(())
}

async fn run_sync_with_backend(
    backend: &dyn SyncPeerBackend,
    db: &std::sync::Mutex<Connection>,
    pair: &SyncPair,
    stop: &AtomicBool,
    events: &Events,
) -> Result<SyncReport> {
    let lock = || db.lock().map_err(|_| anyhow::anyhow!("db poisoned"));
    let check = || {
        let guard = lock()?;
        ready(&guard, pair, stop)
    };
    check()?;
    ensure!(
        matches!(
            pair.direction.as_str(),
            "Two-way" | "Phone -> PC" | "PC -> Phone"
        ),
        "Invalid sync direction"
    );
    let target = safe_dir(Path::new(&pair.pc_folder))?;
    let (remote, mut folders, free) = walk_remote_tree(backend, db, pair, stop).await?;
    let local = walk_local_tree(&target, pair)?;
    // Never interpret a case-only difference on Windows as a deletion.
    let by_case: HashSet<_> = local.keys().map(|p| p.to_lowercase()).collect();
    ensure!(
        remote
            .keys()
            .all(|p| local.contains_key(p) || !by_case.contains(&p.to_lowercase())),
        "Resolve case-only path differences before syncing"
    );
    recover_copies(backend, db, pair, stop, &local, &remote).await?;
    let baseline = {
        let guard = lock()?;
        baselines(&guard, pair.id)?
    };
    let mut report = SyncReport::default();
    let mut total = 0;
    let mut paths = std::collections::BTreeSet::new();
    paths.extend(local.keys());
    paths.extend(remote.keys());
    let mut reserved = HashSet::new();
    for rel in paths {
        check()?;
        let l = local.get(rel);
        let r = remote.get(rel);
        let pc = l
            .map(|x| sha256_file_hex(&x.full_path))
            .transpose()?
            .unwrap_or_default();
        let phone = if let Some(x) = r {
            backend.digest(&pair.phone_root_id, &x.entry.id).await?
        } else {
            String::new()
        };
        check()?;
        let old = baseline.get(rel);
        let decision = decide(
            pair,
            old,
            &pc,
            &phone,
            l.map_or(0, |x| x.modified_ms),
            r.and_then(|x| x.entry.modified_ms).unwrap_or_default(),
        );
        let rel_path = safe_rel_path(rel)?;
        let mut record = Baseline {
            pc: pc.clone(),
            phone: phone.clone(),
        };
        let mut artifact = None;
        match decision {
            Decision::Skip => {
                if pc != phone || old == Some(&record) {
                    continue;
                }
            }
            Decision::Trash => {
                let local = &l.context("Missing local file")?.full_path;
                ensure!(
                    sha256_file_hex(local)? == pc,
                    "Local file changed during scan"
                );
                archive_local_file(&target, &rel_path, local, true)?;
                let guard = lock()?;
                guard.execute(
                    "DELETE FROM sync_content WHERE pair=?1 AND rel=?2",
                    params![pair.id, rel],
                )?;
                report.trashed += 1;
                continue;
            }
            Decision::Pull | Decision::ArchiveAndPull | Decision::PreserveBoth => {
                let entry = &r.context("Missing remote file")?.entry;
                check_pc_storage_limit(&target, entry.size, total, pair.max_mb)?;
                let parent = target.join(rel_path.parent().unwrap_or(Path::new("")));
                fs::create_dir_all(&parent)?;
                let dir = safe_dir(&parent)?;
                ensure!(dir.starts_with(&target), "Outside sync root");
                let stage = tempfile::Builder::new()
                    .prefix(".meldhop-stage-")
                    .tempdir_in(&dir)?;
                let incoming = stage.path().join("incoming");
                let size = backend
                    .pull_file(&pair.phone_root_id, &entry.id, &incoming, stop)
                    .await?;
                ensure!(
                    (size == entry.size || entry.size == 0) && sha256_file_hex(&incoming)? == phone,
                    "Remote file changed during pull"
                );
                check_pc_storage_limit(&target, 0, total + size, pair.max_mb)?;
                check()?;
                ensure!(safe_dir(&dir)? == dir, "Destination changed");
                let mut archived = None;
                if decision == Decision::ArchiveAndPull {
                    let local = &l.context("Missing local file")?.full_path;
                    ensure!(
                        sha256_file_hex(local)? == pc,
                        "Local file changed during pull"
                    );
                    archived = Some(archive_local_file(&target, &rel_path, local, false)?);
                    report.archived_versions += 1;
                }
                let mut dest_name = entry.name.clone();
                if decision == Decision::PreserveBoth {
                    let stem = rel_path.file_stem().unwrap_or_default().to_string_lossy();
                    let ext = rel_path
                        .extension()
                        .map(|e| format!(".{}", e.to_string_lossy()))
                        .unwrap_or_default();
                    let (name, path) = (1..10000)
                        .find_map(|i| {
                            let name = format!("{stem} ({i}){ext}");
                            let path = rel_path
                                .with_file_name(&name)
                                .to_string_lossy()
                                .replace('\\', "/");
                            (!remote.contains_key(&path) && !dir.join(&name).exists())
                                .then_some((name, path))
                        })
                        .context("No available conflict name")?;
                    let guard = lock()?;
                    ready(&guard, pair, stop)?;
                    pending_copy(&guard, pair.id, rel, &record, &path, false)?;
                    dest_name = name;
                }
                let dest = match publish(&incoming, &dir, &dest_name) {
                    Ok(dest) => dest,
                    Err(err) => {
                        if let Some(path) = archived {
                            let _ = publish(&path, &dir, &entry.name);
                        }
                        return Err(err);
                    }
                };
                if dest == target.join(&rel_path) {
                    record.pc.clone_from(&phone);
                } else {
                    let copy = dest
                        .strip_prefix(&target)?
                        .to_string_lossy()
                        .replace('\\', "/");
                    artifact = Some((copy, phone.clone(), String::new()));
                    report.conflicts_kept += 1;
                }
                total += size;
                report.copied_to_pc += 1;
            }
            Decision::Push => {
                let local = l.context("Missing local file")?;
                check_phone_storage_limit(free, local.size, total, pair.max_mb)?;
                let name = rel_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .context("Invalid name")?;
                let parent = ensure_remote_parent(backend, pair, rel, &mut folders).await?;
                let sibling = |name: &str| {
                    rel.rsplit_once('/').map_or_else(
                        || name.to_string(),
                        |(prefix, _)| format!("{prefix}/{name}"),
                    )
                };
                let upload = if r.is_some() {
                    // SAF only permits no-clobber publication. Retain the PC version under a sibling name.
                    conflict_copy_name(name, &|candidate| {
                        let path = sibling(candidate);
                        remote.contains_key(&path)
                            || target.join(&path).exists()
                            || reserved.contains(&path)
                    })?
                } else {
                    name.to_string()
                };
                if r.is_some() {
                    let guard = lock()?;
                    ready(&guard, pair, stop)?;
                    pending_copy(&guard, pair.id, rel, &record, &sibling(&upload), true)?;
                }
                check()?;
                backend
                    .upload_file(
                        &pair.phone_root_id,
                        parent.as_deref(),
                        &upload,
                        &local.full_path,
                        stop,
                    )
                    .await?;
                check()?;
                let listing = backend
                    .list_folder(&pair.phone_root_id, parent.as_deref())
                    .await?;
                let added = listing
                    .entries
                    .iter()
                    .find(|x| x.name == upload && !x.is_dir)
                    .context("Upload name changed")?;
                ensure!(
                    backend.digest(&pair.phone_root_id, &added.id).await? == pc,
                    "Uploaded content differs"
                );
                if r.is_none() {
                    record.phone.clone_from(&pc);
                } else {
                    let path = sibling(&upload);
                    reserved.insert(path.clone());
                    artifact = Some((path, String::new(), pc.clone()));
                    report.conflicts_kept += 1;
                }
                total += local.size;
                report.uploaded_to_phone += 1;
            }
        }
        let mut guard = lock()?;
        ready(&guard, pair, stop)?;
        let tx = guard.transaction()?;
        checkpoint(&tx, pair.id, rel, &record.pc, &record.phone)?;
        if let Some((path, left, right)) = artifact {
            checkpoint(&tx, pair.id, &path, &left, &right)?;
            tx.execute(
                "DELETE FROM sync_pending WHERE pair=?1 AND rel=?2",
                params![pair.id, rel],
            )?;
        }
        tx.commit()?;
        events.send(AppEvent::Backup(report.summary(), false));
    }
    Ok(report)
}

pub fn can_sync(
    pair: &SyncPair,
    caps: &meldhop_protocol::Features,
    network: Option<&TransportKind>,
) -> bool {
    !pair.paused
        && !pair.phone_root_id.is_empty()
        && caps.browse
        && caps.sync_v2
        && caps.sync_digest
        && (pair.direction == "Phone -> PC" || caps.browse_write)
        && (pair.network_pref != "direct"
            || matches!(
                network,
                Some(TransportKind::Hotspot | TransportKind::LocalNetwork)
            ))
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
        && hint.is_none_or(|ip| classify_transport(ip) == TransportKind::LocalWifi)
    {
        bail!(
            "Network preference is set to Direct Hotspot / Ethernet only (current link is Wi-Fi)"
        );
    }
    let db = std::sync::Mutex::new(storage::open_db(&base)?);
    let identity: Identity = storage::read_credential("identity")?.context("missing identity")?;
    let caps: meldhop_protocol::Features =
        trusted::query(&identity, &peer, hint, &Share::Capabilities).await?;
    ensure!(
        can_sync(&pair, &caps, hint.map(classify_transport).as_ref()),
        "Phone sync permissions unavailable or peer needs an update"
    );
    let (roots, addr) = trusted::list_roots(&identity, &peer, hint).await?;
    let std::net::SocketAddr::V4(addr) = addr else {
        bail!("IPv4 required")
    };
    let hint = Some(*addr.ip());
    ensure!(
        can_sync(&pair, &caps, Some(&classify_transport(*addr.ip()))),
        "Network preference changed"
    );
    ensure!(
        roots.iter().any(|root| root.id == pair.phone_root_id
            && (pair.direction == "Phone -> PC" || root.writable)),
        "Grant access to this folder on the phone"
    );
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
    checkpoint(&db, 1, "original.txt", "a", "b")?;
    assert_eq!(baselines(&db, 1)?["original.txt"].phone, "b");
    assert!(baselines(&db, 2)?.is_empty());
    Ok(())
}

#[cfg(test)]
struct LocalMockBackend {
    phone_root: PathBuf,
    revoked: AtomicBool,
    lose_receipt: AtomicBool,
}

#[cfg(test)]
impl SyncPeerBackend for LocalMockBackend {
    fn digest<'a>(&'a self, _: &'a str, id: &'a str) -> BoxFut<'a, Result<String>> {
        Box::pin(async move { sha256_file_hex(&self.phone_root.join(id)) })
    }
    fn list_folder<'a>(
        &'a self,
        root_id: &'a str,
        folder_id: Option<&'a str>,
    ) -> BoxFut<'a, Result<meldhop_protocol::FolderListing>> {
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
            Ok(meldhop_protocol::FolderListing {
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
            ensure!(
                !self.lose_receipt.swap(false, Ordering::Relaxed),
                "Lost receipt"
            );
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
        lose_receipt: AtomicBool::new(false),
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

    let second = run_sync_with_backend(&backend, &db, &pair, &stop, &events).await?;
    assert_eq!((second.copied_to_pc, second.uploaded_to_phone), (0, 0));
    assert!(!phone_dir.join("shared (1).txt").exists());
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

#[tokio::test]
async fn equal_size_edits_conflicts_restart_and_permissions() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let pc = tmp.path().join("pc");
    let phone = tmp.path().join("phone");
    fs::create_dir(&pc)?;
    fs::create_dir(&phone)?;
    let path = pc.join("same.txt");
    let other = phone.join("same.txt");
    fs::write(&path, b"base")?;
    fs::write(&other, b"base")?;
    let conn = storage::open_db(tmp.path())?;
    storage::insert_sync_pair_with_options(
        &conn,
        pc.to_str().unwrap(),
        "root",
        "files",
        "Two-way",
        "Keep both",
        "",
        10,
        "any",
        true,
    )?;
    let mut pair = storage::list_sync_pairs(&conn)?.remove(0);
    let mut caps = meldhop_protocol::Features {
        browse: true,
        sync_v2: true,
        sync_digest: true,
        ..Default::default()
    };
    assert!(!can_sync(&pair, &caps, None));
    caps.browse_write = true;
    assert!(can_sync(&pair, &caps, None));
    pair.network_pref = "direct".into();
    assert!(!can_sync(&pair, &caps, Some(&TransportKind::LocalWifi)));
    assert!(!can_sync(&pair, &caps, None));
    assert!(can_sync(&pair, &caps, Some(&TransportKind::Hotspot)));
    pair.paused = true;
    assert!(!can_sync(&pair, &caps, Some(&TransportKind::Hotspot)));
    pair.paused = false;
    let backend = LocalMockBackend {
        phone_root: phone.clone(),
        revoked: AtomicBool::new(false),
        lose_receipt: AtomicBool::new(false),
    };
    let events = Events(
        std::sync::mpsc::channel().0,
        eframe::egui::Context::default(),
    );
    let stop = AtomicBool::new(false);
    let db = std::sync::Mutex::new(conn);
    run_sync_with_backend(&backend, &db, &pair, &stop, &events).await?;
    let timestamp = fs::metadata(&other)?.modified()?;
    fs::write(&other, b"edit")?;
    fs::File::options()
        .write(true)
        .open(&other)?
        .set_modified(timestamp)?;
    run_sync_with_backend(&backend, &db, &pair, &stop, &events).await?;
    assert_eq!(fs::read(&path)?, b"edit");
    fs::write(&path, b"mine")?;
    fs::write(&other, b"them")?;
    run_sync_with_backend(&backend, &db, &pair, &stop, &events).await?;
    assert_eq!(fs::read(&path)?, b"mine");
    assert_eq!(fs::read(pc.join("same (1).txt"))?, b"them");
    drop(db);
    let db = std::sync::Mutex::new(storage::open_db(tmp.path())?);
    let report = run_sync_with_backend(&backend, &db, &pair, &stop, &events).await?;
    assert_eq!((report.copied_to_pc, report.uploaded_to_phone), (0, 0));
    fs::write(&path, b"next")?;
    fs::remove_file(&other)?;
    let report = run_sync_with_backend(&backend, &db, &pair, &stop, &events).await?;
    assert_eq!(report.trashed, 0);
    assert_eq!(fs::read(&other)?, b"next");
    fs::write(&path, b"more")?;
    backend.lose_receipt.store(true, Ordering::Relaxed);
    assert!(
        run_sync_with_backend(&backend, &db, &pair, &stop, &events)
            .await
            .is_err()
    );
    drop(db);
    let db = std::sync::Mutex::new(storage::open_db(tmp.path())?);
    assert_eq!(fs::read(phone.join("same (conflict 1).txt"))?, b"more");
    assert_eq!(
        run_sync_with_backend(&backend, &db, &pair, &stop, &events)
            .await?
            .uploaded_to_phone,
        0
    );
    Ok(())
}
