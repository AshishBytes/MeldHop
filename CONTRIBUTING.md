# Contributing to MeldHop

Thank you for contributing to MeldHop. MeldHop moves files, screenshots, links, notes, and opt-in clipboard items directly between nearby devices over local Wi-Fi or hotspot without accounts, DNS, internet access, or cloud relays.

Please review our [Code of Conduct](CODE_OF_CONDUCT.md) and [Security Policy](SECURITY.md) before participating.

---

## Development Setup

### First contribution

Choose an [open starter issue](https://github.com/AshishBytes/MeldHop/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22) or a small improvement you can explain and test. Check for an existing PR. For a private security report, follow [SECURITY.md](SECURITY.md).

1. Install Git. Fork [MeldHop](https://github.com/AshishBytes/MeldHop/fork) on GitHub.
2. Replace `YOUR-LOGIN` below with your GitHub username. Run the remaining commands from the repository root.

```sh
git clone https://github.com/YOUR-LOGIN/MeldHop.git
cd MeldHop
git remote add upstream https://github.com/AshishBytes/MeldHop.git
git fetch upstream main
git switch -c fix/first-change upstream/main
git status --short
```

A fresh checkout should print no changed paths. GitHub's ZIP download lacks branch history. Use a clone for a pull request.

| What you want to change | Tools to start with | First useful check |
| --- | --- | --- |
| Documentation | PowerShell 7 | `pwsh -NoProfile -File scripts/check-links.ps1` |
| Website downloads | Node.js 22+ | `node --test scripts/automation/downloads.test.cjs` |
| Protocol | Stable Rust, native linker | `cargo test --locked -p meldhop-protocol` |
| Transport or CLI | Stable Rust, C compiler, local UDP sockets | `cargo test --locked -p meldhop-transfer -p meldhop` |
| Windows desktop | Windows, Rust MSVC, Visual Studio C++ tools and Windows SDK | `cargo test --locked -p meldhop-desktop` |
| Android | Rust, JDK 17, Gradle 8.7, SDK 35 and NDK r27 | Follow the Android instructions below |

On Linux or macOS you can contribute to the CLI and shared Rust crates. Windows gates desktop code with `cfg(windows)`. A zero-test desktop result on Linux gives no Windows UI coverage. You can run the shared tests without accounts, signing keys, paired devices or a running desktop app. The first dependency download needs internet access.

### Prerequisites

Install [Rust with rustup](https://rustup.rs/). For Linux, install a native C toolchain such as Debian's `build-essential`. On Windows, use a Visual Studio 2022 Developer PowerShell with Desktop development with C++ and the Windows SDK. Windows ARM64 cross-compilation additionally uses the ARM64 MSVC tools and Clang/LLVM.

```sh
rustup toolchain install stable --profile minimal --component rustfmt,clippy
rustc --version
cargo --version
cargo test --locked -p meldhop-protocol
```

Use a current stable compiler for Edition 2024. If your directory has another default, use `cargo +stable` in place of `cargo`. Keep the checked-in lockfile unless your change intentionally updates dependencies.

### Workspace Layout

```text
MeldHop/
├── crates/
│   ├── protocol/      Wire constants, versioning, and invitation parsing
│   └── transfer/      Session policy, QUIC/mTLS transport, and streaming file I/O
├── apps/
│   ├── cli/           Command-line sender/receiver (meldhop)
│   ├── desktop/       Windows GUI adapter (meldhop-desktop, egui/eframe + wgpu)
│   └── android/
│       ├── native/    Rust JNI bindings (meldhop-android)
│       └── app/       Android Kotlin app, Share intents, SAF grants, QR scanner
├── docs/              Architecture, code signing, wire protocol, hotspot test procedure, roadmap
├── installer/         Windows Inno Setup installer script (`meldhop.iss`) and portable markers
├── site/              GitHub Pages website (`index.html`) and browser workspace (`web.html`)
└── scripts/           Android NDK cross-compile, link checker, and hotspot test automation
```

See [AGENTS.md](AGENTS.md) for strict crate boundary rules.

---

## Required Local Checks

Run the checks for the code you changed. State the commands, platform, results and any skipped checks in your PR. Check the [CI matrix](.github/workflows/ci.yml) for the remaining platforms.

### Shared Rust and CLI

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run --locked -p meldhop -- --help
```

On Windows, also run `cargo build --locked --release -p meldhop -p meldhop-desktop`. To include Windows version resources, put LLVM's `llvm-rc` on PATH and run from a Developer PowerShell with the SDK headers available.

### Android

Install JDK 17 and **Gradle 8.7** on PATH. This repository uses the system Gradle command. Set `JAVA_HOME` to that JDK and `ANDROID_HOME` to your SDK directory before building. Install Android SDK Command-line Tools and put its `bin` directory on PATH. Use an SDK and NDK on the build host, with no Windows cross-linker overrides in the Android shell.

```powershell
java -version
gradle --version
sdkmanager "platform-tools" "platforms;android-35" "build-tools;35.0.0" "ndk;27.0.12077973"
rustup target add aarch64-linux-android
$env:ANDROID_NDK_HOME = Join-Path $env:ANDROID_HOME 'ndk/27.0.12077973'
.\scripts\build-android.ps1 -Ndk $env:ANDROID_NDK_HOME
gradle -p apps/android :app:assembleCoreDebug :app:testCoreDebugUnitTest :app:lintCoreDebug
```

On Linux x86_64, use the same SDK packages and Rust target. Run `bash scripts/automation/android.sh debug` in place of the PowerShell cross-build, then run the Gradle test and lint tasks. The native step supplies `target/aarch64-linux-android/release/libmeldhop_android.so`. If staging reports a missing input, rebuild that library from the repository root with the default Cargo target directory.

| Variant | Gradle task | Output under `apps/android/app/build/outputs/apk/` |
| --- | --- | --- |
| Core · public feature set | `:app:assembleCoreDebug` | `core/debug/app-core-debug.apk` |
| Full · extra opt-in phone services | `:app:assembleFullDebug` | `full/debug/app-full-debug.apk` |

Keep development APKs on a test profile or spare device. A debug signing key cannot upgrade an official install. Uninstalling an official build can remove pairing and history.

#### Run the UI tests

On Windows, `cargo test --locked -p meldhop-desktop navigate_all_views_with_offline_peer_and_keep_draft` runs the desktop navigation test with `egui_kittest`. Check that Cargo reports one executed test.

For Android UI changes, CI uses an x86_64 Android 15 emulator. To repeat it on Linux x86_64, install the SDK packages above, put `platform-tools` and the SDK command-line tools on PATH, and check that your account can use `/dev/kvm`. Start with no other devices or emulators attached. From the repository root, run the following commands.

```sh
rustup target add x86_64-linux-android
bash scripts/automation/android.sh emulator
python3 scripts/automation/test_reports.py device
```

The script boots a temporary virtual device and runs the navigation and JNI tests in an isolated debug app. Use a fresh virtual device for manual instrumentation runs. The normal APK build remains ARM64.

### Transfer checks

Use the [two-terminal example](README.md#building-from-source) for a local transfer. Compare both hashes and confirm receipt. A socket permission error indicates a blocked local test environment. Retry on a host that permits loopback UDP. For transport or pairing changes, follow the [physical hotspot](docs/hotspot-test.md) and [trusted sharing](docs/trusted-sharing.md) procedures with disposable files and consented devices. Never attach invitation files or real personal data.

#### Browser sharing

The optional [browser transfer check](scripts/automation/browser_share_test.py) uses isolated Playwright profiles and synthetic files. Install Playwright for Python and its Chromium, Firefox and WebKit engines in your development environment. From the repository root, run the following commands in PowerShell.

```powershell
$env:MELDHOP_BIG_TEST = "1"
python -B scripts/automation/browser_share_test.py
python -B scripts/automation/web_engines_test.py
```

The large test verifies a 132 MiB file plus a short tail by SHA-256 on localhost and from a downloaded copy. It also checks cancellation, a subsequent empty file and temporary storage cleanup. Omit the environment variable for the short run. The [engine checks](scripts/automation/web_engines_test.py) exercise desktop, tablet and phone widths. Record any unsupported WebRTC engines separately from passing transfers. Browser profiles and the screen pattern contain test data only.

The Windows Web drop test uses the real HTTP server, a temporary local folder and a phone-sized browser. The harness supplies PC approvals and replaces system media input. Run it from a Windows development shell with Python Playwright available.

```powershell
$env:MELDHOP_BIG_TEST = "1"  # Optional 68 MiB folder transfer
cargo test --locked -p meldhop-desktop live_phone_portal -- --ignored --nocapture
$env:MELDHOP_PORTAL_BROWSER = "firefox"
cargo test --locked -p meldhop-desktop live_phone_portal -- --ignored --nocapture
Remove-Item Env:MELDHOP_BIG_TEST, Env:MELDHOP_PORTAL_BROWSER -ErrorAction SilentlyContinue
```

For a physical check, select a disposable folder, approve a phone by the matching code and verify a changed file after returning from a suspended tab. Check that revocation ends access from the browser. Test real playback with the host's permission. Never commit an active share QR or link.

### Send your change for review

```sh
git diff --check
git status --short
git add -- path/to/changed-file
git diff --cached
git commit -m "docs: clarify first build"
git push -u origin HEAD
```

Replace the path and commit message with your own. Open a PR from your fork to `AshishBytes/MeldHop:main` and complete the template. Include screenshots for UI work, with private information removed.

---

## Coding & Security Guidelines

- **Preserve offline-first operation:** Never introduce cloud relays, DNS lookups, account systems, or telemetry.
- **Keep crate boundaries clean:** Put wire constants in `crates/protocol`, transport/file I/O in `crates/transfer`, CLI interaction in `apps/cli`, Windows UI/storage in `apps/desktop`, and Android Kotlin/JNI in `apps/android`.
- **Enforce transfer safety invariants:**
  - Authenticate peers before sharing credentials or sensitive payloads.
  - Stream payloads with bounded memory (`store_file_with` / `send_body_with`).
  - Verify complete frames and SHA-256 digests before publishing payloads.
  - Publish with no-clobber destination semantics; remote fields must never pick local paths.
  - Never log invitation secrets, private keys, certificates, or user file contents.
- **Avoid GPL implementation code:** External references such as `ytm-rs` are architectural context only; write original code and assets.
- **Record protocol changes:** Coordinate incompatible wire changes cleanly across `crates/protocol`, `ALPN`, and [docs/protocol.md](docs/protocol.md).

---

## Pull Request Guidelines

1. Branch from `main` using a descriptive branch name (e.g., `fix/clipboard-timeout` or `feat/retry-failed-transfers`).
2. Keep pull requests focused on a single coherent change.
3. Update relevant documentation (`README.md`, `docs/`, or `CHANGELOG.md`) when user-facing behavior or workflows change. Keep `CHANGELOG.md` bullets written for users in plain English, put internal IDs, API names, or wire details under a separate `Technical details` note, and — when writing bullets manually for individual PRs — append the PR number (e.g. `(#59)`) so GitHub auto-links it in release notes (for a single-PR release like `v0.6.0`, link it once in the summary line).
4. Ensure all CI checks in `.github/workflows/ci.yml` pass and complete the pull request checklist (see `.github/PULL_REQUEST_TEMPLATE.md`).
5. For user-facing PR titles and squash commit subjects, prefer `Area: what changed for the user` (for example, `Windows: keep draft text when switching devices`). `scripts/automation/release_pr.py` falls back to first-parent commit subjects when `## [Unreleased]` in `CHANGELOG.md` is empty, so user-facing titles improve generated release notes. For smaller internal commits, imperative Conventional Commits (e.g., `fix(transfer): reject oversized frames before staging`) remain welcome.

---

## Automation and required checks

Open pull requests against `main`. Wait for **CI result** and **CodeQL**. The platform jobs retain their existing display names. The aggregate expects the exact result for each job and fails on a missing plan, failure, cancellation or unexpected skip. See the [trigger and permission matrix](docs/automation-audit.md) for routing, rollout and operational checks.

For changes to automation, use Python 3.11+, Node.js 22+, PowerShell 7 and actionlint. Run from the repository root.

```powershell
python -B -m unittest discover -s scripts/automation
python -B scripts/automation/checks.py
node --test scripts/automation/downloads.test.cjs
.\scripts\check-links.ps1
actionlint
```

The tests simulate publication with mocks. Keep production keys out of local and CI fixtures. Run `bash -n scripts/automation/android.sh` in a Bash environment. Installer execution is confined to the GitHub-hosted Windows smoke job.

### Dependency maintenance

Dependabot separates routine Cargo patches, Android libraries and pinned Actions. Check Rust 0.x minor releases individually, especially eframe/egui and wgpu together, JNI bindings, rcgen and the TLS stack. Inspect the full Cargo.lock diff and test both platforms. Review stable Rust minor releases separately as well. Keep Gradle 8.7, AGP 8.6.1, Kotlin 1.9.25 and JDK 17 compatible as a set. A migration requires a separate PR and both debug and release build evidence. Security fixes receive individual review even when they need an API migration.

For Actions, compare the old and proposed SHA with the upstream maintainer's release, review code and runner requirements, and keep the full hash plus its version comment. Check breaking releases separately. Re-run the affected workflow safely on a trusted ref after review. Never use production publication to test a dependency change. No automatic merging.

### Labels and maintenance

`.github/labeler.yml` uses JSON syntax within YAML. Patterns match whole paths with case-insensitive Python fnmatch, including slash characters. Review the rules and tests together. The label job reads base-branch policy only. Changed paths, including the former paths of renames, come from the PR API. Area labels are additive. Size labels count additions plus deletions in textual patches.

| Size | Lines |
| --- | --- |
| XS | 0–9 |
| S | 10–49 |
| M | 50–199 |
| L | 200–499 |
| XL | 500 or more |

Lockfiles, generated outputs, binary assets and missing patches are excluded. Size is an estimate when GitHub omits a large diff. Incomplete file lists or superseded heads skip changes with a warning. On forks or Dependabot PRs with restricted tokens, triage manually. The job never creates repository labels. Weekly inactivity checks use 60 idle days plus 14 days of notice. Bugs, protected labels and milestones are exempt.

## Release process

Stable releases start with a [generated release PR](.github/workflows/release-pr.yml). Only the repository owner’s merge of that App-authored PR authorizes its protected tag. The existing [Release workflow](.github/workflows/release.yml) still handles signing, packaging, attestation and publication. Manual runs are previews.

### One-time owner setup

1. Install a dedicated GitHub App on this repository only. Grant **Contents** and **Pull requests** read/write access. Keep the default read-only metadata permission. The App needs no workflow editing permission or signing key.
2. Create the Actions environment `release-automation`. Restrict deployments to the `main` branch and put the App private key in its environment secret `RELEASE_APP_PRIVATE_KEY`. Add the repository variable `RELEASE_APP_CLIENT_ID` last to enable automation. Never put a key in Git or a PR.
3. Verify the [release tag rules](https://github.com/AshishBytes/MeldHop/rules/29885229) protect `refs/tags/v*` from updates and deletions. Allow the App to create a new tag while preserving the existing protections. If you replace this ruleset, review its ID and checks in `release_pr.py`.
4. Confirm the highest Android code distributed outside GitHub. Set the optional repository variable `DISTRIBUTED_ANDROID_CODE` to that integer if applicable. The generator uses one more than the maximum of this floor, the current checkout and published APK tags.

### Review and release

1. Add user-facing notes under `## [Unreleased]` in [CHANGELOG.md](CHANGELOG.md) on main. Use Added, Changed, Fixed, Security, Deprecated, Removed or Known Issues. When empty, the generator uses first-parent commit subjects for review.
2. Run **Maintain release PR** on main once after setup. Subsequent main pushes refresh `automation/release`. The first stable target is 1.0.0. Later targets increment the patch version. Change notes through normal main PRs. A non-bot tip blocks an automated rewrite.
3. Check the proposed Cargo manifest and lockfile, both Windows version fields and strings, Android version name and code, the web version in [site/web.html](site/web.html), and the changelog. Review the required CI and CodeQL results, actual device checks and [signer continuity](docs/code-signing.md). From a full clone on the proposed branch, run the read-only validator.

```powershell
$tag = Read-Host 'Intended release tag including v'
python -B scripts/automation/release.py $tag --dry-run
if ($LASTEXITCODE) { throw 'Release validation failed' }
```

4. Run **Release → Run workflow** on the proposed branch with channel **release**. Review its notes, hashes, temporary APK, both Windows packages and smoke results. Wait for an up-to-date tree before merging.
5. The owner merges the generated release PR only when ready to publish. The tag job checks the bot, branch, paths, exact tree, current main commit, code and tag protection. It creates one new tag using an App installation token. Monitor **Release** through post-verification, six downloads and the stable pointer.
6. If the job stops, inspect the exact merged SHA, existing tags and drafts and follow [release recovery](docs/code-signing.md). Never move a tag or overwrite an asset. A repeated tag job leaves a matching tag unchanged. Dispatching **Maintain release PR** only prepares proposals.

### Manual nightly previews

Choose **Release → Run workflow → main → nightly**. There is no scheduled or public nightly channel. The job compares application inputs against the last successful main nightly or the latest stable commit and skips repeated SHAs and unrelated changes. It relies on retained workflow history. Check that history before attempting recovery after a run expires. The archive label uses the next stable patch and UTC date, with the source SHA in the artifact name and notes. Binaries retain the checked-in version and Android code. The archive label exception applies only in preview validation.

Every preview uses a temporary Android key. It shares the production package ID, so it conflicts with production installs and other differently signed previews. Use an isolated emulator or a spare test device. An in-place upgrade needs the same signer and increasing code. Android generally blocks downgrades. Uninstalling can remove local data and pairing identities. Preserve the production installation. A public nightly would require a separate decision on package identity, key custody, storage separation, version codes and a migration plan.

## Reporting Issues & Asking Questions

- **Bugs & Feature Requests:** Open an issue using the structured forms under GitHub Issues. Redact any IPv4 addresses or private identifiers if desired, and never attach invitation QR strings or secret keys.
- **General Questions & Design Ideas:** Join or start a thread in [GitHub Discussions](https://github.com/AshishBytes/MeldHop/discussions) (also linked from our issue chooser and [website](https://ashishbytes.github.io/MeldHop/)).
- **Security Vulnerabilities:** Do not file public issues; follow [SECURITY.md](SECURITY.md) or submit a private security advisory.

## License

By contributing to MeldHop, you agree that your contributions are licensed under the [MIT License](LICENSE).
