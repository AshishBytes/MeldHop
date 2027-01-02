<div align="center">

<a href="https://ashishbytes.github.io/MeldHop/#downloads"><img src="docs/assets/social-preview.png" alt="MeldHop — Your devices. One workspace. Offline-first Android and Windows transfer over QUIC and mTLS 1.3" width="100%"></a>

<h1>MeldHop</h1>
<p><strong>Your devices. One workspace.</strong></p>
<p>Native Windows and Android file sharing in Rust and Kotlin — no accounts, no cloud relay, and mobile data can stay off.</p>

<p>
  <a href="https://github.com/AshishBytes/MeldHop/releases/latest"><img src="https://img.shields.io/github/v/release/AshishBytes/MeldHop?style=flat-square&label=stable&color=2563eb" alt="Stable release"></a>
  <a href="https://github.com/AshishBytes/MeldHop/releases"><img src="https://img.shields.io/github/downloads/AshishBytes/MeldHop/total?style=flat-square&color=0f172a" alt="Downloads"></a>
  <a href="https://github.com/AshishBytes/MeldHop/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/AshishBytes/MeldHop/ci.yml?branch=main&style=flat-square&label=CI" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/AshishBytes/MeldHop?style=flat-square&color=2563eb" alt="MIT license"></a>
  <a href="#architecture"><img src="https://img.shields.io/badge/Rust%20%7C%20Kotlin-egui%20%2B%20QUIC-0f172a?style=flat-square" alt="Built with Rust and Kotlin"></a>
  <a href="#installation"><img src="https://img.shields.io/badge/Windows%20%7C%20Android-no%20cloud-10b981?style=flat-square" alt="Windows and Android"></a>
</p>

<p>
  <a href="https://ashishbytes.github.io/MeldHop/#downloads"><strong>Download</strong></a> ·
  <a href="https://ashishbytes.github.io/MeldHop/web.html"><strong>Open MeldHop Web</strong></a> ·
  <a href="https://github.com/AshishBytes/MeldHop/releases">All Releases</a> ·
  <a href="#quick-start">Quick Start</a> ·
  <a href="#installation">Installation</a> ·
  <a href="#building-from-source">Build from source</a> ·
  <a href="SECURITY.md">Security</a> ·
  <a href="docs/roadmap.md">Roadmap</a> ·
  <a href="https://github.com/AshishBytes/MeldHop/discussions">Discussions</a>
</p>

</div>

**Send a photo from your phone, pick it up on your PC, then send the edited file back.** MeldHop puts files, messages, links, and device controls in one place. Pair your own devices for everyday use, or share with someone who only has a browser.

## Why MeldHop?

- **Keep working on a hotspot.** Pair Android and Windows once. Send a folder or paste an image without signing in or uploading a copy to a cloud drive. Mobile data can stay off.
- **Know what arrived.** The paired Workspace keeps a searchable timeline. A queued item stays queued until the other device confirms storage, and **Delivered** means the receiver checked the bytes and saved the file.
- **Choose what to share.** Grant access to one folder, approve a remote session, or create a temporary browser link for a guest. You can stop sharing without giving a guest access to your paired history.

## Contents

- [Sharing options](#sharing-options)
- [How does MeldHop compare?](#how-does-meldhop-compare)
- [Highlights](#highlights)
- [Screenshots](#screenshots)
- [Usage](#usage)
- [Installation](#installation)
- [Updates](#updates)
- [Privacy & security](#privacy--security)
- [Known limitations](#known-limitations)
- [Troubleshooting](#troubleshooting)
- [Architecture](#architecture)
- [Building from source](#building-from-source)
- [Contributing](#contributing)
- [Acknowledgements](#acknowledgements)

## Sharing options

| What you have | Where to start | What you get |
| --- | --- | --- |
| Windows PC and a phone with a browser | [Files › Web drop (no app)](#use-a-phone-without-installing-meldhop) | Share a QR link, exchange files and messages, browse a shared PC folder, sync copies to the tab, and control playback. Use trusted Wi-Fi. |
| Android app and a browser | **Files › Web drop** or **Share Wi-Fi link** | Offer files, download a ZIP, or let a guest send files and messages over local HTTP. |
| Two browsers, no installs | [Open MeldHop Web](https://ashishbytes.github.io/MeldHop/web.html) on each device | Send notes, links, and files directly. Share a screen in supported browsers. File size depends on available storage. |
| Android and Windows apps | [Install the apps](#installation), then **Devices › Add device** | Encrypted pairing, verified file receipts, offline queue, history, folder permissions, clipboard review, and approved controls. |
| A nearby LocalSend user | **Devices › Nearby LAN & LocalSend** | Discover peers and offer files, text, and links. [Check compatibility](#localsend-and-wi-fi-links) before sending. |

## How does MeldHop compare?

| If you use… | A good fit for… | When to choose MeldHop |
| --- | --- | --- |
| [Apple AirDrop](https://support.apple.com/en-us/119857) | Nearby photos and documents between Apple devices | You work between Android and Windows and want to find the file later in a conversation. |
| [LocalSend](https://localsend.org/) | Local sharing across Windows, macOS, Linux, Android, and iOS, with HTTPS and optional PIN verification | You also want a paired timeline, an offline queue, granted folders, and remote controls. LocalSend covers more native platforms. |
| [Google Quick Share](https://support.google.com/android/answer/9286773?hl=en) | Nearby sharing on Android, Chromebooks, and supported Windows PCs | You want to share through a browser, then use the same app for recurring transfers between your own devices. |
| [Microsoft Phone Link](https://www.microsoft.com/en-us/windows/sync-across-your-devices) | Calls, texts, and notifications from a supported phone on Windows | Your priority is file handoff, offline transfers, and folder access. For calls or sending SMS from a PC, choose Phone Link. |

## Highlights

| Destination | What you can do |
| --- | --- |
| **Workspace** | Share one or many files from the Android Share menu, drop files on Windows, search history, queue messages offline, review clipboard items, and track confirmed **Delivered** receipts. |
| **Files** | Browse only the folders you explicitly grant access to (Android storage picker / Windows picker), set up folder sync pairs that preserve conflicting copies, and hand off resumable HTTPS download links. |
| **Devices** | Pair via QR code, inspect reachability and transport, tune per-device permissions (browse, write, media, remote, notifications/status), approve interactive remote sessions, and revoke access anytime. |
| **Settings** | Follow System, Light, or Dark mode, pick from six accents or a custom color, and save up to five local themes across both apps (bundled Geist, Space Grotesk, and Space Mono fonts). |

## Screenshots

| Windows Web drop | Shared PC folder on a phone | Browser media remote |
| --- | --- | --- |
| <img src="docs/readme/pc-link.png" alt="Windows Web drop with file, folder and media options" width="485"> | <img src="docs/readme/pc-folder.png" alt="Phone browser showing files and temporary synced copies" width="195"> | <img src="docs/readme/pc-remote.png" alt="Playback and volume buttons in the phone browser" width="195"> |

| Browser invitation | Browser workspace on a phone |
| --- | --- |
| <a href="#share-without-installing-an-app"><img src="docs/readme/web-start.png" alt="MeldHop Web in a desktop browser with options to create or join a share" width="620"></a> | <a href="#share-without-installing-an-app"><img src="docs/readme/web-workspace.png" alt="Mobile web workspace with a shared link and a received archive ready to save" width="184"></a> |

| Windows workspace | Windows shared folders |
| --- | --- |
| <a href="#usage"><img src="docs/readme/windows-workspace-dark.png" alt="MeldHop Windows workspace showing paired Android device, delivered link, and received note in dark theme" width="460"></a> | <a href="#highlights"><img src="docs/readme/windows-files-dark.png" alt="MeldHop Windows Files view showing a granted shared folder with revoke control" width="460"></a> |

| Android workspace | Android files | Android devices & permissions |
| --- | --- | --- |
| <a href="#usage"><img src="docs/readme/android-workspace-dark.png" alt="MeldHop v0.6.0 Android workspace with Chat, Clipboard and History tabs, Pair Windows PC and Browser link actions" width="240"></a> | <a href="#highlights"><img src="docs/readme/android-files-dark.png" alt="MeldHop v0.6.0 Android Files view with browser link sharing, folder access and all four tabs visible" width="240"></a> | <a href="#privacy--security"><img src="docs/readme/android-devices-dark.png" alt="MeldHop v0.6.0 Android Devices view with Pair a computer, Share with nearby devices and LocalSend" width="240"></a> |

<details>
<summary><b>Settings screenshots</b> (Windows & Android)</summary>

| Windows settings | Android settings |
| --- | --- |
| <a href="#highlights"><img src="docs/readme/windows-settings-dark.png" alt="MeldHop Windows Settings view showing appearance, Windows integration, clipboard, and portable workspace mode" width="460"></a> | <a href="#highlights"><img src="docs/readme/android-settings-dark.png" alt="MeldHop v0.6.0 Android Settings view showing Accessibility, Appearance, wrapped Accent swatches and Custom button" width="240"></a> |

</details>

## Usage

### Quick start

1. Connect your PC and phone to the **same Wi-Fi network** (or connect the PC to the phone's **hotspot** — mobile data can stay off).
2. On Windows, open **Devices › Add device** and display the pairing QR code.
3. On Android, open **Devices**, scan the QR code, verify device names, and approve on both devices.
4. Share any photo or file from Android (**Share › MeldHop**) or drop a file into the Windows composer and press **Send**. Wait for **Delivered** — that means the receiver verified the file digest and saved it.

To browse phone folders from Windows, grant a folder first under **Files** on Android.

| To… | Do this |
| --- | --- |
| **Share with a phone (no app)** | On Windows, open **Files › Web drop (no app)**, add files, a folder, or the media remote, and scan the QR code on the phone. |
| **Share between two browsers** | Open [MeldHop Web](https://ashishbytes.github.io/MeldHop/web.html) on both devices, pick **Create invitation** on one, and scan or paste it on the other. |
| **Send to LocalSend** | Open **Devices › Nearby LAN & LocalSend**, tap **Scan**, pick a peer (or several), and send files, text, or a link. |
| **Jump to any page or setting** | On Windows, press **Ctrl+K** and search (try `folder sync`, `reduce motion`, or `mini player`). **Alt+Left / Right** moves between pages. |
| **Open the mini window** | On Windows, press **Ctrl+M**. Drop files, paste an image with **Ctrl+V**, send right away, or queue for later. |
| **Change themes or accessibility** | Press **Ctrl+,** on Windows (or open **Settings** on Android) › **Themes** / **Accessibility**. Pick from six accents or a custom color. |
| **Check for updates** | Open **Settings › About & updates** (Windows) or **Settings › Updates** (Android) and click **Check for updates**. |

### Share without installing an app

<details>
<summary><b>Use a phone without installing MeldHop</b></summary>

#### Use a phone without installing MeldHop

1. Connect the phone and PC to the same Wi-Fi or hotspot. In **MeldHop on Windows**, open **Files › Web drop (no app)** or **Share a link** on the welcome screen.
2. Select **Add files**, **Share a folder**, or **Offer a media remote for this PC**. You can also start with just **Receive files and messages**. Expand the network row to choose Wi-Fi, a PIN, and when the link expires.
3. Select **Start sharing**. Scan the QR code with the phone camera or send the private link to the phone. Open the link directly in the browser — no public website, second invitation, or APK is required.
4. Tap **Request access**. Match the code on both screens and approve the browser on the PC. With **Allow everyone with link**, basic shares open directly. Folder and remote links always require approval.

| On the phone | What happens |
| --- | --- |
| **Share** | Download the files on offer or send files, notes, and links to the PC if enabled. Uploads go to the PC’s receive folder. |
| **Folder** | Browse and search within a folder approved by the PC. Tap a file to download it. The browser has read-only access to this folder and its subfolders. |
| **Start sync** | Copy all files in the current folder to this tab. It checks every 10 seconds while the page can run and checks again on return. Download copies to keep them. Pause, resume, or clear them at any time. |
| **Remote** | Tap **Request remote** and approve it separately on the PC. Control play, pause, track selection, volume, and mute. Leaving the tab disconnects controls. The PC ends an unresponsive remote after 15 seconds. |

Sync checks file sizes and modification times. Changes replace temporary copies after a complete transfer, and deleted originals leave previous copies in the tab. Subfolders are browsable individually, one folder syncs at a time, and directories can list up to 2,000 items. Browser storage and [tab suspension](https://developer.chrome.com/docs/web-platform/page-lifecycle-api) can limit copying. For unattended two-way sync or keyboard and mouse control, use the paired apps.

Open **Files › Link security** (or **Manage Wi-Fi link**) to enable optional self-signed HTTPS, inspect approved browsers, revoke a browser, or stop sharing. By default the temporary link uses **unencrypted HTTP**, so keep it private and use trusted Wi-Fi only; HTTPS currently supports file downloads, Web drop uploads, and notes (turn off **Share a folder** and **Offer a media remote** to enable HTTPS). Already downloaded files remain with the recipient. An **Android host** can also create a temporary Web drop link for files, messages, and ZIP downloads; folder browsing and media remote require a Windows host.

</details>

<details>
<summary><b>Use two browsers</b> (MeldHop Web)</summary>

Open [MeldHop Web](https://ashishbytes.github.io/MeldHop/web.html) on both devices. Select **Create invitation** on one, open its QR link on the other (or paste the invitation and choose **Join a share**), copy the reply code back or use **Scan reply**, then choose **Connect**. Invitations expire after five minutes.

- **Going offline:** open the page once on each device and check **Settings › Updates** for "Ready to reopen offline", then bookmark it before switching to a hotspot.
- **Downloaded copy:** keep the extracted web folder together and open `web.html` in both browsers. Paste the invitation into **Join a share** and return the reply code.
- **Sending files:** keep both tabs open, attach files or a folder, review items, and press **Send**. Your recipient can accept or decline each file. **Save as** writes straight to disk where supported; **Receive** uses temporary browser storage until you download.
- **History & screen share:** switch between **Chat**, **Clipboard**, and **History**, save messages locally on the browser profile, or open **Devices › Share screen** for video-only screen sharing where supported.

The two browsers use an [encrypted WebRTC data channel](https://developer.mozilla.org/en-US/docs/Web/API/WebRTC_API/Using_data_channels) with no signaling service, STUN server, or relay. Isolated Wi-Fi networks can block a direct connection.

</details>

### LocalSend and Wi-Fi links

<details>
<summary><b>LocalSend v2 compatibility & API details</b></summary>

1. On the same trusted Wi-Fi, open **Devices › Nearby LAN & LocalSend**, then **Scan**. Discovery uses UDP multicast on port 53317 by default.
2. Choose a recipient and send files, a note, or a URL. Select several recipients with **Multiple** on Windows or **Multiple devices** on Android. Choose **Via link (Web)** on Windows to create a browser share. Android can offer APK files where the source app permits it.
3. The receiver can accept or decline. For a PIN-protected receiver, enter the recipient’s PIN on Windows or follow the Android prompt. Favorites help identify devices in the list — they do not create a trusted MeldHop pairing.

MeldHop implements a subset of the [LocalSend v2 protocol](https://github.com/localsend/protocol). It can send to HTTP peers or check an HTTPS peer’s certificate against the fingerprint advertised during discovery. New profiles receive over HTTPS; existing profiles keep their HTTP setting for compatibility. Enable **Settings › Receive & LocalSend › Encrypt incoming LocalSend transfers** on both devices to switch. Discovery itself is unauthenticated — keep **Ask first** on and use paired MeldHop for sensitive material.

A temporary Wi-Fi link offering files also supports LocalSend v2 reverse downloads. Use the link’s origin with the private token after `/s/` as the `pin` for `POST /api/localsend/v2/prepare-download`, then pass the returned `sessionId` and file `id` as `fileId` to `GET /api/localsend/v2/download`. Password-protected links use the browser flow only.

</details>

### Windows navigation and appearance

<details>
<summary><b>Keyboard shortcuts, mini window & Settings</b></summary>

- **Quick finder (Ctrl+K):** find any page or setting and press **Enter** to jump straight to it. **Esc** closes the finder; **Alt+Left / Right** navigates history.
- **Mini window (Ctrl+M):** opens in the bottom-right corner clear of the taskbar. Drag the title to move it, press **Ctrl+arrow keys** to change corners, or **Ctrl+End** to reset. Drop files, click **+ Files**, paste an image with **Ctrl+V**, then **Send** or **Queue**. **Esc** or double-clicking the title restores the full window.
- **Settings (Ctrl+,):** press **Ctrl+F** or **/** to search; **Esc** clears search first, then closes Settings. Your draft stays in place.
  - **General:** launch page, Windows startup, and tray behavior.
  - **Themes:** six accents in light, dark, or system mode, custom color picker, and up to five saved themes.
  - **Layout:** sidebar, search position, background tint, smooth scrolling, mini window pin, **Shrink to a pill**, **Swipe to a corner**, and **Reduce motion**.
  - **Accessibility:** text sizing, stronger contrast, larger controls, and always-visible action menus.

</details>

## Installation

Download both apps from the [latest stable release](https://ashishbytes.github.io/MeldHop/#downloads) and check **SHA256SUMS.txt** first. Prefer no install? [Share in your browser](#share-without-installing-an-app).

<details open>
<summary><b>Windows</b></summary>

- **Windows** (most PCs, Intel/AMD): `meldhop-windows-x64-<tag>-setup.exe` or portable `.zip`
- **Windows on ARM** (Snapdragon): `meldhop-windows-arm64-<tag>-setup.exe` or portable `.zip`

Check **Settings › System › About › System type** if unsure. Windows builds are currently unsigned, so SmartScreen may warn — verify the hash and build provenance first.

- **Installer:** installs per-user with no admin prompt. Data lives under `%LOCALAPPDATA%\MeldHop`.
- **Portable mode:** unzip into a writable folder, keep `portable.txt` next to `meldhop-desktop.exe`, and launch it. History stays in `./data`; device keys stay in Credential Manager.

</details>

<details>
<summary><b>Android</b> (7.0+, ARM64)</summary>

Download `meldhop-android-<tag>.apk`, verify its checksum, and open it in your file manager. Google is [rolling out Android developer verification](https://developer.android.com/developer-verification) in stages, so availability can vary by region and device.

- **Core** (public APK): sharing, pairing, Workspace, folder access, and approved remote controls.
- **Full** (build from source): adds Android permissions for contacts, call history, phone state, Do Not Disturb, and notification access. See the [Android build instructions](CONTRIBUTING.md#android).
- Releases from `v0.6.0+` use the `dev.meldhop.app` package ID with MeldHop's release signer. Earlier `v0.2.0`–`v0.5.1` builds used `dev.nexrelay.sender` — update both devices to `v0.6.0+` and pair again.

[Latest stable](https://github.com/AshishBytes/MeldHop/releases/latest) is recommended for daily use; [release history](https://github.com/AshishBytes/MeldHop/releases) includes prereleases. See [CHANGELOG.md](CHANGELOG.md) before switching channels.

</details>

<details>
<summary><b>Verify SHA-256 checksums & GitHub build provenance</b></summary>

```powershell
$file = Read-Host 'Downloaded file path'
Get-FileHash -Algorithm SHA256 -LiteralPath $file
Get-Content .\SHA256SUMS.txt
gh attestation verify "$file" -R AshishBytes/MeldHop
```

See [docs/code-signing.md](docs/code-signing.md) for the Android signing certificate fingerprint and recovery policy.

</details>

## Updates

Update checks are **manual** — MeldHop contacts GitHub only when you ask it to check.

- **Windows & Android:** open **Settings › About & updates** (Windows) or **Settings › Updates** (Android) and click **Check for updates**. The Android updater verifies the package identity and signing certificate before installing.
- **Portable Windows:** unzip the new verified package into a separate folder, close the old app, keep your existing `data` folder and `portable.txt`, and replace only the program files.
- **MeldHop Web:** open **Settings › Updates** to check the live version. For a downloaded copy, replace the web folder after finishing active transfers.

## Privacy & security

- **Offline-first:** paired app transfers work without accounts, analytics, relay servers, or public DNS. To start a browser session offline, cache the web app once or open a downloaded copy on both devices.
- **Encrypted pairing:** mutually authenticated TLS 1.3 over QUIC (`rustls` + `ring`), 256-bit constant-time pairing secrets, and pinned peer certificates stored in OS key storage.
- **Strict containment:** remote peers can never pick local paths, received files never overwrite existing ones, and Android folder browsing requires explicit storage grants.
- **Consent by default:** auto clipboard sync is off by default, remote sessions require host approval, and power actions require separate confirmation.

External download handoffs contact the selected HTTPS origin directly. Report vulnerabilities privately via [SECURITY.md](SECURITY.md).

## Known limitations

- Guest Wi-Fi and some hotspots enforce client isolation — connect directly to the phone's hotspot if devices cannot reach each other.
- Legacy single-file frames allow up to 1 GiB. Resumable streams support up to 64 GiB.
- Android restricts background clipboard reads, and remote control/phone integration respect OS permissions (SMS sending is unavailable).
- Scheduled folder sync runs while the desktop app is open.

## Troubleshooting

- **Paired but offline?** Confirm both devices are on the same private network and allow UDP `46272` (trusted sharing) and `5353` (mDNS). If multicast is blocked, enter the manual IPv4 address under **Devices › Connection details**. See [docs/hotspot-test.md](docs/hotspot-test.md) and [docs/trusted-sharing.md](docs/trusted-sharing.md).
- **Can't see a phone folder?** Grant access again under **Files** on Android — pairing alone does not expose phone storage.

## Architecture

```mermaid
flowchart LR
    A["Android App\n(Kotlin · SAF · Keystore)"] <-->|JNI| B["meldhop-android\n(Rust cdylib)"]
    B <-->|QUIC / mTLS 1.3\nUDP 46272 · SHA-256| C["meldhop-desktop\n(Rust · egui · wgpu)"]
    C <--> D["Local SQLite\n+ Credential Manager"]
    E["meldhop CLI\n(M1 Harness)"] -.->|meldhop/file/1\nUDP 46271| B
```

- **`crates/protocol`** — wire constants, ALPN versioning, `Share` & `ControlCommand` validation, `sanitize_local_filename`, `private_clip`.
- **`crates/transfer`** — Quinn/rustls mTLS sessions, pairing, certificate pinning, mDNS discovery (`UDP 5353`), bounded streaming I/O, and ticket-backed resumable recovery (`resume_v1`).
- **`apps/desktop`** — native Windows GUI (`egui`/`eframe` + `wgpu`), portable `./data` mode, Win32 tray, `roots.rs` containment, `backup.rs` SHA-256 folder sync, and WinHTTP resumable downloads.
- **`apps/android`** — Kotlin UI, `RelayEngine`, `InboxStore` SQLite, `DeviceVault` (Android Keystore AES-GCM), `SafVault`, and the Rust JNI bridge.
- **`apps/cli`** — standalone M1 receiver/sender harness (`receive`, `receive-qr`, `send`).

See [docs/architecture.md](docs/architecture.md) and [docs/protocol.md](docs/protocol.md) for wire and identity details (`dev.meldhop.app` / `meldhop/*`).

## Building from source

New here? Follow the [first contribution guide](CONTRIBUTING.md#first-contribution). For a quick Rust check on Linux, macOS, or Windows, run `cargo test --locked -p meldhop-protocol` from the repository root.

<details>
<summary><b>Windows & Rust workspace</b></summary>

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
<summary><b>Android</b> (ARM64 JNI + APK)</summary>

Use JDK 17, Gradle 8.7, Android SDK 35, Build Tools 35.0.0, and NDK r27. Set `ANDROID_HOME` to the SDK directory. Run these commands in a clean PowerShell session without Windows linker overrides.

```powershell
rustup target add aarch64-linux-android
$env:ANDROID_NDK_HOME = Join-Path $env:ANDROID_HOME 'ndk/27.0.12077973'
.\scripts\build-android.ps1 -Ndk $env:ANDROID_NDK_HOME
gradle -p apps/android :app:assembleCoreDebug
```

</details>

<details>
<summary><b>CLI loopback test</b></summary>

```powershell
# Terminal 1
cargo run --locked -p meldhop -- receive 127.0.0.1:46271 received.txt local.invite
# Terminal 2
cargo run --locked -p meldhop -- send local.invite README.md
Get-FileHash README.md,received.txt
```

</details>

## Contributing

Contributions, bug reports, and ideas are welcome! Start with [CONTRIBUTING.md](CONTRIBUTING.md), our [Code of Conduct](CODE_OF_CONDUCT.md), and issues labeled [`good first issue`](https://github.com/AshishBytes/MeldHop/labels/good%20first%20issue) or [`help wanted`](https://github.com/AshishBytes/MeldHop/labels/help%20wanted). Questions or setups to show off? Visit [Discussions](https://github.com/AshishBytes/MeldHop/discussions).

Part of the [Meld ecosystem](https://github.com/AshishBytes/Meld) alongside [MeldCut](https://github.com/AshishBytes/MeldCut).

## Acknowledgements

- The Quinn, rustls, and egui communities for the networking and native UI foundations.
- The designers of Geist, Space Grotesk, and Space Mono.
- [Aeri](https://github.com/grapedjuice/aeri) (formerly ytm-rs) for architectural and presentation inspiration.

---

<div align="center">

If MeldHop is useful to you, consider **starring the repo** so others can discover it.

Licensed under the [MIT License](LICENSE) · Maintained by [Ashish Singh](https://github.com/AshishBytes)

</div>
