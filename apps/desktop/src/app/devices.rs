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
                                ui.add_space(MD);
                                self.render_connection_doctor_card(ui, ctx);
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
                                ui.add_space(MD);
                                self.render_connection_doctor_card(ui, ctx);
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
                            ui.add_space(MD);
                            self.render_connection_doctor_card(ui, ctx);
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
                let tag = iface.kind_label();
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
                if matches!(self.firewall_status, crate::system::FirewallStatus::Ok) {
                    ui.label(
                        RichText::new(
                            "If Windows prompts for firewall access, allow both Private and Public networks.",
                        )
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                    );
                } else {
                    self.firewall_notice(ui);
                }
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
                if !matches!(self.firewall_status, crate::system::FirewallStatus::Ok) {
                    ui.add_space(SM);
                    self.firewall_notice(ui);
                }
                ui.add_space(SM);
                for iface in &self.local_ifaces {
                    let tag = iface.kind_label();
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
                    self.firewall_status = crate::system::current_firewall_status();
                }
                ui.add_space(SM);
                ui.vertical_centered(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.pairing_ip_input)
                            .font(Type::MonoSm.font())
                            .desired_width(PANE_MIN),
                    );
                    if components::primary_button(ui, &p, true, "Show pairing QR").clicked() {
                        self.firewall_status = crate::system::current_firewall_status();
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

    fn firewall_notice(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let (fill, ink, heading, detail) = match &self.firewall_status {
            crate::system::FirewallStatus::Blocked { profiles } => (
                p.error_container,
                p.on_error_container,
                format!("Windows Firewall is blocking MeldHop ({profiles})"),
                "Pairing will time out until you allow or delete the Block rule for this app in Windows Defender Firewall (Advanced settings → Inbound Rules).",
            ),
            crate::system::FirewallStatus::PrivateOnly => (
                p.surface_container,
                p.warning_text(),
                "Windows Firewall only allows MeldHop on Private networks".into(),
                "Hotspots and USB tethering default to Public. Allow Public too if pairing times out.",
            ),
            crate::system::FirewallStatus::Ok => return,
        };
        egui::Frame::new()
            .fill(fill)
            .corner_radius(R_CHIP)
            .inner_margin(SM as i8)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(heading).role(Type::LabelLg).color(ink));
                ui.label(RichText::new(detail).role(Type::BodySm).color(ink));
                ui.add_space(XS);
                ui.horizontal_wrapped(|ui| {
                    if components::secondary_button(ui, &p, "Open Firewall").clicked() {
                        crate::system::open_firewall_settings();
                    }
                    if components::secondary_button(ui, &p, "Re-check").clicked() {
                        self.firewall_status = crate::system::current_firewall_status();
                    }
                });
            });
    }

    fn render_connection_doctor_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use std::sync::{Arc, Mutex};

        type DoctorRunResult = (
            Vec<net::LocalInterface>,
            crate::system::FirewallStatus,
            Vec<crate::diagnostics::DoctorCheck>,
        );

        #[derive(Clone, Default)]
        struct DoctorUiState {
            expanded: bool,
            running: bool,
            pending: Option<Arc<Mutex<Option<DoctorRunResult>>>>,
            checks: Vec<crate::diagnostics::DoctorCheck>,
            last_ifaces: Vec<net::LocalInterface>,
            last_firewall: Option<crate::system::FirewallStatus>,
            save_status: Option<(bool, String)>,
        }

        let id = egui::Id::new("meldhop_connection_doctor");
        let mut state: DoctorUiState =
            ctx.data_mut(|d| d.get_temp::<DoctorUiState>(id).unwrap_or_default());

        let completed = state
            .pending
            .as_ref()
            .and_then(|slot| slot.lock().unwrap_or_else(|e| e.into_inner()).take());
        if let Some((ifaces, firewall, checks)) = completed {
            self.local_ifaces = ifaces.clone();
            self.firewall_status = firewall.clone();
            state.last_ifaces = ifaces;
            state.last_firewall = Some(firewall);
            state.checks = checks;
            state.running = false;
            state.expanded = true;
            state.pending = None;
        }

        let p = self.palette;
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new("Connection doctor & diagnostics")
                                .role(Type::TitleMd)
                                .color(p.on_surface),
                        )
                        .wrap(),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Check adapters, firewall rules, and UDP discovery. Exported reports redact IPs, names, tokens, and user paths.",
                            )
                            .role(Type::BodySm)
                            .color(p.on_surface_variant),
                        )
                        .wrap(),
                    );
                });
            });
            ui.add_space(SM);
            ui.horizontal_wrapped(|ui| {
                let run_label = if state.running {
                    "Checking..."
                } else {
                    "Run check"
                };
                if components::primary_button(ui, &p, !state.running, run_label).clicked() {
                    let manual_ip = {
                        let trimmed = self.manual_ip_input.trim();
                        (!trimmed.is_empty()).then(|| trimmed.to_string())
                    };
                    let slot: Arc<Mutex<Option<DoctorRunResult>>> = Arc::new(Mutex::new(None));
                    let slot_bg = slot.clone();
                    let ctx_bg = ctx.clone();
                    state.running = true;
                    state.save_status = None;
                    state.pending = Some(slot);
                    std::thread::spawn(move || {
                        let ifaces = net::local_interfaces();
                        let firewall = crate::system::current_firewall_status();
                        let checks = crate::diagnostics::run_connection_doctor(
                            &ifaces,
                            manual_ip.as_deref(),
                            &firewall,
                        );
                        *slot_bg.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some((ifaces, firewall, checks));
                        ctx_bg.request_repaint();
                    });
                }

                if components::secondary_button(ui, &p, "Save redacted report").clicked() {
                    let ifaces = if state.last_ifaces.is_empty() {
                        self.local_ifaces.clone()
                    } else {
                        state.last_ifaces.clone()
                    };
                    let firewall = state
                        .last_firewall
                        .clone()
                        .unwrap_or_else(crate::system::current_firewall_status);
                    let checks = if state.checks.is_empty() {
                        let manual_ip = {
                            let trimmed = self.manual_ip_input.trim();
                            (!trimmed.is_empty()).then(|| trimmed.to_string())
                        };
                        crate::diagnostics::run_connection_doctor(
                            &ifaces,
                            manual_ip.as_deref(),
                            &firewall,
                        )
                    } else {
                        state.checks.clone()
                    };
                    let mut recent_errors: Vec<&str> = Vec::new();
                    if !self.probe_error.trim().is_empty() {
                        recent_errors.push(self.probe_error.trim());
                    }
                    if !self.error_banner.trim().is_empty() {
                        recent_errors.push(self.error_banner.trim());
                    }
                    let peer_id = self.peer.as_ref().map(trusted::peer_id);
                    let report = crate::diagnostics::build_redacted_report(
                        &crate::diagnostics::RedactedReportContext {
                            app_version: env!("CARGO_PKG_VERSION"),
                            install_mode: crate::diagnostics::detect_install_mode(),
                            ifaces: &ifaces,
                            firewall: &firewall,
                            checks: &checks,
                            peer_id: peer_id.as_deref(),
                            peer_name: self.peer.as_ref().map(|peer| peer.name.as_str()),
                            recent_errors: &recent_errors,
                        },
                    );
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Diagnostics report", &["txt", "log"])
                        .set_file_name("meldhop-diagnostics.txt")
                        .save_file()
                    {
                        match crate::diagnostics::export_redacted_report(&path, &report) {
                            Ok(()) => {
                                let name = path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("meldhop-diagnostics.txt");
                                state.save_status =
                                    Some((true, format!("Saved redacted report as {name}.")));
                            }
                            Err(err) => {
                                let safe = crate::diagnostics::sanitize_text(&err.to_string());
                                state.save_status =
                                    Some((false, format!("Could not save report: {safe}")));
                            }
                        }
                    } else {
                        state.save_status = Some((true, "Save canceled.".into()));
                    }
                }

                if !state.checks.is_empty() {
                    let toggle_label = if state.expanded {
                        "Hide results"
                    } else {
                        "Show results"
                    };
                    if components::secondary_button(ui, &p, toggle_label).clicked() {
                        state.expanded = !state.expanded;
                    }
                }
            });

            if let Some((ok, msg)) = &state.save_status {
                ui.add_space(XS);
                ui.add(
                    egui::Label::new(
                        RichText::new(msg).role(Type::BodySm).color(if *ok {
                            p.on_surface_variant
                        } else {
                            p.error
                        }),
                    )
                    .wrap(),
                );
            }

            if state.expanded && !state.checks.is_empty() {
                ui.add_space(SM);
                for check in &state.checks {
                    let (bg, fg, dot) = match check.status {
                        crate::diagnostics::DoctorStatus::Ok => {
                            (p.success_container, p.success, p.success)
                        }
                        crate::diagnostics::DoctorStatus::Warn => {
                            (p.on_warning, p.warning, p.warning)
                        }
                        crate::diagnostics::DoctorStatus::Fail => {
                            (p.error_container, p.on_error_container, p.error)
                        }
                    };
                    egui::Frame::new()
                        .fill(p.surface_container)
                        .corner_radius(R_CHIP)
                        .inner_margin(SM as i8)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                components::pill_badge(ui, check.status.label(), bg, fg, Some(dot));
                                ui.label(
                                    RichText::new(&check.name)
                                        .role(Type::LabelMd)
                                        .color(p.on_surface),
                                );
                            });
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&check.detail)
                                        .role(Type::BodySm)
                                        .color(p.on_surface),
                                )
                                .wrap(),
                            );
                            if let Some(hint) = &check.hint {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(hint)
                                            .role(Type::BodySm)
                                            .color(p.on_surface_variant),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                    ui.add_space(XS);
                }
            }
        });

        ctx.data_mut(|d| d.insert_temp(id, state));
    }
}
