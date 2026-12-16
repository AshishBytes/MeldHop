# Architecture decisions

## Platform boundaries

The Rust workspace separates the wire format, transfer engine and user interaction. The Windows CLI supports both file invitations and a QR display. The Android milestone app scans the QR in Kotlin and calls the same Rust sender through JNI on a worker thread. USB deploys the debug APK and supports independent hash and route diagnostics. The command-line harness also runs on Android.

The desktop adapter owns egui state, WGPU rendering, the Windows tray, pickers and clipboard. The Files tab delegates to app/sync.rs and app/downloads.rs. Tokio workers signal the window through application events. The public [ytm-rs project description](https://github.com/grapedjuice/ytm-rs) informed the native desktop approach.

Kotlin owns Android lifecycles, SAF grants and runtime permissions. RelayEngine binds a listener to the selected certificate and database. RemoteHost handles the foreground app window. JNI bridges typed requests to the Rust engine and uses local staged files for content providers.

## Network and trust

Quinn carries rustls TLS 1.3 over UDP. The receiver binds one explicitly selected IPv4 interface. The client dials a numeric address. An offline, confidential out-of-band invitation bootstraps the session on first contact. No PKI service, public root bundle, DNS, rendezvous or time server is contacted. TLS certificate checks still require a plausible local device clock.

The M1 harness uses ephemeral invitation credentials. Trusted sharing uses persistent certificates after mutual approval. mDNS and manual IP supply address hints. Each session must authenticate the paired certificate. Managed HTTPS downloads contact the chosen origin separately.

## Storage and resource use

M1 writes one regular file into a user-selected destination with a fixed-size transfer buffer. It stores no database or persistent private key. The apps maintain SQLite inboxes, transfer records and per-peer settings. Windows keeps credentials in Credential Manager. Android uses Keystore-backed encryption. A portable Windows data folder changes the database path only.

Sync runs in the selected Windows profile. The scheduler serializes automatic and manual scans, checks live capabilities, and verifies the granted root and its write flag before uploading. A checkpoint stores both SHA-256 digests by pair and relative path. Each completed file commits independently. Restarting scans active pairs again when the peer is reachable. Disabling the schedule, pausing, switching peer or losing the connection cancels the pending worker. Android's local pair settings do not run a second scheduler.

Bluetooth, Wi-Fi Direct and USB remain future connection options. Keep application operations independent of address discovery. Evaluate each bearer before assuming it can carry UDP.

## Distribution

Cargo.lock records resolved packages. Review SPDX license alternatives, required notices and embedded native libraries for the shipping targets. Keep build tools and their licenses separate from dependencies included in the executable. The release process must produce third-party notices from the actual build. Product licensing and signing remain owner decisions.

## Platform Restrictions (Remote Control & Phone Integration)

- **Windows remote host**: Uses Win32 `SendInput` with checked event counts, GDI (`BitBlt`/`GetDIBits`) screen previews, and `LockWorkStation`/`SetSuspendState`/`shutdown.exe` under explicit per-session host approval and separate power-action confirmation. Cannot inject synthetic input across UAC secure desktop / lock-screen boundaries without signed elevated accessibility manifests, which NexRelay intentionally omits.
- **Android remote host**: Uses foreground-only per-session consent, public `AudioManager`/`Intent` APIs for media and allowlisted app launches, and in-app window preview capture. Global cross-app touch injection and system-wide screen mirroring are intentionally NOT bypassed; full OS-wide screen capture requires an interactive `MediaProjection` per-session OS prompt, and global navigation/gesture injection outside NexRelay requires user-enabled Android `AccessibilityService`.
