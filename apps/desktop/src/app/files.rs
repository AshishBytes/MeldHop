use super::*;

impl MeldHopApp {
    pub(super) fn render_files(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        components::header_bar_frame(&p).show(ui, |ui| {
            ui.set_min_height(SECTION);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Files")
                            .role(Type::HeadlineLg)
                            .color(p.on_surface),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if components::filter_pill(ui, &p, self.files_split_view, "Split view")
                            .on_hover_text("Browse paired device and this PC side-by-side")
                            .clicked()
                        {
                            self.files_split_view = !self.files_split_view;
                            if self.files_split_view {
                                self.files_tab = FilesSubTab::PairedDevice;
                                self.maybe_fetch_phone_roots(ctx);
                            }
                        }
                        if let Some(session) = &self.active_lan_share {
                            let snap = session.snapshot();
                            if snap.active {
                                let pending = snap
                                    .requests
                                    .iter()
                                    .filter(|r| {
                                        r.decision == crate::lan_share::RequestDecision::Pending
                                    })
                                    .count();
                                let lbl = if pending > 0 {
                                    format!("Wi-Fi link ({pending} pending)")
                                } else {
                                    "Wi-Fi link active".to_string()
                                };
                                if components::soft_button(ui, &p, true, &lbl).clicked() {
                                    self.lan_share_modal_open = true;
                                }
                            }
                        }
                        if components::secondary_button(ui, &p, "Share Wi-Fi link…").clicked()
                            && let Some(files) = rfd::FileDialog::new().pick_files()
                        {
                            self.open_lan_share_files(files);
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = SM;
                    let sync_count = self.sync_pairs.len();
                    let sync_label = if sync_count > 0 {
                        format!("Folder sync · {sync_count}")
                    } else {
                        "Folder sync".into()
                    };
                    let dl_count = self.download_handoffs.len();
                    let dl_label = if dl_count > 0 {
                        format!("Downloads · {dl_count}")
                    } else {
                        "Downloads".into()
                    };
                    for (sub, label) in [
                        (FilesSubTab::PairedDevice, "Paired device".to_string()),
                        (FilesSubTab::ThisDevice, "This device".to_string()),
                        (FilesSubTab::SharedFolders, "Permissions".to_string()),
                        (FilesSubTab::FolderSync, sync_label),
                        (FilesSubTab::Downloads, dl_label),
                    ] {
                        let active = self.files_tab == sub && !self.files_split_view;
                        if components::filter_pill(ui, &p, active, &label).clicked() {
                            self.files_tab = sub;
                            self.files_split_view = false;
                            if matches!(
                                sub,
                                FilesSubTab::PairedDevice
                                    | FilesSubTab::SharedFolders
                                    | FilesSubTab::FolderSync
                            ) {
                                self.maybe_fetch_phone_roots(ctx);
                            }
                        }
                    }
                });
            });
        });

        if let Some((detail, at)) = self.copied_to_pc_toast.clone()
            && at.elapsed() < Duration::from_secs(5)
        {
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(Margin::symmetric(XL as i8, SM as i8))
                .show(ui, |ui| {
                    components::pill_badge(
                        ui,
                        &format!("Saved · {detail}"),
                        p.surface_container_low,
                        p.primary,
                        None,
                    );
                });
        }

        if !self.error_banner.is_empty() {
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(Margin::symmetric(XL as i8, SM as i8))
                .show(ui, |ui| self.render_error_banner(ui));
        }

        if self.files_split_view {
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(Margin::symmetric(XL as i8, SM as i8))
                .show(ui, |ui| {
                    let avail_h = (ui.available_height() - MD).max(0.);
                    ui.columns(2, |cols| {
                        cols[0].allocate_ui(egui::vec2(cols[0].available_width(), avail_h), |ui| {
                            self.render_remote_explorer_inner(ui, ctx, false, true);
                        });
                        cols[1].allocate_ui(egui::vec2(cols[1].available_width(), avail_h), |ui| {
                            self.render_this_device_explorer_inner(ui, true);
                        });
                    });
                });
            return;
        }

        match self.files_tab {
            FilesSubTab::PairedDevice => self.render_remote_explorer(ui, ctx, false),
            FilesSubTab::ThisDevice => self.render_this_device_explorer(ui),
            FilesSubTab::SharedFolders => self.render_shared_folders_overview(ui, ctx),
            FilesSubTab::FolderSync => self.render_folder_sync(ui),
            FilesSubTab::Downloads => self.render_downloads(ui, ctx),
        }
    }

    pub(super) fn render_request_folder_modal(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let Some((mut hint, mut writable)) = self.request_folder_modal.take() else {
            return;
        };
        let mut keep_open = true;
        let peer_name = self.peer_label().to_string();
        egui::Modal::new(egui::Id::new("request_folder_modal")).show(ctx, |ui| {
            ui.heading(format!("Request folder from {peer_name}"));
            ui.label(
                RichText::new(
                    "Sends a request note in Workspace. Open MeldHop on your phone → Files → Grant folder to choose it safely.",
                )
                .role(Type::BodySm)
                .color(p.on_surface_variant),
            );
            ui.add_space(SM);
            ui.add(
                egui::TextEdit::singleline(&mut hint)
                    .hint_text("Folder name (e.g. DCIM, Documents, Downloads)")
                    .desired_width(PREVIEW_WIDTH),
            );
            ui.add_space(XS);
            ui.checkbox(&mut writable, "Ask for edit access (rename, upload, delete)");
            ui.add_space(MD);
            ui.horizontal(|ui| {
                if components::secondary_button(ui, &p, "Cancel").clicked() {
                    keep_open = false;
                }
                if components::primary_button(ui, &p, self.peer.is_some(), "Send request").clicked()
                {
                    let target = if hint.trim().is_empty() {
                        "a folder".to_string()
                    } else {
                        format!("the '{}' folder", hint.trim())
                    };
                    let access = if writable {
                        "with edit access (read & write)"
                    } else {
                        "(read-only)"
                    };
                    let text = format!(
                        "Folder request: please share {target} {access} in MeldHop → Files → Grant folder."
                    );
                    self.send_share_item(ctx, Share::Text { text }, None);
                    keep_open = false;
                }
            });
        });
        if keep_open {
            self.request_folder_modal = Some((hint, writable));
        }
    }

    fn render_remote_explorer(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        favorites_only: bool,
    ) {
        self.render_remote_explorer_inner(ui, ctx, favorites_only, false);
    }

    fn render_remote_explorer_inner(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        favorites_only: bool,
        compact: bool,
    ) {
        let p = self.palette;
        if self.peer.is_none() {
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(Margin::same(XL as i8))
                .show(ui, |ui| {
                    components::surface_card(&p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(
                                "Pair your phone under Devices to browse granted folders.",
                            )
                            .role(Type::BodyMd)
                            .color(p.on_surface_variant),
                        );
                    });
                });
            return;
        }

        let peer_name = self.peer_label().to_string();
        let avail_h = (ui.available_height() - LG).max(0.);
        let avail_w = ui.available_width() - if compact { 0. } else { XL * 2. };
        let left_w = if compact {
            168.0_f32.min((avail_w * 0.34).max(140.0))
        } else {
            300.0_f32.min((avail_w * 0.28).max(230.0))
        };
        let right_w = (avail_w - left_w - LG).max(SIDEBAR);
        let online = self.is_peer_online();

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = LG;
            if !compact {
                ui.add_space(XL);
            }

            // Left Tree / Roots Pane
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.set_min_height((avail_h - SECTION).max(0.));
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(if favorites_only {
                                            "Starred folders".into()
                                        } else {
                                            peer_name.clone()
                                        })
                                        .role(Type::TitleSm)
                                        .color(p.on_surface),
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
                                                "Refresh shared folders",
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
                                        if !compact
                                            && components::soft_button(ui, &p, true, "+ Request")
                                                .on_hover_text("Ask your phone to share a folder")
                                                .clicked()
                                        {
                                            self.request_folder_modal = Some((String::new(), false));
                                        }
                                    },
                                );
                            });
                            ui.add_space(SM);
                            ui.horizontal(|ui| {
                                if components::filter_pill(
                                    ui,
                                    &p,
                                    !self.file_favs_only && !favorites_only,
                                    "All",
                                )
                                .clicked()
                                {
                                    self.file_favs_only = false;
                                }
                                if components::filter_pill(
                                    ui,
                                    &p,
                                    self.file_favs_only || favorites_only,
                                    "★ Starred",
                                )
                                .clicked()
                                {
                                    self.file_favs_only = !self.file_favs_only;
                                }
                            });
                            ui.add_space(SM);

                            egui::ScrollArea::vertical()
                                .id_salt(if compact {
                                    "phone_roots_scroll_split"
                                } else {
                                    "phone_roots_scroll"
                                })
                                .auto_shrink([false, false])
                                .max_height((avail_h * 0.56).max(160.0))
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
                                        let (fill, fg) = if selected {
                                            (p.secondary_container, p.on_secondary_container)
                                        } else {
                                            (p.surface_container, p.on_surface)
                                        };
                                        let perm_label = if root.writable {
                                            "Can edit"
                                        } else {
                                            "Read-only"
                                        };
                                        let tip = format!("{} ({perm_label})", root.name);
                                        ui.horizontal(|ui| {
                                            let row_btn = egui::Button::new(
                                                RichText::new(&root.name)
                                                    .role(Type::BodySm)
                                                    .color(fg),
                                            )
                                            .wrap_mode(egui::TextWrapMode::Truncate)
                                            .fill(fill)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(R_CHIP));
                                            if ui
                                                .add_sized(
                                                    egui::vec2(
                                                        (ui.available_width() - TOP_BAR).max(ROW * 2.),
                                                        SECTION,
                                                    ),
                                                    row_btn,
                                                )
                                                .on_hover_text(&tip)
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
                                                            .role(Type::BodyMd)
                                                            .color(if is_fav {
                                                                p.primary
                                                            } else {
                                                                p.on_surface_variant
                                                            }),
                                                    )
                                                    .frame(false),
                                                )
                                                .on_hover_text("Star folder")
                                                .clicked()
                                            {
                                                let _ = crate::roots::toggle_favorite_root(
                                                    &self.db, &root.id,
                                                );
                                            }
                                        });
                                        ui.add_space(XS);
                                    }
                                    if !shown_any {
                                        ui.label(
                                            RichText::new(if favorites_only || self.file_favs_only {
                                                "No starred folders yet."
                                            } else {
                                                "No folders shared from your phone yet. Tap + Request above or open MeldHop on Android → Files → Grant folder."
                                            })
                                            .role(Type::BodySm)
                                            .color(p.on_surface_variant),
                                        );
                                    }
                                });

                            if !compact {
                                ui.add_space(MD);
                                ui.separator();
                                ui.add_space(SM);
                                ui.label(
                                    RichText::new("THIS PC")
                                        .role(Type::LabelMd)
                                        .color(p.on_surface_variant),
                                );
                                ui.add_space(XS);
                                if components::secondary_button(ui, &p, "Received files").clicked() {
                                    self.files_tab = FilesSubTab::ThisDevice;
                                    self.local_selected_root = None;
                                    self.local_current_dir = Some(self.root.join("files"));
                                }
                                ui.add_space(XS);
                                if components::soft_button(ui, &p, true, "+ Share PC folder…")
                                    .clicked()
                                    && let Some(picked) = rfd::FileDialog::new().pick_folder()
                                {
                                    if let Err(e) = crate::roots::grant(&self.db, &picked) {
                                        self.error_banner = e.to_string();
                                    } else {
                                        self.files_tab = FilesSubTab::SharedFolders;
                                    }
                                }
                            }

                            // Storage bar at bottom of left explorer rail
                            if let Some(listing) = &self.phone_listing
                                && let (Some(free), Some(total)) =
                                    (listing.free_bytes, listing.total_bytes)
                                && total > 0
                            {
                                let used = total.saturating_sub(free);
                                let frac = (used as f32 / total as f32).clamp(0.0, 1.0);
                                ui.add_space(MD);
                                ui.label(
                                    RichText::new(format!(
                                        "{} free of {}",
                                        format_bytes(free),
                                        format_bytes(total)
                                    ))
                                    .role(Type::BodySm)
                                    .color(p.on_surface_variant),
                                );
                                ui.add(
                                    egui::ProgressBar::new(frac)
                                        .desired_width(ui.available_width()),
                                );
                            }
                        });
                },
            );

            // Right Directory Contents Pane
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.set_min_height((avail_h - SECTION).max(0.));
                            if !self.phone_browse_error.is_empty() {
                                components::pill_badge(
                                    ui,
                                    &self.phone_browse_error,
                                    p.on_warning,
                                    p.warning,
                                    None,
                                );
                                ui.add_space(SM);
                            }

                            let Some(root) = self.phone_current_root.clone() else {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(ROW);
                                    if self.phone_browse_loading {

                                        ui.label("Loading folders…");
                                    } else {
                                        ui.label(
                                            RichText::new(
                                                "Select a folder on the left to inspect its contents.",
                                            )
                                            .role(Type::BodyMd)
                                            .color(p.on_surface_variant),
                                        );
                                    }
                                });
                                return;
                            };

                            // Breadcrumb bar
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = SM;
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
                                    ui.label(RichText::new("›").color(p.on_surface_variant));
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
                                    ui.label("Loading folder…");
                                }
                                let can_edit = root.writable
                                    && self.peer_features.as_ref().is_some_and(|f| f.browse_write);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if can_edit {
                                            components::pill_badge(
                                                ui,
                                                "Can edit",
                                                p.success_container,
                                                p.success,
                                                None,
                                            );
                                        } else if components::secondary_button(
                                            ui,
                                            &p,
                                            "Read-only · Request edit",
                                        )
                                        .clicked()
                                        {
                                            self.request_folder_modal =
                                                Some((root.name.clone(), true));
                                        }
                                    },
                                );
                            });

                            // Active pull / paused pull banner
                            if let Some(active) = &self.active_transfer {
                                ui.add_space(SM);
                                egui::Frame::new()
                                    .fill(p.surface_container)

                                    .corner_radius(CornerRadius::same(R_CHIP))
                                    .inner_margin(Margin::symmetric(MD as i8, SM as i8))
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
                                                .role(Type::BodySm)
                                                .color(p.primary),
                                            );
                                            ui.add(
                                                egui::ProgressBar::new(frac)
                                                    .desired_width(TILE_MIN)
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
                                ui.add_space(SM);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("Paused: {}", pentry.name))
                                            .role(Type::BodySm)
                                            .color(p.warning_text()),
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

                            ui.add_space(SM);

                            let Some(listing) = self.phone_listing.clone() else {
                                return;
                            };

                            let root_writable = root.writable
                                && self.peer_features.as_ref().is_some_and(|f| f.browse_write);

                            // Compact Explorer Toolbar
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = SM;
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.file_search)
                                        .hint_text("Search folder…")
                                        .desired_width(SHORT_INPUT),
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
                                ui.add_space(SM);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = SM;
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.new_folder_name)
                                            .hint_text("New folder…")
                                            .desired_width(TILE_MIN),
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

                            ui.add_space(SM);
                            ui.add_space(SM);
                            ui.add_space(SM);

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
                                            .role(Type::BodySm)
                                            .color(p.primary),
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
                                ui.add_space(SM);
                            }

                            egui::ScrollArea::vertical()
                                .id_salt("phone_listing_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if entries.is_empty() {
                                        ui.label(
                                            RichText::new("No matching items in this folder.")
                                                .role(Type::BodyMd)
                                                .color(p.on_surface_variant),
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
        // File-manager keyboard shortcuts when no text box has keyboard focus.
        if !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.selected_file_ids.clear();
            } else if ctx.input(|i| i.key_pressed(egui::Key::Backspace))
                && !self.phone_breadcrumbs.is_empty()
                && let Some(peer) = self.peer.clone()
            {
                self.phone_breadcrumbs.pop();
                let parent = self.phone_breadcrumbs.last().map(|(id, _)| id.clone());
                self.phone_browse_loading = true;
                net::spawn_list_folder(
                    &self.runtime,
                    peer,
                    self.effective_hint_ip(),
                    root_id.to_string(),
                    parent,
                    self.events(ctx),
                );
            } else if ctx.input(|i| i.key_pressed(egui::Key::F5))
                && let Some(peer) = self.peer.clone()
            {
                let cur = self.phone_breadcrumbs.last().map(|(id, _)| id.clone());
                self.phone_browse_loading = true;
                net::spawn_list_folder(
                    &self.runtime,
                    peer,
                    self.effective_hint_ip(),
                    root_id.to_string(),
                    cur,
                    self.events(ctx),
                );
            } else if root_writable
                && ctx.input(|i| i.key_pressed(egui::Key::Delete))
                && !self.selected_file_ids.is_empty()
            {
                let sel: Vec<_> = entries
                    .iter()
                    .filter(|e| self.selected_file_ids.contains(&e.id))
                    .cloned()
                    .collect();
                if !sel.is_empty() {
                    self.delete_entry_modal = Some((root_id.to_string(), sel));
                }
            } else if root_writable
                && ctx.input(|i| i.key_pressed(egui::Key::F2))
                && self.selected_file_ids.len() == 1
                && let Some(entry) = entries
                    .iter()
                    .find(|e| self.selected_file_ids.contains(&e.id))
            {
                self.rename_entry_modal =
                    Some((root_id.to_string(), entry.clone(), entry.name.clone()));
            }
        }

        // Compact column header row
        ui.horizontal(|ui| {
            ui.add_space(28.0);
            ui.label(
                RichText::new("Name")
                    .role(Type::LabelMd)
                    .color(p.on_surface_variant),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(126.0);
                ui.label(
                    RichText::new("Size")
                        .role(Type::LabelMd)
                        .color(p.on_surface_variant),
                );
                ui.add_space(28.0);
                ui.label(
                    RichText::new("Type")
                        .role(Type::LabelMd)
                        .color(p.on_surface_variant),
                );
            });
        });
        ui.separator();

        for entry in entries {
            let selected = self.selected_file_ids.contains(&entry.id);
            let menu_open = self.open_file_menu_id.as_deref() == Some(entry.id.as_str());
            let row_resp = egui::Frame::new()
                .fill(if selected {
                    p.secondary_container
                } else {
                    CLEAR
                })
                .corner_radius(CornerRadius::same(R_SM))
                .inner_margin(Margin::symmetric(SM as i8, XS as i8))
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
                        let (icon_rect, _) =
                            ui.allocate_exact_size(egui::vec2(LG, LG), egui::Sense::hover());
                        theme::paint_icon(
                            ui.painter(),
                            icon_rect,
                            if entry.is_dir {
                                theme::IconKind::Folder
                            } else {
                                theme::IconKind::File
                            },
                            if entry.is_dir {
                                p.primary
                            } else {
                                p.on_surface_variant
                            },
                        );
                        let name_w = (ui.available_width() - 250.0).max(120.0);
                        let name_resp = ui.add_sized(
                            egui::vec2(name_w, 24.0),
                            egui::Label::new(RichText::new(&entry.name).role(Type::BodyMd).color(
                                if selected {
                                    p.on_secondary_container
                                } else {
                                    p.on_surface
                                },
                            ))
                            .truncate()
                            .sense(egui::Sense::click()),
                        );
                        if name_resp.double_clicked() {
                            if entry.is_dir {
                                self.open_remote_folder(ctx, root_id, entry);
                            } else {
                                self.start_pull_entry(ctx, root_id, entry, None);
                            }
                        } else if name_resp.clicked() {
                            let ctrl = ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);
                            if ctrl {
                                if selected {
                                    self.selected_file_ids.remove(&entry.id);
                                } else {
                                    self.selected_file_ids.insert(entry.id.clone());
                                }
                            } else {
                                self.selected_file_ids.clear();
                                self.selected_file_ids.insert(entry.id.clone());
                            }
                        }
                        let row_hovered =
                            ui.rect_contains_pointer(ui.max_rect().expand2(egui::vec2(0., 2.)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // Fixed action column so rows never jump on hover.
                            ui.allocate_ui_with_layout(
                                egui::vec2(120.0, 26.0),
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if row_hovered
                                        || selected
                                        || menu_open
                                        || self.accessibility.always_show_actions
                                    {
                                        let mresp = ui.menu_button("···", |ui| {
                                            self.render_entry_context_menu(
                                                ui,
                                                ctx,
                                                root_id,
                                                root_writable,
                                                entry,
                                            );
                                        });
                                        if mresp.inner.is_some() {
                                            self.open_file_menu_id = Some(entry.id.clone());
                                        } else if menu_open {
                                            self.open_file_menu_id = None;
                                        }
                                        if entry.is_dir {
                                            if components::soft_button(ui, &p, true, "Open")
                                                .clicked()
                                            {
                                                self.open_remote_folder(ctx, root_id, entry);
                                            }
                                        } else if components::soft_button(ui, &p, true, "Download")
                                            .clicked()
                                        {
                                            self.start_pull_entry(ctx, root_id, entry, None);
                                        }
                                    }
                                },
                            );
                            ui.add_sized(
                                egui::vec2(72.0, 20.0),
                                egui::Label::new(
                                    RichText::new(if entry.is_dir {
                                        "—".to_string()
                                    } else {
                                        format_bytes(entry.size)
                                    })
                                    .role(Type::BodySm)
                                    .color(p.on_surface_variant),
                                ),
                            );
                            ui.add_sized(
                                egui::vec2(48.0, 20.0),
                                egui::Label::new(
                                    RichText::new(if entry.is_dir {
                                        "DIR"
                                    } else {
                                        components::file_type_tag(&entry.name, "file")
                                    })
                                    .role(Type::LabelMd)
                                    .color(p.on_surface_variant),
                                ),
                            );
                        });
                    });
                });
            row_resp.response.context_menu(|ui| {
                self.render_entry_context_menu(ui, ctx, root_id, root_writable, entry);
            });
        }
        // Compact status footer
        let sel_bytes: u64 = entries
            .iter()
            .filter(|e| self.selected_file_ids.contains(&e.id) && !e.is_dir)
            .map(|e| e.size)
            .sum();
        ui.add_space(SM);
        ui.separator();
        ui.horizontal(|ui| {
            let status = if self.selected_file_ids.is_empty() {
                format!("{} items", entries.len())
            } else {
                format!(
                    "{} items  ·  {} selected ({})",
                    entries.len(),
                    self.selected_file_ids.len(),
                    format_bytes(sel_bytes)
                )
            };
            ui.label(
                RichText::new(status)
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(
                        "Double-click to open  ·  Right-click for more  ·  Backspace = Up",
                    )
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
                );
            });
        });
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
        let avail_w = ui.available_width().min(ui.clip_rect().width());
        let cols = ((avail_w / TILE).floor() as usize).max(1);
        let gap = MD;
        let tile_w = ((avail_w - gap * ((cols - 1) as f32) - SM) / cols as f32).max(TILE_MIN);

        for row_entries in entries.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for entry in row_entries {
                    let selected = self.selected_file_ids.contains(&entry.id);
                    let card_resp = egui::Frame::new()
                        .fill(if selected {
                            p.surface_container
                        } else {
                            p.surface
                        })
                        .corner_radius(CornerRadius::same(R_CARD))
                        .inner_margin(Margin::same(MD as i8))
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(tile_w - XL, 0.),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(tile_w - XL);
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
                                                    .role(Type::BodySm)
                                                    .color(p.on_surface_variant),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(SM);
                                    let (icon_rect, icon_resp) = ui.allocate_exact_size(
                                        egui::vec2(ui.available_width(), TOP_BAR),
                                        egui::Sense::click(),
                                    );
                                    theme::paint_icon(
                                        ui.painter(),
                                        egui::Rect::from_center_size(
                                            icon_rect.center(),
                                            egui::vec2(SECTION, SECTION),
                                        ),
                                        if entry.is_dir {
                                            theme::IconKind::Folder
                                        } else {
                                            theme::IconKind::File
                                        },
                                        if entry.is_dir {
                                            p.primary
                                        } else {
                                            p.on_surface_variant
                                        },
                                    );
                                    ui.add_space(SM);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&entry.name)
                                                .role(Type::LabelMd)
                                                .color(p.on_surface),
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
                                },
                            );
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
            ui.add_space(SM);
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
        self.render_this_device_explorer_inner(ui, false);
    }

    fn render_this_device_explorer_inner(&mut self, ui: &mut egui::Ui, compact: bool) {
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
        let avail_h = (ui.available_height() - LG).max(0.);
        let avail_w = ui.available_width() - if compact { 0. } else { XL * 2. };
        let left_w = if compact {
            150.0_f32.min((avail_w * 0.34).max(120.0))
        } else {
            PANE_MAX.min((avail_w * 0.28).max(PANE_MIN))
        };
        let right_w = (avail_w - left_w - LG).max(SIDEBAR);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = LG;
            if !compact {
                ui.add_space(XL);
            }
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    components::surface_card(&p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height((avail_h - SECTION).max(0.));
                        ui.label(
                            RichText::new("Locations on this PC")
                                .role(Type::TitleSm)
                                .color(p.on_surface),
                        );
                        ui.add_space(SM);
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
                        ui.add_space(SM);
                        for root in &roots {
                            if let Ok(path) = crate::roots::resolve(&self.db, &root.id, None) {
                                let active = current_dir.starts_with(&path);
                                if components::filter_pill(ui, &p, active, &root.name).clicked() {
                                    self.local_selected_root = Some(root.id.clone());
                                    self.local_current_dir = Some(path);
                                }
                                ui.add_space(XS);
                            }
                        }
                        ui.add_space(SM);
                        if components::soft_button(ui, &p, true, "+ Add shared folder…").clicked()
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
                    components::surface_card(&p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height((avail_h - SECTION).max(0.));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(current_dir.display().to_string())
                                        .role(Type::TitleSm)
                                        .color(p.on_surface),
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
                        ui.add_space(MD);
                        ui.add_space(SM);
                        ui.add_space(SM);

                        egui::ScrollArea::vertical()
                            .id_salt("pc_explorer_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let Ok(read) = std::fs::read_dir(&current_dir) else {
                                    ui.label(
                                        RichText::new("Unable to read directory contents.")
                                            .role(Type::BodyMd)
                                            .color(p.on_surface_variant),
                                    );
                                    return;
                                };
                                let mut items: Vec<_> = read.filter_map(|e| e.ok()).collect();
                                items.sort_by_key(|e| {
                                    let is_dir = e.file_type().map(|t| !t.is_dir()).unwrap_or(true);
                                    (is_dir, e.file_name().to_string_lossy().to_ascii_lowercase())
                                });
                                if items.is_empty() {
                                    ui.label(
                                        RichText::new("This folder is empty.")
                                            .role(Type::BodyMd)
                                            .color(p.on_surface_variant),
                                    );
                                    return;
                                }
                                for entry in items {
                                    let path = entry.path();
                                    let name = entry.file_name().to_string_lossy().into_owned();
                                    let meta = entry.metadata().ok();
                                    let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
                                    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                                    let row = egui::Frame::new()
                                        .fill(CLEAR)
                                        .corner_radius(CornerRadius::same(R_SM))
                                        .inner_margin(Margin::symmetric(SM as i8, XS as i8))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                let (icon_rect, _) = ui.allocate_exact_size(
                                                    egui::vec2(LG, LG),
                                                    egui::Sense::hover(),
                                                );
                                                theme::paint_icon(
                                                    ui.painter(),
                                                    icon_rect,
                                                    if is_dir {
                                                        theme::IconKind::Folder
                                                    } else {
                                                        theme::IconKind::File
                                                    },
                                                    if is_dir {
                                                        p.primary
                                                    } else {
                                                        p.on_surface_variant
                                                    },
                                                );
                                                let name_w =
                                                    (ui.available_width() - 180.0).max(80.0);
                                                let name_resp = ui.add_sized(
                                                    egui::vec2(name_w, 24.0),
                                                    egui::Label::new(
                                                        RichText::new(&name)
                                                            .role(Type::BodyMd)
                                                            .color(p.on_surface),
                                                    )
                                                    .truncate()
                                                    .sense(egui::Sense::click()),
                                                );
                                                if name_resp.double_clicked() {
                                                    if is_dir {
                                                        self.local_current_dir = Some(path.clone());
                                                    } else if let Err(e) =
                                                        storage::open_local_file(&path)
                                                    {
                                                        self.error_banner = e.to_string();
                                                    }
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
                                                                && !compact
                                                                && components::soft_button(
                                                                    ui, &p, true, "Send",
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
                                                                    storage::open_local_file(&path)
                                                            {
                                                                self.error_banner = e.to_string();
                                                            }
                                                        }
                                                        if !is_dir {
                                                            ui.label(
                                                                RichText::new(format_bytes(size))
                                                                    .role(Type::BodySm)
                                                                    .color(p.on_surface_variant),
                                                            );
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    row.response.context_menu(|ui| {
                                        if ui.button("Open").clicked() {
                                            if is_dir {
                                                self.local_current_dir = Some(path.clone());
                                            } else if let Err(e) = storage::open_local_file(&path) {
                                                self.error_banner = e.to_string();
                                            }
                                            ui.close();
                                        }
                                        if !is_dir && ui.button("Show in Explorer").clicked() {
                                            if let Err(e) = storage::reveal_local_file(&path) {
                                                self.error_banner = e.to_string();
                                            }
                                            ui.close();
                                        }
                                        if !is_dir && ui.button("Share Wi-Fi link…").clicked() {
                                            self.open_lan_share_picker(path.clone());
                                            ui.close();
                                        }
                                        if !is_dir
                                            && self.peer.is_some()
                                            && ui.button("Send to paired device").clicked()
                                        {
                                            self.queue_paths(std::slice::from_ref(&path));
                                            self.tab = NavTab::Workspace;
                                            ui.close();
                                        }
                                    });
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
            .fill(p.surface)
            .inner_margin(Margin::same(XL as i8))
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
                                    ui.add_space(MD);
                                    match crate::roots::roots(&self.db) {
                                        Ok(roots) if roots.is_empty() => {
                                            ui.label(
                                                RichText::new("No PC folders shared yet.")
                                                    .role(Type::BodySm)
                                                    .color(p.on_surface_variant),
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
                                                            .role(Type::LabelMd)
                                                            .color(p.on_surface),
                                                    );
                                                    ui.add_space(SM);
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
                                                ui.add_space(SM);
                                            }
                                        }
                                        Err(e) => {
                                            ui.label(
                                                RichText::new(e.to_string())
                                                    .role(Type::BodySm)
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
                                    ui.add_space(MD);
                                    if self.phone_roots.is_empty() {
                                        ui.label(
                                            RichText::new("No granted phone folders visible yet.")
                                                .role(Type::BodySm)
                                                .color(p.on_surface_variant),
                                        );
                                    } else {
                                        for r in &self.phone_roots.clone() {
                                            components::elevated_card(&p).show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(&r.name)
                                                            .role(Type::LabelMd)
                                                            .color(p.on_surface),
                                                    );
                                                    components::pill_badge(
                                                        ui,
                                                        if r.writable {
                                                            "Read & write"
                                                        } else {
                                                            "Read only"
                                                        },
                                                        p.surface,
                                                        p.on_surface_variant,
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
                                            ui.add_space(SM);
                                        }
                                    }
                                });
                            });
                        });
                    });
            });
    }
}
