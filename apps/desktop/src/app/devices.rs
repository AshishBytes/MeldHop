use super::*;

impl MeldHopApp {
    pub(super) fn render_devices(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let online = self.is_peer_online();

        components::header_bar_frame().show(ui, |ui| {
            ui.set_min_height(SECTION);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Devices")
                        .role(Type::HeadlineLg)
                        .color(p.on_surface),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if components::secondary_button(ui, &p, "Remote control").clicked() {
                        self.tab = NavTab::Remote;
                    }
                    if self.peer.is_none() {
                        return;
                    }
                    let label = if self.adding_device {
                        "Back to devices"
                    } else {
                        "Add device"
                    };
                    if components::primary_button(ui, &p, true, label).clicked() {
                        self.adding_device = !self.adding_device;
                        if !self.adding_device {
                            self.stop_pairing();
                        } else {
                            self.local_ifaces = net::local_interfaces();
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
                    .id_salt("devices_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let badge = self.status_badge();

                        if self.adding_device || self.peer.is_none() {
                            components::stream(ui, |ui| {
                                self.render_pairing_panel(ui, ctx);
                                ui.add_space(MD);
                                self.render_nearby_devices_card(ui, ctx);
                            });
                            return;
                        }

                        if let Some(peer) = self.peer.clone() {
                            // Device overview & connection management
                            components::surface_card(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&peer.name)
                                                    .role(Type::HeadlineMd)
                                                    .color(p.on_surface),
                                            );
                                            components::pill_badge(
                                                ui,
                                                &badge.text,
                                                badge.bg,
                                                badge.text_color,
                                                Some(badge.dot),
                                            );
                                        });
                                        ui.add_space(XS);
                                        let sub = if online {
                                            "Mutual TLS 1.3 · Auto-reconnects on local Wi-Fi or hotspot"
                                        } else {
                                            "Unreachable · Local chat history remains readable"
                                        };
                                        ui.label(
                                            RichText::new(sub)
                                                .role(Type::BodySm)
                                                .color(p.on_surface_variant),
                                        );
                                    });

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if components::danger_button(ui, &p, "Forget device")
                                                .clicked()
                                            {
                                                self.confirm_forget = true;
                                            }
                                            if online {
                                                if components::secondary_button(
                                                    ui,
                                                    &p,
                                                    "Check connection",
                                                )
                                                .clicked()
                                                {
                                                    self.trigger_probe(ctx);
                                                }
                                            } else if components::primary_button(
                                                ui,
                                                &p,
                                                true,
                                                "Reconnect",
                                            )
                                            .clicked()
                                            {
                                                self.error_banner.clear();
                                                if self.listener_worker.is_none() {
                                                    self.ensure_listener(ctx);
                                                } else {
                                                    self.trigger_probe(ctx);
                                                }
                                            }
                                        },
                                    );
                                });

                                if self.peers.len() > 1 {
                                    ui.add_space(MD);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new("Switch active device:")
                                                .role(Type::BodySm)
                                                .color(p.on_surface_variant),
                                        );
                                        for other in self.peers.clone() {
                                            let current = other.certificate == peer.certificate;
                                            if components::filter_pill(ui, &p, current, &other.name)
                                                .clicked()
                                                && !current
                                            {
                                                if self.active_transfer.is_some()
                                                    || !self.in_flight_items.is_empty()
                                                {
                                                    self.error_banner =
                                                        "Finish or cancel transfers before switching devices."
                                                            .into();
                                                } else if let Err(e) =
                                                    storage::save_credential("phone", &other)
                                                {
                                                    self.error_banner = e.to_string();
                                                } else {
                                                    self.reload_workspace(ctx);
                                                    return;
                                                }
                                            }
                                        }
                                    });
                                }
                            });

                            ui.add_space(MD);

                            // Two-column grid: Phone Integration + Permissions
                            if ui.available_width()<STREAM {
                                self.render_advanced_connection_card(ui,ctx);
                                ui.add_space(MD);
                                self.render_phone_integration_card(ui, ctx, &peer, online);
                                ui.add_space(MD);
                                self.render_permissions_card(ui,&peer);
                                ui.add_space(MD);
                                self.render_nearby_devices_card(ui, ctx);
                                return;
                            }
                            ui.columns(2, |cols| {
                                cols[0].vertical(|ui| {
                                    self.render_advanced_connection_card(ui, ctx);
                                    ui.add_space(MD);
                                    self.render_phone_integration_card(ui, ctx, &peer, online);
                                });
                                cols[1].vertical(|ui| {
                                    self.render_permissions_card(ui, &peer);
                                });
                            });
                            ui.add_space(MD);
                            self.render_nearby_devices_card(ui, ctx);
                        }
                    });
            });
    }

    fn render_phone_integration_card(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        peer: &Peer,
        online: bool,
    ) {
        let p = self.palette;
        let phone_int_ok = online && self.phone_access().phone_enabled();

        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let head_max_w = (ui.available_width() - (ROW * 2. + SM)).max(ROW * 2. + ICON);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(head_max_w, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_max_width(head_max_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new("Phone integration")
                                    .role(Type::TitleMd)
                                    .color(p.on_surface),
                            )
                            .wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new("Battery, storage, DND & masked notifications.")
                                    .role(Type::BodySm)
                                    .color(p.on_surface_variant),
                            )
                            .wrap(),
                        );
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if components::soft_button(ui, &p, phone_int_ok, "Refresh").clicked() {
                        self.clear_phone_data();
                        net::spawn_phone_summary(
                            &self.runtime,
                            peer.clone(),
                            self.effective_hint_ip(),
                            self.events(ctx),
                        );
                    }
                });
            });
            ui.add_space(SM);

            if let Some(summary) = self.phone_summary.clone()
                && phone_int_ok
            {
                let t = &summary.telemetry;
                if self.phone_access().phone_status {
                    ui.label(
                        RichText::new(format!(
                            "Battery {}% ({}) · {} · {} free of {}",
                            t.battery_percent,
                            if t.charging { "charging" } else { "on battery" },
                            t.network_label,
                            format_bytes(t.storage_free_bytes),
                            format_bytes(t.storage_total_bytes),
                        ))
                        .role(Type::BodySm)
                        .color(p.on_surface),
                    );
                }
                if let Some(state) = &summary.active_call_state {
                    ui.label(
                        RichText::new(format!("Active call: {state}"))
                            .role(Type::BodySm)
                            .color(p.primary),
                    );
                }
                if online && t.can_toggle_dnd {
                    ui.add_space(SM);
                    let mut dnd = t.dnd_enabled;
                    if components::toggle_switch(ui, &p, &mut dnd, "Do Not Disturb", None) {
                        net::spawn_phone_set_dnd(
                            &self.runtime,
                            peer.clone(),
                            self.effective_hint_ip(),
                            dnd,
                            self.events(ctx),
                        );
                    }
                }
                if !summary.restrictions.is_empty() {
                    ui.add_space(XS);
                    ui.label(
                        RichText::new(&summary.restrictions)
                            .role(Type::BodySm)
                            .color(p.warning_text()),
                    );
                }
                if !summary.notifications.is_empty() {
                    ui.add_space(SM);
                    ui.label(
                        RichText::new("Notifications")
                            .role(Type::LabelMd)
                            .color(p.on_surface),
                    );
                    for n in summary.notifications.iter().take(6) {
                        ui.horizontal_wrapped(|ui| {
                            let shown = if let Some((eid, preview, _)) = &self.ephemeral_preview
                                && eid == &n.id
                            {
                                preview.as_str()
                            } else {
                                n.masked_preview.as_str()
                            };
                            ui.label(
                                RichText::new(format!("[{}] {}: {shown}", n.app_name, n.title))
                                    .role(Type::BodySm)
                                    .color(p.on_surface),
                            );
                            if n.is_sensitive
                                && online
                                && components::secondary_button(ui, &p, "Reveal preview").clicked()
                            {
                                net::spawn_request_sensitive_preview(
                                    &self.runtime,
                                    peer.clone(),
                                    self.effective_hint_ip(),
                                    n.id.clone(),
                                    self.events(ctx),
                                );
                            }
                        });
                    }
                }
                if !summary.recent_calls.is_empty() {
                    ui.add_space(SM);
                    let calls = summary
                        .recent_calls
                        .iter()
                        .take(5)
                        .map(|c| {
                            format!(
                                "{} ({})",
                                if c.name.is_empty() {
                                    &c.number
                                } else {
                                    &c.name
                                },
                                c.kind
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    ui.label(
                        RichText::new(format!("Recent calls: {calls}"))
                            .role(Type::BodySm)
                            .color(p.on_surface_variant),
                    );
                }
                if !summary.contacts.is_empty() {
                    ui.label(
                        RichText::new(format!("Contacts available: {}", summary.contacts.len()))
                            .role(Type::BodySm)
                            .color(p.on_surface_variant),
                    );
                }
            } else {
                ui.label(
                    RichText::new(if online {
                        "Enable phone integration categories on both devices, then click Refresh."
                    } else {
                        "Phone telemetry and notifications update while connected."
                    })
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
                );
            }
        });
    }

    fn render_advanced_connection_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let head_max_w = (ui.available_width() - ROW * 2.).max(ROW * 2. + ICON);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(head_max_w, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_max_width(head_max_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new("Connection details")
                                    .role(Type::TitleMd)
                                    .color(p.on_surface),
                            )
                            .wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "View network details or enter an IP address manually.",
                                )
                                .role(Type::BodySm)
                                .color(p.on_surface_variant),
                            )
                            .wrap(),
                        );
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if components::secondary_button(
                        ui,
                        &p,
                        if self.devices_details_open {
                            "Hide"
                        } else {
                            "Show"
                        },
                    )
                    .clicked()
                    {
                        self.devices_details_open = !self.devices_details_open;
                    }
                });
            });

            if !self.devices_details_open {
                return;
            }
            ui.add_space(MD);
            if let Some(ip) = self.reachable_ip.or(self.peer_hint_ip) {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Peer endpoint");
                    ui.label(RichText::new(format!("{ip}:46272")).role(Type::MonoSm));
                });
            } else {
                ui.label(
                    RichText::new("Peer endpoint · Discovering automatically")
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
            }
            let rtt = self
                .reachable_rtt_ms
                .map(|ms| format!("{ms} ms"))
                .unwrap_or_else(|| "Not measured".into());
            ui.label(
                RichText::new(format!("Transport · QUIC / mTLS 1.3 · RTT {rtt}"))
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
            );
            if !self.peer_fingerprint.is_empty() {
                ui.label("Device fingerprint · SHA-256");
                ui.label(
                    RichText::new(&self.peer_fingerprint)
                        .role(Type::MonoSm)
                        .color(p.on_surface_variant),
                );
            }
            if !self.probe_error.is_empty() {
                ui.label(
                    RichText::new(format!("Last probe · {}", self.probe_error))
                        .role(Type::BodySm)
                        .color(p.warning_text()),
                );
            }

            ui.add_space(SM);
            ui.horizontal(|ui| {
                ui.label(RichText::new("This PC IPv4s:").role(Type::LabelMd));
                if components::secondary_button(ui, &p, "Refresh").clicked() {
                    self.local_ifaces = net::local_interfaces();
                }
            });
            for iface in &self.local_ifaces {
                let tag = if iface.likely_hotspot {
                    "Hotspot"
                } else {
                    "LAN/Wi-Fi"
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{} ({tag})", iface.name)).role(Type::BodySm));
                    ui.label(
                        RichText::new(iface.ip.to_string())
                            .role(Type::MonoSm)
                            .color(p.on_surface_variant),
                    );
                });
            }

            ui.add_space(SM);
            ui.label(RichText::new("Manual peer IPv4 fallback").role(Type::LabelMd));
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.manual_ip_input)
                        .font(Type::MonoSm.font())
                        .hint_text(RichText::new("Auto (mDNS)").role(Type::BodySm))
                        .desired_width(SHORT_INPUT),
                );
                if components::primary_button(ui, &p, true, "Save & probe").clicked() {
                    let trimmed = self.manual_ip_input.trim().to_string();
                    if trimmed.is_empty() || trimmed.parse::<Ipv4Addr>().is_ok() {
                        let _ = storage::set_setting(&self.db, "manual_peer_ip", &trimmed);
                        self.trigger_probe(ctx);
                    } else {
                        self.error_banner = "Enter a valid IPv4 address.".into();
                    }
                }
            });
        });
    }

    fn render_pairing_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        ui.vertical_centered(|ui| {
            ui.add_space(XL);
            ui.set_width(ui.available_width().min(DIALOG));
            if let Some((name, _)) = &self.approval {
                ui.label(
                    RichText::new(format!("Pair with {name}?"))
                        .role(Type::TitleMd)
                        .color(p.on_surface),
                );
                ui.label(
                    RichText::new("Confirm this device name matches your phone screen.")
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
                ui.add_space(MD);
                ui.horizontal(|ui| {
                    let approve = components::primary_button(ui, &p, true, "Approve").clicked();
                    let decline = components::secondary_button(ui, &p, "Decline").clicked();
                    if (approve || decline)
                        && let Some((_, tx)) = self.approval.take()
                    {
                        let _ = tx.send(approve);
                    }
                });
            } else if let Some(tex) = &self.qr {
                ui.label(
                    RichText::new("Scan to pair with this PC")
                        .role(Type::HeadlineLg)
                        .color(p.on_surface),
                );
                ui.label(
                    RichText::new("Open MeldHop on your phone, tap Devices, then Pair.")
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
                ui.add_space(MD);
                let modules = tex.size()[0] as f32;
                let scale = ctx.pixels_per_point();
                let side = ((QR_SIDE * scale / modules).ceil() * modules / scale)
                    .min(QR_MAX)
                    .min(ui.available_width());
                egui::Frame::new()
                    .fill(QR_PAPER)
                    .corner_radius(R_XL)
                    .inner_margin(MD as i8)
                    .show(ui, |ui| {
                        ui.image((tex.id(), egui::Vec2::splat(side)));
                    });
                ui.label(RichText::new(self.pairing_ip_input.trim()).role(Type::MonoSm));
                ui.label(
                    RichText::new("Waiting for the phone to connect")
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
                ui.add_space(SM);
                if components::secondary_button(ui, &p, "Cancel QR").clicked() {
                    self.stop_pairing();
                }
            } else {
                ui.label(RichText::new("Pair a new device").role(Type::HeadlineLg));
                ui.label(
                    RichText::new("Choose this PC’s hotspot or Wi-Fi address.")
                        .role(Type::BodyMd)
                        .color(p.on_surface_variant),
                );
                ui.add_space(SM);
                for iface in &self.local_ifaces {
                    let tag = if iface.likely_hotspot {
                        "Hotspot"
                    } else {
                        "Wi-Fi/LAN"
                    };
                    let ip = iface.ip.to_string();
                    let selected = self.pairing_ip_input.trim() == ip;
                    let (fill, ink) = if selected {
                        (p.secondary_container, p.on_secondary_container)
                    } else {
                        (p.surface_container, p.on_surface)
                    };
                    let mut label = egui::text::LayoutJob::default();
                    label.append(&ip, 0., egui::TextFormat::simple(Type::MonoSm.font(), ink));
                    label.append(
                        &format!("{} · {tag}", iface.name),
                        MD,
                        egui::TextFormat::simple(Type::LabelLg.font(), ink),
                    );
                    let choice = egui::Button::new(label)
                        .min_size(egui::vec2(ui.available_width(), ROW))
                        .wrap_mode(egui::TextWrapMode::Truncate)
                        .corner_radius(R_CHIP)
                        .fill(fill);
                    if ui.add(choice).on_hover_text(&iface.name).clicked() {
                        self.pairing_ip_input = ip;
                    }
                }
                if components::secondary_button(ui, &p, "Refresh IPs").clicked() {
                    self.local_ifaces = net::local_interfaces();
                }
                ui.add_space(SM);
                ui.vertical_centered(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.pairing_ip_input)
                            .font(Type::MonoSm.font())
                            .desired_width(PANE_MIN),
                    );
                    if components::primary_button(ui, &p, true, "Show pairing QR").clicked() {
                        match self.pairing_ip_input.trim().parse::<Ipv4Addr>() {
                            Ok(addr) => {
                                self.error_banner.clear();
                                self.pairing_worker =
                                    Some(net::spawn_pairing(&self.runtime, addr, self.events(ctx)));
                            }
                            Err(_) => {
                                self.error_banner = "Enter a valid local IPv4 address.".into();
                            }
                        }
                    }
                });
            }
        });
    }
}
