use super::*;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetClipboardSequenceNumber() -> u32;
}

impl MeldHopApp {
    pub(super) fn clipboard_sequence_number() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    pub(super) fn current_clipboard_image_hash() -> Option<[u8; 32]> {
        let mut cb = arboard::Clipboard::new().ok()?;
        if cb.get_text().ok().is_some_and(|t| !t.is_empty()) {
            return None;
        }
        let image = cb.get_image().ok()?;
        let width = u32::try_from(image.width).ok()?;
        let height = u32::try_from(image.height).ok()?;
        Some(meldhop_transfer::sha256_image_rgba(
            width,
            height,
            &image.bytes,
        ))
    }

    pub(super) fn should_sync_clipboard_text(&self, text: &str) -> bool {
        self.shared_clipboard
            && !text.is_empty()
            && text.len() <= meldhop_protocol::CLIPBOARD_LIMIT
            && !meldhop_protocol::private_clip(text)
            && self.last_clipboard_seen.as_deref() != Some(text)
    }

    pub(super) fn should_sync_clipboard_image(&self, rgba_hash: [u8; 32]) -> bool {
        self.shared_clipboard && self.last_clipboard_image_hash != Some(rgba_hash)
    }

    pub(super) fn poll_shared_clipboard(&mut self, ctx: &egui::Context) {
        if !self.shared_clipboard || self.peer.is_none() {
            return;
        }
        if self.last_clipboard_poll.elapsed() < Duration::from_millis(50) {
            return;
        }
        self.last_clipboard_poll = Instant::now();
        // Skip expensive clipboard reads unless Windows reports the clipboard changed.
        let seq = Self::clipboard_sequence_number();
        if seq != 0 && seq == self.last_clipboard_seq {
            return;
        }
        self.last_clipboard_seq = seq;
        if let Ok(mut cb) = arboard::Clipboard::new() {
            if let Ok(text) = cb.get_text()
                && !text.is_empty()
            {
                if self.should_sync_clipboard_text(&text) {
                    self.last_clipboard_seen = Some(text.clone());
                    self.last_clipboard_image_hash = None;
                    self.send_share_item(ctx, Share::Clipboard { text }, None);
                }
            } else if let Ok(image) = cb.get_image()
                && let Ok((width, height)) =
                    u32::try_from(image.width).and_then(|w| Ok((w, u32::try_from(image.height)?)))
                && u64::from(width) * u64::from(height) <= 40_000_000
            {
                let rgba_hash = meldhop_transfer::sha256_image_rgba(width, height, &image.bytes);
                if self.should_sync_clipboard_image(rgba_hash)
                    && let Ok((path, name, _w, _h, size, sha256_hex)) =
                        self.encode_clipboard_png(&image, width, height)
                    && size <= meldhop_protocol::CLIPBOARD_IMAGE_LIMIT
                {
                    self.last_clipboard_image_hash = Some(rgba_hash);
                    self.last_clipboard_seen = None;
                    self.send_clipboard_image(ctx, path, name, size, sha256_hex);
                }
            }
        }
    }

    pub(super) fn open_clipboard_modal(&mut self) {
        self.error_banner.clear();
        if let Ok(mut cb) = arboard::Clipboard::new() {
            if let Ok(text) = cb.get_text()
                && !text.is_empty()
            {
                if meldhop_protocol::private_clip(&text) {
                    self.error_banner =
                        "This clipboard may contain a private code. Sharing blocked.".into();
                } else if text.len() > meldhop_protocol::CLIPBOARD_LIMIT {
                    self.error_banner = "Clipboard text exceeds 64 KiB limit.".into();
                } else {
                    self.clipboard_modal = Some(ClipboardModalDraft::Text(text));
                }
                return;
            }
            if let Ok(image) = cb.get_image() {
                match u32::try_from(image.width)
                    .map_err(anyhow::Error::from)
                    .and_then(|w| Ok((w, u32::try_from(image.height)?)))
                    .and_then(|(w, h)| {
                        anyhow::ensure!(
                            u64::from(w) * u64::from(h) <= 40_000_000,
                            "Clipboard image too large"
                        );
                        let rgba_hash = meldhop_transfer::sha256_image_rgba(w, h, &image.bytes);
                        let (path, name, w, h, size, sha256_hex) =
                            self.encode_clipboard_png(&image, w, h)?;
                        anyhow::ensure!(
                            size <= meldhop_protocol::CLIPBOARD_IMAGE_LIMIT,
                            "Clipboard image exceeds 16 MiB limit"
                        );
                        Ok(ClipboardModalDraft::Image {
                            path,
                            name,
                            width: w,
                            height: h,
                            size,
                            sha256_hex,
                            rgba_hash,
                        })
                    }) {
                    Ok(draft) => self.clipboard_modal = Some(draft),
                    Err(e) => self.error_banner = e.to_string(),
                }
                return;
            }
        }
        self.error_banner = "Clipboard has no text or image right now.".into();
    }

    pub(super) fn send_clipboard_text(&mut self, ctx: &egui::Context, text: String) {
        self.last_clipboard_seen = Some(text.clone());
        self.last_clipboard_image_hash = None;
        self.clipboard_submitted_at = Some(Instant::now());
        self.send_share_item(ctx, Share::Clipboard { text }, None);
    }

    pub(super) fn send_clipboard_image(
        &mut self,
        ctx: &egui::Context,
        path: PathBuf,
        name: String,
        size: u64,
        sha256_hex: String,
    ) {
        self.clipboard_submitted_at = Some(Instant::now());
        self.send_share_item_with_source(
            ctx,
            Share::ClipboardImage { name, sha256_hex },
            Some((path, size)),
            None,
        );
    }

    pub(super) fn send_share_item(
        &mut self,
        ctx: &egui::Context,
        item: Share,
        existing_inbox_id: Option<i64>,
    ) -> Option<i64> {
        self.send_share_item_with_source(ctx, item, None, existing_inbox_id)
    }

    pub(super) fn send_share_item_with_source(
        &mut self,
        ctx: &egui::Context,
        item: Share,
        source_file: Option<(PathBuf, u64)>,
        existing_inbox_id: Option<i64>,
    ) -> Option<i64> {
        self.error_banner.clear();
        let Some(peer) = self.peer.clone() else {
            self.error_banner = "Pair a device under Devices first.".into();
            return None;
        };
        if let Err(err) = item.validate() {
            self.error_banner = err.to_string();
            return None;
        }
        let offline = !self.is_peer_online();
        let is_queueable_note =
            matches!(item, Share::Text { .. } | Share::SyncText { .. }) && offline;
        let msg_id = match &item {
            Share::SyncText { msg_id, .. } => Some(msg_id.clone()),
            Share::Text { .. } => match existing_inbox_id {
                Some(id) => match storage::inbox_msg_id(&self.db, id) {
                    Ok(mid) => mid,
                    Err(_) => {
                        self.error_banner = "Cannot read the queued message.".into();
                        return None;
                    }
                },
                None => Some(storage::new_message_id()),
            },
            _ => None,
        };
        let wire_item = if matches!(&item, Share::Text { .. })
            && self.peer_features.as_ref().is_some_and(|f| f.backfill_v1)
        {
            if let (Share::Text { text }, Some(mid)) = (&item, &msg_id) {
                Share::SyncText {
                    msg_id: mid.clone(),
                    text: text.clone(),
                }
            } else {
                item
            }
        } else {
            item
        };
        let pending_meta: Option<(String, &str, Option<i64>, RetryPayload)> = match &wire_item {
            Share::Text { text } | Share::SyncText { text, .. } => Some((
                text.clone(),
                "text",
                Some(text.len() as i64),
                RetryPayload::Text { text: text.clone() },
            )),
            Share::Clipboard { text } => Some((
                text.clone(),
                "clipboard",
                Some(text.len() as i64),
                RetryPayload::Clipboard { text: text.clone() },
            )),
            Share::ClipboardImage { name, sha256_hex } => source_file.as_ref().map(|(p, sz)| {
                (
                    format!("Image · {name}"),
                    "clipboard",
                    Some(*sz as i64),
                    RetryPayload::ClipboardImage {
                        name: name.clone(),
                        path: p.clone(),
                        sha256_hex: sha256_hex.clone(),
                    },
                )
            }),
            Share::DownloadHandoff {
                url,
                filename,
                bytes_done,
                total_bytes,
                resumable,
            } => {
                let title = filename
                    .as_deref()
                    .map(|n| format!("Download: {n} ({url})"))
                    .unwrap_or_else(|| url.clone());
                Some((
                    title,
                    "download",
                    total_bytes.map(|v| v as i64),
                    RetryPayload::DownloadHandoff {
                        url: url.clone(),
                        filename: filename.clone(),
                        bytes_done: *bytes_done,
                        total_bytes: *total_bytes,
                        resumable: *resumable,
                    },
                ))
            }
            _ => None,
        };
        let inbox_id = if let Some((title, kind, size, retry_payload)) = pending_meta {
            let initial_receipt = if is_queueable_note {
                "queued"
            } else {
                "sending"
            };
            let id = if let Some(eid) = existing_inbox_id {
                storage::update_inbox_receipt(&self.db, eid, initial_receipt, None).map(|_| eid)
            } else {
                storage::insert_inbox_item_with_msg_id(
                    &self.db,
                    &title,
                    &peer.name,
                    source_file.as_ref().map(|(p, _)| p.as_path()),
                    kind,
                    "sent",
                    size,
                    initial_receipt,
                    msg_id.as_deref(),
                )
            };
            let Ok(id) = id else {
                self.error_banner = "Could not save the outbox. Your draft is still here.".into();
                return None;
            };
            self.retry_sources.insert(id, retry_payload);
            if let Ok(items) = storage::list_inbox(&self.db) {
                self.inbox_items = items;
            }
            Some(id)
        } else {
            existing_inbox_id
        };
        if is_queueable_note {
            if existing_inbox_id.is_none() {
                self.compose_text.clear();
                self.reply_quote = None;
            }
            return None;
        }
        let label = match &wire_item {
            Share::Clipboard { .. } | Share::ClipboardImage { .. } => "Sending clipboard",
            Share::DownloadHandoff { .. } => "Sending download link",
            Share::DownloadPartial { .. } => "Sending download checkpoint",
            Share::Text { .. } | Share::SyncText { .. } => "Sending note / link",
            _ => "Sending item",
        }
        .to_string();
        let (id, cancel) = net::spawn_send_item_with_source(
            &self.runtime,
            peer,
            self.effective_hint_ip(),
            wire_item,
            source_file.map(|(p, _)| p),
            inbox_id,
            self.root.clone(),
            self.events(ctx),
        );
        if let Some(iid) = inbox_id {
            self.in_flight_items.insert(
                iid,
                InFlightItem {
                    transfer_id: id,
                    transferred: 0,
                    total: 0,
                    cancel: cancel.clone(),
                },
            );
        }
        self.active_transfer = Some(ActiveTransfer {
            id,
            label,
            transferred: 0,
            total: 0,
            cancel,
        });
        inbox_id
    }

    pub(super) fn retry_failed_item(&mut self, ctx: &egui::Context, item: &InboxItem) {
        if let Some(payload) = self.retry_sources.get(&item.id).cloned() {
            match payload {
                RetryPayload::File { name, path, size } => {
                    self.resend_existing_file(ctx, item.id, name, path, size);
                }
                RetryPayload::Text { text } => {
                    self.send_share_item(ctx, Share::Text { text }, Some(item.id));
                }
                RetryPayload::Clipboard { text } => {
                    self.send_share_item(ctx, Share::Clipboard { text }, Some(item.id));
                }
                RetryPayload::ClipboardImage {
                    name,
                    path,
                    sha256_hex,
                } => {
                    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                    self.send_share_item_with_source(
                        ctx,
                        Share::ClipboardImage { name, sha256_hex },
                        Some((path, size)),
                        Some(item.id),
                    );
                }
                RetryPayload::DownloadHandoff {
                    url,
                    filename,
                    bytes_done,
                    total_bytes,
                    resumable,
                } => {
                    self.send_share_item(
                        ctx,
                        Share::DownloadHandoff {
                            url,
                            filename,
                            bytes_done,
                            total_bytes,
                            resumable,
                        },
                        Some(item.id),
                    );
                }
            }
            return;
        }
        if item.kind == "file" {
            if let Some(path) = &item.file
                && path.is_file()
            {
                let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                self.resend_existing_file(ctx, item.id, item.title.clone(), path.clone(), size);
            } else {
                self.error_banner = "Original local file is no longer available to retry.".into();
            }
        } else if item.kind == "clipboard" {
            self.send_share_item(
                ctx,
                Share::Clipboard {
                    text: item.title.clone(),
                },
                Some(item.id),
            );
        } else {
            self.send_share_item(
                ctx,
                Share::Text {
                    text: item.title.clone(),
                },
                Some(item.id),
            );
        }
    }

    pub(super) fn resend_existing_file(
        &mut self,
        ctx: &egui::Context,
        inbox_id: i64,
        name: String,
        path: PathBuf,
        size: u64,
    ) {
        self.error_banner.clear();
        let Some(peer) = self.peer.clone() else {
            self.error_banner = "Pair a device under Devices first.".into();
            return;
        };
        if !path.is_file() {
            self.error_banner = "Original local file is no longer available.".into();
            return;
        }
        let _ = storage::update_inbox_receipt(&self.db, inbox_id, "sending", None);
        self.retry_sources.insert(
            inbox_id,
            RetryPayload::File {
                name: name.clone(),
                path: path.clone(),
                size,
            },
        );
        if let Ok(items) = storage::list_inbox(&self.db) {
            self.inbox_items = items;
        }
        let (id, cancel) = net::spawn_send_files(
            &self.runtime,
            peer,
            self.effective_hint_ip(),
            vec![(inbox_id, name.clone(), path)],
            self.root.clone(),
            self.events(ctx),
        );
        self.in_flight_items.insert(
            inbox_id,
            InFlightItem {
                transfer_id: id,
                transferred: 0,
                total: size,
                cancel: cancel.clone(),
            },
        );
        self.active_transfer = Some(ActiveTransfer {
            id,
            label: format!("Retrying {name}"),
            transferred: 0,
            total: size,
            cancel,
        });
    }

    pub(super) fn encode_clipboard_png(
        &self,
        image: &arboard::ImageData<'_>,
        width: u32,
        height: u32,
    ) -> Result<(PathBuf, String, u32, u32, u64, String)> {
        let img = image::RgbaImage::from_raw(width, height, image.bytes.clone().into_owned())
            .ok_or_else(|| anyhow::anyhow!("Invalid clipboard image buffer"))?;
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let stage_dir = self.root.join("files");
        std::fs::create_dir_all(&stage_dir)?;
        let mut path = stage_dir.join(format!("Clipboard_{ts}.png"));
        let mut suffix = 1u32;
        while path.exists() {
            suffix += 1;
            path = stage_dir.join(format!("Clipboard_{ts}_{suffix}.png"));
        }
        image::DynamicImage::ImageRgba8(img).save_with_format(&path, image::ImageFormat::Png)?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Clipboard.png")
            .to_string();
        let size = std::fs::metadata(&path)?.len();
        let sha256_hex = meldhop_transfer::sha256_file_hex(&path)?;
        Ok((path, name, width, height, size, sha256_hex))
    }

    pub(super) fn stage_image(&mut self, image: arboard::ImageData<'_>) -> Result<()> {
        let width = u32::try_from(image.width)?;
        let height = u32::try_from(image.height)?;
        anyhow::ensure!(
            u64::from(width) * u64::from(height) <= 40_000_000,
            "Clipboard image too large"
        );
        let (path, ..) = self.encode_clipboard_png(&image, width, height)?;
        self.queue_paths(&[path]);
        Ok(())
    }

    pub fn queue_paths(&mut self, paths: &[PathBuf]) {
        for path in paths {
            if path.is_file() {
                if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                    self.staged_files
                        .push((name.to_string(), path.clone(), size));
                    self.attachment_removed_hint = false;
                }
            } else if path.is_dir() {
                let folder_name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("folder");
                for entry in WalkDir::new(path).into_iter().filter_map(|e| e.ok()) {
                    if entry.file_type().is_file() {
                        let rel = entry
                            .path()
                            .strip_prefix(path)
                            .ok()
                            .and_then(|p| p.to_str())
                            .unwrap_or("");
                        let display = if rel.is_empty() {
                            entry.file_name().to_str().unwrap_or("file").to_string()
                        } else {
                            format!("{folder_name}_{}", rel.replace(['/', '\\'], "_"))
                        };
                        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                        self.staged_files
                            .push((display, entry.path().to_path_buf(), size));
                        self.attachment_removed_hint = false;
                    }
                }
            }
        }
    }

    pub(super) fn send_staged_files(&mut self, ctx: &egui::Context) {
        self.error_banner.clear();
        let Some(peer) = self.peer.clone() else {
            self.error_banner = "Pair a device under Devices first.".into();
            return;
        };
        if self.staged_files.is_empty() {
            return;
        }
        let offline = !self.is_peer_online();
        let staged = self.staged_files.clone();
        let Ok(tx) = self.db.unchecked_transaction() else {
            self.error_banner = "Could not save outbox".into();
            return;
        };
        self.attachment_removed_hint = false;
        let mut batch: Vec<(i64, String, PathBuf)> = Vec::with_capacity(staged.len());
        let mut sizes: Vec<(i64, u64)> = Vec::with_capacity(staged.len());
        // Persist the selected bytes. Reopening a user's original path on reconnect
        // could send an unrelated replacement file.
        let mut snapshots = Vec::new();
        for (name, path, size) in staged {
            let path = if offline {
                let outbox = self.root.join("outbox");
                let snapshot = (|| -> Result<_> {
                    std::fs::create_dir_all(&outbox)?;
                    let mut file = tempfile::NamedTempFile::new_in(&outbox)?;
                    let mut source = std::fs::File::open(path)?;
                    let copied = std::io::copy(&mut source, &mut file)?;
                    anyhow::ensure!(copied == size, "File size changed during staging");
                    file.as_file().sync_all()?;
                    Ok(file.into_temp_path())
                })();
                let Ok(snapshot) = snapshot else {
                    self.error_banner = "Could not stage the file for offline delivery.".into();
                    return;
                };
                let path = snapshot.to_path_buf();
                snapshots.push(snapshot);
                path
            } else {
                path
            };
            match storage::insert_inbox_item(
                &self.db,
                &name,
                &peer.name,
                Some(&path),
                "file",
                "sent",
                Some(size as i64),
                if offline { "queued" } else { "sending" },
            ) {
                Ok(inbox_id) => {
                    sizes.push((inbox_id, size));
                    batch.push((inbox_id, name, path));
                }
                Err(err) => {
                    self.error_banner = err.to_string();
                    return;
                }
            }
        }
        let mut persisted = Vec::with_capacity(snapshots.len());
        let commit = (|| -> Result<()> {
            for snapshot in snapshots {
                persisted.push(snapshot.keep()?);
            }
            tx.commit()?;
            Ok(())
        })();
        if let Err(err) = commit {
            // Only remove app-owned copies created by this attempted batch.
            for path in persisted {
                let _ = std::fs::remove_file(path);
            }
            self.error_banner = err.to_string();
            return;
        }
        for ((id, name, path), (_, size)) in batch.iter().zip(&sizes) {
            self.retry_sources.insert(
                *id,
                RetryPayload::File {
                    name: name.clone(),
                    path: path.clone(),
                    size: *size,
                },
            );
        }
        self.staged_files.clear();
        if let Ok(items) = storage::list_inbox(&self.db) {
            self.inbox_items = items;
        }
        if offline {
            return;
        }
        let first_label = batch
            .first()
            .map(|(_, n, _)| format!("Sending {n}"))
            .unwrap_or_else(|| "Sending files".into());
        let (id, cancel) = net::spawn_send_files(
            &self.runtime,
            peer,
            self.effective_hint_ip(),
            batch,
            self.root.clone(),
            self.events(ctx),
        );
        for (inbox_id, size) in sizes {
            self.in_flight_items.insert(
                inbox_id,
                InFlightItem {
                    transfer_id: id,
                    transferred: 0,
                    total: size,
                    cancel: cancel.clone(),
                },
            );
        }
        self.active_transfer = Some(ActiveTransfer {
            id,
            label: first_label,
            transferred: 0,
            total: 0,
            cancel,
        });
    }

    pub(super) fn copy_text_with_feedback(
        &mut self,
        ctx: &egui::Context,
        text: String,
        target: CopyFeedbackTarget,
    ) {
        ctx.copy_text(text.clone());
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(text);
        }
        self.copy_feedback = Some((target, Instant::now()));
    }

    pub(super) fn is_copied_recently(&self, target: &CopyFeedbackTarget) -> bool {
        self.copy_feedback
            .as_ref()
            .is_some_and(|(t, at)| t == target && at.elapsed() < Duration::from_secs(2))
    }

    // Receivers live on the active profile, so switching peers or closing a
    // preview automatically discards the result of an outstanding decode.
    fn decode_image(
        &self,
        ctx: &egui::Context,
        path: &Path,
        size: (u32, u32),
    ) -> oneshot::Receiver<Option<egui::ColorImage>> {
        let path = path.to_owned();
        let ctx = ctx.clone();
        let (tx, rx) = oneshot::channel();
        self.runtime.spawn_blocking(move || {
            if tx.is_closed() {
                return;
            }
            let image = image::open(path).ok().map(|img| {
                let rgba = img.thumbnail(size.0, size.1).to_rgba8();
                egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                )
            });
            if tx.send(image).is_ok() {
                ctx.request_repaint();
            }
        });
        rx
    }

    pub(super) fn poll_thumbnails(&mut self, ctx: &egui::Context) {
        self.loading_thumbnails
            .retain(|id, rx| match rx.try_recv() {
                Err(oneshot::error::TryRecvError::Empty) => true,
                result => {
                    let texture = result.ok().flatten().map(|image| {
                        ctx.load_texture(format!("thumb-{id}"), image, egui::TextureOptions::LINEAR)
                    });
                    self.thumbnails.insert(*id, texture);
                    false
                }
            });
    }

    pub(super) fn thumbnail_for(
        &mut self,
        ctx: &egui::Context,
        id: i64,
        path: &Path,
    ) -> Option<egui::TextureHandle> {
        if let Some(cached) = self.thumbnails.get(&id) {
            return cached.clone();
        }
        if self.loading_thumbnails.len() < 2 && !self.loading_thumbnails.contains_key(&id) {
            let rx = self.decode_image(ctx, path, (360, 220));
            self.loading_thumbnails.insert(id, rx);
        }
        None
    }

    pub(crate) fn open_preview_modal(
        &mut self,
        ctx: &egui::Context,
        item: &InboxItem,
        path: &Path,
    ) {
        self.preview_modal = Some(PreviewModal {
            title: item.title.clone(),
            path: path.to_path_buf(),
            size_bytes: item.size_bytes,
            arrived: item.arrived.clone(),
            texture: self.thumbnails.get(&item.id).cloned().flatten(),
            loading: Some(self.decode_image(ctx, path, (1100, 760))),
        });
    }

    pub(super) fn render_clipboard_modal(&mut self, ctx: &egui::Context) {
        let Some(draft) = self.clipboard_modal.clone() else {
            return;
        };
        let p = self.palette;
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut submit = false;
        let screen = ctx.viewport_rect();

        egui::Area::new(egui::Id::new("clipboard_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(rect, CornerRadius::ZERO, SCRIM);
                if resp.clicked() {
                    close = true;
                }
            });

        egui::Window::new("Send clipboard")
            .id(egui::Id::new("clipboard_review_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .frame(
                egui::Frame::new()
                    .fill(p.surface)
                    .corner_radius(CornerRadius::same(R_LG))
                    .inner_margin(Margin::same(LG as i8)),
            )
            .show(ctx, |ui| {
                ui.set_width(SHEET);
                ui.label(
                    RichText::new("Send clipboard")
                        .role(Type::TitleMd)
                        .color(p.on_surface),
                );
                ui.add_space(XS);
                let subtitle = match &draft {
                    ClipboardModalDraft::Text(_) => format!(
                        "Review current clipboard text before sending to {}.",
                        self.peer_label()
                    ),
                    ClipboardModalDraft::Image { .. } => format!(
                        "Review current clipboard image before sending to {}.",
                        self.peer_label()
                    ),
                };
                ui.label(
                    RichText::new(subtitle)
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
                ui.add_space(MD);
                egui::Frame::new()
                    .fill(p.surface)
                    .corner_radius(CornerRadius::same(R_CARD))
                    .inner_margin(Margin::same(MD as i8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match &draft {
                            ClipboardModalDraft::Text(preview_text) => {
                                egui::ScrollArea::vertical()
                                    .id_salt("clip_modal_scroll")
                                    .max_height(SHORT_INPUT)
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(preview_text)
                                                    .role(Type::BodySm)
                                                    .color(p.on_surface),
                                            )
                                            .wrap(),
                                        );
                                    });
                            }
                            ClipboardModalDraft::Image {
                                name,
                                width,
                                height,
                                size,
                                ..
                            } => {
                                ui.label(
                                    RichText::new(format!(
                                        "{name} ({width}x{height} PNG · {})",
                                        format_bytes(*size)
                                    ))
                                    .role(Type::BodySm)
                                    .color(p.on_surface),
                                );
                            }
                        }
                    });
                ui.add_space(MD);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if components::primary_button(ui, &p, self.peer.is_some(), "Send").clicked()
                        {
                            submit = true;
                        }
                        if components::secondary_button(ui, &p, "Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            });

        if submit {
            self.clipboard_modal = None;
            match draft {
                ClipboardModalDraft::Text(preview_text) => {
                    self.send_clipboard_text(ctx, preview_text)
                }
                ClipboardModalDraft::Image {
                    path,
                    name,
                    size,
                    sha256_hex,
                    rgba_hash,
                    ..
                } => {
                    self.last_clipboard_image_hash = Some(rgba_hash);
                    self.last_clipboard_seen = None;
                    self.send_clipboard_image(ctx, path, name, size, sha256_hex);
                }
            }
        } else if close {
            self.clipboard_modal = None;
        }
    }

    pub(super) fn render_preview_modal(&mut self, ctx: &egui::Context) {
        let Some(modal) = &mut self.preview_modal else {
            return;
        };
        if let Some(rx) = &mut modal.loading {
            match rx.try_recv() {
                Err(oneshot::error::TryRecvError::Empty) => {}
                result => {
                    modal.loading = None;
                    modal.texture = result.ok().flatten().map(|image| {
                        ctx.load_texture("preview", image, egui::TextureOptions::LINEAR)
                    });
                }
            }
        }
        let p = self.palette;
        let mut close = false;
        let screen = ctx.viewport_rect();
        let title = modal.title.clone();
        let path = modal.path.clone();
        let size_str = modal
            .size_bytes
            .map(|b| format!(" · {}", format_bytes(b.max(0) as u64)))
            .unwrap_or_default();
        let meta = format!("{}{}", modal.arrived, size_str);
        let tex_info = modal.texture.as_ref().map(|t| (t.id(), t.size_vec2()));
        let mut action_error = None;

        let id = egui::Id::new("preview_window");
        let modal_resp = egui::Modal::new(id)
            .backdrop_color(SCRIM)
            .area(
                egui::Modal::default_area(id)
                    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                    .order(egui::Order::Foreground),
            )
            .frame(
                egui::Frame::new()
                    .fill(p.surface)
                    .corner_radius(CornerRadius::same(R_LG))
                    .inner_margin(Margin::same(LG as i8)),
            )
            .show(ctx, |ui| {
                let max_h = (screen.height() * 0.50)
                    .min(440.)
                    .min((screen.height() - 192.).max(80.));
                let max_w = (screen.width() * 0.56)
                    .clamp(300., 600.)
                    .min((screen.width() - 64.).max(156.));
                let image_w = tex_info.map_or(360., |(_, s)| s.x * (max_h / s.y.max(1.)).min(1.));
                let width = image_w.max(324.).min(max_w);
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2((width - 64.).max(64.), 0.),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = XS;
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&title)
                                        .role(Type::TitleSm)
                                        .color(p.on_surface),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&title);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&meta)
                                        .role(Type::BodySm)
                                        .color(p.on_surface_variant),
                                )
                                .truncate(),
                            );
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if components::icon_button(ui, &p, IconKind::Close, false, "Close preview")
                            .clicked()
                        {
                            close = true;
                        }
                    });
                });
                ui.add_space(SM);
                if let Some((tex_id, orig)) = tex_info {
                    let scale = (width / orig.x.max(1.0))
                        .min(max_h / orig.y.max(1.0))
                        .min(1.0);
                    let display_size = orig * scale;
                    ui.vertical_centered(|ui| {
                        ui.add(
                            egui::Image::new((tex_id, display_size))
                                .corner_radius(CornerRadius::same(R_CHIP)),
                        );
                    });
                } else {
                    ui.label(
                        RichText::new(if modal.loading.is_some() {
                            "Loading preview…"
                        } else {
                            "Preview unavailable for this file."
                        })
                        .role(Type::BodyMd)
                        .color(p.on_surface_variant),
                    );
                }

                ui.add_space(MD);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = SM;
                    if path.exists() {
                        if components::primary_button(ui, &p, true, "Open").clicked()
                            && let Err(e) = storage::open_local_file(&path)
                        {
                            action_error = Some(e.to_string());
                        }
                        if components::secondary_button(ui, &p, "Show in folder").clicked()
                            && let Err(e) = storage::reveal_local_file(&path)
                        {
                            action_error = Some(e.to_string());
                        }
                    } else {
                        ui.label(
                            RichText::new("File moved or removed from local storage.")
                                .role(Type::BodySm)
                                .color(p.on_surface_variant),
                        );
                    }
                });
                if let Some(err) = &action_error {
                    ui.add_space(XS);
                    ui.label(RichText::new(err).role(Type::BodySm).color(p.error));
                }
            });

        if let Some(err) = action_error {
            self.error_banner = err;
        }
        if close || modal_resp.should_close() {
            self.preview_modal = None;
        }
    }
}

#[cfg(test)]
mod outbox_tests {
    use super::*;

    #[test]
    fn failed_commit_removes_only_snapshots_and_keeps_the_draft() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let peer = Identity::create("Offline phone".into())?.peer;
        let mut app = MeldHopApp::from_profile(
            Arc::new(Runtime::new()?),
            dir.path().to_owned(),
            Some(peer.clone()),
            vec![peer],
            None,
        )?;
        let source = dir.path().join("sample.txt");
        std::fs::write(&source, b"selected")?;
        app.queue_paths(std::slice::from_ref(&source));
        // Fail at COMMIT, after SQLite has accepted the insert.
        app.db.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE expected_key (id INTEGER PRIMARY KEY);
             CREATE TABLE missing_key (id INTEGER REFERENCES expected_key(id) DEFERRABLE INITIALLY DEFERRED);
             CREATE TRIGGER fail_outbox AFTER INSERT ON inbox BEGIN
                 INSERT INTO missing_key VALUES (1);
             END;",
        )?;
        let ctx = egui::Context::default();
        app.send_staged_files(&ctx);
        assert!(!app.error_banner.is_empty());
        assert_eq!(app.staged_files.len(), 1);
        assert!(app.retry_sources.is_empty());
        assert!(storage::list_inbox(&app.db)?.is_empty());
        assert_eq!(std::fs::read_dir(dir.path().join("outbox"))?.count(), 0);
        assert_eq!(std::fs::read(&source)?, b"selected");
        app.db.execute_batch("DROP TRIGGER fail_outbox")?;
        app.send_staged_files(&ctx);
        assert!(app.staged_files.is_empty());
        let item = &app.inbox_items[0];
        assert_eq!(item.receipt, "queued");
        std::fs::write(&source, b"replaced")?;
        assert_eq!(std::fs::read(item.file.as_ref().unwrap())?, b"selected");
        Ok(())
    }

    #[test]
    fn image_work_is_bounded_and_invalid_files_finish_without_a_texture() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("photo.png");
        image::RgbaImage::new(720, 440).save(&path)?;
        let runtime = Arc::new(Runtime::new()?);
        let mut app =
            MeldHopApp::from_profile(runtime, temp.path().to_owned(), None, vec![], None)?;
        let ctx = egui::Context::default();
        assert!(app.thumbnail_for(&ctx, 1, &path).is_none());
        assert!(
            app.thumbnail_for(&ctx, 2, &temp.path().join("missing.png"))
                .is_none()
        );
        assert!(app.thumbnail_for(&ctx, 3, &path).is_none());
        assert_eq!(app.loading_thumbnails.len(), 2);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !app.loading_thumbnails.is_empty() && Instant::now() < deadline {
            app.poll_thumbnails(&ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.loading_thumbnails.is_empty());
        assert_eq!(app.thumbnails[&1].as_ref().unwrap().size(), [360, 220]);
        assert!(app.thumbnails[&2].is_none());
        assert!(app.thumbnail_for(&ctx, 1, &path).is_some());
        assert!(app.loading_thumbnails.is_empty());
        Ok(())
    }
}
