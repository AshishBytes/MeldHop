use super::*;

#[derive(Default)]
pub(super) struct Schedule(HashMap<i64, Instant>);

impl Schedule {
    pub(super) fn finished(&mut self, id: i64, now: Instant) {
        self.0.insert(id, now + Duration::from_secs(300));
    }

    fn due(&self, id: i64, now: Instant) -> bool {
        self.0.get(&id).is_none_or(|next| now >= *next)
    }
}

#[test]
fn automatic_runs_space_retries_without_starving_other_pairs() {
    let now = Instant::now();
    let mut plan = Schedule::default();
    assert!(plan.due(1, now));
    plan.finished(1, now);
    assert!(!plan.due(1, now));
    assert!(plan.due(2, now));
    assert!(plan.due(1, now + Duration::from_secs(300)));
    assert!(Schedule::default().due(1, now));
}

impl NexRelayApp {
    pub(super) fn invalidate_sync_connection(&mut self) {
        self.clear_phone_data();
        self.peer_features = None;
        self.last_seen = None;
        self.sync_schedule = Default::default();
        if let Some((_, stop)) = &self.backup {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn sync_ready(&self, pair: &SyncPair) -> bool {
        self.peer.is_some()
            && self.backup.is_none()
            && self
                .last_seen
                .is_some_and(|t| t.elapsed() < Duration::from_secs(45))
            && self.peer_features.as_ref().is_some_and(|f| {
                crate::backup::can_sync(pair, f, self.reachable_transport.as_ref())
            })
    }

    fn start_pair(&mut self, ctx: &egui::Context, pair: &SyncPair) {
        let Some(peer) = self.peer.clone() else {
            return;
        };
        self.backup_status = format!("Syncing {}", pair.phone_folder_name);
        self.backup = Some((
            pair.id,
            crate::backup::start(
                &self.runtime,
                peer,
                self.effective_hint_ip(),
                self.root.clone(),
                pair.clone(),
                self.events(ctx),
            ),
        ));
    }

    pub(super) fn poll_folder_sync(&mut self, ctx: &egui::Context) {
        if !self.auto_sync
            || self.backup.is_some()
            || self.active_transfer.is_some()
            || !self.in_flight_items.is_empty()
        {
            return;
        }
        let now = Instant::now();
        if let Some(pair) = self
            .sync_pairs
            .iter()
            .find(|p| self.sync_schedule.due(p.id, now) && self.sync_ready(p))
            .cloned()
        {
            self.start_pair(ctx, &pair);
        }
    }
    pub(super) fn render_folder_sync(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(BG_WORKSPACE)
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("folder_sync_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("FOLDER SYNC")
                                .size(10.5)
                                .color(TEXT_TAG)
                                .family(semibold()).strong(),
                        );
                        let mut enabled=self.auto_sync;
                        if ui.checkbox(&mut enabled, "Automatically sync active pairs every 5 minutes while connected").changed() {
                            match storage::set_setting(&self.db,"auto_sync",if enabled {"true"} else {"false"}) {
                                Ok(())=>{
                                    self.auto_sync=enabled;
                                    self.sync_schedule=Default::default();
                                    if !enabled && let Some((_,cancel))=&self.backup {cancel.store(true,Ordering::Relaxed);}
                                }
                                Err(e)=>self.error_banner=e.to_string()
                            }
                        }
                        ui.label(
                            RichText::new("Folder pair")
                                .size(17.0)
                                .color(TEXT_PRIMARY)
                                .family(semibold()).strong(),
                        );
                        ui.add_space(10.0);
                        egui::Frame::new()
                            .fill(BLUE_SOFT_BG)
                            .stroke(Stroke::new(1.0_f32, BLUE_SOFT_BORDER))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new("Incremental folder & camera sync")
                                        .size(13.5)
                                        .color(BLUE_DARK)
                                        .family(semibold()).strong(),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("Run Phone -> PC, PC -> Phone, or Two-way sync. Keep both preserves conflicting files by default and archives replaced copies into .nexrelay-versions/.")
                                        .size(12.0)
                                        .color(TEXT_PRIMARY),
                                );
                            });

                        ui.add_space(12.0);
                        card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Pair a PC folder with a phone folder")
                                        .size(14.5)
                                        .color(TEXT_PRIMARY)
                                        .family(semibold()).strong(),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if soft_blue_button(ui, "Camera & Screenshots preset").clicked() {
                                        let dest = crate::backup::default_backup_folder();
                                        let _ = std::fs::create_dir_all(&dest);
                                        self.sync_pc_folder_input = dest.to_string_lossy().into_owned();
                                        if let Some(pos) = self.phone_roots.iter().position(|r| {
                                            let l = r.name.to_ascii_lowercase();
                                            l.contains("camera") || l.contains("dcim") || l.contains("screenshot")
                                        }) {
                                            self.sync_phone_folder_idx = pos;
                                        } else {
                                            self.sync_phone_folder_idx = usize::MAX;
                                            self.error_banner = "Grant a camera or screenshots folder on the phone, then refresh folders.".into();
                                        }
                                        self.sync_direction_idx = 1; // Phone -> PC
                                        self.sync_conflict_idx = 3; // Keep both
                                    }
                                });
                            });
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("PC folder:").size(12.5).color(TEXT_MUTED));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.sync_pc_folder_input)
                                        .hint_text("Choose a local PC folder…")
                                        .desired_width(280.0),
                                );
                                if secondary_button(ui, "Choose…").clicked()
                                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                                {
                                    self.sync_pc_folder_input =
                                        folder.to_string_lossy().into_owned();
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Phone folder:").size(12.5).color(TEXT_MUTED),
                                );
                                if !self.phone_roots.is_empty() {
                                    let current = self
                                        .phone_roots
                                        .get(self.sync_phone_folder_idx)
                                        .map(|r| r.name.as_str())
                                        .unwrap_or("Select phone folder");
                                    egui::ComboBox::from_id_salt("sync_phone_root")
                                        .selected_text(current)
                                        .show_ui(ui, |ui| {
                                            for (idx, r) in self.phone_roots.iter().enumerate() {
                                                ui.selectable_value(
                                                    &mut self.sync_phone_folder_idx,
                                                    idx,
                                                    &r.name,
                                                );
                                            }
                                        });
                                } else {
                                    ui.label("Grant a folder on the phone first.");
                                }
                            });
                            ui.add_space(6.0);
                            if primary_button(ui,!self.phone_browse_loading && self.peer_features.as_ref().is_some_and(|f|f.browse),"Refresh phone folders").clicked() {
                                self.phone_roots.clear();
                                self.sync_phone_folder_idx=0;
                                self.maybe_fetch_phone_roots(ui.ctx());
                            }
                            let dirs = ["PC -> Phone", "Phone -> PC", "Two-way"];
                            let policies = ["Keep newer", "Keep PC", "Keep phone", "Keep both"];
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("Direction:").size(12.5).color(TEXT_MUTED));
                                egui::ComboBox::from_id_salt("sync_dir")
                                    .selected_text(dirs[self.sync_direction_idx])
                                    .show_ui(ui, |ui| {
                                        for (i, d) in dirs.iter().enumerate() {
                                            ui.selectable_value(
                                                &mut self.sync_direction_idx,
                                                i,
                                                *d,
                                            );
                                        }
                                    });
                                ui.label(RichText::new("Conflicts:").size(12.5).color(TEXT_MUTED));
                                egui::ComboBox::from_id_salt("sync_conflict")
                                    .selected_text(policies[self.sync_conflict_idx])
                                    .show_ui(ui, |ui| {
                                        for (i, p) in policies.iter().enumerate() {
                                            ui.selectable_value(
                                                &mut self.sync_conflict_idx,
                                                i,
                                                *p,
                                            );
                                        }
                                    });
                            });
                            ui.add_space(6.0);
                            let nets = ["Any local network", "Direct Hotspot / Ethernet only"];
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("Exclude:").size(12.5).color(TEXT_MUTED));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.sync_exclusions_input)
                                        .hint_text("*.tmp,*.part,Thumbs.db")
                                        .desired_width(210.0),
                                );
                                ui.label(RichText::new("Limit MB (0=unlim):").size(12.5).color(TEXT_MUTED));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.sync_max_mb_input)
                                        .desired_width(60.0),
                                );
                                ui.label(RichText::new("Network:").size(12.5).color(TEXT_MUTED));
                                egui::ComboBox::from_id_salt("sync_net_pref")
                                    .selected_text(nets[self.sync_network_idx])
                                    .show_ui(ui, |ui| {
                                        for (i, n) in nets.iter().enumerate() {
                                            ui.selectable_value(&mut self.sync_network_idx, i, *n);
                                        }
                                    });
                            });
                            ui.add_space(4.0);
                            ui.checkbox(
                                &mut self.sync_safe_delete,
                                "Safe delete: move files removed on phone into .nexrelay-versions/.trash instead of keeping deleted copies",
                            );
                            ui.add_space(10.0);
                            let selected=self.phone_roots.get(self.sync_phone_folder_idx);
                            let writable=self.sync_direction_idx==1 || selected.is_some_and(|r| r.writable) && self.peer_features.as_ref().is_some_and(|f|f.browse_write);
                            let allowed=self.peer_features.as_ref().is_some_and(|f|f.sync_v2 && f.sync_digest && f.browse) && writable;
                            if !allowed {
                                ui.label("Connect an updated phone and allow folder access. Uploads also require a writable folder.");
                            }
                            if primary_button(ui,allowed && selected.is_some(), "Save sync pair").clicked() && let Some(r)=selected {
                                let pc_path = self.sync_pc_folder_input.trim().to_string();
                                let (rid,rname) = (r.id.clone(), r.name.clone());
                                let max_mb = self.sync_max_mb_input.trim().parse::<i64>().unwrap_or(0).max(0);
                                let net_pref = if self.sync_network_idx == 1 { "direct" } else { "any" };
                                if !Path::new(&pc_path).is_absolute() || !Path::new(&pc_path).is_dir() || rname.is_empty() {
                                    self.error_banner =
                                        "Choose both a PC folder and a phone folder.".into();
                                } else if let Err(e) = storage::insert_sync_pair_with_options(
                                    &self.db,
                                    &pc_path,
                                    &rid,
                                    &rname,
                                    dirs[self.sync_direction_idx],
                                    policies[self.sync_conflict_idx],
                                    self.sync_exclusions_input.trim(),
                                    max_mb,
                                    net_pref,
                                    self.sync_safe_delete,
                                ) {
                                    self.error_banner = e.to_string();
                                } else {
                                    self.sync_pairs =
                                        storage::list_sync_pairs(&self.db).unwrap_or_default();
                                    self.sync_pc_folder_input.clear();
                                }
                            }
                        });

                        ui.add_space(12.0);
                        if self.sync_pairs.is_empty() {
                            card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new("No folder sync pairs configured.")
                                        .size(13.0)
                                        .color(TEXT_MUTED),
                                );
                            });
                            return;
                        }
                        if !self.backup_status.is_empty(){ui.label(&self.backup_status);}
                        for pair in self.sync_pairs.clone() {
                            let stats = self
                                .sync_stats_cache
                                .entry(pair.pc_folder.clone())
                                .or_insert_with(|| {
                                    let mut files = 0usize;
                                    let mut bytes = 0u64;
                                    if Path::new(&pair.pc_folder).is_dir() {
                                        for entry in WalkDir::new(&pair.pc_folder)
                                            .max_depth(4)
                                            .into_iter()
                                            .filter_map(|e| e.ok())
                                        {
                                            if entry.file_type().is_file() {
                                                files += 1;
                                                bytes +=
                                                    entry.metadata().map(|m| m.len()).unwrap_or(0);
                                            }
                                        }
                                    }
                                    SyncFolderStats { files, bytes }
                                })
                                .clone();

                            card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  →  {}",
                                            pair.pc_folder, pair.phone_folder_name
                                        ))
                                        .size(13.5)
                                        .color(TEXT_PRIMARY)
                                        .family(semibold()).strong(),
                                    );
                                    pill_badge(
                                        ui,
                                        &pair.direction,
                                        BLUE_SOFT_BG,
                                        BLUE_SOFT_BORDER,
                                        BLUE_DARK,
                                        None,
                                    );
                                    if pair.paused {
                                        pill_badge(
                                            ui,
                                            "Paused",
                                            AMBER_BG,
                                            Color32::from_rgb(253, 230, 138),
                                            AMBER_TEXT,
                                            None,
                                        );
                                    }
                                });
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "PC folder scan: {} files ({}) · Net: {} · Conflicts: {}{}",
                                        stats.files,
                                        format_bytes(stats.bytes),
                                        if pair.network_pref == "direct" { "Direct only" } else { "Any LAN" },
                                        pair.conflict_policy,
                                        if pair.safe_delete { " · Safe trash on" } else { "" }
                                    ))
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                                );
                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    if primary_button(ui,self.sync_ready(&pair),"Sync now").clicked() {
                                        self.start_pair(ui.ctx(),&pair);
                                    }
                                    if secondary_button(ui, "Versions").clicked() {
                                        let pc = PathBuf::from(&pair.pc_folder);
                                        match crate::backup::list_versions(&pc) {
                                            Ok(list) => self.versions_modal = Some((pc, list)),
                                            Err(e) => self.error_banner = e.to_string(),
                                        }
                                    }
                                    let toggle_label = if pair.paused {
                                        "Resume"
                                    } else {
                                        "Pause syncing"
                                    };
                                    if secondary_button(ui, toggle_label).clicked() {
                                        if let Some((id,flag))=&self.backup && *id==pair.id{flag.store(true,Ordering::Relaxed);}
                                        let _ = storage::set_sync_pair_paused(
                                            &self.db,
                                            pair.id,
                                            !pair.paused,
                                        );
                                        self.sync_pairs =
                                            storage::list_sync_pairs(&self.db).unwrap_or_default();
                                    }
                                    if secondary_button(ui, "Remove").clicked() {
                                        if let Some((id,flag))=&self.backup && *id==pair.id{flag.store(true,Ordering::Relaxed);}
                                        let _ = storage::delete_sync_pair(&self.db, pair.id);
                                        self.sync_pairs =
                                            storage::list_sync_pairs(&self.db).unwrap_or_default();
                                    }
                                });
                            });
                            ui.add_space(8.0);
                        }
                    });
            });
    }
}
