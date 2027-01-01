use super::*;

impl MeldHopApp {
    pub(super) fn render_workspace_composer(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let look = active_look();
        let bar_fill = visual::frosted_fill(
            if p.is_dark {
                p.surface_container_low
            } else {
                p.surface_container_lowest
            },
            look.bar_alpha(p.is_dark),
            p.is_dark,
        );
        let bar_border = if high_contrast_enabled() {
            Stroke::new(1.5_f32, p.outline)
        } else {
            Stroke::new(
                1.0_f32,
                if p.is_dark {
                    Color32::from_white_alpha((look.border_alpha * 220.0).clamp(0.0, 255.0) as u8)
                } else {
                    Color32::from_black_alpha((look.border_alpha * 130.0).clamp(0.0, 255.0) as u8)
                },
            )
        };

        let bar = egui::TopBottomPanel::bottom("workspace_composer")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .outer_margin(Margin::from(egui::vec2(MD, SM)))
                    .inner_margin(Margin::symmetric(LG as i8, MD as i8))
                    .corner_radius(CornerRadius::same(look.panel_radius))
                    .stroke(bar_border)
                    .shadow(visual::soft_shadow(&p, look.shadow_strength * 0.85))
                    .fill(bar_fill),
            )
            .show(ctx, |ui| {
                let width = if ui.available_width() >= 855. {
                    226.
                } else {
                    60.
                };
                let gap = ui.spacing().item_spacing.x;
                let free = ui.available_width() - width - gap;
                let show_history = free > 750.;
                let tools = if show_history { 100. } else { 52. };
                let compose = (free - tools).min(STREAM_MAX);
                let inset = ((free - tools - compose) * 0.5).max(0.);
                if self.reply_quote.is_some() || !self.staged_files.is_empty() {
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 36.),
                        egui::Layout::left_to_right(egui::Align::Min),
                        |ui| {
                            ui.add_space(width + gap + inset);
                            ui.allocate_ui_with_layout(
                                egui::vec2(compose, 36.),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(compose);
                                    self.composer_attachments(ui);
                                },
                            );
                        },
                    );
                }
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 58.),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        self.composer_target(ui, width);
                        ui.add_space(inset);
                        ui.allocate_ui_with_layout(
                            egui::vec2(compose, 58.),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(compose);
                                self.compose_draft(ui, ctx);
                            },
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if components::icon_button(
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
                            if show_history
                                && components::icon_button(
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
                        });
                    },
                );
            });
        let rect = bar.response.rect;
        let painter = ctx.layer_painter(bar.response.layer_id);
        if let Some(active) = &self.active_transfer {
            active.paint_progress(
                &painter,
                rect.shrink2(egui::vec2(MD, 0.))
                    .with_max_y(rect.top() + 3.),
                &p,
            );
        }
    }

    fn composer_target(&mut self, ui: &mut egui::Ui, width: f32) {
        let p = self.palette;
        let badge = self.status_badge();
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 58.), egui::Sense::click());
        let name = self
            .peer
            .as_ref()
            .map_or("Add device", |peer| peer.name.as_str());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Device details")
        });
        let hover = transition(ui.ctx(), response.id.with("target"), response.hovered());
        let tile = egui::Rect::from_center_size(
            rect.left_center() + egui::vec2(27., 0.),
            Vec2::splat(50. + hover * 3.),
        );
        mini::device_tile(ui.painter(), tile, &p, IconKind::Devices);
        let dot = tile.right_bottom() - Vec2::splat(3.);
        let look = active_look();
        let dot_ring = visual::frosted_fill(
            if p.is_dark {
                p.surface_container_low
            } else {
                p.surface_container_lowest
            },
            look.bar_alpha(p.is_dark),
            p.is_dark,
        );
        ui.painter().circle_filled(dot, 7., dot_ring);
        ui.painter().circle_filled(dot, 4.5, badge.dot);
        if width > 100. {
            let area = rect.with_min_x(tile.right() + MD);
            let text = ui.painter().with_clip_rect(area);
            for (label, y, role, fg) in [
                (name, -10., Type::TitleSm, p.on_surface),
                (
                    badge.sidebar_sub.as_str(),
                    11.,
                    Type::BodySm,
                    p.on_surface_variant,
                ),
            ] {
                text.text(
                    area.left_center() + egui::vec2(0., y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    role.font(),
                    fg,
                );
            }
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                R_CHIP,
                Stroke::new(FOCUS, p.primary),
                egui::StrokeKind::Inside,
            );
        }
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{name} · {}", badge.text))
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

    fn compose_draft(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let look = active_look();
        let pill_fill = if p.is_dark {
            Color32::from_white_alpha(12)
        } else {
            p.surface_container
        };
        let pill_stroke = Stroke::new(
            if high_contrast_enabled() { 1.5_f32 } else { 1.0_f32 },
            if high_contrast_enabled() {
                p.outline
            } else if p.is_dark {
                Color32::from_white_alpha((look.border_alpha * 190.0).clamp(0.0, 255.0) as u8)
            } else {
                Color32::from_black_alpha((look.border_alpha * 120.0).clamp(0.0, 255.0) as u8)
            },
        );
        egui::Frame::new()
            .fill(pill_fill)
            .stroke(pill_stroke)
            .inner_margin(Margin::symmetric(SM as i8, XS as i8))
            .corner_radius(CornerRadius::same(26))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = SM;
                    let attach_id = ui.make_persistent_id("composer_attach_popup");
                    let attach_open = egui::Popup::is_id_open(ctx, attach_id);
                    let attach_btn = components::icon_button(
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

                    if components::icon_button(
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

                    let input_w =
                        (ui.available_width() - 110. * text_scale_factor()).max(INPUT_MIN);
                    let input_resp = egui::Frame::new()
                        .inner_margin(Margin::symmetric(SM as i8, SM as i8))
                        .show(ui, |ui| {
                            ui.add_sized(
                                [input_w - LG, XL],
                                egui::TextEdit::multiline(&mut self.compose_text)
                                    .desired_width(input_w - LG)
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

                    let has_text = !self.compose_text.trim().is_empty();
                    let has_files = !self.staged_files.is_empty();
                    let send_enabled = self.peer.is_some()
                        && (has_files || (has_text && self.pending_note_inbox_id.is_none()));

                    let enter_pressed = self.tab == NavTab::Workspace
                        && self.navigation.finder.is_none()
                        && input_resp.has_focus()
                        && ctx.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
                    if enter_pressed && !send_enabled {
                        // Trim trailing accidental newline added by Enter when empty
                        while self.compose_text.ends_with('\n') || self.compose_text.ends_with('\r')
                        {
                            self.compose_text.pop();
                        }
                    }

                    let clicked = components::send_button(ui, &p, send_enabled).clicked();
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
