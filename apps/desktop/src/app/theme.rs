use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use eframe::egui::{self, Color32, CornerRadius, Rect, Stroke, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

use crate::storage;

static TEXT_SCALE_PCT: AtomicU32 = AtomicU32::new(100);
static HIGH_CONTRAST: AtomicBool = AtomicBool::new(false);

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
    pub spacious_controls: bool,
    pub always_show_actions: bool,
    pub status_labels_and_shapes: bool,
}

impl Default for AccessibilityPrefs {
    fn default() -> Self {
        Self {
            text_scale: TextScale::Default,
            high_contrast: false,
            reduce_motion: false,
            spacious_controls: false,
            always_show_actions: false,
            status_labels_and_shapes: true,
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
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Appearance {
    pub mode: ThemeMode,
    pub accent: Accent,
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
                let _ = checked.set_name(&t.name, None);
            }
        }
        prefs.saved = checked.saved;
        Ok(prefs)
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
            surface_container_lowest: pick(0xffffff, 0x0c0e16),
            surface: pick(0xfaf8ff, 0x11131b),
            surface_container_low: pick(0xf3f3fe, 0x191b23),
            surface_container: pick(0xededf9, 0x1d1f27),
            surface_container_high: pick(0xe7e7f3, 0x282a32),
            surface_container_highest: pick(0xe1e2ed, 0x32343d),
            on_surface: pick(0x191b23, 0xe1e2ed),
            on_surface_variant: pick(0x434655, 0xc3c6d7),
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
pub const TOP_BAR: f32 = 48.;
pub const SIDEBAR: f32 = 220.;
pub const RAIL: f32 = 64.;
pub const COLLAPSE_AT: f32 = 900.;
pub const STREAM: f32 = 760.;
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
pub const CHANGE: f32 = 0.1;
pub const ENTER: f32 = 0.2;
pub const EXIT: f32 = 0.15;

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
        use egui::FontFamily::*;
        let heading = Name("SpaceGrotesk_600SemiBold".into());
        let label = Name("Geist_500Medium".into());
        let scale = text_scale_factor();
        let (size, family, height, spacing) = match self {
            Self::HeadlineLg => (24., heading, 32., -0.25),
            Self::HeadlineMd => (20., heading, 28., -0.15),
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
    face!("SpaceGrotesk_600SemiBold", Type::HeadlineLg.font().family);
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
    v.popup_shadow = egui::epaint::Shadow::NONE;
    v.window_corner_radius = CornerRadius::same(R_LG);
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
    let outline_stroke = if a.high_contrast {
        Stroke::new(1.5_f32, p.outline)
    } else {
        Stroke::NONE
    };
    ctx.style_mut(|style| {
        style.animation_time = if a.reduce_motion { 0.0 } else { CHANGE };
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
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Workspace,
    Files,
    Remote,
    Devices,
    Settings,
    Search,
    Filter,
    Plus,
    Clipboard,
    Pin,
    Bookmark,
    Grid,
    List,
    Refresh,
    Folder,
    File,
    Check,
    ChevronLeft,
    ChevronRight,
}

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

pub fn paint_icon(painter: &egui::Painter, rect: Rect, kind: IconKind, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    let st = Stroke::new((rect.width() * 0.095).clamp(1.4, 2.0), color);

    match kind {
        IconKind::Workspace => {
            let box_rect =
                Rect::from_center_size(c + vec2(0.0, -s * 0.05), vec2(s * 1.45, s * 1.15));
            painter.rect_stroke(
                box_rect,
                CornerRadius::same(3),
                st,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.38, c.y - s * 0.14),
                    pos2(c.x + s * 0.38, c.y - s * 0.14),
                ],
                st,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.38, c.y + s * 0.16),
                    pos2(c.x + s * 0.18, c.y + s * 0.16),
                ],
                st,
            );
        }
        IconKind::Files | IconKind::Folder => {
            let body = Rect::from_min_max(
                pos2(c.x - s * 0.72, c.y - s * 0.42),
                pos2(c.x + s * 0.72, c.y + s * 0.58),
            );
            painter.rect_stroke(body, CornerRadius::same(2), st, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    pos2(c.x - s * 0.70, c.y - s * 0.42),
                    pos2(c.x - s * 0.46, c.y - s * 0.62),
                ],
                st,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.46, c.y - s * 0.62),
                    pos2(c.x - s * 0.04, c.y - s * 0.62),
                ],
                st,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.04, c.y - s * 0.62),
                    pos2(c.x + s * 0.12, c.y - s * 0.42),
                ],
                st,
            );
        }
        IconKind::Remote => {
            let pad = Rect::from_center_size(c, vec2(s * 1.5, s * 1.15));
            painter.rect_stroke(pad, CornerRadius::same(3), st, egui::StrokeKind::Inside);
            painter.circle_stroke(pos2(c.x - s * 0.3, c.y - s * 0.05), s * 0.2, st);
            painter.circle_filled(pos2(c.x + s * 0.34, c.y - s * 0.18), 1.6, color);
            painter.circle_filled(pos2(c.x + s * 0.34, c.y + s * 0.16), 1.6, color);
        }
        IconKind::Devices => {
            let phone = Rect::from_center_size(c, vec2(s * 0.95, s * 1.52));
            painter.rect_stroke(phone, CornerRadius::same(3), st, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    pos2(c.x - s * 0.18, c.y + s * 0.48),
                    pos2(c.x + s * 0.18, c.y + s * 0.48),
                ],
                st,
            );
        }
        IconKind::Settings => {
            painter.circle_stroke(c, s * 0.36, st);
            for i in 0..6 {
                let a = (i as f32) * std::f32::consts::TAU / 6.0;
                let dir = Vec2::angled(a);
                painter.line_segment([c + dir * (s * 0.52), c + dir * (s * 0.74)], st);
            }
        }
        IconKind::Search => {
            let o = c - vec2(s * 0.12, s * 0.12);
            painter.circle_stroke(o, s * 0.45, st);
            painter.line_segment(
                [o + vec2(s * 0.33, s * 0.33), c + vec2(s * 0.66, s * 0.66)],
                st,
            );
        }
        IconKind::Filter => {
            for (y_off, w) in [(-0.42, 0.72), (0.0, 0.48), (0.42, 0.24)] {
                painter.line_segment(
                    [
                        pos2(c.x - s * w, c.y + s * y_off),
                        pos2(c.x + s * w, c.y + s * y_off),
                    ],
                    st,
                );
            }
        }
        IconKind::Plus => {
            painter.line_segment([pos2(c.x - s * 0.58, c.y), pos2(c.x + s * 0.58, c.y)], st);
            painter.line_segment([pos2(c.x, c.y - s * 0.58), pos2(c.x, c.y + s * 0.58)], st);
        }
        IconKind::Clipboard => {
            let board = Rect::from_center_size(c + vec2(0.0, s * 0.08), vec2(s * 1.1, s * 1.32));
            painter.rect_stroke(board, CornerRadius::same(2), st, egui::StrokeKind::Inside);
            let clip = Rect::from_center_size(c - vec2(0.0, s * 0.55), vec2(s * 0.56, s * 0.24));
            painter.rect_stroke(clip, CornerRadius::same(1), st, egui::StrokeKind::Inside);
        }
        IconKind::Pin => {
            painter.circle_stroke(pos2(c.x, c.y - s * 0.28), s * 0.3, st);
            painter.line_segment([pos2(c.x, c.y + s * 0.04), pos2(c.x, c.y + s * 0.68)], st);
        }
        IconKind::Bookmark => {
            let pts = vec![
                pos2(c.x - s * 0.44, c.y - s * 0.6),
                pos2(c.x + s * 0.44, c.y - s * 0.6),
                pos2(c.x + s * 0.44, c.y + s * 0.64),
                pos2(c.x, c.y + s * 0.24),
                pos2(c.x - s * 0.44, c.y + s * 0.64),
                pos2(c.x - s * 0.44, c.y - s * 0.6),
            ];
            painter.line(pts, st);
        }
        IconKind::Grid => {
            for (dx, dy) in [(-0.34, -0.34), (0.34, -0.34), (-0.34, 0.34), (0.34, 0.34)] {
                let r = Rect::from_center_size(c + vec2(s * dx, s * dy), vec2(s * 0.48, s * 0.48));
                painter.rect_stroke(r, CornerRadius::same(1), st, egui::StrokeKind::Inside);
            }
        }
        IconKind::List => {
            for y_off in [-0.42, 0.0, 0.42] {
                painter.line_segment(
                    [
                        pos2(c.x - s * 0.62, c.y + s * y_off),
                        pos2(c.x + s * 0.62, c.y + s * y_off),
                    ],
                    st,
                );
            }
        }
        IconKind::Refresh => {
            painter.circle_stroke(c, s * 0.52, st);
            painter.line_segment(
                [
                    pos2(c.x + s * 0.24, c.y - s * 0.56),
                    pos2(c.x + s * 0.58, c.y - s * 0.28),
                ],
                st,
            );
        }
        IconKind::File => {
            let sheet = Rect::from_center_size(c, vec2(s * 1.04, s * 1.38));
            painter.rect_stroke(sheet, CornerRadius::same(2), st, egui::StrokeKind::Inside);
        }
        IconKind::Check => {
            painter.line_segment(
                [
                    pos2(c.x - s * 0.5, c.y + s * 0.05),
                    pos2(c.x - s * 0.14, c.y + s * 0.42),
                ],
                st,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.14, c.y + s * 0.42),
                    pos2(c.x + s * 0.54, c.y - s * 0.38),
                ],
                st,
            );
        }
        IconKind::ChevronLeft => {
            painter.line_segment(
                [
                    pos2(c.x + s * 0.22, c.y - s * 0.48),
                    pos2(c.x - s * 0.28, c.y),
                ],
                st,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.28, c.y),
                    pos2(c.x + s * 0.22, c.y + s * 0.48),
                ],
                st,
            );
        }
        IconKind::ChevronRight => {
            painter.line_segment(
                [
                    pos2(c.x - s * 0.22, c.y - s * 0.48),
                    pos2(c.x + s * 0.28, c.y),
                ],
                st,
            );
            painter.line_segment(
                [
                    pos2(c.x + s * 0.28, c.y),
                    pos2(c.x - s * 0.22, c.y + s * 0.48),
                ],
                st,
            );
        }
    }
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
pub const BUBBLE_MIN: f32 = 176.;
pub const BUBBLE_WIDTH: f32 = 560.;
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
            spacious_controls: true,
            always_show_actions: true,
            status_labels_and_shapes: false,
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
