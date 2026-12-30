# Five starter issue drafts

Each section can become one GitHub issue with the `good first issue` label. Check for a matching issue or PR before posting. Each task can be reviewed independently.

## 1. Test the CLI help and version flags

**Rust · any desktop OS**
Read `apps/cli/src/main.rs` and add `apps/cli/tests/arguments.rs`.

Run the compiled CLI through `CARGO_BIN_EXE_meldhop`. Check that `--version` and `-V` agree with `CARGO_PKG_VERSION`. Check that both help flags list send and receive, and that an unknown command exits unsuccessfully. Use a temporary working directory and verify that no invitation or output file appears. Keep this test independent of network access.

Run `cargo test --locked -p meldhop --test arguments`.

## 2. Give Android folder favorites a spoken action

**Kotlin · Android accessibility**
Edit `apps/android/app/src/main/java/dev/nexrelay/sender/FilesScreen.kt`. Find the star button in `browsePc` next to the `pc_fav_` preference.

Add an accessible label that names the folder and says whether tapping will add or remove it from favorites. Update the label after a toggle. Keep the existing preference, star glyph and touch target. Use two folders to verify that enabling one leaves the other unchanged.

Build Core and record the two labels before and after a toggle using TalkBack or the accessibility inspector.

## 3. Cover Windows file-size display boundaries

**Rust · Windows**
Extend the test module in `apps/desktop/src/storage.rs` around `format_bytes`.

Add a table-driven test covering zero, 1,023, 1,024, 1 MiB, 1 GiB and 1.5 GiB. Check the current precision and unit labels. Keep this task scoped to display behavior. No transfer files or large allocations are needed.

Run `cargo test --locked -p meldhop-desktop format_bytes` on Windows and confirm the new test was discovered.

## 4. Add a keyboard-accessible skip link to the website

**HTML and CSS · any browser**
Edit `site/index.html`. Put a “Skip to main content” link before the primary navigation and target the existing `main#top`. Give the target `tabindex="-1"` so it can receive focus without adding an extra Tab stop.

Make the link visible on keyboard focus with readable contrast. Press Tab after loading, then Enter. Confirm focus moves to the main element and the next Tab reaches its first interactive control, skipping the header. Check a narrow viewport and 200% zoom. Keep the download links unchanged.

Run `python3 -B scripts/automation/checks.py` and include the keyboard sequence in the PR.

## 5. Test incomplete download assets without network access

**JavaScript · Node.js**
Read `resolveDownloads` in `site/downloads.js` and extend `scripts/automation/downloads.test.cjs`.

Clone the existing fixture. Give one APK a zero size, then give one Windows ZIP a non-uploaded state in a separate case. Confirm each incomplete release is rejected and the original six valid links still resolve afterward. Keep all inputs local.

Run `node --test scripts/automation/downloads.test.cjs`.
