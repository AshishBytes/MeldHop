<div align="center">

<a href="https://ashishbytes.github.io/MeldHop/#downloads"><img src="docs/assets/social-preview.png" alt="MeldHop — Your devices. One workspace. Offline-first Android and Windows transfer over QUIC and mTLS 1.3" width="100%"></a>

<br><br>

[![Stable release](https://img.shields.io/github/v/release/AshishBytes/MeldHop?label=stable&color=2563eb)](https://github.com/AshishBytes/MeldHop/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/AshishBytes/MeldHop/total?color=0f172a)](https://github.com/AshishBytes/MeldHop/releases)
[![CI](https://github.com/AshishBytes/MeldHop/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/AshishBytes/MeldHop/actions/workflows/ci.yml)
[![MIT license](https://img.shields.io/github/license/AshishBytes/MeldHop?color=2563eb)](LICENSE)
[![Built with Rust & Kotlin](https://img.shields.io/badge/Rust%20%7C%20Kotlin-egui%20%2B%20QUIC-0f172a)](#architecture)
[![Windows and Android](https://img.shields.io/badge/Windows%20%7C%20Android-no%20cloud-10b981)](#installation)

**[Download](https://ashishbytes.github.io/MeldHop/#downloads)** · **[Open MeldHop Web](https://ashishbytes.github.io/MeldHop/web.html)** · [All Releases](https://github.com/AshishBytes/MeldHop/releases) · [Quick Start](#quick-start) · [Security](SECURITY.md) · [Roadmap](docs/roadmap.md) · [Discussions](https://github.com/AshishBytes/MeldHop/discussions)

</div>

**Send a photo from your phone, pick it up on your PC, then send the edited file back.** MeldHop puts files, messages, links and device controls in one place. Pair your own devices for everyday use or share with someone who has only a browser.

## Why MeldHop?

- **Keep working on a hotspot.** Pair Android and Windows once. Send a folder or paste an image without signing in or uploading a copy to a cloud drive. Mobile data can stay off.
- **Know what arrived.** The paired Workspace keeps a searchable timeline. A queued item stays queued until the other device confirms storage. For paired files, **Delivered** means the receiver checked the bytes and saved the file.
- **Choose what to share.** Grant access to one folder, approve a remote session or create a temporary browser link for a guest. You can stop sharing without giving a guest access to your paired history.

## Sharing options

| What you have | Where to start | What you get |
| --- | --- | --- |
| Windows PC and a phone with a browser | [Files → Web drop (no app)](#use-a-phone-without-installing-meldhop) | Share a QR link, exchange files and messages, browse a shared PC folder, sync copies to the tab and control playback. Use trusted Wi-Fi. |
| Android app and a browser | **Files → Web drop** or **Share Wi-Fi link** | Offer files, download a ZIP or let a guest send files and messages over local HTTP. |
| Two browsers, no installs | [Open MeldHop Web](https://ashishbytes.github.io/MeldHop/web.html) on each device | Send notes, links and files directly. Share a screen in supported browsers. File size depends on available storage. |
| Android and Windows apps | [Install the apps](#installation), then **Devices → Add device** | Encrypted pairing, verified file receipts, offline queue, history, folder permissions, clipboard review and approved controls. |
| A nearby LocalSend user | **Devices → Nearby LAN & LocalSend** | Discover peers and offer files, text and links. [Check compatibility](#localsend-and-wi-fi-links) before sending. |

## How does MeldHop compare?

| If you use… | A good fit for… | When to choose MeldHop |
| --- | --- | --- |
| [Apple AirDrop](https://support.apple.com/en-us/119857) | Nearby photos and documents between Apple devices | You work between Android and Windows and want to find the file later in a conversation. |
| [LocalSend](https://localsend.org/) | Local sharing across Windows, macOS, Linux, Android and iOS, with HTTPS and optional PIN verification | You also want a paired timeline, an offline queue, granted folders and remote controls. LocalSend offers a wider range of native platforms. |
| [Google Quick Share](https://support.google.com/android/answer/9286773?hl=en) | Nearby sharing on Android, Chromebooks and supported Windows PCs | You want to share through a browser, then use the same product for recurring transfers between your own devices. |
| [Microsoft Phone Link](https://www.microsoft.com/en-us/windows/sync-across-your-devices) | Calls, texts and notifications from a supported phone on Windows | Your priority is file handoff, offline transfers and folder access. For calls or sending SMS from a PC, choose Phone Link. |

## Highlights

| Destination | What you can do |
| --- | --- |
| **Workspace** | Share from the Android Share menu (`ACTION_SEND` / `ACTION_SEND_MULTIPLE`), drop files on Windows, search history, queue messages offline, review clipboard items, and track confirmed `Delivered` receipts. |
| **Files** | Browse only the folders you explicitly grant access to (Android SAF / Windows picker), set up folder sync pairs that preserve conflicting copies, and hand off resumable HTTPS download links. |
| **Devices** | Pair via QR code, inspect reachability & transport, tune per-device permissions (browse, write, media, remote, notifications/status), approve interactive remote sessions, and revoke access anytime. |
| **Settings** | Follow System, Light, or Dark mode, pick from six accents or a custom hex color, and save up to five local themes across both apps (bundled Geist, Space Grotesk, and Space Mono fonts). |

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

*The native screenshots below show an earlier Android build. The latest mobile layout is awaiting device screenshots.*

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

### Share without installing an app

#### Use a phone without installing MeldHop

1. Connect the phone and PC to the same Wi-Fi or hotspot. In **MeldHop on Windows**, open **Files → Web drop (no app)** or **Share a link** on the welcome screen.
2. Select **Add files**, **Share a folder** or **Offer a media remote for this PC**. You can also start with just **Receive files and messages**. Expand the network row to choose Wi-Fi, a PIN and when the link expires.
3. Select **Start sharing**. Scan the QR code with the phone camera or send the private link to the phone. Open the link directly in the browser. No public website, second invitation or APK is required.
4. Tap **Request access**. Match the code on both screens and approve the browser on the PC. With **Allow everyone with link**, basic shares open directly. Folder and remote links always require approval.

| On the phone | What happens |
| --- | --- |
| **Share** | Download the files on offer or send files, notes and links to the PC if enabled. Uploads go to the PC’s receive folder. |
| **Folder** | Browse and search within a folder approved by the PC. Tap a file to download it. The browser has read-only access to this folder and its subfolders. |
| **Start sync** | Copy all files in the current folder to this tab. It checks every 10 seconds while the page can run and checks again on return. Download copies to keep them. Pause, resume or clear them at any time. |
| **Remote** | Tap **Request remote** and approve it separately on the PC. Control play, pause, track selection, volume and mute. Leaving the tab disconnects controls. The PC ends an unresponsive remote after 15 seconds. |

Sync checks file sizes and modification times. Changes replace temporary copies after a complete transfer. Deleted originals leave their previous copies available in the tab. Subfolders are browsable individually. Sync works on one folder at a time. A directory can list up to 2,000 items. Browser storage and [tab suspension](https://developer.chrome.com/docs/web-platform/page-lifecycle-api) can limit copying. For unattended two-way sync or keyboard and mouse control, use paired apps.

Select **Files → Manage Wi-Fi link** to revoke a browser or stop sharing. Keep the link private and use trusted Wi-Fi. A PIN and host approval restrict access. The temporary link uses **unencrypted HTTP**. Already downloaded files remain with the recipient.

An **Android host** can also create a temporary Web drop link for files, messages and ZIP downloads. The folder and media options described above require a Windows host.

#### Use two browsers

Open [MeldHop Web](https://ashishbytes.github.io/MeldHop/web.html) on both devices. Select **Create invitation** on one. Open its QR link on the other, or paste the invitation and choose **Join a share**. Copy the reply code back to the first tab or use **Scan reply** where supported. Choose **Connect**. Invitations expire after five minutes. Exchange codes privately with the intended person.

**Going offline?** Open the page once on each device and check **Settings → Updates** for “Ready to reopen offline”. Bookmark the page before switching to a hotspot. Compatible browsers cache just the web app. Clearing site data removes this offline copy.

**Using a downloaded copy?** Keep the extracted web folder together and open `web.html` in both browsers. Paste the invitation code into **Join a share** and return the reply code. The invitation leaves out your local file path.

**Send a file.** Keep both tabs open. Select the paperclip or use **Files → Add files**. **Add folder** sends individual files. Select the attachment list to review or remove items, then press **Send**. Your recipient can accept or decline each file.

**Choose where it lands.** The browser app has no fixed file or session size limit. It writes incoming files in small chunks. Available disk space and browser storage quotas still apply.

- **Save as** writes directly to a destination you choose, where supported. The sender sees **Saved** after the browser finishes writing and checks the size.
- **Receive** uses temporary browser storage. **Received in tab** means you still need to select the file name or use **Files → Download** before clearing the session or closing the tab. Check **Settings → Storage & privacy** for a space estimate.

**Find things again.** In Workspace, switch between **Chat**, **Clipboard** and **History**. Review clipboard text before sending. Use **Save** on a message to keep it in **Saved messages** on this browser profile. Other people who use this profile can read saved messages. On larger screens, press **Ctrl+K** to find pages and settings or **Ctrl+M** for the mini window.

**Share your screen.** Where supported, open **Devices → Share screen** and choose what to show. The other person can view it until you stop sharing or disconnect. Screen sharing sends video only.

The two browsers use an [encrypted WebRTC data channel](https://developer.mozilla.org/en-US/docs/Web/API/WebRTC_API/Using_data_channels) without a signaling service, STUN server or relay. Network permissions and isolated Wi-Fi can prevent a direct connection. Use paired apps for persistent device history, unattended folder sync and remote input.

### LocalSend and Wi-Fi links

1. On the same trusted Wi-Fi, open **Devices → Nearby LAN & LocalSend**, then **Scan**. Discovery uses UDP multicast on port 53317 by default. If two apps on the same device need the same port, close the other listener or change the port.
2. Choose a recipient and send files, a note or a URL. Check the device name and address. Select several recipients with **Multiple** on Windows or **Multiple devices** on Android. Choose **Via link (Web)** on Windows to create a browser share. Android can offer APK files where the source app permits it.
3. The receiver can accept or decline. For a PIN-protected receiver, enter the recipient’s PIN on Windows or follow the Android prompt. Favorites help identify devices in the list. They do not establish a trusted MeldHop pairing.

MeldHop implements a subset of the [LocalSend v2 protocol](https://github.com/localsend/protocol). It can send to HTTP peers or check an HTTPS peer’s certificate against the fingerprint advertised during discovery. New profiles receive over HTTPS. Existing LocalSend profiles keep their HTTP setting for compatibility. Enable **Settings → Receive & LocalSend → Encrypt incoming LocalSend transfers** on both devices to switch. Older clients may need HTTP on a trusted network. Browser guest links remain HTTP. Discovery itself is unauthenticated. Keep **Ask first** on and use paired MeldHop for sensitive material. A temporary MeldHop Wi-Fi link opens in a browser and does not require the LocalSend app.

<details>
<summary>For integrations with the LocalSend download API</summary>

A temporary Wi-Fi link offering files also supports LocalSend v2 reverse downloads. Use the link’s origin for the API, with its private token after `/s/` as the `pin` for `POST /api/localsend/v2/prepare-download`. Keep this token private. After approval, use the returned `sessionId` and the selected file’s `id` as `fileId` with `GET /api/localsend/v2/download`. The grant is tied to the requester’s IP and the active share. Links with an additional password use the browser flow only. Android files without a known size are available through the browser. Test with your client before relying on interoperability.

</details>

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

Get both apps from the [same stable release](https://ashishbytes.github.io/MeldHop/#downloads) and check **SHA256SUMS.txt** before installing. If installation is restricted or you prefer to skip it, [share in your browser](#share-without-installing-an-app). Google is [rolling out Android developer verification](https://developer.android.com/developer-verification) in stages. Availability can depend on region, device and distribution channel.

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

## Updates

- **Windows and Android** — Find **Updates** in Settings and choose **Check for updates**. On Windows it is under **About & updates**. Both apps check the latest stable GitHub release. Review the version, package and notes before downloading. The Android updater also checks the package identity and signing certificate. Keep the existing app and its data when upgrading.
- **Portable Windows** — Extract the verified ZIP into a separate folder first. Close the old app, keep your existing `data` folder and `portable.txt`, then replace only the program files.
- **Web** — Open **Settings → Updates** to check the version served by the site. A downloaded copy needs a fresh web folder to update. Finish transfers and save received files before refreshing. The local Wi-Fi portal ships with the hosting app and updates with it.

Installing on one device does not install software on another. [Downloads and release notes](https://ashishbytes.github.io/MeldHop/#downloads) show the Windows and Android packages together.

## Privacy & security

- **Offline-first:** paired app transfers work without accounts, analytics, relay servers or public DNS. To start a browser session offline, cache the web app first or open a downloaded copy on both devices.
- **Paired app transport and identity** — mutually authenticated TLS 1.3 over QUIC (`rustls` + `ring`), 256-bit constant-time pairing secrets, and pinned peer certificates in OS key storage.
- **Strict containment:** remote fields never pick local paths; writes use no-clobber semantics; Android folder browsing requires explicit SAF grants.
- **Consent by default:** auto clipboard sync is off by default; remote sessions require host approval; power actions require separate confirmation.

**Native update checks are manual.** On Android and Windows, MeldHop contacts GitHub for release information only when you ask it to check for updates in **Settings**. There are no automatic startup or background checks. Local sharing works without internet access.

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
