# Changelog

All notable changes to MeldHop (formerly NexRelay) will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.6.0] - 2027-01-02

Fresh **MeldHop** identity everywhere (`dev.meldhop.app`, `meldhop/*` wire ALPNs, `_meldhop._udp.local.`, `meldhop-pair:`, fresh Windows installer GUID), automatic stale-identity rotation, Connection doctor & redacted diagnostics, guest-link hardening with optional HTTPS, `rusqlite 0.43.0` (SQLite `3.54.1`), Windows screen-reader (`accesskit`) support, portrait-locked QR scanner, and Android/Windows UI polish.

### Added
- **Connection doctor & redacted diagnostics export (`diagnostics.rs`):** Checks network adapters/virtual ranking, Windows Firewall (`Ok`/`PrivateOnly`/`Blocked`), UDP/mDNS multicast (`224.0.0.251:5353`), and bounded manual peer route, and exports redacted `.txt`/`.log` reports masking usernames, RFC1918 host octets, tokens, and peer IDs (refusing symlinks/reparse points).
- **Read-only Windows Firewall check (`system.rs`):** Detects `Inbound Block` and `PrivateOnly` rules on the Pair screen with **Open Firewall** and **Re-check** controls (no admin prompt or subprocesses).
- **Optional HTTPS guest links (`Files → Link security`):** Adds opt-in self-signed HTTPS with SHA-256 certificate fingerprint display (`#fp=<hex>`), approved-browser access log, **Allow another browser**, and **Revoke / Revoke all** (`portal.rs` folder browsing and media remote remain HTTP-only for now).
- **Windows screen-reader support (`accesskit`):** Enabled `eframe`'s `accesskit` feature and added an accessible `"Remote touchpad"` label.
- **Android keyboard image paste (`ImagePaste.kt`):** Supports pasting images from keyboards such as Gboard with preview before sending, plus improved clipboard syncing.
- **Web accessibility & status snapshot:** Added keyboard `"Skip to content"` links to `site/index.html` and `site/web.html`, `ACCESSIBILITY.md`, and `docs/status.md`.

### Changed
- **Full MeldHop identity migration (breaking):** Renamed Android `applicationId`/`namespace`/package/provider/JNI exports from `dev.nexrelay.sender` to `dev.meldhop.app`, Keystore alias to `meldhop.device.storage`, wire ALPNs to `meldhop/file/1`, `meldhop/share/1`, `meldhop/pair/1`, server name to `receiver.meldhop.invalid`, mDNS service to `_meldhop._udp.local.`, pairing QR URI scheme to `meldhop-pair:`, and Windows Inno Setup `AppId` to a fresh GUID (`{680A4940-E459-4923-8AD2-17414AB67CA8}`).
- Removed legacy `NexRelay` fallback/migration code across Android and Windows. Because `dev.meldhop.app` is a new Android application ID and uses `meldhop/*` wire identifiers, **update both Windows and Android to `v0.6.0+` and pair again** (uninstall any older `dev.nexrelay.sender` APK if you no longer need it).
- **Guest-link hardening (Windows & Android):** Shortened default expiry to **15 minutes**, exchanged one-time `/s/<token>` URLs for `HttpOnly; SameSite=Strict` cookies (`Secure` on HTTPS), added `Referrer-Policy: no-referrer`, `Cache-Control: no-store`, and `X-Frame-Options: DENY`, scrubbed URL tokens via `history.replaceState`, added 6-char matching codes, and sharpened plain-HTTP warnings.
- **Optional Android camera:** Changed `android.hardware.camera` to `android:required="false"` so camera-less devices can install MeldHop and pair manually.
- **Upgraded SQLite (`rusqlite 0.43.0` / SQLite `3.54.1`):** Closed `RUSTSEC-2026-0459` and cleared the ignore from `deny.toml`.
- **Android & Windows UI polish:** Fixed Workspace search/filter and device-toggle scroll positions, used original images when available for higher quality, turned chat links into compact cards, fixed the conflict-policy selector, redesigned PC file browsing on both platforms, simplified Windows folder sync setup, reduced image preview sizing, and made the Windows message menu compact.

### Fixed
- **Stale `receiver.nexrelay.invalid` Windows identity rotation (`trusted.rs`, `state.rs`):** On startup, Windows now checks that the stored Credential Manager identity certificate matches `receiver.meldhop.invalid` and automatically rotates stale `v0.5.x` certificates (preserving display name and SQLite history) instead of failing pairing with `error 42: invalid peer certificate`.
- **Windows virtual/WSL adapter ranking (`net.rs`):** Ranks Wi-Fi, hotspot, and physical LAN ahead of `vEthernet (WSL)` / virtual adapters and labels virtual adapters **`Virtual`**.
- **Windows preview `Open` and `Show in folder` (`transfers.rs`, `storage.rs`):** Switched the image preview to `egui::Modal` (displaying errors inline instead of behind the scrim) and replaced `explorer.exe` spawning with native `ShellExecuteW` and `ILCreateFromPathW` + `SHOpenFolderAndSelectItems` (handling spaces, commas, Unicode, and extended paths).
- **Portrait-locked QR scanner (`QrCaptureActivity`):** Scanning a pairing QR code on Android no longer tilts sideways into landscape.
- **Settings Accent swatch circles:** Restored full `48 dp` width/height on all 6 color swatches alongside the full `Custom` button.
- **`Files` segmented tabs:** Tightened tab padding so all 4 tabs (`This device`, `Paired PC`, `Folder sync`, `Downloads`) fit visibly at `1080×2400 @ 450 dpi`.
- **Readable Windows WinHTTP errors (`updater.rs`, `download_manager.rs`):** Mapped WinHTTP codes (`12002` timeout, `12007` DNS, `12029` connect, `12030`, `12152`, `12157`, `12175`, proxy errors) to plain actionable messages instead of `FormatMessageW() returned error 317`, and gave the update checker slightly longer connect/receive timeouts (`15s`/`45s`) for slow hotspots and NAT64 networks.

### Known Issues
- Windows installers and executables remain unsigned; verify `SHA256SUMS.txt` and GitHub build provenance attestations before running.
- Android Core releases omit contacts, call logs, notification listener, and DND integration; build the `full` flavor from source if you need those features.

## [0.5.1] - 2027-01-02

Fixes incoming LocalSend HTTPS on Android 12+ and simplifies first-time Android flows with clearer defaults and collapsible advanced options.

### Fixed
- **Android LocalSend HTTPS handshake (`KeyStoreException: Incompatible digest`):** Added `KeyProperties.DIGEST_NONE` to the LocalSend EC key spec and rotated the Keystore alias (`meldhop.localsend.tls.v2`), removing the old key so upgraded devices recover automatically. Logged request/handshake errors in the LocalSend troubleshoot log instead of silently dropping connections.
- **Browser link network picker:** Ranked hotspot, Wi-Fi, and USB-tethering interfaces ahead of carrier mobile data (`rmnet*`, `ccmni*`, `pdp*`, `tun*`), updated the `Network:` header live when switching interfaces, and matched dialog button/control tints to the MeldHop theme.
- **Android layout polish:** Wrapped Accent swatches so `Custom` no longer clips to `Cus` on `1080×2400 @ 450 dpi`, included `displayCutout()` in window insets for landscape mode, added spacing above `Settings → Updates` status text, and padded the `Files` segmented tabs.

### Changed
- **Simpler Android UX for everyday users:** Used plain, task-focused labels on unpaired `Workspace`, `Files`, and `Devices` screens (`Pair Windows PC`, `Browser link (no app)`, `Send files`, `Find nearby`), collapsed extra `Share via browser link` and `Nearby & LocalSend` controls behind `More options` (automatically expanded when searching Settings or when only cellular data is active), and clarified that browser-link uploads appear in `Workspace` and `Downloads/MeldHop`.

### Known Issues
- Windows installers and executables remain unsigned; verify `SHA256SUMS.txt` and GitHub build provenance attestations before running.
- Android Core releases omit contacts, call logs, notification listener, and DND integration; build the `full` flavor from source if you need those features.

## [0.5.0] - 2027-01-02

No-install MeldHop Web sharing, Windows PC Web drop with read-only folders and media remote, LocalSend v2 HTTPS/PIN/multi-recipient support, mobile layout refresh, rewritten README, and coordinated cross-platform update checks.

### Added
- Open a private Windows Web drop link on a phone without installing an app. Browse a read-only folder, sync temporary copies to the tab and request a separate media remote for playback and volume.
- Match the browser request code on Windows, revoke an individual browser and stop the remote from the active session banner.
- Share files, notes and links directly between browsers. Review attachments, save files to disk, search session history and keep selected messages in this browser. Compatible browsers can reopen the workspace offline.
- Share a view-only screen from supported browsers and use a compact workspace on larger screens.
- Receive LocalSend transfers over HTTPS on new profiles. Choose multiple recipients, supply a recipient PIN and use LocalSend v2 reverse downloads for temporary file links.
- Check for web updates and find both native downloads from either app.

### Changed
- Stream browser transfers to storage without a fixed per-file or per-session limit. Browser quotas and free disk space still apply.
- Bring the Windows navigation, icons and workspace tabs to the web and Android. Phones use bottom navigation, a compact composer and touch-sized controls.
- Windows and Android serve the same Wi-Fi portal. Windows asks you to choose who gets a message and includes the message when creating a Wi-Fi link.
- Both apps check an HTTPS peer’s advertised certificate fingerprint and reject update links from mismatched release tags.

### Fixed
- Search Android settings by control labels and common terms. Prevent duplicate sends while a note is pending and keep new drafts when a receipt arrives.
- Search for LocalSend, Receive PIN and Web drop in Windows Settings. Incomplete Android uploads are discarded.

### Known Issues
- Windows installers and executables remain unsigned; verify `SHA256SUMS.txt` and GitHub build provenance attestations before running.
- Android Core releases omit contacts, call logs, notification listener, and DND integration; build the `full` flavor from source if you need those features.
- Physical phone verification remains pending for PC Web drop (live playback and suspend/resume), the updated Android phone layout, LocalSend multi-recipient/Android TLS/file-to-MeldHop, and signed upgrades.
- Temporary Wi-Fi Web drop links use unencrypted HTTP — use trusted Wi-Fi only. Browser background sync after tab close, paired history, and full mouse/keyboard remote control still require native apps.

## [0.4.0] - 2027-01-02

Major workspace, LAN discovery, two-way browser sharing, and accessibility update across Windows and Android.

### Added
- **LocalSend v2 LAN discovery & transfer engine (Desktop + Android):** UDP multicast discovery (`224.0.0.167:53317`), bounded `/24` HTTP scan fallback on Windows, HTTP v2 `/api/localsend/v2/{info,register,prepare-upload,upload,cancel}` endpoints for files and `text/plain` notes, `Single` / `Multiple (1:N)` / `Via link` send modes, favorites (`Star`/`Unstar`), custom device alias, interface allow/block lists, and collapsible troubleshoot & discovery logs.
- **Receive controls & safety:** Quick Save modes (`Ask first` / `Favorites only` / `Auto-accept all`), optional Receive PIN, custom Windows save folder, Android `MediaStore` Gallery saving (`Pictures/MeldHop`, `Movies/MeldHop`), auto-finish, save-to-history, and optional SHA-256 checksum create/verify toggles.
- **Two-way Wi-Fi Web drop portal (no APK required):** opt-in LAN HTTP portal supports 0+ shared files, individual and `.zip` downloads, streamed drag-and-drop browser uploads (`POST /upload?name=...`), text/link note submission (`POST /note`), token URL, optional PIN with lockout, Manual Approve / Allow Everyone toggle, expiry timer, one-time download, and QR code on both Desktop and Android.
- **Android APK sharing:** installed-app picker (Play-Store-friendly `<queries>` intent for `MAIN`/`LAUNCHER`, no `QUERY_ALL_PACKAGES`) to share APKs over Wi-Fi Web links or LocalSend v2.
- **Easy Access & Accessibility hub (Option B):** quick actions, text size presets, high contrast borders, reduce motion, spacious controls, always-show menus, and status labels/shapes on Windows and Android.
- **Desktop themes, navigation & floating mini window:** live theme customization, `Ctrl+K` quick finder, always-on-top and saved main-window placement, and morphed pill-to-card floating mini window with drag-and-drop staging.

### Changed
- **Workspace Option E layout:** slim matte-dark `40 pt` header, edge-to-edge sidebar, compact workspace toolbar, and centered floating matte composer capsule with `↓ Latest` dock button.
- **Files explorer redesign:** split view, paired-device folder requests, and direct `Web drop (no app)` entry points alongside `Share Wi-Fi link…`.

### Fixed
- Kept `dev.nexrelay.sender` Android identity, legacy wire identifiers, and pairing/history migrations intact across upgrades.

## [0.3.2] - 2026-12-30

Cleaner sideloading on Android with a dedicated Core APK, reliability and integrity fixes across desktop and Android, updated TLS dependencies, and refreshed project documentation.

### Added
- **Android `core` and `full` build flavors:** the default GitHub APK (`core`) omits call-log, contacts, phone-state, DND, and `NotificationListenerService` permissions and APIs to avoid Google Play Protect fraud-protection sideload blocks while keeping `dev.nexrelay.sender` upgrade continuity. Power users can build the optional `full` flavor for full phone integration.
- **CodeQL security scanning:** added free SHA-pinned GitHub Actions scanning across Rust, Python, JavaScript/TypeScript, and workflow files.
- **Repository polish:** replaced the legacy social preview banner, refreshed the README and website metadata (`46272` preview port), and added `CODEOWNERS`, documentation issue form, and expanded PR checklist.

### Fixed
- **Data integrity & receipts:** switched `store_file_append` to checked offset math and no-clobber publication, normalized `DownloadPartial` scheme and SHA-256 checks to case-insensitive, escaped Windows shared-root SQL `LIKE` prefixes/wildcards (preventing sibling/wildcard token deletion), updated SQLite to `delivered` before deleting reconciliation tickets, added `DownloadPartial` receipt completion, hashed `.part` filenames, aligned `conflict_policy` `'Keep newer'` defaults, and stopped reporting unknown receipt states as `Delivered`.
- **Desktop reliability:** preserved new in-flight drafts on delivery receipts and failed invalid offline-queued notes instead of looping forever.
- **Android & JNI stability:** made JNI mutex locks poison-tolerant, added null checks and exception clearing for `backfillJson`/`setDndJson`, cleaned up failed `DownloadPartial` staging files and failed SAF uploads, released `multicastLock` on listener startup errors, reset `listenerHandle` on fatal listener stops, preserved `totalBytes` on resume errors, guarded `onPeerSeen` updates to the active peer, required confirmation before sending clipboard images, made inline URLs clickable in notes, and guarded paste reads with `itemCount > 0` and `IS_SENSITIVE`.
- **Installer & docs:** aligned `installer/meldhop.iss` publisher metadata and removed `PrivilegesRequiredOverridesAllowed=dialog` so per-user installs stay consistently non-elevated. Updated `SECURITY.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `docs/automation-audit.md`, and `.github/labeler.yml`.

### Changed
- Updated `rustls` and `tokio` (`#27`), migrating TLS config and client-verifier builders to `builder_with_provider()` while retaining `ring` for predictable offline and Android NDK builds.

### Known Issues
- Windows installers and executables remain unsigned; verify `SHA256SUMS.txt` and GitHub build provenance attestations before running.
- Android Core releases omit contacts, call logs, notification listener, and DND integration; build the `full` flavor from source if you need those features.

## [0.3.1] - 2026-12-18

Release automation, Windows packaging, and website download link improvements.

### Changed
- Overhauled CI, release preflight, preview isolation, and download link resolution on the website.
- Windows installer packaging now includes ARM64 MSVC header discovery and trims Inno Setup padded version strings.

## [0.3.0] - 2026-12-18

Customize your workspace on Windows and Android, with fixes for folder access, remote sessions and download links.

### Changed
- Windows and Android now share four destinations and local appearance settings. Open Devices for Remote control.
- Choose System, Light or Dark, six preset accents or a custom color, and save up to five themes. Both apps bundle Geist, Space Grotesk and Space Mono.
- MeldHop now appears in the Meld catalogue. The website includes an interactive preview.

### Fixed
- Revoking folder access clears stale listings. Ending a remote session discards late preview frames.
- Improved reachability checks, download link validation, denied-file error messages and recovery during legacy migration.
- Windows retries local UDP address conflicts and includes desktop file version metadata.

### Known Issues
- Windows builds are unsigned. SmartScreen may warn on launch.
- Android limits background clipboard access. Remote functions depend on platform permissions.

## [0.3.0-beta] - 2026-12-16

### Changed
- **Rebranded to MeldHop ("Your devices. One workspace."):** Updated application display names, Rust packages (`meldhop`, `meldhop-desktop`, `meldhop-protocol`, `meldhop-transfer`, `meldhop-android`), binaries, installers, GitHub links, documentation, and connected-`M` brand icons while preserving upgrade compatibility (`dev.nexrelay.sender` Android ID, keystore alias, wire ALPNs/mDNS identifiers, Inno Setup `AppId`, and idempotent data/credential migrations).
- **UI/UX Redesign & Modularization:** Added Light, Dark, and Follow System theme modes, 4 primary destinations (`Workspace`, `Files`, `Remote`, `Devices`) + Settings, modern desktop & Android components, File Explorer grid/list views, and modularized desktop (`apps/desktop/src/app/`) and Android UI sources.

### Added
- **Unified Remote & Feature Completion:** Dedicated Remote views on desktop and Android (`Wireless touchpad`, `Media & volume`, `Presentation`, `Keyboard & apps`, `Screen preview`, and confirmed PC power controls), Windows `Share::FileDigest` support, runtime `powrprof.dll` loading, and clean Android JNI permission-rejection handling.

## [0.2.0] - 2026-12-12

### Added
- **Persistent Trusted Sharing (`M3`):** One-time QR pairing (`nexrelay/pair/1`) followed by mutual-TLS reconnection (`nexrelay/share/1`) using Windows Credential Manager and Android Keystore AES-GCM storage.
- **Unified Device Workspace:** Searchable two-way timeline across Windows and Android showing direction (`Received` / `Sent`), attachment composer, inline link/note sending, and verified `Delivered` receipts.
- **Clipboard & Phone Folder Browsing:** Manual **Send clipboard** review flow plus Storage Access Framework folder grants on Android for browsing and pulling files from Windows.
- **Download Handoff & Folder Sync Config:** `DownloadHandoff` URL transfer and local sync pair configuration persistence (`M4` automatic background tree sync pending).
- **Windows Installers & Portable Mode:** Per-user Inno Setup installers (`nexrelay-windows-x64-<tag>-setup.exe`, `-arm64-<tag>-setup.exe`), `portable.txt` marker routing data to `./data` in portable `.zip` archives, and `assets/nexrelay.ico`.
- **Signed Android Releases & Provenance:** Release APKs signed with `zipalign` + `apksigner`, `docs/code-signing.md`, `SHA256SUMS.txt` verification, and GitHub SLSA build provenance attestations.
- **Documentation & Automation:** GitHub Pages landing site (`site/index.html` + `pages.yml`), PR path labeler (`pr-labels.yml`), categorized release notes (`.github/release.yml`), and Markdown link checker (`scripts/check-links.ps1`).

### Changed
- Aligned Android `versionName` formatting (`0.1.0`) and release asset naming (`v`-prefixed tags) across documentation and workflows.
- Tightened `.github/dependabot.yml` with grouped updates and compatibility ignore constraints for Gradle `8.7` and breaking `0.x` Rust crates.

## [0.1.0] - 2026-12-09

### Added (M1 - Secure Hotspot Transfer)

#### Core Features
- **CLI Tools:** Command-line sender and receiver for Windows and Android
- **QR Code Pairing:** Generate invitation QR codes for easy pairing
- **Authenticated Transfer:** 32-byte secret proves invitation possession
- **Encrypted Transport:** TLS 1.3 encryption via QUIC protocol
- **Integrity Verification:** Automatic SHA-256 hash checking
- **Safe File Handling:** No-clobber semantics (never overwrites existing files)
- **Transfer Receipts:** Cryptographic confirmation of successful storage
- **Offline Operation:** Works on phone hotspot without internet

#### Platform Support
- **Windows:** x64 executable (MSVC and GNU toolchains)
- **Android:** ARM64 native library (API 24+)
- **Cross-platform:** Shared Rust core for protocol and transfer logic

#### Protocol (v1)
- JSON invitation format with size limits (8192 bytes max)
- QUIC bidirectional streams over UDP
- Ephemeral ECDSA certificates
- Maximum payload: 1 GiB per transfer
- 5-minute session timeout
- 10-second authentication deadline

#### Testing & Quality
- 10 unit tests covering protocol and transfer edge cases
- Automated hotspot test script (`scripts/run-hotspot-test.ps1`)
- Physical device testing on OnePlus Nord AC2001 (Android 12)
- Cargo fmt, clippy, and test checks enforced
- Reproducible builds with Cargo.lock

#### Documentation
- Architecture decisions document
- Wire protocol specification
- Hotspot test procedure
- Implementation roadmap with milestone tracking
- Contributor guidelines (AGENTS.md)

### Security
- Constant-time secret comparison
- Bounded memory streaming (no loading entire files)
- Authentication before sending
- Authorization before receiving
- SHA-256 verification before final publication
- Secrets excluded from logs

### Physical Testing Results (M1 Acceptance)
- ✅ Android → Windows: 1,114,112 bytes transferred successfully
- ✅ Windows → Android: 131,073 bytes transferred successfully
- ✅ SHA-256 hashes verified and matched on both sides
- ✅ Credential rejection test passed (security validated)
- ✅ Offline operation confirmed (no internet access)
- **Device:** OnePlus Nord AC2001 (Android API 31)
- **Platform:** Windows 11 Home Single Language
- **Network:** Shared Wi-Fi (hotspot mode, mobile data disabled)

## [0.0.0] - 2026-12-01

### Foundation
- Initial repository setup
- Rust workspace structure (protocol, transfer, CLI crates)
- Build infrastructure for Windows and Android
- Cross-compilation scripts for ARM64 Android

---

## Version History

- **0.6.0** (2027-01-02): Full MeldHop identity (`dev.meldhop.app`, `meldhop/*` ALPNs, fresh installer GUID), portrait-locked QR scanner, Accent swatch & Files tab fixes
- **0.5.1** (2027-01-02): Android LocalSend HTTPS `DIGEST_NONE` fix, Wi-Fi link interface ranking & theming, accent/inset layout fixes, and simpler progressive-disclosure Android UX
- **0.5.0** (2027-01-02): MeldHop Web no-install workspace, PC Web drop (folder browse, tab sync, media remote), LocalSend v2 HTTPS/PIN/multi-recipient/reverse-downloads, Android phone layout refresh, comparison README, and synchronized updates
- **0.4.0** (2027-01-02): LocalSend v2 discovery and transfer engine, two-way Wi-Fi Web drop portal, Android APK sharing, Easy Access/Accessibility hub, Option E workspace, and Files explorer redesign
- **0.3.2** (2026-12-30): Android `core`/`full` flavors for cleaner sideloading, data-integrity and JNI/desktop fixes, `rustls`/`tokio` updates, CodeQL, and OSS polish
- **0.3.1** (2026-12-18): CI, release preflight, preview isolation, ARM64 MSVC packaging, and website download link resolution
- **0.3.0** (2026-12-18): Unified four-destination UI, local appearance customization (System/Light/Dark + custom accents), folder revocation and remote session fixes
- **0.3.0-beta** (2026-12-16): MeldHop rebrand, redesigned desktop & Android UI, modularization, and unified Remote controls
- **0.2.0** (2026-12-12): Trusted sharing workspace, portable mode, Windows installers, signed Android APK, and release automation
- **0.1.0** (2026-12-09): M1 Complete - Secure hotspot transfer with CLI tools
- **0.0.0** (2026-12-01): Foundation - Rust workspace and build infrastructure

## Upgrade Guide

Production builds since `v0.2.0` preserve the Android package ID (`dev.nexrelay.sender`), release signing certificate, Inno Setup upgrade `AppId`, and wire compatibility ALPNs. Local data, Credential Manager entries, startup settings, and SQLite databases migrate idempotently from `NexRelay` to `MeldHop`. Always check release notes and `SHA256SUMS.txt` before switching release channels.

---

For detailed milestone progress, see [docs/roadmap.md](docs/roadmap.md).
