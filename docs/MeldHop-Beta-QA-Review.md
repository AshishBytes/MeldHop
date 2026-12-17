# MeldHop v0.3.0-beta • QA review and coding handoff

**Recommendation — keep this build in internal testing.** Resolve stale folder data and verify remote session shutdown before inviting outside testers. These are release gates because of the potential impact. The screenshots alone do not establish unauthorized reads or control.

Reviewed the supplied ZIP offline. All 33 Android and 32 Windows images were inspected in contact sheets with selected details enlarged. Ten of 13 XML dumps parsed. One Android log was examined. No live device run, source audit or build was performed. Paths below are relative to target/screenshots/v0.3.0-beta. Keep captures private. Picker images contain accounts and document names, and other evidence includes clipboard contents and network details.

## Findings and acceptance tests

### 1. Revoking shared folders • release gate

In desktop-files-after-revoke.png the roots pane is empty while Documents still lists child folders with Open actions. Compare desktop-files-saf-contents.png and desktop-files-shared-folders-granted.png. This confirms inconsistent UI. The capture does not show whether Open succeeds.

Use a disposable subfolder containing a sentinel file. Browse and favorite it on Windows, revoke it on Android, then refresh, reconnect and restart. Verify the current browser, breadcrumbs, favorites, search and previews no longer expose its contents. A delayed listing response must not restore them. Check that the phone refuses new reads through old references. Preserve previously downloaded local copies and unrelated grants.

### 2. Remote approval and shutdown • release gate

android-remote-stopped.png shows Idle alongside “Session connected” and an old desktop preview. android-remote-requested.png shows Idle while waiting for approval. android-remote-disconnected.png still shows Active. The latter could be timing or mislabeling. android-remote-ui.xml reports Idle and “Pointer movement dispatched”. An incoming session and an outgoing session may coexist, so identify the direction explicitly.

On both devices verify request, deny, approve, stop from each end, permission revocation, connection loss and reconnect. Separate peer reachability from session state. Clear the last frame and session feedback on termination. Disable duplicate requests while pending. Confirm a benign test action has no effect after termination and requires fresh approval. Record actual observed results on the target. A dispatch message alone cannot verify execution.

### 3. Windows listener reliability • high

desktop-workspace-after-recv.png shows Windows socket error 10048 while the peer looks online. desktop-files-browser.png shows a peer-close error in a connected view. Investigate separately. The evidence does not identify the conflicting process or prove a common cause.

Check launch, second launch, tray reopen, sleep/wake, Wi-Fi change, transfer then reconnect. Record which endpoint and process own the conflicting socket. Ensure one intended listener per endpoint and a recoverable message if unavailable. Do not kill unrelated processes. Verify a new inbound transfer after recovery.

### 4. Download handoff • high

android-downloads-handoff-ui.xml already contains a malformed URL with filename text in the URL field. android-downloads-handoff-sent.png and desktop-files-downloads-handoff.png show repeated URL fragments. Windows displays the internal label received_handoff. A handoff arrived, but usable download continuation is unverified.

Repeat once manually and once via automation. Clear fields, focus by accessible label and assert both values before sending. Use a controlled test file. Compare the exact URL and filename at input, send and receipt. Preserve valid query strings. Verify completed bytes by SHA-256. Test interruption and continuation separately if supported. Replace the internal status with “Link received”.

### 5. Android file access • high

android-workspace-after-send.png displays a prior content URI access failure and a later successful-looking image entry. android-share-preview.png and android-share-preview-pdf.png say “From Picker”. They do not demonstrate Gallery share intent handling.

Test picker and external Share separately with non-sensitive files. Include delayed send, app restart and revoked access. Use only granted access, offer Choose file again when access expires and keep package names and raw URIs out of the visible error. Verify the Windows file hash. Test the reverse direction through the real desktop composer.

### 6. Usability and accessibility • medium

- Android Files cuts off Downloads at the right edge. Keep the selected tab fully visible. Test small widths and enlarged fonts.
- In android-remote-ui.xml the bottom navigation containers have 50 px visible height and their labels have zero bounds. The visually active destination is not marked selected. Check with TalkBack and a fresh dump before inferring actual hit size. Verify 48 dp targets. The six visible switches in android-devices-ui.xml do expose names and checkable state.
- Windows dark-mode text inputs and the approval dialog use bright white surfaces. Some controls have very low contrast. Verify contrast, focus, hover and keyboard order at 100%, 125% and 150% scaling. Keep the four existing destinations and compact composer.

## Evidence that needs recapture

- android-offline-idle.png and android-offline-queued.png both show Connected. android-offline-recovered.png and desktop-offline-recovered.png show a matching message. Repeat with a unique marker, establish Offline before sending, capture Queued, reconnect without pairing and verify exactly one stored copy after restart.
- android-light-workspace.png, desktop-light-workspace.png and desktop-light-settings.png are dark. desktop-qr-pairing.png has no QR. desktop-portable-fresh.png already shows a peer. Verify theme, onboarding and storage isolation with a separate empty test profile. Never reset the user's profile. Redact pairing material.
- android-picker-docs-ui.xml, android-picker-pdf-ui.xml and android-saf-ui.xml are empty. Reject blank or invalid XML, wait for stable UI, retry with a limit and record failure if still empty.
- android-logcat.txt lines 3 and 111 show UIAutomator accessibility dumping errors. Line 68 reports shell WRITE_SETTINGS denial. None of these three traces establishes a MeldHop crash. Capture app PID and time range alongside separate automation logs.
- Folder sync configuration, transfer integrity, clipboard filtering and remote execution need outcome checks. For sync, use temporary folders and compare same-size edits, conflicts and interrupted recovery. For clipboard, use synthetic test data and verify opt-out on both ends.

## Prompt for Codex or another local coding editor

Copy this report into docs/MeldHop-Beta-QA-Review.md and use the following prompt.

```text
Resume MeldHop in this exact working tree. Preserve all uncommitted and untracked work, app data, identities and pairing. Read AGENTS.md, the current roadmap and docs/MeldHop-Beta-QA-Review.md once. Use target/screenshots/v0.3.0-beta as private evidence only. Do not commit captures, logs or personal data.

Work through the numbered findings in order, then close the evidence gaps. Reproduce first. Distinguish app defects from automation errors. Fix confirmed issues in the existing Rust, egui/eframe, Kotlin and JNI implementation. Retain Workspace, Files, Remote and Devices. Avoid unrelated rewrites. Use disposable data and authorized test devices. Leave approval and permission decisions to the device owner.

Run focused regressions after each fix. Update docs/roadmap.md after each finding with evidence, changed files, test result, blockers and next action so another editor can resume. Continue independent work if blocked. Keep output short.

Build both apps and run the workspace tests, formatting and lint checks. Capture fresh screenshots and parseable XML in a new run directory. Record build ID, device, expected state and observed state. Keep fixtures separate from live evidence. Mark each check passed, failed or unverified. Report any remaining release blockers. Do not publish, push or tag.
```
