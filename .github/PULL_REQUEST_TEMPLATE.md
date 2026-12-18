## Summary

<!-- Briefly describe what this pull request changes and why. -->

<!-- Link related issues here. -->

## Cross-Platform Impact

- [ ] Windows desktop (`apps/desktop`)
- [ ] Android app / JNI (`apps/android`)
- [ ] CLI (`apps/cli`)
- [ ] Protocol / transfer core (`crates/protocol`, `crates/transfer`)
- [ ] Documentation / workflows only

## Verification Checklist

List actual results and explain any skipped or blocked checks. For automation changes include the affected triggers, token permissions and fixture tests. Never use a production release to test a workflow.

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings` passes
- [ ] `cargo test --workspace --locked` passes
- [ ] Windows release binaries build (`cargo build --locked --release -p meldhop -p meldhop-desktop`)
- [ ] Android debug APK builds (`gradle -p apps/android :app:assembleDebug`) when native, protocol, or Android code changed

## Security & Boundary Checks

- [ ] Offline-first local operation is preserved (no cloud relay, accounts, or DNS dependencies)
- [ ] Remote peers cannot select local filesystem paths and received files never overwrite existing files
- [ ] Invitation secrets, private keys, and file contents are not logged
- [ ] Receipts are reported only after verified storage completion
