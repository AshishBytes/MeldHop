## Summary

<!-- Briefly describe what this pull request changes and why. -->

Closes #<!-- issue number, or remove if none -->

## Type of Change

- [ ] Bug fix (non-breaking change fixing an issue)
- [ ] New feature (non-breaking change adding functionality)
- [ ] Refactor / performance improvement
- [ ] Documentation / website
- [ ] CI / build / packaging / dependencies
- [ ] Security fix

## Cross-Platform Impact

- [ ] Windows desktop (`apps/desktop`)
- [ ] Android app / JNI (`apps/android`)
- [ ] CLI (`apps/cli`)
- [ ] Protocol / transfer core (`crates/protocol`, `crates/transfer`)
- [ ] Documentation / workflows only

## Screenshots or Recordings

<!-- Required for UI changes on Windows or Android. Redact QR codes, tokens, IPs, and personal data. Remove if not applicable. -->

## Verification Checklist

List actual results and explain any skipped or blocked checks. For automation changes, include affected triggers, token permissions, and fixture tests. Never use a production release to test a workflow.

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [ ] `cargo test --workspace --locked`
- [ ] `.\scripts\check-links.ps1` (when docs/markdown changed)
- [ ] `python -B -m unittest discover -s scripts/automation` (when workflows/scripts changed)
- [ ] Windows release build (`cargo build --locked --release -p meldhop -p meldhop-desktop`)
- [ ] Android debug APK (`.\scripts\build-android.ps1` + `gradle -p apps/android :app:assembleDebug`) when native, protocol, or Android code changed

## Security & Compatibility Checks

- [ ] Offline-first local operation is preserved (no cloud relay, accounts, telemetry, or DNS dependencies)
- [ ] Remote peers cannot select local filesystem paths and received files never overwrite existing files
- [ ] Invitation secrets, private keys, OTPs, and file contents are excluded from logs and error banners
- [ ] Receipts transition to `Delivered` only after verified storage completion
- [ ] Legacy upgrade compatibility is preserved (`dev.nexrelay.sender`, wire ALPNs, Inno Setup `AppId`, migrations)
