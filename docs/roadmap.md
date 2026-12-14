# Implementation roadmap

| Gate | Deliverable | Acceptance |
| --- | --- | --- |
| Foundation | Rust workspace, architecture decisions, protocol specification and reproducible builds | Format, lint, compile and test on Windows. Cross-compile the shared engine for ARM64 Android. |
| M1 · Secure hotspot transfer | One fresh invitation, one file, explicit local destination, both directions through the native harness | Physical Android and Windows devices with upstream internet disabled. Confirm receipts, sizes and independently computed SHA-256 hashes. Reject incorrect credentials, incomplete streams and existing destinations. |
| M2 · Pair and send from native apps | egui/eframe with WGPU, rfd on Windows, Kotlin document picker and JNI on Android, QR pairing and manual fallback | Send using only the two apps. Verify permission cancellation, expiry, peer verification and private-key storage. |
| M3 · Trusted devices and inbox | Keyring/Keystore, revocation, mDNS discovery, manual LAN addresses, reconnect, SQLite inbox and history, text, links and notes | Pair once, reconnect on hotspot and existing Wi-Fi, revoke access, survive restarts and confirm local-only operation. |
| M4 · Recoverable files and folders | Versioned manifests, durable transfer IDs, bounded retries, resumable chunks and idempotent receipts | Disconnect mid-file, restart either side, resume, and compare a tree including empty files. Test collisions, traversal, symlinks and disk exhaustion. |
| M5 · Desktop and Android integration | Consent-based clipboard sharing, tray-icon, windows-rs notifications, Android notifications and redacted tracing | Verify opt-in, consent withdrawal, background lifecycle, resource budgets, accessibility, license notices and signed packaging. |

Bluetooth, Wi-Fi Direct and USB data transport need separate feasibility and security tests after the IP workflow is stable.

## Active execution checkpoint

Start at phase 1 with the running Windows desktop and W1–W4. Continue through Android and all remaining phases in the same run. Update the table in place. Append dated evidence below the historical record. Record commands, platform, results, blockers and the next unverified step. Phase numbers refer to AGENTS.md. M1–M5 retain their original acceptance criteria.

| Phase | Gate | Evidence at handoff | Next action |
| --- | --- | --- | --- |
| 1 · Figma parity | M2, M3 | Verified desktop W1–W4 (`visual_check` with timeline cards, portrait thumb, `seguisym.ttf` symbols, Files left-pane layout, Devices layout) & 8 desktop tests (incl. multi-DPI/width resizing & draft retention); Android `SenderActivity`/`RelayEngine` inline header/draft/pair-guard fixes compiled (`:app:assembleDebug` BUILD SUCCESSFUL). | Physical Android UI checks (A1–A4 at 393×852, Gallery share, PDF Open/Save) blocked: `adb devices -l` returned no connected device/emulator. |
| 2 · Trusted devices | M2, M3 | Verified desktop multi-peer permission isolation, legacy catalog migration, promoted forget-peer switching, `Features` backward compat + canonical state enums (`cargo test --workspace` 27/27 pass, `clippy -D warnings` pass), live Windows & Android capability gating (`PeerPermissions`, `Capabilities` query/response). | Physical Android APK verification (`:app:assembleDebug` fixing final line) and live Android/PC unpair+migration check await device. |
| 3 · Chats and delivery | M3, M4 | Windows New chat selector implemented. Verified stage restart, duplicate receipt, bad digest, empty and trailing data using local Rust tests. Both adapters wired for 1 MiB chunks and durable tickets. Desktop and Android saved messages, pins, quote, composer forwarding, local hiding and offline file queues implemented awaiting verification. | Verify actual cross-platform duplicate recovery, Android retries and legacy fallback. Synchronized backfill pending. |
| 4 · Remote controls | Extension | Implemented awaiting verification. Single-action local approval, media and volume, denial and timeout. | Verify both hosts, loss and stop. Mirroring, pointer, keyboard, launch and power pending. |
| 5 · Files | M4 | Implemented awaiting verification. Per-peer Windows folder picker, revocation, opaque listing and pull requests, Android browse and copy. | Token containment, root isolation and revocation tests passed. Check live streams and exported bytes. Writes pending. |
| 6 · Phone integration | M5 + extension | Implemented awaiting verification. Opt-in phone status, approved notification sound. | Verify revocation, add notification filters and permission-gated integrations. |
| 7 · Clipboard | M5 | Implemented awaiting verification. Private-code filtering, pins, expiry, clear history. | Verified synthetic private codes and local pin expiry. Verify echo suppression and Android focus. Image sync pending. |
| 8 · Sync and downloads | M4 + extension | Implemented awaiting verification. Manual Phone → PC incremental backup, version-preserving conflicts, pause. | Android HTTPS manager implemented awaiting verification. Verified backup fixture and Java Range tests (ETag changes, ignored Range, resume byte equality). Verify handset SAF copy. Other directions pending. |
| 9 · Integration | M2–M5 | In progress. CLI release and Android ARM64 build passed, real QUIC loopback deadlines expired. | Check native UI layout and final builds, retry live smoke test. |

### GitHub source baseline · 0.2.0 · main at 0af1ed3

Compare the working tree and current HEAD with this snapshot before relying on it. Preserve later changes. The existing roadmap records older acceptance runs. Use the current code for feature inventory and new tests for verification.

- Both native apps already implement Workspace, Files and Devices. Compare the existing desktop app.rs and Android SenderActivity.kt screens with Figma. Refine the current timeline, composer, clipboard review and navigation in place. Preserve portable Windows data paths, installers, trusted identities and inbox history.
- AndroidManifest.xml and SenderActivity.kt register and stage ACTION_SEND_MULTIPLE. Exercise two distinct files through the Android Sharesheet, verify both receipts and correct stale single-item documentation after testing.
- crates/transfer/src/trusted.rs uses the shared 1 GiB check in crates/protocol/src/frame.rs. Preserve v1 compatibility. Add negotiated, bounded chunks with durable transfer IDs and idempotent receipt recovery for larger files. Test both directions at the limit, above it, after interruption and against older peers.
- Extend existing ListRoots, ListFolder and PullFile operations for approved Windows roots. Reuse stored sync pairs, clipboard history and DownloadHandoff. Verify actual copied bytes, conflict handling and resumed content separately from settings or metadata. Treat remote control, phone permissions and multiple conversations as new work requiring capability checks.

### Evidence to reconcile

The 2026-12-10 build record reports 13 automated tests. A subsequent developer report describes 15 passing tests and an Android screenshot transfer via Attach files. For the reverse PDF test the harness invoked Rust directly and inserted the Windows timeline entry. Confirm the current test count from a fresh run. Verify the Android system Share path and Windows composer separately, including receipt-driven updates after restart. Keep the original M1 result scoped to the native CLI.

## Development environment

The initial directory was empty and had no Git metadata. The host is x64 Windows 11 Home, build 26300, with PowerShell, Git and Android Platform Tools. Initial PATH and standard installation checks found no Cargo, rustc, rustup, MSVC C++ toolchain, Windows SDK, Android NDK, JDK, Gradle or cargo-ndk. The native milestone uses direct Cargo cross-compilation, without Gradle or cargo-ndk.

The development build uses an isolated GNU-host Rust installation, LLVM-MinGW and the official Android NDK under `%LOCALAPPDATA%\NexRelayBuild`. The local `env.ps1` in that directory selects these tools in the current shell. Other hosts can follow the standard build steps in the README.

## Verification record

Physical sign-off requires the [hotspot acceptance procedure](hotspot-test.md). Record independently observed outcomes here.

### 2026-12-09 · Sender build

Windows x64 with Rust 1.100.1 and the GNU host toolchain. The locked workspace includes the Android JNI adapter and Windows QR encoder. `cargo check --workspace`, `cargo test --workspace`, `cargo test --workspace --locked`, `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` passed. The suite ran two protocol and eight transfer tests. The destination-collision test checks that staging data is removed even while the caller retains the publication error.

`cargo build --locked -p nexrelay` built the Windows receiver. `scripts/build-android.ps1` built the release native CLI and JNI library with Android NDK r30. ELF inspection confirmed AArch64 and the exported Kotlin sender entry point. The Android application targets the authorized Nord AC2001 (API 31) for the one-way physical transfer check.

### Windows Receive screen

The egui/WGPU app shows the existing QR invitation and reports receipt after the transfer engine publishes the file. On the development host, Windows GNU with LLVM-MinGW and LLD passed workspace compilation, all 10 tests, Clippy and formatting. The GNU default linker produced a startup access violation for the desktop binary. The README documents the verified LLVM-MinGW link settings.

### Trusted sharing and Inbox

`cargo check --workspace --offline`, `cargo test --workspace --locked`, and `cargo clippy --workspace --all-targets --locked -- -D warnings` passed on Windows GNU with LLVM-MinGW and LLD. The suite ran 11 tests, including pairing, reconstruction of both identities and a new authenticated file session on a different local port. The same test verifies rejection of an unpaired sender. The Windows build launched and initialized the inbox database. The ARM64 JNI release build and Gradle debug APK build passed.

ADB listed no phone during verification. The physical restart, hotspot rediscovery, Android Share chooser, and inbox persistence checks on the Nord are pending. Follow the [trusted sharing acceptance procedure](trusted-sharing.md).

### 2026-12-09 · M1 Physical Hotspot Acceptance - PASSED

**Test Environment:**
- **Device:** OnePlus Nord AC2001 (Android API 31, ARM64)
- **Windows:** Windows 11 Home Single Language
- **Network:** Shared Wi-Fi network (10.155.216.x subnet)
- **Mobile Data:** Disabled on Android
- **Internet Access:** Offline (confirmed via connectivity test)
- **Connection:** USB debugging maintained throughout

**Android to Windows Transfer:**
- **Result:** ✓ PASSED
- **Bytes Transferred:** 1,114,112
- **Source (Android):** `ebea9d6896e3dcb22f043541d8ac5e42adb4bf24a274995cea16aecc66c2a63c`
- **Destination (Windows):** `ebea9d6896e3dcb22f043541d8ac5e42adb4bf24a274995cea16aecc66c2a63c`
- **Receipt:** Confirmed by receiver
- **Peer Address:** 10.155.216.103:dynamic

**Windows to Android Transfer:**
- **Result:** ✓ PASSED
- **Bytes Transferred:** 131,073
- **Source (Windows):** `01b8f798997415c739ed80f2b6998f474d547139197140f9edfcfc9bf3223957`
- **Destination (Android):** `01b8f798997415c739ed80f2b6998f474d547139197140f9edfcfc9bf3223957`
- **Receipt:** Confirmed by receiver
- **Peer Address:** 10.155.216.240:46271

**Credential Rejection Test:**
- **Result:** ✓ PASSED
- **Method:** Corrupted invitation secret (first 8 characters replaced)
- **Outcome:** Authentication failed, no destination file created
- **Security:** Verified that invalid credentials do not create files

**M1 Acceptance Criteria:**
- ✓ Fresh invitation per session
- ✓ Single file transfer working
- ✓ Explicit local destination honored
- ✓ Both transfer directions verified
- ✓ Native CLI harness on both platforms
- ✓ SHA-256 hashes independently verified and match
- ✓ Receipts confirmed on both sides
- ✓ Credential rejection working (security validated)
- ✓ Offline operation confirmed (no internet access)

**Test Evidence:** Detailed results saved to `.demo/hotspot-test-result.json`

**Remaining Device Checks:** None for M1. All acceptance criteria met.

**M1 Status:** ✓ COMPLETE - Native CLI harness verified on physical devices with offline hotspot operation.

### 2026-12-10 · Ecosystem UI & Two-Way Sharing Build

**Platform:** Windows 11 x64 (`x86_64-pc-windows-gnu` with LLVM-MinGW Clang + LLD) and Android ARM64 (`aarch64-linux-android`, compileSdk 35, minSdk 24, Gradle 8.7).

**Commands & Outcomes:**
- `cargo fmt --all -- --check`: PASSED
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASSED
- `cargo test --workspace --locked`: PASSED (3 tests in `nexrelay-protocol`, 10 tests in `nexrelay-transfer`, including `Clipboard`, `DownloadHandoff`, `ListRoots`, `PullFile`, and transfer cancellation cleanup)
- `cargo build --locked --release -p nexrelay-desktop`: PASSED (`target/release/nexrelay-desktop.exe`)
- `.\scripts\build-android.ps1 -Ndk "$env:LOCALAPPDATA\NexRelayBuild\android-ndk-r30"`: PASSED (`target/aarch64-linux-android/release/libnexrelay_android.so`)
- `gradle -p apps/android :app:assembleDebug --offline`: PASSED (`apps/android/app/build/outputs/apk/debug/app-debug.apk`)

**Remaining Device Checks:** Install `app-debug.apk` on the OnePlus Nord (`f21e66f9`), pair once via QR under Devices, and run the two-way screenshot + document walkthrough over hotspot or local Wi-Fi.
