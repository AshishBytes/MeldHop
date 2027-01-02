//! Developer-only W1–W41 visual render harness. Does not open installed credentials or start a listener.
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
#[path = "../src/app/mod.rs"]
mod app;
#[cfg(windows)]
#[path = "../src/backup.rs"]
mod backup;
#[cfg(windows)]
#[path = "../src/device.rs"]
mod device;
#[cfg(windows)]
#[path = "../src/diagnostics.rs"]
mod diagnostics;
#[cfg(windows)]
#[path = "../src/download_manager.rs"]
mod download_manager;
#[cfg(windows)]
#[path = "../src/lan_share.rs"]
mod lan_share;
#[cfg(windows)]
#[path = "../src/localsend.rs"]
mod localsend;
#[cfg(windows)]
#[path = "../src/localsend_prefs.rs"]
mod localsend_prefs;
#[cfg(windows)]
#[path = "../src/net.rs"]
mod net;
#[cfg(windows)]
#[path = "../src/roots.rs"]
mod roots;
#[cfg(windows)]
#[path = "../src/storage.rs"]
mod storage;
#[cfg(windows)]
#[path = "../src/system.rs"]
mod system;
#[cfg(windows)]
#[path = "../src/updater.rs"]
mod updater;

#[cfg(windows)]
mod fixture {
    #![allow(dead_code)]
    use std::sync::Arc;

    use anyhow::Result;
    use eframe::egui;
    use meldhop_transfer::trusted::Identity;
    use tokio::runtime::Runtime;

    use crate::{app::*, storage};

    pub struct Capture {
        _root: tempfile::TempDir,
        pub app: MeldHopApp,
        page: usize,
        frame: usize,
        page_started: std::time::Instant,
    }

    impl Capture {
        pub fn new() -> Result<Self> {
            let dir = tempfile::tempdir()?;
            std::fs::create_dir(dir.path().join("unpaired"))?;
            std::fs::create_dir(dir.path().join("web-drop"))?;
            let peer = Identity::create("My Nord".into())?.peer;
            let mut app = MeldHopApp::from_profile(
                Arc::new(Runtime::new()?),
                dir.path().to_owned(),
                Some(peer.clone()),
                vec![peer],
                None,
            )?;

            let shot = dir.path().join("Screenshot_20261210_1022.png");
            std::fs::copy(
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../docs/readme/android-settings-dark.png"
                ),
                &shot,
            )?;
            let shot_len = std::fs::metadata(&shot)?.len() as i64;

            let pdf_item = dir.path().join("Architecture_Notes_v2.pdf");
            std::fs::File::create(&pdf_item)?.set_len(2_400_000)?;

            storage::insert_inbox_item(
                &app.db,
                "Review notes — Keep the annotated screenshots with the brief.",
                "My Nord",
                None,
                "text",
                "received",
                None,
                "delivered",
            )?;
            storage::insert_inbox_item(
                &app.db,
                "https://example.com/project-reference",
                "My Nord",
                None,
                "text",
                "received",
                None,
                "delivered",
            )?;
            storage::insert_inbox_item(
                &app.db,
                "Screenshot_20261210_1022.png",
                "My Nord",
                Some(&shot),
                "file",
                "received",
                Some(shot_len),
                "delivered",
            )?;
            storage::insert_inbox_item(
                &app.db,
                "Architecture_Notes_v2.pdf",
                "My Nord",
                Some(&pdf_item),
                "file",
                "sent",
                Some(2_400_000),
                "delivered",
            )?;
            storage::insert_inbox_item(
                &app.db,
                "Sent updated release checklist from Windows.",
                "My Nord",
                None,
                "text",
                "sent",
                None,
                "delivered",
            )?;

            app.inbox_items = storage::list_inbox(&app.db)?;
            let root = meldhop_protocol::RemoteRoot {
                id: "screenshots".into(),
                name: "DCIM/Screenshots (3 files)".into(),
                writable: false,
            };
            app.phone_roots = vec![
                root.clone(),
                meldhop_protocol::RemoteRoot {
                    id: "receipts".into(),
                    name: "Documents/Receipts (2 files)".into(),
                    writable: true,
                },
            ];
            app.phone_current_root = Some(root);
            app.phone_listing = Some(
                meldhop_protocol::FolderListing {
                    root_id: "screenshots".into(),
                    folder_id: None,
                    entries: vec![
                        meldhop_protocol::RemoteEntry {
                            id: "0".into(),
                            name: "SharedAssets".into(),
                            is_dir: true,
                            size: 0,
                            modified_ms: None,
                        },
                        meldhop_protocol::RemoteEntry {
                            id: "1".into(),
                            name: "Screenshot_20261210_1022.png".into(),
                            is_dir: false,
                            size: 1_600_000,
                            modified_ms: None,
                        },
                        meldhop_protocol::RemoteEntry {
                            id: "2".into(),
                            name: "Screenshot_20261210_1014.png".into(),
                            is_dir: false,
                            size: 1_400_000,
                            modified_ms: None,
                        },
                        meldhop_protocol::RemoteEntry {
                            id: "3".into(),
                            name: "Wireframe_Notes_03.png".into(),
                            is_dir: false,
                            size: 920_000,
                            modified_ms: None,
                        },
                    ],
                    free_bytes: Some(42_000_000_000),
                    total_bytes: Some(128_000_000_000),
                }
                .into(),
            );
            Ok(Self {
                _root: dir,
                app,
                page: if std::env::args().any(|arg| arg == "--usability") {
                    37
                } else if std::env::args().any(|arg| arg == "--web-drop") {
                    36
                } else {
                    1
                },
                frame: 0,
                page_started: std::time::Instant::now(),
            })
        }
    }

    impl eframe::App for Capture {
        fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
            use egui::Event;
            let hover = Event::PointerMoved(egui::pos2(80., 24.));
            match self.page {
                41 if (5..=7).contains(&self.frame) => {
                    let pos = if std::env::args().any(|arg| arg == "--compact") {
                        egui::pos2(245., 401.)
                    } else {
                        egui::pos2(789., 159.)
                    };
                    input.events.push(Event::PointerMoved(pos));
                    if self.frame > 5 {
                        input.events.push(Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: self.frame == 6,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                }
                30 => input.events.push(Event::PointerGone),
                31 => input
                    .events
                    .push(Event::PointerMoved(egui::pos2(284., 225.))),
                34 if self.frame < 2 => {
                    input.modifiers = egui::Modifiers::NONE;
                    input.events.push(hover);
                    input.events.push(Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(-36., 30.),
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                _ => {}
            }
        }

        fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            if self.frame == 0 {
                match self.page {
                    1 => {
                        self.app.apply_theme(ctx, ThemeMode::Light);
                        self.app.tab = NavTab::Workspace;
                        self.app.staged_files.clear();
                        self.app.compose_text.clear();
                    }
                    2 => {
                        self.app.apply_theme(ctx, ThemeMode::Dark);
                        self.app.tab = NavTab::Workspace;
                        let pdf = self._root.path().join("Project_Brief_v2.pdf");
                        std::fs::File::create(&pdf)
                            .unwrap()
                            .set_len(2_400_000)
                            .unwrap();
                        self.app.staged_files.clear();
                        self.app.queue_paths(&[pdf]);
                        self.app.compose_text = "Here’s the latest project brief.".into();
                    }
                    3 => {
                        self.app.apply_theme(ctx, ThemeMode::Light);
                        self.app.staged_files.clear();
                        self.app.compose_text.clear();
                        self.app.tab = NavTab::Files;
                        self.app.files_tab = FilesSubTab::PairedDevice;
                        self.app.file_grid = true;
                    }
                    4 => {
                        self.app.apply_theme(ctx, ThemeMode::Light);
                        self.app.tab = NavTab::Remote;
                    }
                    5 => {
                        self.app.apply_theme(ctx, ThemeMode::Light);
                        self.app.tab = NavTab::Devices;
                    }
                    7 => {
                        self.app.apply_theme(ctx, ThemeMode::Dark);
                        self.app.tab = NavTab::Devices;
                        self.app.adding_device = true;
                    }
                    6 => {
                        self.app.apply_theme(ctx, ThemeMode::Dark);
                        self.app.settings_page = navigation::SettingsPage::Appearance;
                        self.app.tab = NavTab::Settings;
                    }
                    8..=11 => {
                        use navigation::SettingsPage;
                        self.app.tab = NavTab::Settings;
                        self.app.appearance.accent = Accent::Teal;
                        self.app.apply_theme(ctx, ThemeMode::Light);
                        self.app.settings_page = match self.page {
                            8 => SettingsPage::Appearance,
                            9 => SettingsPage::General,
                            10 => SettingsPage::Accessibility,
                            _ => SettingsPage::About,
                        };
                    }
                    25 => {
                        self.app.tab = NavTab::Settings;
                        self.app.settings_page = navigation::SettingsPage::General;
                    }
                    26 | 27 => {}
                    28 => {
                        self.app.tab = NavTab::Workspace;
                        self.app.staged_files.clear();
                        self.app
                            .queue_paths(&[self._root.path().join("Screenshot_20261210_1022.png")]);
                    }
                    29 => {
                        self.app
                            .queue_paths(&[self._root.path().join("Project_Brief_v2.pdf")]);
                        self.app.review_mini_attachments();
                    }
                    30 => {
                        self.app.staged_files.clear();
                        self.app.accessibility.mini_pill = true;
                    }
                    31 => {}
                    32..=35 => {
                        self.app.accessibility.mini_pill = false;
                        self.app.accessibility.mini_swipe = self.page == 34;
                    }
                    17..=24 => {
                        if self.page == 17 {
                            let mut fresh = Self::new().unwrap();
                            fresh.page = self.page;
                            *self = fresh;
                            self.app.apply_theme(ctx, ThemeMode::Dark);
                            self.app.tab = NavTab::Workspace;
                        }
                        if self.page == 18 {
                            let path = self._root.path().join("Project_Brief_v2.pdf");
                            std::fs::write(&path, b"fixture").unwrap();
                            self.app.queue_paths(&[path]);
                        }
                        if self.page == 19 {
                            self.app.active_transfer = Some(ActiveTransfer {
                                id: 1,
                                label: "Sending Project_Brief_v2.pdf".into(),
                                transferred: 1550000,
                                total: 2400000,
                                cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                            });
                        }
                        if self.page == 21 || self.page == 24 {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(
                                self.page == 21,
                            ));
                        }
                        if matches!(self.page, 17 | 20 | 22 | 23) {
                            self.app.active_transfer = None;
                            ctx.input_mut(|i| {
                                i.events.push(egui::Event::Key {
                                    key: egui::Key::M,
                                    physical_key: None,
                                    pressed: true,
                                    repeat: false,
                                    modifiers: egui::Modifiers::COMMAND,
                                })
                            });
                        }
                    }
                    14..=16 => {
                        self.app.apply_theme(ctx, ThemeMode::Dark);
                        self.app.tab = NavTab::Settings;
                        self.app.settings_page = match self.page {
                            14 => navigation::SettingsPage::Layout,
                            15 => navigation::SettingsPage::QuickAccess,
                            _ => navigation::SettingsPage::Shortcuts,
                        };
                    }
                    37 | 38 => {
                        self.app.apply_theme(ctx, ThemeMode::Dark);
                        self.app.tab = NavTab::Files;
                        self.app.files_tab = if self.page == 37 {
                            FilesSubTab::PairedDevice
                        } else {
                            FilesSubTab::FolderSync
                        };
                        self.app.file_grid = false;
                        self.app.sidebar_collapsed = true;
                    }
                    41 => {
                        ctx.input_mut(|i| {
                            i.events.push(egui::Event::Key {
                                key: egui::Key::Escape,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers::NONE,
                            })
                        });
                    }
                    39 | 40 => {
                        self.app.tab = NavTab::Workspace;
                        self.app.accessibility.always_show_actions = true;
                        if self.page == 40 {
                            let image = self
                                .app
                                .inbox_items
                                .iter()
                                .find(|i| i.title.ends_with(".png"))
                                .unwrap()
                                .clone();
                            self.app
                                .open_preview_modal(ctx, &image, image.file.as_ref().unwrap());
                        }
                    }
                    36 => {
                        self.app = MeldHopApp::from_profile(
                            Arc::new(Runtime::new().unwrap()),
                            self._root.path().join("web-drop"),
                            None,
                            vec![],
                            None,
                        )
                        .unwrap();
                        self.app.apply_theme(ctx, ThemeMode::Dark);
                        self.app.open_web_drop_portal();
                    }
                    13 => {
                        self.app = MeldHopApp::from_profile(
                            Arc::new(Runtime::new().unwrap()),
                            self._root.path().join("unpaired"),
                            None,
                            vec![],
                            None,
                        )
                        .unwrap();
                        self.app.apply_theme(ctx, ThemeMode::Dark);
                    }
                    _ => {
                        self.app.apply_theme(ctx, ThemeMode::Dark);
                        self.app.tab = NavTab::Workspace;
                        self.app.sidebar_collapsed = true;
                        ctx.input_mut(|i| {
                            i.events.push(egui::Event::Key {
                                key: egui::Key::K,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers::COMMAND,
                            })
                        });
                    }
                }
            }
            let key = |key, modifiers| egui::Event::Key {
                key,
                modifiers,
                physical_key: None,
                pressed: true,
                repeat: false,
            };
            match (self.page, self.frame) {
                (30, 0) => {
                    ctx.input_mut(|i| i.events.push(key(egui::Key::Escape, egui::Modifiers::NONE)))
                }
                (32, 3) => ctx.input_mut(|i| {
                    i.events
                        .push(key(egui::Key::ArrowLeft, egui::Modifiers::COMMAND))
                }),
                (33, 0) => {
                    ctx.input_mut(|i| i.events.push(key(egui::Key::End, egui::Modifiers::COMMAND)))
                }
                (28, 3) | (35, 0) => {
                    ctx.input_mut(|i| i.events.push(key(egui::Key::M, egui::Modifiers::COMMAND)))
                }
                (25, 3) | (27, 3) => {
                    ctx.input_mut(|i| i.events.push(key(egui::Key::F, egui::Modifiers::COMMAND)))
                }
                (25, 5) => {
                    ctx.input_mut(|i| i.events.push(egui::Event::Text("mini player".into())))
                }
                (26, 0) => {
                    ctx.input_mut(|i| i.events.push(key(egui::Key::Enter, egui::Modifiers::NONE)))
                }
                (27, 5) => ctx.input_mut(|i| i.events.push(egui::Event::Text("clipboard".into()))),
                _ => {}
            }
            self.app.render_panels(ctx);
            self.app.update_mini_shape(ctx, frame);
            if self.frame == 20
                && self.page_started.elapsed().as_millis()
                    < match self.page {
                        39 | 40 => 1250,
                        41 => 450,
                        30 => 1150,
                        31..=34 => 530,
                        _ => 0,
                    }
            {
                ctx.request_repaint_after(std::time::Duration::from_millis(25));
                return;
            }
            self.frame += 1;
            if self.frame == if self.page == 28 { 100 } else { 24 } {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            let capture = ctx.input(|i| {
                i.events.iter().find_map(|event| {
                    if let egui::Event::Screenshot { image, .. } = event {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });
            if let Some(image) = capture {
                if matches!(self.page,17 | 20..=24 | 28 | 30..=35)
                    && let Some(win) = ctx.input(|i| i.viewport().outer_rect)
                {
                    let scale = ctx.pixels_per_point();
                    let area =
                        crate::system::monitor_work_area(win, scale).expect("monitor work area");
                    // In pill mode the fixed backing window includes space for
                    // an expanding card above and below the visible capsule.
                    let pill = matches!(self.page, 30 | 31);
                    let gaps = if pill {
                        let [left, top, right, bottom] =
                            crate::system::window_region_bounds(frame).expect("clipped pill");
                        let painted =
                            egui::vec2((right - left) as f32, (bottom - top) as f32) / scale;
                        let width = if self.page == 30 { 216. } else { 394. };
                        assert!(
                            (painted - egui::vec2(width, 56.)).abs().max_elem() <= 2. / scale,
                            "Unexpected visible pill size {painted:?}"
                        );
                        let visible = win.min + egui::vec2(right as f32, bottom as f32) / scale;
                        let inset = area.max - visible;
                        assert!(
                            (inset - egui::Vec2::splat(17.)).abs().max_elem() <= 1.6 / scale,
                            "Visible pill inset {inset:?}"
                        );
                        area.max - win.max + egui::vec2(0., 196.)
                    } else {
                        area.max - win.max
                    };
                    println!(
                        "W{} window={win:?} work={area:?} gaps={gaps:?} scale={scale}",
                        self.page
                    );
                    if matches!(self.page, 17 | 22 | 28 | 30..=34) {
                        let x = if matches!(self.page, 32 | 34) {
                            win.left() - area.left()
                        } else {
                            gaps.x
                        };
                        let y = if self.page == 34 {
                            win.top() - area.top()
                        } else {
                            gaps.y
                        };
                        assert!(
                            (x - 16.).abs() <= 0.6 / scale && (y - 16.).abs() <= 0.6 / scale,
                            "mini window is not docked"
                        );
                        let expected = if pill {
                            egui::vec2(396., 450.)
                        } else {
                            egui::vec2(408., 118.)
                        };
                        assert!(
                            (win.size() - expected).abs().max_elem() < 2.,
                            "incorrect mini window size"
                        );
                    }
                }
                let bytes: Vec<_> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                image::save_buffer(
                    format!("target/visual-fixtures/fixture-W{}.png", self.page),
                    &bytes,
                    image.width() as u32,
                    image.height() as u32,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                self.frame = 0;
                self.page += 1;
                self.page_started = std::time::Instant::now();
            }
            if self.page > 41
                || (self.page == 37 && !std::env::args().any(|a| a == "--usability"))
                || self.frame > 120
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }
    }
}

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all("target/visual-fixtures")?;
    let app = fixture::Capture::new()?;
    let size = if std::env::args().any(|arg| arg == "--compact") {
        app::MIN_WINDOW_SIZE
    } else {
        app::WINDOW_SIZE
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_inner_size(size)
            .with_min_inner_size(app::MIN_WINDOW_SIZE),
        ..Default::default()
    };
    eframe::run_native(
        "MeldHop visual fixtures - synthetic data",
        options,
        Box::new(move |cc| {
            crate::app::configure_ui(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )?;
    Ok(())
}
