# Contributing to MeldHop

Thank you for contributing to MeldHop. MeldHop moves files, screenshots, links, notes, and opt-in clipboard items directly between nearby devices over local Wi-Fi or hotspot without accounts, DNS, internet access, or cloud relays.

Please review our [Code of Conduct](CODE_OF_CONDUCT.md) and [Security Policy](SECURITY.md) before participating.

---

## Development Setup

### Prerequisites

- **Rust toolchain (stable, Edition 2024):** Install via [rustup](https://rustup.rs/) with `rustfmt` and `clippy`:
  ```powershell
  rustup component add rustfmt clippy
  ```
- **Windows builds (MSVC recommended):** Visual Studio 2022 Build Tools with the Desktop Development with C++ workload and Windows SDK. For Windows ARM64 cross-compilation (`aarch64-pc-windows-msvc`), also include MSVC ARM64 build tools and Clang/LLVM (`clang` is required by `ring`).
- **Android builds:**
  - Android Rust target: `rustup target add aarch64-linux-android`
  - Android NDK 27+ (or 30.0.16248370)
  - JDK 17
  - Gradle 8.7+
  - Android SDK Platform 35 and Build Tools 35.0.0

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
├── site/              GitHub Pages landing website (`index.html`)
└── scripts/           Android NDK cross-compile, link checker, and hotspot test automation
```

See [AGENTS.md](AGENTS.md) for strict crate boundary rules.

---

## Required Local Checks

Every pull request targeting `main` must pass all formatting, lint, test, and build checks locally before review:

### 1. Rust Formatting, Linting, and Tests

```powershell
# Format check
cargo fmt --all -- --check

# Clippy lints (warnings are denied)
cargo clippy --workspace --all-targets --locked -- -D warnings

# Workspace unit and integration tests
cargo test --workspace --locked

# Markdown relative links and images check
.\scripts\check-links.ps1

# Windows release binaries
cargo build --locked --release -p meldhop
cargo build --locked --release -p meldhop-desktop
```

### 2. Android NDK & APK Build (when touching protocol, transfer, JNI, or Android UI)

```powershell
# Cross-compile Rust JNI library for arm64-v8a (API 24+)
.\scripts\build-android.ps1 -Ndk C:\Android\Sdk\ndk\27.0.12077973

# Assemble Android APK
$env:ANDROID_HOME = "C:\Android\Sdk"
$env:ANDROID_NDK_HOME = "C:\Android\Sdk\ndk\27.0.12077973"
$env:JAVA_HOME = "C:\Program Files\Java\jdk-17"
gradle -p apps/android :app:assembleDebug
```

### 3. CLI Loopback & Physical Hotspot Verification

For changes affecting the protocol or transfer state machine, run the CLI loopback check and (when modifying transport/pairing flows) follow [docs/hotspot-test.md](docs/hotspot-test.md) and [docs/trusted-sharing.md](docs/trusted-sharing.md).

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
3. Update relevant documentation (`README.md`, `docs/`, or `CHANGELOG.md`) when user-facing behavior or workflows change.
4. Ensure all CI checks in `.github/workflows/ci.yml` pass and complete the pull request checklist (see `.github/PULL_REQUEST_TEMPLATE.md`).
5. Use clear, imperative commit messages using Conventional Commits (e.g., `fix(transfer): reject oversized frames before staging`).

---

## Automation and required checks

Open pull requests against `main`. Wait for **CI result**. The platform jobs retain their existing display names. The aggregate expects the exact result for each job and fails on a missing plan, failure, cancellation or unexpected skip. See the [trigger and permission matrix](docs/automation-audit.md) for routing, rollout and operational checks.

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
3. Check the proposed Cargo manifest and lockfile, both Windows version fields and strings, Android version name and code, and changelog. Review the required CI and CodeQL results, actual device checks and [signer continuity](docs/code-signing.md). From a full clone on the proposed branch, run the read-only validator.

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
