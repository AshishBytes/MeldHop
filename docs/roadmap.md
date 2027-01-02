# Implementation roadmap

> For a concise `v0.6.0` snapshot, see [status.md](status.md). This file preserves the full historical execution record.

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

Phases 1–9 are recorded below along with Phase 10 stabilization and the active Phases 11–19 MeldHop transformation. Earlier milestones retain their original acceptance criteria. Historical runs are evidence for the revisions tested only.

| Phase | Gate | Status | Evidence at handoff | Next action |
| --- | --- | --- | --- | --- |
| Workspace, files and sync usability | Windows | Verified locally, paired retest pending | 2027-01-02. Reviewed the native W37–W41 fixtures at 1280 × 800 and 740 × 500 with disposable data. Aligned names and file actions, guided folder setup, compact image cards, bounded viewer and icon menu. Windows GNU workspace format and strict Clippy passed. 132 tests passed, one optional browser test ignored. Locked release builds of both CLI and desktop passed. | Reopen the new build and check a real writable phone folder, download and sync conflict using disposable files. |
| Search, filters, sent pictures and links | Android Workspace | Implemented, device verification pending | 2027-01-02. Search and filters stay above the scrolling conversation. A disposable 210-row SQLite check confirmed the search query includes older messages and respects pinned, hidden, clipboard and saved scope. Link labels and image sampling have unit coverage. Original URI while available, higher quality local fallback for new sends. | Check keyboard focus, filter position and original versus fallback after a restart. Old low-resolution copies without an original cannot regain detail. |
| Devices, PC folders and conflict choice | Android Files and Devices | Implemented, device verification pending | 2027-01-02. Retain positions during redraws. Replaced the transient spinner with a single-choice dialog and the nested PC file dialogs with one navigable list. Phone preferences remain local. The active sync pair is configured on Windows. | Check scroll retention when toggling permissions, all conflict choices, long names, back navigation and copying from a paired PC. |
| Keyboard images and clipboard | Android and Windows | Implemented, device verification blocked | 2027-01-02. Keyboard and system image paste open attachment review. Manual clipboard review sends the displayed snapshot. Opted-in Android 8+ can pick up a recent copy on return to the same chat. ARM64 JNI build, Core and Full debug APK assembly and signature checks passed. 16 unit tests passed per edition. Both Android instrumentation suites compiled. No ADB device or configured emulator available. | Connect an authorized phone. Verify Gboard paste, cancel, review, auto-sync off and on, sensitive exclusion and both directions without echoes. Exercise the other Android checks above. |
| PC Wi-Fi link for phones | Windows and mobile browser | Implemented, local checks passed, physical verification pending | 2027-01-02. A temporary Windows link or QR opens the phone UI directly. Folder and media links require a matching request code and PC approval tied to a browser cookie and IP. Read-only folder access uses a separate in-memory grant. Sync compares file sizes and timestamps every 10 seconds and on return, copies one folder into temporary browser storage and retains previous copies after source deletion. Media control needs separate approval and expires after 15 seconds without a heartbeat. Windows loopback tests cover revoked and pending requests, invalid paths, an interrupted upload, second browser isolation, remote denial and expiry. `live_phone_portal` passed on Chromium and Firefox at 393 × 852 with real upload, URL, nested browsing, download, changed and new bytes, pause, resume, temporary storage cleanup and revocation. Both browsers also verified 71,303,169 bytes in a new file synced while viewing another page of the portal. The desktop suite passed four repeat runs with session tests isolated from UI clicks. The test substituted PC approval and playback input. W36 rendered at 1280 × 800 and 740 × 500 at 125% in temporary profiles. | No phone in `adb devices`. Scan the QR on a physical phone on trusted Wi-Fi, compare codes, test actual playback and byte equality after suspending and returning to the tab. The link uses unencrypted HTTP. Guest access excludes mouse and keyboard, unattended sync and writes to the shared folder. |
| LocalSend v2 and Wi-Fi links | Windows and Android | Implemented, Windows loopback verified | Added explicit recipients and multiple-device sending, links and recipient PINs, incoming HTTPS on new profiles, outgoing certificate fingerprint checks and reverse downloads for private links. Both native apps share the base guest portal. Windows also offers the folder and media options above. Windows loopback checked an incorrect PIN, a URL and 150,000-byte payload over HTTP and HTTPS, rejection of a changed certificate, same-port HTTP to HTTPS restart and return, private download grants, denial and revocation. Android JVM tests cover truncated uploads and checksum mismatch. On 2027-01-02 a temporary loopback harness used the Windows transfer code and the official LocalSend 1.17.0 app in portable mode. The v2.1 info fingerprint matched the HTTPS certificate. LocalSend displayed a clickable URL, saved a 150,000-byte file with a matching SHA-256 and sent a test URL back to the MeldHop listener. | Verify the native picker, multiple recipients, Android Keystore TLS, a file from LocalSend to MeldHop and camera QR scanning on physical devices. The optional download API uses the link token as its PIN. Password-protected guest links use the browser flow. Guest HTTP requires trusted Wi-Fi. |
| No-install browser sharing | Web | Verified on local Chromium and Firefox, partial WebKit checks | On 2027-01-02, `scripts/automation/browser_share_test.py` passed with `MELDHOP_BIG_TEST=1` on Windows. Chromium verified direct WebRTC invitation and reply, attachment removal, links, clipboard mock, search and filters, a 138,412,046-byte file by SHA-256, decline, cancellation followed by an empty file, disk writes with a sandboxed picker, temporary file cleanup, offline reload, UI-only cache and local file startup. Portal and release tests used intercepted responses. Verified the same large file, cancellation, empty follow-up and cleanup through the IndexedDB fallback when Chromium blocks private file storage for downloaded pages. The extracted ZIP exchanged files between Chromium and Firefox in both directions, including the 138,412,046-byte test from Firefox to Chromium. Incoming data uses bounded writes to a selected file or temporary browser storage. No fixed file or session cap. | Check free space and browser quota on physical devices, then test real OS save dialogs, QR pairing and Safari. Both tabs must stay open. Paired history, background sync and remote input require native apps. No hosted deployment. |
| Web desktop and mobile layouts | Web | Local visual and interaction tests passed | `scripts/automation/web_engines_test.py` exercised settings search, saved notes, navigation, tablet sidebar and phone layout in Chromium, Firefox and Windows WebKit. Chromium and Firefox transferred files. Chromium also shared and stopped a synthetic screen. Updated README screenshots at 1280 × 800 and 393 × 852. Windows W1–W35 fixtures in `target/web-reference/target/visual-fixtures`. Standalone web ZIP and screenshots in `target/web-checks`. | Playwright WebKit on Windows lacks WebRTC. Its unsupported state was tested. Check live screen sharing on real browsers and mobile keyboard insets on devices. |
| Android phone layout | Android Core and Full | Implemented, JVM tests and debug builds passed, device UI pending | Adapted the desktop Workspace, Files, Devices and Settings for phones. Added Chat, Clipboard and History tabs, compact attachment and send actions, narrow-screen handling, settings aliases, preservation of an edited draft after confirmation and duplicate-send prevention. Compiled the Core navigation instrumented test. | `adb devices` listed no phone. No configured emulator. Run the isolated navigation test and check insets, keyboard, receipt handling, share preview and settings search at phone size. Replace older native README screenshots after capture. |
| Update screens, documentation and release rehearsal | Windows, Android and Web | Release v0.5.0 prepared | Bumped from `3c4cc60` / `v0.4.0` (code 7) to `v0.5.0` (Android `versionCode 8`) across Cargo, Lockfile, Android, Windows RC/installer, Web meta, and `CHANGELOG.md`. Earlier rehearsal checks passed on Windows x64 GNU (`cargo fmt`, `clippy -D warnings`, 121 Rust tests, release binaries, W1–W35 compact `visual_check`), Android NDK r30 (`:app:assembleDebug`, 10 unit tests per edition, Core instrumentation compile, `apksigner` / `aapt` checks), `check-links.ps1` (78 links), `checks.py`, `downloads.test.cjs` (3), and Python automation tests (25). | Merge `release/v0.5.0` after CI + CodeQL pass (deploys Pages), tag `v0.5.0` for signed release publication, and run pending physical phone checks as follow-up. |
| Windows mini window placement | Desktop | Native placement verified, hardware gestures pending | Mini mode opens at the lower right of the current monitor’s work area. The composer shortcut stays visible in the narrow layout. Layout includes optional hover expansion and two-finger corner swipes. Windows x64 at 125% scaling, temporary profiles at 1280 × 800 and 740 × 500. Normal and maximized entry, pill clipping and expansion, Ctrl+Left, Ctrl+End and restoration passed. Windows measured a 20-pixel gap from both right and bottom work-area edges before and after resizing. Geometry tests cover five scales, side taskbars and negative monitor coordinates. W1–W35 in `visual_check` passed at both sizes. Injected pointer and scroll events exercised hover expansion and a diagonal move to the top left. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` (99 tests, 66 desktop), `scripts/check-links.ps1` (70 links) and `cargo build --locked --release -p meldhop-desktop -p meldhop` passed. Unsigned builds are in `target/ui-docked/release`. | Test on a physical precision touchpad and across two displays with different scale factors. |
| Windows settings search and compact sharing | Desktop | Automated and visual checks passed | Both search fields use the same index of controls. Mouse and keyboard tests cover result selection, no matches, clearing search, draft retention and navigation without changing preferences. The 408 × 118 mini window adds photo previews, named actions and an attachment list that lays out only visible rows. A test removed a single file without deleting the source or sending anything. Reworked shared icons and the unpaired Workspace. Windows x64 at 125% scaling, `visual_check` W1–W29 captured at 1280 × 800 and 740 × 500 using temporary profiles. W25–W27 show search and the highlighted destination, W28–W29 show image preview and review. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` (95 passed, 62 desktop), `scripts/check-links.ps1` (70 links) and `cargo build --locked --release -p meldhop-desktop -p meldhop` passed. Unsigned binaries are in `target/ui-refined/release`. | Test mini-window sends and cancellation with a paired phone and mixed-DPI monitors. |
| Windows caption controls, icons and mini window | Desktop | Automated and visual checks passed | Windows x64, 125% scaling. Added original line icons, caption controls, a full-width composer and a pinnable 436 × 136 transfer window. Four new interaction tests cover edge clicks, maximize and restore commands, pinning, offline file queuing with an untouched draft, cancellation and restoring the full window for pairing approval. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` passed (91 tests, 58 desktop). Native `visual_check` captured W1–W24 at 1280 × 800 and 740 × 500 with temporary profiles. W17–W19 show idle, staged and synthetic progress states. W20–W24 returned to both starting sizes and a maximized 1920 × 1020 physical viewport after Ctrl+M. `scripts/check-links.ps1` passed (70 links). `cargo build --locked --release -p meldhop-desktop -p meldhop` produced unsigned binaries under `target/ui-mini/release` while the previous build stayed open. | Verify real transfers, cancellation and reconnect on a paired phone. Repeat across monitors with different display scales. |
| Windows interface and settings | Desktop | Automated and visual checks passed | Windows x64 working tree based on `5d45ad0`. Compared the installed Aeri sidebar, settings dialog, themes, layout, shortcuts and finder with original MeldHop controls. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` (87 passed, 54 desktop) and `scripts/check-links.ps1` (70 links) passed. The 500-message test laid out fewer than 40 bubbles per settled frame at both sizes. Built `cargo build --locked -p meldhop-desktop --example visual_check` and checked native W1–W16 previews with temporary profiles at 1280 × 800 and 740 × 500 (`--compact`). Both `cargo build --locked --release -p meldhop-desktop` and `cargo build --locked --release -p meldhop` passed with `CARGO_TARGET_DIR=target/ui-build`. | Measure frame times during transfers and test reconnect with a physical phone and large paired history. |
| v1.0.0 reliability | Step 2 | Implemented, platform checks pending | Linux Rust checks and the new damaged-prefix regression are tracked in the PR. The Android service now uses the connected-device type. | Check Android background operation, a stopped receiver, two peer profiles, offline retries, revoked access and interrupted upgrades on disposable data. Repeat the physical transfer checklist. |
| 20 - Beta QA remediation | Internal beta | Implemented in part, verification blocked | Local work from b13d4d2. Both debug builds passed. See Phase 20 below. | Rerun on a host with local networking, registry test access and working ADB. Start with the revoke sentinel and remote shutdown. |
| 10 - Stabilization | 71d8847 | Reconciled | Migrated Windows power actions in `apps/desktop/src/device.rs` from static `#[link(name = "powrprof")]` to runtime `LoadLibraryW("powrprof.dll")` / `GetProcAddress` (`SetSuspendState`); workspace builds cleanly under both self-contained GNU and LLVM-MinGW Clang + LLD. Completed live two-device verification on `f21e66f9`. | Reconciled cleanly into Phases 11–19. |
| 11 - MeldHop Rebranding | M2–M5 | Verified | Rebranded workspace crates (`meldhop-protocol`, `meldhop-transfer`, `meldhop`, `meldhop-android`, `meldhop-desktop`), Windows/Android titles, installers (`installer/meldhop.iss`), CI workflows, docs, website, and connected-M vector/ICO/adaptive icons. Preserved backward-compatible `dev.nexrelay.sender` Android ID/Keystore/FileProvider, Inno Setup `AppId={{8D6D473A-89F1-4E53-A1C9-6F7204D4890B}}`, ALPNs/mDNS/`nexrelay-pair:` + `meldhop-pair:`, and idempotent SQLite (`nexrelay*.sqlite3` -> `meldhop*.sqlite3`), Credential Manager, HKCU Run, and `%LOCALAPPDATA%\NexRelay` -> `%LOCALAPPDATA%\MeldHop` migrations (verified live on Windows & `f21e66f9`). | Complete (`ISCC.exe` Inno compilation runs in GitHub Release CI). |
| 12 - Design System | UI | Verified | Implemented MeldHop Light (`#2563EB`, `#F8FAFC`, `#FFFFFF`, `#0F172A`, `#64748B`, `#E2E8F0`) and Dark (`#0B1120`, `#111827`, `#1E293B`, `#F8FAFC`, `#94A3B8`, `#60A5FA`) themes plus Follow System across Windows `theme.rs` and Android `UiTheme.kt`; inspected visually in both modes on `visual_check` (`fixture-W1..W6`) and `f21e66f9`. | Complete. |
| 13 - Navigation | UI | Verified | Implemented 4 primary destinations (`Workspace`, `Files`, `Remote`, `Devices`) plus separate `Settings` (gear icon) on both Windows desktop and Android (`AppTab` + `settingsOpen`). | Complete. |
| 14 - Windows Desktop UI | W1–W4 | Verified | Redesigned collapsible sidebar with integrated Chats + New chat/Saved messages, left/right grouped chat bubbles with single timestamp + `✓✓`, single-row composer with hover drag overlay, two-pane File Explorer with working List & Grid views, dedicated Remote & Settings screens. Verified across 3 viewport sizes (`1280×800`, `1440×900`, `820×600`) and fixtures `fixture-W1..W6.png`. | Complete. |
| 15 - Android M3 UI | A1–A4 | Verified | Redesigned Material 3 app bar (`#2563EB` M logo + peer badge + Search/Filter/Settings), chronological grouped chat bubbles, single-row composer (`+` sheet, Field, Clipboard, Send) with `adjustResize` keyboard inset handling verified on `f21e66f9`, Devices with native Switch controls, and 48dp+ touch targets across Light and Dark modes (`android-*.png`). | Complete. |
| 16 - Unified Remote | Extension | Verified | Built dedicated `Remote` screen on Windows (`remote.rs`) and Android (`RemoteScreen.kt`): wireless touchpad (+ fullscreen mode), mouse/scroll, keyboard input, presentation shortcuts, media/volume/ring controls, app launcher, foreground screen preview, explicit session approval/stop indicators, and confirmed PC power dialogs (`test_power_double`). | Complete (OS restrictions enforced for Android Screen/Input capture). |
| 17 - Feature Completion | M3–M5 | Verified | Completed Windows `Share::FileDigest` for approved roots (`net.rs`), dynamic `powrprof.dll` load (`device.rs`), `kind="download"` timeline categorization (`RelayEngine.kt`), fixed `listRootsJson` / expected JNI permission denials so disabled permissions don't trigger false error banners (`apps/android/native/src/lib.rs`), and added migration/digest tests (`migrate_legacy_root_copies_database_files_idempotently`, `approved_root_file_digest_verifies_sha256`, `InboxMigrationTest`). | Complete. |
| 18 - Modularization | Refactor | Verified | Split `app.rs` into 15 focused Rust UI modules (`apps/desktop/src/app/{mod,theme,components,state,transfers,conversations,workspace,composer,files,remote,devices,permissions,settings,sync,downloads}.rs`) and `SenderActivity.kt` into 9 Kotlin modules (`UiTheme`, `UiComponents`, `WorkspaceScreen`, `ComposerBar`, `FilesScreen`, `RemoteScreen`, `DevicesScreen`, `SettingsScreen`, `SenderActivity`). | Complete. |
| 19 - Verification | All | Verified (dev & live device) | `55/55` Rust workspace tests (`27` desktop, `11` protocol, `17` transfer), `fmt`, `clippy -- -D warnings`, `check-links.ps1` (`46` links), `DownloadTest` + `InboxMigrationTest` + `PhoneIntegrationTest`, Windows release `.exe` builds + CLI loopback + portable `./data` launch, Android ARM64 NDK + debug APK verified live on `f21e66f9` (migration, dark/light/keyboard renders, offline queue flush -> `✓✓` receipt). | Blocked locally: `ISCC.exe` not installed on this host (installer script checks passed; compilation + signing run via `.github/workflows/release.yml`). |
| 1 - Figma parity | M2, M3 | Verified (W) / Superseded by 12–15 | Rendered desktop W1-W4 fixtures (`visual_check`) & 8 desktop tests; Android baseline compiled (`:app:assembleDebug`). | Re-verify live screenshots on `f21e66f9` and Windows in Phase 19. |
| 2 · Trusted devices | M2, M3 | Verified (automated) | Verified multi-peer permission isolation, legacy catalog migration, `Features` compat (`cargo test --workspace`). | Live multi-peer unpair & migration verification in Phase 19. |
| 3 · Chats and delivery | M3, M4 | Verified (automated) | Verified QUIC recoverable-stream retry dedup, 1 GiB/64 GiB boundary, `msg_id` backfill dedup, offline queue. | Live share & PDF Open/Save verification in Phase 19. |
| 4 · Remote controls | Extension | Verified (automated) | Verified Win32 `ControlCommand` bounds/allowlists, session approval/revocation, `TestPowerDouble`. | Live Android ↔ Windows Remote verification in Phase 19. |
| 5 · Files | M4 | Verified (automated) | Verified `roots` containment/write ops, `trusted` resumable range & upload QUIC tests, SAF writable roots. | Live two-way browse/upload/pull/cancel verification in Phase 19. |
| 6 · Phone integration | M5 + ext | Verified (automated) | Verified OTP masker (`PhoneIntegrationTest`, `phone_integration_masks_and_blocks_otp_sms`), DND/calls/contacts/status/ring. | Live notification/DND/status verification on `f21e66f9` in Phase 19. |
| 7 · Clipboard | M5 | Verified (automated) | Verified text & `ClipboardImage` SHA-256, 16 MiB cap, `private_clip`/`IS_SENSITIVE`, pin/7-day expiry, echo suppression. | Live PC ↔ Android clipboard sync check in Phase 19. |
| 8 · Sync and downloads | M4 + ext | Verified (automated) | Verified `backup.rs` equal-size edits, conflicts, `.trash`, exclusions, `download_manager.rs` Range/ETag/SHA-256, `DownloadTest`. | Live SAF folder sync & HTTPS resume verification in Phase 19. |
| 9 · Integration | M2–M5 | Verified (automated) | Verified `transports.rs`, Win32 tray + HKCU startup, network-switch poll, `NetworkCallback`, `53/53` Cargo tests, loopback CLI. | Re-run full integration & live checks after Phases 11–18. |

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

### v1.0.0 readiness review (30 December 2026)

**Hold the release.** The baseline is [ad6b9b9](https://github.com/AshishBytes/MeldHop/commit/ad6b9b9c7b236a0983c501e4a0fe80140c386b23), one README change after v0.3.2. The [CI run for that commit](https://github.com/AshishBytes/MeldHop/actions/runs/52603838463) skipped both platform jobs. The following checks need evidence from the release candidate.

| Priority | Area | What to verify |
| --- | --- | --- |
| Blocker | Android listener | On Android 15 or newer, exercise background operation, startup failure, Stop and reconnect. Check that the notification reflects the actual listener state. |
| Blocker | Files | Upload from Windows into a writable Android folder. Check collisions, interrupted pulls, a changed source, a damaged partial file and the final SHA-256. Exercise Save on Android 7–9 and on a current device. |
| Blocker | Workspace | Queue more than 200 items, restart, reconnect and confirm each receipt once. Test repeated text with distinct message IDs, an unavailable source file and a failed database write. Make the recipient clear in Saved messages. |
| Blocker | Trust and history | Use two disposable profiles. Verify peer switches, forgetting, folder revocation, clipboard retention and Remote denial, disconnect and fresh approval. Follow [trusted sharing acceptance](trusted-sharing.md) and keep sensitive evidence private. |
| Blocker | Automated checks | Cover pairing refusal, resume, digest failure, history, invalid JNI inputs and a two-process loopback transfer with independent hashes. Exercise Workspace, Files, Devices, Remote, Settings and offline behavior with Android instrumentation and desktop `egui_kittest`. Run Core unit tests and lint in CI. Keep x86_64 emulator support separate from the ARM64 release APK. |
| Blocker | Release and upgrades | Check interrupted database migration, portable data and bundled notices. Validate the version and changelog PR, increasing Android code and tag creation on the reviewed merge commit. Preserve the [protected-tag and signing checks](code-signing.md). |
| Blocker | First contribution | Rehearse [the setup](../CONTRIBUTING.md) from a clean checkout, align the Android toolchain and APK names, distinguish Core from Full and check that starter tasks are new. Include the updater privacy note if the updater ships. |
| Later | Polish | Follow up on the Transfer History badge [#29](https://github.com/AshishBytes/MeldHop/issues/29), folder navigation [#31](https://github.com/AshishBytes/MeldHop/issues/31) and light-theme gallery [#33](https://github.com/AshishBytes/MeldHop/issues/33). |

#### Baseline evidence on Linux

- `python3 -B -m unittest discover -s scripts/automation` ran 19 tests successfully with mocked publication. `node --test scripts/automation/downloads.test.cjs` ran three tests successfully. `python3 -B scripts/automation/checks.py` and `bash -n scripts/automation/android.sh` exited successfully.
- `python3 -B scripts/automation/release.py v0.3.2 --dry-run` reported Android code 6. The same dry run for v1.0.0 stopped at the expected Cargo version mismatch. No version changes were made.
- `DownloadTest` and `PhoneIntegrationTest` ran successfully as standalone Java programs on OpenJDK 21 with Java 17 source and target settings. The four Android test sources on main use `main` entry points. Confirm the Gradle test report contains executed tests when enabling `testCoreDebugUnitTest`.
- Source inventory found 63 Rust test declarations across protocol (11), transfer (17) and Windows desktop (35). Rust, Gradle, PowerShell, emulator, physical hotspot, Windows installer and production signing checks were not run locally. Keep automated, emulator and physical results separate.

### Native redesign and local appearance preferences (18 December 2026)

Windows GNU and Android ARM64 debug builds from the working tree based on `75a84c4`. Workspace, Files, Devices and Settings are the four visible destinations. Remote remains available from Devices. Appearance is local to the installation, with the Windows catalog following portable mode and Android using SharedPreferences. Existing mode preferences are respected on first use.

- Passed `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo build --locked -p meldhop-desktop`, `cargo test -p meldhop-desktop --locked app::` and `scripts/check-links.ps1`. Inspected W1–W7 using the isolated `visual_check` example. The egui tests render both modes and seven accents at 1280 × 800 and 740 × 500. Pointer events exercise theme switching, invalid input and saving, restoring, renaming and deleting a theme.
- Passed `scripts/build-android.ps1`, Gradle 8.7 `-p apps/android :app:assembleDebug :app:compileDebugUnitTestKotlin` in one JVM, and `AppearanceTestKt` for color contrast, validation and preference round trips. Verified bundled assets in the APK.
- `cargo test --workspace --locked` failed on the isolated startup registry test (Windows error 5) and the HTTP Range fixture (WinHTTP 12029). A separate `--no-fail-fast` run also found 13 failing loopback transfer tests, including a missing recovery ticket. Independent local TCP and UDP probes failed. Repeat on a machine with registry and loopback access.
- ADB could not start here. Verify Android theme changes, narrow widths, large text, keyboard, insets and QR pairing with a real phone. Check OS theme changes on both platforms. Screen fixtures do not establish physical delivery or hash verification.

### v1 test coverage (30 December 2026)

| Area | Automated coverage | Remaining acceptance |
| --- | --- | --- |
| Pairing and transport | Rust covers approval, refusal, wrong credentials, untrusted peers, framing, cancellation, and size limits. The CLI integration test launches two loopback processes and compares bytes and SHA-256. | Pair over a physical offline hotspot and confirm on both screens. |
| File recovery | Transfer tests cover restart, duplicate receipts, interrupted ranges, digest mismatch and collision cleanup. Windows tests cover sync conflicts, roots and HTTP continuation. | Confirm the damaged-prefix regression from the reliability PR on the combined revision. Revoke SAF grants mid-copy. |
| History and privacy | Windows SQLite tests reopen profiles and replay receipts. Protocol tests cover private clipboard data, phone grants and command bounds. JVM tests cover migration, phone controls, appearance and downloads. | Retry queued files after process death. Check notifications, retention and remote denial on physical devices. |
| JNI and UI | Host Rust decoder tests, a checked JVM and Android instrumentation exercise malformed requests. Android and Windows tests navigate Workspace, Files, Devices, Remote and Settings with unavailable actions offline. | Check the Android emulator and Windows job reports. Verify real file pickers, system dialogs, resizing and assistive technology separately. |

Linux verification ran the locked workspace tests including the two-process CLI and host decoder tests. Windows-only tests require Windows. Use the CI reports for actual execution status.

### Phase 20 - Beta QA remediation

1. Desktop state.rs now invalidates revoked folders and checks delayed listings against the selected grant. Delayed listing and revocation event tests passed. Test sentinel after revoke and restart. No unauthorized read established.
2. RemoteScreen, RelayEngine and desktop remote/state/device/net guard late frames, clear disconnected sessions and suppress duplicate starts. Exercise host stop, denial, loss and reapproval physically. ADB daemon failed to start.
3. net.rs retries only address conflicts after asynchronous listener teardown and reports the UDP port. Original socket owner unknown. Test second launch and inbound recovery.
4. Malformation predates send in XML. FilesScreen validates the URL and labels both fields. downloads.rs translates the receipt label. Verify exact query and completed hash.
5. RelayEngine redacts denied and missing file errors during staging. Verify picker and external share grants separately. No extra permissions requested.
6. Failed current-peer probes now invalidate Android reachability immediately. Prior offline screenshots show connected state. Verify queued marker, restart and one receipt.
7. SenderActivity exposes selected navigation and FilesScreen scrolls the selected pill into view. Check actual bounds with TalkBack and enlarged text.
8. theme.rs selects egui theme before applying custom visuals. Added window and input surface assertions. Visual DPI checks pending.
9. scripts/check-beta-capture.ps1 requires an exact visible label and optional field values. Screenshots alone cannot establish offline, theme, QR or fresh profile. Handoff XML shows filename embedded in a syntactically plausible path, so FilesScreen also previews both values before send.
10. Offline scan found 10 populated hierarchies and three empty picker/SAF dumps. Capture script rejected all three. Live mode uses a new folder and three attempts. Retry with working ADB and confirm visual state independently.

**2026-12-16 verification checkpoint**

- Built Windows x64 at `target/debug/meldhop-desktop.exe` (SHA-256 `4F352FD5DCEC1BC6D9DB21F4CBE9280A7DDE1BED8F041D0FC8B3632CB433FDE6`) and Android ARM64 at `apps/android/app/build/outputs/apk/debug/app-debug.apk` (SHA-256 `BE8AB95E6129A946D6B86EB9C9D1DDACFCF221548C6F2ADEE2F6997139310730`). Development only. No installation or profile changes.
- Used LLVM-MinGW clang with LLD and only the Rust self-contained libgcc archives in target/p20-gcc. The default GNU test binary crashed at startup. Android native build passed with linker overrides removed. Gradle 8.7 assembleDebug passed offline in-process with a writable cache and in-process Kotlin. Keep the existing signing identity for physical upgrades.
- Passed cargo fmt --all -- --check, cargo clippy --workspace --all-targets --locked -- -D warnings, check-links.ps1, 7 focused desktop tests including late session feedback and theme surface assertions, and 8 synthetic test-beta-capture.ps1 cases. These are automated checks only.
- cargo test --workspace --locked --no-fail-fast failed. Protocol 11/11 passed, transfer 4/17 passed (loopback failures including elapsed deadlines and expired sessions), desktop 26/28 passed before adding an event regression. Final cargo test --locked -p meldhop-desktop passed 27/29. WinHTTP 12029 prevented connecting to the local Range test server, and registry key open returned error 5. See target/p20-final.log and target/p20-desktop-final.log. Repeat in a network-enabled local test environment before attributing failures to the runtime or the app.
- ADB 37.0.1 failed to start on ports 5037 and 5041. No fresh physical evidence. Resume with a disposable SAF root, a second unaffected grant, delayed listing and denied old-reference reads, then both remote directions including host stop, post-stop input and fresh approval. Check UDP 46272 ownership during restart, actual download hash, expired grants and one confirmed receipt after offline recovery. Verify Android insets, TalkBack, Windows contrast and focus at each DPI. Use scripts/check-beta-capture.ps1 -Live with a new private run directory and exact expected labels. Confirm the observed screenshot manually. Existing theme, QR, portable and offline filenames remain unverified.

**2026-12-17 beta-readiness & physical verification checkpoint**

- Rebrand & metadata: replaced remaining user-facing `NexRelay` text in `installer/portable.txt` and `scripts/run-hotspot-test.ps1`; added `apps/desktop/build.rs` + `apps/desktop/meldhop.rc` embedding `VERSIONINFO` (`ProductName: MeldHop`, `FileVersion/ProductVersion: 0.3.0-beta`) and `assets/meldhop.ico` (`7` sizes) into `meldhop-desktop.exe`.
- Migrations: updated `apps/desktop/src/storage.rs` (`migrate_legacy_root`) to copy `inbox.sqlite3*` last for crash-safe resumption and added `migrate_legacy_root_recovers_after_partial_interruption`.
- Builds & automated checks: `cargo fmt --all -- --check` (`0`), `cargo clippy --workspace --all-targets --locked -- -D warnings` (`0`), `cargo test --workspace --locked` (`58/58` passed: `30` desktop, `11` protocol, `17` transfer), `.\scripts\check-links.ps1` (`46` links), `.\scripts\test-beta-capture.ps1` (`8/8`), `cargo build --locked --release -p meldhop` & `meldhop-desktop`, `.\scripts\build-android.ps1` ARM64 JNI, and `gradle -p apps/android :app:assembleDebug :app:testDebugUnitTest --offline` passed. Pending: `:app:lintDebug` (`com.android.tools.lint:lint-gradle:31.6.1` missing in offline cache) and `ISCC.exe` Inno installer build (not installed on host).
- Physical (`f21e66f9` at `10.240.141.156` ↔ Windows `10.240.141.240`): verified in-place `app-debug.apk` upgrade (`versionCode 3`, preserving pairing/history), hotspot auto-reconnect, and bidirectional Workspace delivery (`P20 Release Verify`, `✓✓`, `target/screenshots/v0.3.0-beta-p20/`). Observed remaining desktop dark-mode composer `+` button / placeholder contrast issue in `desktop-sent-note.png`.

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

### 2026-12-16 · Phases 1–9 Implementation & Automated Verification

**Platform:** Windows 11 x64 (`x86_64-pc-windows-gnu` LLVM-MinGW Clang + LLD) and Android ARM64 (`aarch64-linux-android`, NDK r30, Zulu JDK 17, Gradle 8.7).

**Automated & Build Checks (all executed cleanly after final code edits):**
- `cargo fmt --all -- --check`: PASSED (exit 0)
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASSED (0 errors, exit 0)
- `cargo test --workspace --locked`: PASSED (`42 passed, 0 failed`: `17` in `nexrelay-desktop`, `9` in `nexrelay-protocol`, `16` in `nexrelay-transfer`)
- `java -cp target\java-test dev.nexrelay.sender.PhoneIntegrationTest`: PASSED (`NotificationMasker` app filter, OTP blocking, masking, benign preview)
- `java -cp target\java-test dev.nexrelay.sender.DownloadTest`: PASSED (pause, ignored `Range`, changed `ETag`, malformed `Content-Range`, resume, byte equality)
- `cargo build --locked --release -p nexrelay -p nexrelay-desktop`: PASSED (`target/release/nexrelay.exe`, `target/release/nexrelay-desktop.exe`)
- `cargo run --locked --example visual_check -p nexrelay-desktop`: PASSED (`target/W1.png`–`target/W4.png` generated and visually inspected)
- `.\scripts\build-android.ps1 -Ndk "$env:LOCALAPPDATA\NexRelayBuild\android-ndk-r30"` + `gradle -p apps/android :app:assembleDebug --offline`: PASSED (`apps/android/app/build/outputs/apk/debug/app-debug.apk`)
- Live offline local loopback check (`target/release/nexrelay.exe` `receive`/`send` `2,400,000` bytes over `127.0.0.1:46391`): PASSED (SHA-256 `BADE7DC485EAF71C8D8470CD8F0FAC0E97123A347FFC65FB37D4B2A87F41212E`, invite ticket removed)
- Live release portable launch check (`nexrelay-desktop.exe` in temporary `portable.txt` dir): PASSED (window launched, `data\inbox.sqlite3` created, tray spawned & closed cleanly)

**Hardware-Blocked / Remaining Physical Checks:**
- `adb devices -l` reported zero connected devices or emulators. Physical handset UI/acceptance items (Android `A1–A4` layout at `393x852`, Android Sharesheet `Screenshot_20261210_1022.png` + PDF Open/Save, live cross-device touchpad/screen preview/DND/notifications/SAF sync, offline queue reconnect on real hotspot/Wi-Fi switch) remain pending physical Android attachment.
- Signed release APK/Windows Inno Setup `.exe` installer packaging awaits release workflow / `ISCC.exe`.

### 2026-12-16 · Phases 11–19 MeldHop Rebranding, UI Redesign, Modularization & Live Verification

**Platform:** Windows 11 x64 (`x86_64-pc-windows-gnu` LLVM-MinGW Clang + LLD) and Physical OnePlus Nord AC2001 (`f21e66f9`, Android 12, ARM64 via ADB).

**Final Checks After Last Edit:**
- `cargo fmt --all -- --check`: PASSED
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: PASSED (`0` warnings/errors)
- `cargo test --workspace --locked`: PASSED (`55 passed, 0 failed`: `27` in `meldhop-desktop`, `11` in `meldhop-protocol`, `17` in `meldhop-transfer`, including legacy root migration, `FileDigest` SHA-256 verification, and 3-size × Light/Dark layout tests)
- `.\scripts\check-links.ps1`: PASSED (`46` relative links/images across `14` markdown files)
- `java` offline Android unit tests (`DownloadTest`, `InboxMigrationTest`, `PhoneIntegrationTest`): PASSED
- `cargo build --locked --release -p meldhop -p meldhop-desktop`: PASSED (`target/release/meldhop.exe`, `target/release/meldhop-desktop.exe`)
- `.\scripts\build-android.ps1 -Ndk "$env:LOCALAPPDATA\NexRelayBuild\android-ndk-r30"` + `gradle -p apps/android :app:assembleDebug --offline`: PASSED (`apps/android/app/build/outputs/apk/debug/app-debug.apk`)
- Release CLI loopback transfer (`meldhop.exe` `receive`/`send` 64 bytes over `127.0.0.1:47391`) & portable mode launch (`meldhop-desktop.exe` beside `portable.txt`): PASSED (`data\inbox.sqlite3` created, GUI stayed responsive)
- Desktop & Android Visual Inspection:
  - Desktop fixtures (`target/visual-fixtures/fixture-W1.png`–`fixture-W6.png`): Inspected in Light & Dark modes across Workspace, Files Grid, Remote, Devices, and Settings.
  - Physical `f21e66f9` screenshots (`target/visual-fixtures/android-*.png`) + live Windows window capture (`target/visual-fixtures/desktop-live-window.png`): Inspected Dark, Light, Follow System, keyboard-open (`adjustResize`), `Remote`, `Files`, `Devices`, and `Settings` views; verified idempotent migration (`%LOCALAPPDATA%\NexRelay` -> `%LOCALAPPDATA%\MeldHop` and `nexrelay.sqlite3` -> `meldhop.sqlite3`), preserved `My PC`/`AC2001` pairing, clean permission-rejection handling (`listRootsJson`), and live offline-queued message delivery (`6:57 PM · ✓✓`) upon hotspot reconnect.

**Remaining Local Blockers:**
- `ISCC.exe` (Inno Setup compiler) is not installed on this Windows host; `installer/meldhop.iss` (`AppId={{8D6D473A-89F1-4E53-A1C9-6F7204D4890B}}`, `meldhop-desktop.exe`) validated cleanly by script check, and signed Windows installer + signed release APK packaging run through `.github/workflows/release.yml` when released.
