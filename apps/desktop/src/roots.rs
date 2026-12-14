//! Local picker grants. Wire identifiers are database tokens, never relative paths.
use std::{fs,os::windows::fs::MetadataExt,path::{Path,PathBuf}};
use anyhow::{Result,ensure,Context};
use nexrelay_protocol::{RemoteRoot,FolderListing,RemoteEntry};
use rusqlite::{Connection,params};
fn regular(path:&Path)->Result<fs::Metadata>{
    let m=fs::symlink_metadata(path)?;
    ensure!(m.file_attributes() & 0x400 ==0 && (m.is_file() || m.is_dir()),"Reparse points and special files are excluded");
    Ok(m)
}
fn label(path:&Path)->String{
    path.file_name().map(|s|s.to_string_lossy().into_owned()).unwrap_or_else(||"Shared drive".into())
}
pub fn grant(db:&Connection,path:&Path)->Result<()>{
    ensure!(regular(path)?.is_dir(),"Choose a local folder");
    let canonical=path.canonicalize()?;
    ensure!(!canonical.to_string_lossy().starts_with(r"\\?\UNC\"),"Network shares are unsupported");
    db.execute("INSERT OR IGNORE INTO shared_roots(id,path) VALUES(lower(hex(randomblob(16))),?1)",[canonical.to_str().context("unsupported path")?])?;
    Ok(())
}
pub fn revoke(db:&Connection,root:&str)->Result<()>{
    let tx=db.unchecked_transaction()?;
    tx.execute("DELETE FROM shared_roots WHERE id=?1",[root])?;
    tx.execute("DELETE FROM root_nodes WHERE root=?1",[root])?;
    tx.commit()?;
    Ok(())
}
pub fn roots(db:&Connection)->Result<Vec<RemoteRoot>>{
    let mut stmt=db.prepare("SELECT id,path FROM shared_roots ORDER BY path")?;
    Ok(stmt.query_map([],|r|Ok(RemoteRoot{id:r.get(0)?,name:label(Path::new(&r.get::<_,String>(1)?))}))?.collect::<Result<_,_>>()?)
}
pub fn resolve(db:&Connection,root:&str,node:Option<&str>)->Result<PathBuf>{
    let base=PathBuf::from(db.query_row("SELECT path FROM shared_roots WHERE id=?1",[root],|r|r.get::<_,String>(0)).context("Folder access revoked")?);
    ensure!(regular(&base)?.is_dir() && base.canonicalize()?==base,"Shared root changed");
    let Some(id)=node else{return Ok(base)};
    let path=PathBuf::from(db.query_row("SELECT path FROM root_nodes WHERE root=?1 AND id=?2",[root,id],|r|r.get::<_,String>(0)).context("Unknown file")?);
    let mut current=base.clone();
    for component in path.strip_prefix(&base)?.components(){
        ensure!(matches!(component,std::path::Component::Normal(_)),"Invalid node");
        current.push(component);
        regular(&current)?;
    }
    ensure!(path.canonicalize()?==current && current.starts_with(base),"Folder boundary changed");
    Ok(current)
}
pub fn list(db:&Connection,root:&str,node:Option<&str>)->Result<FolderListing>{
    let dir=resolve(db,root,node)?;
    let tx=db.unchecked_transaction()?;
    let mut entries=Vec::new();
    for entry in fs::read_dir(&dir)?{
        let path=entry?.path();
        let Ok(m)=regular(&path) else{continue};
        let Some(local)=path.to_str() else{continue};
        ensure!(entries.len()<2000,"Too many items in one folder");
        tx.execute("INSERT OR IGNORE INTO root_nodes(id,root,path) VALUES(lower(hex(randomblob(16))),?1,?2)",params![root,local])?;
        let id=tx.query_row("SELECT id FROM root_nodes WHERE root=?1 AND path=?2",params![root,local],|r|r.get(0))?;
        entries.push(RemoteEntry{id,name:label(&path),is_dir:m.is_dir(),size:m.len(),modified_ms:m.modified().ok().and_then(|t|t.duration_since(std::time::UNIX_EPOCH).ok()).map(|v|v.as_millis() as u64)});
    }
    tx.commit()?;
    entries.sort_by_key(|v|(!v.is_dir,v.name.to_lowercase()));
    Ok(FolderListing{root_id:root.into(),folder_id:node.map(String::from),entries})
}
#[test]
fn opaque_tokens_cannot_select_other_roots_or_survive_revocation()->Result<()>{
    let tmp=tempfile::tempdir()?;
    let db=crate::storage::open_db(tmp.path())?;
    for name in ["Docs","Photos"]{
        let dir=tmp.path().join(name);
        fs::create_dir(&dir)?;
        fs::write(dir.join("a.bin"),b"test bytes")?;
        grant(&db,&dir)?;
    }
    let roots=roots(&db)?;
    let root=&roots[0].id;
    let file=&list(&db,root,None)?.entries[0].id;
    assert_eq!(fs::read(resolve(&db,root,Some(file))?)?,b"test bytes");
    assert!(resolve(&db,&roots[1].id,Some(file)).is_err());
    assert!(resolve(&db,root,Some("../inbox.sqlite3")).is_err());
    revoke(&db,root)?;
    assert!(resolve(&db,root,Some(file)).is_err());
    Ok(())
}
