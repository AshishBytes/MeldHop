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
            Some(
                "Manual GitHub Releases check. MeldHop never connects to the internet automatically.",
            ),
        );
        ui.add_space(SM);
        ui.label(
            RichText::new(format!(
                "Current version: v{}  ·  {}",
                env!("CARGO_PKG_VERSION"),
                if portable { "Portable" } else { "Installer" }
            ))
            .role(Type::BodySm)
            .color(p.on_surface_variant),
        );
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
        components::section_heading(ui, &p, "Appearance", None);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Mode").role(Type::LabelLg));
            for mode in [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark] {
                if components::filter_pill(ui, &p, self.appearance.mode == mode, mode.label())
                    .clicked()
                {
                    self.appearance.mode = mode;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Accent").role(Type::LabelLg));
            for (accent, name) in PRESETS {
                let selected = accent == self.appearance.accent;
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::splat(SECTION), egui::Sense::click());
                let swatch = accent.palette(false);
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, name)
                });
                ui.painter().circle_filled(
                    rect.center(),
                    if response.hovered() { LG } else { MD },
                    swatch.primary_container,
                );
                if selected {
                    paint_icon(
                        ui.painter(),
                        rect.shrink(XS),
                        IconKind::Check,
                        swatch.on_primary_container,
                    );
                }
                if response.has_focus() {
                    ui.painter()
                        .circle_stroke(rect.center(), LG, Stroke::new(FOCUS, p.primary));
                }
                if response
                    .on_hover_text(name)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.appearance.accent = accent;
                    self.show_custom = false;
                    self.theme_error.clear();
                }
            }
            let custom = matches!(self.appearance.accent, Accent::Custom(_));
            if components::filter_pill(ui, &p, custom || self.show_custom, "Custom").clicked() {
                self.show_custom = !self.show_custom;
                self.theme_error.clear();
                if let Accent::Custom(value) = self.appearance.accent {
                    self.custom_hex = format!("#{value:06X}");
                }
            }
            let name = match self.appearance.accent {
                Accent::Custom(v) => format!("#{v:06X}"),
                preset => format!("{preset:?}"),
            };
            ui.label(
                RichText::new(name)
                    .role(Type::LabelMd)
                    .color(p.on_surface_variant),
            );
        });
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
        let visible = ctx.animate_bool_with_time_and_easing(
            ui.id().with("saved_themes"),
            self.show_themes,
            if self.show_themes { ENTER } else { EXIT },
            egui::emath::easing::quadratic_out,
        );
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
                    self.show_custom = false;
                }
                for (i, t) in before.saved.iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        if components::filter_pill(
                            ui,
                            &p,
                            t.mode == self.appearance.mode && t.accent == self.appearance.accent,
                            &t.name,
                        )
                        .clicked()
                        {
                            self.appearance.mode = t.mode;
                            self.appearance.accent = t.accent;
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
    }

    pub(super) fn render_settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;

        components::stream(ui, |ui| {
            egui::Frame::new()
            .fill(p.surface)
            .inner_margin(Margin::same(XL as i8))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("settings_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Settings").role(Type::HeadlineLg));
                        components::surface_card(&p).show(ui,|ui|{
                            ui.set_width(ui.available_width());
                            self.appearance_section(ui,ctx);
                        });
                        ui.add_space(SM);
                        // Windows Startup & System Tray
                        components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            components::section_heading(
                                ui,
                                &p,
                                "Windows integration",
                                Some("Background listener, system tray, and sign-in startup behavior."),
                            );
                            ui.add_space(MD);
                            if components::toggle_switch(
                                ui,
                                &p,
                                &mut self.start_with_windows,
                                "Start MeldHop when signing in to Windows",
                                None,
                            ) && let Err(e) =
                                crate::system::set_startup_enabled(self.start_with_windows)
                            {
                                self.start_with_windows = crate::system::is_startup_enabled();
                                self.error_banner = e.to_string();
                            }
                            ui.add_space(SM);
                            if components::toggle_switch(
                                ui,
                                &p,
                                &mut self.minimize_to_tray,
                                "Minimize to system tray when closing window",
                                Some("Keeps transfers and folder sync ready in the background."),
                            ) {
                                let _ = storage::set_setting(
                                    &self.db,
                                    "minimize_to_tray",
                                    if self.minimize_to_tray { "true" } else { "false" },
                                );
                            }
                        });

                        ui.add_space(MD);

                        // Clipboard preferences
                        components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            components::section_heading(
                                ui,
                                &p,
                                "Clipboard",
                                Some("Automatic sharing is off by default; OTPs and sensitive tokens are always excluded."),
                            );
                            ui.add_space(MD);
                            if components::toggle_switch(
                                ui,
                                &p,
                                &mut self.shared_clipboard,
                                "Automatically sync non-sensitive clipboard text & images",
                                None,
                            ) {
                                let _ = storage::set_setting(
                                    &self.db,
                                    "shared_clipboard",
                                    if self.shared_clipboard { "true" } else { "false" },
                                );
                                if self.shared_clipboard {
                                    self.last_clipboard_seen = arboard::Clipboard::new()
                                        .ok()
                                        .and_then(|mut c| c.get_text().ok());
                                    self.last_clipboard_image_hash =
                                        Self::current_clipboard_image_hash();
                                }
                            }
                        });

                        ui.add_space(MD);

                        // Storage & Portable status
                        components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            components::section_heading(
                                ui,
                                &p,
                                "Storage & workspace",
                                None,
                            );
                            ui.add_space(SM);
                            let exe_portable = std::env::current_exe()
                                .ok()
                                .and_then(|e| e.parent().map(|dir| dir.join("portable.txt").is_file()))
                                .unwrap_or(false);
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

                        // In-app updates (manual opt-in only)
                        components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            self.updates_section(ui, ctx);
                        });

                        ui.add_space(MD);

                        // About & Future transports
                        components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (mr, _) = ui.allocate_exact_size(
                                    egui::vec2(SECTION, SECTION),
                                    egui::Sense::hover(),
                                );
                                theme::paint_brand_mark(ui.painter(), mr);
                                ui.add_space(SM);
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "MeldHop v{}",
                                            env!("CARGO_PKG_VERSION")
                                        ))
                                        .role(Type::TitleMd)
                                        .color(p.on_surface),
                                    );
                                    ui.label(
                                        RichText::new("Your devices. One workspace. Private offline-first QUIC + mTLS 1.3.")
                                            .role(Type::BodySm)
                                            .color(p.on_surface_variant),
                                    );
                                });
                            });
                            ui.add_space(MD);
                            ui.collapsing("Font licenses", |ui| {
                                for notice in [
                                    include_str!("../../../../assets/fonts/geist-OFL.txt"),
                                    include_str!("../../../../assets/fonts/space-grotesk-OFL.txt"),
                                    include_str!("../../../../assets/fonts/space-mono-OFL.txt"),
                                ] {
                                    ui.label(RichText::new(notice).role(Type::BodySm));
                                }
                            });
                            ui.label(
                                RichText::new("Planned connections")
                                    .role(Type::LabelMd)
                                    .color(p.on_surface),
                            );
                            for desc in meldhop_transfer::transports::registered_future_transports()
                            {
                                ui.label(
                                    RichText::new(format!("• {} — {}", desc.name, desc.note))
                                        .role(Type::BodySm)
                                        .color(p.on_surface_variant),
                                );
                            }
                        });
                    });
            });
        });
    }
}
