use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use eframe::egui::{self, Color32, CornerRadius, Rect, Stroke, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

use crate::storage;

static TEXT_SCALE_PCT: AtomicU32 = AtomicU32::new(100);
static HIGH_CONTRAST: AtomicBool = AtomicBool::new(false);
static GLASS_EFFECTS: AtomicBool = AtomicBool::new(true);
static ACTIVE_LOOK: std::sync::RwLock<Option<ThemeLook>> = std::sync::RwLock::new(None);

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BgMode {
    #[default]
    Ambient,
    Static,
    Solid,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualStyle {
    /// Obsidian translucent aesthetic with softly drifting ambient wash and pill chrome.
    #[default]
    Atmosphere,
    /// Calm stationary accent gradient with crisp rounded surfaces.
    Classic,
    /// Higher translucency frosted cards and stronger ambient bloom.
    Glass,
    /// Deep OLED-black canvas with restrained subtle glow.
    Midnight,
    /// Warm charcoal and sunset amber/plum atmospheric wash.
    Dusk,
    /// Flat distraction-free canvas with no ambient wash.
    Minimal,
}

impl VisualStyle {
    pub const ALL: [Self; 6] = [
        Self::Atmosphere,
        Self::Classic,
        Self::Glass,
        Self::Midnight,
        Self::Dusk,
        Self::Minimal,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Atmosphere => "Atmosphere",
            Self::Classic => "Classic",
            Self::Glass => "Frosted Glass",
            Self::Midnight => "Midnight",
            Self::Dusk => "Warm Dusk",
            Self::Minimal => "Minimal",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Self::Atmosphere => "Drifting ambient wash, glass sidebar, floating bars.",
            Self::Classic => "Calm static glow over a dark neutral canvas.",
            Self::Glass => "High translucency, luminous rim borders, deep bloom.",
            Self::Midnight => "Deep OLED canvas with restrained low-glare wash.",
            Self::Dusk => "Warm amber and plum glow with softer corners.",
            Self::Minimal => "Flat solid surface with zero background wash.",
        }
    }

    pub fn look(self) -> ThemeLook {
        match self {
            Self::Atmosphere => ThemeLook::atmosphere(),
            Self::Classic => ThemeLook {
                bg_mode: BgMode::Static,
                wash_dark: 0.56,
                wash_light: 0.36,
                sidebar_alpha_dark: 0.62,
                card_alpha_dark: 0.88,
                bar_alpha_dark: 0.72,
                card_radius: 12,
                panel_radius: 16,
                border_alpha: 0.08,
                shadow_strength: 0.85,
                ..ThemeLook::atmosphere()
            },
            Self::Glass => ThemeLook {
                bg_mode: BgMode::Ambient,
                wash_dark: 0.82,
                wash_light: 0.55,
                sidebar_alpha_dark: 0.44,
                sidebar_alpha_light: 0.56,
                card_alpha_dark: 0.68,
                card_alpha_light: 0.76,
                bar_alpha_dark: 0.54,
                bar_alpha_light: 0.66,
                menu_alpha_dark: 0.82,
                menu_alpha_light: 0.88,
                card_radius: 16,
                panel_radius: 20,
                border_alpha: 0.14,
                shadow_strength: 1.15,
                motion_fade: 1.0,
                ..ThemeLook::atmosphere()
            },
            Self::Midnight => ThemeLook {
                bg_mode: BgMode::Static,
                canvas_dark: rgb(0x050508),
                canvas_light: rgb(0xffffff),
                cool_dark: rgb(0x162230),
                warm_dark: rgb(0x221728),
                wash_dark: 0.36,
                wash_light: 0.14,
                sidebar_alpha_dark: 0.78,
                card_alpha_dark: 0.92,
                bar_alpha_dark: 0.84,
                card_radius: 12,
                panel_radius: 16,
                border_alpha: 0.09,
                shadow_strength: 0.95,
                ..ThemeLook::atmosphere()
            },
            Self::Dusk => ThemeLook {
                bg_mode: BgMode::Ambient,
                canvas_dark: rgb(0x120d11),
                canvas_light: rgb(0xfdf7f4),
                cool_dark: rgb(0x3a2442),
                warm_dark: rgb(0x6e3b2e),
                cool_light: rgb(0xf0dce8),
                warm_light: rgb(0xffddca),
                wash_dark: 0.76,
                wash_light: 0.48,
                sidebar_alpha_dark: 0.50,
                card_alpha_dark: 0.78,
                bar_alpha_dark: 0.62,
                card_radius: 16,
                panel_radius: 20,
                border_alpha: 0.11,
                shadow_strength: 1.05,
                motion_fade: 0.92,
                ..ThemeLook::atmosphere()
            },
            Self::Minimal => ThemeLook {
                bg_mode: BgMode::Solid,
                wash_dark: 0.0,
                wash_light: 0.0,
                sidebar_alpha_dark: 1.0,
                sidebar_alpha_light: 1.0,
                card_alpha_dark: 1.0,
                card_alpha_light: 1.0,
                bar_alpha_dark: 1.0,
                bar_alpha_light: 1.0,
                menu_alpha_dark: 0.98,
                menu_alpha_light: 0.98,
                card_radius: 10,
                panel_radius: 14,
                border_alpha: 0.06,
                shadow_strength: 0.45,
                dither: false,
                ..ThemeLook::atmosphere()
            },
        }
    }
}

/// Complete resolved visual style tokens driving backdrop, translucency, corners, and shadows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeLook {
    pub bg_mode: BgMode,
    pub canvas_dark: Color32,
    pub canvas_light: Color32,
    pub cool_dark: Color32,
    pub warm_dark: Color32,
    pub cool_light: Color32,
    pub warm_light: Color32,
    pub wash_dark: f32,
    pub wash_light: f32,
    pub sidebar_alpha_dark: f32,
    pub sidebar_alpha_light: f32,
    pub card_alpha_dark: f32,
    pub card_alpha_light: f32,
    pub bar_alpha_dark: f32,
    pub bar_alpha_light: f32,
    pub menu_alpha_dark: f32,
    pub menu_alpha_light: f32,
    pub card_radius: u8,
    pub panel_radius: u8,
    pub border_alpha: f32,
    pub shadow_strength: f32,
    pub motion_fade: f32,
    pub dither: bool,
}

impl ThemeLook {
    pub const fn atmosphere() -> Self {
        Self {
            bg_mode: BgMode::Ambient,
            canvas_dark: Color32::from_rgb(0x0c, 0x0a, 0x0e),
            canvas_light: Color32::from_rgb(0xf6, 0xf4, 0xf8),
            cool_dark: Color32::from_rgb(0x1f, 0x3b, 0x4b),
            warm_dark: Color32::from_rgb(0x52, 0x34, 0x42),
            cool_light: Color32::from_rgb(0xcb, 0xe2, 0xee),
            warm_light: Color32::from_rgb(0xff, 0xdb, 0xcf),
            wash_dark: 0.72,
            wash_light: 0.46,
            sidebar_alpha_dark: 0.50,
            sidebar_alpha_light: 0.62,
            card_alpha_dark: 0.80,
            card_alpha_light: 0.86,
            bar_alpha_dark: 0.62,
            bar_alpha_light: 0.76,
            menu_alpha_dark: 0.88,
            menu_alpha_light: 0.94,
            card_radius: 14,
            panel_radius: 18,
            border_alpha: 0.10,
            shadow_strength: 1.0,
            motion_fade: 1.0,
            dither: true,
        }
    }

    pub fn canvas(&self, p: &Palette) -> Color32 {
        if p.is_dark {
            self.canvas_dark
        } else {
            self.canvas_light
        }
    }

    pub fn sidebar_alpha(&self, dark: bool) -> f32 {
        if dark {
            self.sidebar_alpha_dark
        } else {
            self.sidebar_alpha_light
        }
    }

    pub fn card_alpha(&self, dark: bool) -> f32 {
        if dark {
            self.card_alpha_dark
        } else {
            self.card_alpha_light
        }
    }

    pub fn bar_alpha(&self, dark: bool) -> f32 {
        if dark {
            self.bar_alpha_dark
        } else {
            self.bar_alpha_light
        }
    }

    pub fn menu_alpha(&self, dark: bool) -> f32 {
        if dark {
            self.menu_alpha_dark
        } else {
            self.menu_alpha_light
        }
    }
}

pub fn set_active_look(look: ThemeLook) {
    if let Ok(mut guard) = ACTIVE_LOOK.write() {
        *guard = Some(look);
    }
    super::visual::set_motion_fade(look.motion_fade);
}

pub fn active_look() -> ThemeLook {
    ACTIVE_LOOK
        .read()
        .ok()
        .and_then(|g| *g)
        .unwrap_or_else(ThemeLook::atmosphere)
}

pub fn glass_effects_enabled() -> bool {
    GLASS_EFFECTS.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextScale {
    Compact,
    #[default]
    Default,
    Large,
    Xl,
}

impl TextScale {
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Default => "Default",
            Self::Large => "Large",
            Self::Xl => "XL",
        }
    }

    pub fn percent(self) -> u32 {
        match self {
            Self::Compact => 90,
            Self::Default => 100,
            Self::Large => 115,
            Self::Xl => 130,
        }
    }

    #[cfg(test)]
    pub fn factor(self) -> f32 {
        self.percent() as f32 / 100.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccessibilityPrefs {
    pub text_scale: TextScale,
    pub high_contrast: bool,
    pub reduce_motion: bool,
    pub smooth_scrolling: bool,
    pub center_search: bool,
    pub pin_mini: bool,
    pub mini_pill: bool,
    pub mini_swipe: bool,
    pub tint_background: bool,
    pub spacious_controls: bool,
    pub always_show_actions: bool,
    pub status_labels_and_shapes: bool,
    /// Enable animated gradient backgrounds (disable for performance).
    pub animated_backgrounds: bool,
    /// Enable glass/frosted effects on menus, sidebar, and floating bars.
    pub glass_effects: bool,
    /// Gently snap a dragged mini pill to the nearest corner or edge middle.
    pub mini_pill_snap: bool,
}

impl Default for AccessibilityPrefs {
    fn default() -> Self {
        Self {
            text_scale: TextScale::Default,
            high_contrast: false,
            reduce_motion: false,
            smooth_scrolling: true,
            center_search: false,
            pin_mini: true,
            mini_pill: false,
            mini_swipe: true,
            tint_background: true,
            spacious_controls: false,
            always_show_actions: false,
            status_labels_and_shapes: true,
            animated_backgrounds: true,
            glass_effects: true,
            mini_pill_snap: true,
        }
    }
}

const A11Y_KEY: &str = "accessibility";

impl AccessibilityPrefs {
    pub fn load(db: &rusqlite::Connection) -> anyhow::Result<Self> {
        let Some(raw) = storage::get_setting(db, A11Y_KEY)? else {
            return Ok(Self::default());
        };
        Ok(serde_json::from_str::<Self>(&raw).unwrap_or_default())
    }

    pub fn save(&self, db: &rusqlite::Connection) -> anyhow::Result<()> {
        storage::set_setting(db, A11Y_KEY, &serde_json::to_string(self)?)
    }
}

pub fn text_scale_factor() -> f32 {
    TEXT_SCALE_PCT.load(Ordering::Relaxed).clamp(85, 140) as f32 / 100.0
}

pub fn high_contrast_enabled() -> bool {
    HIGH_CONTRAST.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    pub fn is_dark(self) -> bool {
        match self {
            Self::System => crate::system::system_prefers_dark(),
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accent {
    #[default]
    Cobalt,
    Violet,
    Teal,
    Rose,
    Amber,
    Graphite,
    Custom(u32),
}

pub const PRESETS: [(Accent, &str); 6] = [
    (Accent::Cobalt, "Cobalt"),
    (Accent::Violet, "Violet"),
    (Accent::Teal, "Teal"),
    (Accent::Rose, "Rose"),
    (Accent::Amber, "Amber"),
    (Accent::Graphite, "Graphite"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTheme {
    pub name: String,
    pub mode: ThemeMode,
    pub accent: Accent,
    #[serde(default)]
    pub style: VisualStyle,
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub mode: ThemeMode,
    pub accent: Accent,
    pub style: VisualStyle,
    pub use_file_theme: bool,
    pub saved: Vec<SavedTheme>,
}

pub const MAX_THEMES: usize = 5;
const KEY: &str = "appearance";

impl Appearance {
    pub fn set_name(&mut self, name: &str, index: Option<usize>) -> Result<(), &'static str> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 32 || name.chars().any(char::is_control) {
            return Err("Use 1 to 32 characters.");
        }
        if name.eq_ignore_ascii_case("Default")
            || self
                .saved
                .iter()
                .enumerate()
                .any(|(i, t)| Some(i) != index && name.eq_ignore_ascii_case(&t.name))
        {
            return Err("Choose a different name.");
        }
        if let Some(i) = index {
            self.saved.get_mut(i).ok_or("Theme not found.")?.name = name.to_owned();
        } else if self.saved.len() < MAX_THEMES {
            self.saved.push(SavedTheme {
                name: name.to_owned(),
                mode: self.mode,
                accent: self.accent,
                style: self.style,
            });
        } else {
            return Err("Delete a theme before saving another.");
        }
        Ok(())
    }

    pub fn load(db: &rusqlite::Connection, legacy: ThemeMode) -> anyhow::Result<Self> {
        let Some(raw) = storage::get_setting(db, KEY)? else {
            return Ok(Self {
                mode: legacy,
                ..Default::default()
            });
        };
        let Ok(mut prefs) = serde_json::from_str::<Self>(&raw) else {
            return Ok(Self::default());
        };
        if !prefs.accent.valid() {
            prefs.mode = ThemeMode::System;
            prefs.accent = Accent::default();
        }
        let mut checked = Self::default();
        for t in &prefs.saved {
            if t.accent.valid() {
                checked.mode = t.mode;
                checked.accent = t.accent;
                checked.style = t.style;
                let _ = checked.set_name(&t.name, None);
            }
        }
        prefs.saved = checked.saved;
        Ok(prefs)
    }

    pub fn resolve_look(&self, file_theme: Option<&super::theme_file::FileTheme>) -> ThemeLook {
        let base = self.style.look();
        if self.use_file_theme
            && let Some(ft) = file_theme
        {
            ft.apply_to_look(base)
        } else {
            base
        }
    }

    pub fn resolve_palette(
        &self,
        dark: bool,
        file_theme: Option<&super::theme_file::FileTheme>,
    ) -> Palette {
        let base = self.accent.palette(dark);
        if self.use_file_theme
            && let Some(ft) = file_theme
        {
            ft.apply_to_palette(base)
        } else {
            base
        }
    }

    pub fn save(&self, db: &rusqlite::Connection) -> anyhow::Result<()> {
        storage::set_setting(db, KEY, &serde_json::to_string(self)?)
    }
}

pub fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn luminance(c: Color32) -> f64 {
    let channel = |v: u8| {
        let x = f64::from(v) / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

// Mix toward black or white in sRGB until text works on every neutral tier.
// The middle band keeps filled actions distinct on both canvases.
fn tone(seed: Color32, min: f64, max: f64) -> Color32 {
    let light = luminance(seed);
    if (min..=max).contains(&light) {
        return seed;
    }
    let end = if light < min { 255 } else { 0 };
    for step in 1..=255 {
        let mix = |x: u8| ((i32::from(x) * (255 - step) + end * step) / 255) as u8;
        let c = Color32::from_rgb(mix(seed.r()), mix(seed.g()), mix(seed.b()));
        if (min..=max).contains(&luminance(c)) {
            return c;
        }
    }
    unreachable!("tone bands are wider than one sRGB step")
}

fn ink(c: Color32) -> Color32 {
    if luminance(c) > 0.179 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub is_dark: bool,
    pub surface_container_lowest: Color32,
    pub surface: Color32,
    pub surface_container_low: Color32,
    pub surface_container: Color32,
    pub surface_container_high: Color32,
    pub surface_container_highest: Color32,
    pub on_surface: Color32,
    pub on_surface_variant: Color32,
    pub outline: Color32,
    pub primary: Color32,
    pub on_primary: Color32,
    pub primary_container: Color32,
    pub on_primary_container: Color32,
    pub secondary: Color32,
    pub on_secondary: Color32,
    pub secondary_container: Color32,
    pub on_secondary_container: Color32,
    pub success: Color32,
    pub success_container: Color32,
    pub warning: Color32,
    pub on_warning: Color32,
    pub error: Color32,
    pub error_container: Color32,
    pub on_error_container: Color32,
}

impl Accent {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        let value = value.trim();
        let hex = value.strip_prefix('#').unwrap_or(value);
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Enter six hex digits, such as #8054DB.");
        }
        let accent = Self::Custom(u32::from_str_radix(hex, 16).unwrap());
        accent
            .valid()
            .then_some(accent)
            .ok_or("Green is reserved for reachability and verification.")
    }

    fn valid(self) -> bool {
        let Self::Custom(hex) = self else { return true };
        let c = rgb(hex);
        hex <= 0xffffff && !(c.g() > c.r() && c.g() >= c.b())
    }

    pub fn palette(self, dark: bool) -> Palette {
        let pick = |light, night| rgb(if dark { night } else { light });
        // Light and dark primary, dark ink, action, secondary and selected tones.
        let [
            day,
            night,
            night_ink,
            action,
            secondary,
            soft_day,
            soft_night,
        ] = match self {
            Self::Cobalt => [
                0x004AC6, 0xB4C5FF, 0x002A78, 0x2563EB, 0x495C95, 0xACBFFF, 0x33467E,
            ]
            .map(rgb),
            Self::Violet => [
                0x6128BD, 0xD3B8FF, 0x37156D, 0x804DDC, 0x584782, 0xCEBEF6, 0x50376B,
            ]
            .map(rgb),
            Self::Teal => [
                0x005563, 0x83DBE9, 0x003640, 0x00758A, 0x325B66, 0xA1DEEA, 0x134A58,
            ]
            .map(rgb),
            Self::Rose => [
                0x9B1749, 0xFFB0C8, 0x60002A, 0xC5355C, 0x77405A, 0xF7B9CE, 0x692D46,
            ]
            .map(rgb),
            Self::Amber => [
                0x804300, 0xFFCA82, 0x472500, 0xA45A00, 0x704C28, 0xF4CA9F, 0x5F401F,
            ]
            .map(rgb),
            Self::Graphite => [
                0x414C60, 0xC4CEDF, 0x263145, 0x606A7A, 0x4C5363, 0xC5CBDA, 0x414B5D,
            ]
            .map(rgb),
            Self::Custom(hex) => {
                let seed = rgb(hex);
                let day = tone(seed, 0., 0.115);
                let night = tone(seed, 0.56, 1.);
                [
                    day,
                    night,
                    ink(night),
                    tone(seed, 0.143, 0.174),
                    day,
                    tone(seed, 0.62, 0.78),
                    tone(seed, 0.05, 0.09),
                ]
            }
        };
        let primary = if dark { night } else { day };
        let secondary = if dark { night } else { secondary };
        let on_primary = if dark { night_ink } else { ink(day) };
        let soft = if dark { soft_night } else { soft_day };
        Palette {
            is_dark: dark,
            surface_container_lowest: pick(0xffffff, 0x08090d),
            surface: pick(0xfaf8ff, 0x0d0e12),
            surface_container_low: pick(0xf3f3fe, 0x191a20),
            surface_container: pick(0xededf9, 0x1d1e24),
            surface_container_high: pick(0xe7e7f3, 0x2b2c32),
            surface_container_highest: pick(0xe1e2ed, 0x34353c),
            on_surface: pick(0x191b23, 0xf4f4f7),
            on_surface_variant: pick(0x434655, 0xbab9c6),
            outline: pick(0x737686, 0x8d90a0),
            primary,
            on_primary,
            primary_container: action,
            on_primary_container: if action == rgb(0x2563eb) {
                rgb(0xeeefff)
            } else {
                ink(action)
            },
            secondary,
            on_secondary: ink(secondary),
            secondary_container: soft,
            on_secondary_container: pick(0x191b23, 0xeeefff),
            success: rgb(0x34d399),
            success_container: rgb(0x064e3b),
            warning: rgb(0xfbbf24),
            on_warning: rgb(0x451a03),
            error: pick(0xba1a1a, 0xffb4ab),
            error_container: pick(0xffdad6, 0x93000a),
            on_error_container: pick(0x93000a, 0xffdad6),
        }
    }
}

pub const XS: f32 = 4.;
pub const SM: f32 = 8.;
pub const MD: f32 = 12.;
pub const LG: f32 = 16.;
pub const XL: f32 = 24.;
pub const SECTION: f32 = 32.;
pub const WINDOW_SIZE: [f32; 2] = [1280., 800.];
pub const MIN_WINDOW_SIZE: [f32; 2] = [740., 500.];
pub const TOP_BAR: f32 = 56.;
pub const SIDEBAR: f32 = 236.;
pub const RAIL: f32 = 76.;
pub const COLLAPSE_AT: f32 = 900.;
pub const STREAM: f32 = 760.;
pub const STREAM_MAX: f32 = 896.;
pub const R_SM: u8 = 6;
pub const R_CHIP: u8 = 8;
pub const R_CARD: u8 = 12;
pub const R_LG: u8 = 16;
pub const R_XL: u8 = 20;
pub const R_FULL: u8 = 255;
pub const CLEAR: Color32 = Color32::TRANSPARENT;
pub const SCRIM: Color32 = Color32::from_black_alpha(120);
pub const QR_PAPER: Color32 = Color32::WHITE;
pub const QR_INK: Color32 = Color32::BLACK;
pub const CHANGE: f32 = 0.15;
pub const ENTER: f32 = 0.2;
// Use the same easing for each interactive layer, including when reversing mid-hover.
pub fn transition(ctx: &egui::Context, id: egui::Id, to: bool) -> f32 {
    ctx.animate_bool_with_easing(id, to, egui::emath::easing::quadratic_out)
}

pub fn backdrop_animated(
    painter: &egui::Painter,
    rect: Rect,
    p: &Palette,
    time_secs: f64,
    animate: bool,
) {
    let look = active_look();
    super::visual::paint_backdrop(
        painter,
        rect,
        p,
        &look,
        super::visual::BackdropState { time_secs, animate },
    );
}

pub fn semibold() -> egui::FontFamily {
    egui::FontFamily::Name("Geist_600SemiBold".into())
}

#[derive(Clone, Copy)]
pub enum Type {
    HeadlineLg,
    HeadlineMd,
    TitleMd,
    TitleSm,
    BodyMd,
    BodySm,
    LabelLg,
    LabelMd,
    LabelSm,
    MonoSm,
}
impl Type {
    fn spec(self) -> (f32, egui::FontFamily, f32, f32) {
        use egui::FontFamily::{Monospace, Proportional};
        let heading = semibold();
        let label = egui::FontFamily::Name("Geist_500Medium".into());
        let scale = text_scale_factor();
        let (size, family, height, spacing) = match self {
            Self::HeadlineLg => (24., heading, 32., -0.55),
            Self::HeadlineMd => (21., heading, 28., -0.4),
            Self::TitleMd => (16., heading, 24., 0.),
            Self::TitleSm => (14., semibold(), 20., 0.),
            Self::BodyMd => (14., Proportional, 22., 0.),
            Self::BodySm => (12., Proportional, 18., 0.1),
            Self::LabelLg => (14., label, 20., 0.1),
            Self::LabelMd => (12., label, 16., 0.2),
            Self::LabelSm => (12., label, 16., 0.3),
            Self::MonoSm => (12., Monospace, 16., 0.),
        };
        (
            (size * scale).round(),
            family,
            (height * scale).round(),
            spacing,
        )
    }
    pub fn font(self) -> egui::FontId {
        let (size, family, ..) = self.spec();
        egui::FontId::new(size, family)
    }
}
pub trait Typography {
    fn role(self, role: Type) -> Self;
}
impl Typography for egui::RichText {
    fn role(self, role: Type) -> Self {
        let (_, _, height, spacing) = role.spec();
        self.font(role.font())
            .line_height(Some(height))
            .extra_letter_spacing(spacing)
    }
}

pub fn configure_ui(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts.families[&egui::FontFamily::Proportional].clone();
    macro_rules! face {
        ($key:literal,$family:expr) => {{
            let data = include_bytes!(concat!("../../../../assets/fonts/", $key, ".ttf"));
            let mut chain = fallback.clone();
            if data.starts_with(&[0, 1, 0, 0]) {
                fonts
                    .font_data
                    .insert($key.into(), Arc::new(egui::FontData::from_static(data)));
                chain.insert(0, $key.into());
            }
            fonts.families.insert($family, chain);
        }};
    }
    face!("Geist_400Regular", egui::FontFamily::Proportional);
    face!("Geist_500Medium", Type::LabelLg.font().family);
    face!("Geist_600SemiBold", semibold());
    face!("SpaceMono_400Regular", egui::FontFamily::Monospace);
    ctx.set_fonts(fonts);
}

pub fn apply_visuals(ctx: &egui::Context, p: &Palette) {
    ctx.set_theme(if p.is_dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    let mut v = if p.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.surface;
    v.window_fill = p.surface;
    v.faint_bg_color = p.surface_container_low;
    v.extreme_bg_color = p.surface;
    v.text_edit_bg_color = Some(p.surface_container);
    v.override_text_color = Some(p.on_surface);
    v.weak_text_color = Some(p.on_surface_variant);
    v.selection.bg_fill = p.primary_container;
    v.selection.stroke = Stroke::new(2_f32, p.on_primary_container);
    v.hyperlink_color = p.primary;
    v.error_fg_color = p.error;
    v.warn_fg_color = if p.is_dark { p.warning } else { p.on_warning };
    v.window_stroke = Stroke::NONE;
    v.window_shadow = egui::epaint::Shadow::NONE;
    let look = active_look();
    v.popup_shadow = super::visual::soft_shadow(p, look.shadow_strength);
    v.window_corner_radius = CornerRadius::same(look.panel_radius);
    v.window_highlight_topmost = false;
    v.disabled_alpha = 1.; // Disabled controls already have explicit neutral roles.
    v.striped = false;
    v.indent_has_left_vline = false;
    v.resize_corner_size = 0.;
    let w = &mut v.widgets;
    for (widget, bg, fg) in [
        (&mut w.noninteractive, p.surface, p.on_surface),
        (&mut w.inactive, p.surface_container, p.on_surface),
        (&mut w.hovered, p.surface_container_high, p.primary),
        (&mut w.active, p.surface_container_highest, p.primary),
        (&mut w.open, p.surface_container_high, p.primary),
    ] {
        widget.weak_bg_fill = bg;
        widget.bg_fill = bg;
        widget.bg_stroke = Stroke::NONE;
        widget.fg_stroke = Stroke::new(2_f32, fg);
        widget.corner_radius = CornerRadius::same(R_CHIP);
    }
    ctx.style_mut(|style| {
        style.visuals = v;
        style.animation_time = CHANGE;
        style.text_styles = [
            (egui::TextStyle::Body, Type::BodyMd.font()),
            (egui::TextStyle::Button, Type::LabelLg.font()),
            (egui::TextStyle::Small, Type::BodySm.font()),
            (egui::TextStyle::Heading, Type::HeadlineLg.font()),
            (egui::TextStyle::Monospace, Type::MonoSm.font()),
        ]
        .into();
        style.spacing.item_spacing = vec2(SM, SM);
        style.spacing.button_padding = vec2(MD, XS);
        style.spacing.interact_size.y = SECTION;
    });
    ctx.request_repaint();
}

pub fn apply_accessibility(ctx: &egui::Context, p: &Palette, a: &AccessibilityPrefs) {
    TEXT_SCALE_PCT.store(a.text_scale.percent(), Ordering::Relaxed);
    HIGH_CONTRAST.store(a.high_contrast, Ordering::Relaxed);
    GLASS_EFFECTS.store(a.glass_effects, Ordering::Relaxed);

    let motion_speed = if a.reduce_motion { 0.0 } else { 1.0 };
    super::visual::set_motion_speed(motion_speed);

    let outline_stroke = if a.high_contrast {
        Stroke::new(1.5_f32, p.outline)
    } else {
        Stroke::NONE
    };
    ctx.style_mut(|style| {
        style.animation_time = if a.reduce_motion { 0.0 } else { CHANGE };
        style.scroll_animation = if a.reduce_motion || !a.smooth_scrolling {
            egui::style::ScrollAnimation::none()
        } else {
            egui::style::ScrollAnimation::default()
        };
        style.text_styles = [
            (egui::TextStyle::Body, Type::BodyMd.font()),
            (egui::TextStyle::Button, Type::LabelLg.font()),
            (egui::TextStyle::Small, Type::BodySm.font()),
            (egui::TextStyle::Heading, Type::HeadlineLg.font()),
            (egui::TextStyle::Monospace, Type::MonoSm.font()),
        ]
        .into();
        if a.spacious_controls {
            style.spacing.item_spacing = vec2(MD, MD);
            style.spacing.button_padding = vec2(LG, SM);
            style.spacing.interact_size.y = SECTION + SM;
        } else {
            style.spacing.item_spacing = vec2(SM, SM);
            style.spacing.button_padding = vec2(MD, XS);
            style.spacing.interact_size.y = SECTION;
        }
        style.visuals.window_stroke = outline_stroke;
        style.visuals.override_text_color = Some(if a.high_contrast {
            if p.is_dark {
                Color32::WHITE
            } else {
                Color32::BLACK
            }
        } else {
            p.on_surface
        });
        let w = &mut style.visuals.widgets;
        w.inactive.bg_stroke = outline_stroke;
        w.hovered.bg_stroke = outline_stroke;
        w.active.bg_stroke = outline_stroke;
        w.open.bg_stroke = outline_stroke;
    });
    ctx.request_repaint();
}
pub use super::icons::{IconKind, paint_icon};

/// Paints MeldHop's connected-M emblem at crisp vector quality inside `rect`.
pub fn paint_brand_mark(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(
        rect,
        CornerRadius::same((rect.width() * 0.24) as u8),
        Color32::from_rgb(37, 99, 235),
    );
    let l = rect.left() + rect.width() * 0.25;
    let r = rect.right() - rect.width() * 0.25;
    let cx = rect.center().x;
    let top = rect.top() + rect.height() * 0.30;
    let mid = rect.top() + rect.height() * 0.58;
    let bot = rect.bottom() - rect.height() * 0.28;
    let w = (rect.width() * 0.105).max(1.8);

    // Right connected arc
    painter.line_segment(
        [pos2(cx, mid), pos2(r, top)],
        Stroke::new(w, Color32::from_rgb(147, 197, 253)),
    );
    painter.line_segment(
        [pos2(r, top), pos2(r, bot)],
        Stroke::new(w, Color32::from_rgb(147, 197, 253)),
    );
    // Left bright arc meeting at center hub
    painter.line_segment([pos2(l, bot), pos2(l, top)], Stroke::new(w, Color32::WHITE));
    painter.line_segment(
        [pos2(l, top), pos2(cx, mid)],
        Stroke::new(w, Color32::WHITE),
    );
    painter.circle_filled(pos2(cx, mid), (w * 0.65).max(1.6), Color32::WHITE);
}

impl Palette {
    pub fn warning_text(&self) -> Color32 {
        if self.is_dark {
            self.warning
        } else {
            self.on_warning
        }
    }
}

pub const TOOLBAR: f32 = 360.;
pub const BUBBLE_MIN: f32 = 140.;
pub const BUBBLE_PROSE_MAX: f32 = 560.;
pub const BUBBLE_WIDE_MAX: f32 = 896.;
pub const QR_SIDE: f32 = 320.;
pub const QR_MAX: f32 = 420.;

// Native control bounds and preview constraints, in logical points.
pub const ICON: f32 = 20.;
pub const ROW: f32 = 40.;
pub const SWITCH: Vec2 = vec2(40., 24.);
pub const INPUT_MIN: f32 = 120.;
pub const SHORT_INPUT: f32 = 160.;
pub const FIELD: f32 = 280.;
pub const PANE_MIN: f32 = 180.;
pub const PANE_MAX: f32 = 228.;
pub const TILE_MIN: f32 = 140.;
pub const TILE: f32 = 184.;
pub const THUMB_HEIGHT: f32 = 180.;
pub const PROGRESS_WIDTH: f32 = 140.;
pub const PREVIEW_WIDTH: f32 = 260.;
pub const PREVIEW_MIN: f32 = 200.;
pub const DIALOG: f32 = 520.;
pub const SMALL_DIALOG: f32 = 340.;
pub const SHEET: f32 = 420.;
pub const REMOTE_PREVIEW: Vec2 = vec2(300., 380.);
pub const TOUCHPAD: f32 = 190.;
pub const FOCUS: f32 = 2.;
pub const HEX_WIDTH: f32 = 112.;

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32, threshold: f64) {
        let a = luminance(a) + 0.05;
        let b = luminance(b) + 0.05;
        assert!(
            a.max(b) / a.min(b) >= threshold,
            "{a}/{b} failed {threshold}"
        );
    }

    #[test]
    fn accent_roles_pass_aa_and_keep_surfaces_and_status_colors() {
        for input in [
            "", "green", "#00ff00", "#34D399", "10B981", "xyz123", "#123", "+12345", "12345678",
        ] {
            assert!(Accent::parse(input).is_err());
        }
        for dark in [false, true] {
            let base = Accent::Cobalt.palette(dark);
            let custom = ["#8054DB", "ffffff", "000000", "888888", "FFFF00", "0000FF"]
                .map(|s| Accent::parse(s).unwrap());
            for accent in PRESETS.map(|(a, _)| a).into_iter().chain(custom) {
                let p = accent.palette(dark);
                assert_eq!(p, accent.palette(dark));
                assert_eq!(
                    (p.surface, p.success, p.warning, p.error),
                    (base.surface, base.success, base.warning, base.error)
                );
                for tier in [
                    p.surface_container_lowest,
                    p.surface,
                    p.surface_container_low,
                    p.surface_container,
                    p.surface_container_high,
                    p.surface_container_highest,
                ] {
                    for fg in [p.primary, p.secondary, p.on_surface, p.on_surface_variant] {
                        contrast(fg, tier, 4.5);
                    }
                }
                for (fg, bg) in [
                    (p.on_primary, p.primary),
                    (p.on_primary_container, p.primary_container),
                    (p.on_secondary, p.secondary),
                    (p.on_secondary_container, p.secondary_container),
                    (p.on_error_container, p.error_container),
                    (p.warning, p.on_warning),
                    (p.success, p.success_container),
                ] {
                    contrast(fg, bg, 4.5);
                }
                contrast(p.primary_container, p.surface_container, 3.);
            }
        }
    }

    #[test]
    fn saved_themes_survive_reopen_and_invalid_data_falls_back() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let db = storage::open_db(temp.path())?;
        assert_eq!(
            Appearance::load(&db, ThemeMode::System)?,
            Appearance::default()
        );
        let mut prefs = Appearance::load(&db, ThemeMode::Dark)?;
        assert_eq!(prefs.mode, ThemeMode::Dark);
        prefs.accent = Accent::parse("8054db").unwrap();
        for i in 0..5 {
            prefs.set_name(&format!("Theme {i}"), None).unwrap();
        }
        assert!(prefs.set_name("Six", None).is_err());
        assert!(prefs.set_name("Default", Some(1)).is_err());
        prefs.set_name("After hours", Some(0)).unwrap();
        prefs.saved.remove(1);
        prefs.save(&db)?;
        drop(db);
        let db = storage::open_db(temp.path())?;
        assert_eq!(Appearance::load(&db, ThemeMode::System)?, prefs);
        for bad in [
            "garbage",
            r#"{"mode":"light","accent":{"Custom":65280},"saved":[]}"#,
            r#"{"mode":"bad","accent":"Teal","saved":[]}"#,
        ] {
            storage::set_setting(&db, KEY, bad)?;
            assert_eq!(
                Appearance::load(&db, ThemeMode::Dark)?,
                Appearance::default()
            );
        }
        Ok(())
    }

    #[test]
    fn accessibility_prefs_roundtrip_and_defaults() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let db = storage::open_db(temp.path())?;
        let def = AccessibilityPrefs::load(&db)?;
        assert_eq!(def, AccessibilityPrefs::default());
        assert!(def.status_labels_and_shapes);
        assert!(!def.high_contrast);
        assert_eq!(TextScale::Compact.factor(), 0.9);
        assert_eq!(TextScale::Default.factor(), 1.0);
        assert_eq!(TextScale::Large.factor(), 1.15);
        assert_eq!(TextScale::Xl.factor(), 1.3);

        let custom = AccessibilityPrefs {
            text_scale: TextScale::Large,
            high_contrast: true,
            reduce_motion: true,
            smooth_scrolling: false,
            center_search: true,
            pin_mini: false,
            mini_pill: true,
            mini_swipe: true,
            tint_background: false,
            spacious_controls: true,
            always_show_actions: true,
            status_labels_and_shapes: false,
            animated_backgrounds: false,
            glass_effects: false,
            mini_pill_snap: false,
        };
        custom.save(&db)?;
        assert_eq!(AccessibilityPrefs::load(&db)?, custom);

        storage::set_setting(&db, A11Y_KEY, "{not valid json")?;
        assert_eq!(
            AccessibilityPrefs::load(&db)?,
            AccessibilityPrefs::default()
        );
        Ok(())
    }
}
