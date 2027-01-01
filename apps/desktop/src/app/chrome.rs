//! Undecorated Windows frame. Keep the caption hit targets independent of
//! font metrics, page layout, the sidebar animation and the OS resize strip.
use super::*;
use egui::{Rect, ViewportCommand as Cmd, vec2};

const BUTTON: f32 = 32.;
const HEIGHT: f32 = 31.;
const CLUSTER: f32 = BUTTON * 3. + 44.;

#[derive(Clone, Copy, PartialEq)]
enum Caption {
    Mini,
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Caption {
    fn label(self) -> &'static str {
        match self {
            Self::Mini => "Mini window (Ctrl+M)",
            Self::Minimize => "Minimize",
            Self::Maximize => "Maximize",
            Self::Restore => "Restore",
            Self::Close => "Close",
        }
    }

    fn draw(self, p: &egui::Painter, rect: Rect, fg: Color32) {
        let d = p.pixels_per_point();
        let width = d.round().max(1.) / d;
        let align = |v: f32| ((v * d).floor() + 0.5) / d;
        let center = egui::pos2(align(rect.center().x), align(rect.center().y));
        let half = (5. * d).round() / d;
        let square = Rect::from_center_size(center, Vec2::splat(2. * half));
        let stroke = Stroke::new(width, fg);
        match self {
            Self::Mini => paint_icon(
                p,
                Rect::from_center_size(center, Vec2::splat(18.)),
                IconKind::Mini,
                fg,
            ),
            Self::Minimize => {
                p.line_segment([square.left_center(), square.right_center()], stroke);
            }
            Self::Maximize => {
                p.rect_stroke(square, 2, stroke, egui::StrokeKind::Middle);
            }
            Self::Restore => {
                let gap = (2.5 * d).round() / d;
                let front =
                    Rect::from_min_max(square.min + vec2(0., gap), square.max - vec2(gap, 0.));
                p.add(egui::Shape::line(
                    vec![
                        square.left_top() + vec2(gap, 0.),
                        square.right_top(),
                        square.right_bottom() - vec2(0., gap),
                        square.right_bottom() - vec2(gap * 0.48, gap),
                    ],
                    stroke,
                ));
                p.rect_stroke(front, 1, stroke, egui::StrokeKind::Middle);
            }
            Self::Close => {
                p.line_segment([square.left_top(), square.right_bottom()], stroke);
                p.line_segment([square.right_top(), square.left_bottom()], stroke);
            }
        }
    }
}

pub(super) fn drag_region(ui: &mut egui::Ui, rect: Rect, maximized: bool) {
    let drag = ui.interact(
        rect,
        ui.id().with("window_drag"),
        egui::Sense::click_and_drag(),
    );
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(Cmd::StartDrag);
    }
    if drag.double_clicked() {
        ui.ctx().send_viewport_cmd(Cmd::Maximized(!maximized));
    }
}

fn controls(ui: &mut egui::Ui, p: Palette, bounds: Rect, maximized: bool, with_mini: bool) -> bool {
    let look = active_look();
    let tray = Rect::from_min_size(
        bounds.right_top() - vec2(if with_mini { CLUSTER } else { BUTTON * 3. }, 0.),
        vec2(if with_mini { CLUSTER } else { BUTTON * 3. }, HEIGHT),
    );
    ui.painter().rect_filled(
        tray,
        CornerRadius {
            sw: 12,
            ..Default::default()
        },
        visual::frosted_fill(
            if p.is_dark {
                Color32::from_rgb(14, 12, 18)
            } else {
                Color32::WHITE
            },
            look.sidebar_alpha(p.is_dark).clamp(0.45, 0.82),
            p.is_dark,
        ),
    );
    if with_mini {
        ui.painter().vline(
            tray.left() + 42.,
            tray.top() + 8.0..=tray.bottom() - 8.,
            Stroke::new(1_f32, p.outline.gamma_multiply(0.35)),
        );
    }
    for (index, caption) in [
        Caption::Close,
        if maximized {
            Caption::Restore
        } else {
            Caption::Maximize
        },
        Caption::Minimize,
        Caption::Mini,
    ]
    .into_iter()
    .enumerate()
    {
        if caption == Caption::Mini && !with_mini {
            break;
        }
        let rect = if caption == Caption::Mini {
            tray.with_max_x(tray.left() + 41.)
        } else {
            Rect::from_min_size(
                tray.right_top() - vec2(BUTTON * (index + 1) as f32, 0.),
                vec2(BUTTON, HEIGHT),
            )
        };
        if !caption_button(ui, p, rect, caption) {
            continue;
        }
        ui.ctx().send_viewport_cmd(match caption {
            Caption::Mini => return true,
            Caption::Minimize => Cmd::Minimized(true),
            Caption::Maximize => Cmd::Maximized(true),
            Caption::Restore => Cmd::Maximized(false),
            Caption::Close => Cmd::Close,
        });
    }
    false
}

fn caption_button(ui: &mut egui::Ui, p: Palette, rect: Rect, caption: Caption) -> bool {
    let resp = ui.interact(
        rect,
        ui.id().with(("caption", caption as u8)),
        egui::Sense::click(),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, caption.label()));
    let hover = transition(ui.ctx(), resp.id.with("hover"), resp.hovered());
    let pressed = resp.is_pointer_button_down_on();
    let close = caption == Caption::Close;
    let bg = if close {
        rgb(if pressed { 0xc42b36 } else { 0xe81123 }).gamma_multiply(hover)
    } else {
        p.on_surface
            .gamma_multiply(if pressed { 0.2 } else { 0.10 * hover })
    };
    ui.painter().rect_filled(
        rect,
        CornerRadius {
            sw: if caption == Caption::Mini { 12 } else { 0 },
            ..Default::default()
        },
        bg,
    );
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(2.),
            3,
            Stroke::new(FOCUS, p.primary),
            egui::StrokeKind::Inside,
        );
    }
    let fg = p
        .on_surface_variant
        .lerp_to_gamma(if close { Color32::WHITE } else { p.on_surface }, hover);
    caption.draw(ui.painter(), rect, fg);
    resp.on_hover_text(caption.label()).clicked()
}

pub(super) fn mini_controls(
    ui: &mut egui::Ui,
    p: Palette,
    bounds: Rect,
    pinned: bool,
    set_pin: impl FnOnce(bool),
) -> bool {
    let top = bounds.right_top();
    let control = |i: f32| Rect::from_min_size(top - vec2(BUTTON * i, 0.), vec2(BUTTON, HEIGHT));
    let tray = control(4.).with_max_x(top.x);
    ui.painter().rect_filled(
        tray,
        CornerRadius {
            sw: 12,
            ..Default::default()
        },
        if p.is_dark {
            Color32::from_black_alpha(100)
        } else {
            Color32::from_white_alpha(165)
        },
    );
    for (index, caption, cmd) in [
        (1., Caption::Close, Cmd::Close),
        (3., Caption::Minimize, Cmd::Minimized(true)),
    ] {
        if caption_button(ui, p, control(index), caption) {
            ui.ctx().send_viewport_cmd(cmd);
        }
    }
    let mut expand = false;
    for (i, kind, hint) in [
        (2., IconKind::Expand, "Restore full window (Ctrl+M)"),
        (
            4.,
            IconKind::Pin,
            if pinned {
                "Unpin window"
            } else {
                "Keep on top"
            },
        ),
    ] {
        let r = control(i);
        let resp = ui.interact(r, ui.id().with(kind as u8), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, hint));
        let t = transition(ui.ctx(), resp.id.with("hover"), resp.hovered());
        ui.painter()
            .rect_filled(r, 4, p.on_surface.gamma_multiply(0.1 * t));
        if resp.has_focus() {
            ui.painter().rect_stroke(
                r.shrink(2.),
                3,
                Stroke::new(FOCUS, p.primary),
                egui::StrokeKind::Inside,
            );
        }
        let active = kind == IconKind::Pin && pinned;
        paint_icon(
            ui.painter(),
            r.shrink(7.),
            kind,
            if active {
                p.primary
            } else {
                p.on_surface_variant
            },
        );
        if active {
            ui.painter()
                .circle_filled(r.center_bottom() - vec2(0., 4.), 1.5, p.primary);
        }
        if resp.on_hover_text(hint).clicked() {
            if kind == IconKind::Pin {
                set_pin(!pinned);
                break;
            }
            expand = true;
        }
    }
    expand
}

pub(super) fn title_bar(
    ctx: &egui::Context,
    p: Palette,
    app: Option<&mut MeldHopApp>,
    sidebar_width: f32,
) {
    let with_mini = app.is_some();
    let narrow = ctx.viewport_rect().width() < COLLAPSE_AT;
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let screen = ctx.viewport_rect();
    if !maximized
        && let Some(pos) = ctx.pointer_hover_pos()
        && !(pos.x >= screen.right() - CLUSTER && pos.y <= screen.top() + HEIGHT)
        && ctx.memory(|m| m.top_modal_layer().is_none())
    {
        use egui::{CursorIcon as C, ResizeDirection as D};
        let r = ctx.viewport_rect().shrink(XS);
        let edge = match (
            pos.x < r.left(),
            pos.x > r.right(),
            pos.y < r.top(),
            pos.y > r.bottom(),
        ) {
            (true, _, true, _) => Some((D::NorthWest, C::ResizeNwSe)),
            (_, true, true, _) => Some((D::NorthEast, C::ResizeNeSw)),
            (true, _, _, true) => Some((D::SouthWest, C::ResizeNeSw)),
            (_, true, _, true) => Some((D::SouthEast, C::ResizeNwSe)),
            (true, _, _, _) => Some((D::West, C::ResizeHorizontal)),
            (_, true, _, _) => Some((D::East, C::ResizeHorizontal)),
            (_, _, true, _) => Some((D::North, C::ResizeVertical)),
            (_, _, _, true) => Some((D::South, C::ResizeVertical)),
            _ => None,
        };
        if let Some((dir, cursor)) = edge {
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(Cmd::BeginResize(dir));
            }
        }
    }
    egui::TopBottomPanel::top("title_bar")
        .show_separator_line(false)
        .exact_height(TOP_BAR)
        .frame(
            egui::Frame::new()
                .fill(if app.is_some() {
                    CLEAR
                } else {
                    p.surface_container_lowest
                })
                .inner_margin(Margin::symmetric(MD as i8, 0)),
        )
        .show(ctx, |ui| {
            let bounds = ui.max_rect().expand2(vec2(MD, 0.));
            let request_mini = controls(ui, p, bounds, maximized, with_mini);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = SM;
                if let Some(app) = app {
                    if request_mini {
                        app.enter_mini(ctx);
                    }
                    ui.add_space(10.);
                    let collapsed = app.sidebar_collapsed || narrow;
                    let hint = if narrow {
                        "Sidebar collapses in narrow windows"
                    } else if collapsed {
                        "Expand sidebar"
                    } else {
                        "Collapse sidebar"
                    };
                    if ui
                        .add_enabled_ui(!narrow, |ui| {
                            components::icon_button(ui, &p, IconKind::Menu, false, hint)
                        })
                        .inner
                        .clicked()
                    {
                        app.toggle_sidebar();
                    }
                    if sidebar_width >= SIDEBAR - XS {
                        ui.add_space(5.);
                        let (mark, _) =
                            ui.allocate_exact_size(Vec2::splat(27.), egui::Sense::hover());
                        paint_brand_mark(ui.painter(), mark);
                        ui.label(RichText::new("MeldHop").role(Type::HeadlineMd));
                    }
                    let space = (sidebar_width + XL - ui.next_widget_position().x).max(0.);
                    ui.add_space(space);
                    for (forward, icon, tip) in [
                        (false, IconKind::ChevronLeft, "Back  (Alt+Left)"),
                        (true, IconKind::ChevronRight, "Forward  (Alt+Right)"),
                    ] {
                        let enabled = app.navigation.can_go(forward);
                        if ui
                            .add_enabled_ui(enabled, |ui| {
                                if !enabled {
                                    ui.set_opacity(0.38);
                                }
                                components::icon_button(ui, &p, icon, false, tip)
                            })
                            .inner
                            .clicked()
                        {
                            app.go(ctx, forward);
                        }
                    }
                    if ui
                        .add_enabled_ui(app.peer.is_some(), |ui| {
                            components::icon_button(
                                ui,
                                &p,
                                IconKind::Refresh,
                                false,
                                "Check device connection",
                            )
                        })
                        .inner
                        .clicked()
                    {
                        app.trigger_probe(ctx);
                    }
                    ui.add_space(SM);
                    let width = (ui.available_width() - CLUSTER - 96.).clamp(190., 560.);
                    if app.accessibility.center_search {
                        let start = ctx.viewport_rect().center().x - width * 0.5;
                        ui.add_space((start - ui.next_widget_position().x).max(0.));
                    }
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(width, 42.), egui::Sense::click());
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            true,
                            "Search pages and settings",
                        )
                    });
                    let hover = transition(ctx, resp.id.with("search"), resp.hovered());
                    let painter = ui.painter();
                    let look = active_look();
                    let fill = visual::frosted_fill(
                        if p.is_dark {
                            Color32::from_rgb(36, 33, 44)
                        } else {
                            Color32::WHITE
                        },
                        (look.bar_alpha(p.is_dark) * 0.85).clamp(0.45, 0.88),
                        p.is_dark,
                    );
                    painter.rect_filled(rect, R_FULL, fill);
                    painter.rect_stroke(
                        rect,
                        R_FULL,
                        Stroke::new(
                            if resp.has_focus() { 2_f32 } else { 1_f32 },
                            if resp.has_focus() || high_contrast_enabled() {
                                p.primary
                            } else if p.is_dark {
                                Color32::from_white_alpha(
                                    ((look.border_alpha + hover * 0.14) * 255.0).clamp(0.0, 255.0)
                                        as u8,
                                )
                            } else {
                                p.outline.gamma_multiply(0.18 + hover * 0.34)
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    paint_icon(
                        painter,
                        egui::Rect::from_center_size(
                            rect.left_center() + egui::vec2(ICON, 0.),
                            Vec2::splat(ICON),
                        ),
                        IconKind::Search,
                        p.on_surface_variant,
                    );
                    let long = width > 290. * text_scale_factor();
                    painter.text(
                        rect.left_center() + egui::vec2(ROW - XS, 0.),
                        egui::Align2::LEFT_CENTER,
                        if long {
                            "Search pages and settings"
                        } else {
                            "Search"
                        },
                        Type::BodyMd.font(),
                        p.on_surface_variant,
                    );
                    painter.text(
                        rect.right_center() - egui::vec2(LG, 0.),
                        egui::Align2::RIGHT_CENTER,
                        "Ctrl+K",
                        Type::LabelMd.font(),
                        p.on_surface_variant,
                    );
                    if resp.on_hover_cursor(egui::CursorIcon::Text).clicked() {
                        app.navigation.finder = Some(navigation::Finder::default());
                    }
                } else {
                    ui.label(RichText::new("MeldHop").role(Type::TitleMd));
                }
                let start = ui.next_widget_position().x;
                let drag = bounds
                    .with_min_x(start)
                    .with_max_x(bounds.right() - CLUSTER);
                if drag.is_positive() {
                    drag_region(ui, drag, maximized);
                }
            });
        });
}
