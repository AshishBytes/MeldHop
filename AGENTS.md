# Working on MeldHop

MeldHop (*Your devices. One workspace.*) moves personal files, messages, folders, remote controls, and clipboard items between nearby devices. Preserve local operation without accounts, internet connectivity, DNS resolution or a cloud relay.

Support both `"Resume MeldHop"` and `"Resume NexRelay"` recovery commands by reading [the active checkpoint](docs/roadmap.md#active-execution-checkpoint) and reconciling against the working tree.

### Intentional legacy identifiers preserved for backward compatibility

- Android `applicationId` / namespace / authority: `dev.nexrelay.sender`, `dev.nexrelay.sender.fileprovider`, Keystore alias `nexrelay.device.storage`, JNI prefix `Java_dev_nexrelay_sender_*`.
- Wire/mDNS identifiers: `nexrelay/file/1`, `nexrelay/share/1`, `nexrelay/pair/1`, `receiver.nexrelay.invalid`, `_nexrelay._udp.local.`, and `nexrelay-pair:` QR prefix (also accepting `meldhop-pair:`).
- Windows Inno Setup upgrade `AppId={{8D6D473A-89F1-4E53-A1C9-6F7204D4890B}}`.
- Idempotent migrations: `%LOCALAPPDATA%\NexRelay` -> `%LOCALAPPDATA%\MeldHop`, Credential Manager `"NexRelay"` -> `"MeldHop"`, HKCU Run `"NexRelay"` -> `"MeldHop"`, Android SQLite `nexrelay<scope>.sqlite3` -> `meldhop<scope>.sqlite3`.
- External toolchain directory (`%LOCALAPPDATA%\NexRelayBuild`) and GitHub remote repository URLs remain unchanged until moved separately.

## All-phase execution mode

Activate this mode when the user requests all phases or resumes an all-phase run. For ordinary tasks follow the scope of that request. These phase numbers are independent of the existing M1/M2 milestone labels.

Complete phases 1–9 in one continuous session. Start implementing immediately after a focused inspection. Work in small, testable changes and automatically proceed after each checkpoint. A plan, a successful build, or the end of a phase is an intermediate result. Continue until every feasible task is complete. Ask only for decisions or permissions that genuinely block progress.

- Inspect git status, local instructions, existing implementations, docs/roadmap.md, available build tools, Figma access and authorized test devices once. Protect user changes, histories, pairing identities and portable mode. Verify existing work before rewriting it.
- Update the existing Active execution checkpoint table in docs/roadmap.md in place. Track individual features as pending, implemented awaiting verification, verified or blocked. Record evidence, exact blockers and the next action after each slice. On resumption reconcile the checklist against the working tree and continue from the first unfinished dependency.
- Run focused checks after each slice. Repair regressions before building on affected code. If a tool, device, permission or platform limitation blocks a task, record it, continue independent work across all phases and retry when possible. Keep progress updates short and avoid repeating logs or full audits.
- Use existing native architecture and commercially compatible dependencies. Keep changes backward compatible through migrations, protocol negotiation and explicit capability checks. Scope data and permissions to the authenticated peer. Revoke access when a device is forgotten. Use temporary test data and consented devices.
- Keep integration work local. Release workflows, publishing, pushing and tagging require a separate user request.

### GitHub source baseline · 0.2.0 · main at 0af1ed3

Compare the working tree and current HEAD with this snapshot before relying on it. Preserve later changes. The existing roadmap records older acceptance runs. Use the current code for feature inventory and new tests for verification.

- Both native apps already implement Workspace, Files and Devices. Compare the existing desktop app.rs and Android SenderActivity.kt screens with Figma. Refine the current timeline, composer, clipboard review and navigation in place. Preserve portable Windows data paths, installers, trusted identities and inbox history.
- AndroidManifest.xml and SenderActivity.kt register and stage ACTION_SEND_MULTIPLE. Exercise two distinct files through the Android Sharesheet, verify both receipts and correct stale single-item documentation after testing.
- crates/transfer/src/trusted.rs uses the shared 1 GiB check in crates/protocol/src/frame.rs. Preserve v1 compatibility. Add negotiated, bounded chunks with durable transfer IDs and idempotent receipt recovery for larger files. Test both directions at the limit, above it, after interruption and against older peers.
- Extend existing ListRoots, ListFolder and PullFile operations for approved Windows roots. Reuse stored sync pairs, clipboard history and DownloadHandoff. Verify actual copied bytes, conflict handling and resumed content separately from settings or metadata. Treat remote control, phone permissions and multiple conversations as new work requiring capability checks.

### Existing project baseline

Read [the active checkpoint](docs/roadmap.md#active-execution-checkpoint) first. The nine phases organize execution across the original M1–M5 acceptance gates. Keep the historical verification record intact. Start with the Windows UI comparison. Use current source, build output and live Figma to check dated assumptions. Run the full sequence in one session when requested, moving automatically between tasks.

- M1 passed on physical devices. Preserve the CLI harness and use [hotspot-test.md](docs/hotspot-test.md) for regressions. Use [trusted-sharing.md](docs/trusted-sharing.md) for paired app acceptance, mapping older Inbox labels to the current Workspace. Test the actual Windows picker or drop target and Send button. A direct Rust call or manual database insert cannot establish UI acceptance.
- Read [architecture.md](docs/architecture.md) for platform boundaries. Some future-tense sections describe the M1 implementation. Inspect existing Kotlin, JNI, Rust and SQLite paths before adding equivalents. Preserve the installed user's identity and migrate stored records safely.
- Follow [protocol.md](docs/protocol.md). Keep the legacy single-file protocol separate from pairing and trusted sharing while respecting their shared file limit. Reuse existing Share variants, pinning, bounds and receipt semantics. Implement the M4 recovery primitives before automatic file retries or sync. Test lost acknowledgments, duplicate delivery and restarts. A disconnected send with unknown receipt must be reconciled before retry.
- Use the documented Windows GNU setup when applicable. Check for the local NexRelayBuild env.ps1 and installed NDK path before building. Preserve the LLVM-MinGW and LLD setup for Windows and isolate Android builds from Windows linker overrides. Follow [code-signing.md](docs/code-signing.md) for release verification. A debug APK build is development evidence only.

### 1. Figma parity, Windows first

Use [NexRelay in Figma](https://www.figma.com/design/sB2lxKLmJSw5V5GfiEo8rz/nextrelay?node-id=0-1). Inspect current frames, component variants, prototype interactions and design tokens. Compare actual app screenshots with corresponding frames. If access fails, use available references and flag visual parity as unverified.

Implement W1–W4 at 1280 × 800 first, then A1–A4 at 393 × 852. Match spacing, type, icons, surfaces, sidebar, bottom navigation, controls, hover, keyboard focus, drag targets, dialogs and progress. Test desktop resizing and DPI, Android insets, keyboard and 48dp touch targets. Use reusable platform components. Compare fresh screenshots and correct discrepancies.

Keep three primary destinations on both platforms. Workspace holds chats, clipboard and transfers. Files holds browsing, sync and downloads. Devices holds pairing, permissions, remote controls and phone integration. Extend this design for new features.

Verify Gallery → Share → NexRelay → editable preview → My PC → Send → delivered screenshot on Windows. Drop Project_Brief_v2.pdf into the Windows composer and send it back. Check the Android Open and Save actions. Use Screenshot_20261210_1022.png and a 2.4 MB PDF as test fixtures only. Keep offline history readable, disable unavailable remote actions and offer Reconnect. Reserve QR for adding a device. Check navigation preserves preferences and drafts.

### 2. Shared ecosystem foundation

Support multiple trusted devices, stable peer identities, per-device permissions, capability discovery, storage migration and a common connection and transfer state model. Verify isolation between two peers, restart persistence, unpairing and compatibility with existing installations.

### 3. Workspace and new chats

Implement New chat for a trusted device, saved messages, per-peer persistent synchronized history, search, filters, pins, replies, forwarding, copy and deletion with clear scope. Support notes, links, documents, photos, video, screenshots, multi-attachment previews, drag-and-drop and pasted images. Build a durable queue with cancellation, retry, deduplication, interrupted transfer recovery and offline delivery. Verify restart and reconnect produce one stored item and a confirmed receipt.

### 4. Bidirectional remote control

Implement Android-to-Windows touchpad, scrolling, gestures, keyboard, media, volume, presentations, app launching, switching windows, screenshots, mirroring, interactive control, customizable shortcuts and confirmed power actions. Implement Windows-to-Android mirroring, pointer, keyboard, navigation, media, volume, screenshots, supported app launching and authorized file management through supported APIs.

Require explicit host approval for control sessions, visible active indicators, scoped permissions and immediate local disconnect. End control on revocation or connection loss. Verify denial and stop behavior. Test power commands with safe test doubles. Document platform restrictions precisely.

### 5. Two-way file browser

Browse only explicitly granted roots on both devices. Use Android SAF and a Windows local picker. Provide two-pane desktop and mobile browsing, breadcrumbs, tree, storage, search, sorting, filters, grid/list, favorites, previews and properties. Support multi-select, copy/paste, upload/download, drag-and-drop, create, rename, move and confirmed delete with separate write permission. Show progress, speed, pause, resume and cancel. Test large streams, collisions, path containment, integrity and revocation during browsing.

### 6. Phone integration

Implement opt-in notifications with app filters, battery, charging, network and storage status, ring device, supported call notifications, contacts, call history, Do Not Disturb and SMS viewing/replies where platform permissions and distribution rules permit. Mask sensitive content by default. Require explicit per-item approval on the phone for temporary sensitive previews. Never automatically forward or persist OTPs. Exclude sensitive text from logs, history and clipboard sync. Test with synthetic messages and denied permissions.

### 7. Universal clipboard

Implement manual sharing and optional automatic sync for text, links and supported images, foreground-aware Android behavior, history, pins, expiration, clearing and duplicate/echo prevention. Keep automatic sharing off by default. Verify both directions and sensitive-content exclusion.

### 8. Folder sync and download continuity

Implement selected folder pairs, camera and screenshot backup, incremental one-way and two-way sync, conflict handling, version recovery, exclusions, storage limits, network preferences, pause and restart recovery. Default to preserving both conflicting copies. Verify permission loss and safe deletion using disposable folders.

Implement link handoff and managed downloads with progress, history, retry, pause and resume. Transfer verified partial bytes when authorized. Validate resource identity and HTTP Range responses before appending. Offer a clean restart if the resource changed. Test interrupted downloads and servers ignoring Range.

### 9. Connectivity and final integration

Verify automatic rediscovery and authenticated reconnection over offline hotspot, Wi-Fi and Ethernet, manual IP fallback, network switching, multiple peers, tray behavior, optional Windows startup and Android foreground service lifecycle. Prepare modular extension points for future Bluetooth, Wi-Fi Direct, USB and opt-in encrypted cross-network transport. Track these future transports separately from working local capabilities.

Run the full checks and builds below, launch available targets, then exercise the real UI in both directions with internet disabled. Verify pairing survives restart, offline queue recovery, access revocation and the screenshot/PDF journey. Distinguish automated, visual and physical evidence. Report each phase's status, tests, artifact paths, unresolved items and exact resume point. Never count placeholders or untested paths as verified.

## Repository architecture

```text
MeldHop/
├── crates/
│   ├── protocol/      Wire constants, ALPN versioning, Share variants, validation, filename sanitization
│   └── transfer/      Session policy, pairing, QUIC/mTLS listeners and clients, bounded streaming I/O
├── apps/
│   ├── cli/           CLI adapter (`meldhop` binary) and loopback / physical hotspot harness
│   ├── desktop/       Windows native GUI (`meldhop-desktop`, `egui`/`eframe` + `wgpu`, SQLite, `keyring`, portable `./data` mode)
│   └── android/
│       ├── native/    Rust JNI bridge (`meldhop-android` / `libmeldhop_android.so`)
│       └── app/       Android Kotlin app (`SenderActivity`, `RelayEngine`, `InboxStore`, SAF/Keystore)
├── installer/         Inno Setup script (`meldhop.iss`), `portable.txt`, and `README-portable.txt`
├── site/              Self-contained GitHub Pages website (`index.html`)
├── assets/            Application SVG and Windows multi-resolution `.ico` icons
├── docs/              `architecture.md`, `code-signing.md`, `protocol.md`, `trusted-sharing.md`, `hotspot-test.md`, `roadmap.md`
└── scripts/           `build-android.ps1`, `check-links.ps1`, `run-hotspot-test.ps1`, `test-hotspot.ps1`
```

## Project boundaries

- Keep wire constants, versioning and invitation parsing in `crates/protocol`. Coordinate incompatible changes with the ALPN and [docs/protocol.md](docs/protocol.md).
- Keep session policy, QUIC, TLS and streaming file I/O in `crates/transfer`. The desktop and Android adapters call this code.
- Keep command parsing and local user interaction in `apps/cli`. Desktop UI/persistence belongs in `apps/desktop`, and Android Kotlin UI/JNI code belongs in `apps/android`.
- Implement one testable slice at a time and continue automatically through the requested scope. Introduce dependencies when a feature uses them. Review license choices and native code in the resolved dependency graph before distribution.
- Use the public descriptions of ytm-rs as architectural context. Write original code and assets. Keep GPL implementation code outside the project.

## Transfer & security invariants

Authenticate the receiver before sending the invitation secret. Authorize the sender before creating a temporary payload. Stream with bounded memory, verify the complete frame, publish without replacing files, and send a receipt after publication. Mark transfers as **Delivered** only after receiving the confirmed storage receipt. A remote field must never choose a local filesystem path. Keep invitations, file contents and private keys out of logs.

## Build, lint, and test commands

Run all workspace checks after changes:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
.\scripts\check-links.ps1
```

When building Windows release binaries:

```powershell
cargo build --locked --release -p meldhop
cargo build --locked --release -p meldhop-desktop
```

When modifying Android native code or Kotlin UI:

```powershell
.\scripts\build-android.ps1 -Ndk <path-to-ndk>
gradle -p apps/android :app:assembleDebug
```

Note on Windows GNU cross-toolchains (when MSVC is unavailable locally): run `.\scripts\build-android.ps1` in a clean environment without `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER` overrides so proc-macro / build-script host compilation succeeds cleanly.

## Release process

Releases run through [`.github/workflows/release.yml`](.github/workflows/release.yml):

1. Keep `[workspace.package]` `version` in `Cargo.toml`, `Cargo.lock`, and `versionName` in `apps/android/app/build.gradle` synchronized, and strictly increment `versionCode` in `apps/android/app/build.gradle` before every release tag.
2. Run a manual workflow dispatch with `dry_run=true` first (`preflight`, Windows x64/ARM64 builds, signed Android APK, `package` zips/installers/checksums + x64 installer smoke test) before tagging.
3. Update `CHANGELOG.md`, push an annotated `v*.*.*` tag, and verify the published draft-to-latest release assets, `SHA256SUMS.txt`, APK signature (`apksigner verify`), and build provenance attestations. Never overwrite published historical releases or force-push `main`.

## Coding & documentation conventions

- Exercise rejection and cleanup paths (`oversized_payload`, `invalid_digest`, `incomplete_payload`, `rejected_credentials`, cancellation) when changing protocol or transfer code.
- Do not add fake timers, demo transfers, or simulated connection states to production UI paths; render real transfer progress, receipts, and device reachability.
- Record milestone commands, platform, pass/fail results, and remaining device checks in [docs/roadmap.md](docs/roadmap.md). Use the matching physical acceptance procedure for each gate.
