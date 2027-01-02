use super::*;

impl MeldHopApp {
    pub(super) fn render_remote(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let online = self.is_peer_online();
        let peer_name = self.peer_label().to_string();

        components::header_bar_frame().show(ui, |ui| {
            ui.set_min_height(SECTION);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Remote")
                        .role(Type::HeadlineLg)
                        .color(p.on_surface),
                );
                let badge = self.status_badge();
                components::pill_badge(
                    ui,
                    &badge.text,
                    badge.bg,
                    badge.text_color,
                    Some(badge.dot),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(sid) = self.remote_client_session_id.clone() {
                        if components::danger_button(ui, &p, "Disconnect session").clicked()
                            && let Some(peer) = self.peer.clone()
                        {
                            self.device_response.clear();
                            self.remote_client_session_id = None;
                            self.remote_screen_tex = None;
                            crate::device::request_end_remote_session(
                                &self.runtime,
                                peer,
                                self.effective_hint_ip(),
                                sid,
                                self.events(ctx),
                            );
                        }
                    } else if let Some(peer) = self.peer.clone() {
                        let remote_ok = !self.requesting_control
                            && online
                            && self
                                .peer_features
                                .as_ref()
                                .is_some_and(|f| f.remote_control);
                        if components::primary_button(ui, &p, remote_ok, "Request phone session")
                            .clicked()
                        {
                            self.requesting_control = true;
                            self.control_request = self.control_request.wrapping_add(1);
                            self.device_response = "Waiting for phone approval…".into();
                            crate::device::request_start_remote_session(
                                self.control_request,
                                &self.runtime,
                                peer,
                                self.effective_hint_ip(),
                                self.events(ctx),
                            );
                        }
                    }
                });
            });
        });

        egui::Frame::new()
            .inner_margin(Margin::same(XL as i8))
            .show(ui, |ui| {
                if !self.error_banner.is_empty() {
                    self.render_error_banner(ui);
                    ui.add_space(MD);
                }

                egui::ScrollArea::vertical()
                    .id_salt("remote_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let Some(peer) = self.peer.clone() else {
                            components::surface_card(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                components::section_heading(
                                    ui,
                                    &p,
                                    "No device paired",
                                    Some("Pair your Android device under Devices to use Remote control, media controls, and screen preview."),
                                );
                                ui.add_space(MD);
                                if components::primary_button(ui, &p, true, "+ Add device").clicked() {
                                    self.tab = NavTab::Devices;
                                    self.adding_device = true;
                                    self.local_ifaces = net::local_interfaces();
                                }
                            });
                            return;
                        };

                        if !online {
                            egui::Frame::new()
                                .fill(p.on_warning)

                                .corner_radius(CornerRadius::same(R_CARD))
                                .inner_margin(Margin::symmetric(LG as i8, MD as i8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{peer_name} is offline. Remote controls require an active local connection."))
                                                .role(Type::BodySm)
                                                .color(p.warning),
                                        );
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if components::primary_button(ui, &p, true, "Reconnect").clicked() {
                                                self.error_banner.clear();
                                                if self.listener_worker.is_none() {
                                                    self.ensure_listener(ctx);
                                                } else {
                                                    self.trigger_probe(ctx);
                                                }
                                            }
                                        });
                                    });
                                });
                            ui.add_space(MD);
                        }

                        let caps = self.peer_features.as_ref();
                        let media_ok = online && caps.is_none_or(|f| f.media);
                        let status_ok = online && self.phone_access().phone_status;
                        let sid_opt = self.remote_client_session_id.clone();

                        // Two-column responsive layout
                        ui.columns(2, |cols| {
                            // Column 1: Interactive Phone Surface & Screen Preview
                            cols[0].vertical(|ui| {
                                components::surface_card(&p).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let head_w = (ui.available_width()
                                        - if sid_opt.is_some() { ROW * 2. + XS } else { 0.0 })
                                    .max(INPUT_MIN);
                                    ui.horizontal(|ui| {
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(head_w, 0.0),
                                            egui::Layout::top_down(egui::Align::LEFT),
                                            |ui| {
                                                ui.set_max_width(head_w);
                                                components::section_heading(
                                                    ui,
                                                    &p,
                                                    "Screen preview & trackpad",
                                                    Some("Authorized foreground preview & MeldHop navigation."),
                                                );
                                            },
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if let Some(sid) = sid_opt.as_deref()
                                                    && components::soft_button(ui, &p, true, "Refresh")
                                                        .clicked()
                                                {
                                                    crate::device::request_screen_preview(
                                                        &self.runtime,
                                                        peer.clone(),
                                                        self.effective_hint_ip(),
                                                        sid.to_string(),
                                                        self.events(ctx),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(MD);

                                    if let Some(tex) = &self.remote_screen_tex {
                                        let sized =
                                            egui::load::SizedTexture::new(tex.id(), tex.size_vec2());
                                        ui.centered_and_justified(|ui| {
                                            ui.add(
                                                egui::Image::new(sized)
                                                    .max_size(REMOTE_PREVIEW)
                                                    .maintain_aspect_ratio(true)
                                                    .corner_radius(CornerRadius::same(R_CARD)),
                                            );
                                        });
                                    } else {
                                        let (pad_rect, pad_resp) = ui.allocate_exact_size(
                                            egui::vec2(ui.available_width(), TOUCHPAD),
                                            egui::Sense::click_and_drag(),
                                        );
                                        pad_resp.widget_info(|| {
                                            egui::WidgetInfo::labeled(
                                                egui::WidgetType::Other,
                                                ui.is_enabled(),
                                                "Remote touchpad",
                                            )
                                        });
                                        ui.painter().rect(
                                            pad_rect,
                                            CornerRadius::same(R_CARD),
                                            p.surface_container_high,
                                            Stroke::NONE,
                                            egui::StrokeKind::Inside,
                                        );
                                        let pad_title = if sid_opt.is_some() {
                                            "Drag to scroll. Refresh to see the latest screen."
                                        } else {
                                            "Start a phone session to preview and scroll."
                                        };
                                        let hint = ui.painter().layout(pad_title.into(), Type::BodySm.font(),
                                            p.on_surface_variant, (pad_rect.width() - XL).max(0.));
                                        ui.painter().galley(pad_rect.center() - hint.size() * 0.5, hint, p.on_surface_variant);
                                        if let Some(sid) = sid_opt.as_deref()
                                            && pad_resp.drag_stopped()
                                        {
                                            let dy = pad_resp.drag_delta().y as i32 * 4;
                                            if dy != 0 {
                                                crate::device::request_control_command(
                                                    &self.runtime,
                                                    peer.clone(),
                                                    self.effective_hint_ip(),
                                                    sid.to_string(),
                                                    meldhop_protocol::ControlCommand::Scroll {
                                                        dx: 0,
                                                        dy: dy.clamp(-1000, 1000),
                                                    },
                                                    self.events(ctx),
                                                );
                                            }
                                        }
                                    }

                                    ui.add_space(MD);
                                    ui.horizontal_wrapped(|ui| {
                                        let sess_ok = sid_opt.is_some();
                                        for (lbl, cmd) in [
                                            ("Back", meldhop_protocol::ControlCommand::Gesture { name: "back".into() }),
                                            ("Home", meldhop_protocol::ControlCommand::Gesture { name: "home".into() }),
                                            ("Scroll ↑", meldhop_protocol::ControlCommand::Scroll { dx: 0, dy: -260 }),
                                            ("Scroll ↓", meldhop_protocol::ControlCommand::Scroll { dx: 0, dy: 260 }),
                                        ] {
                                            if components::secondary_button(ui, &p, lbl)
                                                .on_hover_text("Requires approved phone remote session")
                                                .clicked()
                                                && sess_ok
                                                && let Some(sid) = sid_opt.as_deref()
                                            {
                                                crate::device::request_control_command(
                                                    &self.runtime,
                                                    peer.clone(),
                                                    self.effective_hint_ip(),
                                                    sid.to_string(),
                                                    cmd,
                                                    self.events(ctx),
                                                );
                                            }
                                        }
                                    });
                                    ui.add_space(SM);
                                    ui.label(
                                        RichText::new("Platform scope: Android restricts background capture and cross-app touch without Accessibility/MediaProjection.")
                                            .role(Type::BodySm)
                                            .color(p.on_surface_variant),
                                    );
                                });
                            });

                            // Column 2: Media, Volume, Keyboard, Apps & Host Security
                            cols[1].vertical(|ui| {
                                // Media & Volume card
                                components::surface_card(&p).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    components::section_heading(
                                        ui,
                                        &p,
                                        "Media, volume & device",
                                        Some("Actions require phone confirmation unless authorized."),
                                    );
                                    ui.add_space(SM);
                                    let rows = [
                                        [
                                            ("Previous", meldhop_protocol::Action::Previous, media_ok),
                                            ("Play / Pause", meldhop_protocol::Action::PlayPause, media_ok),
                                            ("Next", meldhop_protocol::Action::Next, media_ok),
                                            ("Vol −", meldhop_protocol::Action::VolumeDown, media_ok),
                                        ],
                                        [
                                            ("Vol +", meldhop_protocol::Action::VolumeUp, media_ok),
                                            ("Mute", meldhop_protocol::Action::Mute, media_ok),
                                            ("Ring", meldhop_protocol::Action::Ring, online),
                                            ("Status", meldhop_protocol::Action::Status, status_ok),
                                        ],
                                    ];
                                    for (idx, row_actions) in rows.iter().enumerate() {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::splat(SM);
                                            for (name, action, allowed) in row_actions {
                                                if components::primary_button(ui, &p, *allowed, name)
                                                    .clicked()
                                                {
                                                    self.device_response =
                                                        "Waiting for phone…".into();
                                                    crate::device::request(
                                                        &self.runtime,
                                                        peer.clone(),
                                                        self.effective_hint_ip(),
                                                        *action,
                                                        self.events(ctx),
                                                    );
                                                }
                                            }
                                        });
                                        if idx == 0 {
                                            ui.add_space(SM);
                                        }
                                    }
                                    if !self.device_response.is_empty() {
                                        ui.add_space(SM);
                                        ui.label(
                                            RichText::new(&self.device_response)
                                                .role(Type::BodySm)
                                                .color(p.primary),
                                        );
                                    }
                                });

                                ui.add_space(MD);

                                // Remote Keyboard & App Launcher
                                components::surface_card(&p).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    components::section_heading(
                                        ui,
                                        &p,
                                        "Keyboard & app launcher",
                                        Some("Send text into active phone field or launch supported apps."),
                                    );
                                    ui.add_space(SM);
                                    let sess_active = sid_opt.is_some();
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.remote_text_input)
                                                .hint_text("Type text for phone…")
                                                .desired_width((ui.available_width() - (ROW * 2. + SECTION)).max(INPUT_MIN)),
                                        );
                                        if components::primary_button(
                                            ui,
                                            &p,
                                            sess_active && !self.remote_text_input.is_empty(),
                                            "Send text",
                                        )
                                        .clicked()
                                            && let Some(sid) = sid_opt.as_deref()
                                        {
                                            let text = std::mem::take(&mut self.remote_text_input);
                                            crate::device::request_control_command(
                                                &self.runtime,
                                                peer.clone(),
                                                self.effective_hint_ip(),
                                                sid.to_string(),
                                                meldhop_protocol::ControlCommand::TypeText { text },
                                                self.events(ctx),
                                            );
                                        }
                                    });
                                    ui.add_space(SM);
                                    ui.horizontal_wrapped(|ui| {
                                        for (label, app_id) in [
                                            ("Browser", "browser"),
                                            ("Files", "files"),
                                            ("Settings", "settings"),
                                            ("Camera", "camera"),
                                        ] {
                                            if components::soft_button(ui, &p, sess_active, label)
                                                .clicked()
                                                && let Some(sid) = sid_opt.as_deref()
                                            {
                                                crate::device::request_control_command(
                                                    &self.runtime,
                                                    peer.clone(),
                                                    self.effective_hint_ip(),
                                                    sid.to_string(),
                                                    meldhop_protocol::ControlCommand::LaunchApp {
                                                        app_id: app_id.into(),
                                                    },
                                                    self.events(ctx),
                                                );
                                            }
                                        }
                                    });
                                });

                                ui.add_space(MD);

                                // Incoming Windows Host Policy
                                components::surface_card(&p).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    components::section_heading(
                                        ui,
                                        &p,
                                        "Incoming PC control (Android -> Windows)",
                                        Some("Phone touchpad, keyboard, presentation, shortcuts, and confirmed Lock/Sleep/Restart."),
                                    );
                                    ui.add_space(SM);
                                    let mut allow = self.peer_permissions.allow_remote_control;
                                    if components::toggle_switch(
                                        ui,
                                        &p,
                                        &mut allow,
                                        "Allow this phone to control this PC",
                                        Some("Each session requires approval; power commands confirm separately."),
                                    ) {
                                        self.peer_permissions.allow_remote_control = allow;
                                        if !allow {
                                            crate::device::revoke_session();
                                        }
                                        if let Err(e) = storage::write_peer_permissions(
                                            &self.db,
                                            &self.peer_permissions,
                                        ) {
                                            self.error_banner = e.to_string();
                                        }
                                    }
                                });
                            });
                        });
                    });
            });
    }
}
