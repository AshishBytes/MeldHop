<div align="center">

<img src="assets/meldhop-256.png" alt="MeldHop" width="88" height="88">

# MeldHop

**Your devices. One workspace.**

Send a photo, a file or a note between Android and Windows over Wi-Fi or a phone hotspot. Pair once and share directly, even with mobile data turned off.

[![Stable release](https://img.shields.io/github/v/release/AshishBytes/MeldHop?label=stable&color=2563eb)](https://github.com/AshishBytes/MeldHop/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/AshishBytes/MeldHop/total)](https://github.com/AshishBytes/MeldHop/releases)
[![CI](https://github.com/AshishBytes/MeldHop/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/AshishBytes/MeldHop/actions/workflows/ci.yml)
[![MIT license](https://img.shields.io/github/license/AshishBytes/MeldHop)](LICENSE)
[![Windows and Android](https://img.shields.io/badge/Windows%20%7C%20Android-2563eb)](#installation)

**[Download for Windows or Android](https://ashishbytes.github.io/MeldHop/#downloads)** · [All releases](https://github.com/AshishBytes/MeldHop/releases) · [Quick start](#quick-start) · [Troubleshooting](#troubleshooting)

</div>

## Choose a download

| Device | Package |
| --- | --- |
| Windows PC | Choose the setup EXE for your processor. Use the portable ZIP to keep workspace data in the extracted folder. |
| Android phone | Choose the ARM64 APK for Android 7.0 or newer. |

Get both packages from the [same stable release](https://github.com/AshishBytes/MeldHop/releases/latest). [Check the downloads](#installation) before opening them.

## Why MeldHop

Get a phone recording onto your PC without uploading it first. Drop a folder into the Windows composer to send it back. The same conversation keeps the original link, your notes and the transfer receipts. You can still read local history when your other device goes offline.

## Features

| Where | What you can do |
| --- | --- |
| Workspace | Share from the Android Share menu, search your timeline, review clipboard text and track delivery. |
| Files | Browse folders you grant access to, set up folder sync and hand off a download link. |
| Devices | Pair a phone and PC, check reachability, approve remote sessions and choose what each PC can see. |
| Settings | Follow the system appearance or choose a light or dark theme, set an accent and save up to five themes locally. |

## Screenshots

| Windows workspace | Windows shared folders |
| --- | --- |
| <img src="docs/readme/windows-workspace-dark.png" alt="MeldHop Windows workspace showing paired Android device, delivered link, and received note in dark theme" width="460"> | <img src="docs/readme/windows-files-dark.png" alt="MeldHop Windows Files view showing a granted shared folder with revoke control" width="460"> |

| Android workspace | Android files | Android devices & permissions |
| --- | --- | --- |
| <img src="docs/readme/android-workspace-dark.png" alt="MeldHop Android workspace conversation with reachable PC, link card, and delivered note" width="240"> | <img src="docs/readme/android-files-dark.png" alt="MeldHop Android Files view with folder access controls" width="240"> | <img src="docs/readme/android-devices-dark.png" alt="MeldHop Android Devices view showing reachable PC, remote control, and per-device permissions" width="240"> |

<details>
<summary>Settings screenshots (Windows & Android)</summary>

| Windows settings | Android settings |
| --- | --- |
| <img src="docs/readme/windows-settings-dark.png" alt="MeldHop Windows Settings view showing appearance, Windows integration, clipboard, and portable workspace mode" width="460"> | <img src="docs/readme/android-settings-dark.png" alt="MeldHop Android Settings view showing theme mode, accent colors, and version v0.3.1" width="240"> |

</details>

## Installation

Use the [stable download list](https://ashishbytes.github.io/MeldHop/#downloads). Choose **x64** for most Intel and AMD PCs or **ARM64** for Windows on Arm. Download the matching **SHA256SUMS.txt** with your package.

<details>
<summary>Windows installation</summary>

Check **Settings → System → About → System type** if you're unsure of your processor. Verify the setup EXE before opening it. Windows builds are unsigned and SmartScreen may warn. Stop if the file or its origin cannot be verified.

The installer adds a Start menu shortcut for your Windows account. Settings, history and received files live under `%LOCALAPPDATA%\MeldHop`. Install updates over the existing copy.

</details>

<details>
<summary>Windows portable mode</summary>

Extract the whole ZIP into a writable folder. Leave `portable.txt` next to `meldhop-desktop.exe` and launch that executable. The workspace stays under `data` in the extracted folder. Back up that folder before updating. Device keys remain tied to your Windows account in Credential Manager.

</details>

<details>
<summary>Android installation</summary>

Verify the APK, then open it in your file manager. If required, allow installation from that source for this install, then turn the permission off again. Production builds since v0.2.0 use the same release certificate and Android package ID as NexRelay. If Android reports a signer conflict, check the certificate before taking any further action. Uninstalling can erase your workspace.

</details>

<details>
<summary>Check a download with SHA-256</summary>

In PowerShell, choose your downloaded file and compare its full hash with the line for that filename in the same release.

```powershell
$file = Read-Host 'Downloaded file path'
Get-FileHash -Algorithm SHA256 -LiteralPath $file
Get-Content .\SHA256SUMS.txt
```

</details>

<details>
<summary>Verify build provenance</summary>

With a recent GitHub CLI, verify the attestation for the exact file. Check the reported repository, source tag and release workflow. See [code signing](docs/code-signing.md) for the Android signer fingerprint and Windows guidance.

```powershell
$file = Read-Host 'Downloaded file path'
gh attestation verify "$file" -R AshishBytes/MeldHop
```

</details>

## Usage

### Quick start

1. Connect the PC and phone to the same Wi-Fi network or connect the PC to the phone's hotspot.
2. On Windows, open **Devices → Add device**. Confirm the local IPv4 address and show the pairing QR code.
3. On Android, open **Devices** and scan the code. Check the device names and approve the pairing on both devices.
4. Choose a photo on your phone, tap **Share → MeldHop**, review the destination and tap **Send**. **Delivered** means the receiver confirmed storage.

To send in the other direction, drop a file into the Windows workspace or type a note. To browse your phone from Windows, first grant access to a folder under **Files** on Android.

## Release channels

[Latest stable](https://github.com/AshishBytes/MeldHop/releases/latest) is the default for everyday use. [Release history](https://github.com/AshishBytes/MeldHop/releases) also includes prereleases. Check the [changelog](CHANGELOG.md) before switching channels. Android can prevent a return to a lower version code. Developer preview packages use a different signer and should stay on disposable test devices.

## Privacy and security

Local sharing needs no account, internet connection or cloud relay. Paired devices use mutually authenticated TLS 1.3 over QUIC. MeldHop verifies file contents with SHA-256. Protect pairing codes like passwords. Review per-device access in **Devices**, revoke unused folder grants and forget devices you no longer own.

External downloads contact the selected server. Report vulnerabilities privately using the [security policy](SECURITY.md).

## Known limitations

- Guest Wi-Fi and some hotspots isolate clients. Both devices must be able to reach each other.
- Legacy file frames allow up to 1 GiB. Both peers need `resume_v1` for recoverable transfers up to 64 GiB.
- Android restricts background clipboard access. Remote controls and phone features depend on device permissions. SMS dispatch is unavailable.
- Scheduled folder sync needs the desktop app running. Android providers can save an updated file as a sibling. Back up important folders first.

## Troubleshooting

**Paired but offline?** Check that both devices are still on the same local network. Guest Wi-Fi may block connections between devices. Try connecting the PC directly to the phone’s hotspot.

**Can’t see a phone folder?** Open **Files** on Android and grant access to that folder again. Pairing alone does not share the phone’s storage.

<details>
<summary>Network ports and interrupted downloads</summary>

Check the selected network and the firewall's private-network rules. Discovery uses UDP 5353 and trusted sharing uses UDP 46272. Pairing also uses a temporary UDP port. If multicast is blocked, try a manual IPv4 address in connection details. See the [hotspot test](docs/hotspot-test.md) and [paired sharing guide](docs/trusted-sharing.md).

If a partial download cannot resume, the server may have changed the file or ignored the Range request. Restart with a new copy.

</details>

## Building from source

<details>
<summary>Windows development</summary>

Install stable Rust, Visual Studio Build Tools with C++ and the Windows SDK. In PowerShell at the repository root, run

```powershell
rustup component add rustfmt clippy
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
.\scripts\check-links.ps1
cargo build --locked --release -p meldhop -p meldhop-desktop
```

The CLI and desktop executable appear under `target/release`. See the [roadmap](docs/roadmap.md) for Windows GNU toolchain notes.

</details>

<details>
<summary>Android development</summary>

Use JDK 17, Gradle 8.7, Android SDK 35, Build Tools 35.0.0 and the Android NDK. Set `ANDROID_HOME` to your SDK. Use a clean shell without Windows linker overrides.

```powershell
rustup target add aarch64-linux-android
.\scripts\build-android.ps1 -Ndk "$env:ANDROID_HOME\ndk\27.0.12077973"
gradle -p apps/android :app:assembleDebug
```

The APK is under `apps/android/app/build/outputs/apk/debug`. Keep debug builds separate from your production installation.

</details>

<details>
<summary>CLI usage</summary>

For a local transfer test, start the receiver in one terminal and run the sender in a second terminal in the same checkout. Use fresh output filenames and keep the invitation private.

```powershell
cargo run --locked -p meldhop -- receive 127.0.0.1:46271 received.txt local.invite
```

```powershell
cargo run --locked -p meldhop -- send local.invite README.md
Get-FileHash README.md,received.txt
```

</details>

## Architecture

The Windows desktop app uses Rust, egui and wgpu. The Android app uses Kotlin and calls the shared Rust transfer engine through JNI.

<details>
<summary>Technical details</summary>

`crates/protocol` defines the wire format and validation. `crates/transfer` implements authenticated sessions, streaming and receipts. Platform adapters handle local storage, permissions and presentation. Read the [architecture](docs/architecture.md) and [protocol](docs/protocol.md) for compatibility details.

</details>

## Meld ecosystem

[Meld](https://github.com/AshishBytes/Meld) lists MeldHop and [MeldCut](https://github.com/AshishBytes/MeldCut). To edit a transferred recording, open its saved folder on Windows and select the file in MeldCut.

## Contributing

Read the [contributor guide](CONTRIBUTING.md) and [code of conduct](CODE_OF_CONDUCT.md). Share ideas in [Discussions](https://github.com/AshishBytes/MeldHop/discussions) or follow the [roadmap](docs/roadmap.md).

## Contributors and acknowledgements

Maintained by Ashish Singh and [contributors](https://github.com/AshishBytes/MeldHop/graphs/contributors). Thanks to the Quinn, rustls and egui communities, the designers of Geist, Space Grotesk and Space Mono, and [ytm-rs](https://github.com/grapedjuice/ytm-rs) for repository presentation ideas.

## License

MeldHop is available under the [MIT license](LICENSE).
