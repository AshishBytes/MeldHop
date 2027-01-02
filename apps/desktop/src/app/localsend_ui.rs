//! Desktop UI panels for LocalSend-compatible nearby discovery, 1:N sending,
//! receive controls (Quick Save, PIN, custom destination), network filters,
//! and troubleshooting logs.

use super::*;
use crate::localsend::LocalSendEvent;
use crate::localsend_prefs::{QuickSaveMode, SendMode};

impl MeldHopApp {
    pub(super) fn ensure_localsend(&mut self, ctx: &egui::Context) {
        // Wait for both sockets to be released without blocking the UI on a restart.
        if let Some(stop) = &self.stopping_localsend {
            if !stop.is_closed() {
                ctx.request_repaint_after(Duration::from_millis(20));
                return;
            }
            self.stopping_localsend = None;
        }
        if self.localsend_svc.is_none() && self.localsend_prefs.discovery_enabled {
            let svc = crate::localsend::LocalSendService::start(
                &self.runtime,
                self.localsend_prefs.clone(),
                self.root.clone(),
                self.localsend_tx.clone(),
                ctx.clone(),
            );
            self.localsend_http_ok = svc.http_listening;
            self.localsend_mcast_ok = svc.multicast_active;
            self.localsend_status_note = svc.status_note.clone();
            self.localsend_svc = Some(svc);
        }
    }

    pub(super) fn restart_localsend(&mut self, ctx: &egui::Context) {
        self.ls_outbound_pin = None;
        if let Some(svc) = self.localsend_svc.take() {
            self.stopping_localsend = Some(svc.stop());
            self.localsend_http_ok = false;
            self.localsend_mcast_ok = false;
        }
        self.nearby_devices.clear();
        self.selected_nearby_fps.clear();
        if self.localsend_prefs.discovery_enabled {
            self.ensure_localsend(ctx);
        } else {
            self.localsend_http_ok = false;
            self.localsend_mcast_ok = false;
            self.localsend_status_note = "LocalSend LAN discovery is paused.".into();
        }
    }

    pub(super) fn save_localsend_prefs(&mut self) {
        self.localsend_prefs.sanitize();
        let _ = self.localsend_prefs.save(&self.db);
        if let Some(svc) = &self.localsend_svc {
            svc.update_prefs(self.localsend_prefs.clone(), self.root.clone());
        }
    }

    pub(super) fn poll_localsend_events(&mut self, ctx: &egui::Context) {
        if self.stopping_localsend.is_some() {
            self.ensure_localsend(ctx);
        }
        let mut inbox_dirty = false;
        while let Ok(ev) = self.localsend_rx.try_recv() {
            match ev {
                LocalSendEvent::DeviceDiscovered(dev) => {
                    if let Some(existing) = self
                        .nearby_devices
                        .iter_mut()
                        .find(|d| d.fingerprint.eq_ignore_ascii_case(&dev.fingerprint))
                    {
                        *existing = dev;
                    } else {
                        self.nearby_devices.push(dev);
                    }
                }
                LocalSendEvent::ApprovalNeeded { offer, reply } => {
                    // Reject any superseded pending request gracefully.
                    if let Some((_, old_reply)) = self.localsend_pending_approval.take() {
                        let _ = old_reply.send(false);
                    }
                    self.localsend_pending_approval = Some((offer, reply));
                }
                LocalSendEvent::ReceivedItem {
                    sender,
                    title,
                    path,
                    size,
                } => {
                    if let Some(p) = path {
                        self.localsend_status_note =
                            format!("Received {title} from {sender} ({})", format_bytes(size));
                        if self.localsend_prefs.auto_finish {
                            self.localsend_pending_approval = None;
                        }
                        let _ = p;
                    } else {
                        self.localsend_status_note = format!("Message from {sender}: {title}");
                    }
                    inbox_dirty = true;
                }
                LocalSendEvent::SendResult {
                    target_alias,
                    message,
                    ok,
                } => {
                    let summary = format!("{target_alias}: {message}");
                    self.localsend_status_note = summary.clone();
                    if self.localsend_logs.len() >= 120 {
                        self.localsend_logs.pop_front();
                    }
                    self.localsend_logs.push_back(summary.clone());
                    if !ok {
                        self.error_banner = summary;
                    }
                }
                LocalSendEvent::Log(line) => {
                    if self.localsend_logs.len() >= 120 {
                        self.localsend_logs.pop_front();
                    }
                    self.localsend_logs.push_back(line);
                }
                LocalSendEvent::Status {
                    http_listening,
                    multicast_active,
                    bound_port,
                    note,
                } => {
                    self.localsend_http_ok = http_listening;
                    self.localsend_mcast_ok = multicast_active;
                    self.localsend_status_note = format!("[port {bound_port}] {note}");
                }
            }
        }
        // Drop stale devices not heard in 180 seconds unless favorited.
        self.nearby_devices.retain(|d| {
            self.localsend_prefs.is_favorite(&d.fingerprint)
                || d.last_seen
                    .is_none_or(|t| t.elapsed() < Duration::from_secs(180))
        });
        if inbox_dirty && let Ok(items) = storage::list_inbox(&self.db) {
            self.inbox_items = items;
            ctx.request_repaint();
        }
    }

    pub(super) fn render_localsend_approval_modal(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let Some((offer, reply)) = self.localsend_pending_approval.take() else {
            return;
        };
        let mut decision: Option<bool> = None;
        egui::Modal::new(egui::Id::new("localsend_incoming_modal")).show(ctx, |ui| {
            ui.heading("Incoming LAN transfer");
            ui.label(
                RichText::new(format!(
                    "{} ({}) wants to send {} item(s)",
                    offer.sender_alias, offer.sender_ip, offer.file_count
                ))
                .role(Type::BodyMd)
                .color(p.on_surface),
            );
            ui.label(
                RichText::new(format!(
                    "{} · {}",
                    offer.file_summary,
                    format_bytes(offer.total_bytes)
                ))
                .role(Type::BodySm)
                .color(p.on_surface_variant),
            );
            let dest = self.localsend_prefs.effective_receive_dir(&self.root);
            ui.label(
                RichText::new(format!("Save to: {}", dest.display()))
                    .role(Type::MonoSm)
                    .color(p.on_surface_variant),
            );
            ui.add_space(MD);
            ui.horizontal(|ui| {
                if components::primary_button(ui, &p, true, "Accept").clicked() {
                    decision = Some(true);
                }
                if components::danger_button(ui, &p, "Decline").clicked() {
                    decision = Some(false);
                }
            });
        });
        if let Some(allow) = decision {
            let _ = reply.send(allow);
        } else {
            self.localsend_pending_approval = Some((offer, reply));
        }
    }

    pub(super) fn render_nearby_devices_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Nearby LAN & LocalSend")
                            .role(Type::TitleMd)
                            .color(p.on_surface),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Alias: {} · Port {} · {}",
                            self.localsend_prefs.alias,
                            self.localsend_prefs.port,
                            if self.localsend_http_ok && self.localsend_mcast_ok {
                                if self.localsend_prefs.receive_https { "HTTPS + multicast ready" } else { "HTTP + multicast ready" }
                            } else if self.localsend_http_ok {
                                if self.localsend_prefs.receive_https { "HTTPS ready (multicast unavailable)" } else { "HTTP ready (multicast unavailable)" }
                            } else {
                                "Paused or port busy"
                            }
                        ))
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if components::secondary_button(ui, &p, "Web drop (no app)").clicked() {
                        self.open_web_drop_portal();
                    }
                    if components::soft_button(ui, &p, self.localsend_svc.is_some(), "Scan")
                        .clicked()
                        && let Some(svc) = &self.localsend_svc
                    {
                        svc.trigger_scan(&self.runtime);
                    }
                });
            });
            ui.add_space(SM);

            // Send mode selector (Single / Multiple 1:N / Via Link)
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Send mode:")
                        .role(Type::LabelMd)
                        .color(p.on_surface_variant),
                );
                for mode in SendMode::ALL {
                    if components::filter_pill(ui, &p, self.localsend_prefs.send_mode == mode, mode.label())
                        .clicked()
                    {
                        self.ls_outbound_pin = None;
                        self.localsend_prefs.send_mode = mode;
                        self.selected_nearby_fps.clear();
                        self.save_localsend_prefs();
                    }
                }
            });
            ui.add_space(SM);

            if !self.localsend_status_note.is_empty() {
                ui.label(
                    RichText::new(&self.localsend_status_note)
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
                ui.add_space(XS);
            }

            let via_link = self.localsend_prefs.send_mode == SendMode::ViaLink;
            if via_link {
                ui.label("Share files, a message or a link in a browser on the same Wi-Fi.");
                if components::secondary_button(ui, &p, "Choose files to share…").clicked()
                    && let Some(files) = rfd::FileDialog::new().pick_files()
                {
                    self.open_lan_share_files(files);
                    if let Some(draft) = &mut self.lan_share_draft {
                        draft.host_note.clone_from(&self.ls_text_draft);
                    }
                }
            } else if self.nearby_devices.is_empty() {
                ui.label(
                    RichText::new(
                        "No LocalSend devices found yet. Open LocalSend on another device on the same Wi-Fi and press Scan, or click Web drop (no app).",
                    )
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
                );
            } else {
                let devices = self.nearby_devices.clone();
                let multi = self.localsend_prefs.send_mode == SendMode::Multiple;
                for dev in devices {
                    let is_fav = self.localsend_prefs.is_favorite(&dev.fingerprint);
                    let is_sel = self.selected_nearby_fps.contains(&dev.fingerprint);
                    components::elevated_card(&p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            if !multi && ui.radio(is_sel, "Recipient").clicked() {
                                self.selected_nearby_fps.clear();
                                self.selected_nearby_fps.insert(dev.fingerprint.clone());
                            }
                            if multi {
                                let mut checked = is_sel;
                                if ui.checkbox(&mut checked, "").changed() {
                                    if checked {
                                        self.selected_nearby_fps.insert(dev.fingerprint.clone());
                                    } else {
                                        self.selected_nearby_fps.remove(&dev.fingerprint);
                                    }
                                }
                            }
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{}{}",
                                        dev.alias,
                                        if is_fav { "  ★" } else { "" }
                                    ))
                                    .role(Type::TitleSm)
                                    .color(p.on_surface),
                                );
                                let ip_txt = dev
                                    .ip
                                    .map(|i| format!("{i}:{}", dev.port))
                                    .unwrap_or_else(|| format!(":{}", dev.port));
                                let model = dev.device_model.as_deref().unwrap_or("LocalSend");
                                ui.label(
                                    RichText::new(format!("{model} · {ip_txt} · {}", dev.protocol.to_uppercase()))
                                        .role(Type::BodySm)
                                        .color(p.on_surface_variant),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if components::soft_button(ui, &p, true, "Send files…").clicked()
                                    && let Some(files) = rfd::FileDialog::new().pick_files()
                                    && let Some(svc) = &self.localsend_svc
                                {
                                    svc.send_files_to_targets(
                                        &self.runtime,
                                        vec![dev.clone()],
                                        files,
                                        None,
                                        self.ls_outbound_pin.take(),
                                    );
                                }
                                if components::secondary_button(
                                    ui,
                                    &p,
                                    if is_fav { "Unstar" } else { "Star" },
                                )
                                .clicked()
                                {
                                    self.localsend_prefs.toggle_favorite(&dev.fingerprint);
                                    self.save_localsend_prefs();
                                }
                            });
                        });
                        ui.horizontal_wrapped(|ui| {
                            if self.ls_outbound_pin.as_ref().is_some_and(|(fp,_)| fp == &dev.fingerprint) {
                                if let Some((_, pin)) = &mut self.ls_outbound_pin {
                                    ui.add(egui::TextEdit::singleline(pin).hint_text("Recipient PIN").password(true).char_limit(32).desired_width(140.));
                                }
                                if ui.button("Clear PIN").clicked() { self.ls_outbound_pin = None; }
                            } else if ui.link("Enter recipient PIN").clicked() {
                                self.ls_outbound_pin = Some((dev.fingerprint.clone(),String::new()));
                            }
                            if dev.protocol == "http" { ui.weak("Unencrypted · trusted Wi-Fi only"); }
                        });
                    });
                    ui.add_space(XS);
                }

                if multi && !self.selected_nearby_fps.is_empty() {
                    let targets: Vec<_> = self
                        .nearby_devices
                        .iter()
                        .filter(|d| self.selected_nearby_fps.contains(&d.fingerprint))
                        .cloned()
                        .collect();
                    ui.horizontal(|ui| {
                        if components::primary_button(
                            ui,
                            &p,
                            true,
                            &format!("Send files to {} selected…", targets.len()),
                        )
                        .clicked()
                            && let Some(files) = rfd::FileDialog::new().pick_files()
                            && let Some(svc) = &self.localsend_svc
                        {
                            svc.send_files_to_targets(&self.runtime, targets, files, None,self.ls_outbound_pin.take());
                        }
                    });
                }
            }

            // Never send a private draft to whichever device happened to answer first.
            if via_link || !self.nearby_devices.is_empty() {
                ui.add_space(SM);
                let targets: Vec<_> = self.nearby_devices.iter()
                    .filter(|dev| self.selected_nearby_fps.contains(&dev.fingerprint))
                    .cloned().collect();
                ui.add(egui::TextEdit::singleline(&mut self.ls_text_draft)
                    .hint_text("Message or link").char_limit(3000).desired_width(f32::INFINITY));
                let label = if via_link { "Create Wi-Fi link".to_owned() }
                    else if targets.is_empty() { "Choose a recipient above".to_owned() }
                    else if targets.len() == 1 { format!("Send to {}", targets[0].alias) }
                    else { format!("Send to {} devices", targets.len()) };
                let enabled = !self.ls_text_draft.trim().is_empty() && (via_link || !targets.is_empty());
                if components::soft_button(ui, &p, enabled, &label).clicked() {
                    if via_link {
                        self.open_web_drop_portal();
                        if let Some(draft) = &mut self.lan_share_draft {
                            draft.host_note.clone_from(&self.ls_text_draft);
                        }
                    } else if let Some(svc) = &self.localsend_svc {
                        svc.send_files_to_targets(&self.runtime, targets, Vec::new(), Some(self.ls_text_draft.clone()), self.ls_outbound_pin.take());
                    }
                }
            }

            // Collapsible Troubleshoot & Network Logs
            ui.add_space(SM);
            egui::CollapsingHeader::new(
                RichText::new("Troubleshoot & discovery log")
                    .role(Type::LabelMd)
                    .color(p.on_surface_variant),
            )
            .id_salt("localsend_troubleshoot")
            .show(ui, |ui| {
                let port_info = self
                    .localsend_svc
                    .as_ref()
                    .map(|s| {
                        let fp = s.fingerprint();
                        let short = &fp[..fp.len().min(8)];
                        format!(" · bound :{} · ID {short}", s.bound_port)
                    })
                    .unwrap_or_default();
                ui.label(
                    RichText::new(format!(
                        "Windows Firewall: allow inbound TCP/UDP {} on Private Wi-Fi. Disable router AP isolation if devices do not appear.{port_info}",
                        self.localsend_prefs.port
                    ))
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
                );
                ui.horizontal(|ui| {
                    if components::secondary_button(ui, &p, "Restart discovery").clicked() {
                        self.restart_localsend(ctx);
                    }
                    if components::secondary_button(ui, &p, "Copy log").clicked() {
                        let text = self.localsend_logs.iter().cloned().collect::<Vec<_>>().join("\n");
                        ctx.copy_text(text);
                    }
                });
                ui.add_space(XS);
                egui::ScrollArea::vertical()
                    .id_salt("ls_log_scroll")
                    .max_height(120.)
                    .show(ui, |ui| {
                        if self.localsend_logs.is_empty() {
                            ui.label(
                                RichText::new("No discovery events yet.")
                                    .role(Type::MonoSm)
                                    .color(p.on_surface_variant),
                            );
                        } else {
                            for line in self.localsend_logs.iter().rev().take(40) {
                                ui.label(
                                    RichText::new(line)
                                        .role(Type::MonoSm)
                                        .color(p.on_surface_variant),
                                );
                            }
                        }
                    });
            });
        });
    }

    pub(super) fn render_localsend_settings_cards(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
    ) {
        let p = self.palette;
        let row = ui.label(RichText::new("Receive & LocalSend").role(Type::TitleMd));
        search::mark(ui, "Receive & LocalSend", &row);
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Alias
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Device alias").role(Type::TitleSm));
                ui.add(
                    egui::TextEdit::singleline(&mut self.localsend_prefs.alias).desired_width(180.),
                );
                if components::secondary_button(ui, &p, "Random").clicked() {
                    self.localsend_prefs.alias = crate::localsend_prefs::random_alias();
                    self.save_localsend_prefs();
                }
                if components::secondary_button(ui, &p, "System name").clicked()
                    && let Some(sys) = crate::localsend_prefs::system_device_name()
                {
                    self.localsend_prefs.alias = sys;
                    self.save_localsend_prefs();
                }
                if components::soft_button(ui, &p, true, "Save").clicked() {
                    self.save_localsend_prefs();
                }
            });
            setting_divider(ui);

            // Quick Save modes
            let row = ui.label(RichText::new("Quick Save").role(Type::TitleSm));
            search::mark(ui, "Quick Save", &row);
            ui.horizontal_wrapped(|ui| {
                for mode in QuickSaveMode::ALL {
                    if components::filter_pill(
                        ui,
                        &p,
                        self.localsend_prefs.quick_save == mode,
                        mode.label(),
                    )
                    .clicked()
                    {
                        self.localsend_prefs.quick_save = mode;
                        self.save_localsend_prefs();
                    }
                }
            });
            ui.label(
                RichText::new(self.localsend_prefs.quick_save.description())
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
            );
            setting_divider(ui);

            // Receive PIN
            ui.horizontal_wrapped(|ui| {
                let row = ui.label(RichText::new("Receive PIN").role(Type::TitleSm));
                search::mark(ui, "Receive PIN", &row);
                ui.add(
                    egui::TextEdit::singleline(&mut self.ls_pin_draft)
                        .password(true)
                        .hint_text("Empty = no PIN")
                        .desired_width(140.),
                );
                if components::soft_button(ui, &p, true, "Apply PIN").clicked() {
                    let trimmed = self.ls_pin_draft.trim();
                    self.localsend_prefs.receive_pin =
                        (!trimmed.is_empty()).then(|| trimmed.to_string());
                    self.save_localsend_prefs();
                }
                if self.localsend_prefs.receive_pin.is_some()
                    && components::secondary_button(ui, &p, "Clear").clicked()
                {
                    self.ls_pin_draft.clear();
                    self.localsend_prefs.receive_pin = None;
                    self.save_localsend_prefs();
                }
            });
            setting_divider(ui);

            // Custom destination folder
            let dest = self.localsend_prefs.effective_receive_dir(&self.root);
            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    let row = ui.label(RichText::new("Save destination").role(Type::TitleSm));
                    search::mark(ui, "Save destination", &row);
                    ui.label(
                        RichText::new(dest.display().to_string())
                            .role(Type::MonoSm)
                            .color(p.on_surface_variant),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.localsend_prefs.save_destination.is_some()
                        && components::secondary_button(ui, &p, "Reset").clicked()
                    {
                        self.localsend_prefs.save_destination = None;
                        self.save_localsend_prefs();
                    }
                    if components::secondary_button(ui, &p, "Choose folder…").clicked()
                        && let Some(dir) = rfd::FileDialog::new().pick_folder()
                    {
                        self.localsend_prefs.save_destination =
                            Some(dir.to_string_lossy().into_owned());
                        self.save_localsend_prefs();
                    }
                });
            });
            setting_divider(ui);

            if components::toggle_switch(
                ui,
                &p,
                &mut self.localsend_prefs.auto_finish,
                "Auto-finish received transfers",
                Some("Dismiss incoming prompts automatically after completion."),
            ) {
                self.save_localsend_prefs();
            }
            setting_divider(ui);
            if components::toggle_switch(
                ui,
                &p,
                &mut self.localsend_prefs.save_to_history,
                "Save LAN & Web items to history",
                Some("Add received LocalSend files and Web drops to the Workspace timeline."),
            ) {
                self.save_localsend_prefs();
            }
            setting_divider(ui);
            if components::toggle_switch(
                ui,
                &p,
                &mut self.localsend_prefs.verify_checksums,
                "Verify SHA-256 checksums on receive",
                Some("Reject files whose checksum disagrees with the sender."),
            ) {
                self.save_localsend_prefs();
            }
            setting_divider(ui);
            if components::toggle_switch(
                ui,
                &p,
                &mut self.localsend_prefs.create_checksums,
                "Create SHA-256 checksums when sending",
                Some("Compute file digests before offering them over LocalSend."),
            ) {
                self.save_localsend_prefs();
            }
            setting_divider(ui);
            if components::toggle_switch(
                ui,
                &p,
                &mut self.localsend_prefs.web_allow_upload,
                "Allow browser uploads & messages",
                Some("Let phones without an APK send files and text through the Web portal."),
            ) {
                self.save_localsend_prefs();
            }
            setting_divider(ui);
            if components::toggle_switch(
                ui,
                &p,
                &mut self.localsend_prefs.web_auto_accept,
                "Web share auto-accept",
                Some("Default Web share links to Allow everyone instead of Ask me first."),
            ) {
                self.save_localsend_prefs();
            }
            setting_divider(ui);
            if components::toggle_switch(
                ui,
                &p,
                &mut self.localsend_prefs.always_on_top,
                "Always on top (main window)",
                Some("Keep MeldHop above other windows while transferring files."),
            ) {
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                    if self.localsend_prefs.always_on_top {
                        egui::WindowLevel::AlwaysOnTop
                    } else {
                        egui::WindowLevel::Normal
                    },
                ));
                self.save_localsend_prefs();
            }
            setting_divider(ui);
            if components::toggle_switch(
                ui,
                &p,
                &mut self.localsend_prefs.save_window_placement,
                "Remember main window placement",
                Some("Save window position and size across restarts."),
            ) {
                self.save_localsend_prefs();
            }
        });

        ui.add_space(MD);

        ui.label(RichText::new("Network & Discovery").role(Type::TitleMd));
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if components::toggle_switch(
                ui,
                &p,
                &mut self.localsend_prefs.discovery_enabled,
                "Enable LocalSend v2 discovery",
                Some("Listen on UDP/TCP port 53317 for nearby LocalSend devices."),
            ) {
                self.save_localsend_prefs();
                self.restart_localsend(ctx);
            }
            setting_divider(ui);
            if components::toggle_switch(
                ui,
                &p,
                &mut self.localsend_prefs.receive_https,
                "Encrypt incoming LocalSend transfers",
                Some("Use HTTPS. Turn off only for older HTTP devices on trusted Wi-Fi. Browser links use HTTP."),
            ) {
                self.save_localsend_prefs();
                self.restart_localsend(ctx);
            }
            setting_divider(ui);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Port").role(Type::TitleSm));
                ui.add(egui::TextEdit::singleline(&mut self.ls_port_draft).desired_width(80.));
                ui.label(RichText::new("Multicast group").role(Type::TitleSm));
                ui.add(egui::TextEdit::singleline(&mut self.ls_mcast_draft).desired_width(130.));
            });
            ui.add_space(XS);
            ui.label(
                RichText::new("Interface allow list (comma-separated, e.g. Wi-Fi, 192.168.1.*)")
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.ls_whitelist_draft)
                    .desired_width(ui.available_width()),
            );
            ui.add_space(XS);
            ui.label(
                RichText::new("Interface block list (comma-separated, e.g. VPN, 10.8.)")
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.ls_blacklist_draft)
                    .desired_width(ui.available_width()),
            );
            ui.add_space(SM);
            ui.horizontal(|ui| {
                if components::soft_button(ui, &p, true, "Apply & restart discovery").clicked() {
                    if let Ok(port) = self.ls_port_draft.trim().parse::<u16>() {
                        self.localsend_prefs.port = port;
                    }
                    self.localsend_prefs.multicast_group = self.ls_mcast_draft.trim().to_string();
                    self.localsend_prefs
                        .set_whitelist_csv(&self.ls_whitelist_draft);
                    self.localsend_prefs
                        .set_blacklist_csv(&self.ls_blacklist_draft);
                    self.save_localsend_prefs();
                    self.restart_localsend(ctx);
                }
            });
        });

        ui.add_space(MD);
    }
}

fn setting_divider(ui: &mut egui::Ui) {
    ui.add_space(XS);
    let p = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(
        r.x_range(),
        r.top(),
        Stroke::new(1.0_f32, p.gamma_multiply(0.35)),
    );
    ui.add_space(XS);
}
