use super::*;

impl MeldHopApp {
    pub(super) fn workspace_tools(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.spacing_mut().item_spacing.x = SM;
        if components::icon_button(
            ui,
            &p,
            theme::IconKind::Filter,
            self.show_timeline_filters,
            "Filter messages",
        )
        .clicked()
        {
            self.show_timeline_filters = !self.show_timeline_filters;
        }
        if components::icon_button(
            ui,
            &p,
            theme::IconKind::Search,
            self.workspace_search_open || !self.inbox_search.is_empty(),
            "Search conversation",
        )
        .clicked()
        {
            self.workspace_search_open = !self.workspace_search_open;
            if !self.workspace_search_open {
                self.inbox_search.clear();
            }
        }

        for (sub, lbl) in [
            (WorkspaceSubView::History, "History"),
            (WorkspaceSubView::Clipboard, "Clipboard"),
            (WorkspaceSubView::Chat, "Chat"),
        ] {
            if components::filter_pill(ui, &p, self.workspace_subview == sub, lbl).clicked() {
                self.workspace_subview = sub;
            }
        }
    }

    pub(super) fn render_workspace_body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        components::stream(ui, |ui| self.render_stream(ui, ctx));
    }

    fn render_stream(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let online = self.is_peer_online();
        let compact = ctx.viewport_rect().width() < COLLAPSE_AT;
        let reconnect = self.peer.is_some() && !self.saved_only && !online;
        if compact || reconnect || self.workspace_search_open || !self.inbox_search.is_empty() {
            components::header_bar_frame(&p).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if reconnect && components::soft_button(ui, &p, true, "Reconnect").clicked() {
                        self.error_banner.clear();
                        if self.listener_worker.is_none() {
                            self.ensure_listener(ctx);
                        } else {
                            self.trigger_probe(ctx);
                        }
                    }
                    if compact {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.workspace_tools(ui)
                        });
                    }
                });
                if self.workspace_search_open || !self.inbox_search.is_empty() {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.inbox_search)
                            .hint_text("Search conversation")
                            .desired_width(ui.available_width()),
                    );
                }
            });
        }
        // Collapsible category/direction filter bar
        if self.show_timeline_filters {
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(Margin::symmetric(XL as i8, SM as i8))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = SM;
                        for (flt, lbl) in [
                            (InboxFilter::All, "All"),
                            (InboxFilter::Files, "Files"),
                            (InboxFilter::Screenshots, "Screenshots"),
                            (InboxFilter::Photos, "Photos"),
                            (InboxFilter::Videos, "Videos"),
                            (InboxFilter::Documents, "Docs"),
                            (InboxFilter::NotesAndLinks, "Notes & Links"),
                            (InboxFilter::Clipboard, "Clipboard"),
                        ] {
                            if components::filter_pill(ui, &p, self.inbox_filter == flt, lbl)
                                .clicked()
                            {
                                self.inbox_filter = flt;
                            }
                        }
                        ui.add_space(SM);
                        for (dir, lbl) in [
                            (DirectionFilter::All, "Both ways"),
                            (DirectionFilter::Received, "Incoming"),
                            (DirectionFilter::Sent, "Outgoing"),
                        ] {
                            if components::filter_pill(ui, &p, self.direction_filter == dir, lbl)
                                .clicked()
                            {
                                self.direction_filter = dir;
                            }
                        }
                        if components::filter_pill(ui, &p, self.saved_only, "Saved").clicked() {
                            self.saved_only = !self.saved_only;
                        }
                    });
                });
        }

        if !self.error_banner.is_empty() {
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(Margin::symmetric(XL as i8, SM as i8))
                .show(ui, |ui| self.render_error_banner(ui));
        }

        match self.workspace_subview {
            WorkspaceSubView::Chat => self.render_chat_timeline(ui, ctx),
            WorkspaceSubView::Clipboard => self.render_workspace_clipboard(ui, ctx),
            WorkspaceSubView::History => self.render_transfer_history(ui, ctx),
        }
    }

    fn render_chat_timeline(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let query = self.inbox_search.trim().to_ascii_lowercase();
        let filtered: Vec<InboxItem> = self
            .inbox_items
            .iter()
            .filter(|item| {
                let cat = item.category();
                let cat_ok = match self.inbox_filter {
                    InboxFilter::All => true,
                    InboxFilter::Files => item.file.is_some() || item.kind == "file",
                    InboxFilter::Screenshots => cat == ItemCategory::Screenshot,
                    InboxFilter::Photos => cat == ItemCategory::Photo,
                    InboxFilter::Videos => cat == ItemCategory::Video,
                    InboxFilter::Documents => cat == ItemCategory::Document,
                    InboxFilter::NotesAndLinks => {
                        matches!(cat, ItemCategory::Link | ItemCategory::Note)
                    }
                    InboxFilter::Clipboard => cat == ItemCategory::Clipboard,
                };
                if !cat_ok {
                    return false;
                }
                let dir_ok = match self.direction_filter {
                    DirectionFilter::All => true,
                    DirectionFilter::Received => item.direction == "received",
                    DirectionFilter::Sent => item.direction == "sent",
                };
                if !dir_ok {
                    return false;
                }
                if self.saved_only
                    && !storage::item_flags(&self.db, item.id)
                        .map(|(_, s)| s)
                        .unwrap_or(false)
                {
                    return false;
                }
                if !query.is_empty() {
                    let hay = format!(
                        "{} {} {}",
                        item.title.to_ascii_lowercase(),
                        item.sender.to_ascii_lowercase(),
                        cat.label().to_ascii_lowercase()
                    );
                    if !hay.contains(&query) {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();

        // Pinned items banner (if any pinned message matches filter)
        let pinned_items: Vec<&InboxItem> = filtered
            .iter()
            .filter(|item| {
                storage::item_flags(&self.db, item.id)
                    .map(|(pin, _)| pin)
                    .unwrap_or(false)
            })
            .collect();
        if let Some(first_pin) = pinned_items.first() {
            egui::Frame::new()
                .fill(p.surface_container)
                .inner_margin(Margin::symmetric(XL as i8, SM as i8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(LG, LG), egui::Sense::hover());
                        theme::paint_icon(ui.painter(), r, theme::IconKind::Pin, p.primary);
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "Pinned ({}): {}",
                                    pinned_items.len(),
                                    first_pin.title
                                ))
                                .role(Type::BodySm)
                                .color(p.primary),
                            )
                            .truncate(),
                        );
                    });
                });
        }

        // Chronological order (oldest top, newest bottom near composer)
        let chronological: Vec<InboxItem> = filtered.into_iter().rev().collect();
        let today = self.today_local_date();

        let area_resp = egui::Frame::new()
            .fill(p.surface)
            .inner_margin(Margin::symmetric(XL as i8, MD as i8))
            .show(ui, |ui| {
                let scroll = egui::ScrollArea::vertical()
                    .id_salt("workspace_chat_scroll")
                    .auto_shrink([false, false])
                    .stick_to_bottom(true);
                let out = scroll.show(ui, |ui| {
                    if self.scroll_to_latest_requested {
                        ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                        self.scroll_to_latest_requested = false;
                    }
                    if chronological.is_empty() {
                        ui.add_space(TOP_BAR);
                        ui.vertical_centered(|ui| {
                            if self.peer.is_none() {
                                ui.label(
                                    RichText::new("Connect a device to start sharing")
                                        .role(Type::TitleMd)
                                        .color(p.on_surface),
                                );
                                ui.add_space(SM);
                                ui.label(
                                    RichText::new(
                                        "Pair your phone once under Devices to send files, photos, links, and clipboard items offline.",
                                    )
                                    .role(Type::BodyMd)
                                    .color(p.on_surface_variant),
                                );
                                ui.add_space(MD);
                                if components::primary_button(ui, &p, true, "+ Add device")
                                    .clicked()
                                {
                                    self.tab = NavTab::Devices;
                                    self.adding_device = true;
                                    self.local_ifaces = net::local_interfaces();
                                }
                            } else {
                                ui.label(
                                    RichText::new(if self.saved_only {
                                        "No saved messages yet"
                                    } else if self.inbox_items.is_empty(){
                                        "No messages yet"
                                    } else {
                                        "No messages match"
                                    })
                                    .role(Type::TitleMd)
                                    .color(p.on_surface),
                                );
                                ui.add_space(XS);
                                ui.label(
                                    RichText::new(
                                        "Drop files onto this window or compose a note below.",
                                    )
                                    .role(Type::BodySm)
                                    .color(p.on_surface_variant),
                                );
                            }
                        });
                        return;
                    }

                    let mut last_date = String::new();
                    let mut prev_dir = String::new();
                    for item in &chronological {
                        let date_part = item.arrived.split(' ').next().unwrap_or("");
                        if !date_part.is_empty() && date_part != last_date {
                            ui.add_space(if last_date.is_empty() { XS } else { MD });
                            ui.vertical_centered(|ui| {
                                let label = if !today.is_empty() && date_part == today {
                                    "Today".to_string()
                                } else {
                                    date_part.to_string()
                                };
                                components::pill_badge(
                                    ui,
                                    &label,
                                    p.surface_container_high,
                                    p.on_surface_variant,
                                    None,
                                );
                            });
                            ui.add_space(SM);
                            last_date = date_part.to_string();
                            prev_dir.clear();
                        } else if !prev_dir.is_empty() {
                            // Group consecutive same-direction items tightly
                            ui.add_space(if prev_dir == item.direction { XS } else { MD });
                        }
                        prev_dir = item.direction.clone();
                        self.render_chat_bubble(ui, ctx, item);
                    }
                    ui.add_space(SM);
                });
                let near_bottom = out.state.offset.y + out.inner_rect.height() + RAIL
                    >= out.content_size.y;
                (!chronological.is_empty() && !near_bottom, out.inner_rect)
            })
            .inner;

        // Floating scroll-to-latest pill when scrolled up
        if area_resp.0 {
            let btn_pos = egui::pos2(
                area_resp.1.right() - (ROW * 2. + XL),
                area_resp.1.bottom() - ROW,
            );
            egui::Area::new(egui::Id::new("scroll_latest_fab"))
                .fixed_pos(btn_pos)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    if components::soft_button(ui, &p, true, "↓ Latest").clicked() {
                        self.scroll_to_latest_requested = true;
                    }
                });
        }
    }

    fn render_chat_bubble(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, item: &InboxItem) {
        let p = self.palette;
        let outgoing = item.direction == "sent";
        let cat = item.category();
        let avail_w = ui.available_width();
        let limit = (avail_w * 0.76).min(BUBBLE_WIDTH);
        let max_bubble_w = if outgoing
            && !item.is_sending()
            && !item.is_failed()
            && item.title.len() < BUBBLE_WIDTH as usize
        {
            let (font, inset) = if item.file.is_some() {
                (Type::TitleSm, RAIL)
            } else {
                (Type::BodyMd, XS)
            };
            let text_width = ui
                .painter()
                .layout_no_wrap(item.title.clone(), font.font(), p.on_surface)
                .size()
                .x;
            (text_width + inset).max(BUBBLE_MIN).min(limit)
        } else {
            limit
        };
        let fill = if outgoing {
            p.primary_container
        } else if item.file.is_some() {
            p.surface_container
        } else {
            p.surface_container_low
        };
        let body = if outgoing {
            p.on_primary_container
        } else {
            p.on_surface
        };
        let meta = if outgoing {
            p.on_primary_container
        } else {
            p.on_surface_variant
        };
        let link = if outgoing {
            p.on_primary_container
        } else {
            p.primary
        };
        let is_img = matches!(cat, ItemCategory::Screenshot | ItemCategory::Photo);
        let thumb = item
            .file
            .as_deref()
            .filter(|_| is_img)
            .and_then(|path| self.thumbnail_for(ctx, item.id, path, cat.clone()));

        let align_layout = if outgoing {
            egui::Layout::right_to_left(egui::Align::Min)
        } else {
            egui::Layout::left_to_right(egui::Align::Min)
        };

        ui.allocate_ui_with_layout(egui::vec2(avail_w, 0.), align_layout, |ui| {
            let frame_resp = egui::Frame::new()
                .fill(fill)
                .corner_radius(CornerRadius::same(R_CARD))
                .inner_margin(Margin::symmetric(MD as i8, SM as i8))
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(max_bubble_w, 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_max_width(max_bubble_w);

                            // Image preview thumbnail
                            if let Some(tex) = thumb {
                                let orig = tex.size_vec2();
                                let scale = (PREVIEW_WIDTH.min(max_bubble_w) / orig.x.max(1.0))
                                    .min(THUMB_HEIGHT / orig.y.max(1.0))
                                    .min(1.0);
                                let sz = orig * scale;
                                let img_resp = ui.add(
                                    egui::Image::new((tex.id(), sz))
                                        .corner_radius(CornerRadius::same(R_CHIP))
                                        .sense(egui::Sense::click()),
                                );
                                if img_resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                    && let Some(path) = &item.file
                                {
                                    self.open_preview_modal(ctx, item, path);
                                }
                                ui.add_space(XS);
                            }

                            // Body content: attachment tile / link / reply quote / note
                            if let Some(path) = &item.file {
                                ui.horizontal_wrapped(|ui| {
                                    let tag = components::file_type_tag(&item.title, &item.kind);
                                    components::pill_badge(ui, tag, p.surface, p.primary, None);
                                    ui.vertical(|ui| {
                                        let name_resp = ui.add(
                                            egui::Label::new(
                                                RichText::new(&item.title)
                                                    .role(Type::TitleSm)
                                                    .color(body),
                                            )
                                            .sense(egui::Sense::click()),
                                        );
                                        if name_resp
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                            && path.exists()
                                        {
                                            if is_img {
                                                self.open_preview_modal(ctx, item, path);
                                            } else if let Err(e) = storage::open_local_file(path) {
                                                self.error_banner = e.to_string();
                                            }
                                        }
                                        if let Some(sz) = item.size_bytes {
                                            ui.label(
                                                RichText::new(format_bytes(sz.max(0) as u64))
                                                    .role(Type::BodySm)
                                                    .color(meta),
                                            );
                                        }
                                    });
                                });
                            } else if cat == ItemCategory::Link {
                                if let Some(url) = item.link_url() {
                                    if ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(&item.title)
                                                    .role(Type::BodyMd)
                                                    .color(link)
                                                    .underline(),
                                            )
                                            .wrap()
                                            .sense(egui::Sense::click()),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                        && let Err(e) = storage::open_validated_url(url)
                                    {
                                        self.error_banner = e.to_string();
                                    }
                                } else {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&item.title)
                                                .role(Type::BodyMd)
                                                .color(body),
                                        )
                                        .wrap(),
                                    );
                                }
                            } else {
                                // Support reply quotes cleanly (`> quoted line`)
                                let mut lines = item.title.lines();
                                if let Some(first) = lines.next()
                                    && first.starts_with("> ")
                                {
                                    egui::Frame::new()
                                        .fill(p.surface)
                                        .corner_radius(CornerRadius::same(R_SM))
                                        .inner_margin(Margin::symmetric(SM as i8, XS as i8))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(first.trim_start_matches("> "))
                                                    .role(Type::BodySm)
                                                    .color(p.on_surface_variant),
                                            );
                                        });
                                    ui.add_space(XS);
                                    let rest: Vec<&str> = lines.collect();
                                    if !rest.is_empty() {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(rest.join("\n"))
                                                    .role(Type::BodyMd)
                                                    .color(body),
                                            )
                                            .wrap(),
                                        );
                                    }
                                } else {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&item.title)
                                                .role(Type::BodyMd)
                                                .color(body),
                                        )
                                        .wrap(),
                                    );
                                }
                            }

                            // Active transfer progress bar when in-flight
                            if let Some(flight) = self.in_flight_items.get(&item.id) {
                                ui.add_space(XS);
                                let frac = if flight.total > 0 {
                                    (flight.transferred as f32 / flight.total as f32)
                                        .clamp(0.0, 1.0)
                                } else {
                                    0.0
                                };
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::ProgressBar::new(frac).desired_width(PROGRESS_WIDTH),
                                    );
                                    if components::secondary_button(ui, &p, "Cancel").clicked() {
                                        flight.cancel.store(true, Ordering::Relaxed);
                                    }
                                });
                            }

                            // Keep the receipt visible even with a long timestamp or retry action.
                            ui.add_space(XS);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = SM;
                                let short_time = components::format_time_short(&item.arrived);
                                ui.label(RichText::new(short_time).role(Type::BodySm).color(meta));
                                if item.kind == "clipboard" {
                                    ui.label(
                                        RichText::new("Clipboard").role(Type::BodySm).color(link),
                                    );
                                }
                                if outgoing {
                                    let (status_txt, status_col) =
                                        if item.is_awaiting_confirmation() {
                                            ("Verifying receipt…", link)
                                        } else {
                                            match item.receipt.as_str() {
                                                "delivered" | "confirmed" => ("Delivered", meta),
                                                "sending" => ("Sending…", link),
                                                "queued" => ("Queued", meta),
                                                _ => ("Failed", meta),
                                            }
                                        };
                                    if item.is_failed() {
                                        components::pill_badge(
                                            ui,
                                            status_txt,
                                            p.error_container,
                                            p.on_error_container,
                                            None,
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new(status_txt)
                                                .role(Type::LabelSm)
                                                .color(status_col),
                                        );
                                    }
                                    if item.is_failed()
                                        && components::soft_button(ui, &p, true, "Retry").clicked()
                                    {
                                        self.retry_failed_item(ctx, item);
                                    }
                                }
                                let copy_target = CopyFeedbackTarget::Timeline(item.id);
                                if self.is_copied_recently(&copy_target) {
                                    ui.label(
                                        RichText::new("Copied").role(Type::BodySm).color(meta),
                                    );
                                }
                            });
                        },
                    );
                });
            let bubble_resp_rect = frame_resp.response.rect;

            // Context menu on right click
            frame_resp.response.context_menu(|ui| {
                self.render_bubble_context_actions(ui, ctx, item);
            });

            // Keep the action trigger alive while hovered OR while its popup menu is open.
            let menu_open = self.open_msg_menu_id == Some(item.id);
            let hovered_zone = frame_resp.response.hovered()
                || ui.rect_contains_pointer(bubble_resp_rect.expand2(egui::vec2(RAIL, XS)));
            ui.add_space(XS);
            ui.allocate_ui_with_layout(
                egui::vec2(SECTION, SECTION),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    if (hovered_zone || menu_open || self.accessibility.always_show_actions)
                        && !item.is_sending()
                    {
                        let menu_resp = ui.menu_button("···", |ui| {
                            self.render_bubble_context_actions(ui, ctx, item);
                        });
                        if menu_resp.inner.is_some() {
                            self.open_msg_menu_id = Some(item.id);
                        } else if menu_open {
                            self.open_msg_menu_id = None;
                        }
                    }
                },
            );
        });
    }

    fn render_bubble_context_actions(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        item: &InboxItem,
    ) {
        let (pinned, saved) = storage::item_flags(&self.db, item.id).unwrap_or_default();
        if ui.button("Reply").clicked() {
            self.reply_quote = Some(item.title.chars().take(140).collect());
            ui.close();
        }
        if item.file.is_none() && ui.button("Copy").clicked() {
            let text = item
                .link_url()
                .map(str::to_string)
                .unwrap_or_else(|| item.title.clone());
            self.copy_text_with_feedback(ctx, text, CopyFeedbackTarget::Timeline(item.id));
            ui.close();
        }
        if let Some(path) = &item.file
            && path.exists()
        {
            if ui.button("Open file").clicked() {
                if let Err(e) = storage::open_local_file(path) {
                    self.error_banner = e.to_string();
                }
                ui.close();
            }
            if ui.button("Show in folder").clicked() {
                if let Err(e) = storage::reveal_local_file(path) {
                    self.error_banner = e.to_string();
                }
                ui.close();
            }
            if ui.button("Share Wi-Fi link…").clicked() {
                self.open_lan_share_picker(path.clone());
                ui.close();
            }
        }
        if item.receipt == "queued" && ui.button("Cancel queued send").clicked() {
            let _ = storage::update_inbox_receipt(
                &self.db,
                item.id,
                "failed",
                Some("Cancelled before sending"),
            );
            if let Ok(items) = storage::list_inbox(&self.db) {
                self.inbox_items = items;
            }
            ui.close();
        }
        if ui.button(if pinned { "Unpin" } else { "Pin" }).clicked() {
            if let Ok(items) = storage::mark_item(&self.db, item.id, !pinned, saved, false)
                .and_then(|_| storage::list_inbox(&self.db))
            {
                self.inbox_items = items;
            }
            ui.close();
        }
        if ui
            .button(if saved { "Remove from saved" } else { "Save" })
            .clicked()
        {
            if let Ok(items) = storage::mark_item(&self.db, item.id, pinned, !saved, false)
                .and_then(|_| storage::list_inbox(&self.db))
            {
                self.inbox_items = items;
            }
            ui.close();
        }
        if self.in_flight_items.is_empty() && self.active_transfer.is_none() {
            ui.menu_button("Forward to…", |ui| {
                for peer in self.peers.clone() {
                    if ui
                        .button(format!(
                            "{} · {}",
                            peer.name,
                            &trusted::peer_fingerprint(&peer)[..4]
                        ))
                        .clicked()
                    {
                        if let Err(e) = storage::save_credential("phone", &peer) {
                            self.error_banner = e.to_string();
                            return;
                        }
                        self.reload_workspace(ctx);
                        if self
                            .peer
                            .as_ref()
                            .is_some_and(|p| p.certificate == peer.certificate)
                        {
                            if let Some(path) = &item.file {
                                self.queue_paths(std::slice::from_ref(path));
                            } else {
                                self.compose_text = item.title.clone();
                            }
                        }
                        ui.close();
                    }
                }
            });
        }
        if ui.button("Delete from this timeline").clicked() {
            if let Ok(items) = storage::mark_item(&self.db, item.id, false, false, true)
                .and_then(|_| storage::list_inbox(&self.db))
            {
                self.inbox_items = items;
            }
            ui.close();
        }
    }

    fn render_workspace_clipboard(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        egui::Frame::new()
            .fill(p.surface)
            .inner_margin(Margin::same(XL as i8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    components::section_heading(
                        ui,
                        &p,
                        "Clipboard history",
                        Some("Unpinned items expire after 7 days. Clearing this list keeps shared messages in chat."),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if components::primary_button(
                            ui,
                            &p,
                            self.peer.is_some(),
                            "Share clipboard",
                        )
                        .clicked()
                        {
                            self.open_clipboard_modal();
                        }
                        if components::secondary_button(ui, &p, "Clear").clicked() {
                            match storage::change_clipboard(&self.db, None) {
                                Ok(v) => self.clipboard_entries = v,
                                Err(e) => self.error_banner = e.to_string(),
                            }
                        }
                    });
                });
                ui.add_space(MD);
                egui::ScrollArea::vertical()
                    .id_salt("ws_clip_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.clipboard_entries.is_empty() {
                            ui.label(
                                RichText::new("No clipboard items sent or received yet.")
                                    .role(Type::BodyMd)
                                    .color(p.on_surface_variant),
                            );
                            return;
                        }
                        for (idx, entry) in self.clipboard_entries.clone().into_iter().enumerate() {
                            components::surface_card(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&entry.text)
                                            .role(Type::BodyMd)
                                            .color(p.on_surface),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(XS);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {}",
                                            if entry.direction == "sent" {
                                                format!("To {}", entry.peer_name)
                                            } else {
                                                format!("From {}", entry.peer_name)
                                            },
                                            components::format_time_short(&entry.created_at)
                                        ))
                                        .role(Type::BodySm)
                                        .color(p.on_surface_variant),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let target = CopyFeedbackTarget::Clipboard(idx);
                                            if components::soft_button(
                                                ui,
                                                &p,
                                                self.peer.is_some(),
                                                "Send",
                                            )
                                            .clicked()
                                            {
                                                if let Some(ref img_path) = entry.file_path {
                                                    let path = PathBuf::from(img_path);
                                                    if let Ok(sha) =
                                                        meldhop_transfer::sha256_file_hex(&path)
                                                        && let Ok(meta) = std::fs::metadata(&path)
                                                    {
                                                        let name = path
                                                            .file_name()
                                                            .and_then(|s| s.to_str())
                                                            .unwrap_or("Clipboard.png")
                                                            .to_string();
                                                        self.send_clipboard_image(
                                                            ctx,
                                                            path,
                                                            name,
                                                            meta.len(),
                                                            sha,
                                                        );
                                                    }
                                                } else {
                                                    self.send_share_item(
                                                        ctx,
                                                        Share::Clipboard {
                                                            text: entry.text.clone(),
                                                        },
                                                        None,
                                                    );
                                                }
                                            }
                                            if components::secondary_button(
                                                ui,
                                                &p,
                                                if entry.pinned { "Unpin" } else { "Pin" },
                                            )
                                            .clicked()
                                            {
                                                match storage::change_clipboard(
                                                    &self.db,
                                                    Some(entry.id),
                                                ) {
                                                    Ok(v) => self.clipboard_entries = v,
                                                    Err(e) => self.error_banner = e.to_string(),
                                                }
                                            }
                                            if components::secondary_button(ui, &p, "Copy")
                                                .clicked()
                                            {
                                                self.copy_text_with_feedback(
                                                    ctx,
                                                    entry.text.clone(),
                                                    target.clone(),
                                                );
                                            }
                                            if self.is_copied_recently(&target) {
                                                ui.label(
                                                    RichText::new("Copied")
                                                        .role(Type::BodySm)
                                                        .color(p.primary),
                                                );
                                            }
                                        },
                                    );
                                });
                            });
                            ui.add_space(SM);
                        }
                    });
            });
    }

    fn render_transfer_history(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let query = self.inbox_search.trim().to_ascii_lowercase();
        egui::Frame::new()
            .fill(p.surface)
            .inner_margin(Margin::same(XL as i8))
            .show(ui, |ui| {
                components::section_heading(
                    ui,
                    &p,
                    "Transfer history",
                    Some("All verified receipts, queued sends, and local attachments."),
                );
                ui.add_space(MD);
                egui::ScrollArea::vertical()
                    .id_salt("ws_history_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let items: Vec<InboxItem> = self
                            .inbox_items
                            .iter()
                            .filter(|i| {
                                query.is_empty()
                                    || i.title.to_ascii_lowercase().contains(&query)
                                    || i.sender.to_ascii_lowercase().contains(&query)
                            })
                            .cloned()
                            .collect();
                        if items.is_empty() {
                            ui.label(
                                RichText::new("No transfers recorded yet.")
                                    .role(Type::BodyMd)
                                    .color(p.on_surface_variant),
                            );
                            return;
                        }
                        for item in items {
                            components::surface_card(&p)
                                .inner_margin(Margin::symmetric(MD as i8, SM as i8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let dir = if item.direction == "sent" {
                                            "↑"
                                        } else {
                                            "↓"
                                        };
                                        ui.label(
                                            RichText::new(dir).role(Type::TitleSm).color(p.primary),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&item.title)
                                                    .role(Type::TitleSm)
                                                    .color(p.on_surface),
                                            )
                                            .truncate(),
                                        );
                                        if let Some(sz) = item.size_bytes {
                                            ui.label(
                                                RichText::new(format_bytes(sz.max(0) as u64))
                                                    .role(Type::BodySm)
                                                    .color(p.on_surface_variant),
                                            );
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if item.direction == "sent"
                                                    && item.is_failed()
                                                    && components::soft_button(
                                                        ui, &p, true, "Retry",
                                                    )
                                                    .clicked()
                                                {
                                                    self.retry_failed_item(ctx, &item);
                                                }
                                                let (fg, bg) = match item.receipt.as_str() {
                                                    "delivered" | "confirmed" => {
                                                        (p.on_surface, p.surface_container)
                                                    }
                                                    "queued" | "sending" => {
                                                        (p.warning, p.on_warning)
                                                    }
                                                    _ => (p.on_error_container, p.error_container),
                                                };
                                                components::pill_badge(
                                                    ui,
                                                    item.delivery_status_label(),
                                                    bg,
                                                    fg,
                                                    None,
                                                );
                                                ui.label(
                                                    RichText::new(components::format_time_short(
                                                        &item.arrived,
                                                    ))
                                                    .role(Type::BodySm)
                                                    .color(p.on_surface_variant),
                                                );
                                            },
                                        );
                                    });
                                });
                            ui.add_space(XS);
                        }
                    });
            });
    }
}
