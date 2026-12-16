//! A resumable transfer uses a new, explicitly negotiated Share operation.
//! The local outbox ticket is written before the first byte leaves the sender.
use super::*;
use nexrelay_protocol::{CHUNK_SIZE, Features, Manifest, sanitize_local_filename};
use std::{fs, io::Write, path::PathBuf};
use tokio::io::{AsyncSeekExt, SeekFrom};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

async fn hash(file: &mut File, cancel: Option<&AtomicBool>) -> Result<[u8; 32]> {
    file.rewind().await?;
    let mut context = digest::Context::new(&digest::SHA256);
    let mut buf = vec![0u8; 65536];
    loop {
        check_cancel(cancel)?;
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        context.update(&buf[..n]);
    }
    Ok(context.finish().as_ref().try_into()?)
}

fn check_cancel(flag: Option<&AtomicBool>) -> Result<()> {
    ensure!(
        !flag.is_some_and(|c| c.load(Ordering::Relaxed)),
        "transfer cancelled"
    );
    Ok(())
}

fn persist<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let mut temp = NamedTempFile::new_in(path.parent().context("no ticket directory")?)?;
    temp.write_all(&serde_json::to_vec(value)?)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path)?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Ticket {
    peer: String,
    manifest: Manifest,
    legacy: bool,
}

pub async fn query<T: DeserializeOwned>(
    identity: &Identity,
    peer: &Peer,
    hint: Option<Ipv4Addr>,
    request: &Share,
) -> Result<T> {
    request.validate()?;
    let (endpoint, conn, _) = connect_peer(identity, peer, hint).await?;
    let result = timeout(Duration::from_secs(20), async {
        let (mut tx, mut rx) = conn.open_bi().await?;
        write_frame(&mut tx, request).await?;
        tx.finish()?;
        let result = read_frame(&mut rx).await?;
        rx.read_to_end(0).await?;
        Ok::<T, anyhow::Error>(result)
    })
    .await?;
    conn.close(0u32.into(), b"done");
    endpoint.wait_idle().await;
    result
}

#[allow(clippy::too_many_arguments)]
pub async fn send_recoverable(
    identity: &Identity,
    peer: &Peer,
    source: &Path,
    name: &str,
    ticket: &Path,
    hint: Option<Ipv4Addr>,
    cancel: Option<&AtomicBool>,
    progress: Option<ProgressCallback>,
) -> Result<SocketAddr> {
    check_cancel(cancel)?;
    let mut file = File::open(source).await?;
    let meta = file.metadata().await?;
    ensure!(meta.is_file(), "expected a regular file");
    let size = meta.len();
    let sha256 = hash(&mut file, cancel).await?;
    let manifest = if ticket.try_exists()? {
        let saved: Ticket = serde_json::from_slice(&fs::read(ticket)?)?;
        ensure!(
            !saved.legacy,
            "Previous peer cannot reconcile a missing receipt. Check the destination before starting a new send."
        );
        ensure!(
            saved.peer == peer_id(peer)
                && saved.manifest.name == name
                && saved.manifest.size == size
                && saved.manifest.sha256 == sha256,
            "File or peer changed. Start a new send."
        );
        saved.manifest
    } else {
        let mut random = [0u8; 16];
        SystemRandom::new()
            .fill(&mut random)
            .map_err(|_| anyhow::anyhow!("random generator failed"))?;
        let manifest = Manifest {
            id: hex(&random),
            name: name.into(),
            size,
            sha256,
        };
        manifest.validate()?;
        let caps = query::<Features>(identity, peer, hint, &Share::Capabilities).await;
        // Only fall back before any file request is attempted. Require a successful
        // authenticated legacy probe first so offline sends remain retryable.
        let legacy = !caps.is_ok_and(|c| c.resume_v1);
        if legacy {
            check_size(size)?;
            probe_peer(identity, peer, hint).await?;
        }
        check_cancel(cancel)?;
        fs::create_dir_all(ticket.parent().context("invalid ticket path")?)?;
        persist(
            ticket,
            &Ticket {
                manifest: manifest.clone(),
                peer: peer_id(peer),
                legacy,
            },
        )?;
        if legacy {
            return share_with_options(
                identity,
                peer,
                &Share::File { name: name.into() },
                Some(source),
                hint,
                cancel,
                progress,
            )
            .await;
        }
        manifest
    };
    manifest.validate()?;
    let (endpoint, conn, remote) = connect_peer(identity, peer, hint).await?;
    let result = timeout(Duration::from_secs(86400), async {
        let (mut tx, mut rx) = conn.open_bi().await?;
        write_frame(&mut tx, &Share::Stream { manifest }).await?;
        let mut offset: u64 = read_frame(&mut rx).await?;
        ensure!(offset <= size, "invalid resume offset");
        file.seek(SeekFrom::Start(offset)).await?;
        let mut buf = vec![0u8; CHUNK_SIZE];
        while offset < size {
            check_cancel(cancel)?;
            let n = (size - offset).min(CHUNK_SIZE as u64) as usize;
            file.read_exact(&mut buf[..n]).await?;
            tx.write_all(&buf[..n]).await?;
            offset += n as u64;
            if let Some(cb) = &progress {
                cb(offset, size);
            }
        }
        tx.finish()?;
        ensure!(
            rx.read_to_end(RECEIVED.len()).await? == RECEIVED,
            "missing inbox receipt"
        );
        Ok::<_, anyhow::Error>(remote)
    })
    .await?;
    conn.close(0u32.into(), b"done");
    endpoint.wait_idle().await;
    result
}

struct Stage {
    _lock: fs::File,
    part: PathBuf,
    output: PathBuf,
    manifest: Manifest,
}
impl Stage {
    fn open(root: &Path, manifest: Manifest) -> Result<Self> {
        manifest.validate()?;
        let key = hex(digest::digest(&digest::SHA256, manifest.id.as_bytes()).as_ref());
        let dir = root.join(key);
        fs::create_dir_all(dir.join("published"))?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("lock"))?;
        lock.try_lock().context("transfer already active")?;
        let record = dir.join("manifest.json");
        if record.try_exists()? {
            ensure!(
                serde_json::from_slice::<Manifest>(&fs::read(record)?)? == manifest,
                "transfer ID reused for different content"
            );
        } else {
            persist(&record, &manifest)?;
        }
        let output = dir
            .join("published")
            .join(sanitize_local_filename(&manifest.name));
        Ok(Self {
            _lock: lock,
            part: dir.join("payload.part"),
            output,
            manifest,
        })
    }

    async fn offset(&self) -> Result<u64> {
        if self.output.try_exists()? {
            ensure!(
                self.output.metadata()?.len() == self.manifest.size
                    && hash(&mut File::open(&self.output).await?, None).await?
                        == self.manifest.sha256,
                "stored content changed"
            );
            return Ok(self.manifest.size);
        }
        let size = if self.part.try_exists()? {
            self.part.metadata()?.len()
        } else {
            0
        };
        ensure!(size <= self.manifest.size, "invalid checkpoint");
        Ok(size)
    }

    async fn receive<R: tokio::io::AsyncRead + Unpin>(
        &self,
        stream: &mut R,
        offset: u64,
        progress: Option<ProgressCallback>,
    ) -> Result<()> {
        let total = self.manifest.size;
        let mut pos = offset;
        if !self.output.try_exists()? {
            let mut file = tokio::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .read(true)
                .open(&self.part)
                .await?;
            ensure!(
                file.metadata().await?.len() == offset,
                "partial file changed"
            );
            let mut buf = vec![0; CHUNK_SIZE];
            while pos < total {
                let n = (total - pos).min(CHUNK_SIZE as u64) as usize;
                stream.read_exact(&mut buf[..n]).await?;
                file.write_all(&buf[..n]).await?;
                file.flush().await?;
                pos += n as u64;
                if let Some(cb) = &progress {
                    cb(pos, total);
                }
            }
            file.sync_all().await?;
            if hash(&mut file, None).await? != self.manifest.sha256 {
                drop(file);
                fs::remove_file(&self.part)?;
                bail!("invalid file digest");
            }
        }
        ensure!(stream.read(&mut [0u8; 1]).await? == 0, "trailing payload");
        if !self.output.try_exists()? {
            fs::hard_link(&self.part, &self.output)?;
            fs::remove_file(&self.part)?;
        } else {
            self.offset().await?;
        }
        Ok(())
    }
}

pub struct Publication {
    pub path: PathBuf,
    pub reply: Reply,
    _stage: Stage,
}

impl IncomingShare {
    pub async fn receive_recoverable(
        mut self,
        root: &Path,
        progress: Option<ProgressCallback>,
    ) -> Result<Publication> {
        let Share::Stream { manifest } = self.item else {
            bail!("expected resumable transfer")
        };
        let stage = Stage::open(root, manifest)?;
        let offset = stage.offset().await?;
        write_frame(&mut self.reply.stream, &offset).await?;
        timeout(
            Duration::from_secs(86400),
            stage.receive(&mut self.stream, offset, progress),
        )
        .await??;
        Ok(Publication {
            path: stage.output.clone(),
            reply: self.reply,
            _stage: stage,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn manifest(bytes: &[u8]) -> Manifest {
        Manifest {
            id: "a".repeat(32),
            name: "document.pdf".into(),
            size: bytes.len() as u64,
            sha256: digest::digest(&digest::SHA256, bytes)
                .as_ref()
                .try_into()
                .unwrap(),
        }
    }
    #[tokio::test]
    async fn restart_resume_and_lost_receipt() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let data = vec![47; CHUNK_SIZE + 71];
        let m = manifest(&data);
        let stage = Stage::open(dir.path(), m.clone())?;
        assert!(Stage::open(dir.path(), m.clone()).is_err());
        assert!(
            stage
                .receive(&mut &data[..CHUNK_SIZE + 4], 0, None)
                .await
                .is_err()
        );
        assert!(!stage.output.exists());
        drop(stage);
        let stage = Stage::open(dir.path(), m.clone())?;
        let offset = stage.offset().await?;
        assert_eq!(offset, CHUNK_SIZE as u64);
        stage
            .receive(&mut &data[CHUNK_SIZE..], offset, None)
            .await?;
        let path = stage.output.clone();
        drop(stage);
        let stage = Stage::open(dir.path(), m.clone())?;
        assert_eq!(stage.offset().await?, m.size);
        stage.receive(&mut &[][..], m.size, None).await?;
        assert_eq!(stage.output, path);
        assert_eq!(fs::read(path)?, data);
        drop(stage);
        assert!(Stage::open(dir.path(), manifest(b"changed")).is_err());
        Ok(())
    }
    #[tokio::test]
    async fn bad_digest_trailing_bytes_and_empty_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let stage = Stage::open(dir.path(), manifest(b"1234"))?;
        assert!(stage.receive(&mut &b"4321"[..], 0, None).await.is_err());
        assert!(!stage.part.exists());
        assert!(stage.receive(&mut &b"12345"[..], 0, None).await.is_err());
        assert!(!stage.output.exists());
        let empty = tempfile::tempdir()?;
        let stage = Stage::open(empty.path(), manifest(b""))?;
        stage.receive(&mut &[][..], 0, None).await?;
        assert_eq!(stage.output.metadata()?.len(), 0);
        Ok(())
    }

    #[tokio::test]
    async fn quic_recoverable_stream_deduplicates_retry_and_respects_v1_limit() -> Result<()> {
        timeout(Duration::from_secs(20), async {
            let receiver = Identity::create("Receiver PC".into())?;
            let sender = Identity::create("Sender Phone".into())?;
            let recv_dir = tempfile::tempdir()?;
            let src_dir = tempfile::tempdir()?;
            let ticket_path = src_dir.path().join("transfer.ticket");

            let payload = vec![0x5Au8; CHUNK_SIZE + 8192];
            let src_file = src_dir.path().join("Project_Brief_v2.pdf");
            fs::write(&src_file, &payload)?;

            let listener = trusted_listener(
                &receiver,
                &sender.peer,
                SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
            )?;
            let addr = match listener.local_addr()? {
                SocketAddr::V4(v4) => v4,
                _ => bail!("expected IPv4 listener"),
            };

            let sender_peer = sender.peer.clone();
            let recv_streams = recv_dir.path().join("streams");
            let server = tokio::spawn(async move {
                // Transfer 1: simulates full send followed by connection drop BEFORE confirm, or idempotent replay
                let inc1 = listener.accept().await.unwrap();
                let share1 = IncomingShare::accept(inc1, &sender_peer).await.unwrap();
                let pub1 = share1
                    .receive_recoverable(&recv_streams, None)
                    .await
                    .unwrap();
                let saved_path = pub1.path.clone();
                // Intentionally drop pub1 without sending confirmation ("lost receipt")!
                drop(pub1);

                // Transfer 2: retry using exact same ticket -> must resume at offset == size, keep ONE file, confirm
                let inc2 = listener.accept().await.unwrap();
                let share2 = IncomingShare::accept(inc2, &sender_peer).await.unwrap();
                let pub2 = share2
                    .receive_recoverable(&recv_streams, None)
                    .await
                    .unwrap();
                assert_eq!(pub2.path, saved_path);
                pub2.reply.confirm().await.unwrap();
                saved_path
            });

            // First attempt fails at lost receipt; ticket remains intact
            let first = send_recoverable_to_addr(
                &sender,
                &receiver.peer,
                addr,
                &src_file,
                "Project_Brief_v2.pdf",
                &ticket_path,
                None,
                None,
            )
            .await;
            assert!(first.is_err());
            assert!(ticket_path.exists());

            // Retry with preserved ticket succeeds cleanly
            send_recoverable_to_addr(
                &sender,
                &receiver.peer,
                addr,
                &src_file,
                "Project_Brief_v2.pdf",
                &ticket_path,
                None,
                None,
            )
            .await?;
            let saved_path = server.await?;
            assert_eq!(fs::read(&saved_path)?, payload);

            // Verify v1 single-file check stays strictly bounded at 1 GiB while Stream allows >1 GiB up to 64 GiB
            assert!(nexrelay_protocol::check_size(nexrelay_protocol::LIMIT).is_ok());
            assert!(nexrelay_protocol::check_size(nexrelay_protocol::LIMIT + 1).is_err());
            Ok::<_, anyhow::Error>(())
        })
        .await?
    }

    #[allow(clippy::too_many_arguments)]
    async fn send_recoverable_to_addr(
        identity: &Identity,
        peer: &Peer,
        addr: SocketAddrV4,
        source: &Path,
        name: &str,
        ticket: &Path,
        cancel: Option<&AtomicBool>,
        progress: Option<ProgressCallback>,
    ) -> Result<()> {
        let endpoint = dial(&peer.certificate, Some(identity))?;
        let conn = trusted_connect(&endpoint, SocketAddr::V4(addr), peer).await?;
        let mut file = File::open(source).await?;
        let size = file.metadata().await?.len();
        let sha256 = hash(&mut file, cancel).await?;
        let manifest = if let Ok(bytes) = fs::read(ticket)
            && let Ok(saved) = serde_json::from_slice::<Ticket>(&bytes)
            && saved.peer == peer_id(peer)
            && saved.manifest.name == name
            && saved.manifest.size == size
            && saved.manifest.sha256 == sha256
        {
            saved.manifest
        } else {
            let mut id = [0u8; 16];
            SystemRandom::new()
                .fill(&mut id)
                .map_err(|_| anyhow::anyhow!("random failure"))?;
            let manifest = Manifest {
                id: hex(&id),
                name: name.to_string(),
                size,
                sha256,
            };
            if let Some(dir) = ticket.parent() {
                fs::create_dir_all(dir)?;
            }
            persist(
                ticket,
                &Ticket {
                    peer: peer_id(peer),
                    manifest: manifest.clone(),
                    legacy: false,
                },
            )?;
            manifest
        };
        let (mut tx, mut rx) = conn.open_bi().await?;
        write_frame(&mut tx, &Share::Stream { manifest }).await?;
        let offset: u64 = read_frame(&mut rx).await?;
        ensure!(offset <= size, "invalid remote offset");
        file.seek(SeekFrom::Start(offset)).await?;
        let mut buf = vec![0u8; CHUNK_SIZE];
        let mut pos = offset;
        while pos < size {
            check_cancel(cancel)?;
            let n = (size - pos).min(CHUNK_SIZE as u64) as usize;
            file.read_exact(&mut buf[..n]).await?;
            tx.write_all(&buf[..n]).await?;
            pos += n as u64;
            if let Some(cb) = &progress {
                cb(pos, size);
            }
        }
        tx.finish()?;
        ensure!(
            rx.read_to_end(RECEIVED.len()).await? == RECEIVED,
            "missing inbox receipt"
        );
        Ok(())
    }
}
