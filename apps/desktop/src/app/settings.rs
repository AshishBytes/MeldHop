use super::*;

impl MeldHopApp {
    pub(super) fn render_settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;

        components::header_bar_frame(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(34.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Settings")
                        .size(16.0)
                        .color(p.text_primary)
                        .family(semibold())
                        .strong(),
                );
            });
        });
        components::draw_bottom_border(ui, &p);

        egui::Frame::new()
            .fill(p.bg)
            .inner_margin(Margin::same(24))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("settings_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Appearance
                        components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            components::section_heading(
                                ui,
                                &p,
                                "Appearance",
                                Some("Choose Light, Dark, or Follow Windows system theme."),
                            );
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                for mode in [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark] {
                                    let active = self.theme_mode == mode;
                                    if components::filter_pill(ui, &p, active, mode.label()).clicked()
                                    {
                                        self.apply_theme(ctx, mode);
                                    }
                                }
                            });
                        });

                        ui.add_space(12.0);

                        // Windows Startup & System Tray
                        components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            components::section_heading(
                                ui,
                                &p,
                                "Windows integration",
                                Some("Background listener, system tray, and sign-in startup behavior."),
                            );
                            ui.add_space(10.0);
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
                            ui.add_space(6.0);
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

                        ui.add_space(12.0);

                        // Clipboard preferences
                        components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            components::section_heading(
                                ui,
                                &p,
                                "Clipboard",
                                Some("Automatic sharing is off by default; OTPs and sensitive tokens are always excluded."),
                            );
                            ui.add_space(10.0);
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

                        ui.add_space(12.0);

                        // Storage & Portable status
                        components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            components::section_heading(
                                ui,
                                &p,
                                "Storage & workspace",
                                None,
                            );
                            ui.add_space(8.0);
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
                                .size(12.5)
                                .color(p.text_primary),
                            );
                            ui.label(
                                RichText::new(format!("Active profile folder: {}", self.root.display()))
                                    .size(12.0)
                                    .color(p.text_secondary),
                            );
                        });

                        ui.add_space(12.0);

                        // About & Future transports
                        components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (mr, _) = ui.allocate_exact_size(
                                    egui::vec2(34.0, 34.0),
                                    egui::Sense::hover(),
                                );
                                theme::paint_brand_mark(ui.painter(), mr);
                                ui.add_space(6.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "MeldHop v{}",
                                            env!("CARGO_PKG_VERSION")
                                        ))
                                        .size(14.5)
                                        .color(p.text_primary)
                                        .family(semibold())
                                        .strong(),
                                    );
                                    ui.label(
                                        RichText::new("Your devices. One workspace. Private offline-first QUIC + mTLS 1.3.")
                                            .size(12.0)
                                            .color(p.text_secondary),
                                    );
                                });
                            });
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("Modular future transport extension points (not active):")
                                    .size(12.0)
                                    .color(p.text_primary)
                                    .family(semibold()),
                            );
                            for desc in meldhop_transfer::transports::registered_future_transports()
                            {
                                ui.label(
                                    RichText::new(format!("• {} — {}", desc.name, desc.note))
                                        .size(11.5)
                                        .color(p.text_secondary),
                                );
                            }
                        });
                    });
            });
    }
}
