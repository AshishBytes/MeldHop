use super::*;

impl MeldHopApp {
    pub(super) fn render_devices(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let online = self.is_peer_online();

        components::header_bar_frame(&p).show(ui, |ui| {
            ui.set_min_height(34.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Devices")
                        .size(16.0)
                        .color(p.text_primary)
                        .family(semibold())
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.adding_device {
                        "Close Add device"
                    } else {
                        "+ Add device"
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
        components::draw_bottom_border(ui, &p);

        egui::Frame::new()
            .fill(p.bg)
            .inner_margin(Margin::same(22))
            .show(ui, |ui| {
                if !self.error_banner.is_empty() {
                    self.render_error_banner(ui);
                    ui.add_space(10.0);
                }

                egui::ScrollArea::vertical()
                    .id_salt("devices_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let badge = self.status_badge();

                        if self.adding_device || self.peer.is_none() {
                            self.render_pairing_panel(ui, ctx);
                            ui.add_space(14.0);
                        }

                        if let Some(peer) = self.peer.clone() {
                            // Device overview & connection management
                            components::surface_card(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&peer.name)
                                                    .size(17.0)
                                                    .color(p.text_primary)
                                                    .family(semibold())
                                                    .strong(),
                                            );
                                            components::pill_badge(
                                                ui,
                                                &badge.text,
                                                badge.bg,
                                                badge.border,
                                                badge.text_color,
                                                Some(badge.dot),
                                            );
                                        });
                                        ui.add_space(3.0);
                                        let sub = if online {
                                            "Mutual TLS 1.3 · Auto-reconnects on local Wi-Fi or hotspot"
                                        } else {
                                            "Unreachable · Local chat history remains readable"
                                        };
                                        ui.label(
                                            RichText::new(sub)
                                                .size(12.0)
                                                .color(p.text_secondary),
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
                                    ui.add_space(10.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new("Switch active device:")
                                                .size(12.0)
                                                .color(p.text_secondary),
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

                            ui.add_space(12.0);

                            // Two-column grid: Phone Integration + Permissions
                            ui.columns(2, |cols| {
                                cols[0].vertical(|ui| {
                                    self.render_phone_integration_card(ui, ctx, &peer, online);
                                    ui.add_space(12.0);
                                    self.render_advanced_connection_card(ui, ctx);
                                });
                                cols[1].vertical(|ui| {
                                    self.render_permissions_card(ui, &peer);
                                });
                            });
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
            let head_max_w = (ui.available_width() - 88.0).max(100.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(head_max_w, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_max_width(head_max_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new("Phone integration")
                                    .size(14.5)
                                    .color(p.text_primary)
                                    .family(semibold())
                                    .strong(),
                            )
                            .wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new("Battery, storage, DND & masked notifications.")
                                    .size(12.0)
                                    .color(p.text_secondary),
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
            ui.add_space(8.0);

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
                        .size(12.5)
                        .color(p.text_primary),
                    );
                }
                if let Some(state) = &summary.active_call_state {
                    ui.label(
                        RichText::new(format!("Active call: {state}"))
                            .size(12.0)
                            .color(p.accent_text),
                    );
                }
                if online && t.can_toggle_dnd {
                    ui.add_space(6.0);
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
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&summary.restrictions)
                            .size(11.5)
                            .color(p.warning),
                    );
                }
                if !summary.notifications.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Notifications")
                            .size(12.5)
                            .color(p.text_primary)
                            .family(semibold()),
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
                                    .size(12.0)
                                    .color(p.text_primary),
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
                    ui.add_space(6.0);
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
                            .size(11.5)
                            .color(p.text_secondary),
                    );
                }
                if !summary.contacts.is_empty() {
                    ui.label(
                        RichText::new(format!("Contacts available: {}", summary.contacts.len()))
                            .size(11.5)
                            .color(p.text_secondary),
                    );
                }
            } else {
                ui.label(
                    RichText::new(if online {
                        "Enable phone integration categories on both devices, then click Refresh."
                    } else {
                        "Phone telemetry and notifications update while connected."
                    })
                    .size(12.0)
                    .color(p.text_secondary),
                );
            }
        });
    }

    fn render_advanced_connection_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let head_max_w = (ui.available_width() - 78.0).max(100.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(head_max_w, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_max_width(head_max_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new("Connection details")
                                    .size(14.5)
                                    .color(p.text_primary)
                                    .family(semibold())
                                    .strong(),
                            )
                            .wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "Local QUIC / mTLS endpoints, RTT, and manual IPv4 fallback.",
                                )
                                .size(12.0)
                                .color(p.text_secondary),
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
            ui.add_space(10.0);
            if let Some(ip) = self.reachable_ip.or(self.peer_hint_ip) {
                ui.label(RichText::new(format!("Peer endpoint · {ip}:46272")).size(12.0));
            } else {
                ui.label(
                    RichText::new("Peer endpoint · Discovering automatically")
                        .size(12.0)
                        .color(p.text_secondary),
                );
            }
            let rtt = self
                .reachable_rtt_ms
                .map(|ms| format!("{ms} ms"))
                .unwrap_or_else(|| "Not measured".into());
            ui.label(
                RichText::new(format!("Transport · QUIC / mTLS 1.3 · RTT {rtt}"))
                    .size(12.0)
                    .color(p.text_secondary),
            );
            if !self.peer_fingerprint.is_empty() {
                ui.label(
                    RichText::new(format!("Fingerprint · {}", self.peer_fingerprint))
                        .size(11.5)
                        .color(p.text_muted),
                );
            }
            if !self.probe_error.is_empty() {
                ui.label(
                    RichText::new(format!("Last probe · {}", self.probe_error))
                        .size(11.5)
                        .color(p.warning),
                );
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("This PC IPv4s:")
                        .size(12.0)
                        .family(semibold()),
                );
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
                ui.label(
                    RichText::new(format!("• {} ({tag}): {}", iface.name, iface.ip))
                        .size(11.5)
                        .color(p.text_secondary),
                );
            }

            ui.add_space(8.0);
            ui.label(
                RichText::new("Manual peer IPv4 fallback")
                    .size(12.0)
                    .family(semibold()),
            );
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.manual_ip_input)
                        .hint_text("Auto (mDNS)")
                        .desired_width(160.0),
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
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some((name, _)) = &self.approval {
                ui.label(
                    RichText::new(format!("Pair with {name}?"))
                        .size(16.0)
                        .color(p.text_primary)
                        .family(semibold()),
                );
                ui.label(
                    RichText::new("Confirm this device name matches your phone screen.")
                        .size(12.5)
                        .color(p.text_secondary),
                );
                ui.add_space(10.0);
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
                    RichText::new("Scan pairing QR in MeldHop on Android")
                        .size(15.5)
                        .color(p.text_primary)
                        .family(semibold()),
                );
                ui.label(
                    RichText::new("Devices -> + Add device -> Scan QR")
                        .size(12.0)
                        .color(p.text_secondary),
                );
                ui.add_space(10.0);
                let modules = tex.size()[0] as f32;
                let scale = ctx.pixels_per_point();
                let side =
                    (ui.available_width().min(260.0) * scale / modules).floor().max(1.0) * modules
                        / scale;
                ui.image((tex.id(), egui::Vec2::splat(side)));
                ui.add_space(8.0);
                if components::secondary_button(ui, &p, "Cancel QR").clicked() {
                    self.stop_pairing();
                }
            } else {
                components::section_heading(
                    ui,
                    &p,
                    "Add device",
                    Some("Choose this PC's hotspot or Wi-Fi IPv4 address to generate a pairing QR code."),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for iface in &self.local_ifaces {
                        let tag = if iface.likely_hotspot {
                            "Hotspot"
                        } else {
                            "Wi-Fi/LAN"
                        };
                        if components::secondary_button(
                            ui,
                            &p,
                            &format!("{} ({tag}: {})", iface.name, iface.ip),
                        )
                        .clicked()
                        {
                            self.pairing_ip_input = iface.ip.to_string();
                        }
                    }
                    if components::secondary_button(ui, &p, "Refresh IPs").clicked() {
                        self.local_ifaces = net::local_interfaces();
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.pairing_ip_input).desired_width(180.0),
                    );
                    if components::primary_button(ui, &p, true, "Show pairing QR").clicked() {
                        match self.pairing_ip_input.trim().parse::<Ipv4Addr>() {
                            Ok(addr) => {
                                self.error_banner.clear();
                                self.pairing_worker = Some(net::spawn_pairing(
                                    &self.runtime,
                                    addr,
                                    self.events(ctx),
                                ));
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
