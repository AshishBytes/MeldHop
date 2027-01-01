use super::*;

impl MeldHopApp {
    pub(super) fn render_workspace_composer(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let show_latest = self.chat_show_latest && !self.inbox_items.is_empty();
        let latest_reserve = if show_latest { 92. } else { 0. };

        egui::TopBottomPanel::bottom("workspace_composer")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(CLEAR)
                    .inner_margin(Margin {
                        left: XL as i8,
                        right: XL as i8,
                        top: 4,
                        bottom: 10,
                    }),
            )
            .show(ctx, |ui| {
                let avail = ui.available_width();
                let capsule_max = (avail - latest_reserve - SM).clamp(280., 760.);
                let row_w = (capsule_max + latest_reserve).min(avail);

                if self.reply_quote.is_some() || !self.staged_files.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(capsule_max, 34.),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(capsule_max);
                                self.composer_attachments(ui);
                            },
                        );
                    });
                    ui.add_space(XS);
                }

                ui.vertical_centered(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(row_w, 42.),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = SM;
                            let capsule_rect_out = ui
                                .allocate_ui_with_layout(
                                    egui::vec2(capsule_max, 42.),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(capsule_max);
                                        self.compose_floating_capsule(ui, ctx)
                                    },
                                )
                                .inner;

                            if let Some(active) = &self.active_transfer {
                                active.paint_progress(
                                    ui.painter(),
                                    capsule_rect_out
                                        .shrink2(egui::vec2(LG, 0.))
                                        .with_max_y(capsule_rect_out.top() + 3.),
                                    &p,
                                );
                            }

                            if show_latest && latest_dock_button(ui, &p).clicked() {
                                self.scroll_to_latest_requested = true;
                                self.chat_show_latest = false;
                            }
                        },
                    );
                });
            });
    }

    fn composer_target_chip(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let badge = self.status_badge();
        let name = self
            .peer
            .as_ref()
            .map_or("Add device", |peer| peer.name.as_str());
        let compact = ui.available_width() < 520.;
        let text = if compact {
            name.to_string()
        } else {
            format!("{name} · {}", badge.text)
        };
        let galley = ui
            .painter()
            .layout_no_wrap(text.clone(), Type::LabelSm.font(), p.on_surface);
        let chip_w = (galley.size().x + 28.).min(168.);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(chip_w, 28.), egui::Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Device details")
        });
        let hover = transition(ui.ctx(), response.id.with("target_chip"), response.hovered());
        let fill = p
            .surface_container
            .lerp_to_gamma(p.surface_container_highest, hover * 0.7);
        ui.painter().rect_filled(rect, R_FULL, fill);
        let dot_pos = rect.left_center() + egui::vec2(12., 0.);
        ui.painter().circle_filled(dot_pos, 3.5, badge.dot);
        let text_area = rect.with_min_x(dot_pos.x + 8.).with_max_x(rect.right() - 8.);
        ui.painter().with_clip_rect(text_area).text(
            text_area.left_center(),
            egui::Align2::LEFT_CENTER,
            text,
            Type::LabelSm.font(),
            p.on_surface,
        );
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                R_FULL,
                Stroke::new(FOCUS, p.primary),
                egui::StrokeKind::Inside,
            );
        }
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{name} · {} (click for device details)", badge.text))
            .clicked()
        {
            self.tab = NavTab::Devices;
            if self.peer.is_none() {
                self.adding_device = true;
                self.local_ifaces = net::local_interfaces();
            }
        }
    }

    fn composer_attachments(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        // Optional reply quote strip
        if let Some(quote) = self.reply_quote.clone() {
            egui::Frame::new()
                .fill(p.surface_container_high)
                .corner_radius(CornerRadius::same(R_CHIP))
                .inner_margin(Margin::symmetric(MD as i8, XS as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Replying to: {quote}"))
                                .role(Type::BodySm)
                                .color(p.on_surface_variant),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if components::secondary_button(ui, &p, "×").clicked() {
                                self.reply_quote = None;
                            }
                        });
                    });
                });
            ui.add_space(SM);
        }

        if self.staged_files.is_empty() {
            return;
        }
        egui::ScrollArea::horizontal()
            .id_salt("draft_files")
            .max_height(44.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if self.staged_files.len() > 1
                        && components::secondary_button(ui, &p, "Clear all").clicked()
                    {
                        self.staged_files.clear();
                    }
                    let mut remove = None;
                    for (idx, (name, _, size)) in self.staged_files.iter().enumerate() {
                        egui::Frame::new()
                            .fill(p.surface_container)
                            .corner_radius(R_CARD)
                            .inner_margin(Margin::symmetric(SM as i8, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(
                                        Vec2::splat(18.),
                                        egui::Sense::hover(),
                                    );
                                    paint_icon(
                                        ui.painter(),
                                        r,
                                        components::attachment_icon(name),
                                        p.primary,
                                    );
                                    ui.add(
                                        egui::Label::new(RichText::new(name).role(Type::LabelMd))
                                            .truncate(),
                                    );
                                    ui.label(
                                        RichText::new(format_bytes(*size))
                                            .role(Type::BodySm)
                                            .color(p.on_surface_variant),
                                    );
                                    if components::icon_button(
                                        ui,
                                        &p,
                                        IconKind::Close,
                                        false,
                                        "Remove attachment",
                                    )
                                    .clicked()
                                    {
                                        remove = Some(idx);
                                    }
                                });
                            });
                    }
                    if let Some(idx) = remove {
                        self.staged_files.remove(idx);
                        self.attachment_removed_hint =
                            self.staged_files.is_empty() && !self.compose_text.trim().is_empty();
                    }
                });
            });
    }

    fn compose_floating_capsule(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) -> egui::Rect {
        let p = self.palette;
        let show_history = ui.available_width() >= 540.;
        let pill_stroke = if high_contrast_enabled() {
            Stroke::new(1.5_f32, p.outline)
        } else {
            Stroke::NONE
        };
        let resp = egui::Frame::new()
            .fill(p.surface_container_high)
            .stroke(pill_stroke)
            .inner_margin(Margin::symmetric(SM as i8, 5))
            .corner_radius(CornerRadius::same(R_FULL))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = XS;
                    self.composer_target_chip(ui);

                    let attach_id = ui.make_persistent_id("composer_attach_popup");
                    let attach_open = egui::Popup::is_id_open(ctx, attach_id);
                    let attach_btn = compact_composer_icon(
                        ui,
                        &p,
                        theme::IconKind::Attach,
                        attach_open,
                        "Attach files, folder, or clipboard",
                    );
                    if attach_btn.clicked() {
                        egui::Popup::toggle_id(ctx, attach_id);
                    }
                    egui::Popup::from_toggle_button_response(&attach_btn)
                        .id(attach_id)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                        .show(|ui| {
                            if ui.button("Attach file(s)…").clicked() {
                                if let Some(files) = rfd::FileDialog::new().pick_files() {
                                    self.queue_paths(&files);
                                }
                                ui.close();
                            }
                            if ui.button("Attach folder…").clicked() {
                                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                    self.queue_paths(&[folder]);
                                }
                                ui.close();
                            }
                            if ui.button("Paste from clipboard").clicked() {
                                self.open_clipboard_modal();
                                ui.close();
                            }
                        });

                    if compact_composer_icon(
                        ui,
                        &p,
                        theme::IconKind::Clipboard,
                        self.clipboard_modal.is_some(),
                        "Share clipboard",
                    )
                    .clicked()
                    {
                        self.open_clipboard_modal();
                    }

                    let trailing_w = if show_history { 134. } else { 102. };
                    let input_w =
                        (ui.available_width() - trailing_w * text_scale_factor()).max(100.);
                    let input_resp = egui::Frame::new()
                        .inner_margin(Margin::symmetric(SM as i8, 5))
                        .show(ui, |ui| {
                            ui.add_sized(
                                [input_w - SM, 20.],
                                egui::TextEdit::multiline(&mut self.compose_text)
                                    .desired_width(input_w - SM)
                                    .frame(false)
                                    .hint_text(
                                        RichText::new(if self.peer.is_some() {
                                            "Message, paste a link or drop files…"
                                        } else {
                                            "Pair a device to start sharing"
                                        })
                                        .color(p.on_surface_variant),
                                    )
                                    .desired_rows(1),
                            )
                        })
                        .inner;

                    if show_history
                        && compact_composer_icon(
                            ui,
                            &p,
                            IconKind::History,
                            false,
                            "Transfer history",
                        )
                        .clicked()
                    {
                        self.workspace_subview = WorkspaceSubView::History;
                    }
                    if compact_composer_icon(
                        ui,
                        &p,
                        IconKind::Mini,
                        false,
                        "Mini window (Ctrl+M)",
                    )
                    .clicked()
                    {
                        self.enter_mini(ctx);
                    }

                    let has_text = !self.compose_text.trim().is_empty();
                    let has_files = !self.staged_files.is_empty();
                    let send_enabled = self.peer.is_some()
                        && (has_files || (has_text && self.pending_note_inbox_id.is_none()));

                    let enter_pressed = self.tab == NavTab::Workspace
                        && self.navigation.finder.is_none()
                        && input_resp.has_focus()
                        && ctx.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
                    if enter_pressed && !send_enabled {
                        while self.compose_text.ends_with('\n') || self.compose_text.ends_with('\r')
                        {
                            self.compose_text.pop();
                        }
                    }

                    let clicked = send_capsule_button(ui, &p, send_enabled).clicked();
                    if send_enabled && (clicked || enter_pressed) {
                        if has_files {
                            self.send_staged_files(ctx);
                        }
                        let raw_trimmed = self.compose_text.trim().to_string();
                        if !raw_trimmed.is_empty() && self.pending_note_inbox_id.is_none() {
                            let full_text = if let Some(q) = self.reply_quote.take() {
                                format!("> {q}\n{raw_trimmed}")
                            } else {
                                raw_trimmed
                            };
                            self.pending_note_inbox_id =
                                self.send_share_item(ctx, Share::Text { text: full_text }, None);
                        }
                    }
                });
            });
        resp.response.rect
    }

    pub(super) fn render_drag_overlay(&self, ctx: &egui::Context) {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return;
        }
        let p = self.palette;
        let screen = ctx.viewport_rect();
        egui::Area::new(egui::Id::new("drag_hover_overlay"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::hover());
                ui.painter().rect_filled(rect, CornerRadius::ZERO, SCRIM);
                let box_rect = rect.shrink(TOP_BAR);
                ui.painter().rect(
                    box_rect,
                    CornerRadius::same(R_LG),
                    p.surface_container,
                    Stroke::NONE,
                    egui::StrokeKind::Inside,
                );
                let msg =
                    if self.tab == NavTab::Files && self.files_tab == FilesSubTab::PairedDevice {
                        "Drop files to upload to the selected paired folder"
                    } else {
                        "Drop files or folders to attach in Workspace"
                    };
                ui.painter().text(
                    box_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    msg,
                    Type::HeadlineMd.font(),
                    p.primary,
                );
            });
    }
}

fn compact_composer_icon(
    ui: &mut egui::Ui,
    p: &Palette,
    kind: IconKind,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tooltip)
    });
    let hover = transition(ui.ctx(), response.id.with("c_icon"), response.hovered());
    let color = if active {
        ui.painter().rect_filled(rect, R_FULL, p.primary_container);
        p.on_primary_container
    } else {
        ui.painter()
            .rect_filled(rect, R_FULL, p.on_surface.gamma_multiply(0.10 * hover));
        p.on_surface_variant.lerp_to_gamma(p.on_surface, hover)
    };
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            R_FULL,
            Stroke::new(FOCUS, p.primary),
            egui::StrokeKind::Outside,
        );
    }
    paint_icon(ui.painter(), rect.shrink(6.5), kind, color);
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn send_capsule_button(ui: &mut egui::Ui, p: &Palette, enabled: bool) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap("Send".to_owned(), Type::LabelMd.font(), p.on_primary_container);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + 28., 30.),
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, "Send"));
    let hover = transition(ui.ctx(), resp.id.with("send_cap"), enabled && resp.hovered());
    let (fill, fg) = if enabled {
        (
            p.primary_container
                .lerp_to_gamma(p.on_primary_container, hover * 0.10),
            p.on_primary_container,
        )
    } else {
        (p.surface_container_highest, p.on_surface_variant)
    };
    ui.painter().rect_filled(rect, R_FULL, fill);
    ui.painter()
        .galley_with_override_text_color(rect.center() - galley.size() * 0.5, galley, fg);
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(FOCUS),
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

fn latest_dock_button(ui: &mut egui::Ui, p: &Palette) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap("Latest".to_owned(), Type::LabelSm.font(), p.on_surface);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + 34., 32.),
        egui::Sense::click(),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Latest"));
    let hover = transition(ui.ctx(), resp.id.with("latest_dock"), resp.hovered());
    let fill = p
        .surface_container_high
        .lerp_to_gamma(p.on_surface, hover * 0.08);
    ui.painter().rect_filled(rect, R_FULL, fill);
    paint_icon(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 14., rect.center().y),
            Vec2::splat(13.),
        ),
        IconKind::ArrowDown,
        p.on_surface,
    );
    ui.painter().galley_with_override_text_color(
        egui::pos2(rect.left() + 24., rect.center().y - galley.size().y * 0.5),
        galley,
        p.on_surface,
    );
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(FOCUS),
            R_FULL,
            Stroke::new(FOCUS, p.primary),
            egui::StrokeKind::Outside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
