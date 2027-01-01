use super::*;

impl MeldHopApp {
    pub(super) fn render_sidebar(&mut self, ctx: &egui::Context, sidebar_w: f32, chat: bool) {
        let p = self.palette;
        let collapsed = sidebar_w < SIDEBAR - XS;
        let badge = self.status_badge();

        egui::SidePanel::left("sidebar_rail")
            .show_separator_line(false)
            .resizable(false)
            .exact_width(sidebar_w)
            .frame(
                egui::Frame::new()
                    .fill(CLEAR)
                    .inner_margin(Margin::symmetric(14, 16)),
            )
            .show(ctx, |ui| {
                let footer_height = if chat || collapsed || self.peer.is_none() {
                    ROW + SM
                } else {
                    ROW + 82.
                };
                let scroller_height =
                    (ui.available_height() - footer_height - ui.spacing().item_spacing.y).max(ROW);
                egui::ScrollArea::vertical()
                    .max_height(scroller_height)
                    .id_salt("sidebar_content")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = XS;
                        for nav in [NavTab::Workspace, NavTab::Files, NavTab::Devices] {
                            self.render_nav_row(ui, ctx, nav, collapsed);
                            if !collapsed {
                                ui.add_space(XS);
                            }
                        }

                        if !collapsed {
                            ui.add_space(LG);
                        }
                        let line = ui.next_widget_position();
                        ui.painter().hline(
                            line.x..=line.x + ui.available_width(),
                            line.y,
                            Stroke::new(1_f32, p.outline.gamma_multiply(0.22)),
                        );
                        ui.add_space(if collapsed { XS } else { SM });
                        if !collapsed {
                            ui.horizontal(|ui| {
                                ui.add_space(SM);
                                ui.label(
                                    RichText::new("Chats")
                                        .role(Type::LabelMd)
                                        .color(p.on_surface_variant),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.menu_button(
                                            RichText::new("+ New")
                                                .role(Type::LabelMd)
                                                .color(p.primary),
                                            |ui| {
                                                if ui.button("Saved messages").clicked() {
                                                    self.tab = NavTab::Workspace;
                                                    self.workspace_subview = WorkspaceSubView::Chat;
                                                    self.saved_only = true;
                                                    ui.close();
                                                }
                                                if ui.button("Pair new device").clicked() {
                                                    self.tab = NavTab::Devices;
                                                    self.adding_device = true;
                                                    self.local_ifaces = net::local_interfaces();
                                                    ui.close();
                                                }
                                            },
                                        );
                                    },
                                );
                            });
                            ui.add_space(XS);
                        }
                        let view = if self.tab == NavTab::Settings {
                            self.navigation.background_tab()
                        } else {
                            self.tab
                        };
                        self.render_chat_entry(
                            ui,
                            ui.available_width(),
                            "Saved messages",
                            None,
                            view == NavTab::Workspace && self.saved_only,
                            None,
                            collapsed,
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
                        let mut pending_nav: Option<(NavTab, Option<FilesSubTab>)> = None;
                        let mut pending_ping = false;
                        for peer in peers_list {
                            let is_current = self
                                .peer
                                .as_ref()
                                .is_some_and(|cur| cur.certificate == peer.certificate);
                            let is_selected =
                                view == NavTab::Workspace && !self.saved_only && is_current;
                            let dot_color = if is_current && self.is_peer_online() {
                                Some(p.success)
                            } else {
                                Some(p.on_surface_variant)
                            };
                            let fp_full = trusted::peer_fingerprint(&peer);
                            let fp_short = &fp_full[..4.min(fp_full.len())];
                            let mut clicked = false;
                            ui.horizontal(|ui| {
                                if collapsed {
                                    clicked = self.render_chat_entry(
                                        ui,
                                        ui.available_width(),
                                        &peer.name,
                                        dot_color,
                                        is_selected,
                                        Some(fp_short),
                                        true,
                                    );
                                    return;
                                }
                                let pid = trusted::peer_id(&peer);
                                let menu_open =
                                    self.open_peer_menu_id.as_deref() == Some(pid.as_str());
                                ui.spacing_mut().item_spacing.x = XS;
                                let row_w = (ui.available_width() - SECTION - XS).max(SECTION);
                                clicked = self.render_chat_entry(
                                    ui,
                                    row_w,
                                    &peer.name,
                                    dot_color,
                                    is_selected,
                                    Some(fp_short),
                                    false,
                                );
                                ui.allocate_ui_with_layout(
                                    egui::vec2(SECTION, SECTION),
                                    egui::Layout::centered_and_justified(
                                        egui::Direction::LeftToRight,
                                    ),
                                    |ui| {
                                        let menu_resp = ui.menu_button("···", |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · {}",
                                                    peer.name, fp_short
                                                ))
                                                .role(Type::LabelMd)
                                                .color(p.on_surface_variant),
                                            );
                                            ui.separator();
                                            if ui.button("Reconnect / Ping now").clicked() {
                                                if !is_current {
                                                    switch_target = Some(peer.clone());
                                                }
                                                pending_ping = true;
                                                ui.close();
                                            }
                                            if ui.button("Browse shared folders").clicked() {
                                                if !is_current {
                                                    switch_target = Some(peer.clone());
                                                }
                                                pending_nav = Some((
                                                    NavTab::Files,
                                                    Some(FilesSubTab::PairedDevice),
                                                ));
                                                ui.close();
                                            }
                                            if ui.button("Permissions & details").clicked() {
                                                if !is_current {
                                                    switch_target = Some(peer.clone());
                                                }
                                                pending_nav = Some((NavTab::Devices, None));
                                                ui.close();
                                            }
                                            if ui.button("Rename").clicked() {
                                                self.rename_peer_modal =
                                                    Some((peer.clone(), peer.name.clone()));
                                                ui.close();
                                            }
                                            if ui.button("Copy fingerprint").clicked() {
                                                ctx.copy_text(fp_full.clone());
                                                ui.close();
                                            }
                                            if ui.button("Pair again / Add device").clicked() {
                                                self.tab = NavTab::Devices;
                                                self.adding_device = true;
                                                self.local_ifaces = net::local_interfaces();
                                                ui.close();
                                            }
                                            ui.separator();
                                            if ui
                                                .button(
                                                    RichText::new("Forget device").color(p.error),
                                                )
                                                .clicked()
                                            {
                                                self.confirm_forget_peer = Some(peer.clone());
                                                ui.close();
                                            }
                                        });
                                        if menu_resp.inner.is_some() {
                                            self.open_peer_menu_id = Some(pid.clone());
                                        } else if menu_open {
                                            self.open_peer_menu_id = None;
                                        }
                                    },
                                );
                            });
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
                        if let Some((nav, sub)) = pending_nav {
                            self.tab = nav;
                            if let Some(files_sub) = sub {
                                self.files_tab = files_sub;
                                self.maybe_fetch_phone_roots(ctx);
                            }
                        }
                        if pending_ping {
                            self.trigger_probe(ctx);
                        }

                        ui.add_space(MD);
                        if !collapsed && let Some(active) = &self.active_transfer {
                            egui::Frame::new()
                                .fill(p.surface_container_high)
                                .corner_radius(CornerRadius::same(R_CARD))
                                .inner_margin(Margin::same(MD as i8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&active.label)
                                                .role(Type::LabelMd)
                                                .color(p.on_surface),
                                        )
                                        .truncate(),
                                    );
                                    ui.add_space(XS);
                                    let frac = if active.total > 0 {
                                        (active.transferred as f32 / active.total as f32)
                                            .clamp(0.0, 1.0)
                                    } else {
                                        0.0
                                    };
                                    ui.add(egui::ProgressBar::new(frac).show_percentage());
                                    ui.add_space(XS);
                                    if components::secondary_button(ui, &p, "Cancel").clicked() {
                                        active.cancel.store(true, Ordering::Relaxed);
                                    }
                                });
                            ui.add_space(SM);
                        }
                    });
                ui.add_space((ui.available_height() - footer_height).max(0.));
                if !chat
                    && !collapsed
                    && let Some(peer) = &self.peer
                {
                    let (rect, resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 60.),
                        egui::Sense::click(),
                    );
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Device details")
                    });
                    let hover = transition(ctx, resp.id.with("device_status"), resp.hovered());
                    ui.painter().rect_filled(
                        rect,
                        R_CARD,
                        p.surface_container_low
                            .lerp_to_gamma(p.surface_container_high, hover),
                    );
                    let icon = rect.left_center() + egui::vec2(26., 0.);
                    paint_icon(
                        ui.painter(),
                        egui::Rect::from_center_size(icon, Vec2::splat(26.)),
                        IconKind::Devices,
                        p.on_surface,
                    );
                    let dot = icon + egui::vec2(6., 8.);
                    ui.painter().circle_filled(dot, 6., p.surface_container_low);
                    ui.painter().circle_filled(dot, 4., badge.dot);
                    let text = ui.painter().with_clip_rect(rect.shrink(XS));
                    let start = rect.left_center() + egui::vec2(48., 0.);
                    text.text(
                        start - egui::vec2(0., 10.),
                        egui::Align2::LEFT_CENTER,
                        &peer.name,
                        Type::TitleSm.font(),
                        p.on_surface,
                    );
                    text.text(
                        start + egui::vec2(0., 11.),
                        egui::Align2::LEFT_CENTER,
                        &badge.sidebar_sub,
                        Type::BodySm.font(),
                        p.on_surface_variant,
                    );
                    if resp.has_focus() {
                        ui.painter().rect_stroke(
                            rect,
                            R_CARD,
                            Stroke::new(FOCUS, p.primary),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let detail = self
                        .reachable_ip
                        .map(|ip| format!("{} · {ip}", badge.text))
                        .unwrap_or(badge.text);
                    if resp
                        .on_hover_text(detail)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.tab = NavTab::Devices;
                    }
                }
                self.render_nav_row(ui, ctx, NavTab::Settings, collapsed);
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
        let active = if self.tab == NavTab::Settings {
            self.navigation.background_tab()
        } else {
            self.tab
        };
        let selected = active == nav || (nav == NavTab::Devices && active == NavTab::Remote);

        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                selected,
                nav.label(),
            )
        });
        let id = ui.make_persistent_id(nav.label());
        let t = transition(ctx, id.with("selected"), selected);
        let hover = transition(ctx, id.with("hover"), response.hovered());
        let fg = p
            .on_surface_variant
            .lerp_to_gamma(p.on_surface, t.max(hover));
        let bg = p
            .on_surface
            .gamma_multiply(0.065 * hover.max(t) + 0.055 * t);
        ui.painter().rect(
            rect,
            CornerRadius::same(R_CHIP),
            bg,
            if response.has_focus() {
                Stroke::new(FOCUS, p.primary)
            } else {
                Stroke::NONE
            },
            egui::StrokeKind::Inside,
        );
        let icon_center = rect.left_center() + egui::vec2(XL, 0.0);
        let icon_rect = egui::Rect::from_center_size(icon_center, Vec2::splat(20.));
        theme::paint_icon(ui.painter(), icon_rect, nav.icon(), fg);
        if !collapsed {
            ui.painter().text(
                rect.left_center() + egui::vec2(48., 0.0),
                egui::Align2::LEFT_CENTER,
                nav.label(),
                if selected {
                    Type::TitleSm.font()
                } else {
                    Type::LabelLg.font()
                },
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
        width: f32,
        title: &str,
        dot: Option<Color32>,
        selected: bool,
        tag: Option<&str>,
        collapsed: bool,
    ) -> bool {
        let is_saved = tag.is_none();
        let p = self.palette;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, ROW), egui::Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, title)
        });
        let hover = transition(ui.ctx(), resp.id.with("chat"), resp.hovered());
        let bg = if selected {
            p.surface_container_low
        } else {
            p.on_surface.gamma_multiply(0.075 * hover)
        };
        if resp.has_focus() {
            ui.painter().rect_stroke(
                rect,
                R_CHIP,
                Stroke::new(FOCUS, p.primary),
                egui::StrokeKind::Outside,
            );
        }
        ui.painter()
            .rect_filled(rect, CornerRadius::same(R_CHIP), bg);

        let center = rect.left_center() + egui::vec2(XL, 0.);
        if is_saved {
            paint_icon(
                ui.painter(),
                egui::Rect::from_center_size(center, Vec2::splat(ICON)),
                IconKind::Bookmark,
                if selected {
                    p.primary
                } else {
                    p.on_surface_variant
                },
            );
        } else {
            let avatar = egui::Rect::from_center_size(center, Vec2::splat(32.));
            ui.painter()
                .rect_filled(avatar, R_CHIP, p.secondary_container);
            let initial = title
                .trim()
                .chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .to_string();
            ui.painter().with_clip_rect(avatar).text(
                center,
                egui::Align2::CENTER_CENTER,
                initial,
                Type::TitleSm.font(),
                p.on_secondary_container,
            );
            if let Some(color) = dot {
                let dot_center = center + egui::vec2(12., 12.);
                ui.painter()
                    .circle_filled(dot_center, 5., p.surface_container_lowest);
                ui.painter().circle_filled(dot_center, 3.5, color);
            }
        }
        let resp = if collapsed {
            resp.on_hover_text(match tag {
                Some(fp) => format!("{title} · {fp}"),
                None => title.to_owned(),
            })
        } else {
            let right_reserve = if tag.is_some() { 42.0 } else { SM };
            let text_clip =
                rect.with_max_x((rect.right() - right_reserve).max(rect.left() + SECTION));
            ui.painter().with_clip_rect(text_clip).text(
                rect.left_center() + egui::vec2(48., 0.0),
                egui::Align2::LEFT_CENTER,
                title,
                Type::LabelLg.font(),
                if selected { p.primary } else { p.on_surface },
            );
            if let Some(fp) = tag {
                ui.painter().text(
                    rect.right_center() - egui::vec2(SM, 0.0),
                    egui::Align2::RIGHT_CENTER,
                    fp,
                    Type::MonoSm.font(),
                    p.on_surface_variant,
                );
            }

            resp
        };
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
