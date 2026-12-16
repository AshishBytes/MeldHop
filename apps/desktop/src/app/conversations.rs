use super::*;

impl MeldHopApp {
    pub(super) fn render_sidebar(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let auto_narrow = ctx.viewport_rect().width() < 860.0;
        let collapsed = self.sidebar_collapsed || auto_narrow;
        let sidebar_w = if collapsed { 66.0 } else { 232.0 };
        let badge = self.status_badge();

        egui::SidePanel::left("sidebar_rail")
            .resizable(false)
            .exact_width(sidebar_w)
            .frame(
                egui::Frame::new()
                    .fill(p.surface)
                    .inner_margin(Margin::symmetric(if collapsed { 10 } else { 12 }, 14)),
            )
            .show(ctx, |ui| {
                // Brand header + collapse button
                ui.horizontal(|ui| {
                    let (mark_rect, _) =
                        ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                    theme::paint_brand_mark(ui.painter(), mark_rect);
                    if !collapsed {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("MeldHop")
                                .size(15.5)
                                .color(p.text_primary)
                                .family(semibold())
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if components::icon_button(
                                ui,
                                &p,
                                theme::IconKind::ChevronLeft,
                                false,
                                "Collapse navigation",
                            )
                            .clicked()
                            {
                                self.sidebar_collapsed = true;
                            }
                        });
                    }
                });

                if collapsed {
                    ui.add_space(4.0);
                    ui.centered_and_justified(|ui| {
                        if components::icon_button(
                            ui,
                            &p,
                            theme::IconKind::ChevronRight,
                            false,
                            "Expand navigation",
                        )
                        .clicked()
                        {
                            self.sidebar_collapsed = false;
                        }
                    });
                }

                ui.add_space(12.0);

                // Primary 4 destinations
                for nav in [
                    NavTab::Workspace,
                    NavTab::Files,
                    NavTab::Remote,
                    NavTab::Devices,
                ] {
                    self.render_nav_row(ui, ctx, nav, collapsed);
                    ui.add_space(3.0);
                }

                // Integrated Conversations list when sidebar is expanded
                if !collapsed {
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("CHATS")
                                .size(10.5)
                                .color(p.text_muted)
                                .family(semibold()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.menu_button(
                                RichText::new("+ New")
                                    .size(11.5)
                                    .color(p.accent_text)
                                    .family(semibold()),
                                |ui| {
                                    if ui.button("Saved messages").clicked() {
                                        self.tab = NavTab::Workspace;
                                        self.workspace_subview = WorkspaceSubView::Chat;
                                        self.saved_only = true;
                                        ui.close();
                                    }
                                    if ui.button("Pair new device…").clicked() {
                                        self.tab = NavTab::Devices;
                                        self.adding_device = true;
                                        self.local_ifaces = net::local_interfaces();
                                        ui.close();
                                    }
                                },
                            );
                        });
                    });
                    ui.add_space(4.0);

                    self.render_chat_entry(
                        ui,
                        "Saved messages",
                        None,
                        self.tab == NavTab::Workspace && self.saved_only,
                        true,
                        None,
                        || {},
                    );

                    // Paired trusted device rows
                    let peers_list = if !self.peers.is_empty() {
                        self.peers.clone()
                    } else if let Some(p_cur) = &self.peer {
                        vec![p_cur.clone()]
                    } else {
                        Vec::new()
                    };

                    let mut switch_target: Option<Peer> = None;
                    for peer in peers_list {
                        let is_current = self
                            .peer
                            .as_ref()
                            .is_some_and(|cur| cur.certificate == peer.certificate);
                        let is_selected =
                            self.tab == NavTab::Workspace && !self.saved_only && is_current;
                        let dot_color = if is_current {
                            if self.is_peer_online() {
                                Some(p.success)
                            } else {
                                Some(p.warning)
                            }
                        } else {
                            Some(p.text_muted)
                        };
                        let clicked = self.render_chat_entry(
                            ui,
                            &peer.name,
                            dot_color,
                            is_selected,
                            false,
                            Some(&trusted::peer_fingerprint(&peer)[..4]),
                            || {},
                        );
                        if clicked {
                            self.tab = NavTab::Workspace;
                            self.workspace_subview = WorkspaceSubView::Chat;
                            self.saved_only = false;
                            if !is_current {
                                switch_target = Some(peer);
                            }
                        }
                    }

                    if let Some(target_peer) = switch_target {
                        if self.active_transfer.is_some() || !self.in_flight_items.is_empty() {
                            self.error_banner =
                                "Finish or cancel the current transfer before switching chats."
                                    .into();
                        } else if let Err(e) = storage::save_credential("phone", &target_peer) {
                            self.error_banner = e.to_string();
                        } else {
                            self.reload_workspace(ctx);
                        }
                    }
                }

                // Bottom footer: active transfer card + device status + Settings gear
                let footer_h = if collapsed {
                    48.0
                } else if self.active_transfer.is_some() {
                    184.0
                } else if self.peer.is_some() {
                    118.0
                } else {
                    48.0
                };
                let spacer = (ui.available_height() - footer_h).max(12.0);
                ui.add_space(spacer);

                if !collapsed && let Some(active) = &self.active_transfer {
                    egui::Frame::new()
                        .fill(p.elevated)
                        .stroke(Stroke::new(1.0_f32, p.soft_primary_border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&active.label)
                                        .size(12.0)
                                        .color(p.text_primary)
                                        .family(semibold()),
                                )
                                .truncate(),
                            );
                            ui.add_space(4.0);
                            let frac = if active.total > 0 {
                                (active.transferred as f32 / active.total as f32).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            ui.add(egui::ProgressBar::new(frac).show_percentage());
                            ui.add_space(4.0);
                            if components::secondary_button(ui, &p, "Cancel").clicked() {
                                active.cancel.store(true, Ordering::Relaxed);
                            }
                        });
                    ui.add_space(6.0);
                }

                if !collapsed && let Some(peer) = &self.peer {
                    egui::Frame::new()
                        .fill(p.elevated)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (dot_r, _) = ui.allocate_exact_size(
                                    egui::vec2(8.0, 14.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(dot_r.center(), 3.5, badge.dot);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&peer.name)
                                            .size(12.5)
                                            .color(p.text_primary)
                                            .family(semibold()),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.label(
                                RichText::new(&badge.sidebar_sub)
                                    .size(11.0)
                                    .color(p.text_secondary),
                            );
                        });
                    ui.add_space(6.0);
                }

                self.render_nav_row(ui, ctx, NavTab::Settings, collapsed);

                // Subtle 1px right border
                let panel_rect = ui.clip_rect();
                ui.painter().vline(
                    panel_rect.right(),
                    panel_rect.y_range(),
                    Stroke::new(1.0_f32, p.border),
                );
            });
    }

    fn render_nav_row(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        nav: NavTab,
        collapsed: bool,
    ) {
        let p = self.palette;
        let selected = self.tab == nav;
        let fill = if selected {
            p.soft_primary_bg
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if selected {
            Stroke::new(1.0_f32, p.soft_primary_border)
        } else {
            Stroke::NONE
        };
        let fg = if selected {
            p.accent_text
        } else {
            p.text_primary
        };
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), egui::Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                selected,
                nav.label(),
            )
        });
        let bg = if response.hovered() && !selected {
            p.elevated
        } else {
            fill
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(9),
            bg,
            if response.has_focus() {
                Stroke::new(1.5_f32, p.primary)
            } else {
                stroke
            },
            egui::StrokeKind::Inside,
        );
        let icon_center = if collapsed {
            rect.center()
        } else {
            rect.left_center() + egui::vec2(20.0, 0.0)
        };
        let icon_rect = egui::Rect::from_center_size(icon_center, egui::vec2(18.0, 18.0));
        theme::paint_icon(
            ui.painter(),
            icon_rect,
            nav.icon(),
            if selected {
                p.accent_text
            } else {
                p.text_secondary
            },
        );
        if !collapsed {
            ui.painter().text(
                rect.left_center() + egui::vec2(38.0, 0.0),
                egui::Align2::LEFT_CENTER,
                nav.label(),
                egui::FontId::new(
                    13.0,
                    if selected {
                        semibold()
                    } else {
                        egui::FontFamily::Proportional
                    },
                ),
                fg,
            );
        }
        let resp = if collapsed {
            response.on_hover_text(nav.label())
        } else {
            response
        };
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.tab = nav;
            if nav == NavTab::Files
                && matches!(
                    self.files_tab,
                    FilesSubTab::PairedDevice | FilesSubTab::FolderSync
                )
            {
                self.maybe_fetch_phone_roots(ctx);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_chat_entry(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        dot: Option<Color32>,
        selected: bool,
        is_saved: bool,
        tag: Option<&str>,
        _on_click: impl FnOnce(),
    ) -> bool {
        let p = self.palette;
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::click());
        let bg = if selected {
            p.soft_primary_bg
        } else if resp.hovered() {
            p.elevated
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, CornerRadius::same(8), bg);

        let left_icon_rect = egui::Rect::from_center_size(
            rect.left_center() + egui::vec2(16.0, 0.0),
            egui::vec2(15.0, 15.0),
        );
        if is_saved {
            theme::paint_icon(
                ui.painter(),
                left_icon_rect,
                theme::IconKind::Bookmark,
                if selected {
                    p.accent_text
                } else {
                    p.text_secondary
                },
            );
        } else if let Some(d) = dot {
            ui.painter().circle_filled(left_icon_rect.center(), 4.0, d);
        }

        ui.painter().text(
            rect.left_center() + egui::vec2(32.0, 0.0),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(12.5),
            if selected {
                p.accent_text
            } else {
                p.text_primary
            },
        );
        if let Some(fp) = tag {
            ui.painter().text(
                rect.right_center() - egui::vec2(8.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                fp,
                egui::FontId::monospace(10.5),
                p.text_muted,
            );
        }

        let clicked = resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
        if clicked && is_saved {
            self.tab = NavTab::Workspace;
            self.workspace_subview = WorkspaceSubView::Chat;
            self.saved_only = true;
        }
        clicked
    }
}
