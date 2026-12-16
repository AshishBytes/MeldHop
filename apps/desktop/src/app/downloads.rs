use super::*;
impl NexRelayApp {
    pub(super) fn render_downloads(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Frame::new()
            .fill(BG_WORKSPACE)
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("downloads_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("DOWNLOADS")
                                .size(10.5)
                                .color(TEXT_TAG)
                                .family(semibold()).strong(),
                        );
                        ui.label(
                            RichText::new("Send a download link")
                                .size(17.0)
                                .color(TEXT_PRIMARY)
                                .family(semibold()).strong(),
                        );
                        ui.add_space(10.0);
                        card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("Link handoff")
                                    .size(14.5)
                                    .color(TEXT_PRIMARY)
                                    .family(semibold()).strong(),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new("Send a download link to your phone or run Windows HTTPS downloads with Range, ETag, and SHA-256 checkpoint resume.")
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                            );
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("URL:").size(12.5).color(TEXT_MUTED));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.dl_url_input)
                                        .hint_text("https://example.com/archive.zip")
                                        .desired_width(360.0),
                                );
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Filename:").size(12.5).color(TEXT_MUTED));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.dl_filename_input)
                                        .hint_text("Optional display filename")
                                        .desired_width(260.0),
                                );
                            });
                            ui.add_space(10.0);
                            let can_send = !self.dl_url_input.trim().is_empty();
                            if primary_button(ui, can_send, "Send download link").clicked() {
                                let url = self.dl_url_input.trim().to_string();
                                let filename = {
                                    let f = self.dl_filename_input.trim();
                                    (!f.is_empty()).then(|| f.to_string())
                                };
                                if self
                                    .send_share_item(
                                        ctx,
                                        Share::DownloadHandoff {
                                            url,
                                            filename,
                                            bytes_done: 0,
                                            total_bytes: None,
                                            resumable: false,
                                        },
                                        None,
                                    )
                                    .is_some()
                                {
                                    self.dl_url_input.clear();
                                    self.dl_filename_input.clear();
                                }
                            }
                        });

                        ui.add_space(12.0);
                        let peer_name = self.peer_label().to_string();
                        let handoffs = self.download_handoffs.clone();
                        if handoffs.is_empty() {
                            card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new("No download links shared yet.")
                                        .size(13.0)
                                        .color(TEXT_MUTED),
                                );
                            });
                            return;
                        }
                        for (idx, dl) in handoffs.iter().enumerate() {
                            card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let title = dl.filename.as_deref().unwrap_or(&dl.url);
                                ui.label(
                                    RichText::new(title)
                                        .size(13.5)
                                        .color(TEXT_PRIMARY)
                                        .family(semibold()).strong(),
                                );
                                ui.label(RichText::new(&dl.url).size(12.0).color(BLUE_DARK));
                                let dir_label = if dl.direction == "sent" {
                                    format!("To {peer_name}")
                                } else {
                                    format!("From {peer_name}")
                                };
                                let total_str = dl
                                    .total_bytes
                                    .filter(|t| *t > 0)
                                    .map(|t| {
                                        if dl.bytes_done > 0 {
                                            format!(
                                                " · {} / {}",
                                                format_bytes(dl.bytes_done.max(0) as u64),
                                                format_bytes(t.max(0) as u64)
                                            )
                                        } else {
                                            format!(" · {}", format_bytes(t.max(0) as u64))
                                        }
                                    })
                                    .unwrap_or_default();
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(format!(
                                        "{dir_label}{total_str}{} · Status: {} · {}",
                                        if dl.resumable { " · Resumable" } else { "" },
                                        dl.status,
                                        dl.created_at
                                    ))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                                );
                                let dl_dir = crate::download_manager::download_dir(&self.root, dl.id);
                                let offer=crate::download_manager::partial_offer(&dl_dir,&dl.url).ok();
                                if let Some((Share::DownloadPartial{bytes_done:p_bytes,total_bytes:p_total,..},_,_))=offer.clone() {
                                    let frac = if p_total > 0 {
                                        (p_bytes as f32 / p_total as f32).clamp(0.0, 1.0)
                                    } else {
                                        0.0
                                    };
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::ProgressBar::new(frac)
                                            .desired_width(260.0)
                                            .text(format!(
                                                "Checkpoint: {} / {}",
                                                format_bytes(p_bytes),
                                                format_bytes(p_total)
                                            )),
                                    );
                                    if dl.status == "Restart required" {
                                        ui.label(
                                            RichText::new("Resource changed or Range ignored on server. Use Restart cleanly.")
                                                .size(11.5)
                                                .color(RED_TEXT),
                                        );
                                    }
                                } else if let Some((_path, sha, total)) =
                                    crate::download_manager::completed_file(&dl_dir)
                                {
                                    ui.label(
                                        RichText::new(format!(
                                            "Verified complete ({}) · SHA-256 {}",
                                            format_bytes(total),
                                            &sha[..12.min(sha.len())]
                                        ))
                                        .size(11.5)
                                        .color(EMERALD_TEXT),
                                    );
                                }
                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    if dl.url.to_ascii_lowercase().starts_with("https://") {
                                        if let Some((completed_path, _, _)) =
                                            crate::download_manager::completed_file(&dl_dir)
                                        {
                                            if primary_button(ui, true, "Open file").clicked()
                                                && let Err(e) = storage::open_local_file(&completed_path)
                                            {
                                                self.error_banner = e.to_string();
                                            }
                                            if secondary_button(ui, "Show in folder").clicked()
                                                && let Err(e) = storage::reveal_local_file(&completed_path)
                                            {
                                                self.error_banner = e.to_string();
                                            }
                                            if secondary_button(ui, "Restart cleanly").clicked() {
                                                let pause = net::spawn_managed_download(
                                                    &self.runtime,
                                                    dl.id,
                                                    dl.url.clone(),
                                                    dl.filename.clone(),
                                                    true,
                                                    self.root.clone(),
                                                    self.events(ctx),
                                                );
                                                self.active_downloads.insert(dl.id, pause);
                                            }
                                        } else if let Some(pause_flag) = self.active_downloads.get(&dl.id) {
                                            if secondary_button(ui, "Pause").clicked() {
                                                pause_flag.store(true, Ordering::Relaxed);
                                            }
                                        } else if dl_dir.join("content.part").exists() {
                                            let p_bytes=offer.as_ref().map_or(0,|x|x.2);
                                            if offer.is_some() && dl.status != "Restart required"
                                                && primary_button(
                                                    ui,
                                                    true,
                                                    &format!("Resume ({})", format_bytes(p_bytes)),
                                                )
                                                .clicked()
                                            {
                                                let pause = net::spawn_managed_download(
                                                    &self.runtime,
                                                    dl.id,
                                                    dl.url.clone(),
                                                    dl.filename.clone(),
                                                    false,
                                                    self.root.clone(),
                                                    self.events(ctx),
                                                );
                                                self.active_downloads.insert(dl.id, pause);
                                            }
                                            if secondary_button(ui, "Restart cleanly").clicked() {
                                                let pause = net::spawn_managed_download(
                                                    &self.runtime,
                                                    dl.id,
                                                    dl.url.clone(),
                                                    dl.filename.clone(),
                                                    true,
                                                    self.root.clone(),
                                                    self.events(ctx),
                                                );
                                                self.active_downloads.insert(dl.id, pause);
                                            }
                                            if self.peer_features.as_ref().is_some_and(|f|f.download_partial)
                                                && dl.status!="Restart required"
                                                && let Some((item,path,len))=offer
                                                && soft_blue_button(ui,"Send partial to phone").clicked() {
                                                self.send_share_item_with_source(ctx,item,Some((path,len)),None);
                                            }
                                        } else if primary_button(ui, true, "Download on PC").clicked() {
                                            let pause = net::spawn_managed_download(
                                                &self.runtime,
                                                dl.id,
                                                dl.url.clone(),
                                                dl.filename.clone(),
                                                false,
                                                self.root.clone(),
                                                self.events(ctx),
                                            );
                                            self.active_downloads.insert(dl.id, pause);
                                        }
                                    }
                                    if soft_blue_button(ui, "Open in browser").clicked()
                                        && let Err(e) = storage::open_validated_url(&dl.url)
                                    {
                                        self.error_banner = e.to_string();
                                    }
                                    let target = CopyFeedbackTarget::Download(idx);
                                    if secondary_button(ui, "Copy URL").clicked() {
                                        self.copy_text_with_feedback(
                                            ctx,
                                            dl.url.clone(),
                                            target.clone(),
                                        );
                                    }
                                    if self.is_copied_recently(&target) {
                                        ui.label(
                                            RichText::new("Copied")
                                                .size(12.0)
                                                .color(EMERALD_TEXT)
                                                .family(semibold()).strong(),
                                        );
                                    }
                                });
                            });
                            ui.add_space(8.0);
                        }
                    });
            });
    }
}
