use super::*;

impl MeldHopApp {
    pub(super) fn render_downloads(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;

        egui::Frame::new()
            .fill(p.surface)
            .inner_margin(Margin::same(XL as i8))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("downloads_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            components::section_heading(
                                ui,
                                &p,
                                "Download handoff & continuity",
                                Some("Share a URL to your phone or run resumable HTTPS downloads verified with Range, ETag, and SHA-256."),
                            );
                            ui.add_space(MD);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("URL:").role(Type::BodySm).color(p.on_surface_variant));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.dl_url_input)
                                        .hint_text("https://example.com/archive.zip")
                                        .desired_width(TOOLBAR),
                                );
                            });
                            ui.add_space(SM);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Filename:")
                                        .role(Type::BodySm)
                                        .color(p.on_surface_variant),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.dl_filename_input)
                                        .hint_text("Optional display filename")
                                        .desired_width(PREVIEW_WIDTH),
                                );
                            });
                            ui.add_space(MD);
                            let can_send =
                                self.peer.is_some() && !self.dl_url_input.trim().is_empty();
                            if components::primary_button(
                                ui,
                                &p,
                                can_send,
                                "Send download link",
                            )
                            .clicked()
                            {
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

                        ui.add_space(MD);
                        let peer_name = self.peer_label().to_string();
                        let handoffs = self.download_handoffs.clone();
                        if handoffs.is_empty() {
                            ui.label(
                                RichText::new("No download links shared yet.")
                                    .role(Type::BodyMd)
                                    .color(p.on_surface_variant),
                            );
                            return;
                        }
                        for (idx, dl) in handoffs.iter().enumerate() {
                            components::surface_card(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let title = dl.filename.as_deref().unwrap_or(&dl.url);
                                ui.label(
                                    RichText::new(title)
                                        .role(Type::TitleSm)
                                        .color(p.on_surface),
                                );
                                ui.label(
                                    RichText::new(&dl.url)
                                        .role(Type::BodySm)
                                        .color(p.primary),
                                );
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
                                ui.add_space(XS);
                                ui.label(
                                    RichText::new(format!(
                                        "{dir_label}{total_str}{} · {} · {}",
                                        if dl.resumable { " · Resumable" } else { "" },
                                        if dl.status == "received_handoff" { "Link received" } else { dl.status.as_str() },
                                        components::format_time_short(&dl.created_at)
                                    ))
                                    .role(Type::BodySm)
                                    .color(p.on_surface_variant),
                                );
                                let dl_dir = crate::download_manager::download_dir(&self.root, dl.id);
                                let offer =
                                    crate::download_manager::partial_offer(&dl_dir, &dl.url).ok();
                                if let Some((
                                    Share::DownloadPartial {
                                        bytes_done: p_bytes,
                                        total_bytes: p_total,
                                        ..
                                    },
                                    _,
                                    _,
                                )) = offer.clone()
                                {
                                    let frac = if p_total > 0 {
                                        (p_bytes as f32 / p_total as f32).clamp(0.0, 1.0)
                                    } else {
                                        0.0
                                    };
                                    ui.add_space(XS);
                                    ui.add(
                                        egui::ProgressBar::new(frac)
                                            .desired_width(PREVIEW_WIDTH)
                                            .text(format!(
                                                "Checkpoint: {} / {}",
                                                format_bytes(p_bytes),
                                                format_bytes(p_total)
                                            )),
                                    );
                                    if dl.status == "Restart required" {
                                        ui.label(
                                            RichText::new("Resource changed or Range ignored on server. Use Restart cleanly.")
                                                .role(Type::BodySm)
                                                .color(p.error),
                                        );
                                    }
                                } else if let Some((_path, sha, total)) =
                                    crate::download_manager::completed_file(&dl_dir)
                                {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(format!("Complete · {} · SHA-256", format_bytes(total)))
                                                .role(Type::BodySm)
                                                .color(p.on_surface_variant),
                                        );
                                        ui.label(RichText::new(sha.chars().take(12).collect::<String>())
                                            .role(Type::MonoSm).color(p.on_surface))
                                            .on_hover_text(RichText::new(sha).role(Type::MonoSm));
                                    });
                                }
                                ui.add_space(SM);
                                ui.horizontal_wrapped(|ui| {
                                    if dl.url.to_ascii_lowercase().starts_with("https://") {
                                        if let Some((completed_path, _, _)) =
                                            crate::download_manager::completed_file(&dl_dir)
                                        {
                                            if components::primary_button(ui, &p, true, "Open file")
                                                .clicked()
                                                && let Err(e) =
                                                    storage::open_local_file(&completed_path)
                                            {
                                                self.error_banner = e.to_string();
                                            }
                                            if components::secondary_button(
                                                ui,
                                                &p,
                                                "Show in folder",
                                            )
                                            .clicked()
                                                && let Err(e) =
                                                    storage::reveal_local_file(&completed_path)
                                            {
                                                self.error_banner = e.to_string();
                                            }
                                            if components::secondary_button(
                                                ui,
                                                &p,
                                                "Restart cleanly",
                                            )
                                            .clicked()
                                            {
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
                                        } else if let Some(pause_flag) =
                                            self.active_downloads.get(&dl.id)
                                        {
                                            if components::secondary_button(ui, &p, "Pause").clicked()
                                            {
                                                pause_flag.store(true, Ordering::Relaxed);
                                            }
                                        } else if dl_dir.join("content.part").exists() {
                                            let p_bytes = offer.as_ref().map_or(0, |x| x.2);
                                            if offer.is_some()
                                                && dl.status != "Restart required"
                                                && components::primary_button(
                                                    ui,
                                                    &p,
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
                                            if components::secondary_button(
                                                ui,
                                                &p,
                                                "Restart cleanly",
                                            )
                                            .clicked()
                                            {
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
                                            if self
                                                .peer_features
                                                .as_ref()
                                                .is_some_and(|f| f.download_partial)
                                                && dl.status != "Restart required"
                                                && let Some((item, path, len)) = offer
                                                && components::soft_button(
                                                    ui,
                                                    &p,
                                                    true,
                                                    "Send partial to phone",
                                                )
                                                .clicked()
                                            {
                                                self.send_share_item_with_source(
                                                    ctx,
                                                    item,
                                                    Some((path, len)),
                                                    None,
                                                );
                                            }
                                        } else if components::primary_button(
                                            ui,
                                            &p,
                                            true,
                                            "Download on PC",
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
                                    }
                                    if components::soft_button(ui, &p, true, "Open in browser")
                                        .clicked()
                                        && let Err(e) = storage::open_validated_url(&dl.url)
                                    {
                                        self.error_banner = e.to_string();
                                    }
                                    let target = CopyFeedbackTarget::Download(idx);
                                    if components::secondary_button(ui, &p, "Copy URL").clicked() {
                                        self.copy_text_with_feedback(
                                            ctx,
                                            dl.url.clone(),
                                            target.clone(),
                                        );
                                    }
                                    if self.is_copied_recently(&target) {
                                        ui.label(
                                            RichText::new("Copied")
                                                .role(Type::LabelMd)
                                                .color(p.primary),
                                        );
                                    }
                                });
                            });
                            ui.add_space(SM);
                        }
                    });
            });
    }
}
