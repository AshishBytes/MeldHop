<div align="center">

<a href="https://ashishbytes.github.io/MeldHop/#downloads"><img src="docs/assets/social-preview.png" alt="MeldHop — Your devices. One workspace. Offline-first Android and Windows transfer over QUIC and mTLS 1.3" width="100%"></a>

<br><br>

[![Stable release](https://img.shields.io/github/v/release/AshishBytes/MeldHop?label=stable&color=2563eb)](https://github.com/AshishBytes/MeldHop/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/AshishBytes/MeldHop/total?color=0f172a)](https://github.com/AshishBytes/MeldHop/releases)
[![CI](https://github.com/AshishBytes/MeldHop/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/AshishBytes/MeldHop/actions/workflows/ci.yml)
[![MIT license](https://img.shields.io/github/license/AshishBytes/MeldHop?color=2563eb)](LICENSE)
[![Built with Rust & Kotlin](https://img.shields.io/badge/Rust%20%7C%20Kotlin-egui%20%2B%20QUIC-0f172a)](#architecture)
[![Windows and Android](https://img.shields.io/badge/Windows%20%7C%20Android-no%20cloud-10b981)](#installation)

**[Download](https://ashishbytes.github.io/MeldHop/#downloads)** · [All Releases](https://github.com/AshishBytes/MeldHop/releases) · [Quick Start](#quick-start) · [Security](SECURITY.md) · [Roadmap](docs/roadmap.md) · [Discussions](https://github.com/AshishBytes/MeldHop/discussions)

</div>

> **AirDrop meets KDE Connect for Android and Windows** — built in Rust and Kotlin, running purely over local Wi-Fi or a phone hotspot with **no cloud relay, no account, no DNS, and no internet**.

## Why MeldHop?

Most cross-device workflows either upload your personal files through someone else's server or drop transfers the moment a connection blinks. MeldHop pairs two devices once via QR code and keeps them connected directly over **mutually authenticated TLS 1.3 on QUIC**, with **SHA-256 verified storage receipts** so *Delivered* only appears after the other device actually commits the file.

| Capability | MeldHop | Cloud Drive | Bluetooth | Basic LAN Share |
| --- | :---: | :---: | :---: | :---: |
| Works completely offline (hotspot / LAN) | Yes | No | Yes | Yes |
| No account, telemetry, or relay server | Yes | No | Yes | Varies |
| Mutual TLS 1.3 + pinned certs after QR pairing | Yes | N/A | Pairing | Varies |
| SHA-256 verified, no-clobber delivery receipts | Yes | No | No | Rare |
| Persistent timeline, notes & offline send queue | Yes | No | No | No |
| Resumable streams up to 64 GiB (`resume_v1`) | Yes | Yes | No | Rare |
| Explicit SAF folder browse, sync & download handoff | Yes | Partial | No | No |
| Opt-in clipboard review & approved remote controls | Yes | No | No | No |
| Portable Windows mode + open-source MIT license | Yes | No | N/A | Rare |

## Highlights

| Destination | What you can do |
| --- | --- |
| **Workspace** | Share from the Android Share menu (`ACTION_SEND` / `ACTION_SEND_MULTIPLE`), drop files on Windows, search history, queue messages offline, review clipboard items, and track confirmed `Delivered` receipts. |
| **Files** | Browse only the folders you explicitly grant access to (Android SAF / Windows picker), set up folder sync pairs that preserve conflicting copies, and hand off resumable HTTPS download links. |
| **Devices** | Pair via QR code, inspect reachability & transport, tune per-device permissions (browse, write, media, remote, notifications/status), approve interactive remote sessions, and revoke access anytime. |
| **Settings** | Follow System, Light, or Dark mode, pick from six accents or a custom hex color, and save up to five local themes across both apps (bundled Geist, Space Grotesk, and Space Mono fonts). |

## Screenshots

| Windows workspace | Windows shared folders |
| --- | --- |
| <a href="#usage"><img src="docs/readme/windows-workspace-dark.png" alt="MeldHop Windows workspace showing paired Android device, delivered link, and received note in dark theme" width="460"></a> | <a href="#highlights"><img src="docs/readme/windows-files-dark.png" alt="MeldHop Windows Files view showing a granted shared folder with revoke control" width="460"></a> |

| Android workspace | Android files | Android devices & permissions |
| --- | --- | --- |
| <a href="#usage"><img src="docs/readme/android-workspace-dark.png" alt="MeldHop Android workspace conversation with reachable PC, link card, and delivered note" width="240"></a> | <a href="#highlights"><img src="docs/readme/android-files-dark.png" alt="MeldHop Android Files view with folder access controls" width="240"></a> | <a href="#privacy--security"><img src="docs/readme/android-devices-dark.png" alt="MeldHop Android Devices view showing reachable PC, remote control, and per-device permissions" width="240"></a> |

<details>
<summary>Settings screenshots (Windows & Android)</summary>

| Windows settings | Android settings |
| --- | --- |
| <a href="#highlights"><img src="docs/readme/windows-settings-dark.png" alt="MeldHop Windows Settings view showing appearance, Windows integration, clipboard, and portable workspace mode" width="460"></a> | <a href="#highlights"><img src="docs/readme/android-settings-dark.png" alt="MeldHop Android Settings view showing theme mode, accent colors, and version v0.3.1" width="240"></a> |

</details>

## Usage

### Quick start

1. Connect your PC and phone to the **same Wi-Fi network** (or connect the PC to the phone's **hotspot** — mobile data can stay off).
2. On Windows, open **Devices → Add device** and display the pairing QR code.
3. On Android, open **Devices**, scan the QR code, verify device names, and approve on both devices.
4. Share any photo or file from Android (**Share → MeldHop**) or drop a file into the Windows composer and press **Send**. Wait for **Delivered** — that means the receiver verified the SHA-256 digest and stored the file.

To browse phone folders from Windows, grant a folder first under **Files** on Android.

### Windows navigation and appearance

On a new PC, choose **Add device** to pair a phone, **Share a link** to offer files over local Wi-Fi, or **Received files** to browse files on this PC.

Press **Ctrl+K** to find a page or setting. Try `folder sync`, `reduce motion` or `mini player`. Click a result or use the arrow keys and **Enter**. MeldHop scrolls to the matching control and briefly outlines it. You decide whether to change it. **Esc** closes the finder. **Alt+Left** and **Alt+Right** move between recent pages.

Press **Ctrl+M** or click the mini window button beside Minimize or at the bottom right of the Workspace composer. A small transfer window opens in the bottom-right corner of the current screen, clear of the taskbar. Drag the title to move it, use **Ctrl+arrow keys** to change corners or press **Ctrl+End** to return to the bottom right. Use the pin to keep it on top. Press **Ctrl+M** or **Esc**, double-click the title or click the expand button to restore your full window.

Drop files or a folder onto the mini window, choose **+ Files**, or paste an image with **Ctrl+V**. Use the list button to review or remove attachments. **Esc** returns to the mini window. **Send** shares the staged files with the displayed device. **Queue** saves them locally for delivery when that device reconnects. Your message draft stays unsent. The bottom edge shows transfer progress. Select **Cancel** to request a stop.

Press **Ctrl+,** to open Settings over your current page. Click the search field or press **Ctrl+F** or **/** to search. **Esc** clears your search first, then closes Settings. Your draft stays in place.

- **General** lets you choose a launch page and set Windows startup and tray behavior.
- **Themes** previews six accents in light, dark or system mode. You can also pick a custom color and save up to five themes.
- **Layout** controls the sidebar, search position, background tint, smooth scrolling and whether the mini window stays on top. **Shrink to a pill** hides the controls when you move the pointer away. Hover to bring them back. **Swipe to a corner** lets you move the mini window with a two-finger swipe on the touchpad. Both options start off. **Reduce motion** turns off animated transitions and scroll smoothing.
- **Accessibility** includes text sizing, stronger contrast, larger controls and visible action menus.

## Architecture

```mermaid
flowchart LR
    A["Android App\n(Kotlin · SAF · Keystore)"] <-->|JNI| B["meldhop-android\n(Rust cdylib)"]
    B <-->|QUIC / mTLS 1.3\nUDP 46272 · SHA-256| C["meldhop-desktop\n(Rust · egui · wgpu)"]
    C <--> D["Local SQLite\n+ Credential Manager"]
    E["meldhop CLI\n(M1 Harness)"] -.->|nexrelay/file/1\nUDP 46271| B
```

- **`crates/protocol`** — wire constants, ALPN versioning, `Share` & `ControlCommand` validation, `sanitize_local_filename`, `private_clip`.
- **`crates/transfer`** — Quinn/rustls mTLS sessions, pairing, certificate pinning, mDNS discovery (`UDP 5353`), bounded streaming I/O, and ticket-backed resumable recovery (`resume_v1`).
- **`apps/desktop`** — native Windows GUI (`egui`/`eframe` + `wgpu`), portable `./data` mode, Win32 tray, `roots.rs` containment, `backup.rs` SHA-256 folder sync, and WinHTTP resumable downloads.
- **`apps/android`** — Kotlin UI, `RelayEngine`, `InboxStore` SQLite, `DeviceVault` (Android Keystore AES-GCM), `SafVault`, and the Rust JNI bridge.
- **`apps/cli`** — standalone M1 receiver/sender harness (`receive`, `receive-qr`, `send`).

See [docs/architecture.md](docs/architecture.md) and [docs/protocol.md](docs/protocol.md) for wire and compatibility details (intentional legacy `dev.nexrelay.sender` / `nexrelay/*` identifiers keep upgrades and history intact).

## Installation

Grab both apps from the [latest stable release](https://ashishbytes.github.io/MeldHop/#downloads) and check **SHA256SUMS.txt** before installing.

| Device | Package |
| --- | --- |
| Windows (Intel/AMD) | `meldhop-windows-x64-<tag>-setup.exe` or portable `.zip` |
| Windows on Arm | `meldhop-windows-arm64-<tag>-setup.exe` or portable `.zip` |
| Android 7.0+ (ARM64) | `meldhop-android-<tag>.apk` |

<details>
<summary>Windows installation & portable mode</summary>

Check **Settings → System → About → System type** if unsure of your processor. Windows builds are currently unsigned, so SmartScreen may warn; verify the hash and build provenance first.

- **Installer:** installs per-user with no admin prompt. Data lives under `%LOCALAPPDATA%\MeldHop` (auto-migrating legacy `NexRelay` data).
- **Portable mode:** extract the full ZIP into a writable folder, keep `portable.txt` next to `meldhop-desktop.exe`, and launch it. Workspace history stays in `./data`; device keys stay in Credential Manager.

</details>

<details>
<summary>Android installation & release channels</summary>

The public ARM64 APK is **Core**. It supports sharing, pairing, Workspace, folder access and approved remote controls. The optional **Full** source build adds Android permissions for contacts, call history, phone state, Do Not Disturb and notification access. Those features still require permission on the phone. See the [Android build instructions](CONTRIBUTING.md#android).

Verify the APK checksum, then open it in your file manager. Production releases since v0.2.0 share the same Android signer and package ID (`dev.nexrelay.sender`) so upgrades keep pairing and history intact.

[Latest stable](https://github.com/AshishBytes/MeldHop/releases/latest) is recommended for daily use; [release history](https://github.com/AshishBytes/MeldHop/releases) includes prereleases. Developer preview packages use a separate test signer. See [CHANGELOG.md](CHANGELOG.md) before switching channels.

</details>

<details>
<summary>Verify SHA-256 checksums & GitHub build provenance</summary>

```powershell
$file = Read-Host 'Downloaded file path'
Get-FileHash -Algorithm SHA256 -LiteralPath $file
Get-Content .\SHA256SUMS.txt
gh attestation verify "$file" -R AshishBytes/MeldHop
```

See [docs/code-signing.md](docs/code-signing.md) for the Android signing certificate fingerprint and recovery policy.

</details>

## Privacy & security

- **Offline-first:** no accounts, analytics, relay servers, or DNS lookups for device-to-device sharing.
- **Strong transport & identity:** mutually authenticated TLS 1.3 over QUIC (`rustls` + `ring`), 256-bit constant-time pairing secrets, and pinned peer certificates in OS key storage.
- **Strict containment:** remote fields never pick local paths; writes use no-clobber semantics; Android folder browsing requires explicit SAF grants.
- **Consent by default:** auto clipboard sync is off by default; remote sessions require host approval; power actions require separate confirmation.

**Update checks are manual.** On Android and Windows, MeldHop contacts GitHub for release information only when you ask it to check for updates in **Settings**. There are no automatic startup or background checks. Local sharing works without internet access.

External download handoffs contact the selected HTTPS origin directly. Report vulnerabilities privately via [SECURITY.md](SECURITY.md).

## Known limitations

- Guest Wi-Fi and some hotspots enforce client isolation — try connecting directly to the phone's hotspot if devices cannot reach each other.
- Legacy single-file frames allow up to `1 GiB`. Resumable `resume_v1` streams support up to `64 GiB`.
- Android restricts background clipboard reads; remote control and phone integration respect OS permissions (SMS sending is unavailable).
- Scheduled folder sync runs while the desktop app is open.

## Troubleshooting

**Paired but offline?** Confirm both devices are on the same private network and allow UDP `46272` (trusted sharing) and `5353` (mDNS). If multicast is blocked, enter the manual IPv4 address under **Devices → Connection details**. See [docs/hotspot-test.md](docs/hotspot-test.md) and [docs/trusted-sharing.md](docs/trusted-sharing.md).

**Can't see a phone folder?** Grant access again under **Files** on Android — pairing alone does not expose phone storage.

## Building from source

New here? Follow the [first contribution guide](CONTRIBUTING.md#first-contribution). For a quick Rust check on Linux, macOS or Windows, run `cargo test --locked -p meldhop-protocol` from the repository root.

<details>
<summary>Windows & Rust workspace</summary>

```powershell
rustup component add rustfmt clippy
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
.\scripts\check-links.ps1
cargo build --locked --release -p meldhop -p meldhop-desktop
```

See [docs/roadmap.md](docs/roadmap.md) for Windows GNU / LLVM-MinGW toolchain notes.

</details>

<details>
<summary>Android (ARM64 JNI + APK)</summary>

Use JDK 17, Gradle 8.7, Android SDK 35, Build Tools 35.0.0 and NDK r27. Set `ANDROID_HOME` to the SDK directory. Run these commands in a clean PowerShell session without Windows linker overrides.

```powershell
rustup target add aarch64-linux-android
$env:ANDROID_NDK_HOME = Join-Path $env:ANDROID_HOME 'ndk/27.0.12077973'
.\scripts\build-android.ps1 -Ndk $env:ANDROID_NDK_HOME
gradle -p apps/android :app:assembleCoreDebug
```

</details>

<details>
<summary>CLI loopback test</summary>

```powershell
# Terminal 1
cargo run --locked -p meldhop -- receive 127.0.0.1:46271 received.txt local.invite
# Terminal 2
cargo run --locked -p meldhop -- send local.invite README.md
Get-FileHash README.md,received.txt
```

</details>

## Contributing & ecosystem

Contributions, bug reports, and ideas are welcome! Start with [CONTRIBUTING.md](CONTRIBUTING.md), our [Code of Conduct](CODE_OF_CONDUCT.md), and issues labeled [`good first issue`](https://github.com/AshishBytes/MeldHop/labels/good%20first%20issue) or [`help wanted`](https://github.com/AshishBytes/MeldHop/labels/help%20wanted).

Part of the [Meld ecosystem](https://github.com/AshishBytes/Meld) alongside [MeldCut](https://github.com/AshishBytes/MeldCut).

Thanks to the Quinn, rustls, and egui communities, the designers of Geist, Space Grotesk, and Space Mono, and [ytm-rs](https://github.com/grapedjuice/ytm-rs) for architectural and presentation inspiration.

---

<div align="center">

If MeldHop is useful to you, consider **starring the repo** so others can discover it.

Licensed under the [MIT License](LICENSE) · Maintained by [Ashish Singh](https://github.com/AshishBytes)

</div>
