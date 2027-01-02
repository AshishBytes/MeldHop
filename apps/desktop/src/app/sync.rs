use super::*;

#[derive(Default)]
pub struct Schedule(HashMap<i64, Instant>);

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

impl MeldHopApp {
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
            && self.is_peer_online()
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
        let p = self.palette;

        egui::Frame::new()
            .fill(p.surface)
            .inner_margin(Margin::same(XL as i8))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("folder_sync_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                                                let column = ui.available_width().min(800.);
                        ui.set_width(column);
                        ui.spacing_mut().item_spacing.y = SM;
                        components::surface_card(&p).show(ui, |ui| self.sync_setup(ui));
                        ui.add_space(MD);
                        components::surface_card(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let mut enabled = self.auto_sync;
                            if components::toggle_switch(
                                ui,
                                &p,
                                &mut enabled,
                                "Sync automatically every 5 minutes",
                                Some("Sync saved folders while connected. Leave off to use Sync now."),
                            ) {
                                match storage::set_setting(
                                    &self.db,
                                    "auto_sync",
                                    if enabled { "true" } else { "false" },
                                ) {
                                    Ok(()) => {
                                        self.auto_sync = enabled;
                                        self.sync_schedule = Default::default();
                                        if !enabled
                                            && let Some((_, cancel)) = &self.backup
                                        {
                                            cancel.store(true, Ordering::Relaxed);
                                        }
                                    }
                                    Err(e) => self.error_banner = e.to_string(),
                                }
                            }
                        });
                        if !self.backup_status.is_empty() {
                            ui.label(
                                RichText::new(&self.backup_status)
                                    .role(Type::BodySm)
                                    .color(p.primary),
                            );
                            ui.add_space(SM);
                        }
                        if self.sync_pairs.is_empty() {
return;
}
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

                            components::surface_card(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  {}  {}",
                                            pair.pc_folder, match pair.direction.as_str() {"Phone -> PC" => "←","PC -> Phone" => "→",_=>"↔"}, pair.phone_folder_name
                                        ))
                                        .role(Type::TitleSm)
                                        .color(p.on_surface),
                                    );
                                    components::pill_badge(
                                        ui,
                                        match pair.direction.as_str() {"Phone -> PC" => "Phone to PC","PC -> Phone" => "PC to phone",_=>"Both ways"},
                                        p.surface_container,
                                        p.primary,
                                        None,
                                    );
                                    if pair.paused {
                                        components::pill_badge(
                                            ui,
                                            "Paused",
                                            p.on_warning,
                                            p.warning,
                                            None,
                                        );
                                    }
                                });
                                ui.add_space(XS);
                                ui.label(
                                    RichText::new(format!(
                                        "{} files ({}) · {} · Conflicts: {}{}",
                                        stats.files,
                                        format_bytes(stats.bytes),
                                        if pair.network_pref == "direct" {
                                            "Direct only"
                                        } else {
                                            "Any LAN"
                                        },
                                        pair.conflict_policy,
                                        if pair.safe_delete { " · Safe trash" } else { "" }
                                    ))
                                    .role(Type::BodySm)
                                    .color(p.on_surface_variant),
                                );
                                ui.add_space(SM);
                                ui.horizontal_wrapped(|ui| {
                                    if components::primary_button(
                                        ui,
                                        &p,
                                        self.sync_ready(&pair),
                                        "Sync now",
                                    )
                                    .clicked()
                                    {
                                        self.start_pair(ui.ctx(), &pair);
                                    }
                                    if components::secondary_button(ui, &p, "Versions").clicked() {
                                        let pc = PathBuf::from(&pair.pc_folder);
                                        match crate::backup::list_versions(&pc) {
                                            Ok(list) => self.versions_modal = Some((pc, list)),
                                            Err(e) => self.error_banner = e.to_string(),
                                        }
                                    }
                                    let toggle_label =
                                        if pair.paused { "Resume" } else { "Pause" };
                                    if components::secondary_button(ui, &p, toggle_label).clicked()
                                    {
                                        if let Some((id, flag)) = &self.backup
                                            && *id == pair.id
                                        {
                                            flag.store(true, Ordering::Relaxed);
                                        }
                                        let _ = storage::set_sync_pair_paused(
                                            &self.db,
                                            pair.id,
                                            !pair.paused,
                                        );
                                        self.sync_pairs =
                                            storage::list_sync_pairs(&self.db).unwrap_or_default();
                                    }
                                    if components::danger_button(ui, &p, "Remove").clicked() {
                                        if let Some((id, flag)) = &self.backup
                                            && *id == pair.id
                                        {
                                            flag.store(true, Ordering::Relaxed);
                                        }
                                        let _ = storage::delete_sync_pair(&self.db, pair.id);
                                        self.sync_pairs =
                                            storage::list_sync_pairs(&self.db).unwrap_or_default();
                                    }
                                });
                            });
                            ui.add_space(SM);
                        }
                    });
            });
    }

    fn sync_setup(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Set up folder sync")
                    .role(Type::TitleMd)
                    .color(p.on_surface),
            );
            if components::secondary_button(ui, &p, "Camera backup")
                .on_hover_text(
                    "Use the default backup location and a shared camera or screenshots folder.",
                )
                .clicked()
            {
                self.camera_backup_preset();
            }
        });
        ui.add_space(XS);
        let step = |ui: &mut egui::Ui, text: &str| {
            ui.label(RichText::new(text).role(Type::TitleSm).color(p.on_surface));
        };
        step(ui, "1. Choose the folders");
        let field_width = (ui.available_width() - 250. * text_scale_factor()).max(126.);
        ui.horizontal_wrapped(|ui| {
            ui.label("On this PC");
            ui.add(
                egui::TextEdit::singleline(&mut self.sync_pc_folder_input)
                    .hint_text("Select a folder or paste its path")
                    .desired_width(field_width),
            );
            if components::secondary_button(ui, &p, "Choose folder…").clicked()
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                self.sync_pc_folder_input = folder.to_string_lossy().into_owned();
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.label("On phone");
            let current = self
                .phone_roots
                .iter()
                .find(|r| Some(&r.id) == self.sync_phone_folder_id.as_ref())
                .map_or("Choose shared folder", |r| r.name.as_str());
            let dropdown_width = field_width + 14.;
            ui.add_enabled_ui(!self.phone_roots.is_empty(), |ui| {
                egui::ComboBox::from_id_salt("sync_phone_root")
                    .width(dropdown_width)
                    .truncate()
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for r in &self.phone_roots {
                            ui.selectable_value(
                                &mut self.sync_phone_folder_id,
                                Some(r.id.clone()),
                                &r.name,
                            );
                        }
                    });
            });
            if components::secondary_button(ui, &p, "Refresh")
                .on_hover_text("Refresh folders shared by the phone")
                .clicked()
                && !self.phone_browse_loading
            {
                self.phone_roots.clear();
                self.maybe_fetch_phone_roots(ui.ctx());
            }
        });
        if self.phone_roots.is_empty() {
            ui.label(
                RichText::new("On your phone, open Files → This device and grant a folder. Then select Refresh here.")
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
            );
        }
        ui.add_space(XS);
        step(ui, "2. Choose how files move");
        let dirs = ["PC -> Phone", "Phone -> PC", "Two-way"];
        let policies = ["Keep newer", "Keep PC", "Keep phone", "Keep both"];

        ui.horizontal_wrapped(|ui| {
            for (i, title) in ["PC to phone", "Phone to PC", "Both ways"]
                .into_iter()
                .enumerate()
            {
                if components::filter_pill(ui, &p, self.sync_direction_idx == i, title).clicked() {
                    self.sync_direction_idx = i;
                }
            }
        });
        let description = match self.sync_direction_idx {
            0 => "New and changed files on this PC are copied to the phone.",
            1 => "New and changed files on the phone are copied to this PC.",
            _ => "New and changed files on either device are copied to the other.",
        };
        ui.label(
            RichText::new(description)
                .role(Type::BodySm)
                .color(p.on_surface_variant),
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("If both copies change");
            egui::ComboBox::from_id_salt("sync_conflict")
                .selected_text(policies[self.sync_conflict_idx])
                .show_ui(ui, |ui| {
                    for (i, pol) in policies.iter().enumerate() {
                        ui.selectable_value(&mut self.sync_conflict_idx, i, *pol);
                    }
                });

            ui.label(
                RichText::new(if self.sync_conflict_idx == 3 {
                    "Saves both versions."
                } else {
                    "May replace one version."
                })
                .role(Type::BodySm)
                .color(p.on_surface_variant),
            );
        });
        egui::CollapsingHeader::new("Advanced options")
            .id_salt("sync_options")
            .show(ui, |ui| self.advanced_sync_options(ui));
        let selected = self
            .phone_roots
            .iter()
            .find(|r| Some(&r.id) == self.sync_phone_folder_id.as_ref());
        let writable = self.sync_direction_idx == 1
            || selected.is_some_and(|r| r.writable)
                && self.peer_features.as_ref().is_some_and(|f| f.browse_write);

        let hint = if !self.is_peer_online() {
            "Connect your phone to set up sync."
        } else if !self
            .peer_features
            .as_ref()
            .is_some_and(|f| f.sync_v2 && f.sync_digest && f.browse)
        {
            "Enable folder browsing on a phone with sync support."
        } else if self.sync_pc_folder_input.trim().is_empty() {
            "Choose a PC folder to continue."
        } else if selected.is_none() {
            "Choose a shared phone folder to continue."
        } else if !writable {
            "Allow edits to this folder on the phone, or choose Phone to PC."
        } else if self
            .sync_max_mb_input
            .trim()
            .parse::<u64>()
            .map_or(true, |v| v > i64::MAX as u64)
        {
            "Enter a valid limit in Advanced options."
        } else {
            ""
        };
        if !hint.is_empty() {
            ui.label(
                RichText::new(hint)
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
            );
        }
        if components::primary_button(ui, &p, hint.is_empty(), "Save folder sync").clicked()
            && let Some(r) = selected
        {
            let pc_path = self.sync_pc_folder_input.trim().to_string();
            let (rid, rname) = (r.id.clone(), r.name.clone());
            let max_mb = self
                .sync_max_mb_input
                .trim()
                .parse::<i64>()
                .unwrap_or(0)
                .max(0);
            let net_pref = if self.sync_network_idx == 1 {
                "direct"
            } else {
                "any"
            };
            if !Path::new(&pc_path).is_absolute()
                || !Path::new(&pc_path).is_dir()
                || rname.is_empty()
            {
                self.error_banner = "Choose both an existing PC folder and a phone folder.".into();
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
                self.sync_pairs = storage::list_sync_pairs(&self.db).unwrap_or_default();
                self.sync_pc_folder_input.clear();
                self.backup_status = if self.auto_sync {
                    "Saved. Automatic sync is on."
                } else {
                    "Saved. Choose Sync now below to start copying."
                }
                .into();
            }
        }
    }

    fn camera_backup_preset(&mut self) {
        let Some(root) = self.phone_roots.iter().find(|r| {
            let name = r.name.to_ascii_lowercase();
            ["camera", "dcim", "screenshot"]
                .iter()
                .any(|word| name.contains(word))
        }) else {
            self.error_banner = "Share a Camera or Screenshots folder on the phone first.".into();
            return;
        };
        let dest = crate::backup::default_backup_folder();
        if let Err(err) = std::fs::create_dir_all(&dest) {
            self.error_banner = err.to_string();
            return;
        }
        self.sync_pc_folder_input = dest.to_string_lossy().into_owned();
        self.sync_phone_folder_id = Some(root.id.clone());
        self.sync_direction_idx = 1;
        self.sync_conflict_idx = 3;
        self.sync_safe_delete = false;
    }

    fn advanced_sync_options(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let nets = ["Any local network", "Direct hotspot or Ethernet only"];
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Network")
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
            );
            egui::ComboBox::from_id_salt("sync_net_pref")
                .selected_text(nets[self.sync_network_idx])
                .show_ui(ui, |ui| {
                    for (i, n) in nets.iter().enumerate() {
                        ui.selectable_value(&mut self.sync_network_idx, i, *n);
                    }
                });
        });
        ui.add_space(SM);

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Skip these file patterns")
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.sync_exclusions_input)
                    .hint_text("*.tmp,*.part,Thumbs.db")
                    .desired_width(SIDEBAR),
            );
            ui.label(
                RichText::new("Limit in MB (0 for unlimited)")
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
            );
            ui.add(egui::TextEdit::singleline(&mut self.sync_max_mb_input).desired_width(RAIL));
        });
        ui.add_space(SM);
        components::toggle_switch(
            ui,
            &p,
            &mut self.sync_safe_delete,
            "Sync deletions",
            Some(
                "Move deleted copies to the versions trash. Leave off to keep files on the other device.",
            ),
        );
    }
}
