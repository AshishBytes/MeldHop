//! One list of destinations feeds Settings and the global finder. Results
//! navigate to controls. They never change preferences or run an action.
use super::*;
use SettingsPage::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hit {
    pub page: SettingsPage,
    pub title: &'static str,
    pub category: bool,
}

const OPTIONS: &[(SettingsPage, &str, &str)] = &[
    (
        General,
        "Receive & LocalSend",
        "localsent nearby lan sharing alias",
    ),
    (
        General,
        "Quick Save",
        "localsend favorites automatically accept files",
    ),
    (
        General,
        "Receive PIN",
        "localsend localsent password passcode",
    ),
    (General, "Save destination", "localsend folder directory"),
    (
        General,
        "Allow browser uploads & messages",
        "web drop webdrop wifi guest reply files links",
    ),
    (
        General,
        "Web share auto-accept",
        "browser web drop approval",
    ),
    (
        General,
        "Save LAN & Web items to history",
        "localsend browser timeline",
    ),
    (
        General,
        "Verify SHA-256 checksums on receive",
        "localsend hash integrity",
    ),
    (
        General,
        "Create SHA-256 checksums when sending",
        "localsend hash integrity",
    ),
    (
        General,
        "Enable LocalSend v2 discovery",
        "localsent nearby scan multicast network port",
    ),
    (
        General,
        "Encrypt incoming LocalSend transfers",
        "encryption tls https http secure localsent",
    ),
    (
        General,
        "Auto-finish received transfers",
        "localsend automatic completion",
    ),
    (
        General,
        "Open on",
        "launch first start page workspace home default",
    ),
    (
        General,
        "Start with Windows",
        "startup login sign in automatic auto start boot launch",
    ),
    (
        General,
        "Close to tray",
        "minimize minimise background system tray exit hide",
    ),
    (
        General,
        "Sync clipboard text and images",
        "automatic copy paste share clipboard sync",
    ),
    (
        General,
        "Storage & workspace",
        "data mode location portable profile folder path installed",
    ),
    (
        Layout,
        "Keep mini window on top",
        "mini player miniplayer minimap compact floating widget always on top pin unpin ctrl m",
    ),
    (
        Layout,
        "Shrink to a pill",
        "mini window player miniplayer minimap hover compact collapse auto hide",
    ),
    (
        Layout,
        "Swipe to a corner",
        "mini window player miniplayer minimap bottom right screen move snap touchpad gestures",
    ),
    (
        Layout,
        "Center search bar",
        "centre search position title bar",
    ),
    (
        Layout,
        "Collapse sidebar",
        "hide expand navigation side bar icons",
    ),
    (
        Layout,
        "Tint background",
        "appearance accent color gradient",
    ),
    (Layout, "Smooth scrolling", "mouse wheel scroll animation"),
    (
        Accessibility,
        "Reduce motion",
        "disable animations smooth scrolling transitions",
    ),
    (
        Accessibility,
        "Text size",
        "font scale larger smaller zoom compact",
    ),
    (Accessibility, "High contrast borders", "outlines"),
    (
        Accessibility,
        "Spacious controls",
        "large spacing buttons touch",
    ),
    (Accessibility, "Always show ··· actions", "more menus hover"),
    (
        Accessibility,
        "Status labels and shapes",
        "online offline indicators",
    ),
    (
        Appearance,
        "Mode",
        "dark light system theme appearance night mode",
    ),
    (
        Appearance,
        "Accent color",
        "theme colour cobalt violet teal rose amber graphite",
    ),
    (Appearance, "Custom color", "hex colour theme picker"),
    (Appearance, "Saved themes", "save restore theme presets"),
    (
        QuickAccess,
        "Share Wi-Fi link",
        "wifi local network browser lan share file web drop qr folder phone no app media remote",
    ),
    (QuickAccess, "Request folder", "phone access"),
    (QuickAccess, "Received files", "downloads local folder"),
    (QuickAccess, "Send clipboard", "paste share image text"),
    (
        QuickAccess,
        "Pair QR",
        "pairing connect new phone add device scan",
    ),
    (About, "Updates", "check update version releases download"),
    (About, "Font licenses", "licences typefaces"),
    (About, "Planned connections", "transports bluetooth usb"),
];

pub(super) fn normalize(input: &str) -> String {
    input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(super) fn matches(title: &str, tags: &str, query: &str) -> bool {
    let title = normalize(title);
    query
        .split_whitespace()
        .all(|word| title.contains(word) || tags.contains(word))
}

pub(super) fn results(query: &str) -> Vec<Hit> {
    let query = normalize(query);
    let q = query.strip_prefix("settings ").unwrap_or(&query);
    let mut hits = Vec::new();
    for page in SettingsPage::ALL {
        let tags = match page {
            Shortcuts => "hotkeys keyboard keys navigation paste refresh rename delete",
            Appearance => "appearance look and feel",
            Accessibility => "easy access",
            _ => "",
        };
        if q == "settings" || matches(page.title(), tags, q) {
            hits.push(Hit {
                page,
                title: page.title(),
                category: true,
            });
        }
    }
    if !q.is_empty() && q != "settings" {
        for &(page, title, tags) in OPTIONS {
            let words = format!("{} {}", normalize(page.title()), tags);
            if matches(title, &words, q) {
                hits.push(Hit {
                    page,
                    title,
                    category: false,
                });
            }
        }
        hits.sort_by_cached_key(|h| {
            let title = normalize(h.title);
            if title == q {
                0
            } else if title.starts_with(q) {
                1
            } else if matches(&title, "", q) {
                2
            } else if h.category {
                3
            } else if q.split_whitespace().any(|word| title.contains(word)) {
                4
            } else {
                5
            }
        });
    }
    hits
}

#[derive(Clone)]
struct Jump {
    label: &'static str,
    started: Option<f64>,
}

fn jump_id() -> egui::Id {
    egui::Id::new("settings_jump")
}

pub(super) fn reset(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Jump>(jump_id()));
}

impl MeldHopApp {
    pub(super) fn open_setting(&mut self, ctx: &egui::Context, hit: Hit) {
        self.tab = NavTab::Settings;
        self.settings_page = hit.page;
        self.navigation.settings_query.clear();
        self.navigation.settings_selection = 0;
        ctx.memory_mut(|m| m.stop_text_input());
        reset(ctx);
        if !hit.category {
            ctx.data_mut(|d| {
                d.insert_temp(
                    jump_id(),
                    Jump {
                        label: hit.title,
                        started: None,
                    },
                )
            });
        }
        ctx.request_repaint();
    }
}

// Resolve against the real row after layout. This also works at large text
// sizes and when the destination starts below the visible scroll area.
pub(super) fn mark(ui: &egui::Ui, title: &str, response: &egui::Response) {
    let Some(mut jump) = ui.ctx().data(|d| d.get_temp::<Jump>(jump_id())) else {
        return;
    };
    if jump.label != title || ui.is_sizing_pass() {
        return;
    }
    let now = ui.input(|i| i.time);
    let start = *jump.started.get_or_insert_with(|| {
        response.scroll_to_me_animation(
            Some(egui::Align::Center),
            egui::style::ScrollAnimation::none(),
        );
        now
    });
    if now >= start + 2. {
        reset(ui.ctx());
        return;
    }
    if start == now {
        ui.ctx().data_mut(|d| d.insert_temp(jump_id(), jump));
        ui.ctx().request_repaint_after(Duration::from_secs(2));
    }
    ui.painter().rect_stroke(
        response.rect.expand(4.),
        R_CHIP,
        Stroke::new(1.6_f32, ui.visuals().hyperlink_color),
        egui::StrokeKind::Outside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn searches_visible_labels_and_common_names() {
        for &(_, title, _) in OPTIONS {
            assert_eq!(results(title)[0].title, title);
        }
        for (query, label) in [
            ("mini player", "Keep mini window on top"),
            ("minimap hover", "Shrink to a pill"),
            ("mini window swipe", "Swipe to a corner"),
            ("mini player bottom right", "Swipe to a corner"),
            ("startup", "Start with Windows"),
            ("localsent pin", "Receive PIN"),
            ("web drop uploads", "Allow browser uploads & messages"),
            ("localsend scan", "Enable LocalSend v2 discovery"),
            ("DARK MODE", "Mode"),
            ("pin mini", "Keep mini window on top"),
            ("settings high-contrast", "High contrast borders"),
            ("clipboard sync", "Sync clipboard text and images"),
            ("close to tray", "Close to tray"),
            ("text size", "Text size"),
            ("wifi link", "Share Wi-Fi link"),
            ("link wifi", "Share Wi-Fi link"),
            ("wi-fi link", "Share Wi-Fi link"),
        ] {
            assert_eq!(results(query)[0].title, label, "{query}");
        }
        assert!(results("not a real setting").is_empty());
    }
}
