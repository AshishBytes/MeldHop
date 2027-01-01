//! Compact view of the active profile. The same viewport keeps the listener,
//! transfer queue, composer draft and navigation state alive.
mod docking;
use super::*;
use egui::{Rect, ViewportCommand as Cmd, WindowLevel, vec2};

// Inbox ids are assigned by SQLite. This transient key never leaves the image cache.
const PREVIEW_ID: i64 = -1;
pub const SIZE: Vec2 = vec2(408., 118.);

#[derive(Default)]
pub(super) struct MiniWindow {
    restore: Option<WindowPlacement>,
    maximized_work_area: Option<Rect>,
    dock: docking::Dock,
    pill_region: Option<[i32; 2]>,
    pub(super) reviewing: bool,
    preview: Option<PathBuf>,
}

struct WindowPlacement {
    position_px: Option<egui::Pos2>,
    size: Vec2,
    maximized: bool,
}

impl MiniWindow {
    pub fn active(&self) -> bool {
        self.restore.is_some() || self.maximized_work_area.is_some()
    }
}

impl MeldHopApp {
    fn mini_level(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(Cmd::WindowLevel(if self.accessibility.pin_mini {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        }));
    }

    fn needs_full_window(&self) -> bool {
        self.control.is_some()
            || self.control_session_req.is_some()
            || self.control_power_confirm.is_some()
            || self.approval.is_some()
            || self.remote_client_session_id.is_some()
            || crate::device::active_session_info().is_some()
            || self.lan_share_modal_open
            || self.lan_share_draft.is_some()
            || self.request_folder_modal.is_some()
            || self.preview_modal.is_some()
            || self.clipboard_modal.is_some()
    }

    pub(super) fn enter_mini(&mut self, ctx: &egui::Context) {
        if self.mini.restore.is_some()
            || self.needs_full_window()
            || self.tab == NavTab::Settings
            || self.navigation.finder.is_some()
        {
            return;
        }
        // A maximized HWND must be restored before reading its normal bounds.
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            self.mini
                .maximized_work_area
                .get_or_insert_with(|| docking::work_area(ctx));
            ctx.send_viewport_cmd(Cmd::Maximized(false));
            ctx.request_repaint();
            return;
        }
        let scale = ctx.pixels_per_point();
        let position_px = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min * scale));
        let maximized_work_area = self.mini.maximized_work_area.take();
        let size = ctx.viewport_rect().size().max(MIN_WINDOW_SIZE.into());
        self.mini.restore = Some(WindowPlacement {
            position_px,
            size,
            maximized: maximized_work_area.is_some(),
        });
        ctx.memory_mut(|m| m.stop_text_input());
        self.mini.dock.open(
            ctx,
            maximized_work_area.unwrap_or_else(|| docking::work_area(ctx)),
        );
        ctx.send_viewport_cmd(Cmd::Resizable(false));
        self.mini_level(ctx);
        ctx.request_repaint();
    }

    fn clear_mini_preview(&mut self) {
        self.mini.preview = None;
        self.loading_thumbnails.remove(&PREVIEW_ID);
        self.thumbnails.remove(&PREVIEW_ID);
    }

    pub(super) fn leave_mini(&mut self, ctx: &egui::Context) {
        self.clear_mini_preview();
        self.mini.reviewing = false;
        self.mini.dock = docking::Dock::default();
        if self.mini.maximized_work_area.take().is_some() {
            ctx.send_viewport_cmd(Cmd::Maximized(true));
        }
        let Some(previous) = self.mini.restore.take() else {
            return;
        };
        ctx.send_viewport_cmd(Cmd::WindowLevel(WindowLevel::Normal));
        ctx.send_viewport_cmd(Cmd::Resizable(true));
        ctx.send_viewport_cmd(Cmd::MinInnerSize(MIN_WINDOW_SIZE.into()));
        ctx.send_viewport_cmd(Cmd::InnerSize(previous.size));
        if let Some(pos) = previous.position_px {
            ctx.send_viewport_cmd(Cmd::OuterPosition(pos / ctx.pixels_per_point()));
        }
        if previous.maximized {
            ctx.send_viewport_cmd(Cmd::Maximized(true));
        }
        ctx.request_repaint();
    }

    pub(super) fn render_mini_if_active(&mut self, ctx: &egui::Context) -> bool {
        if !self.mini.active() {
            return false;
        }
        self.poll_lan_approvals(ctx);
        if self.needs_full_window() {
            self.leave_mini(ctx);
            if self.approval.is_some() {
                self.tab = NavTab::Devices;
                self.adding_device = true;
            }
            return false;
        }
        if self.mini.maximized_work_area.is_some() {
            self.enter_mini(ctx);
            if self.mini.maximized_work_area.is_some() {
                return true;
            }
        }
        self.mini.dock.update(
            ctx,
            self.accessibility.mini_pill,
            self.accessibility.mini_swipe,
            !self.accessibility.reduce_motion,
            self.mini.reviewing,
        );
        let p = self.palette;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter().clone();
                if self.accessibility.tint_background {
                    backdrop(&painter, rect, &p);
                } else {
                    painter.rect_filled(rect, 0, p.surface);
                }
                if rect.height() < SIZE.y - 2. {
                    self.render_pill(ui, rect);
                    return;
                }
                let active = self.active_transfer.is_some();
                let staged = self.staged_files.len();
                let paired = self.peer.is_some();
                let online = self.is_peer_online();
                let hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
                let badge = self.status_badge();
                if self.mini.reviewing && staged > 0 && !active {
                    self.review_mini_files(ui, rect);
                    return;
                }
                self.mini.reviewing = false;
                let tile = Rect::from_min_size(rect.min + vec2(12., 12.), Vec2::splat(92.));
                self.mini_artwork(ctx, &painter, tile);
                let left = tile.right() + 12.;
                let head = Rect::from_min_max(
                    egui::pos2(left, rect.top() + 6.),
                    rect.right_top() + vec2(-130., 33.),
                );
                let title = if paired { self.peer_label() } else { "MeldHop" };
                ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(head)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                )
                .add(
                    egui::Label::new(RichText::new(title).role(Type::TitleMd).color(p.on_surface))
                        .truncate(),
                );
                let sub = Rect::from_min_max(
                    egui::pos2(left, head.bottom()),
                    rect.right_top() + vec2(-12., 59.),
                );
                let (detail, color) = if hovering_files {
                    ("Drop to attach files".into(), p.primary)
                } else if !self.error_banner.is_empty() {
                    (self.error_banner.clone(), p.error)
                } else if let Some(transfer) = &self.active_transfer {
                    let label = if transfer.cancel.load(Ordering::Relaxed) {
                        "Cancelling…".into()
                    } else if transfer.total > 0 {
                        format!("{:.0}%  ·  {}", 100. * transfer.fraction(), transfer.label)
                    } else {
                        transfer.label.clone()
                    };
                    (label, p.on_surface_variant)
                } else if let Some((first, _, _)) = self.staged_files.first() {
                    let action = if !paired {
                        "Not paired"
                    } else if online {
                        "Ready"
                    } else {
                        "Offline"
                    };
                    let detail = if staged > 1 {
                        format!("{action}  ·  {staged} files")
                    } else {
                        format!("{action}  ·  {first}")
                    };
                    (detail, p.on_surface_variant)
                } else {
                    let queued = self
                        .inbox_items
                        .iter()
                        .filter(|item| item.direction == "sent" && item.receipt == "queued")
                        .count();
                    let status = if !paired {
                        "Pair a device to share".into()
                    } else if queued > 0 {
                        format!("{}  ·  {queued} queued", badge.text)
                    } else {
                        format!("{}  ·  Drop files here", badge.text)
                    };
                    (status, p.on_surface_variant)
                };
                painter.circle_filled(sub.left_center() + vec2(4., 0.), 3.5, badge.dot);
                let mut caption = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(sub.with_min_x(left + 14.))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                caption.add(
                    egui::Label::new(RichText::new(detail).role(Type::BodyMd).color(color))
                        .truncate(),
                );
                let drag = ui.interact(
                    rect.with_max_y(sub.bottom()).with_max_x(head.right()),
                    ui.id().with("mini_drag"),
                    egui::Sense::click_and_drag(),
                );
                if drag.drag_started() {
                    ctx.send_viewport_cmd(Cmd::StartDrag);
                }
                let mut expand = drag.double_clicked();
                expand |=
                    chrome::mini_controls(ui, p, rect, self.accessibility.pin_mini, |pinned| {
                        self.accessibility.pin_mini = pinned;
                        self.mini_level(ctx);
                        self.apply_accessibility(ctx);
                    });
                let buttons = Rect::from_min_max(
                    egui::pos2(left, rect.bottom() - 55.),
                    rect.right_bottom() - vec2(12., 11.),
                );
                expand |= self.mini_actions(ui, buttons);
                if let Some(transfer) = &self.active_transfer {
                    transfer.paint_progress(&painter, rect.with_min_y(rect.bottom() - 4.), &p);
                }
                if hovering_files || high_contrast_enabled() {
                    painter.rect_stroke(
                        rect,
                        2,
                        Stroke::new(2_f32, p.primary),
                        egui::StrokeKind::Inside,
                    );
                }
                if expand {
                    self.leave_mini(ctx);
                }
            });
        true
    }

    /// Apply the Win32 region after the OS has acknowledged the resize. The
    /// region belongs to the viewport, even when the active profile changes.
    pub(crate) fn update_mini_shape(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let size = ctx.viewport_rect().size();
        let desired =
            (self.mini.dock.pill && (size - docking::PILL).abs().max_elem() < 2.).then(|| {
                let px = size * ctx.pixels_per_point();
                [px.x.round() as i32, px.y.round() as i32]
            });
        if desired != self.mini.pill_region && crate::system::set_pill_region(frame, desired) {
            self.mini.pill_region = desired;
        }
    }

    fn render_pill(&self, ui: &mut egui::Ui, rect: Rect) {
        let p = self.palette;
        let painter = ui.painter();
        let icon = rect.left_center() + vec2(26., 0.);
        let badge = self.status_badge();
        let (kind, text) = if let Some(t) = &self.active_transfer {
            (
                IconKind::Send,
                if t.total > 0 {
                    format!("Transfer  {:.0}%", 100. * t.fraction())
                } else {
                    t.label.clone()
                },
            )
        } else if !self.staged_files.is_empty() {
            (
                IconKind::File,
                if self.staged_files.len() == 1 {
                    "1 file ready".into()
                } else {
                    format!("{} files ready", self.staged_files.len())
                },
            )
        } else if self.peer.is_some() {
            (IconKind::Devices, self.peer_label().to_owned())
        } else {
            (IconKind::Plus, "Add device".into())
        };
        paint_icon(
            painter,
            Rect::from_center_size(icon, Vec2::splat(22.)),
            kind,
            p.on_surface,
        );
        painter.circle_filled(icon + vec2(9., 8.), 4., p.surface);
        painter.circle_filled(icon + vec2(9., 8.), 3., badge.dot);
        let text_rect = rect
            .with_min_x(rect.left() + 48.)
            .with_max_x(rect.right() - 39.);
        ui.new_child(
            egui::UiBuilder::new()
                .max_rect(text_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        )
        .add(egui::Label::new(RichText::new(text).role(Type::TitleSm)).truncate());
        paint_icon(
            ui.painter(),
            Rect::from_center_size(rect.right_center() - vec2(23., 0.), Vec2::splat(16.)),
            IconKind::Expand,
            p.on_surface_variant,
        );
        if let Some(t) = &self.active_transfer {
            t.paint_progress(ui.painter(), rect.with_min_y(rect.bottom() - 4.), &p);
        }
    }

    fn mini_artwork(&mut self, ctx: &egui::Context, painter: &egui::Painter, tile: Rect) {
        self.poll_thumbnails(ctx);
        let staged = self
            .staged_files
            .first()
            .filter(|_| self.active_transfer.is_none());
        let kind = staged.map_or(IconKind::Devices, |(name, _, _)| {
            components::attachment_icon(name)
        });
        let image = staged
            .filter(|(_, _, bytes)| kind == IconKind::Photo && *bytes <= 24 * 1024 * 1024)
            .map(|(_, path, _)| path);
        if self.mini.preview.as_ref() != image {
            let next = image.cloned();
            self.clear_mini_preview();
            self.mini.preview = next;
        }
        if let Some(path) = self.mini.preview.clone()
            && let Some(texture) = self.thumbnail_for(ctx, PREVIEW_ID, &path)
        {
            let size = texture.size_vec2();
            let crop =
                Rect::from_center_size(egui::pos2(0.5, 0.5), Vec2::splat(size.min_elem()) / size);
            painter.add(
                egui::epaint::RectShape::filled(tile, 9, Color32::WHITE)
                    .with_texture(texture.id(), crop),
            );
            return;
        }
        device_tile(painter, tile, &self.palette, kind);
    }

    pub(crate) fn review_mini_attachments(&mut self) {
        self.mini.reviewing = !self.staged_files.is_empty();
    }

    fn review_mini_files(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let p = self.palette;
        let mut content = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(MD, XS))));
        content.spacing_mut().item_spacing.y = 2.;
        content.horizontal(|ui| {
            if components::icon_button(ui, &p, IconKind::ChevronLeft, false, "Back to transfer")
                .clicked()
            {
                self.mini.reviewing = false;
            }
            ui.label(
                RichText::new(format!("Attachments ({})", self.staged_files.len()))
                    .role(Type::TitleSm),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if components::secondary_button(ui, &p, "Clear all").clicked() {
                    self.staged_files.clear();
                }
            });
        });
        let mut remove = None;
        // Only lay out visible rows, even after dropping a large folder.
        let row_height = SECTION.max(content.spacing().interact_size.y);
        egui::ScrollArea::vertical()
            .id_salt("mini_review")
            .show_rows(
                &mut content,
                row_height,
                self.staged_files.len(),
                |ui, visible| {
                    for i in visible {
                        let (name, _, size) = &self.staged_files[i];
                        ui.horizontal(|ui| {
                            let (r, _) =
                                ui.allocate_exact_size(Vec2::splat(18.), egui::Sense::hover());
                            paint_icon(
                                ui.painter(),
                                r,
                                components::attachment_icon(name),
                                p.primary,
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if components::icon_button(
                                        ui,
                                        &p,
                                        IconKind::Close,
                                        false,
                                        "Remove attachment",
                                    )
                                    .clicked()
                                    {
                                        remove = Some(i);
                                    }
                                    ui.label(
                                        RichText::new(format_bytes(*size))
                                            .role(Type::BodySm)
                                            .color(p.on_surface_variant),
                                    );
                                    ui.with_layout(
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.add(egui::Label::new(name).truncate());
                                        },
                                    );
                                },
                            );
                        });
                    }
                },
            );
        if let Some(i) = remove {
            self.staged_files.remove(i);
        }
        if self.staged_files.is_empty() {
            self.mini.reviewing = false;
            self.attachment_removed_hint = !self.compose_text.trim().is_empty();
        }
    }

    fn mini_actions(&mut self, ui: &mut egui::Ui, rect: Rect) -> bool {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        let staged = self.staged_files.len();
        let paired = self.peer.is_some();
        let active = self.active_transfer.is_some();
        let online = self.is_peer_online();
        let (kind, label) = if active {
            (IconKind::Stop, "Cancel")
        } else if !paired {
            (IconKind::Plus, "Pair")
        } else if staged == 0 {
            (IconKind::Plus, "Files")
        } else if online {
            (IconKind::Send, "Send")
        } else {
            (IconKind::Send, "Queue")
        };
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let mut expand = false;
        let action_id = (
            kind as u8,
            staged,
            paired,
            online,
            self.active_transfer.as_ref().map(|t| t.id),
        );
        let compact = !paired || (staged == 0 && !active);
        let button_width = 54.
            + ui.painter()
                .layout_no_wrap(label.into(), Type::TitleSm.font(), p.on_surface)
                .size()
                .x;
        let count = if compact { 3. } else { 4. };
        let gap = ((rect.width() - button_width - count * SECTION) / count).clamp(4., 19.);
        row.spacing_mut().item_spacing.x = gap;
        let inset = ((rect.width() - button_width - count * (SECTION + gap)) * 0.5).max(0.);
        row.add_space(inset);
        if components::icon_button(&mut row, &p, IconKind::Folder, false, "Add a folder").clicked()
            && let Some(path) = rfd::FileDialog::new().pick_folder()
        {
            self.queue_paths(&[path]);
        }
        if !compact
            && components::icon_button(&mut row, &p, IconKind::Attach, false, "Add more files")
                .clicked()
            && let Some(files) = rfd::FileDialog::new().pick_files()
        {
            self.queue_paths(&files);
        }
        if row
            .push_id(action_id, |ui| {
                components::action_pill(ui, &p, kind, label, true)
            })
            .inner
            .clicked()
        {
            if let Some(t) = &self.active_transfer {
                t.cancel.store(true, Ordering::Relaxed);
            } else if !paired {
                self.tab = NavTab::Devices;
                self.adding_device = true;
                self.local_ifaces = net::local_interfaces();
                expand = true;
            } else if staged == 0 {
                if let Some(files) = rfd::FileDialog::new().pick_files() {
                    self.queue_paths(&files);
                }
            } else {
                // Sending files here must never transmit a hidden chat draft.
                self.send_staged_files(&ctx);
            }
        }
        if staged > 0 && !active {
            if components::icon_button(
                &mut row,
                &p,
                IconKind::List,
                false,
                "Review or remove attachments",
            )
            .clicked()
            {
                self.review_mini_attachments();
            }
        } else if components::icon_button(
            &mut row,
            &p,
            IconKind::Clipboard,
            false,
            "Review clipboard",
        )
        .clicked()
        {
            self.show_mini_destination(WorkspaceSubView::Chat);
            self.open_clipboard_modal();
            expand = true;
        }
        if components::icon_button(&mut row, &p, IconKind::History, false, "Transfer history")
            .clicked()
        {
            self.show_mini_destination(WorkspaceSubView::History);
            expand = true;
        }
        expand
    }

    fn show_mini_destination(&mut self, view: WorkspaceSubView) {
        self.tab = NavTab::Workspace;
        self.saved_only = false;
        self.workspace_subview = view;
    }
}

impl ActiveTransfer {
    pub(super) fn fraction(&self) -> f32 {
        (self.transferred as f64 / self.total.max(1) as f64).min(1.) as f32
    }

    pub(super) fn paint_progress(&self, painter: &egui::Painter, rect: Rect, p: &Palette) {
        painter.rect_filled(rect, 0, p.surface_container_high);
        if self.total > 0 {
            painter.rect_filled(
                rect.with_max_x(rect.left() + self.fraction() * rect.width()),
                0,
                p.primary,
            );
        }
    }
}

/// Compact artwork for the current target, drawn at the current display scale.
pub(super) fn device_tile(painter: &egui::Painter, rect: Rect, p: &Palette, kind: IconKind) {
    let side = rect.width().min(rect.height());
    let c = rect.center();
    let radius = (side * 0.115).round();
    // A compact, theme-coloured illustration. The upper and lower layers
    // share their curved horizon and end at the tile's rounded corners.
    let accent = p.primary_container;
    let sky = accent.lerp_to_gamma(rgb(0x93ccde), 0.67);
    let dusk = accent.lerp_to_gamma(rgb(0x201839), 0.44);
    let mut mesh = egui::Mesh::default();
    const COLS: u32 = 32;
    for index in 0..=COLS {
        let x = side * index as f32 / COLS as f32;
        let u = x / side;
        let edge = (radius - x.min(side - x)).max(0.);
        let inset = radius - (radius * radius - edge * edge).sqrt();
        let top = sky.lerp_to_gamma(rgb(0xefe0cf), 0.55 * u);
        let horizon = side * (0.34 + u * (1.0 - u) * 0.72 + (1. - u) * 0.23);
        let hill = side * (0.52 + u * u * (1. - u) * 0.9 + (1. - u) * 0.21);
        for (y, col) in [
            (inset, top),
            (horizon, accent.lerp_to_gamma(rgb(0x252b40), 0.38)),
            (horizon, dusk),
            (hill, accent.lerp_to_gamma(rgb(0x131d32), 0.52)),
            (hill, dusk.lerp_to_gamma(rgb(0x182539), 0.69)),
            (side - inset, dusk.lerp_to_gamma(accent, 0.12)),
        ] {
            mesh.colored_vertex(rect.min + vec2(x, y), col);
        }
        if index != 0 {
            for layer in [0, 2, 4] {
                let start = (index - 1) * 6 + layer;
                mesh.add_triangle(start, start + 1, start + 6);
                mesh.add_triangle(start + 1, start + 7, start + 6);
            }
        }
    }
    painter.add(mesh);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1_f32, Color32::from_white_alpha(55)),
        egui::StrokeKind::Inside,
    );
    let glyph = Rect::from_center_size(c + vec2(0., side * 0.035), Vec2::splat(side * 0.51));
    paint_icon(
        painter,
        glyph.translate(vec2(0., 1.)),
        kind,
        Color32::from_black_alpha(70),
    );
    paint_icon(painter, glyph, kind, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, ViewportId, pos2};

    const FULL: Vec2 = vec2(1100., 680.);

    struct Window {
        app: MeldHopApp,
        ctx: egui::Context,
        size: Vec2,
        maximized: bool,
        temp: tempfile::TempDir,
    }

    impl Window {
        fn new() -> Result<Self> {
            let temp = tempfile::tempdir()?;
            let peer = Identity::create("Test phone".into())?.peer;
            let mut app = MeldHopApp::from_profile(
                Arc::new(Runtime::new()?),
                temp.path().to_owned(),
                Some(peer.clone()),
                vec![peer],
                None,
            )?;
            let ctx = egui::Context::default();
            configure_ui(&ctx);
            app.apply_theme(&ctx, ThemeMode::Dark);
            app.compose_text = "unsent note".into();
            let mut window = Self {
                app,
                ctx,
                size: FULL,
                maximized: false,
                temp,
            };
            window.frame(vec![]);
            window.frame(vec![]);
            Ok(window)
        }

        fn frame(&mut self, events: Vec<Event>) -> Vec<Cmd> {
            let mut raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                events,
                ..Default::default()
            };
            let info = raw.viewports.get_mut(&ViewportId::ROOT).unwrap();
            info.maximized = Some(self.maximized);
            info.outer_rect = Some(Rect::from_min_size(pos2(44., 72.), self.size));
            self.ctx
                .run(raw, |ctx| self.app.render_panels(ctx))
                .viewport_output
                .remove(&ViewportId::ROOT)
                .unwrap()
                .commands
        }

        fn click(&mut self, from_right: f32, y: f32) -> Vec<Cmd> {
            let pos = pos2(self.size.x - from_right, y);
            let button = |pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![button(true)]);
            self.frame(vec![button(false)])
        }

        fn toggle(&mut self) -> Vec<Cmd> {
            self.frame(vec![Event::Key {
                key: Key::M,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }])
        }
    }

    #[test]
    fn caption_hit_targets_work_right_up_to_the_resize_edge() -> Result<()> {
        let mut w = Window::new()?;
        for size in [FULL, MIN_WINDOW_SIZE.into()] {
            w.size = size;
            w.maximized = false;
            w.frame(vec![]);
            assert!(w.click(80., 15.).contains(&Cmd::Minimized(true)));
            assert!(w.click(48., 15.).contains(&Cmd::Maximized(true)));
            assert!(w.click(2., 2.).contains(&Cmd::Close));
            w.maximized = true;
            w.frame(vec![]);
            assert!(w.click(48., 15.).contains(&Cmd::Maximized(false)));
        }
        Ok(())
    }

    #[test]
    fn mini_caption_pins_restores_and_keeps_file_actions_separate_from_the_draft() -> Result<()> {
        let mut w = Window::new()?;
        let commands = w.click(120., 15.);
        assert!(commands.contains(&Cmd::InnerSize(SIZE)));
        assert!(commands.contains(&Cmd::WindowLevel(WindowLevel::AlwaysOnTop)));
        w.size = SIZE;
        let file = w.temp.path().join("actual.txt");
        std::fs::write(&file, b"only the file")?;
        w.app.queue_paths(&[file]);
        w.frame(vec![]);
        assert!(w.app.inbox_items.is_empty());
        assert!(
            w.click(112., 15.)
                .contains(&Cmd::WindowLevel(WindowLevel::Normal))
        );
        assert!(!w.app.accessibility.pin_mini);
        w.click(152., 85.);
        assert_eq!(w.app.inbox_items.len(), 1);
        assert_eq!(w.app.inbox_items[0].receipt, "queued");
        assert!(w.app.staged_files.is_empty());
        assert_eq!(w.app.compose_text, "unsent note");
        assert!(w.click(80., 15.).contains(&Cmd::Minimized(true)));
        assert!(w.click(16., 15.).contains(&Cmd::Close));
        let commands = w.click(48., 15.);
        assert!(commands.contains(&Cmd::InnerSize(FULL)));
        assert!(commands.contains(&Cmd::OuterPosition(pos2(44., 72.))));
        assert!(commands.contains(&Cmd::Resizable(true)));
        assert!(!w.app.mini.active());
        Ok(())
    }

    #[test]
    fn mini_review_removes_one_file_without_sending_the_other() -> Result<()> {
        let mut w = Window::new()?;
        w.toggle();
        w.size = SIZE;
        let paths = ["first.txt", "second.txt"].map(|n| w.temp.path().join(n));
        for file in &paths {
            std::fs::write(file, b"test")?;
        }
        w.app.queue_paths(&paths);
        w.frame(vec![]);
        w.click(78., 85.);
        assert!(w.app.mini.reviewing);
        w.frame(vec![]);
        w.click(30., 55.);
        assert_eq!(w.app.staged_files.len(), 1);
        assert_eq!(w.app.staged_files[0].0, "second.txt");
        assert!(paths[0].is_file());
        assert!(w.app.inbox_items.is_empty());
        assert_eq!(w.app.compose_text, "unsent note");
        Ok(())
    }

    #[test]
    fn pairing_approval_restores_full_window_without_answering() -> Result<()> {
        let mut w = Window::new()?;
        w.toggle();
        w.size = SIZE;
        let (tx, mut rx) = oneshot::channel();
        w.app.approval = Some(("New phone".into(), tx));
        assert!(w.frame(vec![]).contains(&Cmd::InnerSize(FULL)));
        assert!(!w.app.mini.active());
        assert_eq!(w.app.tab, NavTab::Devices);
        assert!(w.app.adding_device);
        assert_eq!(rx.try_recv(), Err(oneshot::error::TryRecvError::Empty));
        assert_eq!(w.app.compose_text, "unsent note");
        Ok(())
    }

    #[test]
    fn mini_can_cancel_a_transfer_and_return_to_a_maximized_window() -> Result<()> {
        let mut w = Window::new()?;
        w.maximized = true;
        assert!(w.toggle().contains(&Cmd::Maximized(false)));
        w.maximized = false;
        assert!(w.frame(vec![]).contains(&Cmd::InnerSize(SIZE)));
        w.size = SIZE;
        let cancel = Arc::new(AtomicBool::new(false));
        w.app.active_transfer = Some(ActiveTransfer {
            id: 2,
            label: "Uploading file".into(),
            transferred: 75,
            total: 100,
            cancel: cancel.clone(),
        });
        w.frame(vec![]);
        assert!(!cancel.load(Ordering::Relaxed));
        w.click(152., 85.);
        assert!(cancel.load(Ordering::Relaxed));
        let commands = w.toggle();
        assert!(commands.contains(&Cmd::Maximized(true)));
        assert!(commands.contains(&Cmd::WindowLevel(WindowLevel::Normal)));
        assert_eq!(w.app.compose_text, "unsent note");
        Ok(())
    }
}
