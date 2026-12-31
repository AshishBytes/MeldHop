use std::{
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use meldhop_protocol::{ALPN, Invitation, RECEIVED, SECRET_LEN, SERVER_NAME, check_size};
use quinn::{
    ClientConfig, Endpoint, RecvStream, SendStream, ServerConfig,
    crypto::rustls::{QuicClientConfig, QuicServerConfig},
};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use subtle::ConstantTimeEq;
use tempfile::NamedTempFile;
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWriteExt},
    time::timeout,
};

pub mod transports;
pub mod trusted;

pub const SESSION_LIFETIME: Duration = Duration::from_secs(300);
const BUFFER: usize = 64 * 1024;
pub type ProgressCallback = Arc<dyn Fn(u64, u64) + Send + Sync>;

pub fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    let d = digest::digest(&digest::SHA256, bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(d.as_ref());
    out
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    sha256_bytes(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn sha256_file_hex(path: &Path) -> Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut ctx = digest::Context::new(&digest::SHA256);
    let mut buf = vec![0u8; BUFFER];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
    }
    Ok(ctx
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

pub fn sha256_image_rgba(width: u32, height: u32, rgba: &[u8]) -> [u8; 32] {
    let mut ctx = digest::Context::new(&digest::SHA256);
    ctx.update(b"rgba");
    ctx.update(&width.to_be_bytes());
    ctx.update(&height.to_be_bytes());
    ctx.update(rgba);
    let mut out = [0u8; 32];
    out.copy_from_slice(ctx.finish().as_ref());
    out
}

pub fn random_token_hex(byte_len: usize) -> Result<String> {
    let mut buf = vec![0u8; byte_len];
    SystemRandom::new()
        .fill(&mut buf)
        .map_err(|_| anyhow::anyhow!("CSPRNG failed"))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn constant_time_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

pub struct Receiver {
    endpoint: Endpoint,
    pub invitation: Invitation,
}

// Keep ring intentionally for predictable offline/Android NDK builds (aws-lc-rs adds CMake/NASM).
#[allow(deprecated)]
pub(crate) fn tls_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

impl Receiver {
    pub fn bind(address: SocketAddrV4) -> Result<Self> {
        ensure!(
            !address.ip().is_unspecified(),
            "bind to the hotspot interface IPv4 address"
        );
        let identity = rcgen::generate_simple_self_signed(vec![SERVER_NAME.into()])?;
        let certificate = identity.cert.der().clone();
        let key = PrivatePkcs8KeyDer::from(identity.key_pair.serialize_der());
        let mut tls = rustls::ServerConfig::builder_with_provider(tls_provider())
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(vec![certificate.clone()], key.into())?;
        tls.alpn_protocols = vec![ALPN.to_vec()];
        let mut config = ServerConfig::with_crypto(Arc::new(QuicServerConfig::try_from(tls)?));
        let mut transport = quinn::TransportConfig::default();
        transport.max_concurrent_bidi_streams(1u32.into());
        transport.max_concurrent_uni_streams(0u32.into());
        config.transport_config(Arc::new(transport));
        let endpoint = Endpoint::server(config, address.into())?;
        let mut secret = [0; SECRET_LEN];
        SystemRandom::new()
            .fill(&mut secret)
            .map_err(|_| anyhow::anyhow!("OS random source failed"))?;
        let invitation = Invitation {
            version: 1,
            address: SocketAddrV4::new(*address.ip(), endpoint.local_addr()?.port()),
            certificate: certificate.to_vec(),
            secret,
        };
        Ok(Self {
            endpoint,
            invitation,
        })
    }

    /// Serve one authenticated file. Failed authentication leaves the invitation usable until expiry.
    pub async fn receive(self, destination: &Path) -> Result<u64> {
        self.receive_from(destination).await.map(|(size, _)| size)
    }

    pub async fn receive_from(self, destination: &Path) -> Result<(u64, SocketAddr)> {
        ensure!(!destination.try_exists()?, "destination already exists");
        let (connection, mut reply, bytes) = timeout(SESSION_LIFETIME, async {
            loop {
                let incoming = self.endpoint.accept().await.context("receiver closed")?;
                let handshake = timeout(Duration::from_secs(10), async {
                    let connection = incoming.await?;
                    let (reply, mut stream) = connection.accept_bi().await?;
                    let mut secret = [0; SECRET_LEN];
                    stream.read_exact(&mut secret).await?;
                    ensure!(
                        bool::from(secret.ct_eq(&self.invitation.secret)),
                        "invalid invitation"
                    );
                    Ok::<_, anyhow::Error>((connection, reply, stream))
                })
                .await;
                let Ok(Ok((connection, reply, mut stream))) = handshake else {
                    continue;
                };
                let bytes = store_file(&mut stream, destination).await?;
                return Ok::<_, anyhow::Error>((connection, reply, bytes));
            }
        })
        .await
        .context("receive session expired")??;
        // Once publication succeeds, receipt loss cannot undo local delivery.
        let _ = timeout(Duration::from_secs(2), async {
            reply.write_all(RECEIVED).await?;
            reply.finish()?;
            reply.stopped().await?;
            Ok::<_, anyhow::Error>(())
        })
        .await;
        Ok((bytes, connection.remote_address()))
    }
}

fn client(invitation: &Invitation) -> Result<Endpoint> {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(CertificateDer::from(invitation.certificate.clone()))?;
    let mut tls = rustls::ClientConfig::builder_with_provider(tls_provider())
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = vec![ALPN.to_vec()];
    let config = ClientConfig::new(Arc::new(QuicClientConfig::try_from(tls)?));
    let mut endpoint = Endpoint::client(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0).into())?;
    endpoint.set_default_client_config(config);
    Ok(endpoint)
}

pub async fn send(invitation: &Invitation, source: &Path) -> Result<u64> {
    timeout(SESSION_LIFETIME, async {
        let mut file = File::open(source).await.context("open source")?;
        let metadata = file.metadata().await?;
        ensure!(metadata.is_file(), "source must be a regular file");
        let size = metadata.len();
        check_size(size)?;
        let endpoint = client(invitation)?;
        let connection = endpoint
            .connect(invitation.address.into(), SERVER_NAME)?
            .await?;
        let (mut stream, mut reply) = connection.open_bi().await?;
        stream.write_all(&invitation.secret).await?;
        stream.write_all(&size.to_be_bytes()).await?;
        send_body(&mut file, &mut stream, size).await?;
        stream.finish()?;
        ensure!(
            reply.read_to_end(RECEIVED.len()).await? == RECEIVED,
            "missing storage receipt"
        );
        connection.close(0u32.into(), b"done");
        endpoint.wait_idle().await;
        Ok(size)
    })
    .await
    .context("send session expired")?
}

async fn send_body(file: &mut File, stream: &mut SendStream, size: u64) -> Result<()> {
    send_body_with(file, stream, size, None, None).await
}

pub(crate) async fn send_body_range(
    file: &mut File,
    stream: &mut SendStream,
    offset: u64,
    total_size: u64,
    cancel: Option<&AtomicBool>,
    progress: Option<&ProgressCallback>,
) -> Result<()> {
    use tokio::io::{AsyncSeekExt, SeekFrom};
    ensure!(offset <= total_size, "offset exceeds source size");
    file.seek(SeekFrom::Start(offset)).await?;
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut buffer = vec![0; BUFFER];
    let mut remaining = total_size - offset;
    let mut sent = offset;
    if let Some(cb) = progress {
        cb(sent, total_size);
    }
    while remaining > 0 {
        ensure!(
            !cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)),
            "transfer cancelled"
        );
        let limit = remaining.min(BUFFER as u64) as usize;
        let count = file.read(&mut buffer[..limit]).await?;
        ensure!(count > 0, "source shrank while sending");
        hash.update(&buffer[..count]);
        stream.write_all(&buffer[..count]).await?;
        remaining -= count as u64;
        sent += count as u64;
        if let Some(cb) = progress {
            cb(sent, total_size);
        }
    }
    ensure!(
        !cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)),
        "transfer cancelled"
    );
    ensure!(
        file.read(&mut buffer[..1]).await? == 0,
        "source grew while sending"
    );
    stream.write_all(hash.finish().as_ref()).await?;
    Ok(())
}

pub(crate) async fn send_body_with(
    file: &mut File,
    stream: &mut SendStream,
    size: u64,
    cancel: Option<&AtomicBool>,
    progress: Option<&ProgressCallback>,
) -> Result<()> {
    send_body_range(file, stream, 0, size, cancel, progress).await
}

async fn store_file(stream: &mut RecvStream, destination: &Path) -> Result<u64> {
    store_file_with(stream, destination, None, None).await
}

pub(crate) async fn store_file_with(
    stream: &mut RecvStream,
    destination: &Path,
    cancel: Option<&AtomicBool>,
    progress: Option<&ProgressCallback>,
) -> Result<u64> {
    store_file_bounded(
        stream,
        destination,
        meldhop_protocol::LIMIT,
        cancel,
        progress,
    )
    .await
}

pub(crate) async fn store_file_bounded(
    stream: &mut RecvStream,
    destination: &Path,
    max_size: u64,
    cancel: Option<&AtomicBool>,
    progress: Option<&ProgressCallback>,
) -> Result<u64> {
    store_payload(stream, destination, max_size, None, cancel, progress).await
}

async fn store_payload(
    stream: &mut (impl tokio::io::AsyncRead + Unpin),
    destination: &Path,
    max_size: u64,
    prefix: Option<(u64, &str)>,
    cancel: Option<&AtomicBool>,
    progress: Option<&ProgressCallback>,
) -> Result<u64> {
    let mut length = [0; 8];
    stream.read_exact(&mut length).await?;
    let size = u64::from_be_bytes(length);
    ensure!(size <= max_size, "payload exceeds size limit");
    if let Some((bytes, _)) = prefix {
        ensure!(size == bytes, "Download prefix length mismatch");
    }
    ensure!(!destination.try_exists()?, "destination already exists");
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (file, path) = NamedTempFile::new_in(parent)?.into_parts();
    let mut file = File::from_std(file);
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut buffer = vec![0; BUFFER];
    let mut remaining = size;
    let mut received = 0u64;
    if let Some(cb) = progress {
        cb(0, size);
    }
    while remaining > 0 {
        ensure!(
            !cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)),
            "transfer cancelled"
        );
        let limit = remaining.min(BUFFER as u64) as usize;
        let count = stream.read(&mut buffer[..limit]).await?;
        ensure!(count != 0, "incomplete payload");
        hash.update(&buffer[..count]);
        file.write_all(&buffer[..count]).await?;
        remaining -= count as u64;
        received += count as u64;
        if let Some(cb) = progress {
            cb(received, size);
        }
    }
    ensure!(
        !cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)),
        "transfer cancelled"
    );
    let mut expected = [0; 32];
    stream.read_exact(&mut expected).await?;
    ensure!(
        hash.finish().as_ref() == expected,
        "payload digest mismatch"
    );
    if let Some((_, checksum)) = prefix {
        let hex = expected
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        ensure!(
            checksum.eq_ignore_ascii_case(&hex),
            "Download prefix digest mismatch"
        );
    }
    ensure!(stream.read(&mut buffer[..1]).await? == 0, "trailing data");
    file.flush().await?;
    file.sync_all().await?;
    drop(file);
    path.persist_noclobber(destination)
        .map_err(|failure| failure.error)
        .context("publish received file")?;
    Ok(size)
}

pub(crate) async fn store_file_append(
    stream: &mut (impl tokio::io::AsyncRead + Unpin),
    part_path: &Path,
    destination: &Path,
    offset: u64,
    full_digest: Option<&str>,
    cancel: Option<&AtomicBool>,
    progress: Option<&ProgressCallback>,
) -> Result<u64> {
    use meldhop_protocol::STREAM_LIMIT;
    use tokio::io::{AsyncSeekExt, SeekFrom};
    ensure!(
        offset == 0 || full_digest.is_some(),
        "resume requires complete file digest"
    );
    let mut header = [0u8; 16];
    stream.read_exact(&mut header).await?;
    let total_size = u64::from_be_bytes(header[..8].try_into()?);
    let remaining_hdr = u64::from_be_bytes(header[8..16].try_into()?);
    ensure!(
        total_size <= STREAM_LIMIT,
        "payload exceeds 64 GiB stream limit"
    );
    ensure!(
        offset <= total_size && offset.checked_add(remaining_hdr) == Some(total_size),
        "resume range mismatch"
    );
    ensure!(!destination.try_exists()?, "destination already exists");
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(part_path)
        .await?;
    let existing_len = file.metadata().await?.len();
    ensure!(existing_len == offset, "partial file changed concurrently");
    file.seek(SeekFrom::Start(offset)).await?;
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut buffer = vec![0u8; BUFFER];
    let mut remaining = remaining_hdr;
    let mut current = offset;
    if let Some(cb) = progress {
        cb(current, total_size);
    }
    while remaining > 0 {
        ensure!(
            !cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)),
            "transfer cancelled"
        );
        let limit = remaining.min(BUFFER as u64) as usize;
        let count = stream.read(&mut buffer[..limit]).await?;
        ensure!(count != 0, "incomplete resumed payload");
        hash.update(&buffer[..count]);
        file.write_all(&buffer[..count]).await?;
        remaining -= count as u64;
        current += count as u64;
        if let Some(cb) = progress {
            cb(current, total_size);
        }
    }
    let mut expected = [0u8; 32];
    stream.read_exact(&mut expected).await?;
    ensure!(
        hash.finish().as_ref() == expected,
        "resumed payload digest mismatch"
    );
    ensure!(stream.read(&mut buffer[..1]).await? == 0, "trailing data");
    file.flush().await?;
    file.sync_all().await?;
    drop(file);
    if let Some(expected) = full_digest {
        let partial = part_path.to_path_buf();
        let actual = tokio::task::spawn_blocking(move || sha256_file_hex(&partial)).await??;
        if !actual.eq_ignore_ascii_case(expected) {
            // The source or prefix changed. A retry must start from zero.
            tokio::fs::remove_file(part_path).await?;
            bail!("complete file digest mismatch, retry from the beginning");
        }
    }
    ensure!(
        !cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)),
        "transfer cancelled"
    );
    let part = part_path.to_path_buf();
    let dest = destination.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<()> {
        if std::fs::hard_link(&part, &dest).is_ok() {
            let _ = std::fs::remove_file(&part);
            return Ok(());
        }
        let mut src = std::fs::File::open(&part)?;
        let mut dst = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
            .context("publish resumed file without overwriting")?;
        if let Err(err) = std::io::copy(&mut src, &mut dst).and_then(|_| dst.sync_all()) {
            drop(dst);
            let _ = std::fs::remove_file(&dest);
            return Err(err).context("copy resumed file across volumes");
        }
        drop(src);
        let _ = std::fs::remove_file(&part);
        Ok(())
    })
    .await??;
    Ok(total_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn resumed_pull_rejects_damaged_prefix_even_with_valid_suffix() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let part = tmp.path().join("partial");
        let dest = tmp.path().join("result");
        std::fs::write(&part, b"bad")?;
        let mut frame = Vec::from(7u64.to_be_bytes());
        frame.extend_from_slice(&4u64.to_be_bytes());
        frame.extend_from_slice(b"tail");
        frame.extend_from_slice(&sha256_bytes(b"tail"));
        let error = store_file_append(
            &mut frame.as_slice(),
            &part,
            &dest,
            3,
            Some(&sha256_hex(b"oldtail")),
            None,
            None,
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("complete file digest mismatch"));
        assert!(!dest.exists() && !part.exists());
        Ok(())
    }
    use tempfile::tempdir;

    fn receiver() -> Receiver {
        Receiver::bind("127.0.0.1:0".parse().unwrap()).unwrap()
    }

    fn copy_invitation(receiver: &Receiver) -> Invitation {
        Invitation::parse(&serde_json::to_vec(&receiver.invitation).unwrap()).unwrap()
    }

    async fn round_trip(data: &[u8]) {
        let dir = tempdir().unwrap();
        let source = dir.path().join("in");
        let output = dir.path().join("out");
        std::fs::write(&source, data).unwrap();
        let receiver = receiver();
        let invitation = copy_invitation(&receiver);
        let (received, sent) = tokio::join!(receiver.receive(&output), send(&invitation, &source));
        assert_eq!(received.unwrap(), data.len() as u64);
        assert_eq!(sent.unwrap(), data.len() as u64);
        assert_eq!(std::fs::read(output).unwrap(), data);
    }

    #[tokio::test]
    async fn download_prefix_enforces_manifest_frame_and_publication() -> Result<()> {
        let dir = tempdir()?;
        let dest = dir.path().join("prefix");
        let digest = sha256_bytes(b"abc");
        let checksum = sha256_hex(b"abc");
        let frame = [3u64.to_be_bytes().as_slice(), b"abc", &digest].concat();
        let mut wrong = frame.clone();
        wrong[9] ^= 1;
        let mut extra = frame.clone();
        extra.push(1);
        let cancel = AtomicBool::new(true);
        for (mut bytes, len, sha, flag) in [
            (&frame[..], 2, checksum.as_str(), None),
            (&frame[..], 3, "wrong", None),
            (&wrong[..], 3, &checksum, None),
            (&extra[..], 3, &checksum, None),
            (&frame[..10], 3, &checksum, None),
            (&frame[..], 3, &checksum, Some(&cancel)),
        ] {
            assert!(
                store_payload(&mut bytes, &dest, 3, Some((len, sha)), flag, None)
                    .await
                    .is_err()
            );
            assert_eq!(std::fs::read_dir(dir.path())?.count(), 0);
        }
        assert!(
            store_payload(&mut &frame[..], &dest, 2, None, None, None)
                .await
                .is_err()
        );
        assert_eq!(
            store_payload(&mut &frame[..], &dest, 3, Some((3, &checksum)), None, None).await?,
            3
        );
        assert!(
            store_payload(&mut &frame[..], &dest, 3, Some((3, &checksum)), None, None)
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&dest)?, b"abc");
        Ok(())
    }

    #[tokio::test]
    async fn binary_multiple_buffers() {
        round_trip(&(0..BUFFER * 3 + 1).map(|i| i as u8).collect::<Vec<_>>()).await;
    }

    #[tokio::test]
    async fn empty_file() {
        round_trip(&[]).await;
    }

    #[tokio::test]
    async fn rejected_credentials_do_not_consume_invitation() {
        let dir = tempdir().unwrap();
        let source = dir.path().join("in");
        let output = dir.path().join("out");
        std::fs::write(&source, b"private").unwrap();
        let rx = receiver();
        let good = copy_invitation(&rx);
        let mut wrong_secret = copy_invitation(&rx);
        wrong_secret.secret[0] ^= 1;
        let mut wrong_cert = copy_invitation(&rx);
        wrong_cert.certificate = receiver().invitation.certificate;
        let (received, ()) = tokio::join!(rx.receive(&output), async {
            for wrong in [&wrong_cert, &wrong_secret] {
                assert!(send(wrong, &source).await.is_err());
                assert!(!output.exists());
            }
            send(&good, &source).await.unwrap();
        });
        assert_eq!(received.unwrap(), 7);
    }

    // Exercise a real authenticated QUIC stream up to publication.
    async fn rejected_body(size: u64, body: &[u8], existing: bool) {
        let dir = tempdir().unwrap();
        let output = dir.path().join("out");
        let rx = receiver();
        let ticket = copy_invitation(&rx);
        let (result, ()) = tokio::join!(rx.receive(&output), async {
            let endpoint = client(&ticket).unwrap();
            let connection = endpoint
                .connect(ticket.address.into(), SERVER_NAME)
                .unwrap()
                .await
                .unwrap();
            let (mut tx, mut reply) = connection.open_bi().await.unwrap();
            if existing {
                std::fs::write(&output, b"original").unwrap();
            }
            tx.write_all(&ticket.secret).await.unwrap();
            tx.write_all(&size.to_be_bytes()).await.unwrap();
            tx.write_all(body).await.unwrap();
            tx.finish().unwrap();
            assert!(reply.read_to_end(32).await.unwrap_or_default().is_empty());
        });
        assert!(result.is_err());
        if existing {
            assert_eq!(std::fs::read(&output).unwrap(), b"original");
        } else {
            assert!(!output.exists());
        }
        assert_eq!(
            dir.path().read_dir().unwrap().count(),
            usize::from(existing)
        );
    }

    #[tokio::test]
    async fn incomplete_payload_is_removed() {
        rejected_body(17, b"partial", false).await;
    }

    #[tokio::test]
    async fn oversized_payload_is_rejected() {
        rejected_body(meldhop_protocol::LIMIT + 1, &[], false).await;
    }

    #[tokio::test]
    async fn invalid_digest_is_removed() {
        rejected_body(0, &[0; 32], false).await;
    }

    #[tokio::test]
    async fn trailing_data_is_rejected() {
        let mut body = digest::digest(&digest::SHA256, b"").as_ref().to_vec();
        body.push(1);
        rejected_body(0, &body, false).await;
    }

    #[tokio::test]
    async fn concurrent_destination_creation_is_preserved() {
        rejected_body(0, digest::digest(&digest::SHA256, b"").as_ref(), true).await;
    }
}
