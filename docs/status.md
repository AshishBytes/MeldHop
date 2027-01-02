# MeldHop status (`v0.6.0`)

Short snapshot of what is true today. For full historical checkpoints and earlier milestone evidence, see [roadmap.md](roadmap.md).

## Current version & identity

| Item | Value |
| --- | --- |
| Release version | `0.6.0` ([CHANGELOG.md](../CHANGELOG.md)) |
| Android identity | `dev.meldhop.app` (`versionCode 10`, `minSdk 24` / `targetSdk 35`, `core` & `full` flavors; [build.gradle](../apps/android/app/build.gradle)) |
| Android provider / Keystore | `dev.meldhop.app.fileprovider`, alias `meldhop.device.storage` |
| Wire ALPNs / SNI / port | `meldhop/file/1`, `meldhop/share/1`, `meldhop/pair/1`, `receiver.meldhop.invalid`, UDP `46272` ([protocol.md](protocol.md)) |
| Discovery / QR | `_meldhop._udp.local.`, `meldhop-pair:` |
| Windows Inno Setup `AppId` | `{680A4940-E459-4923-8AD2-17414AB67CA8}` |

`v0.6.0` is a breaking identity migration from `NexRelay` (`dev.nexrelay.sender`). Update both Windows and Android to `v0.6.0+` and pair again.

## What works today

| Surface | Working capabilities |
| --- | --- |
| **Windows desktop** (`meldhop-desktop`) | Paired Workspace timeline, offline queue, drag-and-drop composer, granted-folder browsing & sync, clipboard history, remote control host with approval/stop, download handoff, portable `./data` mode, WinHTTP error mapping, and floating mini window ([README.md](../README.md)). |
| **Android** (`dev.meldhop.app`) | `core` release (default GitHub APK) and source-built `full` edition; QR pairing (`QrCaptureActivity` portrait-locked), `ACTION_SEND` / `ACTION_SEND_MULTIPLE`, SAF roots, folder sync, downloads, `Chat` / `Clipboard` / `History` tabs, APK sharing, and LocalSend v2. |
| **MeldHop Web** ([site/web.html](../site/web.html)) | No-install browser-to-browser WebRTC sharing for files, notes, links, and view-only screen share in supported browsers; local disk/IndexedDB streaming without a fixed file cap. |
| **PC Web drop** | Temporary Windows LAN link/QR for phones without an app: file upload/download, notes, approved read-only folder browsing & tab sync, and expiring media remote. |
| **LocalSend v2** | UDP multicast discovery, HTTP/HTTPS v2 transfers, certificate fingerprint checks, multi-recipient send, optional Receive PIN, Favorites/Quick Save, and reverse downloads. |
| **CLI** (`meldhop`) | Local single-file `receive` / `receive-qr` / `send` harness over QUIC/TLS for scripts and hotspot regressions. |

## Verified physical hardware results

Tested on a physical **OnePlus Nord (`AC2001`, Android 12)** over USB tether (see [roadmap.md](roadmap.md) for earlier `f21e66f9` runs and loopback evidence):

- **`v0.5.1` signed upgrade:** Upgraded cleanly on device; incoming LocalSend HTTPS returned `HTTP 200` with matching certificate fingerprint; browser-to-Android Web drop uploaded `42 B` + note and stopped cleanly via `STOP SHARING`.
- **`v0.6.0` debug build:** Verified portrait-locked QR scanner (`ROTATION_0`), `48 dp` Settings Accent swatches, all four `Files` segmented tabs visible at `1080×2400 @ 450 dpi`, and refreshed Android screenshots in [README.md](../README.md).

## Included in `v0.6.0` (PR #55, pending merge & release)

All items below are verified locally in the `release/v0.6.0` branch:

- **Desktop interface ranking & identity rotation:** Ranks LAN/Wi-Fi/hotspot ahead of WSL/virtual adapters (`apps/desktop/src/{net.rs,app/state.rs,app/devices.rs}`), and automatically rotates stale `receiver.nexrelay.invalid` certificates in Windows Credential Manager to `receiver.meldhop.invalid` (`crates/transfer/src/trusted.rs`, `apps/desktop/src/app/state.rs`).
- **Windows Firewall check:** Read-only `Block` / `PrivateOnly` inbound rule check on the Pair screen (`apps/desktop/src/{system.rs,app/devices.rs}`).
- **Connection doctor & diagnostics:** Runs local network/firewall/UDP checks and exports redacted diagnostics reports (`apps/desktop/src/{diagnostics.rs,main.rs,app/devices.rs}`, `apps/desktop/examples/visual_check.rs`).
- **Guest-link hardening & optional HTTPS:** 15-min default TTL, one-time token exchanged for `HttpOnly; SameSite=Strict` cookie, `Referrer-Policy: no-referrer`, `Cache-Control: no-store`, `X-Frame-Options: DENY`, URL scrub, access log with Revoke all, and optional self-signed HTTPS (`apps/desktop/src/{lan_share.rs,app/files.rs}`, `apps/android/app/src/main/java/dev/meldhop/app/{LanSharePolicy.java,LanShareServer.kt}`; folder/media remote stay HTTP-only for now).
- **Preview & shell fix:** Switched the image preview to `egui::Modal` with inline errors and replaced `explorer.exe` spawning with `ShellExecuteW` and `ILCreateFromPathW` + `SHOpenFolderAndSelectItems` (`apps/desktop/src/{storage.rs,app/transfers.rs}`).
- **Android & Windows UX polish:** Scroll-position fixes, higher-quality sent images, compact link cards, conflict-policy selector fix, redesigned PC file browsing, keyboard image paste (`ImagePaste.kt`), simplified Windows folder sync, compact message menu, and smaller image preview.
- **Manifest, web & docs quick wins:** Optional Android camera (`android:required="false"` in [AndroidManifest.xml](../apps/android/app/src/main/AndroidManifest.xml)), keyboard skip links ([site/index.html](../site/index.html), [site/web.html](../site/web.html), [site/web.css](../site/web.css)), this snapshot, and the top link in [roadmap.md](roadmap.md).
- **SQLite, accessibility & advisory cleanup:** Upgraded to `rusqlite 0.43.0` (bundled SQLite `3.54.1`, closing `RUSTSEC-2026-0459`), enabled `eframe` `"accesskit"` in [apps/desktop/Cargo.toml](../apps/desktop/Cargo.toml) plus a touchpad accessible label in `apps/desktop/src/app/remote.rs`, and cleared the ignore from [deny.toml](../deny.toml).

## Remaining external & future items

- **Windows Authenticode signing:** Installers and `.exe` binaries remain unsigned ([code-signing.md](code-signing.md)); verify `SHA256SUMS.txt` and build provenance attestations. Recommended path: free **SignPath Foundation** for OSS (Azure Artifact Signing is restricted in India).
- **Google Android Developer Verification:** External requirement ahead of wider sideloading distribution — **Free** limited tier (≤50 devices) or **$25** one-time fee for unlimited public installs.
- **Android toolchain & 16 KB ELF alignment gap:** [build.gradle](../apps/android/app/build.gradle) still pins AGP `8.6.1`, Kotlin `1.9.25`, and NDK `27.0.12077973` (CI gap vs. local `android-ndk-r30` 16 KB alignment); Option A toolchain bump and CI alignment check remain pending.
- **Folder/media remote HTTPS:** [portal.rs](../apps/desktop/src/lan_share/portal.rs) stays HTTP-only pending HTTPS/stream support.
- **Architecture & OS reach:** Public Android APK targets `arm64-v8a` only; native desktop binary is Windows-only.
- **Android `REQUEST_INSTALL_PACKAGES`:** Still declared in [AndroidManifest.xml](../apps/android/app/src/main/AndroidManifest.xml) for in-app self-updates.
- **Pending live acceptance tests:** Paired Windows ↔ Android `v0.6.0` end-to-end test and receiving from the official LocalSend app into MeldHop `v0.6.0` (test over **Wi-Fi/hotspot** rather than USB tethering due to a Windows `usb80236.sys` `0xBE` BSOD).

See [architecture.md](architecture.md) for platform boundaries and [SECURITY.md](../SECURITY.md) for reporting vulnerabilities.
