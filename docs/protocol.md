# Single-file protocol v1

## Invitation and session

The receiver chooses the output path, binds a local IPv4 UDP socket, and creates a fresh certificate, private key and 32 random bytes using the platform random source through ring. A locally delivered JSON invitation contains `version` (1), `address` (IPv4:port string), `certificate` (DER octets) and `secret` (32 octets). The parser limits input to 8192 bytes. This file is a bearer credential. Anyone who copies it during the session can send a file. Deliver it over an authorized USB pairing channel for the demo and keep its containing directory private.

The sender uses the invitation certificate as its sole TLS trust anchor, validates the fixed SAN `receiver.nexrelay.invalid` and negotiates ALPN `nexrelay/file/1`. The SAN is a TLS identity string and is never resolved. The client opens one bidirectional stream after the QUIC handshake. The receiver checks the secret in constant time. An unrelated certificate or another invitation's secret fails authentication. Early data is disabled.

## Stream layout

The Windows `receive-qr` command encodes the same JSON invitation as a local SVG QR. The Android app scans it directly from the Windows display. The SVG contains a live credential until the invitation expires or the receiver ends.

| Sender field | Encoding |
| --- | --- |
| Invitation secret | 32 bytes |
| Payload length | Unsigned 64-bit big-endian byte count, maximum 1 GiB |
| Payload | Exactly the declared byte count |
| Digest | 32 raw SHA-256 bytes over the payload |
| End | QUIC stream FIN |

The receiver stages the payload beside the chosen destination. It validates the digest and FIN, flushes and syncs the file, and publishes it with no-clobber semantics. The sender has no influence over the output path. Success on the reverse stream is the six ASCII bytes `stored` followed by FIN. A stream reset, early EOF, timeout or missing receipt is an unconfirmed send. On receipt loss after publication, the operator checks the destination before retrying. V1 has no automatic retry.

Each receive invocation has a five-minute deadline. Unauthenticated handshake and authorization attempts have a ten-second deadline each. Invalid attempts do not publish a file. An authenticated transfer failure ends the session. Normal errors remove staging data. A process kill or power loss can leave temporary files or expired tickets. A stopped receiver's private key and authorization state are discarded. Limits and a single active receive protect local resources, though an active LAN peer can still delay service.

TLS supplies channel integrity and confidentiality. SHA-256 provides an application-level check across reading, framing and staging. The digest is unkeyed and carries no independent identity guarantee.

## Trusted sharing (`nexrelay/share/1` and `nexrelay/pair/1`)

MeldHop intentionally preserves the legacy wire ALPNs (`nexrelay/file/1`, `nexrelay/share/1`, `nexrelay/pair/1`), TLS SNI (`receiver.nexrelay.invalid`), mDNS service (`_nexrelay._udp.local.`), and QR prefix (`nexrelay-pair:`) for full wire compatibility. After one-time QR enrollment (`nexrelay/pair/1`), both Windows and Android listen on UDP port `46272` with mutual TLS (`nexrelay/share/1`), pinning the paired peer's certificate. Each bidirectional stream begins with a 4-byte length-prefixed JSON `Share` frame bounded by `FRAME_LIMIT` (`262144` bytes):

- `Probe`: reachability check; receiver confirms with `stored`.
- `Text`: UTF-8 note or link (1–4096 bytes); receiver persists to inbox and confirms with `stored`.
- `Clipboard`: explicit or opt-in clipboard text (1–65536 bytes); receiver records history and confirms with `stored`.
- `DownloadHandoff`: validated `http://` or `https://` URL with optional display filename, current byte offset, optional total bytes, and server range-resume indicator; receiver records handoff and confirms with `stored`.
- `File`: sanitized display filename (1–255 bytes, no path separators or traversal) followed by `[8-byte BE length][payload][32-byte SHA-256]`, staged via `NamedTempFile` and committed with `persist_noclobber` inside a unique local directory before returning `stored`.
- `ListRoots`, `ListFolder`, `PullFile`: browse and pull files from granted Android SAF trees or approved Windows roots, returning JSON folder listings or `[8-byte BE length][payload][32-byte SHA-256]` on the reverse stream. Remote identifiers never select arbitrary filesystem paths.

### Negotiated trusted sharing

The existing pairing, probe and file operations keep their original encodings and limits. After the mutual TLS handshake, the listener matches the leaf certificate against its current trusted roster. Windows chooses a separate inbox, clipboard settings, folder grants and transfer journal for each certificate. Android listens for the selected PC. Discovery names and IP addresses do not authorize access.

The sender asks for `Capabilities` on a separate authenticated connection before trying a new operation. A v1 peer can reject that frame. On a fresh file send only, a successful legacy probe then allows the original bounded `File` operation. An unconfirmed legacy ticket blocks replay. Check the receiver manually before starting a new transfer.

With `resume_v1`, both adapters use `Stream`. Its manifest contains a random 128-bit transfer ID in hexadecimal, a display name, the unsigned length (maximum 64 GiB) and the complete SHA-256 digest. The sender persists a local ticket bound to the destination certificate and checks source identity on retry. The receiver hashes the ID to select a directory inside the authenticated peer's private storage, takes an exclusive lock and rejects conflicting manifests. It returns the verified published length or current staging length in a JSON frame. The sender seeks to that offset and streams the remaining bytes, ending with FIN. The receiver writes in blocks up to 1 MiB, checks the full digest and FIN, then publishes via a no-replace hard link. A subsequent matching request can repair a lost receipt without another timeline row. A filesystem without hard links cannot publish this operation. The final response is still `stored` after inbox commit. This implementation has no cross-device deletion or automatic retry of an ambiguous legacy receipt.

### Phase 10 capabilities

New capability flags default to false when absent. Pairing and legacy file framing retain their existing ALPN values. All commands below require a trusted connection.

- `sync_digest` adds `FileDigest { root_id, file_id }` for Android SAF roots. It returns the SHA-256 hex digest after checking the active peer, browse permission and grant. Windows also requires `sync_v2`, browse permission and a writable grant for push or two-way profiles. A matching size or modification time cannot establish content equality. A changed PC file survives a remote deletion. Safe trash requires an unchanged common baseline.
- `download_partial` adds `DownloadPartial { url, filename, bytes_done, total_bytes, validator, sha256_hex }` followed by the bounded upload body. The sender verifies the prefix. The receiver checks the length and SHA-256, creates a local download row and installs its checkpoint before returning `stored`. Legacy `DownloadHandoff` carries metadata only. The receiver never matches an unrelated inbox file by name or offset. On user-initiated Resume, the URL, local digest, strong ETag, total, 206 status, exact Content-Range, response length and identity encoding must agree. A mismatch requires a clean restart. Partial transfers do not replay automatically after an ambiguous receipt.
- `phone_status`, `notifications`, `contacts` and `calls` independently gate summary fields. Call state and history also require their Android grants. Contact names in the call log require contact access. Notification previews require foreground, per-item approval. DND requires notification access and Android policy access.
- `DeviceAction` covers one-off controls. `StartControlSession`, `ControlInput`, `ScreenPreviewRequest` and `EndControlSession` implement separately approved interactive sessions. Windows checks input dispatch and requires separate confirmation for power actions. Android accepts foreground composer text, vertical scrolling, Back, Home and allowlisted launch requests. Android rejects system pointer injection and Recents. A successful dispatch cannot guarantee an external app reacted.
