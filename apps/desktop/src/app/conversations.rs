use super::*;

pub(super) fn title_bar(ctx: &egui::Context, p: Palette, mut app: Option<&mut MeldHopApp>) {
    use egui::ViewportCommand;
    let narrow = ctx.viewport_rect().width() < COLLAPSE_AT;
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if !maximized && let Some(pos) = ctx.pointer_hover_pos() {
        use egui::{CursorIcon as C, ResizeDirection as D};
        let r = ctx.viewport_rect().shrink(XS);
        let edge = match (
            pos.x < r.left(),
            pos.x > r.right(),
            pos.y < r.top(),
            pos.y > r.bottom(),
        ) {
            (true, _, true, _) => Some((D::NorthWest, C::ResizeNwSe)),
            (_, true, true, _) => Some((D::NorthEast, C::ResizeNeSw)),
            (true, _, _, true) => Some((D::SouthWest, C::ResizeNeSw)),
            (_, true, _, true) => Some((D::SouthEast, C::ResizeNwSe)),
            (true, _, _, _) => Some((D::West, C::ResizeHorizontal)),
            (_, true, _, _) => Some((D::East, C::ResizeHorizontal)),
            (_, _, true, _) => Some((D::North, C::ResizeVertical)),
            (_, _, _, true) => Some((D::South, C::ResizeVertical)),
            _ => None,
        };
        if let Some((dir, cursor)) = edge {
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
            }
        }
    }
    egui::TopBottomPanel::top("title_bar")
        .show_separator_line(false)
        .exact_height(TOP_BAR)
        .frame(
            egui::Frame::new()
                .fill(p.surface_container_lowest)
                .inner_margin(Margin::symmetric(MD as i8, 0)),
        )
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                if let Some(app) = app.as_deref_mut() {
                    let collapsed = app.sidebar_collapsed || narrow;
                    let (kind, hint) = if collapsed {
                        (IconKind::ChevronRight, "Expand sidebar")
                    } else {
                        (IconKind::ChevronLeft, "Collapse sidebar")
                    };
                    if ui
                        .add_enabled_ui(!narrow, |ui| {
                            components::icon_button(ui, &p, kind, false, hint)
                        })
                        .inner
                        .clicked()
                    {
                        app.sidebar_collapsed = !collapsed;
                    }
                }
                let (mark, _) = ui.allocate_exact_size(Vec2::splat(XL), egui::Sense::hover());
                paint_brand_mark(ui.painter(), mark);
                ui.label(RichText::new("MeldHop").role(Type::TitleMd));
                let tools = app.as_ref().is_some_and(|a| a.tab == NavTab::Workspace) && !narrow;
                let width = ui.available_width()
                    - 3. * (SECTION + SM)
                    - if tools { TOOLBAR + SM } else { 0. };
                let (rect, drag) = ui.allocate_exact_size(
                    egui::vec2(width.max(0.), TOP_BAR),
                    egui::Sense::click_and_drag(),
                );
                if drag.double_clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                } else if drag.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                if let Some(app) = app {
                    let badge = app.status_badge();
                    let name = if app.tab == NavTab::Devices && app.adding_device {
                        "Pair a new device"
                    } else if app.tab == NavTab::Workspace && app.saved_only {
                        "Saved messages"
                    } else if app.peer.is_some() {
                        app.peer_label()
                    } else {
                        app.tab.label()
                    };
                    let painter = ui.painter().with_clip_rect(rect.shrink(SM));
                    let start = rect.left_center() + egui::vec2(XL, 0.);
                    let title = painter.text(
                        start,
                        egui::Align2::LEFT_CENTER,
                        name,
                        Type::TitleMd.font(),
                        p.on_surface,
                    );
                    if app.peer.is_some() && !(app.tab == NavTab::Workspace && app.saved_only) {
                        let pos = title.right_center() + egui::vec2(LG, 0.);
                        if app.is_peer_online() {
                            painter.circle_filled(pos, XS, p.success);
                        } else if app.accessibility.status_labels_and_shapes {
                            painter.circle_stroke(pos, XS, Stroke::new(1.5_f32, p.outline));
                        } else {
                            painter.circle_filled(pos, XS, p.outline);
                        }
                        let label = painter.text(
                            pos + egui::vec2(MD, 0.),
                            egui::Align2::LEFT_CENTER,
                            &badge.text,
                            Type::LabelMd.font(),
                            p.on_surface_variant,
                        );
                        if !narrow && let Some(ip) = app.reachable_ip {
                            painter.text(
                                label.right_center() + egui::vec2(LG, 0.),
                                egui::Align2::LEFT_CENTER,
                                ip,
                                Type::MonoSm.font(),
                                p.on_surface_variant,
                            );
                        }
                    }
                    if tools {
                        ui.allocate_ui_with_layout(
                            egui::vec2(TOOLBAR, SECTION),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| app.workspace_tools(ui),
                        );
                    }
                }
                for (label, tip, cmd) in [
                    ("−", "Minimize", ViewportCommand::Minimized(true)),
                    (
                        if maximized { "❐" } else { "□" },
                        if maximized { "Restore" } else { "Maximize" },
                        ViewportCommand::Maximized(!maximized),
                    ),
                    ("×", "Close", ViewportCommand::Close),
                ] {
                    if ui
                        .add_sized(
                            Vec2::splat(SECTION),
                            egui::Button::new(RichText::new(label).role(Type::HeadlineMd))
                                .frame(false),
                        )
                        .on_hover_text(tip)
                        .clicked()
                    {
                        ctx.send_viewport_cmd(cmd);
                    }
                }
            });
        });
}

impl MeldHopApp {
    pub(super) fn render_sidebar(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let auto_narrow = ctx.viewport_rect().width() < COLLAPSE_AT;
        let collapsed = self.sidebar_collapsed || auto_narrow;
        let sidebar_w = if collapsed { RAIL } else { SIDEBAR };
        let badge = self.status_badge();

        egui::SidePanel::left("sidebar_rail")
            .show_separator_line(false)
            .resizable(false)
            .exact_width(sidebar_w)
            .frame(
                egui::Frame::new()
                    .fill(p.surface_container_lowest)
                    .inner_margin(Margin::same(MD as i8)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("sidebar_content")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        // Primary 4 destinations
                        for nav in [
                            NavTab::Workspace,
                            NavTab::Files,
                            NavTab::Devices,
                            NavTab::Settings,
                        ] {
                            self.render_nav_row(ui, ctx, nav, collapsed);
                            ui.add_space(XS);
                        }

                        // Integrated Conversations list when sidebar is expanded
                        if !collapsed {
                            ui.add_space(MD);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Peers")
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
                            let mut pending_nav: Option<(NavTab, Option<FilesSubTab>)> = None;
                            let mut pending_ping = false;
                            for peer in peers_list {
                                let is_current = self
                                    .peer
                                    .as_ref()
                                    .is_some_and(|cur| cur.certificate == peer.certificate);
                                let is_selected =
                                    self.tab == NavTab::Workspace && !self.saved_only && is_current;
                                let dot_color = if is_current && self.is_peer_online() {
                                    Some(p.success)
                                } else {
                                    Some(p.on_surface_variant)
                                };
                                let fp_full = trusted::peer_fingerprint(&peer);
                                let fp_short = &fp_full[..4.min(fp_full.len())];
                                let pid = trusted::peer_id(&peer);
                                let menu_open =
                                    self.open_peer_menu_id.as_deref() == Some(pid.as_str());
                                let mut clicked = false;
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = XS;
                                    let row_w = (ui.available_width() - SECTION - XS).max(SECTION);
                                    clicked = self.render_chat_entry_sized(
                                        ui,
                                        row_w,
                                        &peer.name,
                                        dot_color,
                                        is_selected,
                                        false,
                                        Some(fp_short),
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
                                                        RichText::new("Forget device")
                                                            .color(p.error),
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
                                if self.active_transfer.is_some()
                                    || !self.in_flight_items.is_empty()
                                {
                                    self.error_banner =
                                "Finish or cancel the current transfer before switching chats."
                                    .into();
                                } else if let Err(e) =
                                    storage::save_credential("phone", &target_peer)
                                {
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
                        }

                        // Bottom footer: active transfer card + device status
                        let footer_h = if collapsed {
                            TOP_BAR
                        } else if self.active_transfer.is_some() {
                            TILE
                        } else if self.peer.is_some() {
                            INPUT_MIN
                        } else {
                            TOP_BAR
                        };
                        let spacer = (ui
                            .available_height()
                            .min(ui.clip_rect().height() - ui.min_rect().height())
                            - footer_h)
                            .max(MD);
                        ui.add_space(spacer);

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

                        if !collapsed && let Some(peer) = &self.peer {
                            egui::Frame::new()
                                .fill(p.surface_container_high)
                                .corner_radius(CornerRadius::same(R_CARD))
                                .inner_margin(Margin::symmetric(MD as i8, SM as i8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let (dot_r, _) = ui.allocate_exact_size(
                                            egui::vec2(SM, LG),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().circle_filled(dot_r.center(), 3.5, badge.dot);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&peer.name)
                                                    .role(Type::LabelMd)
                                                    .color(p.on_surface),
                                            )
                                            .truncate(),
                                        );
                                    });
                                    ui.label(
                                        RichText::new(&badge.sidebar_sub)
                                            .role(Type::BodySm)
                                            .color(p.on_surface_variant),
                                    );
                                });
                            ui.add_space(SM);
                        }
                    });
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
        let selected = self.tab == nav || (nav == NavTab::Devices && self.tab == NavTab::Remote);

        let fg = if selected {
            p.on_primary_container
        } else {
            p.on_surface
        };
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
        let t = ctx.animate_bool_with_time_and_easing(
            response.id,
            selected,
            CHANGE,
            egui::emath::easing::quadratic_out,
        );
        let fill = if selected {
            p.primary_container
        } else {
            p.surface_container_lowest
                .lerp_to_gamma(p.surface_container_high, t)
        };
        let bg = if response.hovered() && !selected {
            p.surface_container_high
        } else {
            fill
        };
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
        let icon_center = if collapsed {
            rect.center()
        } else {
            rect.left_center() + egui::vec2(ICON, 0.0)
        };
        let icon_rect = egui::Rect::from_center_size(icon_center, egui::vec2(ICON, ICON));
        theme::paint_icon(ui.painter(), icon_rect, nav.icon(), fg);
        if !collapsed {
            ui.painter().text(
                rect.left_center() + egui::vec2(ROW, 0.0),
                egui::Align2::LEFT_CENTER,
                nav.label(),
                Type::LabelLg.font(),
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
        let width = ui.available_width();
        self.render_chat_entry_sized(ui, width, title, dot, selected, is_saved, tag)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_chat_entry_sized(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
        title: &str,
        dot: Option<Color32>,
        selected: bool,
        is_saved: bool,
        tag: Option<&str>,
    ) -> bool {
        let p = self.palette;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, SECTION), egui::Sense::click());
        let bg = if selected {
            p.surface_container
        } else if resp.hovered() {
            p.surface_container_high
        } else {
            CLEAR
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(R_CHIP), bg);

        let left_icon_rect = egui::Rect::from_center_size(
            rect.left_center() + egui::vec2(LG, 0.0),
            egui::vec2(LG, LG),
        );
        if is_saved {
            theme::paint_icon(
                ui.painter(),
                left_icon_rect,
                theme::IconKind::Bookmark,
                if selected {
                    p.primary
                } else {
                    p.on_surface_variant
                },
            );
        } else if let Some(d) = dot {
            ui.painter().circle_filled(left_icon_rect.center(), XS, d);
        }

        let right_reserve = if tag.is_some() { 42.0 } else { SM };
        let text_clip = rect.with_max_x((rect.right() - right_reserve).max(rect.left() + SECTION));
        ui.painter().with_clip_rect(text_clip).text(
            rect.left_center() + egui::vec2(SECTION, 0.0),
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
