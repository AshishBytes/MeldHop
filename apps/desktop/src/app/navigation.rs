use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsPage {
    #[default]
    General,
    QuickAccess,
    Shortcuts,
    Appearance,
    Layout,
    Accessibility,
    About,
}

impl SettingsPage {
    pub const ALL: [Self; 7] = [
        Self::General,
        Self::QuickAccess,
        Self::Shortcuts,
        Self::Appearance,
        Self::Layout,
        Self::Accessibility,
        Self::About,
    ];

    pub fn group(self) -> &'static str {
        match self {
            Self::General | Self::QuickAccess | Self::Shortcuts => "App",
            Self::Appearance | Self::Layout | Self::Accessibility => "Look and feel",
            Self::About => "MeldHop",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::QuickAccess => "Quick access",
            Self::Shortcuts => "Shortcuts",
            Self::Appearance => "Themes",
            Self::Layout => "Layout",
            Self::Accessibility => "Accessibility",
            Self::About => "About & updates",
        }
    }

    pub fn icon(self) -> IconKind {
        match self {
            Self::General => IconKind::Settings,
            Self::QuickAccess => IconKind::Grid,
            Self::Shortcuts => IconKind::Keyboard,
            Self::Appearance => IconKind::Colors,
            Self::Layout => IconKind::Layout,
            Self::Accessibility => IconKind::Accessibility,
            Self::About => IconKind::Info,
        }
    }
}

pub(super) fn settings_id() -> egui::Id {
    egui::Id::new("settings_dialog")
}

// Navigation only records destinations. Never retain a peer, file path,
// pairing invitation, or an action that could be replayed on Back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Workspace(WorkspaceSubView, bool),
    Files(FilesSubTab, bool),
    Devices,
    Remote,
    Settings(SettingsPage),
}

impl Page {
    fn current(app: &MeldHopApp) -> Self {
        match app.tab {
            NavTab::Workspace => Self::Workspace(app.workspace_subview, app.saved_only),
            NavTab::Files => Self::Files(app.files_tab, app.files_split_view),
            NavTab::Devices => Self::Devices,
            NavTab::Remote => Self::Remote,
            NavTab::Settings => Self::Settings(app.settings_page),
        }
    }

    fn open(self, app: &mut MeldHopApp, ctx: &egui::Context) {
        app.tab = match self {
            Self::Workspace(view, saved) => {
                app.workspace_subview = view;
                app.saved_only = saved;
                NavTab::Workspace
            }
            Self::Files(tab, split) => {
                app.files_tab = tab;
                app.files_split_view = split;
                if matches!(
                    tab,
                    FilesSubTab::PairedDevice
                        | FilesSubTab::FolderSync
                        | FilesSubTab::SharedFolders
                ) {
                    app.maybe_fetch_phone_roots(ctx);
                }
                NavTab::Files
            }
            Self::Devices => NavTab::Devices,
            Self::Remote => NavTab::Remote,
            Self::Settings(page) => {
                app.settings_page = page;
                NavTab::Settings
            }
        };
        ctx.request_repaint();
    }

    fn icon(self) -> IconKind {
        match self {
            Self::Workspace(WorkspaceSubView::Clipboard, _) => IconKind::Clipboard,
            Self::Workspace(WorkspaceSubView::History, _) => IconKind::History,
            Self::Workspace(_, true) => IconKind::Bookmark,
            Self::Workspace(..) => IconKind::Workspace,
            Self::Files(..) => IconKind::Files,
            Self::Devices => IconKind::Devices,
            Self::Remote => IconKind::Remote,
            Self::Settings(page) => page.icon(),
        }
    }
}

const DESTINATIONS: &[(&str, &str, Page)] = &[
    (
        "Workspace",
        "chat notes messages send",
        Page::Workspace(WorkspaceSubView::Chat, false),
    ),
    (
        "Saved messages",
        "bookmarks chat",
        Page::Workspace(WorkspaceSubView::Chat, true),
    ),
    (
        "Clipboard history",
        "copy paste",
        Page::Workspace(WorkspaceSubView::Clipboard, false),
    ),
    (
        "Transfer history",
        "sent received queue receipt",
        Page::Workspace(WorkspaceSubView::History, false),
    ),
    (
        "Files · Paired device",
        "browse phone",
        Page::Files(FilesSubTab::PairedDevice, false),
    ),
    (
        "Files · This device",
        "pc local browse",
        Page::Files(FilesSubTab::ThisDevice, false),
    ),
    (
        "Files · Split view",
        "two panes",
        Page::Files(FilesSubTab::PairedDevice, true),
    ),
    (
        "Folder permissions",
        "files shared folders",
        Page::Files(FilesSubTab::SharedFolders, false),
    ),
    (
        "Folder sync",
        "files backup",
        Page::Files(FilesSubTab::FolderSync, false),
    ),
    (
        "Downloads",
        "files links",
        Page::Files(FilesSubTab::Downloads, false),
    ),
    ("Devices", "pair qr permissions connection", Page::Devices),
    ("Remote control", "devices touchpad keyboard", Page::Remote),
];

#[derive(Default)]
pub(super) struct Navigation {
    stack: Vec<Page>,
    cursor: usize,
    pub finder: Option<Finder>,
    pub settings_query: String,
    pub settings_selection: usize,
}

#[derive(Default)]
pub(super) struct Finder {
    query: String,
    selected: usize,
}

impl Navigation {
    fn record(&mut self, page: Page) {
        if self.stack.get(self.cursor) == Some(&page) {
            return;
        }
        // Switching categories should never require several presses of Back
        // to get out of the dialog.
        if matches!(page, Page::Settings(_)) {
            if matches!(self.stack.get(self.cursor), Some(Page::Settings(_))) {
                self.stack[self.cursor] = page;
                return;
            }
        } else {
            self.settings_query.clear();
        }
        self.stack.truncate(self.cursor + 1);
        if self.stack.len() >= 48 {
            self.stack.remove(0);
        }
        self.cursor = self.stack.len();
        self.stack.push(page);
    }

    pub fn background_tab(&self) -> NavTab {
        self.stack
            .iter()
            .take(self.cursor + 1)
            .rev()
            .find_map(|page| match page {
                Page::Workspace(..) => Some(NavTab::Workspace),
                Page::Files(..) => Some(NavTab::Files),
                Page::Devices => Some(NavTab::Devices),
                Page::Remote => Some(NavTab::Remote),
                Page::Settings(_) => None,
            })
            .unwrap_or(NavTab::Workspace)
    }

    pub fn can_go(&self, forward: bool) -> bool {
        if forward {
            self.cursor + 1 < self.stack.len()
        } else {
            self.cursor > 0
        }
    }
}

impl MeldHopApp {
    pub(super) fn close_settings(&mut self, ctx: &egui::Context) {
        self.navigation.settings_query.clear();
        self.navigation.settings_selection = 0;
        search::reset(ctx);
        self.tab = self.navigation.background_tab();
        // The underlying view is still mounted. Don't fetch a folder again on close.
        if self.navigation.can_go(false) {
            self.navigation.cursor -= 1;
        }
        ctx.request_repaint();
    }

    pub(super) fn go(&mut self, ctx: &egui::Context, forward: bool) {
        if self.tab == NavTab::Settings && !forward {
            self.close_settings(ctx);
        } else if self.navigation.can_go(forward) {
            if forward {
                self.navigation.cursor += 1;
            } else {
                self.navigation.cursor -= 1;
            }
            self.navigation.stack[self.navigation.cursor].open(self, ctx);
        }
    }

    pub(super) fn navigation_keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        self.navigation.record(Page::current(self));
        // Always give approval prompts and native dialogs priority.
        if self.control.is_some()
            || self.control_session_req.is_some()
            || self.control_power_confirm.is_some()
            || self.approval.is_some()
            || self.preview_modal.is_some()
            || self.clipboard_modal.is_some()
        {
            self.navigation.finder = None;
            return;
        }
        if ctx.memory(|m| {
            m.top_modal_layer().is_some_and(|layer| {
                layer.id != settings_id() && layer.id != egui::Id::new("find_page")
            })
        }) || egui::Popup::is_any_open(ctx)
        {
            return;
        }
        let pressed = |mods, key| ctx.input_mut(|i| i.consume_key(mods, key));
        if self.mini.active() {
            if self.mini.reviewing && pressed(Modifiers::NONE, Key::Escape) {
                self.mini.reviewing = false;
            } else if pressed(Modifiers::COMMAND, Key::M) || pressed(Modifiers::NONE, Key::Escape) {
                self.leave_mini(ctx);
            }
            return;
        }
        if self.tab != NavTab::Settings
            && self.navigation.finder.is_none()
            && pressed(Modifiers::COMMAND, Key::M)
        {
            self.enter_mini(ctx);
        } else if pressed(Modifiers::COMMAND, Key::K) {
            self.navigation.settings_query.clear();
            self.navigation.finder = self.navigation.finder.is_none().then(Finder::default);
        } else if self.navigation.finder.is_none() {
            if pressed(Modifiers::COMMAND, Key::Comma) {
                if self.tab == NavTab::Settings {
                    self.close_settings(ctx);
                } else {
                    Page::Settings(self.settings_page).open(self, ctx);
                }
            } else if pressed(Modifiers::ALT, Key::ArrowLeft) {
                self.go(ctx, false);
            } else if pressed(Modifiers::ALT, Key::ArrowRight) {
                self.go(ctx, true);
            }
        }
    }

    pub(super) fn render_finder(&mut self, ctx: &egui::Context, remote_active: bool) {
        let Some(finder) = &mut self.navigation.finder else {
            return;
        };
        let p = self.palette;
        let mut open = None;
        let mut close = false;
        let mut disconnect = false;
        let id = egui::Id::new("find_page");
        let modal = egui::Modal::new(id)
            .backdrop_color(SCRIM)
            .area(
                egui::Modal::default_area(id)
                    .fade_in(!self.accessibility.reduce_motion)
                    .anchor(egui::Align2::CENTER_TOP, egui::vec2(0., TOP_BAR + LG)),
            )
            .frame(
                egui::Frame::popup(&ctx.style())
                    .fill(p.surface)
                    .inner_margin(MD as i8)
                    .corner_radius(R_LG),
            )
            .show(ctx, |ui| {
                ui.set_width(532_f32.min(ctx.viewport_rect().width() - 2. * XL));
                if remote_active {
                    disconnect = components::danger_button(ui, &p, "Disconnect remote").clicked();
                }
                let key = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
                let up = key(egui::Key::ArrowUp);
                let down = key(egui::Key::ArrowDown);
                let enter = key(egui::Key::Enter);
                close = key(egui::Key::Escape);
                let input = ui
                    .horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(XL), egui::Sense::hover());
                        paint_icon(ui.painter(), r, IconKind::Search, p.primary);
                        let input = ui.add(
                            egui::TextEdit::singleline(&mut finder.query)
                                .frame(false)
                                .font(Type::TitleMd.font())
                                .hint_text("Find a page or setting")
                                .desired_width(ui.available_width() - 64.),
                        );
                        if components::secondary_button(ui, &p, "Esc").clicked() {
                            close = true;
                        }
                        input
                    })
                    .inner;
                input.request_focus();
                let query = search::normalize(&finder.query);
                let results: Vec<_> = DESTINATIONS
                    .iter()
                    .filter(|(title, tags, _)| search::matches(title, tags, &query))
                    .map(|&(title, _, page)| (title, page, None))
                    .chain(
                        search::results(&query)
                            .into_iter()
                            .map(|hit| (hit.title, Page::Settings(hit.page), Some(hit))),
                    )
                    .collect();
                if input.changed() {
                    finder.selected = 0;
                }
                if results.is_empty() {
                    ui.label(
                        RichText::new("No matching pages or settings")
                            .role(Type::BodyMd)
                            .color(p.on_surface_variant),
                    );
                    return;
                }
                if up {
                    finder.selected = (finder.selected + results.len() - 1) % results.len();
                }
                if down {
                    finder.selected = (finder.selected + 1) % results.len();
                }
                if enter {
                    open = Some(results[finder.selected]);
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(
                        (ctx.viewport_rect().height() - if remote_active { 260. } else { 205. })
                            .min(376.),
                    )
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = XS;
                        let mut last_group = "";
                        for (index, &(title, page, hit)) in results.iter().enumerate() {
                            let group = if matches!(page, Page::Settings(_)) {
                                "SETTINGS"
                            } else {
                                "PAGES"
                            };
                            if group != last_group {
                                ui.add_space(XS);
                                ui.label(
                                    RichText::new(group)
                                        .role(Type::LabelMd)
                                        .color(p.on_surface_variant),
                                );
                                last_group = group;
                            }
                            let selected = finder.selected == index;
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), ROW),
                                egui::Sense::click(),
                            );
                            resp.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::WidgetType::SelectableLabel,
                                    true,
                                    selected,
                                    title,
                                )
                            });
                            if selected || resp.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    R_CHIP,
                                    if selected {
                                        p.secondary_container
                                    } else {
                                        p.surface_container
                                    },
                                );
                            }
                            let fg = if selected {
                                p.on_secondary_container
                            } else {
                                p.on_surface
                            };
                            paint_icon(
                                ui.painter(),
                                egui::Rect::from_center_size(
                                    rect.left_center() + egui::vec2(ICON, 0.),
                                    Vec2::splat(ICON),
                                ),
                                page.icon(),
                                fg,
                            );
                            ui.painter().text(
                                rect.left_center() + egui::vec2(ROW, 0.),
                                egui::Align2::LEFT_CENTER,
                                title,
                                Type::LabelLg.font(),
                                fg,
                            );
                            if let Some(hit) = hit.filter(|h| !h.category) {
                                let label = hit.page.title();
                                let painter = ui.painter();
                                let width = |s: &str, role: Type| {
                                    painter
                                        .layout_no_wrap(s.to_owned(), role.font(), fg)
                                        .size()
                                        .x
                                };
                                if width(title, Type::LabelLg) + width(label, Type::BodySm)
                                    < rect.width() - 70.
                                {
                                    painter.text(
                                        rect.right_center() - egui::vec2(MD, 0.),
                                        egui::Align2::RIGHT_CENTER,
                                        label,
                                        Type::BodySm.font(),
                                        fg.gamma_multiply(0.78),
                                    );
                                }
                            }
                            if selected && (up || down || input.changed()) {
                                resp.scroll_to_me(None);
                            }
                            if resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                open = Some((title, page, hit));
                            }
                        }
                    });
                ui.label(
                    RichText::new("↑ ↓  Navigate     Enter  Open     Esc  Close")
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
            });
        if disconnect {
            self.disconnect_remote(ctx);
        }
        if close || modal.should_close() || open.is_some() {
            self.navigation.finder = None;
            if let Some((_, page, hit)) = open {
                if let Some(hit) = hit {
                    self.open_setting(ctx, hit);
                } else {
                    page.open(self, ctx);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers};

    fn key(modifiers: Modifiers, key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn frame(app: &mut MeldHopApp, ctx: &egui::Context, events: Vec<Event>) {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    MIN_WINDOW_SIZE.into(),
                )),
                events,
                ..Default::default()
            },
            |ctx| app.render_panels(ctx),
        );
    }

    #[test]
    fn finder_and_history_keep_drafts_and_do_not_execute_commands() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut app = MeldHopApp::from_profile(
            Arc::new(Runtime::new()?),
            temp.path().to_owned(),
            None,
            vec![],
            None,
        )?;
        let ctx = egui::Context::default();
        configure_ui(&ctx);
        app.apply_theme(&ctx, ThemeMode::Light);
        app.compose_text = "draft".into();
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![key(Modifiers::COMMAND, Key::K)]);
        assert!(app.navigation.finder.is_some());
        frame(&mut app, &ctx, vec![Event::Text("settings".into())]);
        frame(&mut app, &ctx, vec![key(Modifiers::NONE, Key::ArrowDown)]);
        frame(&mut app, &ctx, vec![key(Modifiers::NONE, Key::ArrowUp)]);
        frame(&mut app, &ctx, vec![key(Modifiers::NONE, Key::Enter)]);
        assert!(app.navigation.finder.is_none());
        assert_eq!(app.tab, NavTab::Settings);
        assert_eq!(app.settings_page, SettingsPage::General);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![key(Modifiers::ALT, Key::ArrowLeft)]);
        assert_eq!(app.tab, NavTab::Workspace);
        frame(&mut app, &ctx, vec![key(Modifiers::ALT, Key::ArrowRight)]);
        assert_eq!(app.tab, NavTab::Settings);
        assert_eq!(app.settings_page, SettingsPage::General);
        frame(&mut app, &ctx, vec![key(Modifiers::COMMAND, Key::K)]);
        frame(&mut app, &ctx, vec![Event::Text("no such setting".into())]);
        frame(&mut app, &ctx, vec![key(Modifiers::NONE, Key::Enter)]);
        assert!(app.navigation.finder.is_some());
        frame(&mut app, &ctx, vec![key(Modifiers::NONE, Key::Escape)]);
        assert!(app.navigation.finder.is_none());
        assert_eq!(app.compose_text, "draft");
        assert!(!app.shared_clipboard);
        assert!(app.inbox_items.is_empty());
        Ok(())
    }

    #[test]
    fn settings_search_opens_the_category_and_escape_returns_to_the_same_view() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut app = MeldHopApp::from_profile(
            Arc::new(Runtime::new()?),
            temp.path().to_owned(),
            None,
            vec![],
            None,
        )?;
        let ctx = egui::Context::default();
        configure_ui(&ctx);
        app.apply_theme(&ctx, ThemeMode::Light);
        app.tab = NavTab::Files;
        app.files_tab = FilesSubTab::Downloads;
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![key(Modifiers::COMMAND, Key::Comma)]);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.tab, NavTab::Settings);
        frame(
            &mut app,
            &ctx,
            vec![key(Modifiers::NONE, Key::Slash), Event::Text("/".into())],
        );
        frame(&mut app, &ctx, vec![Event::Text("smooth scrolling".into())]);
        assert_eq!(app.navigation.settings_query, "smooth scrolling");
        frame(&mut app, &ctx, vec![key(Modifiers::NONE, Key::Enter)]);
        assert_eq!(app.settings_page, SettingsPage::Layout);
        assert!(app.navigation.settings_query.is_empty());
        frame(&mut app, &ctx, vec![key(Modifiers::NONE, Key::Escape)]);
        assert_eq!(app.tab, NavTab::Files);
        assert_eq!(app.files_tab, FilesSubTab::Downloads);
        assert!(app.accessibility.smooth_scrolling);
        Ok(())
    }

    #[test]
    fn settings_results_support_arrows_escape_and_finder_without_toggling() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut app = MeldHopApp::from_profile(
            Arc::new(Runtime::new()?),
            temp.path().to_owned(),
            None,
            vec![],
            None,
        )?;
        let ctx = egui::Context::default();
        configure_ui(&ctx);
        app.apply_theme(&ctx, ThemeMode::Dark);
        app.tab = NavTab::Settings;
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![key(Modifiers::COMMAND, Key::F)]);
        frame(&mut app, &ctx, vec![Event::Text("nothing here".into())]);
        frame(&mut app, &ctx, vec![key(Modifiers::NONE, Key::Enter)]);
        assert_eq!(app.navigation.settings_query, "nothing here");
        frame(&mut app, &ctx, vec![key(Modifiers::NONE, Key::Escape)]);
        assert_eq!(app.tab, NavTab::Settings);
        assert!(app.navigation.settings_query.is_empty());
        frame(&mut app, &ctx, vec![Event::Text("clipboard".into())]);
        frame(&mut app, &ctx, vec![key(Modifiers::NONE, Key::ArrowDown)]);
        assert_eq!(app.navigation.settings_selection, 1);
        frame(&mut app, &ctx, vec![key(Modifiers::NONE, Key::Enter)]);
        assert_eq!(app.settings_page, SettingsPage::QuickAccess);
        assert!(!app.shared_clipboard);
        assert!(app.clipboard_modal.is_none());
        frame(&mut app, &ctx, vec![key(Modifiers::COMMAND, Key::K)]);
        frame(&mut app, &ctx, vec![Event::Text("mini player".into())]);
        frame(&mut app, &ctx, vec![key(Modifiers::NONE, Key::Enter)]);
        assert_eq!(app.settings_page, SettingsPage::Layout);
        assert!(app.accessibility.pin_mini);
        assert!(!app.mini.active());
        Ok(())
    }

    #[test]
    fn clicking_the_settings_search_icon_and_result_opens_the_requested_control() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut app = MeldHopApp::from_profile(
            Arc::new(Runtime::new()?),
            temp.path().to_owned(),
            None,
            vec![],
            None,
        )?;
        let ctx = egui::Context::default();
        configure_ui(&ctx);
        app.apply_theme(&ctx, ThemeMode::Dark);
        app.tab = NavTab::Settings;
        app.compose_text = "keep this draft".into();
        for _ in 0..4 {
            frame(&mut app, &ctx, vec![]);
        }
        let click = |app: &mut MeldHopApp, pos| {
            frame(app, &ctx, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    app,
                    &ctx,
                    vec![Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
        };
        click(&mut app, egui::pos2(45., 53.));
        frame(&mut app, &ctx, vec![Event::Text("pin mini".into())]);
        assert_eq!(app.navigation.settings_query, "pin mini");
        click(&mut app, egui::pos2(355., 118.));
        assert_eq!(app.settings_page, SettingsPage::Layout);
        assert!(app.navigation.settings_query.is_empty());
        assert!(app.accessibility.pin_mini);
        assert_eq!(app.compose_text, "keep this draft");
        Ok(())
    }

    #[test]
    fn launch_and_sidebar_preferences_survive_reopening() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let runtime = Arc::new(Runtime::new()?);
        let load = || {
            MeldHopApp::from_profile(runtime.clone(), temp.path().to_owned(), None, vec![], None)
        };
        let mut app = load()?;
        assert_eq!(app.tab, NavTab::Workspace);
        app.save_start_page(NavTab::Devices);
        app.toggle_sidebar();
        drop(app);
        let app = load()?;
        assert_eq!(app.tab, NavTab::Devices);
        assert!(app.sidebar_collapsed);
        storage::set_setting(&app.db, "start_page", "unknown")?;
        drop(app);
        assert_eq!(load()?.tab, NavTab::Workspace);
        Ok(())
    }

    #[test]
    fn motion_interpolates_and_reduced_motion_settles_immediately() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("hover");
        let p = Accent::Cobalt.palette(true);
        apply_visuals(&ctx, &p);
        let sample = |time, value| {
            let mut result = 0.;
            let _ = ctx.run(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| {
                    result = transition(ctx, id, value);
                },
            );
            result
        };
        assert_eq!(sample(0., false), 0.);
        let t = sample(0.03, true);
        assert!(t > 0. && t < 1.);
        assert!(sample(0.06, false) < t);
        apply_accessibility(
            &ctx,
            &p,
            &AccessibilityPrefs {
                reduce_motion: true,
                ..Default::default()
            },
        );
        assert_eq!(sample(0.07, true), 1.);
        assert_eq!(sample(0.08, false), 0.);
    }
}
