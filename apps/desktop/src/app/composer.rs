use super::*;

impl MeldHopApp {
    pub(super) fn render_workspace_composer(&mut self, ctx: &egui::Context) {
        let p = self.palette;

        egui::TopBottomPanel::bottom("workspace_composer")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(p.surface)
                    .inner_margin(Margin::symmetric(XL as i8, MD as i8)),
            )
            .show(ctx, |ui| {
                components::stream(ui, |ui| {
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
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if components::secondary_button(ui, &p, "×").clicked()
                                            {
                                                self.reply_quote = None;
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(SM);
                    }

                    // Inline staged attachment strip (shown only when attachments are staged)
                    if !self.staged_files.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = SM;
                            let mut remove_idx: Option<usize> = None;
                            for (idx, (name, _, size)) in self.staged_files.iter().enumerate() {
                                egui::Frame::new()
                                    .fill(p.surface_container)
                                    .corner_radius(CornerRadius::same(R_CHIP))
                                    .inner_margin(Margin::symmetric(SM as i8, XS as i8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let tag = components::file_type_tag(name, "file");
                                            ui.label(
                                                RichText::new(tag)
                                                    .role(Type::LabelMd)
                                                    .color(p.primary),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{name} ({})",
                                                    format_bytes(*size)
                                                ))
                                                .role(Type::BodySm)
                                                .color(p.on_surface),
                                            );
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("×")
                                                            .role(Type::BodySm)
                                                            .color(p.on_surface_variant),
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
                                if self.staged_files.is_empty()
                                    && !self.compose_text.trim().is_empty()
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
                        ui.add_space(SM);
                    }

                    egui::Frame::new()
                        .fill(p.surface_container)
                        .inner_margin(SM as i8)
                        .corner_radius(R_FULL)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = SM;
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
                                            if let Some(files) = rfd::FileDialog::new().pick_files()
                                            {
                                                self.queue_paths(&files);
                                            }
                                            ui.close();
                                        }
                                        if ui.button("Attach folder…").clicked() {
                                            if let Some(folder) =
                                                rfd::FileDialog::new().pick_folder()
                                            {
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
                                    (ui.available_width() - (ROW * 2. + MD)).max(INPUT_MIN);
                                let input_resp = egui::Frame::new()
                                    .fill(p.surface_container)
                                    .corner_radius(CornerRadius::same(R_CARD))
                                    .inner_margin(Margin::symmetric(MD as i8, SM as i8))
                                    .show(ui, |ui| {
                                        ui.add_sized(
                                            [input_w - XL, XL],
                                            egui::TextEdit::multiline(&mut self.compose_text)
                                                .desired_width(input_w - XL)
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
                                    && (has_files
                                        || (has_text && self.pending_note_inbox_id.is_none()));

                                let enter_pressed = input_resp.has_focus()
                                    && ctx.input(|i| {
                                        i.key_pressed(egui::Key::Enter) && !i.modifiers.shift
                                    });
                                if enter_pressed && !send_enabled {
                                    // Trim trailing accidental newline added by Enter when empty
                                    while self.compose_text.ends_with('\n')
                                        || self.compose_text.ends_with('\r')
                                    {
                                        self.compose_text.pop();
                                    }
                                }

                                let clicked =
                                    components::primary_button(ui, &p, send_enabled, "Send")
                                        .clicked();
                                if send_enabled && (clicked || enter_pressed) {
                                    if has_files {
                                        self.send_staged_files(ctx);
                                    }
                                    let raw_trimmed = self.compose_text.trim().to_string();
                                    if !raw_trimmed.is_empty()
                                        && self.pending_note_inbox_id.is_none()
                                    {
                                        let full_text = if let Some(q) = self.reply_quote.take() {
                                            format!("> {q}\n{raw_trimmed}")
                                        } else {
                                            raw_trimmed
                                        };
                                        self.pending_note_inbox_id = self.send_share_item(
                                            ctx,
                                            Share::Text { text: full_text },
                                            None,
                                        );
                                    }
                                }
                            });
                        });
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
