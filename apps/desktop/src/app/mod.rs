use std::{
    collections::HashMap,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use anyhow::Result;
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, Vec2};
use meldhop_protocol::{FolderListing, Peer, RemoteRoot, Share};
use meldhop_transfer::trusted::{self, Identity};
use rusqlite::Connection;
use tokio::{runtime::Runtime, sync::oneshot, task::JoinHandle};
use walkdir::WalkDir;

use crate::{
    net::{self, AppEvent, Events, LocalInterface, TransportKind},
    storage::{
        self, ClipboardEntry, DownloadHandoffEntry, InboxItem, ItemCategory, SyncPair, format_bytes,
    },
};

mod chrome;
pub mod components;
pub mod composer;
pub mod conversations;
pub mod devices;
pub mod downloads;
pub mod files;
mod icons;
mod localsend_ui;
mod mini;
pub mod navigation;
use navigation::SettingsPage;
pub mod permissions;
pub mod remote;
mod search;
pub mod settings;
pub mod state;
pub mod sync;
pub mod theme;
pub mod theme_file;
pub mod transfers;
pub mod visual;
pub mod workspace;

#[allow(unused_imports)]
pub use state::{
    ActiveTransfer, ClipboardModalDraft, CopyFeedbackTarget, DirectionFilter, FileBrowseFilter,
    FileSort, FilesSubTab, InFlightItem, InboxFilter, MeldHopApp, NavTab, PreviewModal,
    RetryPayload, Startup, SyncFolderStats, WorkspaceSubView,
};
pub use theme::*;

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn failed_startup_keeps_workspace_closed_until_retry() -> Result<()> {
        let mut state = Startup {
            runtime: Arc::new(Runtime::new()?),
            workspace: None,
            secure_storage_error: false,
        };
        state.apply_result(Err(keyring::Error::NoEntry.into()));
        assert!(state.workspace.is_none() && state.secure_storage_error);
        let temp = tempfile::tempdir()?;
        state.apply_result(MeldHopApp::from_profile(
            state.runtime.clone(),
            temp.path().to_owned(),
            None,
            vec![],
            None,
        ));
        assert!(state.workspace.is_some());
        Ok(())
    }

    #[test]
    fn stale_phone_events_cannot_restore_revoked_data() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = MeldHopApp::from_profile(
            Arc::new(Runtime::new()?),
            dir.path().to_owned(),
            None,
            vec![],
            None,
        )?;
        let ctx = egui::Context::default();
        app.peer_features = Some(meldhop_protocol::Features {
            phone_status: true,
            notifications: true,
            contacts: true,
            calls: true,
            ..Default::default()
        });
        app.peer_permissions.allow_phone_contacts = true;
        let events = app.events(&ctx);
        events.send(AppEvent::PhoneSummary(
            meldhop_protocol::PhoneSummaryPayload {
                contacts: vec![Default::default()],
                active_call_state: Some("Idle".into()),
                ..Default::default()
            },
        ));
        events.send(AppEvent::SensitivePreviewResult {
            item_id: "test".into(),
            ok: true,
            preview: "private".into(),
        });
        events.send(AppEvent::PhoneStatus("private".into()));
        app.poll_events(&ctx);
        let summary = app.phone_summary.as_ref().unwrap();
        assert_eq!(summary.contacts.len(), 1);
        assert!(summary.active_call_state.is_none());
        assert!(app.ephemeral_preview.is_none() && app.device_response.is_empty());
        app.requesting_control = true;
        app.remote_client_session_id = Some("previous".into());
        events.send(AppEvent::PeerFeatures(Default::default()));
        events.send(AppEvent::RemoteClientSession {
            request: app.control_request,
            session_id: Some("late".into()),
            message: "connected".into(),
        });
        app.poll_events(&ctx);
        assert!(app.phone_summary.is_none());
        assert!(!app.requesting_control && app.remote_client_session_id.is_none());
        app.remote_client_session_id = Some("new".into());
        events.send(AppEvent::RemoteFeedback {
            session_id: "previous".into(),
            ended: true,
            message: "ended".into(),
        });
        app.poll_events(&ctx);
        assert_eq!(app.remote_client_session_id.as_deref(), Some("new"));
        assert!(app.device_response.is_empty());
        Ok(())
    }

    #[test]
    fn revoke_clears_browser_and_rejects_late_results() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = MeldHopApp::from_profile(
            Arc::new(Runtime::new()?),
            dir.path().to_owned(),
            None,
            vec![],
            None,
        )?;
        let ctx = egui::Context::default();
        let events = app.events(&ctx);
        let grant = meldhop_protocol::RemoteRoot {
            id: "documents".into(),
            name: "Documents".into(),
            writable: true,
        };
        let listing = meldhop_protocol::FolderListing {
            root_id: grant.id.clone(),
            ..Default::default()
        };
        app.phone_current_root = Some(grant.clone());
        events.send(AppEvent::PhoneRoots(vec![grant]));
        events.send(AppEvent::PhoneFolder(listing.clone()));
        app.poll_events(&ctx);
        assert!(app.phone_listing.is_some());
        app.phone_breadcrumbs.push(("id".into(), "sentinel".into()));
        app.file_search = "sentinel".into();
        app.selected_file_ids.insert("id".into());
        events.send(AppEvent::PhoneRoots(vec![]));
        events.send(AppEvent::PhoneFolder(listing));
        app.poll_events(&ctx);
        assert!(app.phone_current_root.is_none() && app.phone_listing.is_none());
        assert!(app.phone_breadcrumbs.is_empty() && app.selected_file_ids.is_empty());
        assert!(app.file_search.is_empty());
        Ok(())
    }

    #[test]
    fn navigate_all_views_with_offline_peer_and_keep_draft() -> Result<()> {
        use egui_kittest::{Harness, kittest::Queryable};

        let _session = crate::device::CONTROL_SESSION_TEST.lock().unwrap();
        let dir = tempfile::tempdir()?;
        let phone = Identity::create("Offline phone".into())?.peer;
        let mut app = MeldHopApp::from_profile(
            Arc::new(Runtime::new()?),
            dir.path().to_owned(),
            Some(phone.clone()),
            vec![phone],
            None,
        )?;
        app.tab = NavTab::Workspace;
        app.compose_text = "Keep this unsent".into();
        let mut configured = false;
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280., 800.))
            .build_state(
                move |ctx, app: &mut MeldHopApp| {
                    if !configured {
                        // egui applies set_fonts at the beginning of the next pass.
                        configure_ui(ctx);
                        configured = true;
                        ctx.request_repaint();
                        return;
                    }
                    app.render_panels(ctx);
                },
                app,
            );
        harness.run_steps(3);
        assert!(!harness.state().is_peer_online());
        assert!(harness.query_all_by_label("Reconnect").next().is_some());
        for (button, expected) in [
            ("Files", NavTab::Files),
            ("Devices", NavTab::Devices),
            ("Remote control", NavTab::Remote),
            ("Settings", NavTab::Settings),
            ("Workspace", NavTab::Workspace),
        ] {
            // Sidebar controls precede same-named content filters in the tree.
            harness
                .query_all_by_label(button)
                .next()
                .unwrap_or_else(|| panic!("Missing navigation control {button}"))
                .click();
            harness.run_steps(4);
            assert_eq!(harness.state().tab, expected, "after clicking {button}");
            assert_eq!(harness.state().compose_text, "Keep this unsent");
            assert!(!harness.state().is_peer_online());
            if expected == NavTab::Settings {
                harness.get_by_label("Close settings").click();
                harness.run_steps(4);
                assert_eq!(harness.state().tab, NavTab::Remote);
            }
            if expected == NavTab::Remote {
                assert!(harness.query_all_by_label("Reconnect").next().is_some());
                harness.get_by_label("Request phone session").click();
                harness.run_steps(3);
                assert!(!harness.state().requesting_control);
                assert!(harness.state().remote_client_session_id.is_none());
            }
        }
        Ok(())
    }

    #[test]
    fn desktop_layout_and_draft_at_multiple_sizes_and_themes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let peer = Identity::create("My Nord".into())?.peer;
        let mut app = MeldHopApp::from_profile(
            Arc::new(Runtime::new()?),
            dir.path().to_owned(),
            Some(peer.clone()),
            vec![peer],
            None,
        )?;
        let ctx = egui::Context::default();
        configure_ui(&ctx);
        app.compose_text = "Here’s the latest project brief.".to_string();
        let pdf = dir.path().join("Project_Brief_v2.pdf");
        std::fs::File::create(&pdf)?.set_len(2_400_000)?;
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            app.apply_theme(&ctx, mode);
            assert_eq!(ctx.style().visuals.window_fill, app.palette.surface);
            assert_eq!(ctx.style().visuals.extreme_bg_color, app.palette.surface);
            for (width, height, scale) in
                [(1280., 800., 1.), (740., 500., 1.25), (1050., 660., 1.5)]
            {
                for (index, tab) in [
                    NavTab::Workspace,
                    NavTab::Workspace,
                    NavTab::Files,
                    NavTab::Remote,
                    NavTab::Devices,
                    NavTab::Settings,
                ]
                .into_iter()
                .enumerate()
                {
                    if index == 1 {
                        app.queue_paths(std::slice::from_ref(&pdf));
                        app.file_grid = true;
                    }
                    app.tab = tab;
                    let mut painted = false;
                    let mut send_visible = false;
                    for _ in 0..3 {
                        let mut input = egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(width, height),
                            )),
                            ..Default::default()
                        };
                        input
                            .viewports
                            .get_mut(&egui::ViewportId::ROOT)
                            .unwrap()
                            .native_pixels_per_point = Some(scale);
                        let output = ctx.run(input, |ctx| app.render_panels(ctx));
                        painted = !output.shapes.is_empty();
                        if tab == NavTab::Workspace {
                            for shape in output.shapes {
                                if let egui::Shape::Text(t) = shape.shape
                                    && t.galley.text().starts_with("Send")
                                {
                                    send_visible = true;
                                    assert!(
                                        t.visual_bounding_rect().right() <= width + 1.,
                                        "Send clipped at {width}: {:?}, state {index}",
                                        t.visual_bounding_rect()
                                    );
                                }
                            }
                        }
                    }
                    assert!(painted);
                    if tab == NavTab::Workspace {
                        assert!(send_visible);
                    }
                    assert_eq!(app.compose_text, "Here’s the latest project brief.");
                }
                assert_eq!(app.staged_files.len(), 1);
                app.staged_files.clear();
            }
        }
        Ok(())
    }

    #[test]
    fn appearance_matrix_keeps_screen_content_visible() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let peer = Identity::create("Test device".into())?.peer;
        let mut app = MeldHopApp::from_profile(
            Arc::new(Runtime::new()?),
            temp.path().to_owned(),
            Some(peer.clone()),
            vec![peer],
            None,
        )?;
        let ctx = egui::Context::default();
        configure_ui(&ctx);
        // Keep the pairing layout reproducible regardless of host adapter names.
        app.local_ifaces = [
            "Wi-Fi",
            "Virtual switch with an unusually long name for narrow windows",
        ]
        .into_iter()
        .map(|name| LocalInterface {
            name: name.into(),
            ip: Ipv4Addr::LOCALHOST,
            likely_hotspot: false,
        })
        .collect();
        app.settings_page = SettingsPage::Appearance;
        let custom = Accent::parse("#8054DB").unwrap();
        for accent in PRESETS.map(|(a, _)| a).into_iter().chain([custom]) {
            for mode in [ThemeMode::Dark, ThemeMode::Light] {
                app.appearance.accent = accent;
                app.appearance.mode = mode;
                app.apply_theme(&ctx, mode);
                assert_eq!(
                    ctx.style().visuals.selection.bg_fill,
                    app.palette.primary_container
                );
                assert_eq!(app.palette, accent.palette(mode == ThemeMode::Dark));
                for size in [egui::vec2(1280., 800.), egui::vec2(740., 500.)] {
                    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                    for (tab, expected) in [
                        (NavTab::Workspace, "No messages yet"),
                        (NavTab::Files, "Paired device"),
                        (NavTab::Devices, "Connection details"),
                        (NavTab::Devices, "Show pairing QR"),
                        (NavTab::Devices, "Scan to pair"),
                        (NavTab::Remote, "Request phone session"),
                        (NavTab::Settings, "Saved themes"),
                    ] {
                        app.tab = tab;
                        app.adding_device =
                            expected == "Show pairing QR" || expected == "Scan to pair";
                        app.qr = (expected == "Scan to pair").then(|| {
                            ctx.load_texture(
                                "test-only",
                                egui::ColorImage::filled([8, 8], app.palette.on_surface),
                                egui::TextureOptions::NEAREST,
                            )
                        });
                        let mut visible = false;
                        for _ in 0..3 {
                            let output = ctx.run(
                                egui::RawInput {
                                    screen_rect: Some(screen),
                                    ..Default::default()
                                },
                                |ctx| app.render_panels(ctx),
                            );
                            visible = output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
                                if t.galley.text().starts_with(expected) && s.clip_rect.intersect(screen).expand(1.).contains_rect(t.visual_bounding_rect())));
                        }
                        assert!(
                            visible,
                            "Missing or clipped {expected} at {size:?} ({mode:?}, {accent:?})"
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn appearance_controls_apply_live_and_reject_green() -> Result<()> {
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
        app.tab = NavTab::Settings;
        app.settings_page = SettingsPage::Appearance;
        app.apply_theme(&ctx, ThemeMode::Light);
        let mut time = 0.;
        let mut click = |app: &mut MeldHopApp, label: &str| {
            let mut frame = |events| {
                time += 0.25;
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            WINDOW_SIZE.into(),
                        )),
                        time: Some(time),
                        events,
                        ..Default::default()
                    },
                    |ctx| app.render_panels(ctx),
                )
            };
            frame(vec![]);
            let pos = frame(vec![])
                .shapes
                .into_iter()
                .find_map(|s| match s.shape {
                    egui::Shape::Text(t) if t.galley.text().starts_with(label) => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("No button for {label}"));
            for pressed in [true, false] {
                frame(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
            }
        };
        click(&mut app, "Dark");
        assert_eq!(app.appearance.mode, ThemeMode::Dark);
        assert!(ctx.style().visuals.dark_mode);
        click(&mut app, "Custom");
        app.custom_hex = "#34D399".into();
        click(&mut app, "Apply");
        assert!(!app.theme_error.is_empty());
        assert_eq!(app.appearance.accent, Accent::Cobalt);
        app.custom_hex = "#8054DB".into();
        click(&mut app, "Apply");
        assert_eq!(app.palette, Accent::Custom(0x8054db).palette(true));
        click(&mut app, "Saved themes");
        app.theme_name = "Evening".into();
        click(&mut app, "Save current theme");
        assert_eq!(app.appearance.saved.len(), 1);
        click(&mut app, "Default ·");
        assert_eq!(app.appearance.mode, ThemeMode::System);
        assert_eq!(app.appearance.accent, Accent::Cobalt);
        click(&mut app, "Evening");
        assert_eq!(app.palette, Accent::Custom(0x8054db).palette(true));
        assert_eq!(
            Appearance::load(&app.db, ThemeMode::System)?,
            app.appearance
        );
        click(&mut app, "Rename");
        app.theme_name = "Night".into();
        click(&mut app, "Save name");
        assert_eq!(app.appearance.saved[0].name, "Night");
        click(&mut app, "Delete");
        assert!(app.appearance.saved.is_empty());
        Ok(())
    }

    #[test]
    fn clipboard_echo_suppression_and_image_dedup() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let peer = Identity::create("My Nord".into())?.peer;
        let mut app = MeldHopApp::from_profile(
            Arc::new(Runtime::new()?),
            dir.path().to_owned(),
            Some(peer.clone()),
            vec![peer],
            None,
        )?;
        assert!(!app.shared_clipboard);
        assert!(!app.should_sync_clipboard_text("hello"));

        app.shared_clipboard = true;
        assert!(!app.should_sync_clipboard_text("Your OTP code is 492817"));

        app.last_clipboard_seen = Some("hello from phone".into());
        assert!(!app.should_sync_clipboard_text("hello from phone"));
        assert!(app.should_sync_clipboard_text("new text on PC"));

        let hash1 = meldhop_transfer::sha256_image_rgba(2, 2, &[1; 16]);
        let hash2 = meldhop_transfer::sha256_image_rgba(2, 2, &[2; 16]);
        app.last_clipboard_image_hash = Some(hash1);
        assert!(!app.should_sync_clipboard_image(hash1));
        assert!(app.should_sync_clipboard_image(hash2));
        Ok(())
    }
}
