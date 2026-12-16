use super::*;

impl MeldHopApp {
    pub(super) fn render_permissions_card(&mut self, ui: &mut egui::Ui, peer: &Peer) {
        let p = self.palette;
        components::surface_card(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            components::section_heading(
                ui,
                &p,
                &format!("Permissions for {}", peer.name),
                Some("Granular access scoped only to this device certificate."),
            );
            ui.add_space(10.0);
            let mut dirty = false;

            if components::toggle_switch(
                ui,
                &p,
                &mut self.peer_permissions.allow_browse,
                "Read shared PC folders",
                Some("Allow peer to list and pull files from folders you share."),
            ) {
                if !self.peer_permissions.allow_browse {
                    self.peer_permissions.allow_browse_write = false;
                }
                dirty = true;
            }
            ui.add_space(6.0);

            ui.add_enabled_ui(self.peer_permissions.allow_browse, |ui| {
                if components::toggle_switch(
                    ui,
                    &p,
                    &mut self.peer_permissions.allow_browse_write,
                    "Write to writable shared folders",
                    Some("Allow uploads, folder creation, rename, move, and deletion where enabled."),
                ) {
                    dirty = true;
                }
            });
            ui.add_space(6.0);

            if components::toggle_switch(
                ui,
                &p,
                &mut self.peer_permissions.allow_media_controls,
                "Media and volume controls",
                None,
            ) {
                dirty = true;
            }
            ui.add_space(6.0);

            if components::toggle_switch(
                ui,
                &p,
                &mut self.peer_permissions.allow_remote_control,
                "Interactive remote control sessions",
                Some("Touchpad, keyboard, presentation, shortcuts, preview, and confirmed power commands."),
            ) {
                if !self.peer_permissions.allow_remote_control {
                    crate::device::revoke_session();
                }
                dirty = true;
            }

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);
            ui.label(
                RichText::new("Phone integration categories")
                    .size(12.5)
                    .color(p.text_primary)
                    .family(semibold()),
            );
            ui.add_space(6.0);

            dirty |= components::toggle_switch(
                ui,
                &p,
                &mut self.peer_permissions.allow_phone_status,
                "Battery, network & storage status",
                None,
            );
            ui.add_space(4.0);
            dirty |= components::toggle_switch(
                ui,
                &p,
                &mut self.peer_permissions.allow_phone_notifications,
                "Masked notifications & Do Not Disturb",
                Some("OTPs are always blocked from previews, logs, and storage."),
            );
            ui.add_space(4.0);
            dirty |= components::toggle_switch(
                ui,
                &p,
                &mut self.peer_permissions.allow_phone_contacts,
                "Contacts directory",
                None,
            );
            ui.add_space(4.0);
            dirty |= components::toggle_switch(
                ui,
                &p,
                &mut self.peer_permissions.allow_phone_calls,
                "Recent calls",
                None,
            );

            if dirty {
                self.clear_phone_data();
                if let Err(e) = storage::write_peer_permissions(&self.db, &self.peer_permissions) {
                    self.error_banner = e.to_string();
                }
            }
        });
    }
}
