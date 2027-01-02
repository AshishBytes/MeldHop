//! Live-reloaded file-based theme (`theme.conf`) for external tools
//! such as wallust, pywal, or custom desktop themes.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};
use std::time::SystemTime;

use eframe::egui::Color32;

use super::theme::{BgMode, Palette, ThemeLook};

/// Parsed overrides from a `theme.conf` file.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct FileTheme {
    pub accent: Option<[u8; 3]>,
    pub background: Option<[u8; 3]>,
    pub surface: Option<[u8; 3]>,
    pub menu: Option<[u8; 3]>,
    pub text: Option<[u8; 3]>,
    pub text_dim: Option<[u8; 3]>,
    pub text_faint: Option<[u8; 3]>,
    /// Optional motion fade factor (0.3 to 1.0).
    pub motion_fade: Option<f32>,
    /// Optional panel/menu glass opacity (0.42 to 1.0).
    pub glass_alpha: Option<f32>,
    /// Optional card corner radius in logical points (4 to 24).
    pub radius: Option<u8>,
    /// Optional backdrop mode (`ambient`, `static`, or `solid`).
    pub bg_mode: Option<BgMode>,
}

impl FileTheme {
    /// Parses a `name = value` theme configuration string.
    /// Lines starting with `#`, `//`, or `;` are ignored as comments.
    pub fn parse(content: &str) -> Self {
        let mut theme = Self::default();
        for raw_line in content.lines() {
            let line = raw_line.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
            if line.is_empty()
                || line.starts_with('#')
                || line.starts_with("//")
                || line.starts_with(';')
            {
                continue;
            }
            let Some((name, value)) = line.split_once(['=', ':']) else {
                continue;
            };
            let key = name
                .trim()
                .trim_matches(['"', '\''])
                .to_ascii_lowercase()
                .replace('_', "-");
            let val = value.trim().trim_matches(['"', '\'', ',', ';']);

            match key.as_str() {
                "accent" => theme.accent = parse_color(val),
                "background" | "bg" => theme.background = parse_color(val),
                "surface" => theme.surface = parse_color(val),
                "menu" => theme.menu = parse_color(val),
                "text" | "foreground" | "fg" => theme.text = parse_color(val),
                "text-dim" | "aux-foreground" | "secondary" => theme.text_dim = parse_color(val),
                "text-faint" | "faint" => theme.text_faint = parse_color(val),
                "motion-fade" | "motion" | "fade" => {
                    if let Ok(f) = val.parse::<f32>()
                        && f.is_finite()
                    {
                        theme.motion_fade = Some(f.clamp(0.3, 1.0));
                    }
                }
                "glass-alpha" | "bar-alpha" => {
                    if let Ok(f) = val.parse::<f32>()
                        && f.is_finite()
                    {
                        theme.glass_alpha = Some(f.clamp(0.42, 1.0));
                    }
                }
                "radius" | "card-radius" => {
                    if let Ok(r) = val.parse::<u8>() {
                        theme.radius = Some(r.clamp(4, 24));
                    }
                }
                "bg-mode" | "background-mode" => {
                    theme.bg_mode = match val.to_ascii_lowercase().as_str() {
                        "ambient" | "animated" | "kawarp" => Some(BgMode::Ambient),
                        "static" | "gradient" => Some(BgMode::Static),
                        "solid" | "flat" => Some(BgMode::Solid),
                        _ => None,
                    };
                }
                _ => {}
            }
        }
        theme.filled()
    }

    /// Derives missing surface, menu, and secondary text colors from given values.
    fn filled(mut self) -> Self {
        if let Some(bg) = self.background {
            let light_bg = luma(bg) > 140.0;
            let text = self.text.unwrap_or(if light_bg {
                [24, 24, 30]
            } else {
                [242, 240, 245]
            });
            self.text = Some(text);
            self.surface = self.surface.or(Some(lerp_color(bg, text, 0.07)));
            self.menu = self.menu.or(Some(lerp_color(bg, text, 0.11)));
            self.text_dim = self.text_dim.or(Some(lerp_color(text, bg, 0.30)));
            self.text_faint = self.text_faint.or(Some(lerp_color(text, bg, 0.52)));
        } else if let Some(text) = self.text {
            let bg = if luma(text) > 140.0 {
                [12, 10, 14]
            } else {
                [246, 244, 248]
            };
            self.text_dim = self.text_dim.or(Some(lerp_color(text, bg, 0.30)));
            self.text_faint = self.text_faint.or(Some(lerp_color(text, bg, 0.52)));
        }
        self
    }

    /// Whether the file specifies a flat background color (overrides ambient wash unless `bg-mode` says otherwise).
    pub fn has_background(&self) -> bool {
        self.background.is_some()
    }

    /// Whether the file describes a light canvas, if discernible.
    pub fn prefers_light(&self) -> Option<bool> {
        self.background
            .map(|bg| luma(bg) > 140.0)
            .or(self.text.map(|fg| luma(fg) <= 140.0))
    }

    /// Applies color overrides onto a base `Palette` while keeping contrast legible.
    pub fn apply_to_palette(&self, mut palette: Palette) -> Palette {
        if let Some(bg) = self.background {
            let dark = luma(bg) <= 140.0;
            palette.is_dark = dark;
            palette.surface = to_color32(bg);
            palette.surface_container_lowest = to_color32(shift_tone(bg, dark, 0.03));
            palette.surface_container_low =
                to_color32(self.surface.unwrap_or_else(|| shift_tone(bg, dark, 0.06)));
            palette.surface_container =
                to_color32(self.menu.unwrap_or_else(|| shift_tone(bg, dark, 0.10)));
            palette.surface_container_high = to_color32(shift_tone(bg, dark, 0.15));
            palette.surface_container_highest = to_color32(shift_tone(bg, dark, 0.21));
        } else {
            if let Some(surface) = self.surface {
                palette.surface_container_low = to_color32(surface);
            }
            if let Some(menu) = self.menu {
                palette.surface_container = to_color32(menu);
            }
        }

        if let Some(text) = self.text {
            palette.on_surface = to_color32(text);
        }
        if let Some(text_dim) = self.text_dim {
            palette.on_surface_variant = to_color32(text_dim);
        }
        if let Some(text_faint) = self.text_faint {
            palette.outline = to_color32(text_faint);
        }
        if let Some(accent) = self.accent {
            let accent_col = to_color32(accent);
            let on_accent = if luma(accent) > 140.0 {
                Color32::from_rgb(16, 16, 20)
            } else {
                Color32::WHITE
            };
            palette.primary_container = accent_col;
            palette.on_primary_container = on_accent;
            // Ensure readable accent text against the canvas.
            palette.primary = if palette.is_dark {
                to_color32(lerp_color(accent, [255, 255, 255], 0.28))
            } else {
                to_color32(lerp_color(accent, [0, 0, 0], 0.22))
            };
            palette.on_primary = if luma([
                palette.primary.r(),
                palette.primary.g(),
                palette.primary.b(),
            ]) > 140.0
            {
                Color32::from_rgb(16, 16, 20)
            } else {
                Color32::WHITE
            };
            palette.secondary_container = if palette.is_dark {
                to_color32(lerp_color(accent, [16, 16, 22], 0.62))
            } else {
                to_color32(lerp_color(accent, [255, 255, 255], 0.72))
            };
        }
        palette
    }

    /// Applies layout, glass, motion, and backdrop overrides onto a `ThemeLook`.
    pub fn apply_to_look(&self, mut look: ThemeLook) -> ThemeLook {
        if let Some(mode) = self.bg_mode {
            look.bg_mode = mode;
        } else if self.has_background() {
            look.bg_mode = BgMode::Solid;
        }
        if let Some(fade) = self.motion_fade {
            look.motion_fade = fade;
        }
        if let Some(radius) = self.radius {
            look.card_radius = radius;
            look.panel_radius = radius.saturating_add(4).min(26);
        }
        if let Some(alpha) = self.glass_alpha {
            look.sidebar_alpha_dark = alpha.clamp(0.42, 0.96);
            look.bar_alpha_dark = alpha.clamp(0.42, 0.96);
            look.menu_alpha_dark = alpha.max(0.76);
            look.sidebar_alpha_light = alpha.max(0.65);
            look.bar_alpha_light = alpha.max(0.65);
            look.menu_alpha_light = alpha.max(0.84);
        }
        if let Some(bg) = self.background {
            let c = to_color32(bg);
            if luma(bg) > 140.0 {
                look.canvas_light = c;
            } else {
                look.canvas_dark = c;
            }
        }
        look
    }

    /// Returns the motion fade factor (defaults to 1.0).
    pub fn motion_fade(&self) -> f32 {
        self.motion_fade.unwrap_or(1.0)
    }
}

/// Generates a starter `theme.conf` template using the active accent color.
pub fn theme_template(accent: Color32) -> String {
    format!(
        "# MeldHop theme.conf — one \"key = value\" per line.\n\
         # Save the file and MeldHop updates live within ~1.5 seconds.\n\
         # Remove the leading # to enable any option.\n\
         \n\
         accent = #{:02x}{:02x}{:02x}\n\
         \n\
         # bg-mode = ambient   # ambient | static | solid\n\
         # background = #0c0a0e\n\
         # surface = #17151c\n\
         # menu = #211e28\n\
         # text = #f4f4f7\n\
         # text-dim = #b6b1c0\n\
         # text-faint = #7e788b\n\
         # glass-alpha = 0.72\n\
         # radius = 14\n\
         # motion-fade = 1.0\n",
        accent.r(),
        accent.g(),
        accent.b()
    )
}

/// Creates a starter `theme.conf` at `path` if it does not already exist.
pub fn ensure_theme_template(path: &Path, accent: Color32) -> std::io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, theme_template(accent))
}

/// Opens `path` in Notepad so users can edit `theme.conf` directly on Windows.
pub fn open_in_editor(path: &Path) -> std::io::Result<()> {
    std::process::Command::new("notepad").arg(path).spawn()?;
    Ok(())
}

/// Imports either a `.conf` file or a simple JSON theme object into `dest`.
pub fn import_theme_file(src: &Path, dest: &Path) -> anyhow::Result<FileTheme> {
    let raw = std::fs::read_to_string(src)?;
    let trimmed = raw.trim_start();
    let parsed = if trimmed.starts_with('{') {
        let json: serde_json::Value = serde_json::from_str(trimmed)?;
        let mut lines = Vec::new();
        for (json_key, conf_key) in [
            ("accent", "accent"),
            ("background", "background"),
            ("surface", "surface"),
            ("menu", "menu"),
            ("text", "text"),
            ("text_dim", "text-dim"),
            ("text_faint", "text-faint"),
        ] {
            if let Some(s) = json.get(json_key).and_then(|v| v.as_str()) {
                lines.push(format!("{conf_key} = {s}"));
            }
        }
        if let Some(bg_obj) = json.get("background").and_then(|v| v.as_object()) {
            if let Some(solid) = bg_obj.get("solid").and_then(|v| v.as_str()) {
                lines.push(format!("background = {solid}"));
            }
            if let Some(mode) = bg_obj.get("mode").and_then(|v| v.as_str()) {
                lines.push(format!("bg-mode = {mode}"));
            }
        }
        if let Some(app_obj) = json.get("app").and_then(|v| v.as_object()) {
            if let Some(dim) = app_obj.get("text_dim").and_then(|v| v.as_str()) {
                lines.push(format!("text-dim = {dim}"));
            }
            if let Some(r) = app_obj.get("card_radius").and_then(|v| v.as_u64()) {
                lines.push(format!("radius = {}", r.clamp(4, 24)));
            }
            if let Some(a) = app_obj.get("bar_alpha").and_then(|v| v.as_f64()) {
                lines.push(format!("glass-alpha = {a:.2}"));
            }
        }
        let content = lines.join("\n");
        let parsed = FileTheme::parse(&content);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(
            dest,
            format!(
                "# Imported from {}\n{content}\n",
                src.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("theme.json")
            ),
        )?;
        parsed
    } else {
        let parsed = FileTheme::parse(&raw);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(dest, raw)?;
        parsed
    };
    reset_watcher();
    set_file_theme(Some(parsed));
    Ok(parsed)
}

fn luma(rgb: [u8; 3]) -> f32 {
    0.299 * rgb[0] as f32 + 0.587 * rgb[1] as f32 + 0.114 * rgb[2] as f32
}

fn parse_color(value: &str) -> Option<[u8; 3]> {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        return parse_hex(hex);
    }
    if value.len() == 6 && value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return parse_hex(value);
    }
    if value.starts_with("rgb(") && value.ends_with(')') {
        let inner = &value[4..value.len() - 1];
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 3
            && let (Ok(r), Ok(g), Ok(b)) = (
                parts[0].trim().parse::<u8>(),
                parts[1].trim().parse::<u8>(),
                parts[2].trim().parse::<u8>(),
            )
        {
            return Some([r, g, b]);
        }
    }
    None
}

fn parse_hex(hex: &str) -> Option<[u8; 3]> {
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

fn lerp_color(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let lerp = |x: u8, y: u8| ((x as f32) * (1.0 - t) + (y as f32) * t).round() as u8;
    [lerp(a[0], b[0]), lerp(a[1], b[1]), lerp(a[2], b[2])]
}

fn shift_tone(color: [u8; 3], is_dark: bool, amount: f32) -> [u8; 3] {
    lerp_color(
        color,
        if is_dark { [255, 255, 255] } else { [0, 0, 0] },
        amount,
    )
}

fn to_color32(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

static FILE_THEME: RwLock<Option<FileTheme>> = RwLock::new(None);
static LAST_MODIFIED: Mutex<Option<(PathBuf, SystemTime)>> = Mutex::new(None);

/// Loads and parses a `theme.conf` file from disk.
pub fn load_theme_file(path: &Path) -> anyhow::Result<FileTheme> {
    let content = std::fs::read_to_string(path)?;
    Ok(FileTheme::parse(&content))
}

/// Clears the cached modification time so the next poll reloads from disk.
pub fn reset_watcher() {
    if let Ok(mut guard) = LAST_MODIFIED.lock() {
        *guard = None;
    }
}

/// Stores the active file theme (or clears it when `None`).
pub fn set_file_theme(theme: Option<FileTheme>) {
    if let Ok(mut guard) = FILE_THEME.write() {
        *guard = theme;
        super::visual::set_motion_fade(theme.map_or(1.0, |t| t.motion_fade()));
    }
}

/// Reads the active file theme, if loaded.
pub fn get_file_theme() -> Option<FileTheme> {
    FILE_THEME.read().ok().and_then(|guard| *guard)
}

/// Returns `Some(theme)` only when `path` exists and its modification timestamp changed.
pub fn check_theme_file_changes(path: &Path) -> Option<FileTheme> {
    let mut last = LAST_MODIFIED.lock().ok()?;
    load_if_changed(path, &mut last)
}

fn load_if_changed(path: &Path, last: &mut Option<(PathBuf, SystemTime)>) -> Option<FileTheme> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    if last
        .as_ref()
        .is_some_and(|(p, t)| p == path && *t == modified)
    {
        return None;
    }
    let theme = load_theme_file(path).ok()?;
    *last = Some((path.to_path_buf(), modified));
    Some(theme)
}

/// Default path for the live-reloaded `theme.conf` inside the app data root.
pub fn default_theme_path(data_dir: &Path) -> PathBuf {
    data_dir.join("theme.conf")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic_theme() {
        let input = r#"
            # MeldHop Theme
            accent = #2563eb
            background = #0d0e12
            text = #f4f4f7
            motion-fade = 0.8
            glass-alpha = 0.68
            radius = 16
            bg-mode = ambient
        "#;
        let theme = FileTheme::parse(input);
        assert_eq!(theme.accent, Some([37, 99, 235]));
        assert_eq!(theme.background, Some([13, 14, 18]));
        assert_eq!(theme.text, Some([244, 244, 247]));
        assert_eq!(theme.motion_fade, Some(0.8));
        assert_eq!(theme.glass_alpha, Some(0.68));
        assert_eq!(theme.radius, Some(16));
        assert_eq!(theme.bg_mode, Some(BgMode::Ambient));
    }

    #[test]
    fn parse_color_formats() {
        assert_eq!(parse_color("#ff0000"), Some([255, 0, 0]));
        assert_eq!(parse_color("00ff00"), Some([0, 255, 0]));
        assert_eq!(parse_color("rgb(0, 0, 255)"), Some([0, 0, 255]));
        assert!(parse_color("invalid").is_none());
    }

    #[test]
    fn filled_theme_derives_colors_and_preserves_accent() {
        let theme = FileTheme::parse("accent = #ff6644\nbackground = #101018\ntext = #f0f0f5");
        assert!(theme.surface.is_some());
        assert!(theme.menu.is_some());
        assert!(theme.text_dim.is_some());
        assert!(theme.text_faint.is_some());
        let base = super::super::theme::Accent::Cobalt.palette(true);
        let applied = theme.apply_to_palette(base);
        assert_eq!(
            applied.primary_container,
            Color32::from_rgb(0xff, 0x66, 0x44)
        );
        assert_eq!(applied.on_surface, Color32::from_rgb(0xf0, 0xf0, 0xf5));
        assert_ne!(applied.primary, applied.on_surface);
    }

    #[test]
    fn watcher_reloads_only_on_change() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = default_theme_path(dir.path());
        std::fs::write(&path, "accent = #2563eb\n")?;
        // Rendering another test profile can reset the process-wide watcher.
        let mut last = None;
        assert!(load_if_changed(&path, &mut last).is_some());
        assert!(load_if_changed(&path, &mut last).is_none());
        let later = last.as_ref().unwrap().1 + std::time::Duration::from_secs(2);
        std::fs::File::options()
            .write(true)
            .open(&path)?
            .set_modified(later)?;
        assert!(load_if_changed(&path, &mut last).is_some());
        Ok(())
    }

    #[test]
    fn json_import_parses_structured_theme() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let src = dir.path().join("custom.json");
        let dest = dir.path().join("theme.conf");
        std::fs::write(
            &src,
            r##"{"accent":"#a855f7","background":{"mode":"ambient","solid":"#0c0a0e"},"app":{"bar_alpha":0.62,"card_radius":16}}"##,
        )?;
        let imported = import_theme_file(&src, &dest)?;
        assert_eq!(imported.accent, Some([0xa8, 0x55, 0xf7]));
        assert_eq!(imported.background, Some([0x0c, 0x0a, 0x0e]));
        assert_eq!(imported.bg_mode, Some(BgMode::Ambient));
        assert_eq!(imported.radius, Some(16));
        assert!(dest.is_file());
        Ok(())
    }

    #[test]
    fn motion_fade_clamped() {
        assert_eq!(FileTheme::parse("motion-fade = 0.1").motion_fade, Some(0.3));
        assert_eq!(FileTheme::parse("motion-fade = 2.0").motion_fade, Some(1.0));
        assert_eq!(
            FileTheme::parse("motion-fade = 0.75").motion_fade,
            Some(0.75)
        );
    }
}
