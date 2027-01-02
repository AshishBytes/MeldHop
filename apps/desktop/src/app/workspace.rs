use super::*;

/// Measurements live only for the current profile. Inbox titles and attachments
/// are immutable for a row ID. Dynamic receipts and menus are always laid out.
#[derive(Default)]
pub(super) struct TimelineLayout {
    metrics: (f32, f32, f32, bool),
    heights: HashMap<i64, f32>,
    #[cfg(test)]
    laid_out: usize,
}

impl TimelineLayout {
    fn begin(&mut self, ui: &egui::Ui, spacious: bool) {
        let metrics = (
            ui.available_width(),
            ui.ctx().pixels_per_point(),
            text_scale_factor(),
            spacious,
        );
        if self.metrics != metrics {
            self.heights.clear();
            self.metrics = metrics;
        }
        #[cfg(test)]
        {
            self.laid_out = 0;
        }
    }
}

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

        // Segmented pill group: Chat | Clipboard | History (hug content, right-aligned).
        let tabs = [
            (WorkspaceSubView::Chat, "Chat"),
            (WorkspaceSubView::Clipboard, "Clipboard"),
            (WorkspaceSubView::History, "History"),
        ];
        let tab_widths: [f32; 3] = tabs.map(|(_, lbl)| {
            ui.painter()
                .layout_no_wrap(lbl.to_owned(), Type::LabelMd.font(), p.on_surface)
                .size()
                .x
                + LG
                + SM
        });
        let pill_w = tab_widths.iter().sum::<f32>() + 2. * 2. + 6.;
        let (pill_rect, _) = ui.allocate_exact_size(egui::vec2(pill_w, 28.), egui::Sense::hover());
        ui.painter()
            .rect_filled(pill_rect, R_FULL, p.surface_container_low);
        let mut inner = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(pill_rect.shrink(2.))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        inner.spacing_mut().item_spacing.x = 2.;
        for ((sub, lbl), w) in tabs.into_iter().zip(tab_widths) {
            let selected = self.workspace_subview == sub;
            if segmented_pill_tab(&mut inner, &p, selected, lbl, w).clicked() {
                self.workspace_subview = sub;
                if sub != WorkspaceSubView::Chat {
                    self.saved_only = false;
                }
            }
        }
    }

    pub(super) fn render_workspace_body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.render_stream(ui, ctx);
    }

    fn render_stream(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let online = self.is_peer_online();
        let reconnect = self.peer.is_some() && !self.saved_only && !online;
        let look = active_look();
        let header_resp = egui::Frame::new()
            .inner_margin(Margin::symmetric(XL as i8, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let title = if self.saved_only {
                    "Saved messages"
                } else if self.peer.is_some() {
                    self.peer_label()
                } else {
                    "Workspace"
                };
                let title = title.to_owned();
                let stack = ui.available_width()
                    < if self.accessibility.spacious_controls {
                        820.
                    } else {
                        630.
                    } * text_scale_factor();
                let heading = |ui: &mut egui::Ui, app: &mut Self| {
                    let reserved = if stack { 220. } else { 540. };
                    let max_title_w =
                        (ui.available_width() - reserved * text_scale_factor()).max(76.);
                    let title_w = ui
                        .painter()
                        .layout_no_wrap(title.clone(), Type::TitleMd.font(), p.on_surface)
                        .size()
                        .x
                        .min(max_title_w);
                    ui.allocate_ui_with_layout(
                        egui::vec2(title_w, 30.),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(&title).role(Type::TitleMd))
                                    .truncate(),
                            )
                            .on_hover_text(&title);
                        },
                    );
                    if !app.saved_only && app.peer.is_some() {
                        let badge = app.status_badge();
                        components::pill_badge(
                            ui,
                            &badge.text,
                            p.surface_container_high,
                            p.on_surface_variant,
                            Some(if online { p.success } else { p.outline }),
                        );
                    }
                    if reconnect && compact_reconnect_pill(ui, &p).clicked() {
                        app.error_banner.clear();
                        if app.listener_worker.is_none() {
                            app.ensure_listener(ctx);
                        } else {
                            app.trigger_probe(ctx);
                        }
                    }
                };
                ui.horizontal(|ui| {
                    heading(ui, self);
                    if !stack {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.workspace_tools(ui)
                        });
                    }
                });
                if stack {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.workspace_tools(ui)
                        });
                    });
                }
                if self.workspace_search_open || !self.inbox_search.is_empty() {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.inbox_search)
                            .hint_text("Search conversation")
                            .desired_width(ui.available_width()),
                    );
                }
            });
        let divider = if p.is_dark {
            Color32::from_white_alpha((look.border_alpha * 110.0).clamp(8.0, 255.0) as u8)
        } else {
            Color32::from_black_alpha((look.border_alpha * 85.0).clamp(8.0, 255.0) as u8)
        };
        ui.painter().hline(
            header_resp.response.rect.x_range(),
            header_resp.response.rect.bottom(),
            Stroke::new(1.0_f32, divider),
        );
        // Collapsible category/direction filter bar
        if self.show_timeline_filters {
            egui::Frame::new()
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
                .inner_margin(Margin::symmetric(XL as i8, SM as i8))
                .show(ui, |ui| self.render_error_banner(ui));
        }

        match self.workspace_subview {
            WorkspaceSubView::Chat => {
                components::stream(ui, |ui| self.render_chat_timeline(ui, ctx))
            }
            WorkspaceSubView::Clipboard => self.render_workspace_clipboard(ui, ctx),
            WorkspaceSubView::History => self.render_transfer_history(ui, ctx),
        }
    }

    fn render_chat_timeline(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let query = self.inbox_search.trim().to_ascii_lowercase();
        let inbox = self.inbox_items.clone();
        self.poll_thumbnails(ctx);
        let filtered: Vec<&InboxItem> = inbox
            .iter()
            .filter(|item| {
                if self.saved_only && !item.saved {
                    return false;
                }
                let cat_ok = match self.inbox_filter {
                    InboxFilter::All => true,
                    InboxFilter::Files => item.file.is_some() || item.kind == "file",
                    InboxFilter::Screenshots => item.category() == ItemCategory::Screenshot,
                    InboxFilter::Photos => item.category() == ItemCategory::Photo,
                    InboxFilter::Videos => item.category() == ItemCategory::Video,
                    InboxFilter::Documents => item.category() == ItemCategory::Document,
                    InboxFilter::NotesAndLinks => {
                        matches!(item.category(), ItemCategory::Link | ItemCategory::Note)
                    }
                    InboxFilter::Clipboard => item.category() == ItemCategory::Clipboard,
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
                if !query.is_empty() {
                    let hay = format!(
                        "{} {} {}",
                        item.title.to_ascii_lowercase(),
                        item.sender.to_ascii_lowercase(),
                        item.category().label().to_ascii_lowercase()
                    );
                    if !hay.contains(&query) {
                        return false;
                    }
                }
                true
            })
            .collect();

        // Pinned items banner (if any pinned message matches filter)
        let mut pinned_items = filtered.iter().filter(|item| item.pinned);
        if let Some(first_pin) = pinned_items.next() {
            let count = 1 + pinned_items.count();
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
                                RichText::new(format!("Pinned ({}): {}", count, first_pin.title))
                                    .role(Type::BodySm)
                                    .color(p.primary),
                            )
                            .truncate(),
                        );
                    });
                });
        }

        let today = self.today_local_date();

        // Option E: the Latest pill docks side-by-side next to the floating composer
        // capsule so the timeline claims the full height down to the bottom margin.
        let near_bottom = egui::Frame::new()
            .inner_margin(Margin {
                left: XL as i8,
                right: XL as i8,
                top: SM as i8,
                bottom: 4,
            })
            .show(ui, |ui| {
                let scroll = egui::ScrollArea::vertical()
                    .id_salt("workspace_chat_scroll")
                    .auto_shrink([false, false])
                    .stick_to_bottom(true);
                let out = scroll.show(ui, |ui| {
                    if filtered.is_empty() {
                        if self.peer.is_none() && !self.saved_only && query.is_empty() {
                            self.sharing_choices(ui);
                            return;
                        }
                        ui.add_space(((ui.clip_rect().height() - 225.) * 0.42).clamp(SM, 200.));
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(if self.saved_only {
                                    "No saved messages yet"
                                } else if self.inbox_items.is_empty() {
                                    "No messages yet"
                                } else {
                                    "No messages match"
                                })
                                .role(Type::TitleMd)
                                .color(p.on_surface),
                            );
                            ui.add_space(XS);
                            ui.label(
                                RichText::new(if self.saved_only {
                                    "Choose Save from a message menu to keep it here."
                                } else if self.inbox_items.is_empty() {
                                    "Drop files onto this window or compose a note below."
                                } else {
                                    "Try a different search or change your filters."
                                })
                                .role(Type::BodySm)
                                .color(p.on_surface_variant),
                            );
                        });
                        return;
                    }

                    self.timeline
                        .begin(ui, self.accessibility.spacious_controls);
                    let visible = ui.clip_rect().expand(THUMB_HEIGHT);
                    let mut last_date = "";
                    let mut prev_dir = "";
                    for item in filtered.iter().rev() {
                        let date_part = item.arrived.split(' ').next().unwrap_or("");
                        if !date_part.is_empty() && date_part != last_date {
                            ui.add_space(if last_date.is_empty() { XS } else { MD });
                            ui.vertical_centered(|ui| {
                                let label = if !today.is_empty() && date_part == today {
                                    "Today".to_string()
                                } else {
                                    date_part.to_string()
                                };
                                let galley = ui.painter().layout_no_wrap(
                                    label,
                                    Type::LabelSm.font(),
                                    p.on_surface_variant,
                                );
                                let pill_size = egui::vec2(galley.size().x + LG + SM, 24.);
                                let (rect, _) =
                                    ui.allocate_exact_size(pill_size, egui::Sense::hover());
                                ui.painter()
                                    .rect_filled(rect, R_FULL, p.surface_container_low);
                                ui.painter().galley(
                                    rect.center() - galley.size() * 0.5,
                                    galley,
                                    p.on_surface_variant,
                                );
                            });
                            ui.add_space(SM);
                            last_date = date_part;
                        } else if !prev_dir.is_empty() {
                            // Group consecutive same-direction items tightly
                            ui.add_space(if prev_dir == item.direction { XS } else { MD });
                        }
                        prev_dir = &item.direction;
                        let top = ui.next_widget_position().y;
                        let stable = (item.direction == "received"
                            || matches!(item.receipt.as_str(), "confirmed" | "delivered"))
                            && !self.in_flight_items.contains_key(&item.id)
                            && self.open_msg_menu_id != Some(item.id)
                            && !self.is_copied_recently(&CopyFeedbackTarget::Timeline(item.id));
                        if stable
                            && let Some(&height) = self.timeline.heights.get(&item.id)
                            && (top + height < visible.top() || top > visible.bottom())
                        {
                            ui.add_space(height);
                            continue;
                        }
                        ui.push_id(item.id, |ui| self.render_chat_bubble(ui, ctx, item));
                        if stable {
                            self.timeline
                                .heights
                                .insert(item.id, ui.next_widget_position().y - top);
                        } else {
                            self.timeline.heights.remove(&item.id);
                        }
                        #[cfg(test)]
                        {
                            self.timeline.laid_out += 1;
                        }
                    }
                    ui.add_space(SM);
                    if self.scroll_to_latest_requested {
                        ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                        self.scroll_to_latest_requested = false;
                    }
                });
                out.state.offset.y + out.inner_rect.height() + RAIL >= out.content_size.y
            })
            .inner;

        self.chat_show_latest = !filtered.is_empty() && !near_bottom;
    }

    fn render_chat_bubble(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, item: &InboxItem) {
        let p = self.palette;
        let outgoing = item.direction == "sent";
        let cat = item.category();
        // Leave room for the floating scroll thumb beside outgoing messages.
        let avail_w = ui.available_width() - SM;
        let is_img = matches!(cat, ItemCategory::Screenshot | ItemCategory::Photo);
        let thumb = item.file.as_deref().filter(|_| is_img).and_then(|path| {
            // Decode near the viewport first, including a small prefetch margin.
            if ui
                .clip_rect()
                .expand(THUMB_HEIGHT)
                .y_range()
                .contains(ui.next_widget_position().y)
            {
                self.thumbnail_for(ctx, item.id, path)
            } else {
                self.thumbnails.get(&item.id).cloned().flatten()
            }
        });

        // Option A: multi-line pastes, trees, and logs get a full editorial-width dark glass card.
        if item.file.is_none()
            && cat != ItemCategory::Link
            && !item.title.starts_with("> ")
            && is_multiline_code(&item.title)
        {
            self.render_structured_card(ui, ctx, item, avail_w);
            return;
        }

        // Option A: files and images render as sleek frosted glass cards with crisp Retry states.
        if item.file.is_some() {
            self.render_file_card(ui, ctx, item, avail_w, thumb, is_img);
            return;
        }

        let is_command = cat != ItemCategory::Link && is_inline_command(&item.title);
        let body_role = if is_command {
            Type::MonoSm
        } else {
            Type::BodyMd
        };
        let limit = (avail_w * 0.76).min(BUBBLE_PROSE_MAX);
        let has_quote = item.title.starts_with("> ");
        let has_progress = self.in_flight_items.contains_key(&item.id);
        let short_time = components::format_time_short(&item.arrived);
        let copy_target = CopyFeedbackTarget::Timeline(item.id);
        let copied_recently = self.is_copied_recently(&copy_target);
        let can_inline_meta = !has_quote
            && !has_progress
            && !item.is_failed()
            && !item.is_awaiting_confirmation()
            && !item.is_sending()
            && !item.title.contains('\n');
        let meta_w = if can_inline_meta {
            let mut w = ui
                .painter()
                .layout_no_wrap(short_time.clone(), Type::BodySm.font(), p.on_surface)
                .size()
                .x
                + MD;
            if item.kind == "clipboard" {
                w += 62.;
            }
            if outgoing && matches!(item.receipt.as_str(), "delivered" | "confirmed") {
                w += 18.;
            } else if outgoing && item.receipt == "queued" {
                w += 52.;
            }
            if copied_recently {
                w += 48.;
            }
            w
        } else {
            0.
        };
        let inline_single_row = can_inline_meta && {
            let text_w = ui
                .painter()
                .layout_no_wrap(item.title.clone(), body_role.font(), p.on_surface)
                .size()
                .x;
            text_w + meta_w + MD <= limit
        };
        let max_bubble_w = if outgoing && can_inline_meta && !inline_single_row {
            limit
        } else if outgoing && inline_single_row {
            let text_w = ui
                .painter()
                .layout_no_wrap(item.title.clone(), body_role.font(), p.on_surface)
                .size()
                .x;
            (text_w + meta_w + LG + SM).max(96.).min(limit)
        } else if outgoing
            && !item.is_sending()
            && !item.is_failed()
            && item.title.len() < BUBBLE_PROSE_MAX as usize
        {
            let text_width = ui
                .painter()
                .layout_no_wrap(item.title.clone(), body_role.font(), p.on_surface)
                .size()
                .x;
            (text_width + XS).max(BUBBLE_MIN).min(limit)
        } else {
            limit
        };
        let fill = if outgoing {
            p.primary_container
        } else {
            p.surface_container_low
        };
        let body = if outgoing {
            p.on_primary_container
        } else {
            p.on_surface
        };
        let meta = if outgoing {
            p.on_primary_container.gamma_multiply(0.84)
        } else {
            p.on_surface_variant
        };
        let link = if outgoing {
            p.on_primary_container
        } else {
            p.primary
        };

        let align_layout = if outgoing {
            egui::Layout::right_to_left(egui::Align::Min)
        } else {
            egui::Layout::left_to_right(egui::Align::Min)
        };

        ui.allocate_ui_with_layout(egui::vec2(avail_w, 0.), align_layout, |ui| {
            let frame_resp = egui::Frame::new()
                .fill(fill)
                .stroke(if outgoing {
                    Stroke::NONE
                } else {
                    option_border(&p, active_look().border_alpha)
                })
                .corner_radius(CornerRadius::same(R_CARD))
                .inner_margin(Margin::symmetric(LG as i8, SM as i8))
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(max_bubble_w, 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_max_width(max_bubble_w);
                            if !self.accessibility.spacious_controls {
                                ui.spacing_mut().item_spacing.y = XS;
                                ui.spacing_mut().interact_size.y = LG;
                            }

                            if inline_single_row {
                                ui.spacing_mut().interact_size.y = 20.;
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = SM;
                                        if cat == ItemCategory::Link {
                                            if let Some(url) = item.link_url() {
                                                if ui
                                                    .add(
                                                        egui::Label::new(
                                                            RichText::new(&item.title)
                                                                .role(Type::BodyMd)
                                                                .color(link)
                                                                .underline(),
                                                        )
                                                        .sense(egui::Sense::click()),
                                                    )
                                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                    .clicked()
                                                    && let Err(e) = storage::open_validated_url(url)
                                                {
                                                    self.error_banner = e.to_string();
                                                }
                                            } else {
                                                ui.label(
                                                    RichText::new(&item.title)
                                                        .role(Type::BodyMd)
                                                        .color(body),
                                                );
                                            }
                                        } else {
                                            ui.label(
                                                RichText::new(&item.title)
                                                    .role(body_role)
                                                    .color(body),
                                            );
                                        }
                                        ui.add_space(XS);
                                        ui.label(
                                            RichText::new(&short_time)
                                                .role(Type::BodySm)
                                                .color(meta),
                                        );
                                        if item.kind == "clipboard" {
                                            ui.label(
                                                RichText::new("Clipboard")
                                                    .role(Type::BodySm)
                                                    .color(meta),
                                            );
                                        }
                                        if outgoing {
                                            if matches!(
                                                item.receipt.as_str(),
                                                "delivered" | "confirmed"
                                            ) {
                                                let (mark, _) = ui.allocate_exact_size(
                                                    Vec2::splat(14.),
                                                    egui::Sense::hover(),
                                                );
                                                paint_icon(
                                                    ui.painter(),
                                                    mark,
                                                    IconKind::Check,
                                                    meta,
                                                );
                                            } else if item.receipt == "queued" {
                                                ui.label(
                                                    RichText::new("Queued")
                                                        .role(Type::LabelSm)
                                                        .color(meta),
                                                );
                                            }
                                        }
                                        if copied_recently {
                                            ui.label(
                                                RichText::new("Copied")
                                                    .role(Type::BodySm)
                                                    .color(meta),
                                            );
                                        }
                                    },
                                );
                                return;
                            }

                            // Link / reply quote / wrapped note
                            if cat == ItemCategory::Link {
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
                                        let rest_text = rest.join("\n");
                                        let role = if is_multiline_code(&rest_text)
                                            || is_inline_command(&rest_text)
                                        {
                                            Type::MonoSm
                                        } else {
                                            Type::BodyMd
                                        };
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(rest_text).role(role).color(body),
                                            )
                                            .wrap(),
                                        );
                                    }
                                } else {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&item.title).role(body_role).color(body),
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

                            // Metadata row for wrapped / queued / failed bubbles.
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = SM;
                                ui.label(RichText::new(&short_time).role(Type::BodySm).color(meta));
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
                                        if matches!(
                                            item.receipt.as_str(),
                                            "delivered" | "confirmed"
                                        ) {
                                            let (mark, _) = ui.allocate_exact_size(
                                                Vec2::splat(15.),
                                                egui::Sense::hover(),
                                            );
                                            paint_icon(
                                                ui.painter(),
                                                mark,
                                                IconKind::Check,
                                                status_col,
                                            );
                                            ui.add_space(-XS);
                                        }
                                        ui.label(
                                            RichText::new(status_txt)
                                                .role(Type::LabelSm)
                                                .color(status_col),
                                        );
                                    }
                                    if item.is_failed() && retry_pill_button(ui, &p).clicked() {
                                        self.retry_failed_item(ctx, item);
                                    }
                                }
                                if copied_recently {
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
                        let menu_resp = ui
                            .scope(|ui| {
                                ui.visuals_mut().widgets.inactive.weak_bg_fill = CLEAR;
                                ui.visuals_mut().widgets.inactive.bg_fill = CLEAR;
                                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
                                ui.menu_button(
                                    RichText::new("···")
                                        .role(Type::LabelLg)
                                        .color(p.on_surface_variant),
                                    |ui| {
                                        self.render_bubble_context_actions(ui, ctx, item);
                                    },
                                )
                            })
                            .inner;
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

    /// Option A editorial dark glass card for multi-line pastes, directory trees, and logs.
    fn render_structured_card(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        item: &InboxItem,
        avail_w: f32,
    ) {
        let p = self.palette;
        let look = active_look();
        let outgoing = item.direction == "sent";
        let card_w = avail_w.min(BUBBLE_WIDE_MAX);
        let card_fill = visual::frosted_fill(
            p.surface_container_low,
            look.card_alpha(p.is_dark),
            p.is_dark,
        );
        let header_fill = visual::frosted_fill(
            p.surface_container,
            (look.card_alpha(p.is_dark) * 0.92).min(1.0),
            p.is_dark,
        );
        let border = if item.is_failed() {
            Stroke::new(1.0_f32, p.error.gamma_multiply(0.5))
        } else {
            option_border(&p, look.border_alpha * 1.15)
        };
        let short_time = components::format_time_short(&item.arrived);
        let copy_target = CopyFeedbackTarget::Timeline(item.id);
        let copied = self.is_copied_recently(&copy_target);
        let title_label = structured_card_title(item);
        let radius = look.card_radius.max(R_CARD);

        let frame_resp = egui::Frame::new()
            .fill(card_fill)
            .stroke(border)
            .corner_radius(CornerRadius::same(radius))
            .show(ui, |ui| {
                ui.set_width(card_w);
                ui.spacing_mut().item_spacing.y = 0.;

                // Header band with icon, title, receipt, timestamp, Copy pill, and menu.
                let hdr = egui::Frame::new()
                    .fill(header_fill)
                    .corner_radius(CornerRadius {
                        nw: radius,
                        ne: radius,
                        sw: 0,
                        se: 0,
                    })
                    .inner_margin(Margin::symmetric(LG as i8, SM as i8))
                    .show(ui, |ui| {
                        ui.set_width(card_w - LG * 2.);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = SM;
                            let (ico_r, _) =
                                ui.allocate_exact_size(Vec2::splat(16.), egui::Sense::hover());
                            paint_icon(
                                ui.painter(),
                                ico_r,
                                if item.kind == "clipboard" {
                                    IconKind::Clipboard
                                } else {
                                    IconKind::File
                                },
                                p.primary,
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&title_label)
                                        .role(Type::LabelMd)
                                        .color(p.on_surface),
                                )
                                .truncate(),
                            );
                            if outgoing {
                                if item.is_failed() {
                                    components::pill_badge(
                                        ui,
                                        "Failed",
                                        p.error_container,
                                        p.on_error_container,
                                        None,
                                    );
                                    if retry_pill_button(ui, &p).clicked() {
                                        self.retry_failed_item(ctx, item);
                                    }
                                } else {
                                    let (txt, col) = if item.is_awaiting_confirmation() {
                                        ("Verifying…", p.primary)
                                    } else {
                                        match item.receipt.as_str() {
                                            "delivered" | "confirmed" => ("Delivered", p.success),
                                            "sending" => ("Sending…", p.primary),
                                            "queued" => ("Queued", p.on_surface_variant),
                                            _ => ("Failed", p.error),
                                        }
                                    };
                                    ui.label(RichText::new(txt).role(Type::LabelSm).color(col));
                                }
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = SM;
                                    let menu_open = self.open_msg_menu_id == Some(item.id);
                                    if !item.is_sending() {
                                        let menu_resp = ui
                                            .scope(|ui| {
                                                ui.visuals_mut().widgets.inactive.weak_bg_fill =
                                                    CLEAR;
                                                ui.visuals_mut().widgets.inactive.bg_fill = CLEAR;
                                                ui.visuals_mut().widgets.inactive.bg_stroke =
                                                    Stroke::NONE;
                                                ui.menu_button(
                                                    RichText::new("···")
                                                        .role(Type::LabelLg)
                                                        .color(p.on_surface_variant),
                                                    |ui| {
                                                        self.render_bubble_context_actions(
                                                            ui, ctx, item,
                                                        );
                                                    },
                                                )
                                            })
                                            .inner;
                                        if menu_resp.inner.is_some() {
                                            self.open_msg_menu_id = Some(item.id);
                                        } else if menu_open {
                                            self.open_msg_menu_id = None;
                                        }
                                    }
                                    if copy_pill_button(ui, &p, copied).clicked() {
                                        self.copy_text_with_feedback(
                                            ctx,
                                            item.title.clone(),
                                            copy_target,
                                        );
                                    }
                                    ui.label(
                                        RichText::new(&short_time)
                                            .role(Type::BodySm)
                                            .color(p.on_surface_variant),
                                    );
                                },
                            );
                        });
                    });

                let sep = if p.is_dark {
                    Color32::from_white_alpha((look.border_alpha * 145.0).clamp(8.0, 255.0) as u8)
                } else {
                    Color32::from_black_alpha((look.border_alpha * 100.0).clamp(8.0, 255.0) as u8)
                };
                ui.painter().hline(
                    hdr.response.rect.x_range(),
                    hdr.response.rect.bottom(),
                    Stroke::new(1.0_f32, sep),
                );

                // Preserve columns with horizontal scroll for trees/indented code;
                // wrap normal multi-line notes so paragraphs remain readable in place.
                let preserve_cols = item.title.contains("├──")
                    || item.title.contains("└──")
                    || item.title.trim_start().starts_with("```")
                    || item
                        .title
                        .lines()
                        .any(|l| l.starts_with("  ") || l.starts_with('\t'));
                egui::Frame::new()
                    .inner_margin(Margin::same(LG as i8))
                    .show(ui, |ui| {
                        ui.set_width(card_w - LG * 2.);
                        if preserve_cols {
                            egui::ScrollArea::horizontal()
                                .id_salt(("code_scroll", item.id))
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&item.title)
                                                .role(Type::MonoSm)
                                                .color(p.on_surface),
                                        )
                                        .extend(),
                                    );
                                });
                        } else {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&item.title)
                                        .role(Type::MonoSm)
                                        .color(p.on_surface),
                                )
                                .wrap(),
                            );
                        }
                        if let Some(flight) = self.in_flight_items.get(&item.id) {
                            ui.add_space(SM);
                            let frac = if flight.total > 0 {
                                (flight.transferred as f32 / flight.total as f32).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            ui.horizontal(|ui| {
                                ui.add(egui::ProgressBar::new(frac).desired_width(PROGRESS_WIDTH));
                                if components::secondary_button(ui, &p, "Cancel").clicked() {
                                    flight.cancel.store(true, Ordering::Relaxed);
                                }
                            });
                        }
                    });
            });

        frame_resp.response.context_menu(|ui| {
            self.render_bubble_context_actions(ui, ctx, item);
        });
    }

    /// Option A frosted glass card for images, documents, and file attachments.
    fn render_file_card(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        item: &InboxItem,
        avail_w: f32,
        thumb: Option<egui::TextureHandle>,
        is_img: bool,
    ) {
        let p = self.palette;
        let look = active_look();
        let outgoing = item.direction == "sent";
        let failed = outgoing && item.is_failed();
        let card_w = if is_img {
            300.
        } else {
            384_f32.min(avail_w * 0.72)
        }
        .min((avail_w - SECTION - MD * 2. - LG).max(100.));
        let card_fill = visual::frosted_fill(
            p.surface_container_low,
            look.card_alpha(p.is_dark),
            p.is_dark,
        );
        let border = if failed {
            Stroke::new(1.0_f32, p.error.gamma_multiply(0.5))
        } else if outgoing && !high_contrast_enabled() {
            Stroke::new(1.0_f32, p.primary.gamma_multiply(0.28))
        } else {
            option_border(&p, look.border_alpha * 1.1)
        };
        let align_layout = if outgoing {
            egui::Layout::right_to_left(egui::Align::Min)
        } else {
            egui::Layout::left_to_right(egui::Align::Min)
        };
        let short_time = components::format_time_short(&item.arrived);

        ui.allocate_ui_with_layout(egui::vec2(avail_w, 0.), align_layout, |ui| {
            let frame_resp = egui::Frame::new()
                .fill(card_fill)
                .stroke(border)
                .corner_radius(CornerRadius::same(look.card_radius.max(R_CARD)))
                .inner_margin(Margin::same(MD as i8))
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(card_w, 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_max_width(card_w);
                            if let (Some(tex), Some(path)) = (thumb, &item.file)
                                && !failed
                            {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = MD;
                                    let orig = tex.size_vec2();
                                    let scale = ((card_w * 0.38) / orig.x.max(1.0))
                                        .min(112. / orig.y.max(1.0))
                                        .min(1.);
                                    let sz = orig * scale;
                                    let image = ui
                                        .add(
                                            egui::Image::new((tex.id(), sz))
                                                .corner_radius(CornerRadius::same(R_CHIP))
                                                .sense(egui::Sense::click()),
                                        )
                                        .on_hover_text("Preview image")
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new((card_w - sz.x - MD).max(56.), 0.),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.y = XS;
                                            let name = ui
                                                .add(
                                                    egui::Label::new(
                                                        RichText::new(&item.title)
                                                            .role(Type::TitleSm)
                                                            .color(p.on_surface),
                                                    )
                                                    .truncate()
                                                    .sense(egui::Sense::click()),
                                                )
                                                .on_hover_text(&item.title)
                                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                                            let mut parts = Vec::new();
                                            if let Some(bytes) = item.size_bytes {
                                                parts.push(format_bytes(bytes.max(0) as u64));
                                            }
                                            parts.push(short_time.clone());
                                            ui.label(
                                                RichText::new(parts.join(" · "))
                                                    .role(Type::BodySm)
                                                    .color(p.on_surface_variant),
                                            );
                                            if outgoing {
                                                let status = match item.receipt.as_str() {
                                                    "delivered" | "confirmed" => "Delivered",
                                                    "queued" => "Queued",
                                                    "sending" => "Sending…",
                                                    _ => "Awaiting confirmation",
                                                };
                                                ui.label(
                                                    RichText::new(status)
                                                        .role(Type::BodySm)
                                                        .color(p.on_surface_variant),
                                                );
                                            }
                                            if (image.clicked() || name.clicked()) && path.is_file()
                                            {
                                                self.open_preview_modal(ctx, item, path);
                                            }
                                        },
                                    );
                                });
                            } else if let Some(path) = &item.file {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = MD;
                                    let (tile, _) = ui.allocate_exact_size(
                                        Vec2::splat(44.),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        tile,
                                        R_CHIP,
                                        p.surface_container_high,
                                    );
                                    paint_icon(
                                        ui.painter(),
                                        tile.shrink(10.),
                                        components::attachment_icon(&item.title),
                                        if failed { p.error } else { p.primary },
                                    );

                                    let info_w =
                                        (card_w - 44. - MD - if failed { 82. } else { 0. })
                                            .max(80.);
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(info_w, 44.),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.y = 2.;
                                            let tag = if item.kind == "clipboard"
                                                && !item.title.starts_with("Clipboard")
                                                && !item.title.starts_with("Image · Clipboard")
                                            {
                                                "Clipboard · "
                                            } else {
                                                ""
                                            };
                                            let name_resp = ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!("{tag}{}", item.title))
                                                        .role(Type::TitleSm)
                                                        .color(p.on_surface),
                                                )
                                                .truncate()
                                                .sense(egui::Sense::click()),
                                            );
                                            if name_resp
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                                && path.exists()
                                            {
                                                if is_img {
                                                    self.open_preview_modal(ctx, item, path);
                                                } else if let Err(e) =
                                                    storage::open_local_file(path)
                                                {
                                                    self.error_banner = e.to_string();
                                                }
                                            }
                                            let mut meta_parts = Vec::new();
                                            if let Some(sz) = item.size_bytes {
                                                meta_parts.push(format_bytes(sz.max(0) as u64));
                                            } else {
                                                meta_parts.push(
                                                    components::file_type_tag(
                                                        &item.title,
                                                        &item.kind,
                                                    )
                                                    .to_string(),
                                                );
                                            }
                                            if failed {
                                                let sub =
                                                    format!("{} · Failed", meta_parts.join(" "));
                                                ui.label(
                                                    RichText::new(sub)
                                                        .role(Type::LabelSm)
                                                        .color(p.error),
                                                );
                                            } else {
                                                meta_parts.push(short_time.clone());
                                                if outgoing {
                                                    let st = if item.is_awaiting_confirmation() {
                                                        "Verifying…"
                                                    } else {
                                                        match item.receipt.as_str() {
                                                            "delivered" | "confirmed" => {
                                                                "Delivered"
                                                            }
                                                            "sending" => "Sending…",
                                                            "queued" => "Queued",
                                                            _ => "Failed",
                                                        }
                                                    };
                                                    meta_parts.push(st.to_string());
                                                }
                                                let sub_col = if outgoing
                                                    && matches!(
                                                        item.receipt.as_str(),
                                                        "delivered" | "confirmed"
                                                    ) {
                                                    p.success
                                                } else {
                                                    p.on_surface_variant
                                                };
                                                ui.label(
                                                    RichText::new(meta_parts.join(" · "))
                                                        .role(Type::BodySm)
                                                        .color(sub_col),
                                                );
                                            }
                                        },
                                    );

                                    if failed {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if retry_pill_button(ui, &p).clicked() {
                                                    self.retry_failed_item(ctx, item);
                                                }
                                            },
                                        );
                                    }
                                });
                            }

                            if let Some(flight) = self.in_flight_items.get(&item.id) {
                                ui.add_space(SM);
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
                        },
                    );
                });

            let bubble_resp_rect = frame_resp.response.rect;
            frame_resp.response.context_menu(|ui| {
                self.render_bubble_context_actions(ui, ctx, item);
            });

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
                        let menu_resp = ui
                            .scope(|ui| {
                                ui.visuals_mut().widgets.inactive.weak_bg_fill = CLEAR;
                                ui.visuals_mut().widgets.inactive.bg_fill = CLEAR;
                                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
                                ui.menu_button(
                                    RichText::new("···")
                                        .role(Type::LabelLg)
                                        .color(p.on_surface_variant),
                                    |ui| {
                                        self.render_bubble_context_actions(ui, ctx, item);
                                    },
                                )
                            })
                            .inner;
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
        let (pinned, saved) = (item.pinned, item.saved);
        ui.spacing_mut().item_spacing.y = 1.;
        ui.spacing_mut().button_padding = egui::vec2(SM, XS);
        ui.spacing_mut().interact_size.y = 28.;
        let p = self.palette;
        let height = if self.accessibility.spacious_controls {
            40.
        } else {
            32.
        };
        let action = |ui: &mut egui::Ui, icon: IconKind, label: &str| {
            let size = Vec2::new(184. * text_scale_factor(), height);
            let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
            });
            if resp.hovered() || resp.has_focus() {
                ui.painter()
                    .rect_filled(rect, R_SM, p.surface_container_high);
            }
            let color = if icon == IconKind::Trash {
                p.error
            } else {
                p.on_surface
            };
            paint_icon(
                ui.painter(),
                egui::Rect::from_center_size(
                    rect.left_center() + egui::vec2(17., 0.),
                    Vec2::splat(17.),
                ),
                icon,
                color,
            );
            let text =
                egui::WidgetText::from(RichText::new(label).role(Type::LabelLg).color(color))
                    .into_galley(
                        ui,
                        Some(egui::TextWrapMode::Truncate),
                        size.x - 38.,
                        egui::TextStyle::Button,
                    );
            ui.painter().galley(
                rect.left_center() + egui::vec2(34., -text.size().y / 2.),
                text,
                color,
            );
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        };
        if action(ui, IconKind::Reply, "Reply") {
            self.reply_quote = Some(item.title.chars().take(140).collect());
            ui.close();
        }
        if item.file.is_none() && action(ui, IconKind::Copy, "Copy") {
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
            if action(ui, IconKind::File, "Open file") {
                if let Err(e) = storage::open_local_file(path) {
                    self.error_banner = e.to_string();
                }
                ui.close();
            }
            if action(ui, IconKind::Folder, "Show in folder") {
                if let Err(e) = storage::reveal_local_file(path) {
                    self.error_banner = e.to_string();
                }
                ui.close();
            }
            if action(ui, IconKind::Send, "Share Wi-Fi link…") {
                self.open_lan_share_picker(path.clone());
                ui.close();
            }
        }
        if item.receipt == "queued" && action(ui, IconKind::Stop, "Cancel queued send") {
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
        if action(ui, IconKind::Pin, if pinned { "Unpin" } else { "Pin" }) {
            if let Ok(items) = storage::mark_item(&self.db, item.id, !pinned, saved, false)
                .and_then(|_| storage::list_inbox(&self.db))
            {
                self.inbox_items = items;
            }
            ui.close();
        }
        if action(
            ui,
            IconKind::Bookmark,
            if saved { "Unsave" } else { "Save" },
        ) {
            if let Ok(items) = storage::mark_item(&self.db, item.id, pinned, !saved, false)
                .and_then(|_| storage::list_inbox(&self.db))
            {
                self.inbox_items = items;
            }
            ui.close();
        }
        if !self.peers.is_empty()
            && self.in_flight_items.is_empty()
            && self.active_transfer.is_none()
        {
            let forward = ui.menu_button("       Forward to…", |ui| {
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
            paint_icon(
                ui.painter(),
                egui::Rect::from_center_size(
                    forward.response.rect.left_center() + egui::vec2(17., 0.),
                    Vec2::splat(17.),
                ),
                IconKind::Send,
                p.on_surface,
            );
        }
        ui.separator();
        if action(ui, IconKind::Trash, "Remove for me") {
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
                        let inbox = self.inbox_items.clone();
                        let items: Vec<&InboxItem> = inbox
                            .iter()
                            .filter(|i| {
                                query.is_empty()
                                    || i.title.to_ascii_lowercase().contains(&query)
                                    || i.sender.to_ascii_lowercase().contains(&query)
                            })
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
                                                    self.retry_failed_item(ctx, item);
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

impl MeldHopApp {
    fn sharing_choices(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let compact = ui.clip_rect().height() < 310.;
        let gap = LG;
        let width = (ui.available_width() - 2. * gap) / 3.;
        let height = if compact {
            92.
        } else {
            (width * 0.78).min(182.)
        };
        let text_height = (if compact { 58. } else { 76. }) * text_scale_factor();
        ui.add_space(((ui.clip_rect().height() - height - text_height) * 0.38).max(0.));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (index, (title, desc)) in [
                ("Add device", "Pair a phone for files and chat"),
                ("Share a link", "Use a phone without the app"),
                ("Received files", "Browse files on this PC"),
            ]
            .into_iter()
            .enumerate()
            {
                let (area, resp) = ui.allocate_exact_size(
                    egui::vec2(width, height + text_height),
                    egui::Sense::click(),
                );
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title)
                });
                let hover = transition(ui.ctx(), resp.id.with("cover"), resp.hovered());
                let art = area
                    .with_max_y(area.top() + height)
                    .translate(egui::vec2(0., -3. * hover));
                sharing_art(ui.painter(), art, index);
                if resp.has_focus() || high_contrast_enabled() {
                    ui.painter().rect_stroke(
                        art.expand(2.),
                        R_CARD,
                        Stroke::new(FOCUS, p.primary),
                        egui::StrokeKind::Outside,
                    );
                }
                let text = area.with_min_y(area.top() + height + SM);
                let mut labels = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(text)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                labels.spacing_mut().item_spacing.y = 2.;
                labels.label(RichText::new(title).role(Type::TitleMd).color(p.on_surface));
                labels.label(
                    RichText::new(desc)
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    match index {
                        0 => {
                            self.tab = NavTab::Devices;
                            self.adding_device = true;
                            self.local_ifaces = net::local_interfaces();
                        }
                        1 => self.open_web_drop_portal(),
                        _ => {
                            self.tab = NavTab::Files;
                            self.files_tab = FilesSubTab::ThisDevice;
                            self.files_split_view = false;
                            self.local_current_dir = Some(self.root.join("files"));
                        }
                    }
                }
            }
        });
    }
}

// Original, scalable covers for the three local sharing paths.
fn sharing_art(p: &egui::Painter, r: egui::Rect, kind: usize) {
    use egui::{Rect, vec2};
    let (base, light, edge) = [
        (0x183b69, 0x78c7ec, 0x2f77c8),
        (0x522f69, 0xefa5a5, 0x925fba),
        (0x205958, 0x7cdbc4, 0x238f8f),
    ][kind];
    let s = r.height() / 140.;
    let at = |x: f32, y: f32| r.center() + vec2(x, y) * s;
    let box_at = |x, y, w, h| Rect::from_center_size(at(x, y), vec2(w, h) * s);
    let center = egui::pos2(r.left() + r.width() * 0.7, r.top() + r.height() * 0.23);
    let mut mesh = egui::Mesh::default();
    let radius = 10.;
    let inner = r.shrink(radius);
    mesh.colored_vertex(center, rgb(light));
    for (i, corner) in [
        inner.right_top(),
        inner.right_bottom(),
        inner.left_bottom(),
        inner.left_top(),
    ]
    .into_iter()
    .enumerate()
    {
        for j in 0..=8 {
            let a = (i as f32 - 1. + j as f32 / 8.) * std::f32::consts::FRAC_PI_2;
            let pos = corner + vec2(a.cos(), a.sin()) * radius;
            let u = (pos.x - r.left()) / r.width();
            let v = (pos.y - r.top()) / r.height();
            mesh.colored_vertex(
                pos,
                rgb(edge)
                    .lerp_to_gamma(rgb(light), u * 0.8)
                    .lerp_to_gamma(rgb(base), v * 0.86),
            );
        }
    }
    for n in 1..=36 {
        mesh.add_triangle(0, n, n % 36 + 1);
    }
    p.add(mesh);
    let ink = rgb(base).lerp_to_gamma(rgb(0x090e24), 0.54);
    let paper = rgb(light).lerp_to_gamma(Color32::WHITE, 0.88);
    let shadow = Color32::from_black_alpha(32);
    let surface = |r: Rect, radius: f32, color| {
        p.rect_filled(r.translate(vec2(0., 4. * s)), radius * s, shadow);
        p.rect_filled(r, radius * s, color);
    };
    match kind {
        0 => {
            let laptop = box_at(-10., -2., 96., 65.);
            surface(laptop, 6., ink);
            p.rect_filled(laptop.shrink(4. * s), 4. * s, rgb(edge));
            p.rect_filled(box_at(-10., 31., 112., 5.), 2. * s, paper);
            paint_brand_mark(p, box_at(-14., -2., 33., 33.));
            let phone = box_at(39., 8., 36., 65.);
            surface(phone, 7., ink);
            p.rect_filled(phone.shrink(3. * s), 5. * s, paper);
            p.rect_filled(box_at(39., -20., 12., 3.), s, ink);
            p.circle_filled(at(39., 9.), 10. * s, rgb(edge));
            paint_icon(
                p,
                box_at(39., 9., 13., 13.),
                IconKind::Check,
                Color32::WHITE,
            );
        }
        1 => {
            for (x, y, fill) in [(-22., 16., ink), (22., -16., paper)] {
                let c = at(x, y);
                let transform = egui::emath::Rot2::from_angle(-0.63);
                let mut points = vec![];
                for sign in [-1., 1.] {
                    for step in 0..=24 {
                        let a = std::f32::consts::PI * (step as f32 / 24. - 0.5);
                        points.push(
                            c + transform * (vec2(16. + 15. * a.cos(), 15. * a.sin()) * (sign * s)),
                        );
                    }
                }
                p.add(egui::Shape::closed_line(points, Stroke::new(9. * s, fill)));
            }
            p.line_segment([at(-14., 10.), at(14., -10.)], Stroke::new(6. * s, paper));
        }
        _ => {
            surface(box_at(0., 5., 86., 58.), 6., ink);
            p.rect_filled(box_at(-23., -25., 40., 16.), 6. * s, ink);
            surface(box_at(3., -8., 63., 63.), 5., paper);
            for i in 0..3 {
                p.rect_filled(box_at(-1., -29. + i as f32 * 7., 40., 2.5), s, rgb(light));
            }
            surface(box_at(0., 13., 88., 48.), 6., rgb(light));
            p.line_segment([at(0., 2.), at(0., 23.)], Stroke::new(3. * s, ink));
            p.add(egui::Shape::line(
                vec![at(-8., 15.), at(0., 23.), at(8., 15.)],
                Stroke::new(3. * s, ink),
            ));
        }
    }
}

fn option_border(p: &Palette, alpha: f32) -> Stroke {
    if high_contrast_enabled() {
        Stroke::new(1.5_f32, p.outline)
    } else if alpha > 0.001 {
        Stroke::new(
            1.0_f32,
            if p.is_dark {
                Color32::from_white_alpha((alpha * 190.0).clamp(0.0, 255.0) as u8)
            } else {
                Color32::from_black_alpha((alpha * 120.0).clamp(0.0, 255.0) as u8)
            },
        )
    } else {
        Stroke::NONE
    }
}

fn compact_reconnect_pill(ui: &mut egui::Ui, p: &Palette) -> egui::Response {
    compact_icon_pill(
        ui,
        IconKind::Refresh,
        "Reconnect",
        p.primary_container,
        p.on_primary_container,
        Stroke::NONE,
    )
}

fn segmented_pill_tab(
    ui: &mut egui::Ui,
    p: &Palette,
    selected: bool,
    label: &str,
    width: f32,
) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), Type::LabelMd.font(), p.on_surface);
    let size = egui::vec2(width, 24.);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
    });
    let hover = transition(ui.ctx(), resp.id.with("seg_hover"), resp.hovered());
    let active = transition(ui.ctx(), resp.id.with("seg_active"), selected);
    let bg = p
        .on_surface
        .gamma_multiply(0.07 * hover)
        .lerp_to_gamma(p.surface_container_highest, active);
    let fg = p
        .on_surface_variant
        .lerp_to_gamma(p.on_surface, active.max(hover * 0.5));
    ui.painter().rect_filled(rect, R_FULL, bg);
    ui.painter()
        .galley_with_override_text_color(rect.center() - galley.size() * 0.5, galley, fg);
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            R_FULL,
            Stroke::new(FOCUS, p.primary),
            egui::StrokeKind::Outside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn compact_icon_pill(
    ui: &mut egui::Ui,
    icon: IconKind,
    label: &str,
    fill: Color32,
    fg: Color32,
    stroke: Stroke,
) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), Type::LabelSm.font(), fg);
    let size = egui::vec2(galley.size().x + 36., 28.);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let hover = transition(ui.ctx(), resp.id.with("pill_hover"), resp.hovered());
    let amount = if resp.is_pointer_button_down_on() {
        0.16
    } else {
        hover * 0.08
    };
    ui.painter()
        .rect_filled(rect, R_FULL, fill.lerp_to_gamma(fg, amount));
    if stroke != Stroke::NONE {
        ui.painter()
            .rect_stroke(rect, R_FULL, stroke, egui::StrokeKind::Inside);
    }
    let ico_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 14., rect.center().y),
        Vec2::splat(13.),
    );
    paint_icon(ui.painter(), ico_rect, icon, fg);
    ui.painter().galley_with_override_text_color(
        egui::pos2(rect.left() + 24., rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(FOCUS),
            R_FULL,
            Stroke::new(FOCUS, fg),
            egui::StrokeKind::Outside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn copy_pill_button(ui: &mut egui::Ui, p: &Palette, copied: bool) -> egui::Response {
    let (icon, label, fg) = if copied {
        (IconKind::Check, "Copied", p.success)
    } else {
        (IconKind::Copy, "Copy", p.on_surface)
    };
    compact_icon_pill(
        ui,
        icon,
        label,
        p.surface_container_high,
        fg,
        option_border(p, active_look().border_alpha),
    )
}

fn retry_pill_button(ui: &mut egui::Ui, p: &Palette) -> egui::Response {
    compact_icon_pill(
        ui,
        IconKind::Refresh,
        "Retry",
        p.error_container,
        p.on_error_container,
        Stroke::NONE,
    )
}

/// Multi-line pastes, directory trees, fenced blocks, and logs render in a full
/// editorial-width frosted dark card with a header bar and one-click Copy.
fn is_multiline_code(text: &str) -> bool {
    text.lines().count() >= 3
        || text.trim_start().starts_with("```")
        || text.contains("├──")
        || text.contains("└──")
}

/// Short single- or two-line commands/paths stay compact and right-aligned in monospace.
fn is_inline_command(text: &str) -> bool {
    text.lines().any(|line| {
        let trimmed = line.trim_start();
        line.starts_with('\t')
            || trimmed.starts_with("git ")
            || trimmed.starts_with("cargo ")
            || trimmed.starts_with("npm ")
            || trimmed.starts_with("pnpm ")
            || trimmed.starts_with("python ")
            || trimmed.starts_with("rustc ")
            || trimmed.starts_with("pwsh ")
            || trimmed.starts_with("powershell ")
            || trimmed.starts_with("curl ")
            || trimmed.starts_with("docker ")
            || trimmed.contains(":\\")
    })
}

fn structured_card_title(item: &InboxItem) -> String {
    let prefix = if item.kind == "clipboard" {
        "Clipboard"
    } else {
        "Snippet"
    };
    let first = item
        .title
        .lines()
        .map(|l| l.trim_end_matches('\r').trim())
        .find(|l| !l.is_empty() && !l.starts_with("```"))
        .unwrap_or("Text");
    // Strip Windows/shell prompt prefixes like `C:\...\target\screenshots> tree /f`.
    let snippet = first
        .rsplit_once('>')
        .filter(|(_, tail)| !tail.trim().is_empty())
        .map(|(_, tail)| tail.trim())
        .unwrap_or(first);
    let truncated: String = if snippet.chars().count() > 36 {
        format!("{}…", snippet.chars().take(35).collect::<String>())
    } else {
        snippet.to_string()
    };
    format!("{prefix} · {truncated}")
}

#[test]
fn long_chat_reuses_offscreen_heights_and_preserves_the_last_row() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut app = MeldHopApp::from_profile(
        Arc::new(Runtime::new()?),
        root.path().to_owned(),
        None,
        vec![],
        None,
    )?;
    let ctx = egui::Context::default();
    configure_ui(&ctx);
    app.apply_theme(&ctx, ThemeMode::Dark);
    app.inbox_items = (0..500)
        .rev()
        .map(|id| InboxItem {
            id,
            title: format!("Message {id} {}", "longer text ".repeat((id % 11) as usize)),
            sender: String::new(),
            arrived: "2026-12-31 11:57:00".into(),
            file: None,
            kind: "text".into(),
            direction: if id % 2 == 0 { "sent" } else { "received" }.into(),
            size_bytes: None,
            receipt: "delivered".into(),
            receipt_detail: None,
            pinned: false,
            saved: false,
        })
        .collect::<Vec<_>>()
        .into();
    for size in [WINDOW_SIZE, MIN_WINDOW_SIZE] {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
        let frame = |app: &mut MeldHopApp| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| app.render_panels(ctx),
            )
        };
        frame(&mut app);
        for _ in 0..3 {
            let output = frame(&mut app);
            assert!(
                app.timeline.laid_out > 0 && app.timeline.laid_out < 40,
                "measured {}",
                app.timeline.laid_out
            );
            assert!(output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
                if t.galley.text().starts_with("Message 499 ") && s.clip_rect.intersect(screen).expand(1.).contains_rect(t.visual_bounding_rect()))));
        }
    }
    Ok(())
}
