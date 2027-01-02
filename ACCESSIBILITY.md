# Accessibility Statement

MeldHop (*Your devices. One workspace.*) aims to be usable across Windows, Android, the browser workspace, and the command line for as many people as possible — while working locally without accounts or cloud services.

This statement describes what currently works, known limitations, and how to report barriers. We have **not** completed a formal third-party WCAG conformance audit.

## Current Accessibility Support

### Web (`site/index.html`, `site/web.html`)

- **Semantic structure and labels:** Uses navigation landmarks, `aria-label` attributes on icon controls and search inputs, `role="group"` for segmented controls, `role="status"` for live status updates, and `role="log"` for the conversation timeline.
- **Keyboard focus:** Provides visible `:focus-visible` outlines on interactive buttons, links, and controls.
- **Visual preferences:** Supports light and dark themes and respects `prefers-reduced-motion` media queries.

### Android (`dev.meldhop.app`)

- **Touch targets:** Primary controls, icon buttons, navigation targets, and color swatches enforce a `48 dp` minimum width/height (`Dimen.target`).
- **Control labels:** Icon buttons, text inputs, navigation items, and previews provide `contentDescription` labels for TalkBack and accessibility services.
- **Themes and insets:** Supports system, light, and dark modes with customizable accent colors, and accounts for display cutouts and system bars.
- **Predictable orientation:** The pairing QR scanner (`QrCaptureActivity`) stays locked in portrait orientation so it does not tilt sideways unexpectedly.

### Windows Desktop (`meldhop-desktop`)

- **Themes and scaling:** Supports system, light, and dark themes, custom accent colors, and Windows display scaling.
- **Keyboard use:** Text fields and standard controls respond to keyboard input, though screen-reader navigation is currently limited (see below).

### CLI (`meldhop`)

- Outputs plain UTF-8 text suitable for terminal screen readers and scripting.

## Known Limitations

- **Windows screen-reader support:** `apps/desktop/Cargo.toml` currently builds `eframe` with `default-features = false` and without the `accesskit` feature enabled. Because of this, Windows Narrator, NVDA, and UI Automation clients do not yet receive a complete accessibility tree for the desktop UI.
- **Live screen/camera previews:** Pairing QR scanning and screen-sharing previews rely primarily on visual input/output.
- **Unverified areas:** Full TalkBack walkthroughs across every Android screen, high-contrast OS theme verification, and complete keyboard-only focus traversal on Windows and Web have not yet been formally audited.

## Reporting an Accessibility Barrier

If something in MeldHop is hard to use with assistive technology, keyboard navigation, magnification, color contrast, or screen readers:

1. **GitHub Issues (preferred):** [Open an issue](https://github.com/AshishBytes/MeldHop/issues/new/choose) and describe the platform (Windows, Android, Web, or CLI), version, assistive technology used, and steps to reproduce.
2. **Direct contact:** Reach `@AshishBytes` via `75130408+AshishBytes@users.noreply.github.com` with `[MeldHop Accessibility]` in the subject line.

Please do not attach private keys, pairing QR codes, invitation secrets, databases, or personal files to public issues.
