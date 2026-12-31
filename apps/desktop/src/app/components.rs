use super::*;

pub fn surface_card(p: &Palette) -> egui::Frame {
    let stroke = if high_contrast_enabled() {
        Stroke::new(1.5_f32, p.outline)
    } else {
        Stroke::NONE
    };
    egui::Frame::new()
        .fill(p.surface_container_low)
        .stroke(stroke)
        .corner_radius(R_CARD)
        .inner_margin(LG as i8)
}

pub fn elevated_card(p: &Palette) -> egui::Frame {
    let stroke = if high_contrast_enabled() {
        Stroke::new(1.5_f32, p.outline)
    } else {
        Stroke::NONE
    };
    egui::Frame::new()
        .fill(p.surface_container)
        .stroke(stroke)
        .corner_radius(R_CARD)
        .inner_margin(MD as i8)
}

pub fn header_bar_frame(p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .inner_margin(Margin::symmetric(XL as i8, MD as i8))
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
    let hover = if fill == p.surface_container || fill == p.surface_container_low {
        p.surface_container_high
    } else {
        fill
    };
    let response = ui
        .scope(|ui| {
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.inactive.weak_bg_fill = fill;
            widgets.hovered.weak_bg_fill = hover;
            widgets.active.weak_bg_fill = hover;
            ui.add_enabled(
                enabled,
                egui::Button::new(text)
                    .wrap_mode(egui::TextWrapMode::Extend)
                    .stroke(if high_contrast_enabled() {
                        Stroke::new(1.5_f32, p.outline)
                    } else {
                        Stroke::NONE
                    })
                    .corner_radius(radius),
            )
        })
        .inner;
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
    let color = if active || response.has_focus() {
        ui.painter().rect_filled(rect, R_FULL, p.primary_container);
        p.on_primary_container
    } else {
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, R_FULL, p.surface_container_high);
        }
        p.on_surface_variant
    };
    paint_icon(ui.painter(), rect.shrink(XS), kind, color);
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
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(label_max_w, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(label_max_w);
                ui.add(
                    egui::Label::new(RichText::new(label).role(Type::BodyMd).color(p.on_surface))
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
            let progress = ui.ctx().animate_bool_with_time_and_easing(
                resp.id,
                *value,
                CHANGE,
                egui::emath::easing::quadratic_out,
            );
            let bg = if *value {
                p.primary_container
            } else {
                p.outline
            };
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
                if *value {
                    p.on_primary_container
                } else {
                    p.surface
                },
            );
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

/// Center the stream without squeezing it when the sidebar is collapsed.
pub fn stream(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    let width = ui.available_width().min(STREAM);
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
