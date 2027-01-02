# Architecture decisions

## Platform boundaries

The Rust workspace separates the wire format, transfer engine and user interaction. The Windows CLI supports both file invitations and a QR display. The Android milestone app scans the QR in Kotlin and calls the same Rust sender through JNI on a worker thread. USB deploys the debug APK and supports independent hash and route diagnostics. The command-line harness also runs on Android.

The desktop adapter owns egui state, WGPU rendering, the Windows tray, pickers and clipboard. The Files tab delegates to app/sync.rs and app/downloads.rs. Tokio workers signal the window through application events. The public [ytm-rs project description](https://github.com/grapedjuice/ytm-rs) informed the native desktop approach.

Kotlin owns Android lifecycles, SAF grants and runtime permissions. RelayEngine binds a listener to the selected certificate and database. RemoteHost handles the foreground app window. JNI bridges typed requests to the Rust engine and uses local staged files for content providers.

## Network and trust

Quinn carries rustls TLS 1.3 over UDP. The receiver binds one explicitly selected IPv4 interface. The client dials a numeric address. An offline, confidential out-of-band invitation bootstraps the session on first contact. No PKI service, public root bundle, DNS, rendezvous or time server is contacted. TLS certificate checks still require a plausible local device clock.

The M1 harness uses ephemeral invitation credentials. Trusted sharing uses persistent certificates after mutual approval. mDNS and manual IP supply address hints. Each session must authenticate the paired certificate. Managed HTTPS downloads contact the chosen origin separately.

### mTLS pairing and trusted sharing flow

Wire identifiers, framing limits, and capability flags are specified in [protocol.md](protocol.md). The pairing listener (`crates/transfer/src/trusted.rs`) uses a separate ALPN (`meldhop/pair/1`) from trusted sharing (`meldhop/share/1`) and single-file CLI transfers (`meldhop/file/1`).

```mermaid
sequenceDiagram
    participant Host as Host (Pairing Listener)
    participant Joiner as Joiner (QR Scanner)

    Note over Host: Generate/load ECDSA identity (SAN receiver.meldhop.invalid)
    Host->>Host: Bind QUIC listener (ALPN meldhop/pair/1) + 256-bit OS random secret
    Host-->>Joiner: Display QR meldhop-pair (IPv4:port, DER cert, 32-byte secret)

    Joiner->>Host: QUIC + TLS 1.3 (pin host DER cert, no client auth yet)
    Joiner->>Host: Open bidi stream: [32-byte secret][Peer JSON frame]
    Host->>Host: Constant-time secret check (ct_eq) + Peer::validate()
    Note over Host: Prompt user to verify name and approve
    Host->>Joiner: Reply JSON host name + FIN
    Note over Host,Joiner: Pin each other's DER cert in OS key storage

    Note over Host,Joiner: Subsequent transfers (UDP 46272, ALPN meldhop/share/1)
    Joiner->>Host: QUIC + mTLS 1.3 (both certs pinned)
    Joiner->>Host: Share::Capabilities
    Host-->>Joiner: Features JSON (resume_v1, browse, sync_v2, ...)
    Joiner->>Host: Share::Stream Manifest (id, name, size <= 64 GiB, sha256)
    Host-->>Joiner: Verified offset JSON
    Joiner->>Host: Remaining bytes (<= 1 MiB chunks) + FIN
    Host->>Host: Verify SHA-256, publish no-clobber hard link, commit SQLite row
    Host-->>Joiner: ASCII "stored" + FIN
```

### LocalSend v2 compatibility layer

MeldHop exposes an original MIT-compatible subset of the LocalSend v2 LAN protocol (`apps/desktop/src/localsend.rs`, `apps/desktop/src/localsend/transport.rs`, and `apps/android/app/src/main/java/dev/meldhop/app/LocalSendService.kt`). It is intentionally isolated from MeldHop's paired QUIC/mTLS identity and storage:

- **Separate ephemeral TLS identity:** HTTPS mode generates its own self-signed certificate (SAN `meldhop.local`) and never exposes the paired device certificate or private key to LAN discovery.
- **Discovery:** UDP multicast announcements on `224.0.0.167:53317` (configurable port) plus an active `/24` HTTP scan fallback on desktop. Discovery itself is unauthenticated; **Ask first** remains enabled by default.
- **Fingerprint pinning (HTTPS):** When connecting to an HTTPS LocalSend peer, `AdvertisedCertificate` checks that the server leaf certificate's SHA-256 digest matches the fingerprint advertised during discovery (binding the transfer to the selected peer without public PKI).
- **Transfer endpoints:** `/api/localsend/v2/{info,register,prepare-upload,upload,cancel}` with optional PIN gating, plus reverse-download endpoints (`/api/localsend/v2/prepare-download` and `/download`) for active Windows/Android Wi-Fi share links.

```mermaid
sequenceDiagram
    participant Peer as LocalSend / MeldHop Peer
    participant App as MeldHop (LocalSend Service)

    Peer-->>App: UDP multicast 224.0.0.167:53317 (alias, port, protocol, cert SHA-256)
    App->>Peer: Optional TCP/HTTP(S) /api/localsend/v2/info or /register
    Note over App: Pin advertised cert SHA-256 if protocol is https
    App->>Peer: POST /api/localsend/v2/prepare-upload (metadata + optional PIN)
    Peer-->>Peer: Prompt receiver (Ask first / Quick Save / PIN check)
    Peer-->>App: 200 JSON (sessionId, per-file upload tokens)
    App->>Peer: POST /api/localsend/v2/upload (streamed bytes, sanitized filename)
    Peer-->>App: 200 OK (committed to receive folder)
```

For sensitive material between your own devices, prefer paired MeldHop (`meldhop/share/1`) over LocalSend discovery because LocalSend discovery announcements are unauthenticated on the LAN.

## Storage and resource use

M1 writes one regular file into a user-selected destination with a fixed-size transfer buffer. It stores no database or persistent private key. The apps maintain SQLite inboxes, transfer records and per-peer settings. Windows keeps credentials in Credential Manager. Android uses Keystore-backed encryption. A portable Windows data folder changes the database path only.

Sync runs in the selected Windows profile. The scheduler serializes automatic and manual scans, checks live capabilities, and verifies the granted root and its write flag before uploading. A checkpoint stores both SHA-256 digests by pair and relative path. Each completed file commits independently. Restarting scans active pairs again when the peer is reachable. Disabling the schedule, pausing, switching peer or losing the connection cancels the pending worker. Android's local pair settings do not run a second scheduler.

Bluetooth, Wi-Fi Direct and USB remain future connection options. Keep application operations independent of address discovery. Evaluate each bearer before assuming it can carry UDP.

## Distribution

Cargo.lock records resolved packages. Review SPDX license alternatives, required notices and embedded native libraries for the shipping targets. Keep build tools and their licenses separate from dependencies included in the executable. The release process must produce third-party notices from the actual build. Product licensing and signing remain owner decisions.

## Platform Restrictions (Remote Control & Phone Integration)

- **Windows remote host**: Uses Win32 `SendInput` with checked event counts, GDI (`BitBlt`/`GetDIBits`) screen previews, and `LockWorkStation`/dynamic `powrprof.dll` `SetSuspendState`/`shutdown.exe` under explicit per-session host approval and separate power-action confirmation. Cannot inject synthetic input across UAC secure desktop / lock-screen boundaries without signed elevated accessibility manifests, which MeldHop intentionally omits.
- **Android remote host**: Uses foreground-only per-session consent, public `AudioManager`/`Intent` APIs for media and allowlisted app launches, and in-app window preview capture. Global cross-app touch injection and system-wide screen mirroring are intentionally NOT bypassed; full OS-wide screen capture requires an interactive `MediaProjection` per-session OS prompt, and global navigation/gesture injection outside MeldHop requires user-enabled Android `AccessibilityService`.

## Intentional Legacy Identifiers

- Android package/namespace/applicationId is `dev.meldhop.app` (plus `dev.meldhop.app.fileprovider`, Keystore alias `meldhop.device.storage`, JNI prefix `Java_dev_meldhop_app_*`).
- Wire ALPNs (`meldhop/file/1`, `meldhop/share/1`, `meldhop/pair/1`), TLS SNI (`receiver.meldhop.invalid`), mDNS service (`_meldhop._udp.local.`), QR scheme (`meldhop-pair:`), and Inno Setup `AppId={{680A4940-E459-4923-8AD2-17414AB67CA8}}` use the MeldHop identity as of `v0.6.0`.
- Data lives under `%LOCALAPPDATA%\MeldHop`, Windows Credential Manager `"MeldHop"`, HKCU Run `"MeldHop"`, and Android SQLite `meldhop<scope>.sqlite3`.
