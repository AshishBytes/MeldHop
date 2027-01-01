use super::visual::frosted_fill;
use super::*;

pub fn surface_card(p: &Palette) -> egui::Frame {
    let look = active_look();
    let stroke = if high_contrast_enabled() {
        Stroke::new(1.5_f32, p.outline)
    } else if look.border_alpha > 0.001 {
        Stroke::new(
            1.0_f32,
            if p.is_dark {
                Color32::from_white_alpha((look.border_alpha * 180.0).clamp(0.0, 255.0) as u8)
            } else {
                Color32::from_black_alpha((look.border_alpha * 110.0).clamp(0.0, 255.0) as u8)
            },
        )
    } else {
        Stroke::NONE
    };
    egui::Frame::new()
        .fill(frosted_fill(
            p.surface_container_low,
            look.card_alpha(p.is_dark),
            p.is_dark,
        ))
        .stroke(stroke)
        .corner_radius(look.card_radius)
        .inner_margin(LG as i8)
}

pub fn elevated_card(p: &Palette) -> egui::Frame {
    let look = active_look();
    let stroke = if high_contrast_enabled() {
        Stroke::new(1.5_f32, p.outline)
    } else if look.border_alpha > 0.001 {
        Stroke::new(
            1.0_f32,
            if p.is_dark {
                Color32::from_white_alpha((look.border_alpha * 220.0).clamp(0.0, 255.0) as u8)
            } else {
                Color32::from_black_alpha((look.border_alpha * 130.0).clamp(0.0, 255.0) as u8)
            },
        )
    } else {
        Stroke::NONE
    };
    egui::Frame::new()
        .fill(frosted_fill(
            p.surface_container,
            (look.card_alpha(p.is_dark) + 0.05).min(1.0),
            p.is_dark,
        ))
        .stroke(stroke)
        .corner_radius(look.card_radius)
        .inner_margin(MD as i8)
}

pub fn header_bar_frame() -> egui::Frame {
    egui::Frame::new().inner_margin(Margin::symmetric(XL as i8, MD as i8))
}

pub fn section_heading(ui: &mut egui::Ui, p: &Palette, title: &str, subtitle: Option<&str>) {
    ui.label(RichText::new(title).role(Type::TitleMd).color(p.on_surface));
    if let Some(sub) = subtitle {
        ui.label(
            RichText::new(sub)
                .role(Type::BodySm)
                .color(p.on_surface_variant),
        );
    }
}

pub fn pill_badge(
    ui: &mut egui::Ui,
    text: &str,
    fill: Color32,
    text_color: Color32,
    dot_color: Option<Color32>,
) {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(R_FULL)
        .inner_margin(Margin::symmetric(SM as i8, XS as i8))
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = LG;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = XS;
                if let Some(dot) = dot_color {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(SM, MD), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), XS, dot);
                }
                ui.label(RichText::new(text).role(Type::LabelMd).color(text_color));
            });
        });
}

fn action(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    enabled: bool,
    colors: (Color32, Color32),
    radius: u8,
) -> egui::Response {
    let (fill, fg) = if enabled {
        colors
    } else {
        (p.surface_container_highest, p.on_surface_variant)
    };
    let text = RichText::new(label).role(Type::LabelLg).color(fg);
    let bg = ui.painter().add(egui::Shape::Noop);
    let response = ui.add_enabled(
        enabled,
        egui::Button::new(text)
            .wrap_mode(egui::TextWrapMode::Extend)
            .fill(CLEAR)
            .stroke(if high_contrast_enabled() {
                Stroke::new(1.5_f32, p.outline)
            } else {
                Stroke::NONE
            })
            .corner_radius(radius),
    );
    let hover = transition(ui.ctx(), response.id.with("hover"), response.hovered());
    let amount = if response.is_pointer_button_down_on() {
        0.16
    } else {
        hover * 0.08
    };
    ui.painter().set(
        bg,
        egui::Shape::rect_filled(response.rect, radius, fill.lerp_to_gamma(fg, amount)),
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(FOCUS),
            radius,
            Stroke::new(FOCUS, p.primary),
            egui::StrokeKind::Outside,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn primary_button(
    ui: &mut egui::Ui,
    p: &Palette,
    enabled: bool,
    label: &str,
) -> egui::Response {
    action(
        ui,
        p,
        label,
        enabled,
        (p.primary_container, p.on_primary_container),
        R_FULL,
    )
}

pub fn soft_button(ui: &mut egui::Ui, p: &Palette, enabled: bool, label: &str) -> egui::Response {
    action(
        ui,
        p,
        label,
        enabled,
        (p.secondary_container, p.on_secondary_container),
        R_CHIP,
    )
}

pub fn secondary_button(ui: &mut egui::Ui, p: &Palette, label: &str) -> egui::Response {
    action(
        ui,
        p,
        label,
        true,
        (p.surface_container, p.on_surface),
        R_CHIP,
    )
}

pub fn danger_button(ui: &mut egui::Ui, p: &Palette, label: &str) -> egui::Response {
    action(
        ui,
        p,
        label,
        true,
        (p.error_container, p.on_error_container),
        R_CHIP,
    )
}

pub fn filter_pill(ui: &mut egui::Ui, p: &Palette, selected: bool, label: &str) -> egui::Response {
    let colors = if selected {
        (p.primary_container, p.on_primary_container)
    } else {
        (p.surface_container, p.on_surface_variant)
    };
    action(ui, p, label, true, colors, R_CHIP)
}

/// Page-level navigation uses an underline, reserving filled buttons for actions.
pub fn page_tab(ui: &mut egui::Ui, p: &Palette, selected: bool, label: &str) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), Type::TitleSm.font(), p.on_surface);
    let size = egui::vec2(galley.size().x + LG, ui.spacing().interact_size.y.max(36.));
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
    });
    let hover = transition(ui.ctx(), resp.id.with("tab_hover"), resp.hovered());
    let active = transition(ui.ctx(), resp.id.with("tab_active"), selected);
    let painter = ui.painter();
    painter.rect_filled(rect, R_CHIP, p.on_surface.gamma_multiply(0.06 * hover));
    painter.galley_with_override_text_color(
        rect.center() - galley.size() * 0.5,
        galley,
        p.on_surface_variant.lerp_to_gamma(p.primary, active),
    );
    if active > 0. {
        let line = egui::Rect::from_center_size(
            rect.center_bottom() - egui::vec2(0., 1.),
            egui::vec2((rect.width() - LG) * active, 2.),
        );
        painter.rect_filled(line, R_FULL, p.primary);
    }
    if resp.has_focus() {
        painter.rect_stroke(
            rect,
            R_CHIP,
            Stroke::new(FOCUS, p.primary),
            egui::StrokeKind::Outside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn icon_button(
    ui: &mut egui::Ui,
    p: &Palette,
    kind: IconKind,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(SECTION), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tooltip)
    });
    let hover = transition(ui.ctx(), response.id.with("icon"), response.hovered());
    let color = if active {
        ui.painter().rect_filled(rect, R_CHIP, p.primary_container);
        p.on_primary_container
    } else {
        ui.painter()
            .rect_filled(rect, R_CHIP, p.on_surface.gamma_multiply(0.1 * hover));
        p.on_surface_variant.lerp_to_gamma(p.on_surface, hover)
    };
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            R_CHIP,
            Stroke::new(FOCUS, p.primary),
            egui::StrokeKind::Outside,
        );
    }
    paint_icon(ui.painter(), rect.shrink(6.), kind, color);
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn toggle_switch(
    ui: &mut egui::Ui,
    p: &Palette,
    value: &mut bool,
    label: &str,
    sublabel: Option<&str>,
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let label_max_w = (total_w - TOP_BAR).max(ROW * 2.);
    let row = ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(label_max_w, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(label_max_w);
                ui.spacing_mut().item_spacing.y = 2.;
                ui.add(
                    egui::Label::new(RichText::new(label).role(Type::TitleSm).color(p.on_surface))
                        .wrap(),
                );
                if let Some(sub) = sublabel {
                    ui.add(
                        egui::Label::new(
                            RichText::new(sub)
                                .role(Type::BodySm)
                                .color(p.on_surface_variant),
                        )
                        .wrap(),
                    );
                }
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (rect, resp) = ui.allocate_exact_size(SWITCH, egui::Sense::click());
            if resp.clicked() {
                *value = !*value;
                changed = true;
            }
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *value, label)
            });
            let progress = transition(ui.ctx(), resp.id.with("switch"), *value);
            let bg = p.outline.lerp_to_gamma(p.primary_container, progress);
            ui.painter().rect_filled(rect, R_FULL, bg);
            if resp.has_focus() {
                ui.painter().rect_stroke(
                    rect.expand(2.),
                    R_FULL,
                    Stroke::new(FOCUS, p.primary),
                    egui::StrokeKind::Outside,
                );
            }
            let offset = rect.height() / 2.;
            let x = egui::lerp(rect.left() + offset..=rect.right() - offset, progress);
            ui.painter().circle_filled(
                egui::pos2(x, rect.center().y),
                SM,
                p.surface.lerp_to_gamma(p.on_primary_container, progress),
            );
            let _ = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        });
    });
    search::mark(ui, label, &row.response);
    changed
}

pub fn attachment_icon(title: &str) -> IconKind {
    match file_type_tag(title, "file") {
        "IMG" => IconKind::Photo,
        "VID" => IconKind::Video,
        _ => IconKind::File,
    }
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

/// Flex the chat stream smoothly with wide windows while preserving comfortable margins.
pub fn stream(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    let avail = ui.available_width();
    let width = (avail - XL * 2.).clamp(STREAM.min(avail), STREAM_MAX).min(avail);
    ui.vertical_centered(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(width, ui.available_height()),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(width);
                body(ui);
            },
        );
    });
}

pub fn send_button(ui: &mut egui::Ui, p: &Palette, enabled: bool) -> egui::Response {
    action_pill(ui, p, IconKind::Send, "Send", enabled)
}

pub fn action_pill(
    ui: &mut egui::Ui,
    p: &Palette,
    kind: IconKind,
    text: &str,
    enabled: bool,
) -> egui::Response {
    let label = ui
        .painter()
        .layout_no_wrap(text.to_owned(), Type::TitleSm.font(), p.on_surface);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(label.size().x + 54., ROW),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, text));
    let hover = transition(ui.ctx(), resp.id.with("send"), enabled && resp.hovered());
    let fg = if enabled {
        p.surface
    } else {
        p.on_surface_variant
    };
    let bg = if enabled {
        p.on_surface.lerp_to_gamma(p.primary, hover * 0.38)
    } else {
        p.surface_container_highest
    };
    ui.painter().rect_filled(rect, R_FULL, bg);
    let center = rect.left_center();
    paint_icon(
        ui.painter(),
        egui::Rect::from_center_size(center + egui::vec2(23., 0.), Vec2::splat(20.)),
        kind,
        fg,
    );
    ui.painter().galley_with_override_text_color(
        center + egui::vec2(38., -label.size().y / 2.),
        label,
        fg,
    );
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.),
            R_FULL,
            Stroke::new(FOCUS, p.primary),
            egui::StrokeKind::Outside,
        );
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}




