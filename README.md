<div align="center">

<img src="assets/icon.svg" alt="MeldHop Logo" width="120" height="120">

# MeldHop

**Your devices. One workspace. Private, offline-first personal device ecosystem connecting Android and Windows over hotspot or local Wi-Fi.**

Share files, screenshots, notes, links, and clipboard items directly between your phone and PC without accounts, DNS, internet access, or third-party servers.

[![Release](https://img.shields.io/github/v/release/AshishBytes/MeldHop?include_prereleases&style=flat-square&color=2563eb)](https://github.com/AshishBytes/MeldHop/releases)
[![Downloads](https://img.shields.io/github/downloads/AshishBytes/MeldHop/total?style=flat-square&color=2563eb)](https://github.com/AshishBytes/MeldHop/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/AshishBytes/MeldHop/ci.yml?branch=main&label=CI&style=flat-square)](https://github.com/AshishBytes/MeldHop/actions/workflows/ci.yml)
[![Platforms](https://img.shields.io/badge/platform-Android%20%7C%20Windows-2563eb?style=flat-square)](https://github.com/AshishBytes/MeldHop)
[![License](https://img.shields.io/badge/license-MIT-2563eb?style=flat-square)](LICENSE)

[Download](#installation) · [Features](#features) · [Usage](#usage) · [Website](https://ashishbytes.github.io/MeldHop/) · [Building from source](#building-from-source) · [Architecture](#architecture)

</div>

---

## Meld by AshishBytes

[Explore the product family and roadmap](https://github.com/AshishBytes/Meld)

MeldHop and [MeldCut](https://github.com/AshishBytes/MeldCut) are independent tools in the Meld family. To edit a phone recording, share it to MeldHop, open its saved folder from the Windows inbox, then select the recording in MeldCut. This handoff is manual.

## Why MeldHop

**Stop relying on cloud relays to move personal files between your own devices.**

Traditional sharing uploads your data to third-party servers, waits for sync, and downloads it back—requiring internet access and accounts. MeldHop connects your Windows PC and Android phone directly over local Wi-Fi or a mobile hotspot.

### The Problem

- **Cloud dependency:** Files pass through remote upload, sync, and download steps
- **Privacy exposure:** Third-party servers see metadata or payloads
- **Internet requirement:** Local transfers stall when offline or on a restricted LAN
- **Account overhead:** Requires logins, quotas, or file-size limits
- **Added latency:** Local-room transfers take an unnecessary internet round-trip

### The MeldHop Solution

- **Direct peer-to-peer:** Connects directly between your PC and phone without intermediate servers
- **Encrypted in transit:** Mutual TLS 1.3 over QUIC with persistent per-device trust after one-time pairing
- **Works offline:** Operates over your phone's hotspot or local Wi-Fi without internet or DNS
- **Fast local transport:** Streams files cleanly over QUIC/UDP with bounded memory
- **Zero size quotas:** Transfer full-resolution photos, screenshots, documents, and folders locally
- **Cryptographic verification:** SHA-256 payload digests and explicit storage receipts before marking Delivered

<div align="center">

| Traditional Cloud Sharing | MeldHop |
|--------------------------|----------|
| Requires internet connection | Works offline via hotspot or local Wi-Fi |
| Files pass through servers | Direct peer-to-peer QUIC connection |
| Account and login required | No account or cloud relay needed |
| Storage limits and quotas | Local network speed with no arbitrary quotas |
| Opaque delivery guarantees | SHA-256 verification and confirmed storage receipts |

</div>

## Table of contents

- [Why MeldHop](#why-meldhop)
- [Features](#features)
- [Installation](#installation)
- [Usage](#usage)
- [Notes and limitations](#notes-and-limitations)
- [Building from source](#building-from-source)
- [Architecture](#architecture)
- [Security model](#security-model)
- [Documentation](#documentation)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [License](#license)

---

## Features

### Core capabilities

- **QR Code Pairing:** Scan a QR code generated on Windows to establish persistent mutual-TLS trust on Android.
- **Unified Device Workspace:** Browse a searchable timeline of received and sent files, screenshots, links, notes, and clipboard items with clear direction (`Received` / `Sent`) and live delivery state.
- **Confirmed Delivery Receipts:** Transfers display progress while streaming and mark **Delivered** only after the receiving device confirms safe storage.
- **Integrity Verification:** Automatic SHA-256 payload digest validation across both endpoints.
- **Safe File Handling:** Creates unique destination paths without silently clobbering existing files.
- **Opt-In Clipboard & Folder Browsing:** Manual **Send clipboard** modal plus granular Storage Access Framework folder grants on Android for browsing and pulling files from Windows.

### Platform support

- **Windows:** Native desktop GUI (`meldhop-desktop`) built with `egui` and `wgpu`, drag-and-drop staging, file/folder picker, local SQLite workspace history, per-user installer (`-setup.exe`), and portable mode (`portable.txt`). Supports Windows x64 and ARM64.
- **Android:** Native Android app (Kotlin + JNI Rust engine, Android 7.0+ / API 24+) supporting system document picker, Share menu intents, camera QR scanner, and signed release APKs (`v0.2.0+`).
- **CLI Tools:** Cross-platform command-line sender and receiver (`meldhop`) for headless workflows and loopback testing.

---

## Installation

Prebuilt releases, installers, portable archives, and checksums are published on [GitHub Releases](https://github.com/AshishBytes/MeldHop/releases). Asset filenames use the `v`-prefixed release tag (`<tag>`, for example `v0.2.0`).

### Which file do I download?

| Platform | Package | Download Artifact | Best For |
| --- | --- | --- | --- |
| **Windows (64-bit x64)** | Per-user installer | `meldhop-windows-x64-<tag>-setup.exe` | Standard Windows installs (Start menu entry, optional desktop shortcut, Settings uninstall, no admin needed) |
| **Windows (64-bit x64)** | Portable archive | `meldhop-windows-x64-<tag>.zip` | USB drives or self-contained folders (contains `portable.txt`; saves workspace data under `./data`) |
| **Windows on ARM (ARM64)** | Per-user installer | `meldhop-windows-arm64-<tag>-setup.exe` | Native ARM64 Windows PCs (Copilot+ / Snapdragon) |
| **Windows on ARM (ARM64)** | Portable archive | `meldhop-windows-arm64-<tag>.zip` | Self-contained ARM64 folder with `portable.txt` |
| **Android (arm64-v8a)** | Android APK | `meldhop-android-<tag>.apk` | Android 7.0+ (API 24+) phones and tablets |
| **All platforms** | Checksums | `SHA256SUMS.txt` | Verifying integrity of every downloaded asset |

### Windows installer setup

1. Download `meldhop-windows-x64-<tag>-setup.exe` (or `-arm64-<tag>-setup.exe` on ARM64 Windows).
2. Verify its SHA-256 digest against `SHA256SUMS.txt`.
3. Run the installer. It installs per-user under `%LOCALAPPDATA%\Programs\MeldHop` (no administrator prompt required), adds a Start menu shortcut, and optionally creates a desktop shortcut.
4. Received files, settings, and `inbox.sqlite3` are stored under `%LOCALAPPDATA%\MeldHop` (and upgrades automatically migrate prior `%LOCALAPPDATA%\NexRelay` data and credentials).
5. To uninstall, open **Windows Settings -> Apps -> Installed apps**, find **MeldHop**, and click **Uninstall** (or run the Start menu **Uninstall MeldHop** shortcut). User data in `%LOCALAPPDATA%\MeldHop` is preserved unless deleted manually.

> **Windows SmartScreen notice:** Windows executables are currently unsigned (no paid Authenticode certificate yet). Windows SmartScreen may show *Windows protected your PC*; always verify `SHA256SUMS.txt` and/or GitHub build provenance first, then click **More info -> Run anyway**. See [docs/code-signing.md](docs/code-signing.md).

### Windows portable mode

Extract `meldhop-windows-x64-<tag>.zip` (or `-arm64-<tag>.zip`) into any folder and launch `meldhop-desktop.exe`.

Because the portable archive includes `portable.txt` beside `meldhop-desktop.exe`, MeldHop stores `inbox.sqlite3`, settings, and received files under `./data` inside that folder instead of `%LOCALAPPDATA%\MeldHop` (detailed in `README-portable.txt`). Paired device keys remain protected by Windows Credential Manager under your local Windows account. Removing or moving `portable.txt` switches back to `%LOCALAPPDATA%\MeldHop`.

### Android APK installation

1. Download `meldhop-android-<tag>.apk` on your phone (Android 7.0 / API 24 or newer).
2. Verify the download checksum (optional) or certificate fingerprint documented in [docs/code-signing.md](docs/code-signing.md).
3. Tap the downloaded APK. If Android prompts that your browser or file manager is not allowed to install unknown apps, open **Settings -> Install unknown apps** and enable permission for that source.
4. APKs preserve the `dev.nexrelay.sender` Android `applicationId` and release keystore so upgrading from prior NexRelay installs preserves trusted devices and history.

### Verifying checksums and provenance

**Windows PowerShell:**
```powershell
Get-FileHash meldhop-windows-x64-<tag>-setup.exe -Algorithm SHA256
Get-Content SHA256SUMS.txt
```

**Linux / macOS / Git Bash:**
```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

**GitHub CLI build provenance attestation (`v0.2.0+`):**
```powershell
gh attestation verify meldhop-windows-x64-<tag>-setup.exe -R AshishBytes/MeldHop
gh attestation verify meldhop-android-<tag>.apk -R AshishBytes/MeldHop
```

---

## Usage

### Prerequisites

- A **Windows PC** and an **Android phone** (Android 7.0+ / API 24+) on the same local Wi-Fi network or mobile hotspot.
- **MeldHop Desktop** (`meldhop-desktop`) installed on Windows and the **MeldHop Android app** (`meldhop-android-<tag>.apk`) installed on Android.

### Quick start

1. Launch `meldhop-desktop` to open the Windows **Workspace**.
2. Open **Devices** -> **Add device** on Windows, confirm your PC's local IPv4 address, and generate the pairing QR code.
3. Open **Devices** -> **Add device** on Android and scan the Windows QR code.
4. Confirm pairing on Android and approve the phone in Windows (mTLS device trust persists until you click **Forget device**).
5. Share from either device: drop files or compose a note/link on Windows, or tap **Share -> MeldHop -> My PC** on Android.

### Common tasks

| Task | How to do it |
| --- | --- |
| **Send files or folders from Windows** | Drag files/folders into **Workspace** or use the composer attachment menu, then send to your paired phone. |
| **Send from Android via Share sheet** | In any app (screenshots, gallery, browser), tap **Share -> MeldHop**, review the attachments, choose **My PC** and tap **Send**. |
| **Send notes or links** | Type text or an `http://` / `https://` URL into the **Workspace** composer on either device and send. |
| **Share clipboard manually** | Click/tap **Send clipboard** to preview clipboard text before sending over mTLS. Opt-in automatic sync is configurable per device. |
| **Browse phone folders on Windows** | On Android under **Files**, grant read access to specific folders via Android's folder picker (SAF); browse and pull files from **Files** on Windows. |
| **Hand off a download link** | Open **Files -> Downloads**, enter a URL and optional filename, and tap **Send download link** to share metadata. |
| **Pair folder sync profiles** | Open **Files -> Folder sync** on Windows to choose a local folder and a granted phone folder (see [Notes and limitations](#notes-and-limitations)). |
| **Inspect connection / manual IP** | Open **Devices** -> **Connection details** to view mDNS/manual IPv4 fallback, RTT latency, and peer TLS fingerprints, or click **Forget device**. |

---

## Notes and limitations

- **Firewall & local ports:** MeldHop discovers peers using multicast DNS (`UDP 5353`), runs trusted mTLS/QUIC transfers on `UDP 46272`, and binds an ephemeral UDP port for initial QR enrollment. When Windows prompts for firewall access on your Wi-Fi/hotspot profile, permit `meldhop-desktop.exe` (or `meldhop.exe`).
- **Hotspot & router isolation:** Networks with AP/client isolation (such as guest Wi-Fi) or blocked multicast block direct discovery and UDP peer traffic. If mDNS discovery is blocked on an otherwise reachable LAN, enter the peer's IPv4 address manually under **Connection details**.
- **Sharing and size limits.** Android stages single and multiple file shares in an editable preview. Confirm a receipt for each attachment. Legacy file frames allow 1 GiB. Peers advertising `resume_v1` support recoverable files up to 64 GiB.
- **Folder sync.** Choose a granted phone root on Windows. Grant write access on Android for uploads. Use **Sync now** or enable the five-minute schedule for the selected device while the desktop app runs. Both peers need the new digest capability. The first scan compares contents without trusting legacy timestamps. Keep both preserves divergent versions. PC edits to an existing phone file are uploaded as a named sibling because Android storage providers may handle replacement differently.
- **Downloads.** Link sharing never starts an HTTP request automatically. A paused HTTPS file with a strong ETag can be sent to an updated peer with **Send partial**. Choose Resume on the receiver. If the server has changed or ignores Range, choose Restart for a new copy.
- **Phone permissions.** Under Android **Devices**, authorize status, notifications and DND, contacts, and calls individually for each PC. Select the matching display categories under **Devices** on Windows. Android runtime permissions are also required. SMS dispatch remains unavailable.
- **Connectivity.** Peer traffic stays on the LAN or hotspot. An external download requires access to its HTTPS origin.

---

## Building from source

### Windows prerequisites

**Standard MSVC Toolchain (Recommended):**
```powershell
# Install Visual Studio 2022 Build Tools with Windows SDK
# Install Rust from https://rustup.rs/
rustup component add rustfmt clippy
```

**Alternative GNU Toolchain:**
See [docs/architecture.md](docs/architecture.md) and [docs/roadmap.md](docs/roadmap.md) for LLVM-MinGW toolchain notes.

### Build commands

```powershell
# Quality checks & tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
.\scripts\check-links.ps1

# Build CLI (outputs target/release/meldhop.exe)
cargo build --locked --release -p meldhop

# Build Desktop App (outputs target/release/meldhop-desktop.exe)
cargo build --locked --release -p meldhop-desktop

# Build native Android Rust library (requires Android NDK)
rustup target add aarch64-linux-android
.\scripts\build-android.ps1 -Ndk C:\Android\Sdk\ndk\27.0.12077973
```

### Android development setup

**Prerequisites:**
- Android NDK 27+ (or 30.0.16248370)
- JDK 17
- Gradle 8.7+
- Android SDK Platform 35 and Build Tools 35.0.0

**Build and install Android APK:**
```powershell
$env:ANDROID_HOME = "C:\Android\Sdk"
$env:ANDROID_NDK_HOME = "C:\Android\Sdk\ndk\27.0.12077973"
$env:JAVA_HOME = "C:\Program Files\Java\jdk-17"

gradle -p apps/android :app:assembleDebug
adb -d install -r apps/android/app/build/outputs/apk/debug/app-debug.apk
```

### Quick CLI test (Windows loopback)

Test the transfer engine without Android:

**Terminal 1 - Receiver:**
```powershell
cargo run --locked -p meldhop -- receive 127.0.0.1:46271 received.txt local.invite
```

**Terminal 2 - Sender:**
```powershell
cargo run --locked -p meldhop -- send local.invite README.md
Get-FileHash README.md,received.txt
```

---

## Architecture

### Project structure

```text
MeldHop/
├── crates/
│   ├── protocol/          Wire constants, ALPN versioning, Share variants, validation
│   └── transfer/          QUIC+mTLS engine, authentication, bounded streaming I/O
├── apps/
│   ├── cli/               Command-line sender/receiver (meldhop)
│   ├── desktop/           Windows GUI (meldhop-desktop, egui + wgpu, SQLite, portable mode)
│   └── android/           Android app (Kotlin + SAF/Keystore) & JNI bindings (meldhop-android)
├── installer/             Inno Setup script (meldhop.iss), portable.txt, README-portable.txt
├── site/                  GitHub Pages landing page (index.html)
├── assets/                Vector and Windows application icons (icon.svg, meldhop.ico)
├── docs/
│   ├── architecture.md    Platform boundaries and design decisions
│   ├── code-signing.md    APK certificate fingerprints, SHA-256, and provenance verification
│   ├── protocol.md        Wire protocol specification
│   ├── trusted-sharing.md Persistent mTLS pairing and Share sheet verification
│   ├── hotspot-test.md    Physical device test procedure
│   └── roadmap.md         Milestone progress and verification logs
├── scripts/               Android NDK cross-compile, link check, and hotspot acceptance scripts
├── AGENTS.md              Repository boundaries & AI coding guidelines
├── CHANGELOG.md           Version history (Keep a Changelog)
├── CODE_OF_CONDUCT.md     Contributor Covenant v2.1
├── CONTRIBUTING.md        Developer setup, PR process, and release workflow
└── SECURITY.md            Threat model and private vulnerability disclosure
```

### Core technologies

- **Language:** Rust (Edition 2024, stable)
- **Transport:** [Quinn](https://github.com/quinn-rs/quinn) (QUIC) + [rustls](https://github.com/rustls/rustls) (TLS 1.3)
- **Desktop UI:** [egui](https://github.com/emilk/egui) + `eframe`
- **Mobile:** Android SDK + JNI bindings
- **Cryptography:** [ring](https://github.com/briansmith/ring) (ECDSA, SHA-256, random generation)

## Security model

| Component | Mechanism |
|-----------|-----------|
| **Confidentiality** | TLS 1.3 mutual authentication |
| **Integrity** | SHA-256 application-level digest verification |
| **Authentication** | 32-byte secret proves invitation possession |
| **Authorization** | Receiver validates credentials before accepting payloads |
| **Non-repudiation** | Explicit storage receipt before marking Delivered |

See [SECURITY.md](SECURITY.md) for the full threat model and private vulnerability reporting instructions, and [docs/code-signing.md](docs/code-signing.md) for binary signing and attestation checks.

---

## Documentation

### User guides

- **[Usage](#usage)** - Pairing and everyday sharing
- **[Code Signing & Verification](docs/code-signing.md)** - APK fingerprints, checksums, and SmartScreen notes
- **[Hotspot Test Procedure](docs/hotspot-test.md)** - Physical device verification

### Developer docs

- **[Architecture](docs/architecture.md)** - Platform boundaries, trust model, and storage decisions
- **[Protocol Specification](docs/protocol.md)** - Wire format, handshake, framing, and receipts
- **[Trusted Sharing](docs/trusted-sharing.md)** - Persistent mTLS pairing and Share sheet verification
- **[Roadmap](docs/roadmap.md)** - Milestone progress and test results
- **[Changelog](CHANGELOG.md)** - Release notes and version history
- **[Contributing](CONTRIBUTING.md)** - Development workflow, PR checklist, and release pipeline
- **[Code of Conduct](CODE_OF_CONDUCT.md)** - Community standards
- **[Security Policy](SECURITY.md)** - Threat model and vulnerability reporting

---

## Roadmap

| Milestone | Status | Scope |
|-----------|--------|-------|
| **M1 · Secure Hotspot Transfer** | Complete | CLI tools, QR pairing, authenticated transfer, SHA-256 verification |
| **M2 · Native Apps** | Complete | Windows desktop GUI, Android Share menu, SAF folder picker, QR scanner |
| **M3 · Trusted Workspace** | Complete | Persistent mTLS trust, SQLite timeline history, receipts, clipboard modal, retry |
| **M4 · Folder Sync Engine** | In Progress | Content-based sync, version recovery and opt-in scheduling implemented. Physical SAF verification pending |
| **M5 - Desktop and phone integration** | In progress | Clipboard, tray, phone controls and notification filters require physical acceptance. Off-LAN connectivity is a separate future transport. |

See [docs/roadmap.md](docs/roadmap.md) for verification logs and device check records.

---

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) and our [Code of Conduct](CODE_OF_CONDUCT.md) before opening a pull request, or join [GitHub Discussions](https://github.com/AshishBytes/MeldHop/discussions) to share ideas and questions.

```powershell
git clone https://github.com/AshishBytes/MeldHop.git
cd MeldHop
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all -- --check
.\scripts\check-links.ps1
```

---

## License

This project is licensed under the **MIT License** - see [LICENSE](LICENSE) for details.

---

## Acknowledgments

- **[ytm-rs](https://github.com/grapedjuice/ytm-rs)** - Repository presentation and desktop architectural inspiration
- **Quinn & rustls** - QUIC and TLS 1.3 transport primitives

---

<div align="center">

Built with Rust · [Website](https://ashishbytes.github.io/MeldHop/) · [Back to top](#meldhop)

</div>
