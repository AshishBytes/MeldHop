use super::*;

impl MeldHopApp {
    pub(super) fn render_workspace_body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let badge = self.status_badge();
        let online = self.is_peer_online();

        // Compact Workspace Header (52px)
        components::header_bar_frame(&p).show(ui, |ui| {
            ui.set_min_height(34.0);
            ui.horizontal(|ui| {
                // Active conversation title + status pill
                let title = if self.saved_only {
                    "Saved messages".to_string()
                } else {
                    self.peer
                        .as_ref()
                        .map(|peer| peer.name.clone())
                        .unwrap_or_else(|| "Workspace".into())
                };
                ui.label(
                    RichText::new(title)
                        .size(16.0)
                        .color(p.text_primary)
                        .family(semibold())
                        .strong(),
                );
                if self.peer.is_some() && !self.saved_only {
                    components::pill_badge(
                        ui,
                        &badge.text,
                        badge.bg,
                        badge.border,
                        badge.text_color,
                        Some(badge.dot),
                    );
                    if !online && components::soft_button(ui, &p, true, "Reconnect").clicked() {
                        self.error_banner.clear();
                        if self.listener_worker.is_none() {
                            self.ensure_listener(ctx);
                        } else {
                            self.trigger_probe(ctx);
                        }
                    }
                }

                // Right actions: Subview tabs + expandable search + filters
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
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
                    if self.workspace_search_open || !self.inbox_search.is_empty() {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.inbox_search)
                                .hint_text("Search…")
                                .desired_width(160.0),
                        );
                    }

                    for (sub, lbl) in [
                        (WorkspaceSubView::History, "History"),
                        (WorkspaceSubView::Clipboard, "Clipboard"),
                        (WorkspaceSubView::Chat, "Chat"),
                    ] {
                        if components::filter_pill(ui, &p, self.workspace_subview == sub, lbl)
                            .clicked()
                        {
                            self.workspace_subview = sub;
                        }
                    }
                });
            });
        });
        components::draw_bottom_border(ui, &p);

        // Collapsible category/direction filter bar
        if self.show_timeline_filters {
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(Margin::symmetric(20, 8))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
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
                        ui.separator();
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
            components::draw_bottom_border(ui, &p);
        }

        if !self.error_banner.is_empty() {
            egui::Frame::new()
                .fill(p.bg)
                .inner_margin(Margin::symmetric(20, 8))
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
                .fill(p.soft_primary_bg)
                .inner_margin(Margin::symmetric(20, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                        theme::paint_icon(ui.painter(), r, theme::IconKind::Pin, p.accent_text);
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "Pinned ({}): {}",
                                    pinned_items.len(),
                                    first_pin.title
                                ))
                                .size(12.0)
                                .color(p.accent_text),
                            )
                            .truncate(),
                        );
                    });
                });
            components::draw_bottom_border(ui, &p);
        }

        // Chronological order (oldest top, newest bottom near composer)
        let chronological: Vec<InboxItem> = filtered.into_iter().rev().collect();
        let today = self.today_local_date();

        let area_resp = egui::Frame::new()
            .fill(p.bg)
            .inner_margin(Margin::symmetric(20, 12))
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
                        ui.add_space(48.0);
                        ui.vertical_centered(|ui| {
                            if self.peer.is_none() {
                                ui.label(
                                    RichText::new("Connect a device to start sharing")
                                        .size(16.0)
                                        .color(p.text_primary)
                                        .family(semibold()),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(
                                        "Pair your phone once under Devices to send files, photos, links, and clipboard items offline.",
                                    )
                                    .size(13.0)
                                    .color(p.text_secondary),
                                );
                                ui.add_space(12.0);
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
                                    } else {
                                        "No messages match"
                                    })
                                    .size(15.0)
                                    .color(p.text_primary)
                                    .family(semibold()),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(
                                        "Drop files onto this window or compose a note below.",
                                    )
                                    .size(12.5)
                                    .color(p.text_secondary),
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
                            ui.add_space(if last_date.is_empty() { 4.0 } else { 12.0 });
                            ui.vertical_centered(|ui| {
                                let label = if !today.is_empty() && date_part == today {
                                    "Today".to_string()
                                } else {
                                    date_part.to_string()
                                };
                                components::pill_badge(
                                    ui,
                                    &label,
                                    p.elevated,
                                    p.border,
                                    p.text_secondary,
                                    None,
                                );
                            });
                            ui.add_space(8.0);
                            last_date = date_part.to_string();
                            prev_dir.clear();
                        } else if !prev_dir.is_empty() {
                            // Group consecutive same-direction items tightly
                            ui.add_space(if prev_dir == item.direction { 4.0 } else { 10.0 });
                        }
                        prev_dir = item.direction.clone();
                        self.render_chat_bubble(ui, ctx, item);
                    }
                    ui.add_space(8.0);
                });
                let near_bottom = out.state.offset.y + out.inner_rect.height() + 60.0
                    >= out.content_size.y;
                (!chronological.is_empty() && !near_bottom, out.inner_rect)
            })
            .inner;

        // Floating scroll-to-latest pill when scrolled up
        if area_resp.0 {
            let btn_pos = egui::pos2(area_resp.1.right() - 104.0, area_resp.1.bottom() - 42.0);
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
        let max_bubble_w = (avail_w * 0.68).clamp(240.0, 560.0);
        let (fill, border) = if outgoing {
            (p.bubble_out_bg, p.bubble_out_border)
        } else {
            (p.bubble_in_bg, p.bubble_in_border)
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

        let mut bubble_resp_rect = egui::Rect::NOTHING;
        ui.with_layout(align_layout, |ui| {
            let frame_resp = egui::Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, border))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_max_width(max_bubble_w);

                        // Image preview thumbnail
                        if let Some(tex) = thumb {
                            let orig = tex.size_vec2();
                            let scale = (260.0 / orig.x.max(1.0))
                                .min(180.0 / orig.y.max(1.0))
                                .min(1.0);
                            let sz = orig * scale;
                            let img_resp = ui.add(
                                egui::Image::new((tex.id(), sz))
                                    .corner_radius(CornerRadius::same(8))
                                    .sense(egui::Sense::click()),
                            );
                            if img_resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                                && let Some(path) = &item.file
                            {
                                self.open_preview_modal(ctx, item, path);
                            }
                            ui.add_space(5.0);
                        }

                        // Body content: attachment tile / link / reply quote / note
                        if let Some(path) = &item.file {
                            ui.horizontal(|ui| {
                                let tag = components::file_type_tag(&item.title, &item.kind);
                                components::pill_badge(
                                    ui,
                                    tag,
                                    p.surface,
                                    p.border,
                                    p.accent_text,
                                    None,
                                );
                                ui.vertical(|ui| {
                                    let name_resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(&item.title)
                                                .size(13.0)
                                                .color(p.text_primary)
                                                .family(semibold()),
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
                                                .size(11.0)
                                                .color(p.text_secondary),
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
                                                .size(13.0)
                                                .color(p.accent_text)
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
                                        RichText::new(&item.title).size(13.0).color(p.text_primary),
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
                                    .stroke(Stroke::new(1.0_f32, p.soft_primary_border))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(8, 4))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(first.trim_start_matches("> "))
                                                .size(11.5)
                                                .color(p.text_secondary),
                                        );
                                    });
                                ui.add_space(4.0);
                                let rest: Vec<&str> = lines.collect();
                                if !rest.is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(rest.join("\n"))
                                                .size(13.0)
                                                .color(p.text_primary),
                                        )
                                        .wrap(),
                                    );
                                }
                            } else {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&item.title).size(13.0).color(p.text_primary),
                                    )
                                    .wrap(),
                                );
                            }
                        }

                        // Active transfer progress bar when in-flight
                        if let Some(flight) = self.in_flight_items.get(&item.id) {
                            ui.add_space(4.0);
                            let frac = if flight.total > 0 {
                                (flight.transferred as f32 / flight.total as f32).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            ui.horizontal(|ui| {
                                ui.add(egui::ProgressBar::new(frac).desired_width(140.0));
                                if components::secondary_button(ui, &p, "Cancel").clicked() {
                                    flight.cancel.store(true, Ordering::Relaxed);
                                }
                            });
                        }

                        // Single compact footer line: time + minimal delivery state
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let short_time = components::format_time_short(&item.arrived);
                            ui.label(RichText::new(short_time).size(10.5).color(p.text_muted));
                            if item.kind == "clipboard" {
                                ui.label(
                                    RichText::new("Clipboard").size(10.5).color(p.accent_text),
                                );
                            }
                            if outgoing {
                                let (status_txt, status_col) = if item.is_awaiting_confirmation() {
                                    ("Verifying receipt…", p.accent_text)
                                } else {
                                    match item.receipt.as_str() {
                                        "delivered" | "confirmed" => ("✓✓", p.success),
                                        "sending" => ("Sending…", p.accent_text),
                                        "queued" => ("Queued", p.warning),
                                        _ => ("Failed", p.error),
                                    }
                                };
                                ui.label(RichText::new(status_txt).size(10.5).color(status_col));
                                if item.is_failed()
                                    && components::soft_button(ui, &p, true, "Retry").clicked()
                                {
                                    self.retry_failed_item(ctx, item);
                                }
                            }
                            let copy_target = CopyFeedbackTarget::Timeline(item.id);
                            if self.is_copied_recently(&copy_target) {
                                ui.label(RichText::new("Copied").size(10.5).color(p.success));
                            }
                        });
                    });
                });
            bubble_resp_rect = frame_resp.response.rect;

            // Context menu on right click
            frame_resp.response.context_menu(|ui| {
                self.render_bubble_context_actions(ui, ctx, item);
            });

            // Subtle contextual hover action pill just beside the bubble
            let hovered_zone = frame_resp.response.hovered()
                || ui.rect_contains_pointer(bubble_resp_rect.expand2(egui::vec2(64.0, 4.0)));
            if hovered_zone && !item.is_sending() {
                ui.add_space(4.0);
                ui.menu_button("···", |ui| {
                    self.render_bubble_context_actions(ui, ctx, item);
                });
            }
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
            .fill(p.bg)
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    components::section_heading(
                        ui,
                        &p,
                        "Clipboard history",
                        Some("Unpinned items expire after 7 days."),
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
                ui.add_space(10.0);
                egui::ScrollArea::vertical()
                    .id_salt("ws_clip_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.clipboard_entries.is_empty() {
                            ui.label(
                                RichText::new("No clipboard items sent or received yet.")
                                    .size(13.0)
                                    .color(p.text_secondary),
                            );
                            return;
                        }
                        for (idx, entry) in self.clipboard_entries.clone().into_iter().enumerate() {
                            components::surface_card(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&entry.text).size(13.0).color(p.text_primary),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(4.0);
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
                                        .size(11.5)
                                        .color(p.text_muted),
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
                                                        .size(11.5)
                                                        .color(p.success),
                                                );
                                            }
                                        },
                                    );
                                });
                            });
                            ui.add_space(6.0);
                        }
                    });
            });
    }

    fn render_transfer_history(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let query = self.inbox_search.trim().to_ascii_lowercase();
        egui::Frame::new()
            .fill(p.bg)
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                components::section_heading(
                    ui,
                    &p,
                    "Transfer history",
                    Some("All verified receipts, queued sends, and local attachments."),
                );
                ui.add_space(10.0);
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
                                    .size(13.0)
                                    .color(p.text_secondary),
                            );
                            return;
                        }
                        for item in items {
                            components::surface_card(&p)
                                .inner_margin(Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let dir = if item.direction == "sent" {
                                            "↑"
                                        } else {
                                            "↓"
                                        };
                                        ui.label(
                                            RichText::new(dir)
                                                .size(13.5)
                                                .color(p.accent_text)
                                                .family(semibold()),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&item.title)
                                                    .size(13.0)
                                                    .color(p.text_primary)
                                                    .family(semibold()),
                                            )
                                            .truncate(),
                                        );
                                        if let Some(sz) = item.size_bytes {
                                            ui.label(
                                                RichText::new(format_bytes(sz.max(0) as u64))
                                                    .size(11.5)
                                                    .color(p.text_secondary),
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
                                                let (fg, bg, brd) = match item.receipt.as_str() {
                                                    "delivered" | "confirmed" => {
                                                        (p.success, p.success_bg, p.success_border)
                                                    }
                                                    "queued" | "sending" => {
                                                        (p.warning, p.warning_bg, p.warning_border)
                                                    }
                                                    _ => (p.error, p.error_bg, p.error_border),
                                                };
                                                components::pill_badge(
                                                    ui,
                                                    item.delivery_status_label(),
                                                    bg,
                                                    brd,
                                                    fg,
                                                    None,
                                                );
                                                ui.label(
                                                    RichText::new(components::format_time_short(
                                                        &item.arrived,
                                                    ))
                                                    .size(11.5)
                                                    .color(p.text_muted),
                                                );
                                            },
                                        );
                                    });
                                });
                            ui.add_space(5.0);
                        }
                    });
            });
    }
}
