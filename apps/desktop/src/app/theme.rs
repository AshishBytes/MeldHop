use std::{collections::BTreeMap, path::PathBuf};

use eframe::egui::{self, Color32, CornerRadius, Rect, Stroke, Vec2, pos2, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_setting(val: Option<&str>) -> Self {
        match val {
            Some("light") => Self::Light,
            Some("dark") => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Follow system",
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

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub is_dark: bool,
    pub primary: Color32,
    pub primary_hover: Color32,
    pub accent_text: Color32,
    pub bg: Color32,
    pub surface: Color32,
    pub elevated: Color32,
    pub pill: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub soft_primary_bg: Color32,
    pub soft_primary_border: Color32,
    pub soft_primary_hover: Color32,
    pub bubble_in_bg: Color32,
    pub bubble_in_border: Color32,
    pub bubble_out_bg: Color32,
    pub bubble_out_border: Color32,
    pub success: Color32,
    pub success_bg: Color32,
    pub success_border: Color32,
    pub warning: Color32,
    pub warning_bg: Color32,
    pub warning_border: Color32,
    pub error: Color32,
    pub error_bg: Color32,
    pub error_border: Color32,
    pub disabled_bg: Color32,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            is_dark: false,
            primary: Color32::from_rgb(37, 99, 235), // #2563EB
            primary_hover: Color32::from_rgb(29, 78, 216), // #1D4ED8
            accent_text: Color32::from_rgb(37, 99, 235), // #2563EB
            bg: Color32::from_rgb(248, 250, 252),    // #F8FAFC
            surface: Color32::from_rgb(255, 255, 255), // #FFFFFF
            elevated: Color32::from_rgb(241, 245, 249), // #F1F5F9
            pill: Color32::from_rgb(241, 245, 249),  // #F1F5F9
            text_primary: Color32::from_rgb(15, 23, 42), // #0F172A
            text_secondary: Color32::from_rgb(100, 116, 139), // #64748B
            text_muted: Color32::from_rgb(100, 116, 139), // #64748B
            border: Color32::from_rgb(226, 232, 240), // #E2E8F0
            border_strong: Color32::from_rgb(203, 213, 225), // #CBD5E1
            soft_primary_bg: Color32::from_rgb(239, 246, 255), // #EFF6FF
            soft_primary_border: Color32::from_rgb(191, 219, 254), // #BFDBFE
            soft_primary_hover: Color32::from_rgb(219, 234, 254), // #DBEAFE
            bubble_in_bg: Color32::from_rgb(255, 255, 255), // #FFFFFF
            bubble_in_border: Color32::from_rgb(226, 232, 240), // #E2E8F0
            bubble_out_bg: Color32::from_rgb(239, 246, 255), // #EFF6FF
            bubble_out_border: Color32::from_rgb(191, 219, 254), // #BFDBFE
            success: Color32::from_rgb(21, 128, 61), // #15803D
            success_bg: Color32::from_rgb(240, 253, 244), // #F0FDF4
            success_border: Color32::from_rgb(187, 247, 208), // #BBF7D0
            warning: Color32::from_rgb(180, 83, 9),  // #B45309
            warning_bg: Color32::from_rgb(255, 251, 235), // #FFFBEB
            warning_border: Color32::from_rgb(253, 230, 138), // #FDE68A
            error: Color32::from_rgb(220, 38, 38),   // #DC2626
            error_bg: Color32::from_rgb(254, 242, 242), // #FEF2F2
            error_border: Color32::from_rgb(254, 202, 202), // #FECACA
            disabled_bg: Color32::from_rgb(226, 232, 240),
        }
    }

    pub fn dark() -> Self {
        Self {
            is_dark: true,
            primary: Color32::from_rgb(37, 99, 235), // #2563EB
            primary_hover: Color32::from_rgb(59, 130, 246), // #3B82F6
            accent_text: Color32::from_rgb(96, 165, 250), // #60A5FA
            bg: Color32::from_rgb(11, 17, 32),       // #0B1120
            surface: Color32::from_rgb(17, 24, 39),  // #111827
            elevated: Color32::from_rgb(30, 41, 59), // #1E293B
            pill: Color32::from_rgb(30, 41, 59),     // #1E293B
            text_primary: Color32::from_rgb(248, 250, 252), // #F8FAFC
            text_secondary: Color32::from_rgb(148, 163, 184), // #94A3B8
            text_muted: Color32::from_rgb(148, 163, 184), // #94A3B8
            border: Color32::from_rgb(30, 41, 59),   // #1E293B
            border_strong: Color32::from_rgb(51, 65, 85), // #334155
            soft_primary_bg: Color32::from_rgb(23, 37, 84), // #172554
            soft_primary_border: Color32::from_rgb(30, 64, 175), // #1E40AF
            soft_primary_hover: Color32::from_rgb(30, 58, 138), // #1E3A8A
            bubble_in_bg: Color32::from_rgb(17, 24, 39), // #111827
            bubble_in_border: Color32::from_rgb(30, 41, 59), // #1E293B
            bubble_out_bg: Color32::from_rgb(23, 37, 84), // #172554
            bubble_out_border: Color32::from_rgb(30, 64, 175), // #1E40AF
            success: Color32::from_rgb(74, 222, 128),
            success_bg: Color32::from_rgb(6, 44, 30),
            success_border: Color32::from_rgb(21, 128, 61),
            warning: Color32::from_rgb(251, 191, 36),
            warning_bg: Color32::from_rgb(56, 36, 9),
            warning_border: Color32::from_rgb(180, 83, 9),
            error: Color32::from_rgb(248, 113, 113),
            error_bg: Color32::from_rgb(62, 20, 24),
            error_border: Color32::from_rgb(185, 28, 28),
            disabled_bg: Color32::from_rgb(30, 41, 59),
        }
    }

    pub fn resolve(mode: ThemeMode) -> Self {
        if mode.is_dark() {
            Self::dark()
        } else {
            Self::light()
        }
    }
}

pub fn semibold() -> egui::FontFamily {
    egui::FontFamily::Name("semibold".into())
}

pub fn configure_ui(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let windows = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Fonts");
    let mut bold = fonts.families[&egui::FontFamily::Proportional].clone();
    for (file, key) in [
        ("segoeui.ttf", "Segoe UI"),
        ("seguisb.ttf", "Segoe UI Semibold"),
        ("seguisym.ttf", "Segoe UI Symbol"),
    ] {
        if let Ok(data) = std::fs::read(windows.join(file)) {
            fonts.font_data.insert(
                key.into(),
                std::sync::Arc::new(egui::FontData::from_owned(data)),
            );
            match file {
                "segoeui.ttf" => {
                    fonts
                        .families
                        .get_mut(&egui::FontFamily::Proportional)
                        .unwrap()
                        .insert(0, key.into());
                }
                "seguisb.ttf" => {
                    bold.insert(0, key.into());
                }
                _ => {
                    let prop = fonts
                        .families
                        .get_mut(&egui::FontFamily::Proportional)
                        .unwrap();
                    prop.insert(1.min(prop.len()), key.into());
                    bold.insert(1.min(bold.len()), key.into());
                }
            }
        }
    }
    fonts.families.insert(semibold(), bold);
    ctx.set_fonts(fonts);
    apply_visuals(ctx, &Palette::light());
}

pub fn apply_visuals(ctx: &egui::Context, p: &Palette) {
    ctx.set_theme(if p.is_dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    let mut visuals = if p.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.surface;
    visuals.faint_bg_color = p.elevated;
    visuals.extreme_bg_color = p.surface;
    visuals.override_text_color = Some(p.text_primary);
    visuals.weak_text_color = Some(p.text_muted);
    visuals.selection.bg_fill = p.primary;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_corner_radius = CornerRadius::same(14);

    visuals.widgets.noninteractive.weak_bg_fill = p.surface;
    visuals.widgets.noninteractive.bg_fill = p.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);

    visuals.widgets.inactive.weak_bg_fill = p.pill;
    visuals.widgets.inactive.bg_fill = p.pill;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(10);

    visuals.widgets.hovered.weak_bg_fill = p.soft_primary_bg;
    visuals.widgets.hovered.bg_fill = p.soft_primary_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.soft_primary_border);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, p.accent_text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(10);

    visuals.widgets.active.weak_bg_fill = p.soft_primary_hover;
    visuals.widgets.active.bg_fill = p.soft_primary_hover;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.primary);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, p.primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(10);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    let mut map = BTreeMap::new();
    map.insert(egui::TextStyle::Body, egui::FontId::proportional(13.5));
    map.insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
    map.insert(egui::TextStyle::Small, egui::FontId::proportional(11.5));
    map.insert(egui::TextStyle::Heading, egui::FontId::proportional(18.0));
    map.insert(egui::TextStyle::Monospace, egui::FontId::monospace(12.5));
    style.text_styles = map;
    style.spacing.item_spacing = vec2(8.0, 6.0);
    style.spacing.button_padding = vec2(11.0, 6.0);
    style.spacing.interact_size.y = 32.0;
    ctx.set_style(style);
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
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
    Send,
    Pin,
    Bookmark,
    Phone,
    Desktop,
    Grid,
    List,
    Star,
    Refresh,
    Folder,
    File,
    Download,
    Check,
    ChevronLeft,
    ChevronRight,
    Disconnect,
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
        IconKind::Devices | IconKind::Phone => {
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
        IconKind::Desktop => {
            let screen = Rect::from_center_size(c + vec2(0.0, -s * 0.1), vec2(s * 1.5, s * 1.05));
            painter.rect_stroke(screen, CornerRadius::same(2), st, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    pos2(c.x - s * 0.4, c.y + s * 0.64),
                    pos2(c.x + s * 0.4, c.y + s * 0.64),
                ],
                st,
            );
            painter.line_segment([pos2(c.x, c.y + s * 0.43), pos2(c.x, c.y + s * 0.64)], st);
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
        IconKind::Send => {
            let left = pos2(c.x - s * 0.58, c.y);
            let tip = pos2(c.x + s * 0.62, c.y);
            painter.line_segment([left, tip], st);
            painter.line_segment([pos2(c.x + s * 0.16, c.y - s * 0.44), tip], st);
            painter.line_segment([pos2(c.x + s * 0.16, c.y + s * 0.44), tip], st);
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
        IconKind::Star => {
            painter.circle_stroke(c, s * 0.56, st);
            painter.circle_filled(c, s * 0.2, color);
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
        IconKind::Download => {
            painter.line_segment([pos2(c.x, c.y - s * 0.55), pos2(c.x, c.y + s * 0.3)], st);
            painter.line_segment([pos2(c.x - s * 0.34, c.y), pos2(c.x, c.y + s * 0.34)], st);
            painter.line_segment([pos2(c.x + s * 0.34, c.y), pos2(c.x, c.y + s * 0.34)], st);
            painter.line_segment(
                [
                    pos2(c.x - s * 0.5, c.y + s * 0.62),
                    pos2(c.x + s * 0.5, c.y + s * 0.62),
                ],
                st,
            );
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
        IconKind::Disconnect => {
            painter.line_segment(
                [
                    pos2(c.x - s * 0.44, c.y - s * 0.44),
                    pos2(c.x + s * 0.44, c.y + s * 0.44),
                ],
                st,
            );
            painter.line_segment(
                [
                    pos2(c.x + s * 0.44, c.y - s * 0.44),
                    pos2(c.x - s * 0.44, c.y + s * 0.44),
                ],
                st,
            );
        }
    }
}
