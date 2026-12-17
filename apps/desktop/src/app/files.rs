use super::*;

impl MeldHopApp {
    pub(super) fn render_files(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let peer_name = self.peer_label().to_string();
        let badge = self.status_badge();
        let online = self.is_peer_online();

        components::header_bar_frame(&p).show(ui, |ui| {
            ui.set_min_height(34.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Files")
                        .size(16.0)
                        .color(p.text_primary)
                        .family(semibold())
                        .strong(),
                );
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (sub, label) in [
                        (FilesSubTab::PairedDevice, "Paired device"),
                        (FilesSubTab::ThisDevice, "This device"),
                        (FilesSubTab::SharedFolders, "Shared folders"),
                        (FilesSubTab::FolderSync, "Folder sync"),
                        (FilesSubTab::Downloads, "Downloads"),
                        (FilesSubTab::Favorites, "Favorites"),
                    ] {
                        if components::filter_pill(ui, &p, self.files_tab == sub, label).clicked() {
                            self.files_tab = sub;
                            if matches!(
                                sub,
                                FilesSubTab::PairedDevice
                                    | FilesSubTab::SharedFolders
                                    | FilesSubTab::FolderSync
                                    | FilesSubTab::Favorites
                            ) {
                                self.maybe_fetch_phone_roots(ctx);
                            }
                        }
                    }
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let status_text = if self.peer.is_none() {
                        "No device".to_string()
                    } else if online {
                        format!("{peer_name} · Connected")
                    } else {
                        format!("{peer_name} · Offline")
                    };
                    components::pill_badge(
                        ui,
                        &status_text,
                        badge.bg,
                        badge.border,
                        badge.text_color,
                        Some(badge.dot),
                    );
                });
            });
        });
        components::draw_bottom_border(ui, &p);

        if let Some((detail, at)) = self.copied_to_pc_toast.clone()
            && at.elapsed() < Duration::from_secs(5)
        {
            egui::Frame::new()
                .fill(p.bg)
                .inner_margin(Margin::symmetric(20, 6))
                .show(ui, |ui| {
                    components::pill_badge(
                        ui,
                        &format!("Saved · {detail}"),
                        p.success_bg,
                        p.success_border,
                        p.success,
                        Some(p.success),
                    );
                });
        }

        if !self.error_banner.is_empty() {
            egui::Frame::new()
                .fill(p.bg)
                .inner_margin(Margin::symmetric(20, 6))
                .show(ui, |ui| self.render_error_banner(ui));
        }

        match self.files_tab {
            FilesSubTab::PairedDevice => self.render_remote_explorer(ui, ctx, false),
            FilesSubTab::Favorites => self.render_remote_explorer(ui, ctx, true),
            FilesSubTab::ThisDevice => self.render_this_device_explorer(ui),
            FilesSubTab::SharedFolders => self.render_shared_folders_overview(ui, ctx),
            FilesSubTab::FolderSync => self.render_folder_sync(ui),
            FilesSubTab::Downloads => self.render_downloads(ui, ctx),
        }
    }

    fn render_remote_explorer(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        favorites_only: bool,
    ) {
        let p = self.palette;
        if self.peer.is_none() {
            egui::Frame::new()
                .fill(p.bg)
                .inner_margin(Margin::same(20))
                .show(ui, |ui| {
                    components::surface_card(&p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(
                                "Pair your phone under Devices to browse granted folders.",
                            )
                            .size(13.5)
                            .color(p.text_secondary),
                        );
                    });
                });
            return;
        }

        let peer_name = self.peer_label().to_string();
        let avail_h = ui.available_height();
        let avail_w = ui.available_width();
        let left_w = 228.0_f32.min((avail_w * 0.34).max(180.0));
        let right_w = (avail_w - left_w).max(220.0);
        let online = self.is_peer_online();

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;

            // Left Tree / Roots Pane
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::new()
                        .fill(p.surface)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_min_height(avail_h - 28.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(if favorites_only {
                                            "Favorite folders".into()
                                        } else {
                                            format!("{peer_name} roots")
                                        })
                                        .size(13.0)
                                        .color(p.text_primary)
                                        .family(semibold()),
                                    )
                                    .truncate(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if online
                                            && components::icon_button(
                                                ui,
                                                &p,
                                                theme::IconKind::Refresh,
                                                false,
                                                "Refresh granted roots",
                                            )
                                            .clicked()
                                            && let Some(peer) = self.peer.clone()
                                        {
                                            self.phone_browse_loading = true;
                                            self.phone_browse_error.clear();
                                            net::spawn_list_roots(
                                                &self.runtime,
                                                peer,
                                                self.effective_hint_ip(),
                                                self.events(ctx),
                                            );
                                        }
                                    },
                                );
                            });
                            ui.add_space(10.0);

                            egui::ScrollArea::vertical()
                                .id_salt("phone_roots_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let roots_clone = self.phone_roots.clone();
                                    let mut shown_any = false;
                                    for root in roots_clone {
                                        let is_fav = crate::roots::is_favorite_root(&self.db, &root.id);
                                        if (favorites_only || self.file_favs_only) && !is_fav {
                                            continue;
                                        }
                                        shown_any = true;
                                        let selected = self
                                            .phone_current_root
                                            .as_ref()
                                            .is_some_and(|r| r.id == root.id);
                                        let (fill, stroke, fg) = if selected {
                                            (
                                                p.soft_primary_bg,
                                                Stroke::new(1.0_f32, p.soft_primary_border),
                                                p.accent_text,
                                            )
                                        } else {
                                            (p.bg, Stroke::new(1.0_f32, p.border), p.text_primary)
                                        };
                                        let badge_txt = if root.writable { " · R/W" } else { "" };
                                        let label_txt = format!("{}{}", root.name, badge_txt);
                                        ui.horizontal(|ui| {
                                            let row_btn = egui::Button::new(
                                                RichText::new(&label_txt)
                                                    .size(12.5)
                                                    .color(fg)
                                                    .family(if selected {
                                                        semibold()
                                                    } else {
                                                        egui::FontFamily::Proportional
                                                    }),
                                            )
                                            .min_size(egui::vec2(
                                                (ui.available_width() - 32.0).max(80.0),
                                                32.0,
                                            ))
                                            .fill(fill)
                                            .stroke(stroke)
                                            .corner_radius(CornerRadius::same(8));
                                            if ui
                                                .add(row_btn)
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                                && let Some(peer) = self.peer.clone()
                                            {
                                                self.clear_folder_view();
                                                self.phone_current_root = Some(root.clone());
                                                self.phone_breadcrumbs.clear();
                                                self.phone_browse_loading = true;
                                                self.phone_browse_error.clear();
                                                net::spawn_list_folder(
                                                    &self.runtime,
                                                    peer,
                                                    self.effective_hint_ip(),
                                                    root.id.clone(),
                                                    None,
                                                    self.events(ctx),
                                                );
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(if is_fav { "★" } else { "☆" })
                                                            .size(14.0)
                                                            .color(if is_fav {
                                                                p.warning
                                                            } else {
                                                                p.text_muted
                                                            }),
                                                    )
                                                    .frame(false),
                                                )
                                                .on_hover_text("Toggle favorite")
                                                .clicked()
                                            {
                                                let _ = crate::roots::toggle_favorite_root(
                                                    &self.db, &root.id,
                                                );
                                            }
                                        });
                                        ui.add_space(4.0);
                                    }
                                    if !shown_any {
                                        ui.label(
                                            RichText::new(if favorites_only {
                                                "Star folders in Paired device to pin favorites here."
                                            } else {
                                                "No folders shared from phone yet. Open MeldHop on Android -> Files -> Grant folder."
                                            })
                                            .size(12.0)
                                            .color(p.text_secondary),
                                        );
                                    }
                                });

                            // Storage bar at bottom of left explorer rail
                            if let Some(listing) = &self.phone_listing
                                && let (Some(free), Some(total)) =
                                    (listing.free_bytes, listing.total_bytes)
                                && total > 0
                            {
                                let used = total.saturating_sub(free);
                                let frac = (used as f32 / total as f32).clamp(0.0, 1.0);
                                ui.add_space(12.0);
                                ui.separator();
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format!(
                                        "{} free of {}",
                                        format_bytes(free),
                                        format_bytes(total)
                                    ))
                                    .size(11.5)
                                    .color(p.text_secondary),
                                );
                                ui.add(egui::ProgressBar::new(frac).desired_width(ui.available_width()));
                            }
                        });
                },
            );

            // Right Directory Contents Pane
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::new()
                        .fill(p.bg)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .inner_margin(Margin::same(18))
                        .show(ui, |ui| {
                            ui.set_min_height(avail_h - 36.0);
                            if !self.phone_browse_error.is_empty() {
                                components::pill_badge(
                                    ui,
                                    &self.phone_browse_error,
                                    p.warning_bg,
                                    p.warning_border,
                                    p.warning,
                                    None,
                                );
                                ui.add_space(8.0);
                            }

                            let Some(root) = self.phone_current_root.clone() else {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(40.0);
                                    if self.phone_browse_loading {
                                        ui.spinner();
                                        ui.label("Loading folders…");
                                    } else {
                                        ui.label(
                                            RichText::new(
                                                "Select a folder on the left to inspect its contents.",
                                            )
                                            .size(13.5)
                                            .color(p.text_secondary),
                                        );
                                    }
                                });
                                return;
                            };

                            // Breadcrumb bar
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if components::soft_button(ui, &p, true, &root.name).clicked()
                                    && let Some(peer) = self.peer.clone()
                                {
                                    self.phone_breadcrumbs.clear();
                                    self.phone_browse_loading = true;
                                    net::spawn_list_folder(
                                        &self.runtime,
                                        peer,
                                        self.effective_hint_ip(),
                                        root.id.clone(),
                                        None,
                                        self.events(ctx),
                                    );
                                }
                                for (idx, (fid, fname)) in
                                    self.phone_breadcrumbs.clone().into_iter().enumerate()
                                {
                                    ui.label(RichText::new("›").color(p.text_muted));
                                    if components::secondary_button(ui, &p, &fname).clicked()
                                        && let Some(peer) = self.peer.clone()
                                    {
                                        self.phone_breadcrumbs.truncate(idx + 1);
                                        self.phone_browse_loading = true;
                                        net::spawn_list_folder(
                                            &self.runtime,
                                            peer,
                                            self.effective_hint_ip(),
                                            root.id.clone(),
                                            Some(fid),
                                            self.events(ctx),
                                        );
                                    }
                                }
                                if self.phone_browse_loading {
                                    ui.spinner();
                                }
                            });

                            // Active pull / paused pull banner
                            if let Some(active) = &self.active_transfer {
                                ui.add_space(6.0);
                                egui::Frame::new()
                                    .fill(p.soft_primary_bg)
                                    .stroke(Stroke::new(1.0_f32, p.soft_primary_border))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let frac = if active.total > 0 {
                                                (active.transferred as f32 / active.total as f32)
                                                    .clamp(0.0, 1.0)
                                            } else {
                                                0.0
                                            };
                                            let speed = self
                                                .active_transfer_started_at
                                                .map(|t| t.elapsed().as_secs_f64().max(0.1))
                                                .map(|secs| {
                                                    format!(
                                                        "{}/s",
                                                        format_bytes(
                                                            (active.transferred as f64 / secs) as u64
                                                        )
                                                    )
                                                })
                                                .unwrap_or_default();
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · {} {}",
                                                    active.label,
                                                    format_bytes(active.transferred),
                                                    speed
                                                ))
                                                .size(12.0)
                                                .color(p.accent_text),
                                            );
                                            ui.add(
                                                egui::ProgressBar::new(frac)
                                                    .desired_width(140.0)
                                                    .show_percentage(),
                                            );
                                            if components::secondary_button(ui, &p, "Pause").clicked()
                                                || components::secondary_button(ui, &p, "Cancel")
                                                    .clicked()
                                            {
                                                active.cancel.store(true, Ordering::Relaxed);
                                            }
                                        });
                                    });
                            } else if let Some((prid, pentry, pfolder)) = self.paused_pull.clone()
                            {
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("Paused: {}", pentry.name))
                                            .size(12.0)
                                            .color(p.warning),
                                    );
                                    if components::soft_button(ui, &p, true, "Resume").clicked()
                                        && let Some(peer) = self.peer.clone()
                                    {
                                        let (id, cancel) = net::spawn_pull_file(
                                            &self.runtime,
                                            peer,
                                            self.effective_hint_ip(),
                                            prid,
                                            pentry.id.clone(),
                                            pentry.name.clone(),
                                            pfolder,
                                            self.root.clone(),
                                            self.events(ctx),
                                        );
                                        self.active_transfer_started_at = Some(Instant::now());
                                        self.active_transfer = Some(ActiveTransfer {
                                            id,
                                            label: format!("Copying {}", pentry.name),
                                            transferred: 0,
                                            total: pentry.size,
                                            cancel,
                                        });
                                    }
                                    if components::secondary_button(ui, &p, "Discard").clicked() {
                                        self.paused_pull = None;
                                    }
                                });
                            }

                            ui.add_space(8.0);

                            let Some(listing) = self.phone_listing.clone() else {
                                return;
                            };

                            let root_writable = root.writable
                                && self.peer_features.as_ref().is_some_and(|f| f.browse_write);

                            // Compact Explorer Toolbar
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.file_search)
                                        .hint_text("Search folder…")
                                        .desired_width(150.0),
                                );
                                for (flt, lbl) in [
                                    (FileBrowseFilter::All, "All"),
                                    (FileBrowseFilter::Folders, "Folders"),
                                    (FileBrowseFilter::Images, "Images"),
                                    (FileBrowseFilter::Docs, "Docs"),
                                    (FileBrowseFilter::Videos, "Videos"),
                                ] {
                                    if components::filter_pill(ui, &p, self.file_filter == flt, lbl)
                                        .clicked()
                                    {
                                        self.file_filter = flt;
                                    }
                                }
                                for (srt, lbl) in [
                                    (FileSort::Name, "Name"),
                                    (FileSort::Size, "Size"),
                                    (FileSort::Date, "Date"),
                                ] {
                                    let active = self.file_sort == srt;
                                    let caption = if active {
                                        format!(
                                            "{lbl} {}",
                                            if self.file_sort_desc { "↓" } else { "↑" }
                                        )
                                    } else {
                                        lbl.to_string()
                                    };
                                    if components::filter_pill(ui, &p, active, &caption).clicked() {
                                        if active {
                                            self.file_sort_desc = !self.file_sort_desc;
                                        } else {
                                            self.file_sort = srt;
                                            self.file_sort_desc = false;
                                        }
                                    }
                                }

                                if components::icon_button(
                                    ui,
                                    &p,
                                    theme::IconKind::List,
                                    !self.file_grid,
                                    "List view",
                                )
                                .clicked()
                                {
                                    self.file_grid = false;
                                }
                                if components::icon_button(
                                    ui,
                                    &p,
                                    theme::IconKind::Grid,
                                    self.file_grid,
                                    "Grid view",
                                )
                                .clicked()
                                {
                                    self.file_grid = true;
                                }
                            });

                            if root_writable {
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.new_folder_name)
                                            .hint_text("New folder…")
                                            .desired_width(140.0),
                                    );
                                    if components::secondary_button(ui, &p, "Create folder")
                                        .clicked()
                                        && !self.new_folder_name.trim().is_empty()
                                        && let Some(peer) = self.peer.clone()
                                    {
                                        let name = self.new_folder_name.trim().to_string();
                                        self.new_folder_name.clear();
                                        let fid =
                                            self.phone_breadcrumbs.last().map(|(id, _)| id.clone());
                                        net::spawn_remote_file_op(
                                            &self.runtime,
                                            peer,
                                            self.effective_hint_ip(),
                                            Share::CreateFolder {
                                                root_id: root.id.clone(),
                                                folder_id: fid.clone(),
                                                name,
                                            },
                                            Some((root.id.clone(), fid)),
                                            self.events(ctx),
                                        );
                                    }
                                    if components::soft_button(ui, &p, true, "Upload files…")
                                        .clicked()
                                        && let Some(picked) = rfd::FileDialog::new().pick_files()
                                        && let Some(peer) = self.peer.clone()
                                    {
                                        let fid =
                                            self.phone_breadcrumbs.last().map(|(id, _)| id.clone());
                                        let files: Vec<(String, PathBuf)> = picked
                                            .iter()
                                            .filter(|path| path.is_file())
                                            .filter_map(|path| {
                                                path.file_name()
                                                    .and_then(|n| n.to_str())
                                                    .map(|n| (n.to_string(), path.clone()))
                                            })
                                            .collect();
                                        if !files.is_empty() {
                                            let (id, cancel) = net::spawn_upload_to_root(
                                                &self.runtime,
                                                peer,
                                                self.effective_hint_ip(),
                                                root.id.clone(),
                                                fid,
                                                files,
                                                self.events(ctx),
                                            );
                                            self.active_transfer_started_at = Some(Instant::now());
                                            self.active_transfer = Some(ActiveTransfer {
                                                id,
                                                label: "Uploading…".into(),
                                                transferred: 0,
                                                total: 0,
                                                cancel,
                                            });
                                        }
                                    }
                                    if let Some((clip_rid, clip_entry)) =
                                        self.file_clipboard.clone()
                                        && clip_rid == root.id
                                        && components::soft_button(
                                            ui,
                                            &p,
                                            true,
                                            &format!("Move '{}' here", clip_entry.name),
                                        )
                                        .clicked()
                                        && let Some(peer) = self.peer.clone()
                                    {
                                        let fid =
                                            self.phone_breadcrumbs.last().map(|(id, _)| id.clone());
                                        self.file_clipboard = None;
                                        net::spawn_remote_file_op(
                                            &self.runtime,
                                            peer,
                                            self.effective_hint_ip(),
                                            Share::MoveEntry {
                                                root_id: root.id.clone(),
                                                entry_id: clip_entry.id,
                                                target_folder_id: fid.clone(),
                                            },
                                            Some((root.id.clone(), fid)),
                                            self.events(ctx),
                                        );
                                    }
                                });
                            }

                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(6.0);

                            // Filter & sort entries
                            let q = self.file_search.trim().to_ascii_lowercase();
                            let mut entries: Vec<_> = listing
                                .entries
                                .into_iter()
                                .filter(|e| {
                                    if !q.is_empty() && !e.name.to_ascii_lowercase().contains(&q) {
                                        return false;
                                    }
                                    let ext = Path::new(&e.name)
                                        .extension()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("")
                                        .to_ascii_lowercase();
                                    match self.file_filter {
                                        FileBrowseFilter::All => true,
                                        FileBrowseFilter::Folders => e.is_dir,
                                        FileBrowseFilter::Images => {
                                            !e.is_dir
                                                && matches!(
                                                    ext.as_str(),
                                                    "png" | "jpg" | "jpeg" | "webp" | "gif" | "heic" | "bmp"
                                                )
                                        }
                                        FileBrowseFilter::Docs => {
                                            !e.is_dir
                                                && matches!(
                                                    ext.as_str(),
                                                    "pdf" | "doc" | "docx" | "txt" | "md" | "xlsx" | "pptx" | "csv"
                                                )
                                        }
                                        FileBrowseFilter::Videos => {
                                            !e.is_dir
                                                && matches!(
                                                    ext.as_str(),
                                                    "mp4" | "mkv" | "mov" | "webm" | "avi"
                                                )
                                        }
                                    }
                                })
                                .collect();

                            entries.sort_by(|a, b| {
                                let cmp = b.is_dir.cmp(&a.is_dir).then_with(|| match self.file_sort {
                                    FileSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                                    FileSort::Size => a.size.cmp(&b.size),
                                    FileSort::Date => a.modified_ms.unwrap_or(0).cmp(&b.modified_ms.unwrap_or(0)),
                                });
                                if self.file_sort_desc { cmp.reverse() } else { cmp }
                            });

                            if !self.selected_file_ids.is_empty() {
                                let sel: Vec<_> = entries
                                    .iter()
                                    .filter(|e| self.selected_file_ids.contains(&e.id))
                                    .cloned()
                                    .collect();
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!("{} selected", sel.len()))
                                            .size(12.0)
                                            .color(p.accent_text),
                                    );
                                    if components::secondary_button(ui, &p, "Clear").clicked() {
                                        self.selected_file_ids.clear();
                                    }
                                    if root_writable
                                        && components::danger_button(ui, &p, "Delete selected…")
                                            .clicked()
                                        && !sel.is_empty()
                                    {
                                        self.delete_entry_modal =
                                            Some((root.id.clone(), sel.clone()));
                                    }
                                    if let Some(first_file) = sel.iter().find(|e| !e.is_dir)
                                        && components::soft_button(ui, &p, true, "Save to PC")
                                            .clicked()
                                    {
                                        self.start_pull_entry(ctx, &root.id, first_file, None);
                                    }
                                });
                                ui.add_space(6.0);
                            }

                            egui::ScrollArea::vertical()
                                .id_salt("phone_listing_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if entries.is_empty() {
                                        ui.label(
                                            RichText::new("No matching items in this folder.")
                                                .size(13.0)
                                                .color(p.text_secondary),
                                        );
                                        return;
                                    }
                                    if self.file_grid {
                                        self.render_remote_grid(
                                            ui,
                                            ctx,
                                            &root.id,
                                            root_writable,
                                            &entries,
                                        );
                                    } else {
                                        self.render_remote_list(
                                            ui,
                                            ctx,
                                            &root.id,
                                            root_writable,
                                            &entries,
                                        );
                                    }
                                });
                        });
                },
            );
        });
    }

    fn render_remote_list(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        root_id: &str,
        root_writable: bool,
        entries: &[meldhop_protocol::RemoteEntry],
    ) {
        let p = self.palette;
        for entry in entries {
            let selected = self.selected_file_ids.contains(&entry.id);
            let frame_resp = egui::Frame::new()
                .fill(if selected {
                    p.soft_primary_bg
                } else {
                    p.surface
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if selected {
                        p.soft_primary_border
                    } else {
                        p.border
                    },
                ))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let mut checked = selected;
                        if ui.checkbox(&mut checked, "").changed() {
                            if checked {
                                self.selected_file_ids.insert(entry.id.clone());
                            } else {
                                self.selected_file_ids.remove(&entry.id);
                            }
                        }
                        components::pill_badge(
                            ui,
                            if entry.is_dir {
                                "DIR"
                            } else {
                                components::file_type_tag(&entry.name, "file")
                            },
                            if entry.is_dir {
                                p.soft_primary_bg
                            } else {
                                p.elevated
                            },
                            p.border,
                            if entry.is_dir {
                                p.accent_text
                            } else {
                                p.text_secondary
                            },
                            None,
                        );
                        ui.label(
                            RichText::new(&entry.name)
                                .size(13.0)
                                .color(p.text_primary)
                                .family(semibold()),
                        );
                        if !entry.is_dir {
                            ui.label(
                                RichText::new(format_bytes(entry.size))
                                    .size(11.5)
                                    .color(p.text_secondary),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if entry.is_dir {
                                if components::soft_button(ui, &p, true, "Open").clicked() {
                                    self.open_remote_folder(ctx, root_id, entry);
                                }
                            } else {
                                if components::soft_button(ui, &p, true, "Download").clicked() {
                                    self.start_pull_entry(ctx, root_id, entry, None);
                                }
                                if components::secondary_button(ui, &p, "Save as…").clicked()
                                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                                {
                                    self.start_pull_entry(ctx, root_id, entry, Some(folder));
                                }
                            }
                            if components::secondary_button(ui, &p, "Info").clicked() {
                                self.props_entry_modal = Some(entry.clone());
                            }
                        });
                    });
                });
            frame_resp.response.context_menu(|ui| {
                self.render_entry_context_menu(ui, ctx, root_id, root_writable, entry);
            });
            ui.add_space(4.0);
        }
    }

    fn render_remote_grid(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        root_id: &str,
        root_writable: bool,
        entries: &[meldhop_protocol::RemoteEntry],
    ) {
        let p = self.palette;
        let avail_w = ui.available_width();
        let cols = ((avail_w / 184.0).floor() as usize).max(2);
        let gap = 10.0;
        let tile_w = ((avail_w - gap * ((cols - 1) as f32) - 8.0) / cols as f32).max(140.0);

        for row_entries in entries.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for entry in row_entries {
                    let selected = self.selected_file_ids.contains(&entry.id);
                    let card_resp = egui::Frame::new()
                        .fill(if selected {
                            p.soft_primary_bg
                        } else {
                            p.surface
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if selected {
                                p.soft_primary_border
                            } else {
                                p.border
                            },
                        ))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(tile_w - 24.0);
                                ui.horizontal(|ui| {
                                    let mut checked = selected;
                                    if ui.checkbox(&mut checked, "").changed() {
                                        if checked {
                                            self.selected_file_ids.insert(entry.id.clone());
                                        } else {
                                            self.selected_file_ids.remove(&entry.id);
                                        }
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(if entry.is_dir {
                                                    "Folder".to_string()
                                                } else {
                                                    format_bytes(entry.size)
                                                })
                                                .size(11.0)
                                                .color(p.text_muted),
                                            );
                                        },
                                    );
                                });
                                ui.add_space(6.0);
                                let (icon_rect, icon_resp) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 44.0),
                                    egui::Sense::click(),
                                );
                                theme::paint_icon(
                                    ui.painter(),
                                    egui::Rect::from_center_size(
                                        icon_rect.center(),
                                        egui::vec2(32.0, 32.0),
                                    ),
                                    if entry.is_dir {
                                        theme::IconKind::Folder
                                    } else {
                                        theme::IconKind::File
                                    },
                                    if entry.is_dir {
                                        p.primary
                                    } else {
                                        p.text_secondary
                                    },
                                );
                                ui.add_space(6.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&entry.name)
                                            .size(12.5)
                                            .color(p.text_primary)
                                            .family(semibold()),
                                    )
                                    .truncate(),
                                );
                                if icon_resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    if entry.is_dir {
                                        self.open_remote_folder(ctx, root_id, entry);
                                    } else {
                                        self.start_pull_entry(ctx, root_id, entry, None);
                                    }
                                }
                            });
                        });
                    card_resp.response.context_menu(|ui| {
                        self.render_entry_context_menu(ui, ctx, root_id, root_writable, entry);
                    });
                }
            });
            ui.add_space(gap);
        }
    }

    fn open_remote_folder(
        &mut self,
        ctx: &egui::Context,
        root_id: &str,
        entry: &meldhop_protocol::RemoteEntry,
    ) {
        if let Some(peer) = self.peer.clone() {
            self.phone_breadcrumbs
                .push((entry.id.clone(), entry.name.clone()));
            self.phone_browse_loading = true;
            net::spawn_list_folder(
                &self.runtime,
                peer,
                self.effective_hint_ip(),
                root_id.to_string(),
                Some(entry.id.clone()),
                self.events(ctx),
            );
        }
    }

    fn start_pull_entry(
        &mut self,
        ctx: &egui::Context,
        root_id: &str,
        entry: &meldhop_protocol::RemoteEntry,
        folder: Option<PathBuf>,
    ) {
        if let Some(peer) = self.peer.clone() {
            let (id, cancel) = net::spawn_pull_file(
                &self.runtime,
                peer,
                self.effective_hint_ip(),
                root_id.to_string(),
                entry.id.clone(),
                entry.name.clone(),
                folder.clone(),
                self.root.clone(),
                self.events(ctx),
            );
            self.paused_pull = Some((root_id.to_string(), entry.clone(), folder));
            self.active_transfer_started_at = Some(Instant::now());
            self.active_transfer = Some(ActiveTransfer {
                id,
                label: format!("Copying {}", entry.name),
                transferred: 0,
                total: entry.size,
                cancel,
            });
        }
    }

    fn render_entry_context_menu(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        root_id: &str,
        root_writable: bool,
        entry: &meldhop_protocol::RemoteEntry,
    ) {
        if entry.is_dir {
            if ui.button("Open folder").clicked() {
                self.open_remote_folder(ctx, root_id, entry);
                ui.close();
            }
        } else {
            if ui.button("Download to workspace").clicked() {
                self.start_pull_entry(ctx, root_id, entry, None);
                ui.close();
            }
            if ui.button("Save to folder…").clicked() {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    self.start_pull_entry(ctx, root_id, entry, Some(folder));
                }
                ui.close();
            }
        }
        if ui.button("Properties").clicked() {
            self.props_entry_modal = Some(entry.clone());
            ui.close();
        }
        if root_writable {
            ui.separator();
            if ui.button("Rename…").clicked() {
                self.rename_entry_modal =
                    Some((root_id.to_string(), entry.clone(), entry.name.clone()));
                ui.close();
            }
            if ui.button("Move here later").clicked() {
                self.file_clipboard = Some((root_id.to_string(), entry.clone()));
                ui.close();
            }
            if ui.button("Delete…").clicked() {
                self.delete_entry_modal = Some((root_id.to_string(), vec![entry.clone()]));
                ui.close();
            }
        }
    }

    fn render_this_device_explorer(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let received_dir = self.root.join("files");
        let roots = crate::roots::roots(&self.db).unwrap_or_default();
        if self.local_current_dir.is_none() {
            self.local_current_dir = Some(received_dir.clone());
        }
        let current_dir = self
            .local_current_dir
            .clone()
            .unwrap_or_else(|| received_dir.clone());
        let avail_h = ui.available_height();
        let avail_w = ui.available_width();
        let left_w = 228.0_f32.min((avail_w * 0.34).max(180.0));
        let right_w = (avail_w - left_w).max(220.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::new()
                        .fill(p.surface)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_min_height(avail_h - 28.0);
                            ui.label(
                                RichText::new("Locations on this PC")
                                    .size(13.0)
                                    .color(p.text_primary)
                                    .family(semibold()),
                            );
                            ui.add_space(8.0);
                            if components::filter_pill(
                                ui,
                                &p,
                                current_dir == received_dir,
                                "Received files",
                            )
                            .clicked()
                            {
                                self.local_selected_root = None;
                                self.local_current_dir = Some(received_dir.clone());
                            }
                            ui.add_space(6.0);
                            for root in &roots {
                                if let Ok(path) = crate::roots::resolve(&self.db, &root.id, None) {
                                    let active = current_dir.starts_with(&path);
                                    if components::filter_pill(ui, &p, active, &root.name).clicked()
                                    {
                                        self.local_selected_root = Some(root.id.clone());
                                        self.local_current_dir = Some(path);
                                    }
                                    ui.add_space(4.0);
                                }
                            }
                            ui.add_space(8.0);
                            if components::soft_button(ui, &p, true, "+ Add shared folder…")
                                .clicked()
                                && let Some(picked) = rfd::FileDialog::new().pick_folder()
                            {
                                if let Err(e) = crate::roots::grant(&self.db, &picked) {
                                    self.error_banner = e.to_string();
                                } else {
                                    self.local_current_dir = Some(picked);
                                }
                            }
                        });
                },
            );

            ui.allocate_ui_with_layout(
                egui::vec2(right_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::new()
                        .fill(p.bg)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .inner_margin(Margin::same(18))
                        .show(ui, |ui| {
                            ui.set_min_height(avail_h - 36.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(current_dir.display().to_string())
                                            .size(13.0)
                                            .color(p.text_primary)
                                            .family(semibold()),
                                    )
                                    .truncate(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if components::secondary_button(ui, &p, "Open in Explorer")
                                            .clicked()
                                            && let Err(e) = storage::open_local_file(&current_dir)
                                        {
                                            self.error_banner = e.to_string();
                                        }
                                        if let Some(parent) = current_dir.parent()
                                            && parent.starts_with(&received_dir)
                                            && components::secondary_button(ui, &p, "Up").clicked()
                                        {
                                            self.local_current_dir = Some(parent.to_path_buf());
                                        }
                                    },
                                );
                            });
                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(8.0);

                            egui::ScrollArea::vertical()
                                .id_salt("pc_explorer_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let Ok(read) = std::fs::read_dir(&current_dir) else {
                                        ui.label(
                                            RichText::new("Unable to read directory contents.")
                                                .size(13.0)
                                                .color(p.text_secondary),
                                        );
                                        return;
                                    };
                                    let mut items: Vec<_> = read.filter_map(|e| e.ok()).collect();
                                    items.sort_by_key(|e| {
                                        let is_dir =
                                            e.file_type().map(|t| !t.is_dir()).unwrap_or(true);
                                        (
                                            is_dir,
                                            e.file_name().to_string_lossy().to_ascii_lowercase(),
                                        )
                                    });
                                    if items.is_empty() {
                                        ui.label(
                                            RichText::new("This folder is empty.")
                                                .size(13.0)
                                                .color(p.text_secondary),
                                        );
                                        return;
                                    }
                                    for entry in items {
                                        let path = entry.path();
                                        let name = entry.file_name().to_string_lossy().into_owned();
                                        let meta = entry.metadata().ok();
                                        let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
                                        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                                        components::surface_card(&p)
                                            .inner_margin(Margin::symmetric(12, 8))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    components::pill_badge(
                                                        ui,
                                                        if is_dir {
                                                            "DIR"
                                                        } else {
                                                            components::file_type_tag(&name, "file")
                                                        },
                                                        p.elevated,
                                                        p.border,
                                                        p.text_secondary,
                                                        None,
                                                    );
                                                    ui.label(
                                                        RichText::new(&name)
                                                            .size(13.0)
                                                            .color(p.text_primary)
                                                            .family(semibold()),
                                                    );
                                                    if !is_dir {
                                                        ui.label(
                                                            RichText::new(format_bytes(size))
                                                                .size(11.5)
                                                                .color(p.text_secondary),
                                                        );
                                                    }
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if is_dir {
                                                                if components::soft_button(
                                                                    ui, &p, true, "Open",
                                                                )
                                                                .clicked()
                                                                {
                                                                    self.local_current_dir =
                                                                        Some(path.clone());
                                                                }
                                                            } else {
                                                                if self.peer.is_some()
                                                                    && components::soft_button(
                                                                        ui,
                                                                        &p,
                                                                        true,
                                                                        "Stage to chat",
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    self.queue_paths(
                                                                        std::slice::from_ref(&path),
                                                                    );
                                                                    self.tab = NavTab::Workspace;
                                                                }
                                                                if components::secondary_button(
                                                                    ui, &p, "Open",
                                                                )
                                                                .clicked()
                                                                    && let Err(e) =
                                                                        storage::open_local_file(
                                                                            &path,
                                                                        )
                                                                {
                                                                    self.error_banner =
                                                                        e.to_string();
                                                                }
                                                            }
                                                        },
                                                    );
                                                });
                                            });
                                        ui.add_space(4.0);
                                    }
                                });
                        });
                },
            );
        });
    }

    fn render_shared_folders_overview(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let peer_name = self.peer_label().to_string();

        egui::Frame::new()
            .fill(p.bg)
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("shared_overview_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.columns(2, |cols| {
                            // PC Folders Shared With Phone
                            cols[0].vertical(|ui| {
                                components::surface_card(&p).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        components::section_heading(
                                            ui,
                                            &p,
                                            &format!("PC folders shared with {peer_name}"),
                                            Some("Authorized roots for remote phone access."),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if components::primary_button(
                                                    ui,
                                                    &p,
                                                    true,
                                                    "+ Share folder…",
                                                )
                                                .clicked()
                                                    && let Some(path) =
                                                        rfd::FileDialog::new().pick_folder()
                                                    && let Err(e) =
                                                        crate::roots::grant(&self.db, &path)
                                                {
                                                    self.error_banner = e.to_string();
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(10.0);
                                    match crate::roots::roots(&self.db) {
                                        Ok(roots) if roots.is_empty() => {
                                            ui.label(
                                                RichText::new("No PC folders shared yet.")
                                                    .size(12.5)
                                                    .color(p.text_secondary),
                                            );
                                        }
                                        Ok(roots) => {
                                            for mut root in roots {
                                                let path_txt =
                                                    crate::roots::resolve(&self.db, &root.id, None)
                                                        .map(|path| path.display().to_string())
                                                        .unwrap_or_else(|_| root.name.clone());
                                                components::elevated_card(&p).show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.label(
                                                        RichText::new(&path_txt)
                                                            .size(12.5)
                                                            .color(p.text_primary)
                                                            .family(semibold()),
                                                    );
                                                    ui.add_space(6.0);
                                                    ui.horizontal(|ui| {
                                                        if ui
                                                            .checkbox(
                                                                &mut root.writable,
                                                                "Writable",
                                                            )
                                                            .changed()
                                                        {
                                                            let _ = crate::roots::set_writable(
                                                                &self.db,
                                                                &root.id,
                                                                root.writable,
                                                            );
                                                        }
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                if components::danger_button(
                                                                    ui, &p, "Revoke",
                                                                )
                                                                .clicked()
                                                                    && let Err(e) =
                                                                        crate::roots::revoke(
                                                                            &self.db, &root.id,
                                                                        )
                                                                {
                                                                    self.error_banner =
                                                                        e.to_string();
                                                                }
                                                            },
                                                        );
                                                    });
                                                });
                                                ui.add_space(6.0);
                                            }
                                        }
                                        Err(e) => {
                                            ui.label(
                                                RichText::new(e.to_string())
                                                    .size(12.0)
                                                    .color(p.error),
                                            );
                                        }
                                    }
                                });
                            });

                            // Phone Folders Shared With PC
                            cols[1].vertical(|ui| {
                                components::surface_card(&p).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        components::section_heading(
                                            ui,
                                            &p,
                                            &format!("Folders granted on {peer_name}"),
                                            Some(
                                                "Managed on Android via Storage Access Framework.",
                                            ),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if self.is_peer_online()
                                                    && components::secondary_button(
                                                        ui, &p, "Refresh",
                                                    )
                                                    .clicked()
                                                    && let Some(peer) = self.peer.clone()
                                                {
                                                    self.phone_browse_loading = true;
                                                    net::spawn_list_roots(
                                                        &self.runtime,
                                                        peer,
                                                        self.effective_hint_ip(),
                                                        self.events(ctx),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(10.0);
                                    if self.phone_roots.is_empty() {
                                        ui.label(
                                            RichText::new("No granted phone folders visible yet.")
                                                .size(12.5)
                                                .color(p.text_secondary),
                                        );
                                    } else {
                                        for r in &self.phone_roots.clone() {
                                            components::elevated_card(&p).show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(&r.name)
                                                            .size(12.5)
                                                            .color(p.text_primary)
                                                            .family(semibold()),
                                                    );
                                                    components::pill_badge(
                                                        ui,
                                                        if r.writable {
                                                            "Read & Write"
                                                        } else {
                                                            "Read-only"
                                                        },
                                                        p.surface,
                                                        p.border,
                                                        p.text_secondary,
                                                        None,
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if components::soft_button(
                                                                ui, &p, true, "Browse",
                                                            )
                                                            .clicked()
                                                                && let Some(peer) =
                                                                    self.peer.clone()
                                                            {
                                                                self.files_tab =
                                                                    FilesSubTab::PairedDevice;
                                                                self.clear_folder_view();
                                                                self.phone_current_root =
                                                                    Some(r.clone());
                                                                self.phone_breadcrumbs.clear();
                                                                self.phone_browse_loading = true;
                                                                net::spawn_list_folder(
                                                                    &self.runtime,
                                                                    peer,
                                                                    self.effective_hint_ip(),
                                                                    r.id.clone(),
                                                                    None,
                                                                    self.events(ctx),
                                                                );
                                                            }
                                                        },
                                                    );
                                                });
                                            });
                                            ui.add_space(6.0);
                                        }
                                    }
                                });
                            });
                        });
                    });
            });
    }
}
