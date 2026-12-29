//! Local picker grants and containment-checked two-way file operations.
//! Wire identifiers are database tokens, never relative paths.
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use meldhop_protocol::{FolderListing, RemoteEntry, RemoteRoot, sanitize_local_filename};
use rusqlite::{Connection, params};

fn regular(path: &Path) -> Result<fs::Metadata> {
    let m = fs::symlink_metadata(path)?;
    ensure!(
        m.file_attributes() & 0x400 == 0 && (m.is_file() || m.is_dir()),
        "Reparse points and special files are excluded"
    );
    Ok(m)
}

fn label(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Shared drive".into())
}

fn entry_from_path(id: String, path: &Path, m: &fs::Metadata) -> RemoteEntry {
    RemoteEntry {
        id,
        name: label(path),
        is_dir: m.is_dir(),
        size: if m.is_dir() { 0 } else { m.len() },
        modified_ms: m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|v| v.as_millis() as u64),
    }
}

pub fn grant(db: &Connection, path: &Path) -> Result<()> {
    grant_with_mode(db, path, false)
}

pub fn grant_with_mode(db: &Connection, path: &Path, writable: bool) -> Result<()> {
    ensure!(regular(path)?.is_dir(), "Choose a local folder");
    let canonical = path.canonicalize()?;
    ensure!(
        !canonical.to_string_lossy().starts_with(r"\\?\UNC\"),
        "Network shares are unsupported"
    );
    db.execute(
        "INSERT INTO shared_roots(id, path, writable)
         VALUES(lower(hex(randomblob(16))), ?1, ?2)
         ON CONFLICT(path) DO UPDATE SET writable = excluded.writable",
        params![
            canonical.to_str().context("unsupported path")?,
            i64::from(writable)
        ],
    )?;
    Ok(())
}

pub fn set_writable(db: &Connection, root: &str, writable: bool) -> Result<()> {
    db.execute(
        "UPDATE shared_roots SET writable = ?1 WHERE id = ?2",
        params![i64::from(writable), root],
    )?;
    Ok(())
}

pub fn is_writable(db: &Connection, root: &str) -> Result<bool> {
    let w: i64 = db
        .query_row(
            "SELECT writable FROM shared_roots WHERE id = ?1",
            [root],
            |r| r.get(0),
        )
        .context("Folder access revoked")?;
    Ok(w != 0)
}

pub fn revoke(db: &Connection, root: &str) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    tx.execute("DELETE FROM shared_roots WHERE id=?1", [root])?;
    tx.execute("DELETE FROM root_nodes WHERE root=?1", [root])?;
    tx.commit()?;
    Ok(())
}

pub fn roots(db: &Connection) -> Result<Vec<RemoteRoot>> {
    let mut stmt = db.prepare("SELECT id, path, writable FROM shared_roots ORDER BY path")?;
    Ok(stmt
        .query_map([], |r| {
            Ok(RemoteRoot {
                id: r.get(0)?,
                name: label(Path::new(&r.get::<_, String>(1)?)),
                writable: r.get::<_, i64>(2).unwrap_or(0) != 0,
            })
        })?
        .collect::<Result<_, _>>()?)
}

pub fn resolve(db: &Connection, root: &str, node: Option<&str>) -> Result<PathBuf> {
    let base = PathBuf::from(
        db.query_row("SELECT path FROM shared_roots WHERE id=?1", [root], |r| {
            r.get::<_, String>(0)
        })
        .context("Folder access revoked")?,
    );
    ensure!(
        regular(&base)?.is_dir() && base.canonicalize()? == base,
        "Shared root changed"
    );
    let Some(id) = node else { return Ok(base) };
    let path = PathBuf::from(
        db.query_row(
            "SELECT path FROM root_nodes WHERE root=?1 AND id=?2",
            [root, id],
            |r| r.get::<_, String>(0),
        )
        .context("Unknown file")?,
    );
    let mut current = base.clone();
    for component in path.strip_prefix(&base)?.components() {
        ensure!(
            matches!(component, std::path::Component::Normal(_)),
            "Invalid node"
        );
        current.push(component);
        regular(&current)?;
    }
    ensure!(
        path.canonicalize()? == current && current.starts_with(base),
        "Folder boundary changed"
    );
    Ok(current)
}

fn require_writable_root(db: &Connection, root: &str) -> Result<PathBuf> {
    ensure!(
        crate::storage::read_peer_permissions(db)?.allow_browse_write,
        "Write permission is disabled for this device"
    );
    ensure!(is_writable(db, root)?, "Shared folder is read-only");
    resolve(db, root, None)
}

fn upsert_node(db: &Connection, root: &str, path: &Path) -> Result<String> {
    let local = path.to_str().context("unsupported path")?;
    db.execute(
        "INSERT OR IGNORE INTO root_nodes(id, root, path) VALUES(lower(hex(randomblob(16))), ?1, ?2)",
        params![root, local],
    )?;
    Ok(db.query_row(
        "SELECT id FROM root_nodes WHERE root=?1 AND path=?2",
        params![root, local],
        |r| r.get(0),
    )?)
}

pub fn unique_child_path(parent: &Path, raw_name: &str) -> PathBuf {
    let safe = sanitize_local_filename(raw_name);
    let direct = parent.join(&safe);
    if !direct.exists() {
        return direct;
    }
    let p = Path::new(&safe);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(&safe);
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
    for idx in 2..=9999 {
        let candidate = if ext.is_empty() {
            format!("{stem} ({idx})")
        } else {
            format!("{stem} ({idx}).{ext}")
        };
        let path = parent.join(candidate);
        if !path.exists() {
            return path;
        }
    }
    parent.join(format!("{}-{}", std::process::id(), safe))
}

pub fn create_folder(
    db: &Connection,
    root: &str,
    folder_id: Option<&str>,
    name: &str,
) -> Result<RemoteEntry> {
    let base = require_writable_root(db, root)?;
    let parent = resolve(db, root, folder_id)?;
    ensure!(regular(&parent)?.is_dir(), "Target is not a folder");
    let safe = sanitize_local_filename(name);
    ensure!(safe == name.trim(), "Invalid folder name");
    let dest = parent.join(&safe);
    ensure!(
        dest.starts_with(&base) && !dest.try_exists()?,
        "Folder already exists or invalid"
    );
    fs::create_dir(&dest)?;
    let canonical = dest.canonicalize()?;
    ensure!(canonical.starts_with(&base), "Folder boundary violation");
    let meta = regular(&canonical)?;
    let id = upsert_node(db, root, &canonical)?;
    Ok(entry_from_path(id, &canonical, &meta))
}

fn child_like_pattern(dir: &Path) -> String {
    let mut prefix = dir.to_string_lossy().into_owned();
    if !prefix.ends_with('\\') && !prefix.ends_with('/') {
        prefix.push('\\');
    }
    let mut escaped = String::with_capacity(prefix.len() + 4);
    for ch in prefix.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped.push('%');
    escaped
}

pub fn rename_entry(
    db: &Connection,
    root: &str,
    entry_id: &str,
    new_name: &str,
) -> Result<RemoteEntry> {
    let base = require_writable_root(db, root)?;
    let src = resolve(db, root, Some(entry_id))?;
    ensure!(src != base, "Cannot rename shared root folder");
    let parent = src.parent().context("missing parent")?;
    let safe = sanitize_local_filename(new_name);
    ensure!(safe == new_name.trim(), "Invalid target filename");
    let dest = parent.join(&safe);
    ensure!(
        dest.starts_with(&base) && !dest.try_exists()?,
        "Target name already exists"
    );
    fs::rename(&src, &dest)?;
    let canonical = dest.canonicalize()?;
    db.execute(
        "UPDATE root_nodes SET path=?1 WHERE root=?2 AND id=?3",
        params![canonical.to_str().context("path")?, root, entry_id],
    )?;
    if canonical.is_dir() {
        db.execute(
            "DELETE FROM root_nodes WHERE root=?1 AND id!=?2 AND path LIKE ?3 ESCAPE '\\'",
            params![root, entry_id, child_like_pattern(&src)],
        )?;
    }
    let meta = regular(&canonical)?;
    Ok(entry_from_path(entry_id.into(), &canonical, &meta))
}

pub fn move_entry(
    db: &Connection,
    root: &str,
    entry_id: &str,
    target_folder_id: Option<&str>,
) -> Result<RemoteEntry> {
    let base = require_writable_root(db, root)?;
    let src = resolve(db, root, Some(entry_id))?;
    ensure!(src != base, "Cannot move shared root folder");
    let dest_dir = resolve(db, root, target_folder_id)?;
    ensure!(regular(&dest_dir)?.is_dir(), "Destination is not a folder");
    ensure!(
        dest_dir == base || !dest_dir.starts_with(&src),
        "Cannot move a folder into itself"
    );
    let dest = unique_child_path(&dest_dir, &label(&src));
    ensure!(dest.starts_with(&base), "Destination outside root");
    fs::rename(&src, &dest)?;
    let canonical = dest.canonicalize()?;
    db.execute(
        "UPDATE root_nodes SET path=?1 WHERE root=?2 AND id=?3",
        params![canonical.to_str().context("path")?, root, entry_id],
    )?;
    if canonical.is_dir() {
        db.execute(
            "DELETE FROM root_nodes WHERE root=?1 AND id!=?2 AND path LIKE ?3 ESCAPE '\\'",
            params![root, entry_id, child_like_pattern(&src)],
        )?;
    }
    let meta = regular(&canonical)?;
    Ok(entry_from_path(entry_id.into(), &canonical, &meta))
}

pub fn delete_entry(db: &Connection, root: &str, entry_id: &str) -> Result<()> {
    let base = require_writable_root(db, root)?;
    let target = resolve(db, root, Some(entry_id))?;
    ensure!(target != base, "Cannot delete shared root folder");
    let meta = regular(&target)?;
    if meta.is_dir() {
        fs::remove_dir_all(&target)?;
        db.execute(
            "DELETE FROM root_nodes WHERE root=?1 AND (id=?2 OR path LIKE ?3 ESCAPE '\\')",
            params![root, entry_id, child_like_pattern(&target)],
        )?;
    } else {
        fs::remove_file(&target)?;
        db.execute(
            "DELETE FROM root_nodes WHERE root=?1 AND id=?2",
            params![root, entry_id],
        )?;
    }
    Ok(())
}

pub fn prepare_upload_destination(
    db: &Connection,
    root: &str,
    folder_id: Option<&str>,
    raw_name: &str,
) -> Result<PathBuf> {
    let base = require_writable_root(db, root)?;
    let dir = resolve(db, root, folder_id)?;
    ensure!(regular(&dir)?.is_dir(), "Target is not a folder");
    let dest = unique_child_path(&dir, raw_name);
    ensure!(dest.starts_with(&base), "Upload path outside root");
    Ok(dest)
}

pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            dir: *const u16,
            free_avail: *mut u64,
            total_bytes: *mut u64,
            total_free: *mut u64,
        ) -> i32;
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut avail = 0u64;
    let mut total = 0u64;
    let mut total_free = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut total_free) };
    if ok != 0 { Some((avail, total)) } else { None }
}

pub fn is_favorite_root(db: &Connection, root_id: &str) -> bool {
    crate::storage::get_setting(db, &format!("fav_root_{root_id}"))
        .ok()
        .flatten()
        .as_deref()
        == Some("true")
}

pub fn toggle_favorite_root(db: &Connection, root_id: &str) -> Result<bool> {
    let next = !is_favorite_root(db, root_id);
    crate::storage::set_setting(
        db,
        &format!("fav_root_{root_id}"),
        if next { "true" } else { "false" },
    )?;
    Ok(next)
}

pub fn list(db: &Connection, root: &str, node: Option<&str>) -> Result<FolderListing> {
    let dir = resolve(db, root, node)?;
    let tx = db.unchecked_transaction()?;
    let mut entries = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let path = entry?.path();
        let Ok(m) = regular(&path) else { continue };
        let Some(local) = path.to_str() else { continue };
        ensure!(entries.len() < 2000, "Too many items in one folder");
        tx.execute(
            "INSERT OR IGNORE INTO root_nodes(id,root,path) VALUES(lower(hex(randomblob(16))),?1,?2)",
            params![root, local],
        )?;
        let id = tx.query_row(
            "SELECT id FROM root_nodes WHERE root=?1 AND path=?2",
            params![root, local],
            |r| r.get(0),
        )?;
        entries.push(entry_from_path(id, &path, &m));
    }
    tx.commit()?;
    entries.sort_by_key(|v| (!v.is_dir, v.name.to_lowercase()));
    let (free_bytes, total_bytes) = disk_space(&dir)
        .map(|(a, t)| (Some(a), Some(t)))
        .unwrap_or((None, None));
    Ok(FolderListing {
        root_id: root.into(),
        folder_id: node.map(String::from),
        entries,
        free_bytes,
        total_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{PeerPermissions, write_peer_permissions};

    #[test]
    fn opaque_tokens_cannot_select_other_roots_or_survive_revocation() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = crate::storage::open_db(tmp.path())?;
        for name in ["Docs", "Photos"] {
            let dir = tmp.path().join(name);
            fs::create_dir(&dir)?;
            fs::write(dir.join("a.bin"), b"test bytes")?;
            grant(&db, &dir)?;
        }
        let roots = roots(&db)?;
        let root = &roots[0].id;
        let file = &list(&db, root, None)?.entries[0].id;
        assert_eq!(fs::read(resolve(&db, root, Some(file))?)?, b"test bytes");
        assert!(resolve(&db, &roots[1].id, Some(file)).is_err());
        assert!(resolve(&db, root, Some("../inbox.sqlite3")).is_err());
        revoke(&db, root)?;
        assert!(resolve(&db, root, Some(file)).is_err());
        Ok(())
    }

    #[test]
    fn write_ops_require_permission_enforce_containment_and_handle_collisions() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = crate::storage::open_db(tmp.path())?;
        let dir = tmp.path().join("Work");
        fs::create_dir(&dir)?;
        grant_with_mode(&db, &dir, false)?;
        let r = roots(&db)?[0].clone();
        assert!(!r.writable);

        // Read-only root & disabled allow_browse_write reject all writes
        assert!(create_folder(&db, &r.id, None, "Sub").is_err());
        set_writable(&db, &r.id, true)?;
        assert!(create_folder(&db, &r.id, None, "Sub").is_err());

        write_peer_permissions(
            &db,
            &PeerPermissions {
                allow_browse_write: true,
                ..Default::default()
            },
        )?;

        // Writable root + write permission succeeds cleanly
        let sub = create_folder(&db, &r.id, None, "Sub")?;
        let up_a = prepare_upload_destination(&db, &r.id, None, "notes.txt")?;
        fs::write(&up_a, b"first")?;
        let up_b = prepare_upload_destination(&db, &r.id, None, "notes.txt")?;
        assert_ne!(up_a, up_b);
        assert!(up_b.file_name().unwrap().to_string_lossy().contains("(2)"));
        fs::write(&up_b, b"second")?;

        let listed = list(&db, &r.id, None)?;
        let file_entry = listed
            .entries
            .iter()
            .find(|e| e.name == "notes.txt")
            .unwrap()
            .clone();
        let moved = move_entry(&db, &r.id, &file_entry.id, Some(&sub.id))?;
        let renamed = rename_entry(&db, &r.id, &moved.id, "renamed.txt")?;
        assert_eq!(renamed.name, "renamed.txt");

        // Reject moving folder into itself or bad path names
        assert!(create_folder(&db, &r.id, None, "../escape").is_err());
        assert!(move_entry(&db, &r.id, &sub.id, Some(&sub.id)).is_err());

        // Delete entry & parent cleanup
        delete_entry(&db, &r.id, &renamed.id)?;
        delete_entry(&db, &r.id, &sub.id)?;
        assert!(resolve(&db, &r.id, Some(&sub.id)).is_err());
        Ok(())
    }

    #[test]
    fn approved_root_file_digest_verifies_sha256() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = crate::storage::open_db(tmp.path())?;
        let dir = tmp.path().join("SyncDocs");
        let sub = dir.join("Nested");
        fs::create_dir_all(&sub)?;
        let file = sub.join("report.bin");
        fs::write(&file, b"meldhop-sync-payload")?;
        grant(&db, &dir)?;

        let root_id = &roots(&db)?[0].id;
        let top = list(&db, root_id, None)?;
        let nested_id = &top.entries.iter().find(|e| e.name == "Nested").unwrap().id;
        let child_list = list(&db, root_id, Some(nested_id))?;
        let file_id = &child_list
            .entries
            .iter()
            .find(|e| e.name == "report.bin")
            .unwrap()
            .id;

        let resolved = resolve(&db, root_id, Some(file_id))?;
        assert!(resolved.is_file());
        assert_eq!(
            meldhop_transfer::sha256_file_hex(&resolved)?,
            meldhop_transfer::sha256_hex(b"meldhop-sync-payload")
        );
        // Folder token resolves to a directory, which Share::FileDigest rejects cleanly.
        assert!(!resolve(&db, root_id, Some(nested_id))?.is_file());
        Ok(())
    }

    #[test]
    fn delete_and_rename_do_not_match_sibling_prefixes_or_like_wildcards() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = crate::storage::open_db(tmp.path())?;
        let dir = tmp.path().join("WildRoot");
        let a_underscore_b = dir.join("a_b");
        let a_x_b = dir.join("aXb");
        let foo = dir.join("Foo");
        let foo2 = dir.join("Foo2");
        for d in [&a_underscore_b, &a_x_b, &foo, &foo2] {
            fs::create_dir_all(d)?;
            fs::write(d.join("keep.txt"), b"keep")?;
        }
        grant_with_mode(&db, &dir, true)?;
        write_peer_permissions(
            &db,
            &PeerPermissions {
                allow_browse_write: true,
                ..Default::default()
            },
        )?;
        let root_id = roots(&db)?[0].id.clone();
        let top = list(&db, &root_id, None)?;
        let id_of = |name: &str| {
            top.entries
                .iter()
                .find(|e| e.name == name)
                .unwrap()
                .id
                .clone()
        };
        let a_u_id = id_of("a_b");
        let a_x_id = id_of("aXb");
        let foo_id = id_of("Foo");
        let foo2_id = id_of("Foo2");
        let a_x_child = list(&db, &root_id, Some(&a_x_id))?.entries[0].id.clone();
        let foo2_child = list(&db, &root_id, Some(&foo2_id))?.entries[0].id.clone();
        let _ = list(&db, &root_id, Some(&a_u_id))?;
        let _ = list(&db, &root_id, Some(&foo_id))?;

        delete_entry(&db, &root_id, &a_u_id)?;
        rename_entry(&db, &root_id, &foo_id, "Bar")?;

        assert!(resolve(&db, &root_id, Some(&a_x_child))?.is_file());
        assert!(resolve(&db, &root_id, Some(&foo2_child))?.is_file());
        Ok(())
    }
}
