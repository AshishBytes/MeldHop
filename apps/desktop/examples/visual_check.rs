//! Developer-only W1–W7 visual render harness. Does not open installed credentials or start a listener.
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
#[path = "../src/download_manager.rs"]
mod download_manager;
#[cfg(windows)]
#[path = "../src/lan_share.rs"]
mod lan_share;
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
    }

    impl Capture {
        pub fn new() -> Result<Self> {
            let dir = tempfile::tempdir()?;
            let peer = Identity::create("My Nord".into())?.peer;
            let mut app = MeldHopApp::from_profile(
                Arc::new(Runtime::new()?),
                dir.path().to_owned(),
                Some(peer.clone()),
                vec![peer],
                None,
            )?;

            let shot = dir.path().join("Screenshot_20261210_1022.png");
            let img = image::RgbaImage::from_fn(270, 520, |x, y| {
                if y < 56 {
                    image::Rgba([37, 99, 235, 255])
                } else if !(20..=250).contains(&x) {
                    image::Rgba([241, 245, 249, 255])
                } else {
                    image::Rgba([255, 255, 255, 255])
                }
            });
            img.save(&shot)?;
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
            app.phone_listing = Some(meldhop_protocol::FolderListing {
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
            });
            Ok(Self {
                _root: dir,
                app,
                page: 1,
                frame: 0,
            })
        }
    }

    impl eframe::App for Capture {
        fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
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
                    _ => {
                        self.app.apply_theme(ctx, ThemeMode::Dark);
                        self.app.tab = NavTab::Settings;
                    }
                }
            }
            self.app.render_panels(ctx);
            self.frame += 1;
            if self.frame == 4 {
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
            }
            if self.page > 7 || self.frame > 120 {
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
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_inner_size(app::WINDOW_SIZE)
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
