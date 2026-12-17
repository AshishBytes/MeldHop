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

pub mod components;
pub mod composer;
pub mod conversations;
pub mod devices;
pub mod downloads;
pub mod files;
pub mod permissions;
pub mod remote;
pub mod settings;
pub mod state;
pub mod sync;
pub mod theme;
pub mod transfers;
pub mod workspace;

#[allow(unused_imports)]
pub use state::{
    ActiveTransfer, ClipboardModalDraft, CopyFeedbackTarget, DirectionFilter, FileBrowseFilter,
    FileSort, FilesSubTab, InFlightItem, InboxFilter, MeldHopApp, NavTab, PreviewModal,
    RetryPayload, Startup, SyncFolderStats, WorkspaceSubView,
};
pub use theme::{Palette, ThemeMode, configure_ui, semibold};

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
