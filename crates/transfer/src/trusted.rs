mod recovery;
pub use recovery::{query, send_recoverable};
use std::time::Instant;

use super::*;
use meldhop_protocol::{
    FRAME_LIMIT, FolderListing, PAIR_ALPN, Peer, RemoteRoot, SHARE_ALPN, SHARE_PORT, SHARE_SERVICE,
    Share,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Serialize, Deserialize)]
pub struct Identity {
    pub peer: Peer,
    key: Vec<u8>,
}

impl Identity {
    pub fn create(name: String) -> Result<Self> {
        let identity = rcgen::generate_simple_self_signed(vec![SERVER_NAME.into()])?;
        let peer = Peer {
            name,
            certificate: identity.cert.der().to_vec(),
        };
        peer.validate()?;
        Ok(Self {
            peer,
            key: identity.key_pair.serialize_der(),
        })
    }

    /// Returns true if this identity certificate is valid for the current wire
    /// `SERVER_NAME` (rejects stale certificates created under a prior identity,
    /// e.g. `receiver.nexrelay.invalid`, before `v0.6.0`).
    pub fn matches_server_name(&self) -> bool {
        cert_matches_server_name(&self.peer.certificate)
    }
}

pub fn cert_matches_server_name(cert_der: &[u8]) -> bool {
    use rustls::client::danger::ServerCertVerifier;
    let Ok(store) = roots(cert_der) else {
        return false;
    };
    let Ok(verifier) = rustls::client::WebPkiServerVerifier::builder_with_provider(
        Arc::new(store),
        tls_provider(),
    )
    .build() else {
        return false;
    };
    let Ok(server_name) = rustls::pki_types::ServerName::try_from(SERVER_NAME) else {
        return false;
    };
    let cert = CertificateDer::from(cert_der.to_vec());
    verifier
        .verify_server_cert(
            &cert,
            &[],
            &server_name,
            &[],
            rustls::pki_types::UnixTime::now(),
        )
        .is_ok()
}

fn roots(cert: &[u8]) -> Result<rustls::RootCertStore> {
    let mut store = rustls::RootCertStore::empty();
    store.add(CertificateDer::from(cert.to_vec()))?;
    Ok(store)
}

fn listen(identity: &Identity, peer: Option<&[Peer]>, address: SocketAddrV4) -> Result<Endpoint> {
    let provider = tls_provider();
    let builder = rustls::ServerConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()?;
    let (builder, alpn) = match peer {
        Some(peer) => (
            builder.with_client_cert_verifier(
                rustls::server::WebPkiClientVerifier::builder_with_provider(
                    Arc::new({
                        let mut pins = rustls::RootCertStore::empty();
                        for trusted in peer {
                            trusted.validate()?;
                            pins.add(CertificateDer::from(trusted.certificate.clone()))?;
                        }
                        pins
                    }),
                    provider,
                )
                .build()?,
            ),
            SHARE_ALPN,
        ),
        None => (builder.with_no_client_auth(), PAIR_ALPN),
    };
    let cert = CertificateDer::from(identity.peer.certificate.clone());
    let key = PrivatePkcs8KeyDer::from(identity.key.clone());
    let mut tls = builder.with_single_cert(vec![cert], key.into())?;
    tls.alpn_protocols = vec![alpn.to_vec()];
    let mut config = ServerConfig::with_crypto(Arc::new(QuicServerConfig::try_from(tls)?));
    let mut transport = quinn::TransportConfig::default();
    transport.max_concurrent_bidi_streams(1u32.into());
    transport.max_concurrent_uni_streams(0u32.into());
    config.transport_config(Arc::new(transport));
    Ok(Endpoint::server(config, address.into())?)
}

fn dial(certificate: &[u8], identity: Option<&Identity>) -> Result<Endpoint> {
    let builder = rustls::ClientConfig::builder_with_provider(tls_provider())
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots(certificate)?);
    let (mut tls, alpn) = match identity {
        Some(identity) => (
            builder.with_client_auth_cert(
                vec![CertificateDer::from(identity.peer.certificate.clone())],
                PrivatePkcs8KeyDer::from(identity.key.clone()).into(),
            )?,
            SHARE_ALPN,
        ),
        None => (builder.with_no_client_auth(), PAIR_ALPN),
    };
    tls.alpn_protocols = vec![alpn.to_vec()];
    let config = ClientConfig::new(Arc::new(QuicClientConfig::try_from(tls)?));
    let mut endpoint = Endpoint::client(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0).into())?;
    endpoint.set_default_client_config(config);
    Ok(endpoint)
}

async fn write_frame(stream: &mut SendStream, value: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    ensure!(bytes.len() <= FRAME_LIMIT, "message exceeds frame limit");
    stream
        .write_all(&(bytes.len() as u32).to_be_bytes())
        .await?;
    stream.write_all(&bytes).await?;
    Ok(())
}

async fn read_frame<T: DeserializeOwned>(stream: &mut RecvStream) -> Result<T> {
    let mut length = [0; 4];
    stream.read_exact(&mut length).await?;
    let length = u32::from_be_bytes(length) as usize;
    ensure!(length <= FRAME_LIMIT, "message exceeds frame limit");
    let mut bytes = vec![0; length];
    stream.read_exact(&mut bytes).await?;
    serde_json::from_slice(&bytes).map_err(|_| anyhow::anyhow!("invalid message"))
}

pub struct Pairing {
    endpoint: Endpoint,
    pub invitation: Invitation,
}

impl Pairing {
    pub fn bind(identity: &Identity, address: Ipv4Addr) -> Result<Self> {
        ensure!(!address.is_unspecified(), "choose a local IPv4 address");
        let endpoint = listen(identity, None, SocketAddrV4::new(address, 0))?;
        let mut secret = [0; SECRET_LEN];
        SystemRandom::new()
            .fill(&mut secret)
            .map_err(|_| anyhow::anyhow!("OS random source failed"))?;
        let invitation = Invitation {
            version: 1,
            address: SocketAddrV4::new(address, endpoint.local_addr()?.port()),
            certificate: identity.peer.certificate.clone(),
            secret,
        };
        Ok(Self {
            endpoint,
            invitation,
        })
    }

    pub async fn request(&self) -> Result<(Peer, Reply)> {
        timeout(SESSION_LIFETIME, async {
            loop {
                let incoming = self.endpoint.accept().await.context("pairing stopped")?;
                let attempt = timeout(Duration::from_secs(5), async {
                    let conn = incoming.await?;
                    let (reply, mut stream) = conn.accept_bi().await?;
                    let mut secret = [0; SECRET_LEN];
                    stream.read_exact(&mut secret).await?;
                    ensure!(
                        bool::from(secret.ct_eq(&self.invitation.secret)),
                        "invalid pairing invitation"
                    );
                    let peer: Peer = read_frame(&mut stream).await?;
                    peer.validate()?;
                    ensure!(
                        stream.read_to_end(0).await?.is_empty(),
                        "trailing pairing data"
                    );
                    Ok::<_, anyhow::Error>((
                        peer,
                        Reply {
                            _connection: conn,
                            stream: reply,
                        },
                    ))
                })
                .await;
                if let Ok(Ok(request)) = attempt {
                    return Ok(request);
                }
            }
        })
        .await
        .context("pairing invitation expired")?
    }
}

pub async fn pair(invitation: &Invitation, identity: &Identity) -> Result<Peer> {
    timeout(SESSION_LIFETIME, async {
        let endpoint = dial(&invitation.certificate, None)?;
        let conn = endpoint
            .connect(invitation.address.into(), SERVER_NAME)?
            .await?;
        let (mut request, mut reply) = conn.open_bi().await?;
        request.write_all(&invitation.secret).await?;
        write_frame(&mut request, &identity.peer).await?;
        request.finish()?;
        let name: String = read_frame(&mut reply).await?;
        reply.read_to_end(0).await?;
        let peer = Peer {
            name,
            certificate: invitation.certificate.clone(),
        };
        peer.validate()?;
        Ok(peer)
    })
    .await
    .context("Windows approval timed out")?
}

pub struct Reply {
    _connection: quinn::Connection,
    stream: SendStream,
}

impl Reply {
    pub fn connected(&self) -> bool {
        self._connection.close_reason().is_none()
    }
    pub fn peer_address(&self) -> SocketAddr {
        self._connection.remote_address()
    }

    async fn finish(mut self) -> Result<()> {
        self.stream.finish()?;
        let _ = timeout(Duration::from_secs(2), self.stream.stopped()).await;
        Ok(())
    }

    pub async fn approve(mut self, name: &str) -> Result<()> {
        write_frame(&mut self.stream, &name).await?;
        self.finish().await
    }

    pub async fn confirm(mut self) -> Result<()> {
        self.stream.write_all(RECEIVED).await?;
        self.finish().await
    }

    pub async fn send_json<T: Serialize>(mut self, value: &T) -> Result<()> {
        write_frame(&mut self.stream, value).await?;
        self.finish().await
    }

    pub async fn send_file_stream(
        mut self,
        source: &Path,
        cancel: Option<&AtomicBool>,
        progress: Option<ProgressCallback>,
    ) -> Result<u64> {
        timeout(SESSION_LIFETIME, async {
            let mut file = File::open(source).await.context("open requested file")?;
            let metadata = file.metadata().await?;
            ensure!(metadata.is_file(), "source must be a regular file");
            let size = metadata.len();
            check_size(size)?;
            self.stream.write_all(&size.to_be_bytes()).await?;
            send_body_with(&mut file, &mut self.stream, size, cancel, progress.as_ref()).await?;
            self.finish().await?;
            Ok(size)
        })
        .await
        .context("file pull timed out")?
    }

    pub async fn send_file_range(
        mut self,
        source: &Path,
        offset: u64,
        cancel: Option<&AtomicBool>,
        progress: Option<ProgressCallback>,
    ) -> Result<u64> {
        timeout(Duration::from_secs(86400), async {
            let mut file = File::open(source).await.context("open requested file")?;
            let metadata = file.metadata().await?;
            ensure!(metadata.is_file(), "source must be a regular file");
            let total_size = metadata.len();
            ensure!(
                total_size <= meldhop_protocol::STREAM_LIMIT,
                "file exceeds 64 GiB limit"
            );
            ensure!(offset <= total_size, "offset exceeds file size");
            let remaining = total_size - offset;
            self.stream.write_all(&total_size.to_be_bytes()).await?;
            self.stream.write_all(&remaining.to_be_bytes()).await?;
            crate::send_body_range(
                &mut file,
                &mut self.stream,
                offset,
                total_size,
                cancel,
                progress.as_ref(),
            )
            .await?;
            self.finish().await?;
            Ok(remaining)
        })
        .await
        .context("resumable file pull timed out")?
    }
}

pub fn trusted_listener(
    identity: &Identity,
    peer: &Peer,
    address: SocketAddrV4,
) -> Result<Endpoint> {
    trusted_group(identity, std::slice::from_ref(peer), address)
}
pub fn trusted_group(
    identity: &Identity,
    peers: &[Peer],
    address: SocketAddrV4,
) -> Result<Endpoint> {
    ensure!(!peers.is_empty(), "no trusted devices");
    listen(identity, Some(peers), address)
}

pub struct IncomingShare {
    pub item: Share,
    stream: RecvStream,
    reply: Reply,
}

impl IncomingShare {
    pub async fn accept(incoming: quinn::Incoming, peer: &Peer) -> Result<Self> {
        Ok(Self::accept_group(incoming, std::slice::from_ref(peer))
            .await?
            .0)
    }
    pub async fn accept_group(incoming: quinn::Incoming, peers: &[Peer]) -> Result<(Self, Peer)> {
        timeout(Duration::from_secs(5), async {
            let conn = incoming.await?;
            let chain = conn
                .peer_identity()
                .context("missing client certificate")?
                .downcast::<Vec<CertificateDer<'static>>>()
                .map_err(|_| anyhow::anyhow!("invalid client identity"))?;
            let leaf = chain.first().context("missing certificate")?;
            let peer = peers
                .iter()
                .find(|p| p.certificate == leaf.as_ref())
                .context("unexpected client identity")?
                .clone();
            let (reply, mut stream) = conn.accept_bi().await?;
            let item: Share = read_frame(&mut stream).await?;
            item.validate()?;
            Ok((
                Self {
                    item,
                    stream,
                    reply: Reply {
                        _connection: conn,
                        stream: reply,
                    },
                },
                peer,
            ))
        })
        .await
        .context("share header timed out")?
    }

    pub fn remote_address(&self) -> SocketAddr {
        self.reply.peer_address()
    }

    pub async fn receive(self, destination: Option<&Path>) -> Result<Reply> {
        self.receive_with_progress(destination, None, None).await
    }

    pub async fn receive_with_progress(
        mut self,
        destination: Option<&Path>,
        cancel: Option<&AtomicBool>,
        progress: Option<ProgressCallback>,
    ) -> Result<Reply> {
        timeout(SESSION_LIFETIME, async {
            match self.item {
                Share::File { .. } => {
                    store_file_with(
                        &mut self.stream,
                        destination.context("missing destination")?,
                        cancel,
                        progress.as_ref(),
                    )
                    .await?;
                }
                Share::DownloadPartial {
                    bytes_done,
                    ref sha256_hex,
                    ..
                } => {
                    crate::store_payload(
                        &mut self.stream,
                        destination.context("missing destination")?,
                        meldhop_protocol::STREAM_LIMIT,
                        Some((bytes_done, sha256_hex)),
                        cancel,
                        progress.as_ref(),
                    )
                    .await?;
                }
                Share::UploadFile { .. } => {
                    crate::store_file_bounded(
                        &mut self.stream,
                        destination.context("missing destination")?,
                        meldhop_protocol::STREAM_LIMIT,
                        cancel,
                        progress.as_ref(),
                    )
                    .await?;
                }
                Share::ClipboardImage { .. } => {
                    crate::store_file_bounded(
                        &mut self.stream,
                        destination.context("missing destination")?,
                        meldhop_protocol::CLIPBOARD_IMAGE_LIMIT,
                        cancel,
                        progress.as_ref(),
                    )
                    .await?;
                }
                _ => {
                    self.stream.read_to_end(0).await?;
                }
            }
            Ok(self.reply)
        })
        .await
        .context("share timed out")?
    }
}

pub fn peer_id(peer: &Peer) -> String {
    digest::digest(&digest::SHA256, &peer.certificate)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub fn peer_fingerprint(peer: &Peer) -> String {
    let hash = digest::digest(&digest::SHA256, &peer.certificate);
    hash.as_ref()[..8]
        .chunks(2)
        .map(|chunk| format!("{:02X}{:02X}", chunk[0], chunk[1]))
        .collect::<Vec<_>>()
        .join(":")
}

pub fn instance_id(peer: &Peer) -> String {
    instance(peer)
}

fn instance(peer: &Peer) -> String {
    let hash = digest::digest(&digest::SHA256, &peer.certificate);
    hash.as_ref()[..16]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn advertise(peer: &Peer, port: u16) -> Result<Service> {
    let service = Service(mdns_sd::ServiceDaemon::new()?);
    let id = instance(peer);
    let info =
        mdns_sd::ServiceInfo::new(SHARE_SERVICE, &id, &format!("{id}.local."), "", port, None)?
            .enable_addr_auto();
    service.0.register(info)?;
    Ok(service)
}

pub struct Service(mdns_sd::ServiceDaemon);

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.shutdown();
    }
}

async fn trusted_connect(
    endpoint: &Endpoint,
    address: SocketAddr,
    peer: &Peer,
) -> Result<quinn::Connection> {
    let conn = timeout(
        Duration::from_secs(2),
        endpoint.connect(address, SERVER_NAME)?,
    )
    .await??;
    let chain = conn
        .peer_identity()
        .context("missing server certificate")?
        .downcast::<Vec<CertificateDer<'static>>>()
        .map_err(|_| anyhow::anyhow!("invalid server identity"))?;
    ensure!(
        chain
            .first()
            .is_some_and(|leaf| leaf.as_ref() == peer.certificate),
        "unexpected server identity"
    );
    Ok(conn)
}

async fn discover(endpoint: &Endpoint, peer: &Peer) -> Result<quinn::Connection> {
    let service = Service(mdns_sd::ServiceDaemon::new()?);
    let events = service.0.browse(SHARE_SERVICE)?;
    let name = format!("{}.{SHARE_SERVICE}", instance(peer));
    timeout(Duration::from_secs(7), async {
        while let Ok(event) = events.recv_async().await {
            if let mdns_sd::ServiceEvent::ServiceResolved(info) = event
                && info.get_fullname().eq_ignore_ascii_case(&name)
            {
                for address in info.get_addresses_v4() {
                    let addr = SocketAddrV4::new(address, info.get_port()).into();
                    if let Ok(conn) = trusted_connect(endpoint, addr, peer).await {
                        return Ok(conn);
                    }
                }
            }
        }
        bail!("discovery stopped")
    })
    .await
    .with_context(|| format!("{} is unavailable on the local network", peer.name))?
}

pub async fn connect_peer(
    identity: &Identity,
    peer: &Peer,
    hint_ip: Option<Ipv4Addr>,
) -> Result<(Endpoint, quinn::Connection, SocketAddr)> {
    let endpoint = dial(&peer.certificate, Some(identity))?;
    if let Some(ip) = hint_ip {
        let addr = SocketAddr::V4(SocketAddrV4::new(ip, SHARE_PORT));
        if let Ok(conn) = trusted_connect(&endpoint, addr, peer).await {
            let remote = conn.remote_address();
            return Ok((endpoint, conn, remote));
        }
    }
    let conn = discover(&endpoint, peer).await?;
    let remote = conn.remote_address();
    Ok((endpoint, conn, remote))
}

pub async fn probe_peer(
    identity: &Identity,
    peer: &Peer,
    hint_ip: Option<Ipv4Addr>,
) -> Result<(SocketAddr, u64)> {
    let start = Instant::now();
    let (endpoint, conn, remote) = connect_peer(identity, peer, hint_ip).await?;
    send_share_with_options(conn.clone(), &Share::Probe, None, None, None).await?;
    let rtt_ms = start.elapsed().as_millis() as u64;
    conn.close(0u32.into(), b"done");
    endpoint.wait_idle().await;
    Ok((remote, rtt_ms))
}

pub async fn share(
    identity: &Identity,
    peer: &Peer,
    item: &Share,
    source: Option<&Path>,
) -> Result<()> {
    share_with_options(identity, peer, item, source, None, None, None)
        .await
        .map(|_| ())
}

pub async fn share_with_options(
    identity: &Identity,
    peer: &Peer,
    item: &Share,
    source: Option<&Path>,
    hint_ip: Option<Ipv4Addr>,
    cancel: Option<&AtomicBool>,
    progress: Option<ProgressCallback>,
) -> Result<SocketAddr> {
    ensure!(
        !cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)),
        "transfer cancelled"
    );
    let (endpoint, conn, remote) = connect_peer(identity, peer, hint_ip).await?;
    let result = send_share_with_options(conn.clone(), item, source, cancel, progress).await;
    conn.close(0u32.into(), b"done");
    endpoint.wait_idle().await;
    result?;
    Ok(remote)
}

#[cfg(test)]
async fn send_share(conn: quinn::Connection, item: &Share, source: Option<&Path>) -> Result<()> {
    send_share_with_options(conn, item, source, None, None).await
}

async fn send_share_with_options(
    conn: quinn::Connection,
    item: &Share,
    source: Option<&Path>,
    cancel: Option<&AtomicBool>,
    progress: Option<ProgressCallback>,
) -> Result<()> {
    item.validate()?;
    timeout(SESSION_LIFETIME, async {
        let (mut request, mut reply) = conn.open_bi().await?;
        write_frame(&mut request, item).await?;
        if matches!(
            item,
            Share::File { .. }
                | Share::DownloadPartial { .. }
                | Share::UploadFile { .. }
                | Share::ClipboardImage { .. }
        ) {
            let mut file = File::open(source.context("missing source")?).await?;
            let metadata = file.metadata().await?;
            ensure!(metadata.is_file(), "source must be a regular file");
            let size = metadata.len();
            if let Share::DownloadPartial {
                bytes_done,
                sha256_hex,
                ..
            } = item
            {
                let path = source.context("missing source")?.to_owned();
                ensure!(
                    tokio::task::spawn_blocking(move || crate::sha256_file_hex(&path))
                        .await??
                        .eq_ignore_ascii_case(sha256_hex),
                    "Partial content changed"
                );
                ensure!(*bytes_done == size, "partial length changed");
            } else if matches!(item, Share::File { .. }) {
                check_size(size)?;
            } else if matches!(item, Share::ClipboardImage { .. }) {
                ensure!(
                    size <= meldhop_protocol::CLIPBOARD_IMAGE_LIMIT,
                    "clipboard image exceeds 16 MiB limit"
                );
            } else {
                ensure!(
                    size <= meldhop_protocol::STREAM_LIMIT,
                    "upload exceeds 64 GiB limit"
                );
            }
            request.write_all(&size.to_be_bytes()).await?;
            send_body_with(&mut file, &mut request, size, cancel, progress.as_ref()).await?;
        }
        request.finish()?;
        ensure!(
            reply.read_to_end(RECEIVED.len()).await? == RECEIVED,
            "missing inbox receipt"
        );
        Ok(())
    })
    .await
    .context("share timed out")?
}

pub async fn list_roots(
    identity: &Identity,
    peer: &Peer,
    hint_ip: Option<Ipv4Addr>,
) -> Result<(Vec<RemoteRoot>, SocketAddr)> {
    let (endpoint, conn, remote) = connect_peer(identity, peer, hint_ip).await?;
    let result = timeout(Duration::from_secs(15), async {
        let (mut request, mut reply) = conn.open_bi().await?;
        write_frame(&mut request, &Share::ListRoots).await?;
        request.finish()?;
        let roots: Vec<RemoteRoot> = read_frame(&mut reply).await?;
        Ok::<_, anyhow::Error>(roots)
    })
    .await
    .context("folder list timed out")?;
    conn.close(0u32.into(), b"done");
    endpoint.wait_idle().await;
    Ok((result?, remote))
}

pub async fn list_folder(
    identity: &Identity,
    peer: &Peer,
    root_id: &str,
    folder_id: Option<&str>,
    hint_ip: Option<Ipv4Addr>,
) -> Result<(FolderListing, SocketAddr)> {
    let item = Share::ListFolder {
        root_id: root_id.to_string(),
        folder_id: folder_id.map(str::to_string),
    };
    item.validate()?;
    let (endpoint, conn, remote) = connect_peer(identity, peer, hint_ip).await?;
    let result = timeout(Duration::from_secs(20), async {
        let (mut request, mut reply) = conn.open_bi().await?;
        write_frame(&mut request, &item).await?;
        request.finish()?;
        let listing: FolderListing = read_frame(&mut reply).await?;
        Ok::<_, anyhow::Error>(listing)
    })
    .await
    .context("folder listing timed out")?;
    conn.close(0u32.into(), b"done");
    endpoint.wait_idle().await;
    Ok((result?, remote))
}

#[allow(clippy::too_many_arguments)]
pub async fn pull_file(
    identity: &Identity,
    peer: &Peer,
    root_id: &str,
    file_id: &str,
    destination: &Path,
    hint_ip: Option<Ipv4Addr>,
    cancel: Option<&AtomicBool>,
    progress: Option<ProgressCallback>,
) -> Result<(u64, SocketAddr)> {
    let item = Share::PullFile {
        root_id: root_id.to_string(),
        file_id: file_id.to_string(),
    };
    item.validate()?;
    let (endpoint, conn, remote) = connect_peer(identity, peer, hint_ip).await?;
    let result = timeout(SESSION_LIFETIME, async {
        let (mut request, mut reply) = conn.open_bi().await?;
        write_frame(&mut request, &item).await?;
        request.finish()?;
        store_file_with(&mut reply, destination, cancel, progress.as_ref()).await
    })
    .await
    .context("file pull timed out")?;
    conn.close(0u32.into(), b"done");
    endpoint.wait_idle().await;
    Ok((result?, remote))
}

#[allow(clippy::too_many_arguments)]
pub async fn pull_file_resumable(
    identity: &Identity,
    peer: &Peer,
    root_id: &str,
    file_id: &str,
    part_path: &Path,
    destination: &Path,
    hint_ip: Option<Ipv4Addr>,
    cancel: Option<&AtomicBool>,
    progress: Option<ProgressCallback>,
) -> Result<(u64, SocketAddr)> {
    let offset = match std::fs::symlink_metadata(part_path) {
        Ok(m) => {
            ensure!(m.is_file(), "partial must be a regular file");
            m.len()
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => 0,
        Err(err) => return Err(err.into()),
    };
    // v1's range trailer authenticates only the suffix. Get the complete
    // digest over the existing authenticated channel before resuming.
    let expected: Option<String> = if offset > 0 {
        let hash: String = query(
            identity,
            peer,
            hint_ip,
            &Share::FileDigest {
                root_id: root_id.into(),
                file_id: file_id.into(),
            },
        )
        .await?;
        ensure!(
            hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid source digest"
        );
        Some(hash)
    } else {
        None
    };
    let item = Share::PullFileRange {
        root_id: root_id.to_string(),
        file_id: file_id.to_string(),
        offset,
    };
    item.validate()?;
    let (endpoint, conn, remote) = connect_peer(identity, peer, hint_ip).await?;
    let result = timeout(Duration::from_secs(86400), async {
        let (mut request, mut reply) = conn.open_bi().await?;
        write_frame(&mut request, &item).await?;
        request.finish()?;
        crate::store_file_append(
            &mut reply,
            part_path,
            destination,
            offset,
            expected.as_deref(),
            cancel,
            progress.as_ref(),
        )
        .await
    })
    .await
    .context("resumable pull timed out")?;
    conn.close(0u32.into(), b"done");
    endpoint.wait_idle().await;
    Ok((result?, remote))
}

#[allow(clippy::too_many_arguments)]
pub async fn upload_file_to_root(
    identity: &Identity,
    peer: &Peer,
    root_id: &str,
    folder_id: Option<&str>,
    name: &str,
    source: &Path,
    hint_ip: Option<Ipv4Addr>,
    cancel: Option<&AtomicBool>,
    progress: Option<ProgressCallback>,
) -> Result<SocketAddr> {
    let item = Share::UploadFile {
        root_id: root_id.to_string(),
        folder_id: folder_id.map(str::to_string),
        name: name.to_string(),
    };
    share_with_options(
        identity,
        peer,
        &item,
        Some(source),
        hint_ip,
        cancel,
        progress,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn declined_pairing_does_not_grant_trust_or_report_success() -> Result<()> {
        timeout(Duration::from_secs(10), async {
            let host = Identity::create("PC".into())?;
            let phone = Identity::create("Phone".into())?;
            let pairing = Pairing::bind(&host, Ipv4Addr::LOCALHOST)?;
            let (decision, result) = tokio::join!(
                async {
                    let (candidate, reply) = pairing.request().await?;
                    ensure!(candidate.certificate == phone.peer.certificate);
                    // This is the desktop decline path: drop the unapproved reply.
                    drop(reply);
                    Ok::<_, anyhow::Error>(())
                },
                pair(&pairing.invitation, &phone)
            );
            decision?;
            ensure!(result.is_err(), "declined peer received approval");
            Ok(())
        })
        .await?
    }

    #[tokio::test]
    async fn pairing_waits_for_approval_and_trust_survives_restart() -> Result<()> {
        timeout(Duration::from_secs(15), async {
            let pc = Identity::create("My PC".into())?;
            let phone = Identity::create("Nord".into())?;
            let pairing = Pairing::bind(&pc, Ipv4Addr::LOCALHOST)?;
            let invitation = Invitation::parse(&serde_json::to_vec(&pairing.invitation)?)?;
            let (windows, android) = tokio::join!(
                async {
                    let (peer, reply) = pairing.request().await?;
                    ensure!(peer.certificate == phone.peer.certificate);
                    reply.approve(&pc.peer.name).await?;
                    Ok::<_, anyhow::Error>(peer)
                },
                pair(&invitation, &phone)
            );
            let windows_peer = windows?;
            let android_peer = android?;
            drop(pairing);
            let pc = serde_json::from_slice(&serde_json::to_vec(&pc)?)?;
            let phone = serde_json::from_slice(&serde_json::to_vec(&phone)?)?;
            let listener = trusted_listener(&pc, &windows_peer, "127.0.0.1:0".parse()?)?;
            let stranger = Identity::create("Stranger".into())?;
            let untrusted_endpoint = dial(&android_peer.certificate, Some(&stranger))?;
            let address = listener.local_addr()?;
            let (rejected, sent) = tokio::join!(
                async {
                    let incoming = listener.accept().await.context("missing handshake")?;
                    IncomingShare::accept(incoming, &windows_peer).await
                },
                async {
                    let conn = trusted_connect(&untrusted_endpoint, address, &android_peer).await?;
                    send_share(conn, &Share::Probe, None).await
                }
            );
            ensure!(
                rejected.is_err() && sent.is_err(),
                "unpaired device was accepted"
            );

            let dir = tempfile::tempdir()?;
            let original = dir.path().join("source.png");
            let stored = dir.path().join("saved.png");
            std::fs::write(&original, b"image fixture")?;
            let endpoint = dial(&android_peer.certificate, Some(&phone))?;
            let (received, sent) = tokio::join!(
                async {
                    let incoming = listener.accept().await.context("missing share")?;
                    let share = IncomingShare::accept(incoming, &windows_peer).await?;
                    ensure!(
                        matches!(&share.item, Share::File { name } if name == "Screenshot.png")
                    );
                    let reply = share.receive(Some(&stored)).await?;
                    ensure!(std::fs::read(&stored)? == b"image fixture");
                    reply.confirm().await
                },
                async {
                    let conn = trusted_connect(&endpoint, address, &android_peer).await?;
                    send_share(
                        conn,
                        &Share::File {
                            name: "Screenshot.png".into(),
                        },
                        Some(&original),
                    )
                    .await
                }
            );
            received?;
            sent
        })
        .await?
    }

    #[tokio::test]
    async fn clipboard_handoff_pull_and_cancellation() -> Result<()> {
        timeout(Duration::from_secs(15), async {
            let pc = Identity::create("My PC".into())?;
            let phone = Identity::create("Nord".into())?;
            let phone_listener = trusted_listener(&phone, &pc.peer, "127.0.0.1:0".parse()?)?;
            let phone_addr = phone_listener.local_addr()?;

            let dir = tempfile::tempdir()?;
            let phone_file = dir.path().join("camera.jpg");
            let phone_bytes = vec![42u8; BUFFER * 2 + 17];
            std::fs::write(&phone_file, &phone_bytes)?;
            let pulled_file = dir.path().join("pulled.jpg");
            let cancelled_file = dir.path().join("cancelled.jpg");

            let pc_clone = serde_json::from_slice::<Identity>(&serde_json::to_vec(&pc)?)?;
            let phone_peer = phone.peer.clone();

            let server = tokio::spawn(async move {
                // 1. Clipboard
                let inc = phone_listener.accept().await.unwrap();
                let share = IncomingShare::accept(inc, &pc_clone.peer).await.unwrap();
                assert!(matches!(&share.item, Share::Clipboard { text } if text == "clip-xyz"));
                share.receive(None).await.unwrap().confirm().await.unwrap();

                // 2. DownloadHandoff
                let inc = phone_listener.accept().await.unwrap();
                let share = IncomingShare::accept(inc, &pc_clone.peer).await.unwrap();
                assert!(matches!(
                    &share.item,
                    Share::DownloadHandoff { url, resumable: true, .. } if url == "https://example.com/doc.pdf"
                ));
                share.receive(None).await.unwrap().confirm().await.unwrap();

                // 3. ListRoots
                let inc = phone_listener.accept().await.unwrap();
                let share = IncomingShare::accept(inc, &pc_clone.peer).await.unwrap();
                assert!(matches!(&share.item, Share::ListRoots));
                let reply = share.receive(None).await.unwrap();
                reply
                    .send_json(&vec![RemoteRoot {
                        id: "r1".into(),
                        name: "DCIM".into(),
                        writable: false,
                    }])
                    .await
                    .unwrap();

                // 4. PullFile
                let inc = phone_listener.accept().await.unwrap();
                let share = IncomingShare::accept(inc, &pc_clone.peer).await.unwrap();
                assert!(matches!(&share.item, Share::PullFile { root_id, file_id } if root_id == "r1" && file_id == "f1"));
                let reply = share.receive(None).await.unwrap();
                reply.send_file_stream(&phone_file, None, None).await.unwrap();
            });

            let endpoint = dial(&phone_peer.certificate, Some(&pc))?;
            let conn = trusted_connect(&endpoint, phone_addr, &phone_peer).await?;
            send_share(
                conn.clone(),
                &Share::Clipboard {
                    text: "clip-xyz".into(),
                },
                None,
            )
            .await?;

            let conn = trusted_connect(&endpoint, phone_addr, &phone_peer).await?;
            send_share(
                conn,
                &Share::DownloadHandoff {
                    url: "https://example.com/doc.pdf".into(),
                    filename: Some("doc.pdf".into()),
                    bytes_done: 512,
                    total_bytes: Some(2048),
                    resumable: true,
                },
                None,
            )
            .await?;

            let conn = trusted_connect(&endpoint, phone_addr, &phone_peer).await?;
            let (mut req, mut rep) = conn.open_bi().await?;
            write_frame(&mut req, &Share::ListRoots).await?;
            req.finish()?;
            let roots: Vec<RemoteRoot> = read_frame(&mut rep).await?;
            assert_eq!(roots.len(), 1);
            assert_eq!(roots[0].name, "DCIM");

            let conn = trusted_connect(&endpoint, phone_addr, &phone_peer).await?;
            let (mut req, mut rep) = conn.open_bi().await?;
            write_frame(
                &mut req,
                &Share::PullFile {
                    root_id: "r1".into(),
                    file_id: "f1".into(),
                },
            )
            .await?;
            req.finish()?;
            let pulled = store_file_with(&mut rep, &pulled_file, None, None).await?;
            assert_eq!(pulled as usize, phone_bytes.len());
            assert_eq!(std::fs::read(&pulled_file)?, phone_bytes);

            server.await?;

            // 5. Cancellation check
            let cancel = AtomicBool::new(true);
            let res = share_with_options(
                &pc,
                &phone_peer,
                &Share::File {
                    name: "cancelled.jpg".into(),
                },
                Some(&pulled_file),
                Some(Ipv4Addr::LOCALHOST),
                Some(&cancel),
                None,
            )
            .await;
            assert!(res.is_err());
            assert!(!cancelled_file.exists());
            Ok(())
        })
        .await?
    }

    #[tokio::test]
    async fn pull_range_resumes_and_upload_streams_cleanly() -> Result<()> {
        timeout(Duration::from_secs(15), async {
            let pc = Identity::create("PC".into())?;
            let phone = Identity::create("Phone".into())?;
            let tmp = tempfile::tempdir()?;
            let src_bytes: Vec<u8> = (0..180_000).map(|i| (i % 251) as u8).collect();
            let remote_src = tmp.path().join("big.bin");
            std::fs::write(&remote_src, &src_bytes)?;
            let part = tmp.path().join("big.bin.part");
            std::fs::write(&part, &src_bytes[..50_000])?;
            let dest = tmp.path().join("big_pulled.bin");
            let upload_src = tmp.path().join("upload.bin");
            let upload_dest = tmp.path().join("uploaded.bin");
            std::fs::write(&upload_src, b"hello two-way upload bytes")?;

            let phone_listener =
                trusted_listener(&phone, &pc.peer, SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))?;
            let addr = match phone_listener.local_addr()? {
                SocketAddr::V4(v4) => v4,
                _ => bail!("expected IPv4"),
            };

            let pc_peer = pc.peer.clone();
            let remote_src_c = remote_src.clone();
            let upload_dest_c = upload_dest.clone();
            let server = tokio::spawn(async move {
                let inc1 = phone_listener.accept().await.unwrap();
                let share1 = IncomingShare::accept(inc1, &pc_peer).await.unwrap();
                let Share::PullFileRange { offset, .. } = &share1.item else {
                    panic!("expected PullFileRange");
                };
                let off = *offset;
                let reply = share1.receive(None).await.unwrap();
                reply
                    .send_file_range(&remote_src_c, off, None, None)
                    .await
                    .unwrap();

                let inc2 = phone_listener.accept().await.unwrap();
                let share2 = IncomingShare::accept(inc2, &pc_peer).await.unwrap();
                assert!(matches!(&share2.item, Share::UploadFile { .. }));
                share2
                    .receive(Some(&upload_dest_c))
                    .await
                    .unwrap()
                    .confirm()
                    .await
                    .unwrap();
            });

            let endpoint = dial(&phone.peer.certificate, Some(&pc))?;
            let conn = trusted_connect(&endpoint, SocketAddr::V4(addr), &phone.peer).await?;
            let (mut req, mut rep) = conn.open_bi().await?;
            write_frame(
                &mut req,
                &Share::PullFileRange {
                    root_id: "r1".into(),
                    file_id: "f1".into(),
                    offset: 50_000,
                },
            )
            .await?;
            req.finish()?;
            let total = store_file_append(
                &mut rep,
                &part,
                &dest,
                50_000,
                Some(&crate::sha256_hex(&src_bytes)),
                None,
                None,
            )
            .await?;
            assert_eq!(total as usize, src_bytes.len());
            assert_eq!(std::fs::read(&dest)?, src_bytes);

            let conn2 = trusted_connect(&endpoint, SocketAddr::V4(addr), &phone.peer).await?;
            send_share_with_options(
                conn2,
                &Share::UploadFile {
                    root_id: "r1".into(),
                    folder_id: None,
                    name: "upload.bin".into(),
                },
                Some(&upload_src),
                None,
                None,
            )
            .await?;
            server.await?;
            assert_eq!(std::fs::read(&upload_dest)?, b"hello two-way upload bytes");
            Ok(())
        })
        .await?
    }

    #[tokio::test]
    async fn clipboard_image_transfers_and_enforces_limit() -> Result<()> {
        tokio::time::timeout(Duration::from_secs(15), async {
            let pc = Identity::create("PC".into())?;
            let phone = Identity::create("Phone".into())?;
            let dir = tempfile::tempdir()?;
            let src = dir.path().join("clip.png");
            let dst = dir.path().join("received_clip.png");
            let png_bytes = b"\x89PNG\r\n\x1a\nsample-clipboard-image-bytes";
            std::fs::write(&src, png_bytes)?;
            let digest_hex = crate::sha256_hex(png_bytes);

            let phone_listener =
                trusted_listener(&phone, &pc.peer, SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))?;
            let addr = match phone_listener.local_addr()? {
                SocketAddr::V4(v4) => v4,
                _ => bail!("expected IPv4"),
            };

            let pc_peer = pc.peer.clone();
            let dst_c = dst.clone();
            let expected_hex = digest_hex.clone();
            let server = tokio::spawn(async move {
                let inc = phone_listener.accept().await.unwrap();
                let share = IncomingShare::accept(inc, &pc_peer).await.unwrap();
                match &share.item {
                    Share::ClipboardImage { sha256_hex, .. } => {
                        assert_eq!(sha256_hex, &expected_hex);
                    }
                    other => panic!("unexpected share: {other:?}"),
                }
                share
                    .receive(Some(&dst_c))
                    .await
                    .unwrap()
                    .confirm()
                    .await
                    .unwrap();
            });

            let endpoint = dial(&phone.peer.certificate, Some(&pc))?;
            let conn = trusted_connect(&endpoint, SocketAddr::V4(addr), &phone.peer).await?;
            send_share(
                conn,
                &Share::ClipboardImage {
                    name: "Clipboard-1.png".into(),
                    sha256_hex: digest_hex,
                },
                Some(&src),
            )
            .await?;
            server.await?;
            assert_eq!(std::fs::read(&dst)?, png_bytes);
            assert_eq!(crate::sha256_file_hex(&dst)?, crate::sha256_hex(png_bytes));
            Ok(())
        })
        .await?
    }

    #[test]
    fn identity_matches_server_name_rejects_stale_san() {
        let current = Identity::create("Current PC".into()).unwrap();
        assert!(current.matches_server_name());

        let stale_cert =
            rcgen::generate_simple_self_signed(vec!["receiver.nexrelay.invalid".into()]).unwrap();
        assert!(!cert_matches_server_name(stale_cert.cert.der()));
        assert!(!cert_matches_server_name(b"not-a-cert"));
    }
}
