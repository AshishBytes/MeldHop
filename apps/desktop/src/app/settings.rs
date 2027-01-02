use super::*;

impl MeldHopApp {
    fn start_update_check(&mut self, ctx: &egui::Context) {
        if matches!(
            self.update_state,
            state::UpdateState::Checking | state::UpdateState::Downloading { .. }
        ) {
            return;
        }
        self.update_state = state::UpdateState::Checking;
        let events = self.events(ctx);
        std::thread::spawn(move || {
            let result = crate::updater::check_for_updates().map_err(|e| e.to_string());
            events.send(AppEvent::UpdateCheckResult(result));
        });
    }

    fn start_update_download(&mut self, ctx: &egui::Context, info: crate::updater::UpdateInfo) {
        if matches!(self.update_state, state::UpdateState::Downloading { .. }) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let initial_total = info.asset_size.unwrap_or(0);
        self.update_state = state::UpdateState::Downloading {
            info: info.clone(),
            transferred: 0,
            total: initial_total,
            cancel: cancel.clone(),
        };
        let events = self.events(ctx);
        let root = self.root.clone();
        std::thread::spawn(move || {
            let mut last_sent = Instant::now() - Duration::from_secs(1);
            let result =
                crate::updater::download_and_verify(&info, &root, &cancel, &mut |done, total| {
                    if done == total || last_sent.elapsed() >= Duration::from_millis(120) {
                        last_sent = Instant::now();
                        events.send(AppEvent::UpdateProgress {
                            transferred: done,
                            total,
                        });
                    }
                })
                .map_err(|e| e.to_string());
            events.send(AppEvent::UpdateDownloadFinished(result));
        });
    }

    fn updates_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let portable = crate::updater::is_portable_install();
        components::section_heading(
            ui,
            &p,
            "Updates",
            Some("Windows and Android use the same stable release. Check GitHub when you choose."),
        );
        ui.add_space(SM);
        ui.label(
            RichText::new(format!(
                "Installed · v{}  ·  Windows {}",
                env!("CARGO_PKG_VERSION"),
                if portable { "Portable" } else { "Installer" }
            ))
            .role(Type::BodySm)
            .color(p.on_surface_variant),
        );
        ui.add_space(SM);

        if ui.link("Windows, Android & web downloads").clicked()
            && let Err(e) =
                storage::open_validated_url("https://ashishbytes.github.io/MeldHop/#downloads")
        {
            self.error_banner = e.to_string();
        }
        ui.add_space(SM);
        let snapshot = self.update_state.clone();
        match snapshot {
            state::UpdateState::Idle => {
                if components::primary_button(ui, &p, true, "Check for updates").clicked() {
                    self.start_update_check(ctx);
                }
            }
            state::UpdateState::Checking => {
                ui.horizontal_wrapped(|ui| {
                    let _ = components::primary_button(ui, &p, false, "Checking…");
                    ui.label(
                        RichText::new("Contacting GitHub Releases…")
                            .role(Type::BodySm)
                            .color(p.on_surface_variant),
                    );
                });
            }
            state::UpdateState::UpToDate => {
                ui.label(
                    RichText::new(format!(
                        "You are up to date (v{}).",
                        env!("CARGO_PKG_VERSION")
                    ))
                    .role(Type::BodySm)
                    .color(p.on_surface),
                );
                ui.add_space(XS);
                if components::secondary_button(ui, &p, "Check again").clicked() {
                    self.start_update_check(ctx);
                }
            }
            state::UpdateState::Available(info) => {
                let size_text = info
                    .asset_size
                    .map(|s| format!(" · {}", format_bytes(s)))
                    .unwrap_or_default();
                ui.label(
                    RichText::new(format!("Update available: v{}{size_text}", info.version))
                        .role(Type::TitleSm)
                        .color(p.primary),
                );
                ui.label(
                    RichText::new(format!("Package: {}", info.asset_name))
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
                if !info.release_notes.is_empty() {
                    ui.add_space(XS);
                    ui.collapsing("Release notes", |ui| {
                        ui.label(
                            RichText::new(&info.release_notes)
                                .role(Type::BodySm)
                                .color(p.on_surface_variant),
                        );
                    });
                }
                ui.add_space(SM);
                ui.horizontal_wrapped(|ui| {
                    if components::primary_button(ui, &p, true, "Download update").clicked() {
                        self.start_update_download(ctx, info.clone());
                    }
                    if components::secondary_button(ui, &p, "Open on GitHub").clicked()
                        && let Err(e) = storage::open_validated_url(&info.html_url)
                    {
                        self.error_banner = e.to_string();
                    }
                    if components::secondary_button(ui, &p, "Check again").clicked() {
                        self.start_update_check(ctx);
                    }
                });
            }
            state::UpdateState::Downloading {
                info,
                transferred,
                total,
                cancel,
            } => {
                let frac = if total > 0 {
                    (transferred as f32 / total as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                ui.label(
                    RichText::new(format!(
                        "Downloading v{} ({})",
                        info.version, info.asset_name
                    ))
                    .role(Type::BodySm)
                    .color(p.on_surface),
                );
                ui.add(egui::ProgressBar::new(frac).animate(total == 0));
                let progress_label = if total > 0 {
                    format!("{} / {}", format_bytes(transferred), format_bytes(total))
                } else {
                    format_bytes(transferred)
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(progress_label)
                            .role(Type::BodySm)
                            .color(p.on_surface_variant),
                    );
                    if components::danger_button(ui, &p, "Cancel").clicked() {
                        cancel.store(true, Ordering::Relaxed);
                    }
                });
            }
            state::UpdateState::Ready(verified) => {
                let prefix = &verified.sha256_hex[..16.min(verified.sha256_hex.len())];
                ui.label(
                    RichText::new(format!(
                        "v{} downloaded and verified ({}).",
                        verified.version,
                        format_bytes(verified.bytes)
                    ))
                    .role(Type::TitleSm)
                    .color(p.on_surface),
                );
                ui.label(
                    RichText::new(format!(
                        "SHA-256 verified: {prefix}…  ·  {}",
                        verified.asset_name
                    ))
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
                );
                let note = if verified.portable {
                    "Portable mode: extract the archive over your app folder after closing MeldHop. Your ./data folder is untouched."
                } else {
                    "Windows installers are currently unsigned, so SmartScreen may warn on first launch. Close MeldHop if the installer prompts you."
                };
                ui.label(
                    RichText::new(note)
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
                ui.add_space(SM);
                ui.horizontal_wrapped(|ui| {
                    let action_label = if verified.portable {
                        "Open update ZIP"
                    } else {
                        "Install update"
                    };
                    if components::primary_button(ui, &p, true, action_label).clicked() {
                        let res = if verified.portable {
                            crate::updater::reveal_portable_zip(&verified)
                        } else {
                            crate::updater::launch_installer(&verified)
                        };
                        if let Err(e) = res {
                            self.update_state = state::UpdateState::Error(e.to_string());
                        }
                    }
                    if components::secondary_button(ui, &p, "Check again").clicked() {
                        self.start_update_check(ctx);
                    }
                });
            }
            state::UpdateState::Error(err) => {
                ui.label(RichText::new(err).role(Type::BodySm).color(p.error));
                ui.add_space(XS);
                if components::primary_button(ui, &p, true, "Retry check").clicked() {
                    self.start_update_check(ctx);
                }
            }
        }
    }

    fn appearance_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let before = self.appearance.clone();
        ui.label(RichText::new("Colors").role(Type::TitleMd));
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let row = ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Mode").role(Type::TitleSm));
                for mode in [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark] {
                    if components::filter_pill(ui, &p, self.appearance.mode == mode, mode.label())
                        .clicked()
                    {
                        self.appearance.mode = mode;
                    }
                }
            });
            search::mark(ui, "Mode", &row.response);
            setting_divider(ui);
            let row = ui.horizontal_wrapped(|ui| {
                let custom = matches!(self.appearance.accent, Accent::Custom(_));
                if components::filter_pill(ui, &p, custom || self.show_custom, "Custom color")
                    .clicked()
                {
                    self.show_custom = !self.show_custom;
                    self.theme_error.clear();
                    if let Accent::Custom(value) = self.appearance.accent {
                        self.custom_hex = format!("#{value:06X}");
                    }
                }
                if let Accent::Custom(value) = self.appearance.accent {
                    ui.label(
                        RichText::new(format!("#{value:06X}"))
                            .role(Type::MonoSm)
                            .color(p.primary),
                    );
                }
                if components::secondary_button(
                    ui,
                    &p,
                    &format!(
                        "Saved themes  ·  {} / {MAX_THEMES}",
                        self.appearance.saved.len()
                    ),
                )
                .clicked()
                {
                    self.show_themes = !self.show_themes;
                    self.theme_error.clear();
                }
            });
            search::mark(ui, "Custom color", &row.response);
            search::mark(ui, "Saved themes", &row.response);
            if self.show_custom {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.custom_hex)
                            .hint_text("#8054DB")
                            .desired_width(HEX_WIDTH),
                    );
                    if components::primary_button(ui, &p, true, "Apply").clicked() {
                        match Accent::parse(&self.custom_hex) {
                            Ok(accent) => {
                                self.appearance.accent = accent;
                                self.theme_error.clear();
                            }
                            Err(msg) => self.theme_error = msg.into(),
                        }
                    }
                    ui.label(
                        RichText::new("Lightness adjusts for text and button contrast.")
                            .role(Type::BodySm)
                            .color(p.on_surface_variant),
                    );
                });
            }
            let visible = transition(ctx, ui.id().with("saved_themes"), self.show_themes);
            if visible > 0. {
                ui.scope(|ui| {
                    ui.set_opacity(visible);
                    if !self.show_themes {
                        ui.disable();
                    }
                    if components::filter_pill(
                        ui,
                        &p,
                        self.appearance.mode == ThemeMode::System
                            && self.appearance.accent == Accent::Cobalt,
                        "Default · System · Cobalt",
                    )
                    .clicked()
                    {
                        self.appearance.mode = ThemeMode::System;
                        self.appearance.accent = Accent::Cobalt;
                        self.appearance.style = VisualStyle::Atmosphere;
                        self.appearance.use_file_theme = false;
                        self.show_custom = false;
                    }
                    for (i, t) in before.saved.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            if components::filter_pill(
                                ui,
                                &p,
                                t.mode == self.appearance.mode
                                    && t.accent == self.appearance.accent
                                    && t.style == self.appearance.style
                                    && !self.appearance.use_file_theme,
                                &t.name,
                            )
                            .clicked()
                            {
                                self.appearance.mode = t.mode;
                                self.appearance.accent = t.accent;
                                self.appearance.style = t.style;
                                self.appearance.use_file_theme = false;
                                self.show_custom = false;
                            }
                            if components::secondary_button(ui, &p, "Rename").clicked() {
                                self.renaming = Some(i);
                                self.theme_name.clone_from(&t.name);
                            }
                            if components::danger_button(ui, &p, "Delete").clicked() {
                                self.appearance.saved.remove(i);
                                self.renaming = None;
                                self.theme_name.clear();
                            }
                        });
                    }
                    if self.renaming.is_some() || self.appearance.saved.len() < MAX_THEMES {
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.theme_name)
                                    .hint_text("Theme name")
                                    .char_limit(32),
                            );
                            let label = if self.renaming.is_some() {
                                "Save name"
                            } else {
                                "Save current theme"
                            };
                            if components::primary_button(ui, &p, true, label).clicked() {
                                match self.appearance.set_name(&self.theme_name, self.renaming) {
                                    Ok(()) => {
                                        self.theme_name.clear();
                                        self.renaming = None;
                                        self.theme_error.clear();
                                    }
                                    Err(e) => self.theme_error = e.into(),
                                }
                            }
                            if self.renaming.is_some()
                                && components::secondary_button(ui, &p, "Cancel").clicked()
                            {
                                self.renaming = None;
                                self.theme_name.clear();
                                self.theme_error.clear();
                            }
                        });
                    }
                });
            }
            if self.appearance != before {
                self.theme_error.clear();
                self.apply_theme(ctx, self.appearance.mode);
            }
            if !self.theme_error.is_empty() {
                ui.label(
                    RichText::new(&self.theme_error)
                        .color(p.error)
                        .role(Type::BodySm),
                );
            }
        });
        ui.add_space(LG);
        let style_heading = ui.label(RichText::new("Visual style").role(Type::TitleMd));
        search::mark(ui, "Visual style", &style_heading);
        ui.label(
            RichText::new("Applies ambient lighting, frosted translucency, corners, and shadows across the app.")
                .role(Type::BodySm)
                .color(p.on_surface_variant),
        );
        ui.add_space(XS);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(LG, MD);
            let columns = if ui.available_width() >= 600. { 3 } else { 2 };
            for row in VisualStyle::ALL.chunks(columns) {
                ui.columns(columns, |cols| {
                    for (col, &style) in cols.iter_mut().zip(row) {
                        let selected =
                            self.appearance.style == style && !self.appearance.use_file_theme;
                        if visual_style_preview(
                            col,
                            &self.palette,
                            self.appearance.accent,
                            style,
                            selected,
                        )
                        .clicked()
                        {
                            self.appearance.style = style;
                            self.appearance.use_file_theme = false;
                            self.theme_error.clear();
                            self.apply_theme(ctx, self.appearance.mode);
                        }
                    }
                });
            }
        });
        ui.add_space(LG);
        let file_heading = ui.label(RichText::new("Theme file (theme.conf)").role(Type::TitleMd));
        search::mark(ui, "Theme file", &file_heading);
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut use_file = self.appearance.use_file_theme;
            if components::toggle_switch(
                ui,
                &p,
                &mut use_file,
                "Use theme.conf (live reload)",
                Some("Automatically reloads colors, glass alpha, radius, and background mode when saved."),
            ) {
                self.appearance.use_file_theme = use_file;
                if use_file {
                    let path = self.theme_file_path();
                    if let Err(e) = theme_file::ensure_theme_template(&path, p.primary_container) {
                        self.theme_error = format!("Could not create theme.conf: {e}");
                    }
                }
                self.apply_theme(ctx, self.appearance.mode);
            }
            setting_divider(ui);
            ui.horizontal_wrapped(|ui| {
                if components::secondary_button(ui, &p, "Open theme.conf").clicked() {
                    let path = self.theme_file_path();
                    if let Err(e) = theme_file::ensure_theme_template(&path, p.primary_container) {
                        self.theme_error = format!("Could not create theme.conf: {e}");
                    } else if let Err(e) = theme_file::open_in_editor(&path) {
                        self.theme_error = format!("Could not open editor: {e}");
                    }
                }
                if components::secondary_button(ui, &p, "Import theme file…").clicked()
                    && let Some(src) = rfd::FileDialog::new()
                        .add_filter("Theme files", &["conf", "json"])
                        .pick_file()
                {
                    let dest = self.theme_file_path();
                    match theme_file::import_theme_file(&src, &dest) {
                        Ok(_) => {
                            self.appearance.use_file_theme = true;
                            self.theme_error.clear();
                            self.apply_theme(ctx, self.appearance.mode);
                        }
                        Err(e) => self.theme_error = format!("Could not import theme: {e}"),
                    }
                }
            });
            ui.label(
                RichText::new(self.theme_file_path().display().to_string())
                    .role(Type::MonoSm)
                    .color(p.on_surface_variant),
            );
        });
        ui.add_space(LG);
        let heading = ui.label(RichText::new("Accent color").role(Type::TitleMd));
        search::mark(ui, "Accent color", &heading);
        ui.add_space(XS);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(LG, MD);
            let columns = if ui.available_width() >= 600. { 3 } else { 2 };
            for row in PRESETS.chunks(columns) {
                ui.columns(columns, |cols| {
                    for (col, &(accent, name)) in cols.iter_mut().zip(row) {
                        let selected = self.appearance.accent == accent;
                        if theme_preview(col, &self.palette, accent, name, selected).clicked() {
                            self.appearance.accent = accent;
                            self.show_custom = false;
                            self.theme_error.clear();
                            self.apply_theme(ctx, self.appearance.mode);
                        }
                    }
                });
            }
        });
    }

    fn hub_quick_tile(
        ui: &mut egui::Ui,
        p: &Palette,
        spacious: bool,
        title: &str,
        subtitle: &str,
    ) -> bool {
        let h = if spacious { 58.0 } else { 50.0 };
        let stroke = if theme::high_contrast_enabled() {
            Stroke::new(1.5_f32, p.outline)
        } else {
            Stroke::NONE
        };
        let frame_resp = egui::Frame::new()
            .fill(p.surface_container)
            .stroke(stroke)
            .corner_radius(R_CHIP)
            .inner_margin(Margin::symmetric(MD as i8, SM as i8))
            .show(ui, |ui| {
                ui.set_min_height(h - (SM * 2.0));
                ui.set_width(ui.available_width());
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).role(Type::LabelLg).color(p.on_surface));
                    ui.label(
                        RichText::new(subtitle)
                            .role(Type::BodySm)
                            .color(p.on_surface_variant),
                    );
                });
            });
        let resp = ui.interact(
            frame_resp.response.rect,
            ui.make_persistent_id(title),
            egui::Sense::click(),
        );
        if resp.hovered() {
            ui.painter().rect_stroke(
                frame_resp.response.rect,
                R_CHIP,
                Stroke::new(1.5_f32, p.primary),
                egui::StrokeKind::Inside,
            );
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(
                frame_resp.response.rect.expand(FOCUS),
                R_CHIP,
                Stroke::new(FOCUS, p.primary),
                egui::StrokeKind::Outside,
            );
        }
        search::mark(ui, title, &resp);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }

    fn render_status_preview_chip(
        ui: &mut egui::Ui,
        label: &str,
        fill: Color32,
        fg: Color32,
        shape_kind: u8,
        with_shape: bool,
    ) {
        egui::Frame::new()
            .fill(fill)
            .corner_radius(R_FULL)
            .inner_margin(Margin::symmetric(SM as i8, XS as i8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = XS;
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    let c = r.center();
                    if with_shape {
                        match shape_kind {
                            0 => {
                                // Check circle for Online
                                ui.painter().circle_stroke(c, 5.0, Stroke::new(1.3_f32, fg));
                                ui.painter().line_segment(
                                    [
                                        egui::pos2(c.x - 2.3, c.y + 0.1),
                                        egui::pos2(c.x - 0.6, c.y + 2.0),
                                    ],
                                    Stroke::new(1.3_f32, fg),
                                );
                                ui.painter().line_segment(
                                    [
                                        egui::pos2(c.x - 0.6, c.y + 2.0),
                                        egui::pos2(c.x + 2.6, c.y - 2.0),
                                    ],
                                    Stroke::new(1.3_f32, fg),
                                );
                            }
                            1 => {
                                // Pause ring for Offline
                                ui.painter().circle_stroke(c, 5.0, Stroke::new(1.3_f32, fg));
                                ui.painter().line_segment(
                                    [
                                        egui::pos2(c.x - 1.5, c.y - 2.2),
                                        egui::pos2(c.x - 1.5, c.y + 2.2),
                                    ],
                                    Stroke::new(1.3_f32, fg),
                                );
                                ui.painter().line_segment(
                                    [
                                        egui::pos2(c.x + 1.5, c.y - 2.2),
                                        egui::pos2(c.x + 1.5, c.y + 2.2),
                                    ],
                                    Stroke::new(1.3_f32, fg),
                                );
                            }
                            _ => {
                                // Exclamation triangle for Failed
                                let tri = vec![
                                    egui::pos2(c.x, c.y - 5.0),
                                    egui::pos2(c.x + 5.0, c.y + 4.2),
                                    egui::pos2(c.x - 5.0, c.y + 4.2),
                                    egui::pos2(c.x, c.y - 5.0),
                                ];
                                ui.painter().line(tri, Stroke::new(1.3_f32, fg));
                                ui.painter().line_segment(
                                    [egui::pos2(c.x, c.y - 1.5), egui::pos2(c.x, c.y + 1.2)],
                                    Stroke::new(1.3_f32, fg),
                                );
                                ui.painter()
                                    .circle_filled(egui::pos2(c.x, c.y + 2.9), 0.9, fg);
                            }
                        }
                    } else {
                        ui.painter().circle_filled(c, 3.5, fg);
                    }
                    ui.label(RichText::new(label).role(Type::LabelMd).color(fg));
                });
            });
    }

    fn quick_access(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        // Quick Access 2x3 grid
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            components::section_heading(
                ui,
                &p,
                "Quick Access",
                Some("One-click actions for everyday sharing and maintenance."),
            );
            ui.add_space(SM);
            let spacious = self.accessibility.spacious_controls;
            ui.columns(2, |cols| {
                if Self::hub_quick_tile(
                    &mut cols[0],
                    &p,
                    spacious,
                    "Share Wi-Fi link",
                    "Open on a phone without the app",
                ) {
                    self.open_web_drop_portal();
                }
                cols[0].add_space(SM);
                if Self::hub_quick_tile(
                    &mut cols[0],
                    &p,
                    spacious,
                    "Request folder",
                    "Ask paired phone for access",
                ) {
                    self.request_folder_modal = Some((String::new(), false));
                }
                cols[0].add_space(SM);
                if Self::hub_quick_tile(
                    &mut cols[0],
                    &p,
                    spacious,
                    "Received files",
                    "Open local downloads folder",
                ) {
                    self.tab = NavTab::Files;
                    self.files_tab = FilesSubTab::ThisDevice;
                    self.files_split_view = false;
                    self.local_current_dir = Some(self.root.join("files"));
                }

                if Self::hub_quick_tile(
                    &mut cols[1],
                    &p,
                    spacious,
                    "Send clipboard",
                    "Review & send text or image",
                ) {
                    self.tab = NavTab::Workspace;
                    self.workspace_subview = WorkspaceSubView::Chat;
                    self.open_clipboard_modal();
                }
                cols[1].add_space(SM);
                if Self::hub_quick_tile(
                    &mut cols[1],
                    &p,
                    spacious,
                    "Pair QR",
                    "Link another nearby device",
                ) {
                    self.tab = NavTab::Devices;
                    self.adding_device = true;
                    self.local_ifaces = net::local_interfaces();
                }
                cols[1].add_space(SM);
                if Self::hub_quick_tile(
                    &mut cols[1],
                    &p,
                    spacious,
                    "Check for updates",
                    "Manual GitHub Releases check",
                ) {
                    self.settings_page = SettingsPage::About;
                    self.start_update_check(ctx);
                }
            });
        });
    }

    fn keyboard_shortcuts(&self, ui: &mut egui::Ui) {
        let p = self.palette;
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            components::section_heading(
                ui,
                &p,
                "Keyboard shortcuts",
                Some("Use navigation shortcuts anywhere in the main window."),
            );
            ui.add_space(SM);
            for (key, desc) in [
                ("Ctrl+K", "Find a page or setting"),
                ("Ctrl+M", "Switch between mini and full window"),
                ("Ctrl+arrows", "Move the mini window to a screen edge"),
                ("Ctrl+End", "Return the mini window to the bottom right"),
                ("Ctrl+,", "Open Settings"),
                ("Alt+Left / Right", "Back / forward"),
                ("/ or Ctrl+F", "Search settings in this dialog"),
                ("Ctrl+V", "Paste image"),
                ("Backspace", "Up folder"),
                ("F2", "Rename"),
                ("F5", "Refresh"),
                ("Delete", "Remove selected"),
                ("Esc", "Clear / Close"),
            ] {
                ui.horizontal(|ui| {
                    egui::Frame::new()
                        .fill(p.surface_container_highest)
                        .corner_radius(R_SM)
                        .inner_margin(Margin::symmetric(SM as i8, XS as i8))
                        .show(ui, |ui| {
                            ui.label(RichText::new(key).role(Type::MonoSm).color(p.on_surface));
                        });
                    ui.add_space(XS);
                    ui.label(
                        RichText::new(desc)
                            .role(Type::BodyMd)
                            .color(p.on_surface_variant),
                    );
                });
                ui.add_space(XS);
            }
        });
    }

    fn render_accessibility_hub(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let before = self.accessibility.clone();
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            components::section_heading(
                ui,
                &p,
                "Accessibility controls",
                Some("Adjust readability, contrast, motion, and control spacing."),
            );
            ui.add_space(SM);
            let row = ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Text size")
                        .role(Type::LabelLg)
                        .color(p.on_surface),
                );
                for scale in [
                    TextScale::Compact,
                    TextScale::Default,
                    TextScale::Large,
                    TextScale::Xl,
                ] {
                    if components::filter_pill(
                        ui,
                        &p,
                        self.accessibility.text_scale == scale,
                        scale.label(),
                    )
                    .clicked()
                    {
                        self.accessibility.text_scale = scale;
                    }
                }
            });
            search::mark(ui, "Text size", &row.response);
            ui.add_space(MD);
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.high_contrast,
                "High contrast borders",
                Some("Stronger outlines and text"),
            );
            ui.add_space(SM);
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.reduce_motion,
                "Reduce motion",
                Some("Skip fades, slides and smooth scrolling."),
            );
            ui.add_space(SM);
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.spacious_controls,
                "Spacious controls",
                Some("Taller rows and buttons"),
            );
            ui.add_space(SM);
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.always_show_actions,
                "Always show ··· actions",
                Some("Keep message and file menus visible without hovering"),
            );
            ui.add_space(SM);
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.status_labels_and_shapes,
                "Status labels and shapes",
                Some("Always pair color dots with text or icons"),
            );
        });

        if self.accessibility != before {
            self.apply_accessibility(ctx);
        }

        ui.add_space(MD);

        // Live preview card
        let a = self.accessibility.clone();
        let preview_peer = if self.peer.is_some() {
            self.peer_label().to_string()
        } else {
            "My phone".to_string()
        };
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            components::section_heading(ui, &p, "Live preview", None);
            ui.add_space(SM);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = SM;
                Self::render_status_preview_chip(
                    ui,
                    "Online",
                    p.success_container,
                    p.success,
                    0,
                    a.status_labels_and_shapes,
                );
                Self::render_status_preview_chip(
                    ui,
                    "Offline",
                    p.on_warning,
                    p.warning,
                    1,
                    a.status_labels_and_shapes,
                );
                Self::render_status_preview_chip(
                    ui,
                    "Failed",
                    p.error_container,
                    p.on_error_container,
                    2,
                    a.status_labels_and_shapes,
                );
            });
            ui.add_space(MD);
            let bubble_stroke = if a.high_contrast {
                Stroke::new(1.5_f32, p.outline)
            } else {
                Stroke::NONE
            };
            let bubble_pad = if a.spacious_controls {
                LG as i8
            } else {
                MD as i8
            };
            let bubble_resp = egui::Frame::new()
                .fill(p.surface_container)
                .stroke(bubble_stroke)
                .corner_radius(R_CARD)
                .inner_margin(bubble_pad)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("https://github.com/AshishBytes/MeldHop")
                                    .role(Type::BodyMd)
                                    .color(p.primary)
                                    .underline(),
                            );
                            ui.add_space(XS);
                            ui.horizontal_wrapped(|ui| {
                                if components::soft_button(ui, &p, true, "Open link").clicked()
                                    && let Err(e) = storage::open_validated_url(
                                        "https://github.com/AshishBytes/MeldHop",
                                    )
                                {
                                    self.error_banner = e.to_string();
                                }
                                ui.label(
                                    RichText::new(format!("{preview_peer} · 5:05 PM"))
                                        .role(Type::BodySm)
                                        .color(p.on_surface_variant),
                                );
                            });
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let show_dots = a.always_show_actions
                                || ui.rect_contains_pointer(ui.max_rect().expand(LG));
                            if show_dots {
                                ui.menu_button("···", |ui| {
                                    ui.label(
                                        RichText::new("Preview menu")
                                            .role(Type::LabelMd)
                                            .color(p.on_surface_variant),
                                    );
                                    if ui.button("Copy link").clicked() {
                                        ui.ctx().copy_text(
                                            "https://github.com/AshishBytes/MeldHop".into(),
                                        );
                                        ui.close();
                                    }
                                });
                            }
                        });
                    });
                });
            let _ = bubble_resp;
            ui.add_space(XS);
            ui.label(
                RichText::new(if a.always_show_actions {
                    "Menu stays visible without hovering."
                } else {
                    "Hover the preview bubble to show the ··· menu."
                })
                .role(Type::BodySm)
                .color(p.on_surface_variant),
            );
        });
    }

    pub(super) fn render_settings(&mut self, ctx: &egui::Context, remote_active: bool) {
        let p = self.palette;
        let screen = ctx.content_rect().size();
        let size = egui::vec2((screen.x - 32.).min(1180.), (screen.y - 40.).min(690.));
        let rail_width =
            (size.x * 0.21).clamp(192. + (text_scale_factor() - 1.).max(0.) * 95., 240.);
        let id = navigation::settings_id();
        let mut close = false;
        let look = active_look();
        let modal = egui::Modal::new(id)
            .backdrop_color(Color32::from_black_alpha(if p.is_dark { 156 } else { 104 }))
            .area(
                egui::Modal::default_area(id)
                    .fade_in(!self.accessibility.reduce_motion)
                    .default_size(size),
            )
            .frame(
                egui::Frame::popup(&ctx.style())
                    .inner_margin(0)
                    .corner_radius(look.panel_radius)
                    .shadow(visual::soft_shadow(&p, look.shadow_strength * 1.15))
                    .stroke(if high_contrast_enabled() {
                        Stroke::new(1.5_f32, p.outline)
                    } else {
                        Stroke::new(
                            1_f32,
                            if p.is_dark {
                                Color32::from_white_alpha(
                                    (look.border_alpha * 180.0).clamp(0.0, 255.0) as u8,
                                )
                            } else {
                                p.outline.gamma_multiply(0.28)
                            },
                        )
                    })
                    .fill(visual::frosted_fill(
                        look.canvas(&p),
                        look.menu_alpha(p.is_dark).max(0.92),
                        p.is_dark,
                    )),
            )
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let rail = rect.with_max_x(rect.left() + rail_width);
                let body = rect.with_min_x(rail.right());
                let rule = Stroke::new(1_f32, p.outline.gamma_multiply(0.18));
                ui.painter().rect_filled(
                    rail,
                    CornerRadius {
                        nw: look.panel_radius,
                        sw: look.panel_radius,
                        ..Default::default()
                    },
                    visual::frosted_fill(
                        p.surface_container_low,
                        look.sidebar_alpha(p.is_dark).max(0.68),
                        p.is_dark,
                    ),
                );
                ui.painter().vline(rail.right(), rail.y_range(), rule);
                let pane = |id, rect| {
                    egui::UiBuilder::new()
                        .id_salt(id)
                        .max_rect(rect)
                        .layout(egui::Layout::top_down(egui::Align::Min))
                };
                let mut nav = ui.new_child(pane("categories", rail.shrink(MD)));
                nav.set_clip_rect(rail.shrink(2.));
                let action = self.settings_categories(&mut nav);
                let head = body.with_max_y(body.top() + TOP_BAR);
                ui.painter().hline(head.x_range(), head.bottom(), rule);
                let mut header = ui.new_child(pane("breadcrumb", head.shrink2(egui::vec2(LG, 0.))));
                header.horizontal_centered(|ui| {
                    if !remote_active || ui.available_width() > 540. * text_scale_factor() {
                        ui.label(
                            RichText::new("Settings")
                                .role(Type::BodyMd)
                                .color(p.on_surface_variant),
                        );
                        let (arrow, _) =
                            ui.allocate_exact_size(Vec2::splat(16.), egui::Sense::hover());
                        paint_icon(
                            ui.painter(),
                            arrow,
                            IconKind::ChevronRight,
                            p.on_surface_variant,
                        );
                    }
                    let heading = if self.navigation.settings_query.trim().is_empty() {
                        self.settings_page.title()
                    } else {
                        "Search results"
                    };
                    ui.label(RichText::new(heading).role(Type::TitleSm));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = components::icon_button(
                            ui,
                            &p,
                            IconKind::Close,
                            false,
                            "Close settings",
                        )
                        .clicked();
                        if remote_active
                            && components::danger_button(ui, &p, "Disconnect remote").clicked()
                        {
                            self.disconnect_remote(ctx);
                        }
                    });
                });
                let content = body
                    .with_min_y(head.bottom() + 1.)
                    .with_max_y(body.bottom() - XS);
                let mut pages = ui.new_child(pane("settings_body", content));
                pages.set_clip_rect(content);
                if !self.navigation.settings_query.trim().is_empty() {
                    self.settings_results(&mut pages, action);
                    return;
                }
                let margin = ((content.width() - STREAM) / 2.).max(LG).round() as i8;
                egui::ScrollArea::vertical()
                    .id_salt(("settings_scroll", self.settings_page as u8))
                    .auto_shrink([false, false])
                    .show(&mut pages, |ui| {
                        egui::Frame::new()
                            .inner_margin(Margin::symmetric(margin, XL as i8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if !self.error_banner.is_empty() {
                                    self.render_error_banner(ui);
                                }
                                match self.settings_page {
                                    SettingsPage::Appearance => self.appearance_section(ui, ctx),
                                    SettingsPage::General => self.general_settings(ui),
                                    SettingsPage::QuickAccess => self.quick_access(ui, ctx),
                                    SettingsPage::Shortcuts => self.keyboard_shortcuts(ui),
                                    SettingsPage::Layout => self.layout_settings(ui, ctx),
                                    SettingsPage::Accessibility => {
                                        self.render_accessibility_hub(ui, ctx)
                                    }
                                    SettingsPage::About => self.about_settings(ui, ctx),
                                }
                            });
                    });
            });
        if self.tab == NavTab::Settings
            && self.navigation.finder.is_none()
            && (close || modal.should_close())
        {
            self.close_settings(ctx);
        }
    }

    fn settings_categories(&mut self, ui: &mut egui::Ui) -> Option<egui::Key> {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        let query = &mut self.navigation.settings_query;
        let search_id = ui.make_persistent_id("search_settings");
        let focused = ctx.memory(|m| m.has_focus(search_id));
        let wants_input = ctx.wants_keyboard_input();
        let can_search = self.navigation.finder.is_none()
            && ctx.memory(|m| {
                m.top_modal_layer()
                    .is_none_or(|l| l.id == navigation::settings_id())
            })
            && !egui::Popup::is_any_open(&ctx);
        if can_search
            && ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)
                    || (!wants_input && i.consume_key(egui::Modifiers::NONE, egui::Key::Slash))
            })
        {
            ctx.input_mut(|i| {
                i.events
                    .retain(|e| !matches!(e, egui::Event::Text(t) if t == "/"))
            });
            ctx.memory_mut(|m| m.request_focus(search_id));
        }
        if can_search
            && !query.is_empty()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            query.clear();
            ctx.memory_mut(|m| m.request_focus(search_id));
        }
        let action = if can_search && focused && !query.trim().is_empty() {
            ctx.input_mut(|i| {
                [egui::Key::ArrowUp, egui::Key::ArrowDown, egui::Key::Enter]
                    .into_iter()
                    .find(|k| i.consume_key(egui::Modifiers::NONE, *k))
            })
        } else {
            None
        };
        let mut edit_rect = egui::Rect::NOTHING;
        let mut clear = false;
        let field = egui::Frame::new()
            .fill(p.surface_container_high)
            .corner_radius(R_CHIP)
            .stroke(Stroke::new(
                1_f32,
                if focused || high_contrast_enabled() {
                    p.primary
                } else {
                    CLEAR
                },
            ))
            .inner_margin(Margin::symmetric(SM as i8, XS as i8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = XS;
                    ui.set_width(ui.available_width());
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(18.), egui::Sense::hover());
                    paint_icon(ui.painter(), r, IconKind::Search, p.on_surface_variant);
                    let edit = ui.add(
                        egui::TextEdit::singleline(query)
                            .id(search_id)
                            .frame(false)
                            .char_limit(64)
                            .font(Type::BodyMd.font())
                            .hint_text(if ui.available_width() < 156. * text_scale_factor() {
                                "Search"
                            } else {
                                "Search settings"
                            })
                            .desired_width((ui.available_width() - SECTION - XS).max(64.)),
                    );
                    edit_rect = edit.rect;
                    if edit.changed() {
                        self.navigation.settings_selection = 0;
                        search::reset(&ctx);
                    }
                    if query.is_empty() {
                        let (r, _) =
                            ui.allocate_exact_size(Vec2::splat(SECTION), egui::Sense::hover());
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            "/",
                            Type::MonoSm.font(),
                            p.on_surface_variant,
                        );
                    } else if components::icon_button(
                        ui,
                        &p,
                        IconKind::Close,
                        false,
                        "Clear search",
                    )
                    .clicked()
                    {
                        clear = true;
                        query.clear();
                        edit.request_focus();
                    }
                });
            });
        if can_search
            && !clear
            && ctx.input(|i| {
                i.pointer.primary_clicked()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| field.response.rect.contains(p) && !edit_rect.contains(p))
            })
        {
            ctx.memory_mut(|m| m.request_focus(search_id));
        }
        let mut group = "";
        let mut select = None;
        egui::ScrollArea::vertical()
            .id_salt("settings_sections")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                for page in SettingsPage::ALL {
                    if group != page.group() {
                        group = page.group();
                        ui.add_space(SM);
                        ui.label(
                            RichText::new(group)
                                .role(Type::LabelMd)
                                .color(p.on_surface_variant),
                        );
                        ui.add_space(XS);
                    }
                    let selected = self.settings_page == page && query.trim().is_empty();
                    let height = if self.accessibility.spacious_controls {
                        42.
                    } else {
                        34.
                    };
                    let (r, resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), height),
                        egui::Sense::click(),
                    );
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            selected,
                            page.title(),
                        )
                    });
                    let hover = transition(
                        ui.ctx(),
                        ui.id().with(page as u8),
                        resp.hovered() || selected,
                    );
                    let fill = p
                        .surface_container_low
                        .lerp_to_gamma(p.surface_container_high, hover);
                    ui.painter().rect(
                        r,
                        R_CHIP,
                        fill,
                        if resp.has_focus() {
                            Stroke::new(FOCUS, p.primary)
                        } else {
                            Stroke::NONE
                        },
                        egui::StrokeKind::Inside,
                    );
                    let color = if selected {
                        p.on_surface
                    } else {
                        p.on_surface_variant
                    };
                    paint_icon(
                        ui.painter(),
                        egui::Rect::from_center_size(
                            r.left_center() + egui::vec2(18., 0.),
                            Vec2::splat(18.),
                        ),
                        page.icon(),
                        if selected { p.primary } else { color },
                    );
                    ui.painter().text(
                        r.left_center() + egui::vec2(34., 0.),
                        egui::Align2::LEFT_CENTER,
                        page.title(),
                        if selected {
                            Type::TitleSm.font()
                        } else {
                            Type::LabelLg.font()
                        },
                        color,
                    );
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        select = Some(page);
                    }
                }
            });
        if let Some(page) = select {
            self.settings_page = page;
            search::reset(&ctx);
            query.clear();
            ctx.request_repaint();
        }
        action
    }

    fn settings_results(&mut self, ui: &mut egui::Ui, action: Option<egui::Key>) {
        let p = self.palette;
        let hits = search::results(&self.navigation.settings_query);
        let mut selected = self
            .navigation
            .settings_selection
            .min(hits.len().saturating_sub(1));
        if hits.is_empty() {
            ui.add_space(48.);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("No matching settings").role(Type::TitleMd));
                ui.label(
                    RichText::new("Try “mini”, “clipboard” or “theme”.")
                        .role(Type::BodyMd)
                        .color(p.on_surface_variant),
                );
                if components::secondary_button(ui, &p, "Clear search").clicked() {
                    self.navigation.settings_query.clear();
                }
            });
            return;
        }
        if action == Some(egui::Key::ArrowUp) {
            selected = (selected + hits.len() - 1) % hits.len();
        }
        if action == Some(egui::Key::ArrowDown) {
            selected = (selected + 1) % hits.len();
        }
        self.navigation.settings_selection = selected;
        let mut open = (action == Some(egui::Key::Enter)).then_some(hits[selected]);
        egui::ScrollArea::vertical()
            .id_salt("setting_results")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::new().inner_margin(LG as i8).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = XS;
                    for (i, hit) in hits.iter().enumerate() {
                        let height = (55. * text_scale_factor()).max(52.);
                        let (rect, resp) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), height),
                            egui::Sense::click(),
                        );
                        resp.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::SelectableLabel,
                                true,
                                i == selected,
                                hit.title,
                            )
                        });
                        let painter = ui.painter();
                        let fill = if i == selected {
                            p.surface_container_high
                        } else if resp.hovered() {
                            p.surface_container
                        } else {
                            p.surface
                        };
                        painter.rect_filled(rect, R_CHIP, fill);
                        if resp.has_focus() || (i == selected && high_contrast_enabled()) {
                            painter.rect_stroke(
                                rect,
                                R_CHIP,
                                Stroke::new(FOCUS, p.primary),
                                egui::StrokeKind::Inside,
                            );
                        }
                        paint_icon(
                            painter,
                            egui::Rect::from_center_size(
                                rect.left_center() + egui::vec2(24., 0.),
                                Vec2::splat(20.),
                            ),
                            hit.page.icon(),
                            p.primary,
                        );
                        let x = rect.left() + 48.;
                        let clip = painter.with_clip_rect(
                            ui.clip_rect()
                                .intersect(rect.with_max_x(rect.right() - 32.)),
                        );
                        for (text, dy, role, fg) in [
                            (hit.title, -0.17, Type::TitleSm, p.on_surface),
                            (
                                if hit.category {
                                    hit.page.group()
                                } else {
                                    hit.page.title()
                                },
                                0.20,
                                Type::BodySm,
                                p.on_surface_variant,
                            ),
                        ] {
                            clip.text(
                                egui::pos2(x, rect.center().y + height * dy),
                                egui::Align2::LEFT_CENTER,
                                text,
                                role.font(),
                                fg,
                            );
                        }
                        paint_icon(
                            painter,
                            egui::Rect::from_center_size(
                                rect.right_center() - egui::vec2(20., 0.),
                                Vec2::splat(16.),
                            ),
                            IconKind::ChevronRight,
                            p.on_surface_variant,
                        );
                        if i == selected
                            && (action.is_some()
                                || (selected == 0
                                    && ui.input(|i| {
                                        i.events.iter().any(|e| {
                                            matches!(
                                                e,
                                                egui::Event::Text(_) | egui::Event::Paste(_)
                                            )
                                        })
                                    })))
                        {
                            resp.scroll_to_me(None);
                        }
                        if resp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            open = Some(*hit);
                        }
                    }
                });
            });
        if let Some(hit) = open {
            self.open_setting(ui.ctx(), hit);
        }
    }

    fn layout_settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let before = self.accessibility.clone();
        ui.label(RichText::new("Window").role(Type::TitleMd));
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.center_search,
                "Center search bar",
                Some("Place search in the middle of the title bar."),
            );
            setting_divider(ui);
            let mut collapsed = self.sidebar_collapsed;
            if components::toggle_switch(
                ui,
                &p,
                &mut collapsed,
                "Collapse sidebar",
                Some("Show just the icons. Narrow windows do this automatically."),
            ) {
                self.toggle_sidebar();
            }
            setting_divider(ui);
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.tint_background,
                "Tint background",
                Some("Blend ambient colors across the window backdrop."),
            );
            setting_divider(ui);
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.animated_backgrounds,
                "Animated backdrop",
                Some("Slowly drift the ambient wash when the active style supports it."),
            );
            setting_divider(ui);
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.glass_effects,
                "Frosted glass surfaces",
                Some("Use translucent glass tinting on the sidebar, cards, menus, and bottom bar."),
            );
        });
        ui.add_space(LG);
        ui.label(RichText::new("Motion").role(Type::TitleMd));
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.reduce_motion,
                "Reduce motion",
                Some("Skip fades, slides and smooth scrolling."),
            );
            setting_divider(ui);
            ui.add_enabled_ui(!self.accessibility.reduce_motion, |ui| {
                components::toggle_switch(
                    ui,
                    &p,
                    &mut self.accessibility.smooth_scrolling,
                    "Smooth scrolling",
                    Some("Ease mouse wheel scrolling and jumps between items."),
                );
            });
        });
        ui.add_space(LG);
        ui.label(RichText::new("Mini window").role(Type::TitleMd));
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.pin_mini,
                "Keep mini window on top",
                Some("Ctrl+M opens the mini window at the bottom right of this screen."),
            );
            setting_divider(ui);
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.mini_pill,
                "Shrink to a pill",
                Some("Move the pointer away to shrink the window. Hover to show controls."),
            );
            setting_divider(ui);
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.mini_swipe,
                "Swipe to a corner",
                Some("Swipe with two fingers over the mini window. Ctrl+arrow keys also move it."),
            );
            setting_divider(ui);
            components::toggle_switch(
                ui,
                &p,
                &mut self.accessibility.mini_pill_snap,
                "Snap pill to edges",
                Some("Gently magnetize a dragged pill to the nearest corner or edge center."),
            );
        });
        if before != self.accessibility {
            self.apply_accessibility(ctx);
        }
    }

    fn general_settings(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        self.render_localsend_settings_cards(ui, &ctx);
        ui.label(RichText::new("Window").role(Type::TitleMd));
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let row = ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 178.).max(120.));
                    ui.label(RichText::new("Open on").role(Type::TitleSm));
                    ui.label(
                        RichText::new("Choose the first page you see at launch.")
                            .role(Type::BodySm)
                            .color(p.on_surface_variant),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("launch_page")
                        .width(160.)
                        .selected_text(self.start_page.label())
                        .show_ui(ui, |ui| {
                            for tab in [
                                NavTab::Workspace,
                                NavTab::Files,
                                NavTab::Devices,
                                NavTab::Settings,
                            ] {
                                if ui
                                    .selectable_label(self.start_page == tab, tab.label())
                                    .clicked()
                                {
                                    self.save_start_page(tab);
                                }
                            }
                        });
                });
            });
            search::mark(ui, "Open on", &row.response);
            setting_divider(ui);
            if components::toggle_switch(
                ui,
                &p,
                &mut self.start_with_windows,
                "Start with Windows",
                Some("Open MeldHop when you sign in."),
            ) && let Err(e) = crate::system::set_startup_enabled(self.start_with_windows)
            {
                self.start_with_windows = crate::system::is_startup_enabled();
                self.error_banner = e.to_string();
            }
            setting_divider(ui);
            if components::toggle_switch(
                ui,
                &p,
                &mut self.minimize_to_tray,
                "Close to tray",
                Some("Keeps transfers and folder sync ready in the background."),
            ) {
                let _ = storage::set_setting(
                    &self.db,
                    "minimize_to_tray",
                    if self.minimize_to_tray {
                        "true"
                    } else {
                        "false"
                    },
                );
            }
        });

        ui.add_space(MD);

        ui.label(RichText::new("Clipboard").role(Type::TitleMd));
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let target = self.peer_label().to_owned();
            if components::toggle_switch(
                ui,
                &p,
                &mut self.shared_clipboard,
                "Sync clipboard text and images",
                Some(&format!(
                    "Applies to {target}. Off by default. MeldHop skips detected sensitive text."
                )),
            ) {
                let _ = storage::set_setting(
                    &self.db,
                    "shared_clipboard",
                    if self.shared_clipboard {
                        "true"
                    } else {
                        "false"
                    },
                );
                if self.shared_clipboard {
                    self.last_clipboard_seen = arboard::Clipboard::new()
                        .ok()
                        .and_then(|mut c| c.get_text().ok());
                    self.last_clipboard_image_hash = Self::current_clipboard_image_hash();
                }
            }
        });

        ui.add_space(MD);

        let heading = ui.label(RichText::new("Storage & workspace").role(Type::TitleMd));
        search::mark(ui, "Storage & workspace", &heading);
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let exe_portable = crate::updater::is_portable_install();
            ui.label(
                RichText::new(format!(
                    "Data mode: {}",
                    if exe_portable {
                        "Portable (./data beside executable)"
                    } else {
                        "Installed (%LOCALAPPDATA%\\MeldHop)"
                    }
                ))
                .role(Type::BodySm)
                .color(p.on_surface),
            );
            ui.label(
                RichText::new(format!("Active profile folder: {}", self.root.display()))
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
            );
        });

        ui.add_space(MD);
    }

    fn about_settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        // In-app updates (manual opt-in only)
        let updates = components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            self.updates_section(ui, ctx);
        });
        search::mark(ui, "Updates", &updates.response);

        ui.add_space(MD);

        // About & Future transports
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (mr, _) =
                    ui.allocate_exact_size(egui::vec2(SECTION, SECTION), egui::Sense::hover());
                theme::paint_brand_mark(ui.painter(), mr);
                ui.add_space(SM);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(format!("MeldHop v{}", env!("CARGO_PKG_VERSION")))
                            .role(Type::TitleMd)
                            .color(p.on_surface),
                    );
                    ui.label(
                        RichText::new(
                            "Your devices. One workspace. Private offline-first QUIC + mTLS 1.3.",
                        )
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                    );
                });
            });
            ui.add_space(MD);
            let licenses = ui.collapsing("Font licenses", |ui| {
                for notice in [
                    include_str!("../../../../assets/fonts/geist-OFL.txt"),
                    include_str!("../../../../assets/fonts/space-grotesk-OFL.txt"),
                    include_str!("../../../../assets/fonts/space-mono-OFL.txt"),
                ] {
                    ui.label(RichText::new(notice).role(Type::BodySm));
                }
            });
            search::mark(ui, "Font licenses", &licenses.header_response);
            let connections = ui.label(
                RichText::new("Planned connections")
                    .role(Type::LabelMd)
                    .color(p.on_surface),
            );
            search::mark(ui, "Planned connections", &connections);
            for desc in meldhop_transfer::transports::registered_future_transports() {
                ui.label(
                    RichText::new(format!("• {} — {}", desc.name, desc.note))
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
            }
        });
    }
}

fn setting_divider(ui: &mut egui::Ui) {
    let (line, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), SM), egui::Sense::hover());
    let color = ui.visuals().text_color().gamma_multiply(0.12);
    ui.painter()
        .hline(line.x_range(), line.center().y, Stroke::new(1_f32, color));
}

fn visual_style_preview(
    ui: &mut egui::Ui,
    p: &Palette,
    accent: Accent,
    style: VisualStyle,
    selected: bool,
) -> egui::Response {
    use egui::{Rect, pos2, vec2};
    let preview_palette = accent.palette(p.is_dark);
    let look = style.look();
    let width = ui.available_width();
    let height = (width * 0.54).clamp(96., 148.);
    let (tile, response) = ui.allocate_exact_size(vec2(width, height + 40.), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, style.name())
    });
    let hover = transition(
        ui.ctx(),
        response.id.with("style_preview"),
        response.hovered(),
    );
    let rect = tile
        .with_max_y(tile.top() + height)
        .translate(vec2(0., -2. * hover));
    let painter = ui.painter();
    visual::paint_backdrop(
        painter,
        rect,
        &preview_palette,
        &look,
        visual::BackdropState {
            time_secs: 0.4,
            animate: false,
        },
    );
    let point = |x, y| pos2(rect.left() + width * x, rect.top() + height * y);
    let panel = |x, y, w, h, r, c| {
        painter.rect_filled(
            Rect::from_min_size(point(x, y), vec2(w * width, h * height)),
            r,
            c,
        );
    };
    let r_card = (look.card_radius as f32 * 0.45).clamp(3., 9.) as u8;
    // Translucent glass sidebar strip.
    panel(
        0.04,
        0.08,
        0.22,
        0.84,
        r_card,
        visual::frosted_fill(
            preview_palette.surface_container_lowest,
            look.sidebar_alpha(p.is_dark),
            p.is_dark,
        ),
    );
    panel(
        0.075,
        0.20,
        0.15,
        0.09,
        3,
        preview_palette.primary_container,
    );
    for y in [0.36, 0.47, 0.58] {
        panel(
            0.085,
            y,
            0.12,
            0.032,
            2,
            preview_palette.on_surface_variant.gamma_multiply(0.5),
        );
    }
    // Floating content cards.
    let card_fill = visual::frosted_fill(
        preview_palette.surface_container_low,
        look.card_alpha(p.is_dark),
        p.is_dark,
    );
    panel(0.32, 0.14, 0.36, 0.22, r_card, card_fill);
    panel(
        0.52,
        0.41,
        0.40,
        0.18,
        r_card,
        preview_palette.primary_container,
    );
    // Floating rounded bottom bar pill.
    panel(
        0.32,
        0.72,
        0.60,
        0.16,
        r_card.max(5),
        visual::frosted_fill(
            preview_palette.surface_container,
            look.bar_alpha(p.is_dark),
            p.is_dark,
        ),
    );
    painter.circle_filled(
        point(0.86, 0.80),
        height * 0.045,
        preview_palette.primary_container,
    );
    visual::paint_specular_border(
        painter,
        rect,
        look.card_radius as f32 * 0.8,
        p,
        look.border_alpha * 1.4,
    );

    if selected || response.has_focus() || hover > 0. || high_contrast_enabled() {
        let color = if response.has_focus() {
            p.on_surface
        } else if selected {
            preview_palette.primary
        } else {
            p.outline
        };
        painter.rect_stroke(
            rect.expand(3.),
            R_CARD + 2,
            Stroke::new(
                if selected || response.has_focus() {
                    2_f32
                } else {
                    1_f32
                },
                color,
            ),
            egui::StrokeKind::Outside,
        );
    }
    let text_area = ui.painter().with_clip_rect(tile);
    text_area.text(
        pos2(tile.left(), tile.bottom() - 28.),
        egui::Align2::LEFT_CENTER,
        style.name(),
        Type::TitleSm.font(),
        p.on_surface,
    );
    text_area.text(
        pos2(tile.left(), tile.bottom() - 10.),
        egui::Align2::LEFT_CENTER,
        style.blurb(),
        Type::BodySm.font(),
        p.on_surface_variant,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(style.blurb())
}

fn theme_preview(
    ui: &mut egui::Ui,
    p: &Palette,
    accent: Accent,
    name: &str,
    selected: bool,
) -> egui::Response {
    use egui::{Rect, pos2, vec2};
    let preview = accent.palette(p.is_dark);
    let width = ui.available_width();
    let height = (width * 0.51).clamp(94., 146.);
    let (tile, response) = ui.allocate_exact_size(vec2(width, height + 32.), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, name)
    });
    let hover = transition(ui.ctx(), response.id.with("preview"), response.hovered());
    let rect = tile
        .with_max_y(tile.top() + height)
        .translate(vec2(0., -2. * hover));
    let painter = ui.painter();
    let seed = preview.primary_container;
    let shade = |weight| preview.surface.lerp_to_gamma(seed, weight);
    painter.rect_filled(rect, R_CARD, shade(if p.is_dark { 0.34 } else { 0.23 }));
    let point = |x, y| pos2(rect.left() + width * x, rect.top() + height * y);
    let panel = |x, y, w, h, r, c| {
        painter.rect_filled(
            Rect::from_min_size(point(x, y), vec2(w * width, h * height)),
            r,
            c,
        );
    };
    // Miniature of the actual window, including its rail, conversation, and composer.
    panel(0.08, 0.12, 0.84, 0.79, 6, shade(0.43));
    panel(0.08, 0.10, 0.84, 0.79, 6, preview.surface);
    panel(0.08, 0.10, 0.20, 0.79, 6, preview.surface_container_lowest);
    panel(0.11, 0.19, 0.105, 0.038, 2, preview.on_surface);
    panel(0.105, 0.30, 0.15, 0.091, 3, seed);
    for y in [0.45, 0.54, 0.63] {
        panel(0.12, y, 0.10, 0.026, 2, preview.outline.gamma_multiply(0.7));
    }
    panel(0.34, 0.18, 0.34, 0.065, 5, preview.surface_container_high);
    panel(0.34, 0.33, 0.29, 0.15, 5, preview.surface_container_high);
    panel(0.37, 0.394, 0.18, 0.022, 2, preview.on_surface_variant);
    panel(0.51, 0.52, 0.35, 0.15, 5, seed);
    panel(0.55, 0.584, 0.24, 0.022, 2, preview.on_primary_container);
    panel(0.34, 0.735, 0.52, 0.09, 6, preview.surface_container_high);
    painter.circle_filled(point(0.83, 0.78), height * 0.035, seed);
    if selected || response.has_focus() || hover > 0. || high_contrast_enabled() {
        let color = if response.has_focus() {
            p.on_surface
        } else if selected {
            preview.primary
        } else {
            p.outline
        };
        painter.rect_stroke(
            rect.expand(3.),
            R_CARD + 2,
            Stroke::new(
                if selected || response.has_focus() {
                    2.
                } else {
                    1_f32
                },
                color,
            ),
            egui::StrokeKind::Outside,
        );
    }
    if selected {
        let check = rect.right_top() + vec2(-LG, LG);
        painter.circle_filled(check, 12., seed);
        paint_icon(
            painter,
            Rect::from_center_size(check, Vec2::splat(18.)),
            IconKind::Check,
            preview.on_primary_container,
        );
    }
    let label = tile.left_bottom() + vec2(SM, -13.);
    painter.circle_filled(label, 5., seed);
    painter.text(
        label + vec2(MD, 0.),
        egui::Align2::LEFT_CENTER,
        name,
        Type::TitleSm.font(),
        p.on_surface,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
