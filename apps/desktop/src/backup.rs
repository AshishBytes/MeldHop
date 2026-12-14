//! Explicit phone-to-PC backup. Never delete or replace either side.
use crate::{net::{AppEvent, Events}, storage::{self,SyncPair}};
use anyhow::{Result,Context,ensure};
use nexrelay_protocol::{Peer,sanitize_local_filename,RemoteEntry};
use nexrelay_transfer::trusted::{self,Identity};
use std::{collections::HashSet,fs,net::Ipv4Addr,path::{Path,PathBuf},sync::{Arc,atomic::{AtomicBool,Ordering}}};
use rusqlite::{Connection,params,OptionalExtension};

fn child(dir:&Path,name:&str)->Result<PathBuf>{
    let safe=sanitize_local_filename(name);
    ensure!(safe==name && name.encode_utf16().count()<=240 && Path::new(name).components().count()==1,"invalid entry name");
    let path=dir.join(safe);
    ensure!(path.parent()==Some(dir),"invalid folder");
    Ok(path)
}
fn safe_dir(path:&Path)->Result<PathBuf>{
    use std::os::windows::fs::MetadataExt;
    let meta=fs::symlink_metadata(path)?;
    ensure!(meta.is_dir() && meta.file_attributes() & 0x400==0,"Linked or unavailable folder");
    Ok(path.canonicalize()?)
}

fn publish(staged:&Path,folder:&Path,name:&str)->Result<PathBuf>{
    let path=child(folder,name)?;
    for index in 0..10000{
        let dest=if index==0{path.clone()}else{
            let stem=path.file_stem().unwrap_or_default().to_string_lossy();
            let ext=path.extension().map(|v|format!(".{}",v.to_string_lossy())).unwrap_or_default();
            child(folder,&format!("{stem} ({index}){ext}"))?
        };
        match fs::hard_link(staged,&dest){
            Ok(())=>return Ok(dest),
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,
            Err(e)=>return Err(e.into()),
        }
    }
    anyhow::bail!("No available version name")
}

fn current(db:&Connection,pair:i64,entry:&RemoteEntry,dir:&Path)->Result<bool>{
    let Some(modified)=entry.modified_ms.filter(|m|*m>0) else{return Ok(false)};
    let name:Option<String>=db.query_row("SELECT local FROM backup WHERE pair=?1 AND token=?2 AND modified=?3 AND size=?4",
        params![pair,entry.id,modified,entry.size],|r|r.get(0)).optional()?;
    Ok(name.is_some_and(|n|child(dir,&n).ok().and_then(|p|fs::symlink_metadata(p).ok()).is_some_and(|m|m.is_file() && m.len()==entry.size)))
}

fn ready(db:&Connection,pair:&SyncPair,stop:&AtomicBool)->Result<()>{
    ensure!(!stop.load(Ordering::Relaxed) && db.query_row("SELECT EXISTS(SELECT 1 FROM sync_pairs WHERE id=?1 AND paused=0 AND phone_root_id=?2 AND pc_folder=?3)",params![pair.id,pair.phone_root_id,pair.pc_folder],|r|r.get::<_,bool>(0))?,"Backup paused or removed");
    Ok(())
}

async fn backup(peer:Peer,hint:Option<Ipv4Addr>,base:PathBuf,pair:SyncPair,stop:Arc<AtomicBool>,events:Events)->Result<usize>{
    let db=storage::open_db(&base)?;
    let identity:Identity=storage::read_credential("identity")?.context("missing identity")?;
    ensure!(pair.direction=="Phone -> PC" && pair.conflict_policy=="Keep both","Choose Phone -> PC and Keep both");
    let target=safe_dir(Path::new(&pair.pc_folder))?;
    let mut stack=vec![(None::<String>,target.clone(),0)];
    let mut seen=HashSet::new();
    let mut count=0;
    while let Some((folder,local,depth))=stack.pop(){
        ready(&db,&pair,&stop)?;
        ensure!(depth<=32 && safe_dir(&local)?==local,"Folder changed or nested too deeply");
        let (listing,_)=trusted::list_folder(&identity,&peer,&pair.phone_root_id,folder.as_deref(),hint).await?;
        ensure!(listing.root_id==pair.phone_root_id && listing.folder_id==folder,"Wrong folder");
        for entry in listing.entries{
            ready(&db,&pair,&stop)?;
            ensure!(seen.insert(entry.id.clone()) && seen.len()<=50000,"Duplicate or oversized tree");
            ensure!(safe_dir(&local)?==local,"Folder changed");
            if entry.is_dir{
                let path=child(&local,&entry.name)?;
                if !path.try_exists()?{fs::create_dir(&path)?;}
                let dir=safe_dir(&path)?;
                ensure!(dir.starts_with(&target),"Outside backup folder");
                stack.push((Some(entry.id),dir,depth+1));
                continue;
            }
            if current(&db,pair.id,&entry,&local)?{continue;}
            let stage=tempfile::tempdir_in(&local)?;
            let file=stage.path().join("incoming");
            let (size,_)=trusted::pull_file(&identity,&peer,&pair.phone_root_id,&entry.id,&file,hint,Some(&stop),None).await?;
            ready(&db,&pair,&stop)?;
            ensure!(safe_dir(&local)?==local && (entry.size==0 || size==entry.size),"File or folder changed");
            let path=publish(&file,&local,&entry.name)?;
            db.execute("INSERT OR REPLACE INTO backup(pair,token,modified,size,local) VALUES(?1,?2,?3,?4,?5)",params![pair.id,entry.id,entry.modified_ms,size,path.file_name().unwrap_or_default().to_string_lossy()])?;
            count+=1;
            events.send(AppEvent::Backup(format!("Copied {count} files"),false));
        }
    }
    Ok(count)
}

pub fn start(runtime:&tokio::runtime::Runtime,peer:Peer,hint:Option<Ipv4Addr>,base:PathBuf,pair:SyncPair,events:Events)->Arc<AtomicBool>{
    let stop=Arc::new(AtomicBool::new(false));
    let flag=stop.clone();
    runtime.spawn(async move{
        let status=match backup(peer,hint,base,pair,flag,events.clone()).await{
            Ok(n)=>format!("Backup complete · {n} new versions"),
            Err(e)=>format!("Backup stopped · {e}"),
        };
        events.send(AppEvent::Backup(status,true));
    });
    stop
}
#[test]
fn copies_versions_without_overwriting_and_rejects_traversal()->Result<()>{
    let tmp=tempfile::tempdir()?;
    let folder=tmp.path();
    fs::write(folder.join("original.txt"),b"keep me")?;
    let src=folder.join("staged");
    fs::write(&src,b"incoming")?;
    let dest=publish(&src,folder,"original.txt")?;
    assert_eq!(fs::read(&dest)?,b"incoming");
    assert_eq!(fs::read(folder.join("original.txt"))?,b"keep me");
    assert!(publish(&src,folder,"../other").is_err());
    assert!(publish(&src,folder,"C:stream").is_err());
    let db=storage::open_db(folder)?;
    let mut entry=RemoteEntry{id:"abc".into(),name:"original.txt".into(),is_dir:false,size:8,modified_ms:Some(123)};
    db.execute("INSERT INTO backup VALUES(1,'abc',123,8,?1)",[dest.file_name().unwrap().to_string_lossy()])?;
    assert!(current(&db,1,&entry,folder)?);
    entry.modified_ms=Some(124);
    assert!(!current(&db,1,&entry,folder)?);
    Ok(())
}
