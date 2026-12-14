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

After one-time QR enrollment (`nexrelay/pair/1`), both Windows and Android listen on UDP port `46272` with mutual TLS (`nexrelay/share/1`), pinning the paired peer's certificate. Each bidirectional stream begins with a 4-byte length-prefixed JSON `Share` frame bounded by `FRAME_LIMIT` (`262144` bytes):

- `Probe`: reachability check; receiver confirms with `stored`.
- `Text`: UTF-8 note or link (1–4096 bytes); receiver persists to inbox and confirms with `stored`.
- `Clipboard`: explicit or opt-in clipboard text (1–65536 bytes); receiver records history and confirms with `stored`.
- `DownloadHandoff`: validated `http://` or `https://` URL with optional display filename, current byte offset, optional total bytes, and server range-resume indicator; receiver records handoff and confirms with `stored`.
- `File`: sanitized display filename (1–255 bytes, no path separators or traversal) followed by `[8-byte BE length][payload][32-byte SHA-256]`, staged via `NamedTempFile` and committed with `persist_noclobber` inside a unique local directory before returning `stored`.
- `ListRoots`, `ListFolder`, `PullFile`: browse and pull files strictly from Android folders explicitly granted via Storage Access Framework (`ACTION_OPEN_DOCUMENT_TREE`), returning JSON folder listings or `[8-byte BE length][payload][32-byte SHA-256]` on the reverse stream. Remote identifiers never select arbitrary filesystem paths.

### Trusted sharing extensions under development

The existing pairing, probe and file operations keep their original encodings and limits. After the mutual TLS handshake, the listener matches the leaf certificate against its current trusted roster. Windows chooses a separate inbox, clipboard settings, folder grants and transfer journal for each certificate. Android listens for the selected PC. Discovery names and IP addresses do not authorize access.

The sender asks for `Capabilities` on a separate authenticated connection before trying a new operation. A v1 peer can reject that frame. On a fresh file send only, a successful legacy probe then allows the original bounded `File` operation. An unconfirmed legacy ticket blocks replay. Check the receiver manually before starting a new transfer.

With `resume_v1`, both adapters use `Stream`. Its manifest contains a random 128-bit transfer ID in hexadecimal, a display name, the unsigned length (maximum 64 GiB) and the complete SHA-256 digest. The sender persists a local ticket bound to the destination certificate and checks source identity on retry. The receiver hashes the ID to select a directory inside the authenticated peer's private storage, takes an exclusive lock and rejects conflicting manifests. It returns the verified published length or current staging length in a JSON frame. The sender seeks to that offset and streams the remaining bytes, ending with FIN. The receiver writes in blocks up to 1 MiB, checks the full digest and FIN, then publishes via a no-replace hard link. A subsequent matching request can repair a lost receipt without another timeline row. A filesystem without hard links cannot publish this operation. The final response is still `stored` after inbox commit. This implementation has no cross-device deletion or automatic retry of an ambiguous legacy receipt.

Windows browsing uses locally chosen read-only folders. The granted root ID and child IDs are opaque random values. The receiver checks the root/child mapping, canonical path, reparse points and continued grant. Folder listings retain the frame limit and pulls retain the 1 GiB bound. Manual phone backup only supports Phone → PC with Keep both. The backup skips entries with matching modification time, size and a local copy, retains conflicts as numbered versions and does not propagate deletions.

`DeviceAction` has a closed list of media and volume keys. Android also accepts a short notification sound after approval and an opt-in battery, storage and network status query. Control requires a foreground approval per operation with a 12 second deadline. There is no reusable remote session. Media dispatch does not guarantee that the active player acted on the key. There is no shell execution, power control, mirroring or accessibility service.

Android's explicit HTTPS download action keeps partial data on the phone. Resuming requires a matching URL, strong ETag, partial digest, HTTP 206, exact Content-Range and length. A mismatched response leaves the original partial file intact. Restart is a separate action. URL handoff alone never transfers partial bytes.
