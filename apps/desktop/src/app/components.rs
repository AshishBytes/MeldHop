use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};

use super::theme::{IconKind, Palette, paint_icon, semibold};

pub fn surface_card(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
}

pub fn elevated_card(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.elevated)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
}

pub fn header_bar_frame(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .inner_margin(Margin::symmetric(20, 10))
}

pub fn draw_bottom_border(ui: &egui::Ui, p: &Palette) {
    let rect = ui.min_rect();
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0_f32, p.border),
    );
}

pub fn section_heading(ui: &mut egui::Ui, p: &Palette, title: &str, subtitle: Option<&str>) {
    ui.add(
        egui::Label::new(
            RichText::new(title)
                .size(14.5)
                .color(p.text_primary)
                .family(semibold())
                .strong(),
        )
        .wrap(),
    );
    if let Some(sub) = subtitle {
        ui.add(egui::Label::new(RichText::new(sub).size(12.0).color(p.text_secondary)).wrap());
    }
}

pub fn pill_badge(
    ui: &mut egui::Ui,
    text: &str,
    fill: Color32,
    border: Color32,
    text_color: Color32,
    dot_color: Option<Color32>,
) {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(99))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if let Some(dot) = dot_color {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(7.0, 12.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.5, dot);
                }
                ui.label(
                    RichText::new(text)
                        .size(11.5)
                        .color(text_color)
                        .family(semibold()),
                );
            });
        });
}

#[allow(clippy::too_many_arguments)]
pub fn button_with_colors(
    ui: &mut egui::Ui,
    enabled: bool,
    label: &str,
    font_size: f32,
    strong: bool,
    fill: Color32,
    hover_fill: Color32,
    stroke: Stroke,
    text_color: Color32,
    radius: u8,
    min_size: egui::Vec2,
    p: &Palette,
) -> egui::Response {
    let text = if strong {
        RichText::new(label)
            .size(font_size)
            .color(if enabled { text_color } else { p.text_muted })
            .family(semibold())
            .strong()
    } else {
        RichText::new(label)
            .size(font_size)
            .color(if enabled { text_color } else { p.text_muted })
    };
    let mut style = (**ui.style()).clone();
    style.visuals.widgets.inactive.weak_bg_fill = if enabled { fill } else { p.disabled_bg };
    style.visuals.widgets.inactive.bg_fill = if enabled { fill } else { p.disabled_bg };
    style.visuals.widgets.inactive.bg_stroke = stroke;
    style.visuals.widgets.hovered.weak_bg_fill = hover_fill;
    style.visuals.widgets.hovered.bg_fill = hover_fill;
    style.visuals.widgets.hovered.bg_stroke = stroke;
    style.visuals.widgets.active.weak_bg_fill = hover_fill;
    style.visuals.widgets.active.bg_fill = hover_fill;
    style.visuals.widgets.active.bg_stroke = stroke;
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    ui.scope(|ui| {
        ui.set_style(style);
        let response = ui.add_enabled(
            enabled,
            egui::Button::new(text)
                .min_size(min_size)
                .wrap_mode(egui::TextWrapMode::Extend)
                .corner_radius(CornerRadius::same(radius)),
        );
        if enabled {
            response.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            response
        }
    })
    .inner
}

pub fn primary_button(
    ui: &mut egui::Ui,
    p: &Palette,
    enabled: bool,
    label: &str,
) -> egui::Response {
    button_with_colors(
        ui,
        enabled,
        label,
        13.0,
        true,
        p.primary,
        p.primary_hover,
        Stroke::NONE,
        Color32::WHITE,
        8,
        egui::vec2(0.0, 32.0),
        p,
    )
}

pub fn soft_button(ui: &mut egui::Ui, p: &Palette, enabled: bool, label: &str) -> egui::Response {
    button_with_colors(
        ui,
        enabled,
        label,
        12.5,
        true,
        p.soft_primary_bg,
        p.soft_primary_hover,
        Stroke::new(1.0_f32, p.soft_primary_border),
        p.accent_text,
        8,
        egui::vec2(0.0, 30.0),
        p,
    )
}

pub fn secondary_button(ui: &mut egui::Ui, p: &Palette, label: &str) -> egui::Response {
    button_with_colors(
        ui,
        true,
        label,
        12.5,
        false,
        p.pill,
        p.elevated,
        Stroke::new(1.0_f32, p.border),
        p.text_primary,
        8,
        egui::vec2(0.0, 30.0),
        p,
    )
}

pub fn danger_button(ui: &mut egui::Ui, p: &Palette, label: &str) -> egui::Response {
    button_with_colors(
        ui,
        true,
        label,
        12.5,
        true,
        p.error_bg,
        p.error_bg,
        Stroke::new(1.0_f32, p.error_border),
        p.error,
        8,
        egui::vec2(0.0, 30.0),
        p,
    )
}

pub fn filter_pill(ui: &mut egui::Ui, p: &Palette, selected: bool, label: &str) -> egui::Response {
    let (fill, border, fg) = if selected {
        (
            p.soft_primary_bg,
            Stroke::new(1.0_f32, p.soft_primary_border),
            p.accent_text,
        )
    } else {
        (
            Color32::TRANSPARENT,
            Stroke::new(1.0_f32, p.border),
            p.text_secondary,
        )
    };
    button_with_colors(
        ui,
        true,
        label,
        12.0,
        selected,
        fill,
        p.pill,
        border,
        fg,
        99,
        egui::vec2(0.0, 26.0),
        p,
    )
}

pub fn icon_button(
    ui: &mut egui::Ui,
    p: &Palette,
    kind: IconKind,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::click());
    let bg = if active {
        p.soft_primary_bg
    } else if response.hovered() {
        p.elevated
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if response.has_focus() {
        Stroke::new(1.5_f32, p.primary)
    } else if active {
        Stroke::new(1.0_f32, p.soft_primary_border)
    } else {
        Stroke::NONE
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        bg,
        stroke,
        egui::StrokeKind::Inside,
    );
    let icon_color = if active {
        p.accent_text
    } else {
        p.text_secondary
    };
    paint_icon(ui.painter(), rect.shrink(7.0), kind, icon_color);
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Clean Fluent-style toggle switch replacing stacked checkbox clutter.
pub fn toggle_switch(
    ui: &mut egui::Ui,
    p: &Palette,
    value: &mut bool,
    label: &str,
    sublabel: Option<&str>,
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let label_max_w = (total_w - 52.0).max(80.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(label_max_w, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(label_max_w);
                ui.add(
                    egui::Label::new(RichText::new(label).size(13.0).color(p.text_primary)).wrap(),
                );
                if let Some(sub) = sublabel {
                    ui.add(
                        egui::Label::new(RichText::new(sub).size(11.5).color(p.text_secondary))
                            .wrap(),
                    );
                }
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(38.0, 22.0), egui::Sense::click());
            if resp.clicked() {
                *value = !*value;
                changed = true;
            }
            let bg = if *value { p.primary } else { p.border_strong };
            ui.painter().rect_filled(rect, CornerRadius::same(11), bg);
            if resp.has_focus() {
                ui.painter().rect_stroke(
                    rect.expand(1.5),
                    CornerRadius::same(12),
                    Stroke::new(1.5_f32, p.primary),
                    egui::StrokeKind::Outside,
                );
            }
            let knob_x = if *value {
                rect.right() - 11.0
            } else {
                rect.left() + 11.0
            };
            ui.painter()
                .circle_filled(egui::pos2(knob_x, rect.center().y), 8.0, Color32::WHITE);
            let _ = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        });
    });
    changed
}

pub fn file_type_tag(title: &str, kind: &str) -> &'static str {
    if kind == "clipboard" {
        return "CLIP";
    }
    if kind == "download" {
        return "DL";
    }
    if kind != "file" {
        let lower = title.trim().to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            return "LINK";
        }
        return "NOTE";
    }
    let ext = std::path::Path::new(title)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "heic" | "bmp" => "IMG",
        "pdf" => "PDF",
        "doc" | "docx" => "DOC",
        "txt" | "md" | "rtf" => "TXT",
        "xls" | "xlsx" | "csv" => "XLS",
        "mp4" | "mkv" | "mov" | "webm" | "avi" => "VID",
        "zip" | "7z" | "tar" | "gz" | "rar" => "ZIP",
        _ => "FILE",
    }
}

pub fn format_time_short(arrived: &str) -> String {
    if let Some(time) = arrived.split(' ').nth(1) {
        let parts: Vec<&str> = time.split(':').collect();
        if parts.len() >= 2
            && let (Ok(h), Ok(m)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>())
        {
            let (suffix, h12) = match h {
                0 => ("AM", 12),
                1..=11 => ("AM", h),
                12 => ("PM", 12),
                _ => ("PM", h - 12),
            };
            return format!("{h12}:{m:02} {suffix}");
        }
    }
    arrived.to_string()
}
