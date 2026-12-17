use super::*;

impl MeldHopApp {
    pub(super) fn render_workspace_composer(&mut self, ctx: &egui::Context) {
        let p = self.palette;

        egui::TopBottomPanel::bottom("workspace_composer")
            .frame(
                egui::Frame::new()
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .inner_margin(Margin::symmetric(20, 10)),
            )
            .show(ctx, |ui| {
                // Optional reply quote strip
                if let Some(quote) = self.reply_quote.clone() {
                    egui::Frame::new()
                        .fill(p.elevated)
                        .stroke(Stroke::new(1.0_f32, p.soft_primary_border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("Replying to: {quote}"))
                                        .size(12.0)
                                        .color(p.text_secondary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if components::secondary_button(ui, &p, "×").clicked() {
                                            self.reply_quote = None;
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(6.0);
                }

                // Inline staged attachment strip (shown only when attachments are staged)
                if !self.staged_files.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let mut remove_idx: Option<usize> = None;
                        for (idx, (name, _, size)) in self.staged_files.iter().enumerate() {
                            egui::Frame::new()
                                .fill(p.soft_primary_bg)
                                .stroke(Stroke::new(1.0_f32, p.soft_primary_border))
                                .corner_radius(CornerRadius::same(9))
                                .inner_margin(Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let tag = components::file_type_tag(name, "file");
                                        ui.label(
                                            RichText::new(tag)
                                                .size(10.5)
                                                .color(p.accent_text)
                                                .family(semibold()),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{name} ({})",
                                                format_bytes(*size)
                                            ))
                                            .size(12.0)
                                            .color(p.text_primary),
                                        );
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("×")
                                                        .size(12.5)
                                                        .color(p.text_secondary),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            remove_idx = Some(idx);
                                        }
                                    });
                                });
                        }
                        if let Some(i) = remove_idx {
                            self.staged_files.remove(i);
                            if self.staged_files.is_empty() && !self.compose_text.trim().is_empty()
                            {
                                self.attachment_removed_hint = true;
                            }
                        }
                        if self.staged_files.len() > 1
                            && components::secondary_button(ui, &p, "Clear all").clicked()
                        {
                            self.staged_files.clear();
                        }
                    });
                    ui.add_space(6.0);
                }

                // Clean single-row bottom composer: [+] [Clipboard] [Input...] [Send]
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let attach_id = ui.make_persistent_id("composer_attach_popup");
                    let attach_open = egui::Popup::is_id_open(ctx, attach_id);
                    let attach_btn = components::icon_button(
                        ui,
                        &p,
                        theme::IconKind::Plus,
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

                    let input_w = (ui.available_width() - 92.0).max(120.0);
                    let input_resp = egui::Frame::new()
                        .fill(p.bg)
                        .stroke(Stroke::new(1.0_f32, p.border_strong))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.add_sized(
                                [input_w - 20.0, 22.0],
                                egui::TextEdit::multiline(&mut self.compose_text)
                                    .desired_width(input_w - 20.0)
                                    .frame(false)
                                    .hint_text(
                                        RichText::new(if self.peer.is_some() {
                                            "Write a message, paste a link or image (Enter to send)"
                                        } else {
                                            "Pair a device under Devices to send messages or files"
                                        })
                                        .color(p.text_muted),
                                    )
                                    .desired_rows(1),
                            )
                        })
                        .inner;

                    let has_text = !self.compose_text.trim().is_empty();
                    let has_files = !self.staged_files.is_empty();
                    let send_enabled = self.peer.is_some()
                        && (has_files || (has_text && self.pending_note_inbox_id.is_none()));

                    let enter_pressed = input_resp.has_focus()
                        && ctx.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
                    if enter_pressed && !send_enabled {
                        // Trim trailing accidental newline added by Enter when empty
                        while self.compose_text.ends_with('\n') || self.compose_text.ends_with('\r')
                        {
                            self.compose_text.pop();
                        }
                    }

                    let clicked =
                        components::primary_button(ui, &p, send_enabled, "Send").clicked();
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
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(110));
                let box_rect = rect.shrink(48.0);
                ui.painter().rect(
                    box_rect,
                    CornerRadius::same(16),
                    p.soft_primary_bg,
                    Stroke::new(2.0_f32, p.primary),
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
                    egui::FontId::new(16.0, semibold()),
                    p.accent_text,
                );
            });
    }
}
