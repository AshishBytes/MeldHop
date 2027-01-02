//! LocalSend HTTPS uses a self-signed certificate identified by the SHA-256
//! fingerprint in discovery. This binds the connection to the selected offer,
//! but does not authenticate discovery like MeldHop's paired-device protocol.
use super::*;
use anyhow::bail;

// Keep the same ring provider as the paired transport and Android builds.
#[allow(deprecated)]
fn provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_rustls::{
    TlsConnector,
    rustls::{
        self,
        client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        pki_types::{CertificateDer, ServerName, UnixTime},
    },
};

#[derive(Debug)]
struct AdvertisedCertificate(String);

impl ServerCertVerifier for AdvertisedCertificate {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if !meldhop_transfer::sha256_hex(leaf.as_ref()).eq_ignore_ascii_case(&self.0) {
            return Err(rustls::Error::General(
                "LocalSend certificate changed".into(),
            ));
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        msg: &[u8],
        cert: &CertificateDer<'_>,
        sig: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            msg,
            cert,
            sig,
            &provider().signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        msg: &[u8],
        cert: &CertificateDer<'_>,
        sig: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            msg,
            cert,
            sig,
            &provider().signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

// Separate, short-lived LocalSend key. Never expose the paired identity to LAN discovery.
pub(super) fn listener() -> Result<(String, tokio_rustls::TlsAcceptor)> {
    let key = rcgen::generate_simple_self_signed(vec!["meldhop.local".into()])?;
    let fingerprint = meldhop_transfer::sha256_hex(key.cert.der()).to_ascii_uppercase();
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(provider()))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(
            vec![key.cert.der().clone()],
            rustls::pki_types::PrivatePkcs8KeyDer::from(key.key_pair.serialize_der()).into(),
        )?;
    Ok((
        fingerprint,
        tokio_rustls::TlsAcceptor::from(Arc::new(config)),
    ))
}

pub(super) async fn accept(
    tcp: TcpStream,
    tls: Option<tokio_rustls::TlsAcceptor>,
) -> Result<Box<dyn Stream>> {
    match tls {
        Some(server) => Ok(Box::new(
            timeout(Duration::from_secs(8), server.accept(tcp)).await??,
        )),
        None => Ok(Box::new(tcp)),
    }
}

pub(super) trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

pub(super) async fn connect(
    addr: SocketAddrV4,
    target: &LocalSendDevice,
) -> Result<Box<dyn Stream>> {
    let tcp = timeout(Duration::from_secs(5), TcpStream::connect(addr)).await??;
    if target.protocol == "http" {
        return Ok(Box::new(tcp));
    }
    ensure!(target.protocol == "https", "Unsupported transfer protocol");
    let fingerprint = target.fingerprint.replace(':', "");
    ensure!(
        fingerprint.len() == 64 && fingerprint.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid LocalSend certificate fingerprint"
    );
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider()))
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AdvertisedCertificate(fingerprint)))
        .with_no_client_auth();
    let tls = TlsConnector::from(Arc::new(config));
    let connection = timeout(
        Duration::from_secs(6),
        tls.connect(ServerName::from(IpAddr::V4(*addr.ip())), tcp),
    )
    .await??;
    Ok(Box::new(connection))
}

// Some LocalSend implementations return a chunked JSON body. Read the
// declared length or final chunk instead of waiting for TLS socket closure.
pub(super) async fn response(stream: &mut dyn Stream, json: bool) -> Result<Vec<u8>> {
    use tokio::io::{AsyncBufReadExt, BufReader};
    let mut reader = BufReader::new(stream.take((MAX_JSON_BYTES + MAX_HEADER_BYTES) as u64));
    let mut lines = String::new();
    let mut count = None;
    let mut chunked = false;
    loop {
        let start = lines.len();
        ensure!(
            reader.read_line(&mut lines).await? > 0 && lines.len() <= MAX_HEADER_BYTES,
            "Invalid LocalSend headers"
        );
        let line = lines[start..].trim();
        if start == 0 {
            match line.split_whitespace().nth(1) {
                Some("204") => return Ok(Vec::new()),
                Some("200") => {}
                Some("401") => bail!("Enter the recipient’s PIN and try again"),
                Some("403") => bail!("Declined by receiver"),
                Some("429") => bail!("Too many attempts. Wait before retrying"),
                _ => bail!("Receiver rejected the request"),
            }
        } else if line.is_empty() {
            break;
        } else if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("content-length") {
                count = Some(value.trim().parse::<usize>()?);
            }
            if key.eq_ignore_ascii_case("transfer-encoding") {
                chunked = value.trim().eq_ignore_ascii_case("chunked");
            }
        }
    }
    if !json {
        return Ok(Vec::new());
    }
    let mut body = Vec::new();
    if chunked {
        loop {
            lines.clear();
            reader.read_line(&mut lines).await?;
            let size = usize::from_str_radix(lines.trim().split(';').next().unwrap_or(""), 16)?;
            if size == 0 {
                break;
            }
            ensure!(size <= MAX_JSON_BYTES - body.len(), "Reply too large");
            let start = body.len();
            body.resize(start + size, 0);
            reader.read_exact(&mut body[start..]).await?;
            let mut ending = [0; 2];
            reader.read_exact(&mut ending).await?;
            ensure!(&ending == b"\r\n", "Invalid chunk");
        }
    } else if let Some(len) = count {
        ensure!(len <= MAX_JSON_BYTES, "Reply too large");
        body.resize(len, 0);
        reader.read_exact(&mut body).await?;
    } else {
        reader.read_to_end(&mut body).await?;
        ensure!(body.len() <= MAX_JSON_BYTES, "Reply too large");
    }
    ensure!(!body.is_empty(), "Missing LocalSend response");
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn negotiated_https_requires_the_advertised_certificate() {
        Runtime::new().unwrap().block_on(async {
            let (fingerprint, server) = listener().unwrap();
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            let SocketAddr::V4(addr) = listener.local_addr().unwrap() else {
                unreachable!()
            };
            let task = tokio::spawn(async move {
                let mut tls = server
                    .accept(listener.accept().await.unwrap().0)
                    .await
                    .unwrap();
                tls.write_all(
                    b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n0\r\n\r\n",
                )
                .await
                .unwrap();
                tls.flush().await.unwrap();
                assert!(
                    server
                        .accept(listener.accept().await.unwrap().0)
                        .await
                        .is_err()
                );
            });
            let mut device = LocalSendDevice {
                alias: "Test".into(),
                version: "2.1".into(),
                device_model: None,
                device_type: None,
                fingerprint,
                port: addr.port(),
                protocol: "https".into(),
                download: false,
                ip: None,
                last_seen: None,
            };
            let mut tls = connect(addr, &device).await.unwrap();
            assert_eq!(response(&mut *tls, true).await.unwrap(), b"{}");
            device.fingerprint = "F".repeat(64);
            assert!(connect(addr, &device).await.is_err());
            task.await.unwrap();
        });
    }
}
