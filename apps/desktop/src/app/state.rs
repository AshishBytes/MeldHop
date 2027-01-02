use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NavTab {
    Workspace,
    Files,
    Remote,
    Devices,
    Settings,
}

impl NavTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Workspace => "Workspace",
            Self::Files => "Files",
            Self::Remote => "Remote",
            Self::Devices => "Devices",
            Self::Settings => "Settings",
        }
    }

    pub fn icon(self) -> theme::IconKind {
        match self {
            Self::Workspace => theme::IconKind::Workspace,
            Self::Files => theme::IconKind::Files,
            Self::Remote => theme::IconKind::Remote,
            Self::Devices => theme::IconKind::Devices,
            Self::Settings => theme::IconKind::Settings,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WorkspaceSubView {
    Chat,
    Clipboard,
    History,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FilesSubTab {
    PairedDevice,
    ThisDevice,
    SharedFolders,
    FolderSync,
    Downloads,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FileSort {
    Name,
    Size,
    Date,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FileBrowseFilter {
    All,
    Folders,
    Images,
    Docs,
    Videos,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InboxFilter {
    All,
    Files,
    Screenshots,
    Photos,
    Videos,
    Documents,
    NotesAndLinks,
    Clipboard,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DirectionFilter {
    All,
    Received,
    Sent,
}

#[derive(Clone)]
pub enum RetryPayload {
    File {
        name: String,
        path: PathBuf,
        size: u64,
    },
    Text {
        text: String,
    },
    Clipboard {
        text: String,
    },
    ClipboardImage {
        name: String,
        path: PathBuf,
        sha256_hex: String,
    },
    DownloadHandoff {
        url: String,
        filename: Option<String>,
        bytes_done: u64,
        total_bytes: Option<u64>,
        resumable: bool,
    },
}

#[derive(Clone)]
pub enum ClipboardModalDraft {
    Text(String),
    Image {
        path: PathBuf,
        name: String,
        width: u32,
        height: u32,
        size: u64,
        sha256_hex: String,
        rgba_hash: [u8; 32],
    },
}

pub struct ActiveTransfer {
    pub id: u64,
    pub label: String,
    pub transferred: u64,
    pub total: u64,
    pub cancel: Arc<AtomicBool>,
}

pub struct InFlightItem {
    pub transfer_id: u64,
    pub transferred: u64,
    pub total: u64,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Clone, PartialEq, Eq)]
pub enum CopyFeedbackTarget {
    Timeline(i64),
    Clipboard(usize),
    Download(usize),
}

#[derive(Clone)]
pub struct SyncFolderStats {
    pub files: usize,
    pub bytes: u64,
}

pub struct PreviewModal {
    pub title: String,
    pub path: PathBuf,
    pub size_bytes: Option<i64>,
    pub arrived: String,
    pub texture: Option<egui::TextureHandle>,
    pub(super) loading: Option<oneshot::Receiver<Option<egui::ColorImage>>>,
}

pub struct StatusBadge {
    pub text: String,
    pub bg: Color32,

    pub dot: Color32,
    pub text_color: Color32,
    pub sidebar_sub: String,
}

pub struct MeldHopApp {
    pub(super) runtime: Arc<Runtime>,
    pub(super) peers: Vec<Peer>,
    pub root: PathBuf,
    pub db: Connection,
    pub appearance: Appearance,
    pub accessibility: AccessibilityPrefs,
    pub settings_page: SettingsPage,
    pub(super) start_page: NavTab,
    pub(super) navigation: navigation::Navigation,
    pub(super) mini: mini::MiniWindow,
    // The device catalog is independent of the active conversation.
    pub(super) theme_catalog: Option<Connection>,
    pub custom_hex: String,
    pub theme_name: String,
    pub renaming: Option<usize>,
    pub theme_error: String,
    pub show_custom: bool,
    pub show_themes: bool,
    pub palette: Palette,
    pub theme_applied: bool,
    last_theme_check: Instant,
    pub sidebar_collapsed: bool,
    pub tab: NavTab,
    pub workspace_subview: WorkspaceSubView,
    pub workspace_search_open: bool,
    pub files_tab: FilesSubTab,

    // Identity & peer state
    pub(super) peer: Option<Peer>,
    pub(super) peer_fingerprint: String,
    pub(super) peer_hint_ip: Option<Ipv4Addr>,
    pub(super) manual_ip_input: String,
    pub(super) peer_permissions: storage::PeerPermissions,
    pub(super) peer_features: Option<meldhop_protocol::Features>,
    pub(super) listening: bool,
    pub(super) reachable_ip: Option<Ipv4Addr>,
    pub(super) reachable_rtt_ms: Option<u64>,
    pub(super) reachable_transport: Option<TransportKind>,
    pub(super) last_seen: Option<Instant>,
    pub(super) last_probe: Option<Instant>,
    pub(super) probe_error: String,

    // Worker / pairing / tray / network
    pub(super) listener_worker: Option<JoinHandle<()>>,
    pub(super) pairing_worker: Option<JoinHandle<()>>,
    pub(super) tray_enabled: bool,
    pub(super) tray: Option<crate::system::TrayController>,
    pub(super) tray_quitting: bool,
    pub(super) minimize_to_tray: bool,
    pub(super) start_with_windows: bool,
    pub(super) last_iface_check: Instant,
    pub(super) last_iface_sig: Vec<(String, Ipv4Addr)>,
    pub(super) event_tx: mpsc::Sender<AppEvent>,
    pub(super) event_rx: mpsc::Receiver<AppEvent>,
    pub(crate) adding_device: bool,
    pub(super) pairing_ip_input: String,
    pub(super) local_ifaces: Vec<LocalInterface>,
    pub(super) firewall_status: crate::system::FirewallStatus,
    pub(super) qr: Option<egui::TextureHandle>,
    pub(super) confirm_forget: bool,
    pub(super) confirm_forget_peer: Option<Peer>,
    pub(super) rename_peer_modal: Option<(Peer, String)>,
    pub(super) open_peer_menu_id: Option<String>,
    pub(super) open_msg_menu_id: Option<i64>,
    pub(super) device_response: String,
    pub(super) control: Option<(meldhop_protocol::Action, oneshot::Sender<bool>)>,
    pub(super) control_session_req: Option<(String, oneshot::Sender<bool>)>,
    pub(super) control_power_confirm: Option<(String, oneshot::Sender<bool>)>,
    pub(super) control_request: u64,
    pub(super) requesting_control: bool,
    pub(super) remote_client_session_id: Option<String>,
    pub(super) remote_text_input: String,
    pub(super) remote_screen_tex: Option<egui::TextureHandle>,
    pub(super) approval: Option<(String, oneshot::Sender<bool>)>,

    // Workspace & composer
    pub inbox_items: Arc<[InboxItem]>,
    pub(super) timeline: workspace::TimelineLayout,
    pub(super) inbox_search: String,
    pub(super) inbox_filter: InboxFilter,
    pub(super) direction_filter: DirectionFilter,
    pub(super) saved_only: bool,
    pub(super) loading_thumbnails: HashMap<i64, oneshot::Receiver<Option<egui::ColorImage>>>,
    pub(super) thumbnails: HashMap<i64, Option<egui::TextureHandle>>,
    pub(super) preview_modal: Option<PreviewModal>,
    pub staged_files: Vec<(String, PathBuf, u64)>,
    pub compose_text: String,
    pub(super) reply_quote: Option<String>,
    pub(crate) active_transfer: Option<ActiveTransfer>,
    pub(super) in_flight_items: HashMap<i64, InFlightItem>,
    pub(super) retry_sources: HashMap<i64, RetryPayload>,
    pub(super) pending_note_inbox_id: Option<i64>,
    pub(super) attachment_removed_hint: bool,
    pub(super) show_timeline_filters: bool,
    pub(super) scroll_to_latest_requested: bool,
    pub(super) chat_show_latest: bool,
    pub(super) clipboard_modal: Option<ClipboardModalDraft>,
    pub(super) clipboard_submitted_at: Option<Instant>,
    pub(super) copied_to_pc_toast: Option<(String, Instant)>,
    pub(super) devices_details_open: bool,
    pub(super) copy_feedback: Option<(CopyFeedbackTarget, Instant)>,

    // Clipboard
    pub(super) shared_clipboard: bool,
    pub(super) last_clipboard_seen: Option<String>,
    pub(super) last_clipboard_image_hash: Option<[u8; 32]>,
    pub(super) last_clipboard_seq: u32,
    pub(super) last_clipboard_poll: Instant,
    pub(super) clipboard_entries: Vec<ClipboardEntry>,

    // Files explorer (Paired device & This device)
    pub phone_roots: Vec<RemoteRoot>,
    pub phone_listing: Option<files::FolderView>,
    pub(super) phone_breadcrumbs: Vec<(String, String)>,
    pub phone_current_root: Option<RemoteRoot>,
    pub(super) phone_browse_loading: bool,
    pub(super) phone_browse_error: String,
    pub(super) local_current_dir: Option<PathBuf>,
    pub(super) local_selected_root: Option<String>,
    pub(super) file_search: String,
    pub(super) file_sort: FileSort,
    pub(super) file_sort_desc: bool,
    pub(super) file_filter: FileBrowseFilter,
    pub file_grid: bool,
    pub(super) file_favs_only: bool,
    pub(super) files_split_view: bool,
    pub(super) request_folder_modal: Option<(String, bool)>,
    pub(super) selected_file_ids: std::collections::HashSet<String>,
    pub(super) file_clipboard: Option<(String, meldhop_protocol::RemoteEntry)>,
    pub(super) new_folder_name: String,
    pub(super) rename_entry_modal: Option<(String, meldhop_protocol::RemoteEntry, String)>,
    pub(super) delete_entry_modal: Option<(String, Vec<meldhop_protocol::RemoteEntry>)>,
    pub(super) props_entry_modal: Option<meldhop_protocol::RemoteEntry>,
    pub(super) active_transfer_started_at: Option<Instant>,
    pub(super) paused_pull: Option<(String, meldhop_protocol::RemoteEntry, Option<PathBuf>)>,
    pub(super) phone_summary: Option<meldhop_protocol::PhoneSummaryPayload>,
    pub(super) ephemeral_preview: Option<(String, String, Instant)>,

    // Folder sync
    pub(super) backup: Option<(i64, Arc<AtomicBool>)>,
    pub(super) backup_status: String,
    pub(super) auto_sync: bool,
    pub(super) sync_schedule: sync::Schedule,
    pub(super) sync_pairs: Vec<SyncPair>,
    pub(super) sync_pc_folder_input: String,
    pub(super) sync_phone_folder_id: Option<String>,
    pub(super) sync_direction_idx: usize,
    pub(super) sync_conflict_idx: usize,
    pub(super) sync_exclusions_input: String,
    pub(super) sync_max_mb_input: String,
    pub(super) sync_network_idx: usize,
    pub(super) sync_safe_delete: bool,
    pub(super) sync_stats_cache: HashMap<String, SyncFolderStats>,
    pub(super) versions_modal: Option<(PathBuf, Vec<crate::backup::VersionedFile>)>,

    // Downloads
    pub(super) download_handoffs: Vec<DownloadHandoffEntry>,
    pub(super) dl_url_input: String,
    pub(super) dl_filename_input: String,
    pub(super) active_downloads: HashMap<i64, Arc<AtomicBool>>,

    // In-app updater (manual checks only)
    pub(super) update_state: UpdateState,

    // Temporary LocalSend-style Wi-Fi browser file sharing
    pub(super) lan_share_draft: Option<LanShareDraft>,
    pub(super) active_lan_share: Option<crate::lan_share::LanShareSession>,
    pub(super) lan_share_qr: Option<egui::TextureHandle>,
    pub(super) lan_share_modal_open: bool,
    pub(super) lan_share_error: String,

    // LocalSend v2 discovery, settings, and nearby LAN devices
    pub(super) localsend_prefs: crate::localsend_prefs::LocalSendPrefs,
    pub(super) localsend_svc: Option<crate::localsend::LocalSendService>,
    pub(super) stopping_localsend: Option<tokio::sync::watch::Sender<bool>>,
    pub(super) localsend_tx: mpsc::Sender<crate::localsend::LocalSendEvent>,
    pub(super) localsend_rx: mpsc::Receiver<crate::localsend::LocalSendEvent>,
    pub(super) nearby_devices: Vec<crate::localsend::LocalSendDevice>,
    pub(super) selected_nearby_fps: std::collections::HashSet<String>,
    pub(super) localsend_logs: std::collections::VecDeque<String>,
    pub(super) localsend_pending_approval:
        Option<(crate::localsend::PendingLanOffer, oneshot::Sender<bool>)>,
    pub(super) localsend_status_note: String,
    pub(super) localsend_http_ok: bool,
    pub(super) localsend_mcast_ok: bool,
    pub(super) ls_pin_draft: String,
    pub(super) ls_whitelist_draft: String,
    pub(super) ls_blacklist_draft: String,
    pub(super) ls_port_draft: String,
    pub(super) ls_mcast_draft: String,
    pub(super) ls_text_draft: String,
    pub(super) ls_outbound_pin: Option<(String, String)>,
    pub(super) window_placement_applied: bool,
    pub(super) last_placement_save: Instant,

    pub(super) error_banner: String,
}

#[derive(Clone)]
pub struct LanShareDraft {
    pub folder: Option<PathBuf>,
    pub offer_media: bool,
    pub host_note: String,
    pub file_paths: Vec<PathBuf>,
    pub summary_name: String,
    pub bind_ip_idx: usize,
    pub password: String,
    pub approval_mode: crate::lan_share::ApprovalMode,
    pub one_time: bool,
    pub allow_upload: bool,
    pub ttl_idx: usize,
}

#[derive(Clone)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(crate::updater::UpdateInfo),
    Downloading {
        info: crate::updater::UpdateInfo,
        transferred: u64,
        total: u64,
        cancel: Arc<AtomicBool>,
    },
    Ready(crate::updater::VerifiedUpdate),
    Error(String),
}

/// Keep the window usable when Windows denies access to Credential Manager.
/// Never substitute a blank profile or a different identity on failure.
#[allow(dead_code)]
pub struct Startup {
    pub(crate) runtime: Arc<Runtime>,
    pub(crate) workspace: Option<MeldHopApp>,
    pub(crate) secure_storage_error: bool,
}

#[allow(dead_code)]
impl Startup {
    pub fn new(runtime: Runtime) -> Self {
        let mut state = Self {
            runtime: Arc::new(runtime),
            workspace: None,
            secure_storage_error: false,
        };
        state.retry();
        state
    }

    fn retry(&mut self) {
        self.apply_result(MeldHopApp::load(self.runtime.clone()));
    }

    pub(crate) fn apply_result(&mut self, result: Result<MeldHopApp>) {
        match result {
            Ok(app) => {
                self.workspace = Some(app);
            }
            Err(error) => {
                self.secure_storage_error = error.downcast_ref::<keyring::Error>().is_some();
                self.workspace = None;
            }
        }
    }
}

impl eframe::App for Startup {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(app) = &mut self.workspace {
            return eframe::App::update(app, ctx, frame);
        }
        let palette = Accent::Cobalt.palette(ThemeMode::System.is_dark());
        if ctx.style().visuals.panel_fill != palette.surface {
            apply_visuals(ctx, &palette);
        }
        chrome::title_bar(ctx, palette, None, SIDEBAR);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.surface))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.33);
                    ui.label(
                        RichText::new("MeldHop could not open your workspace")
                            .role(Type::HeadlineMd)
                            .color(palette.on_surface),
                    );
                    ui.add_space(MD);
                    ui.label(
                        RichText::new(if self.secure_storage_error {
                            "Windows Credential Manager is unavailable. Restore access and retry to load your paired devices."
                        } else {
                            "Check that your local data folder is accessible, then retry."
                        })
                        .role(Type::BodyMd)
                        .color(palette.on_surface_variant),
                    );
                    ui.add_space(LG);
                    if components::primary_button(ui, &palette, true, "Retry").clicked() {
                        self.retry();
                    }
                });
            });
    }
}

impl MeldHopApp {
    pub fn theme_file_path(&self) -> PathBuf {
        theme_file::default_theme_path(&self.root)
    }

    pub fn sync_theme_file(&mut self, ctx: &egui::Context, force: bool) {
        if !self.appearance.use_file_theme {
            if theme_file::get_file_theme().is_some() {
                theme_file::set_file_theme(None);
                self.reapply_palette(ctx);
            }
            return;
        }
        let path = self.theme_file_path();
        if force {
            theme_file::reset_watcher();
        }
        if let Some(loaded) = theme_file::check_theme_file_changes(&path) {
            theme_file::set_file_theme(Some(loaded));
            self.reapply_palette(ctx);
        }
    }

    fn reapply_palette(&mut self, ctx: &egui::Context) {
        let file = self
            .appearance
            .use_file_theme
            .then(theme_file::get_file_theme)
            .flatten();
        let look = self.appearance.resolve_look(file.as_ref());
        theme::set_active_look(look);
        let dark = match (
            self.appearance.use_file_theme,
            file.as_ref().and_then(|f| f.prefers_light()),
        ) {
            (true, Some(light)) => !light,
            _ => self.appearance.mode.is_dark(),
        };
        let next = self.appearance.resolve_palette(dark, file.as_ref());
        self.palette = next;
        apply_visuals(ctx, &self.palette);
        theme::apply_accessibility(ctx, &self.palette, &self.accessibility);
        self.theme_applied = true;
    }

    pub fn apply_theme(&mut self, ctx: &egui::Context, mode: ThemeMode) {
        self.appearance.mode = mode;
        let file = if self.appearance.use_file_theme {
            if theme_file::get_file_theme().is_none() {
                let path = self.theme_file_path();
                if let Ok(loaded) = theme_file::load_theme_file(&path) {
                    theme_file::set_file_theme(Some(loaded));
                }
            }
            theme_file::get_file_theme()
        } else {
            theme_file::set_file_theme(None);
            None
        };
        let look = self.appearance.resolve_look(file.as_ref());
        theme::set_active_look(look);
        let next = self
            .appearance
            .resolve_palette(mode.is_dark(), file.as_ref());
        if !self.theme_applied || self.palette != next {
            self.palette = next;
            apply_visuals(ctx, &self.palette);
            theme::apply_accessibility(ctx, &self.palette, &self.accessibility);
            self.theme_applied = true;
        }
        if let Err(e) = self
            .appearance
            .save(self.theme_catalog.as_ref().unwrap_or(&self.db))
        {
            self.theme_error = format!("Could not save appearance. {e}");
        }
    }

    fn load_start_page(db: &Connection) -> Result<NavTab> {
        Ok(match storage::get_setting(db, "start_page")?.as_deref() {
            Some("files") => NavTab::Files,
            Some("devices") => NavTab::Devices,
            Some("settings") => NavTab::Settings,
            _ => NavTab::Workspace,
        })
    }

    pub(super) fn save_start_page(&mut self, tab: NavTab) {
        let key = match tab {
            NavTab::Files => "files",
            NavTab::Devices => "devices",
            NavTab::Settings => "settings",
            NavTab::Workspace | NavTab::Remote => "workspace",
        };
        match storage::set_setting(
            self.theme_catalog.as_ref().unwrap_or(&self.db),
            "start_page",
            key,
        ) {
            Ok(()) => self.start_page = tab,
            Err(e) => self.error_banner = format!("Could not save launch preference. {e}"),
        }
    }

    pub(super) fn toggle_sidebar(&mut self) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        if let Err(e) = storage::set_setting(
            self.theme_catalog.as_ref().unwrap_or(&self.db),
            "sidebar_collapsed",
            if self.sidebar_collapsed {
                "true"
            } else {
                "false"
            },
        ) {
            self.error_banner = format!("Could not save sidebar preference. {e}");
        }
    }

    pub(super) fn apply_accessibility(&mut self, ctx: &egui::Context) {
        theme::apply_accessibility(ctx, &self.palette, &self.accessibility);
        if let Err(e) = self
            .accessibility
            .save(self.theme_catalog.as_ref().unwrap_or(&self.db))
        {
            self.error_banner = format!("Could not save accessibility settings. {e}");
        }
    }

    pub(super) fn reload_workspace(&mut self, ctx: &egui::Context) {
        self.leave_mini(ctx);
        let tray_enabled = self.tray_enabled;
        let tray = self.tray.take();
        self.invalidate_sync_connection();
        self.stop_listener();
        self.stop_pairing();
        match Self::load(self.runtime.clone()) {
            Ok(mut next) => {
                next.tab = NavTab::Workspace;
                next.tray_enabled = tray_enabled;
                next.tray = tray;
                next.appearance = self.appearance.clone();
                next.accessibility = self.accessibility.clone();
                next.palette = self.palette;
                next.theme_applied = true;
                *self = next;
                self.ensure_listener(ctx);
            }
            Err(err) => {
                self.tray = tray;
                self.error_banner = err.to_string();
            }
        }
    }

    pub fn load(runtime: Arc<Runtime>) -> Result<Self> {
        match storage::read_credential::<Identity>("identity")? {
            Some(id) if id.matches_server_name() => {}
            existing => {
                let name = existing
                    .map(|id| id.peer.name)
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| "My PC".into());
                storage::save_credential("identity", &Identity::create(name)?)?;
            }
        }
        let base = storage::app_root()?;
        let catalog = storage::open_db(&base)?;
        let peer: Option<Peer> = storage::read_credential("phone")?;
        if let Some(p) = &peer {
            let had_legacy = storage::get_setting(&catalog, "legacy_peer")?.is_some();
            storage::migrate_legacy_catalog_entry(&catalog, p)?;
            if !had_legacy
                && let Some(ip) = storage::read_credential::<String>("peer_hint_ip")?
                    .and_then(|ip| ip.parse().ok())
            {
                storage::remember_ip(p, ip);
            }
            if !storage::profiles()?
                .iter()
                .any(|other| other.certificate == p.certificate)
            {
                storage::enroll(p)?;
            }
        }
        let peers = storage::profiles()?;
        let peer = peer.or_else(|| peers.first().cloned());
        let root = match &peer {
            Some(p) => storage::profile_dir(&base, p)?,
            None => base,
        };
        let peer_hint_ip: Option<Ipv4Addr> = peer
            .as_ref()
            .and_then(|p| {
                storage::read_credential::<String>(&format!("hint-{}", trusted::peer_id(p)))
                    .ok()
                    .flatten()
            })
            .and_then(|s| s.parse().ok());
        let mut app = Self::from_profile(runtime, root, peer, peers, peer_hint_ip)?;
        app.appearance = Appearance::load(&catalog, app.appearance.mode)?;
        app.accessibility = AccessibilityPrefs::load(&catalog)?;
        app.palette = app.appearance.accent.palette(app.appearance.mode.is_dark());
        app.sidebar_collapsed =
            storage::get_setting(&catalog, "sidebar_collapsed")?.as_deref() == Some("true");
        app.start_page = Self::load_start_page(&catalog)?;
        app.tab = app.start_page;
        app.theme_catalog = Some(catalog);
        app.tray_enabled = true;
        Ok(app)
    }

    pub fn from_profile(
        runtime: Arc<Runtime>,
        root: PathBuf,
        peer: Option<Peer>,
        peers: Vec<Peer>,
        peer_hint_ip: Option<Ipv4Addr>,
    ) -> Result<Self> {
        let db = storage::open_db(&root)?;
        let peer_fingerprint = peer
            .as_ref()
            .map(trusted::peer_fingerprint)
            .unwrap_or_default();
        let manual_ip_input = storage::get_setting(&db, "manual_peer_ip")?.unwrap_or_default();
        let peer_permissions = storage::read_peer_permissions(&db)?;
        let shared_clipboard =
            storage::get_setting(&db, "shared_clipboard")?.as_deref() == Some("true");
        let legacy = match storage::get_setting(&db, "theme_mode")?.as_deref() {
            Some("dark") => ThemeMode::Dark,
            Some("light") => ThemeMode::Light,
            _ => ThemeMode::System,
        };
        let appearance = Appearance::load(&db, legacy)?;
        let accessibility = AccessibilityPrefs::load(&db)?;
        let palette = appearance.accent.palette(appearance.mode.is_dark());

        let local_ifaces = net::local_interfaces();
        let mut last_iface_sig: Vec<(String, Ipv4Addr)> = local_ifaces
            .iter()
            .map(|i| (i.name.clone(), i.ip))
            .collect();
        last_iface_sig.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        let start_page = Self::load_start_page(&db)?;
        let sidebar_collapsed =
            storage::get_setting(&db, "sidebar_collapsed")?.as_deref() == Some("true");
        let minimize_to_tray =
            storage::get_setting(&db, "minimize_to_tray")?.as_deref() == Some("true");
        let start_with_windows = crate::system::is_startup_enabled();
        let default_pair_ip = net::preferred_pair_ip(&local_ifaces)
            .map(|ip| ip.to_string())
            .unwrap_or_default();

        storage::fail_stale_sending_items(&db)?;
        let inbox_items = storage::list_inbox(&db)?;
        let clipboard_entries = storage::list_clipboard(&db)?;
        let auto_sync = storage::get_setting(&db, "auto_sync")?.as_deref() == Some("true");
        let sync_pairs = storage::list_sync_pairs(&db)?;
        let download_handoffs = storage::list_download_handoffs(&db)?;

        let (event_tx, event_rx) = mpsc::channel();
        let (localsend_tx, localsend_rx) = mpsc::channel();
        let localsend_prefs = crate::localsend_prefs::LocalSendPrefs::load(&db).unwrap_or_default();
        let ls_pin_draft = localsend_prefs.receive_pin.clone().unwrap_or_default();
        let ls_whitelist_draft = localsend_prefs.whitelist_csv();
        let ls_blacklist_draft = localsend_prefs.blacklist_csv();
        let ls_port_draft = localsend_prefs.port.to_string();
        let ls_mcast_draft = localsend_prefs.multicast_group.clone();
        let initial_clip = if shared_clipboard {
            arboard::Clipboard::new()
                .ok()
                .and_then(|mut c| c.get_text().ok())
        } else {
            None
        };
        let initial_clip_img = if shared_clipboard && initial_clip.is_none() {
            Self::current_clipboard_image_hash()
        } else {
            None
        };

        Ok(Self {
            runtime,
            peers,
            root,
            db,
            appearance,
            accessibility,
            settings_page: SettingsPage::default(),
            start_page,
            navigation: navigation::Navigation::default(),
            mini: mini::MiniWindow::default(),
            theme_catalog: None,
            theme_name: String::new(),
            custom_hex: String::new(),
            renaming: None,
            theme_error: String::new(),
            show_custom: false,
            show_themes: false,
            palette,
            theme_applied: false,
            last_theme_check: Instant::now(),
            sidebar_collapsed,
            tab: start_page,
            workspace_subview: WorkspaceSubView::Chat,
            workspace_search_open: false,
            files_tab: FilesSubTab::PairedDevice,
            peer,
            peer_fingerprint,
            peer_hint_ip,
            manual_ip_input,
            peer_permissions,
            peer_features: None,
            listening: false,
            reachable_ip: None,
            reachable_rtt_ms: None,
            reachable_transport: None,
            last_seen: None,
            last_probe: None,
            probe_error: String::new(),
            listener_worker: None,
            pairing_worker: None,
            tray_enabled: false,
            tray: None,
            tray_quitting: false,
            minimize_to_tray,
            start_with_windows,
            last_iface_check: Instant::now(),
            last_iface_sig,
            event_tx,
            event_rx,
            adding_device: false,
            pairing_ip_input: default_pair_ip,
            local_ifaces,
            firewall_status: crate::system::current_firewall_status(),
            qr: None,
            confirm_forget: false,
            confirm_forget_peer: None,
            rename_peer_modal: None,
            open_peer_menu_id: None,
            open_msg_menu_id: None,
            device_response: String::new(),
            control: None,
            control_session_req: None,
            control_power_confirm: None,
            control_request: 0,
            requesting_control: false,
            remote_client_session_id: None,
            remote_text_input: String::new(),
            remote_screen_tex: None,
            approval: None,
            inbox_items,
            timeline: workspace::TimelineLayout::default(),
            inbox_search: String::new(),
            inbox_filter: InboxFilter::All,
            direction_filter: DirectionFilter::All,
            saved_only: false,
            thumbnails: HashMap::new(),
            loading_thumbnails: HashMap::new(),
            preview_modal: None,
            staged_files: Vec::new(),
            compose_text: String::new(),
            reply_quote: None,
            active_transfer: None,
            in_flight_items: HashMap::new(),
            retry_sources: HashMap::new(),
            pending_note_inbox_id: None,
            attachment_removed_hint: false,
            show_timeline_filters: false,
            scroll_to_latest_requested: false,
            chat_show_latest: false,
            clipboard_modal: None,
            clipboard_submitted_at: None,
            copied_to_pc_toast: None,
            devices_details_open: false,
            copy_feedback: None,
            shared_clipboard,
            last_clipboard_seen: initial_clip,
            last_clipboard_image_hash: initial_clip_img,
            last_clipboard_seq: Self::clipboard_sequence_number(),
            last_clipboard_poll: Instant::now(),
            clipboard_entries,
            phone_roots: Vec::new(),
            phone_listing: None,
            phone_breadcrumbs: Vec::new(),
            phone_current_root: None,
            phone_browse_loading: false,
            phone_browse_error: String::new(),
            local_current_dir: None,
            local_selected_root: None,
            file_search: String::new(),
            file_sort: FileSort::Name,
            file_sort_desc: false,
            file_filter: FileBrowseFilter::All,
            file_grid: false,
            file_favs_only: false,
            files_split_view: false,
            request_folder_modal: None,
            selected_file_ids: std::collections::HashSet::new(),
            file_clipboard: None,
            new_folder_name: String::new(),
            rename_entry_modal: None,
            delete_entry_modal: None,
            props_entry_modal: None,
            active_transfer_started_at: None,
            paused_pull: None,
            phone_summary: None,
            ephemeral_preview: None,
            backup: None,
            backup_status: String::new(),
            auto_sync,
            sync_schedule: Default::default(),
            sync_pairs,
            sync_pc_folder_input: String::new(),
            sync_phone_folder_id: None,
            sync_direction_idx: 1,
            sync_conflict_idx: 3,
            sync_exclusions_input: "*.tmp,*.part,Thumbs.db,.DS_Store".into(),
            sync_max_mb_input: "0".into(),
            sync_network_idx: 0,
            sync_safe_delete: false,
            sync_stats_cache: HashMap::new(),
            versions_modal: None,
            download_handoffs,
            dl_url_input: String::new(),
            dl_filename_input: String::new(),
            active_downloads: HashMap::new(),
            update_state: UpdateState::Idle,
            lan_share_draft: None,
            active_lan_share: None,
            lan_share_qr: None,
            lan_share_modal_open: false,
            lan_share_error: String::new(),
            localsend_prefs,
            localsend_svc: None,
            stopping_localsend: None,
            localsend_tx,
            localsend_rx,
            nearby_devices: Vec::new(),
            selected_nearby_fps: std::collections::HashSet::new(),
            localsend_logs: std::collections::VecDeque::new(),
            localsend_pending_approval: None,
            localsend_status_note: String::new(),
            localsend_http_ok: false,
            localsend_mcast_ok: false,
            ls_pin_draft,
            ls_whitelist_draft,
            ls_blacklist_draft,
            ls_port_draft,
            ls_mcast_draft,
            ls_text_draft: String::new(),
            ls_outbound_pin: None,
            window_placement_applied: false,
            last_placement_save: Instant::now(),
            error_banner: String::new(),
        })
    }

    pub(super) fn events(&self, ctx: &egui::Context) -> Events {
        Events(self.event_tx.clone(), ctx.clone())
    }

    pub(super) fn effective_hint_ip(&self) -> Option<Ipv4Addr> {
        self.manual_ip_input
            .trim()
            .parse::<Ipv4Addr>()
            .ok()
            .or(self.reachable_ip)
            .or(self.peer_hint_ip)
    }

    pub(super) fn ensure_listener(&mut self, ctx: &egui::Context) {
        if let Some(peer) = self.peer.clone()
            && self.listener_worker.is_none()
            && self.error_banner.is_empty()
        {
            self.listener_worker = Some(net::spawn_listener(
                &self.runtime,
                peer,
                self.root.clone(),
                self.events(ctx),
            ));
            self.trigger_probe(ctx);
        }
    }

    fn reset_control(&mut self) {
        self.requesting_control = false;
        self.remote_client_session_id = None;
        self.remote_screen_tex = None;
        self.device_response.clear();
        crate::device::revoke_session();
    }

    fn clear_phone_folder(&mut self) {
        self.file_clipboard = None;
        self.paused_pull = None;
        self.clear_folder_view();
    }

    pub(super) fn clear_folder_view(&mut self) {
        self.phone_listing = None;
        self.phone_current_root = None;
        self.rename_entry_modal = None;
        self.delete_entry_modal = None;
        self.props_entry_modal = None;
        self.phone_breadcrumbs.clear();
        self.selected_file_ids.clear();
        self.file_search.clear();
        self.new_folder_name.clear();
    }

    pub(super) fn stop_listener(&mut self) {
        if let Some(h) = self.listener_worker.take() {
            h.abort();
        }
        self.clear_phone_folder();
        self.phone_roots.clear();
        self.sync_phone_folder_id = None;
        self.reset_control();
        self.listening = false;
        self.reachable_ip = None;
        self.reachable_rtt_ms = None;
        self.reachable_transport = None;
        self.last_seen = None;
    }

    pub(super) fn stop_pairing(&mut self) {
        if let Some(h) = self.pairing_worker.take() {
            h.abort();
        }
        self.qr = None;
        self.approval = None;
    }

    pub(super) fn trigger_probe(&mut self, ctx: &egui::Context) {
        if let Some(peer) = self.peer.clone() {
            self.last_probe = Some(Instant::now());
            net::spawn_probe(
                &self.runtime,
                peer,
                self.effective_hint_ip(),
                self.events(ctx),
            );
        }
    }

    pub(super) fn maybe_fetch_phone_roots(&mut self, ctx: &egui::Context) {
        if self.peer.is_some()
            && self.phone_roots.is_empty()
            && !self.phone_browse_loading
            && let Some(peer) = self.peer.clone()
        {
            self.phone_browse_loading = true;
            net::spawn_list_roots(
                &self.runtime,
                peer,
                self.effective_hint_ip(),
                self.events(ctx),
            );
        }
    }

    pub(super) fn is_peer_online(&self) -> bool {
        self.peer.is_some()
            && self
                .last_seen
                .is_some_and(|s| s.elapsed() < Duration::from_secs(45))
    }

    pub(super) fn status_badge(&self) -> StatusBadge {
        let p = &self.palette;
        if self.peer.is_none() {
            return StatusBadge {
                text: "No device".into(),
                bg: p.surface_container,
                dot: p.on_surface_variant,
                text_color: p.on_surface_variant,
                sidebar_sub: "Not paired".into(),
            };
        }
        let transport = self
            .reachable_transport
            .as_ref()
            .map(|t| t.label())
            .unwrap_or("Reachable");
        let text = match self.reachable_rtt_ms {
            Some(ms) => format!("{transport} · {ms} ms"),
            None => transport.to_string(),
        };
        if self.is_peer_online() {
            return StatusBadge {
                text,
                bg: p.success_container,
                dot: p.success,
                text_color: p.success,
                sidebar_sub: format!("{transport} · Online"),
            };
        }
        StatusBadge {
            text: "Offline".into(),
            bg: p.on_warning,
            dot: p.warning,
            text_color: p.warning,
            sidebar_sub: if self.listening {
                "Offline"
            } else {
                "Listening paused"
            }
            .into(),
        }
    }

    pub(super) fn poll_network_switch(&mut self, ctx: &egui::Context) {
        if self.last_iface_check.elapsed() < Duration::from_secs(4) {
            return;
        }
        self.last_iface_check = Instant::now();
        let next_ifaces = net::local_interfaces();
        let mut next_sig: Vec<(String, Ipv4Addr)> =
            next_ifaces.iter().map(|i| (i.name.clone(), i.ip)).collect();
        next_sig.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        if next_sig != self.last_iface_sig {
            self.invalidate_sync_connection();
            self.local_ifaces = next_ifaces;
            self.last_iface_sig = next_sig;
            if self.peer.is_some()
                && self.active_transfer.is_none()
                && self.in_flight_items.is_empty()
                && self.backup.is_none()
            {
                self.stop_listener();
                self.ensure_listener(ctx);
            }
        }
    }

    pub(super) fn toggle_all_sync_paused(&mut self) {
        let any_active = self.sync_pairs.iter().any(|p| !p.paused);
        if any_active && let Some((_, cancel)) = &self.backup {
            cancel.store(true, Ordering::Relaxed);
        }
        for pair in &self.sync_pairs {
            let _ = storage::set_sync_pair_paused(&self.db, pair.id, any_active);
        }
        self.sync_pairs = storage::list_sync_pairs(&self.db).unwrap_or_default();
        self.backup_status = if any_active {
            "Paused all sync pairs from system tray.".into()
        } else {
            "Resumed sync pairs from system tray.".into()
        };
    }

    pub(super) fn phone_access(&self) -> meldhop_protocol::Features {
        let mut f = self.peer_features.clone().unwrap_or_default();
        f.phone_status &= self.peer_permissions.allow_phone_status;
        f.calls &= self.peer_permissions.allow_phone_calls;
        f.contacts &= self.peer_permissions.allow_phone_contacts;
        f.notifications &= self.peer_permissions.allow_phone_notifications;
        f
    }

    pub(super) fn clear_phone_data(&mut self) {
        self.phone_summary = None;
        self.ephemeral_preview = None;
        self.device_response.clear();
    }

    pub(super) fn poll_events(&mut self, ctx: &egui::Context) {
        if self
            .ephemeral_preview
            .as_ref()
            .is_some_and(|(_, _, start)| start.elapsed() >= Duration::from_secs(15))
        {
            self.ephemeral_preview = None;
        }
        while let Ok(event) = self.event_rx.try_recv() {
            match event {
                AppEvent::Qr(qr) => {
                    let width = qr.width();
                    let side = width + 8;
                    let mut pixels = vec![QR_PAPER; side * side];
                    for (i, color) in qr.into_colors().into_iter().enumerate() {
                        if color == qrcode::Color::Dark {
                            pixels[(i / width + 4) * side + i % width + 4] = QR_INK;
                        }
                    }
                    self.qr = Some(ctx.load_texture(
                        "Pairing",
                        egui::ColorImage::new([side, side], pixels),
                        egui::TextureOptions::NEAREST,
                    ));
                }
                AppEvent::Approval(name, tx) => {
                    self.qr = None;
                    self.approval = Some((name, tx));
                }
                AppEvent::Paired { peer, remote_ip } => {
                    if let Some(ip) = remote_ip {
                        storage::remember_ip(&peer, ip);
                    }
                    self.reload_workspace(ctx);
                    return;
                }
                AppEvent::DeviceResponse(msg) => self.device_response = msg,
                AppEvent::PhoneStatus(msg) => {
                    if self.phone_access().phone_status {
                        self.device_response = msg;
                    }
                }
                AppEvent::Control(action, decision) => {
                    if self.control.is_some() {
                        let _ = decision.send(false);
                    } else {
                        self.control = Some((action, decision));
                    }
                }
                AppEvent::ControlSessionRequest(peer_name, decision) => {
                    if self.control_session_req.is_some() {
                        let _ = decision.send(false);
                    } else {
                        self.control_session_req = Some((peer_name, decision));
                    }
                }
                AppEvent::ControlPowerConfirm(op, decision) => {
                    if self.control_power_confirm.is_some() {
                        let _ = decision.send(false);
                    } else {
                        self.control_power_confirm = Some((op, decision));
                    }
                }
                AppEvent::RemoteFeedback {
                    session_id,
                    message,
                    ended,
                } => {
                    if self.remote_client_session_id.as_ref() != Some(&session_id) {
                        continue;
                    }
                    if ended {
                        self.remote_client_session_id = None;
                        self.remote_screen_tex = None;
                    }
                    self.device_response = message;
                }
                AppEvent::RemoteClientSession {
                    request,
                    session_id,
                    message,
                } => {
                    if request != self.control_request || !self.requesting_control {
                        continue;
                    }
                    self.requesting_control = false;
                    self.remote_client_session_id = session_id;
                    if self.remote_client_session_id.is_none() {
                        self.remote_screen_tex = None;
                    }
                    self.device_response = message;
                }
                AppEvent::RemoteScreenFrame(sid, frame) => {
                    if self.remote_client_session_id.as_ref() != Some(&sid) {
                        continue;
                    }
                    if let Ok(bytes) = crate::device::decode_base64(&frame.jpeg_base64)
                        && let Ok(img) = image::load_from_memory(&bytes)
                    {
                        let rgba = img.to_rgba8();
                        let size = [rgba.width() as usize, rgba.height() as usize];
                        let color_img =
                            egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                        self.remote_screen_tex = Some(ctx.load_texture(
                            "remote_screen_preview",
                            color_img,
                            egui::TextureOptions::LINEAR,
                        ));
                        self.device_response = frame.message;
                    }
                }
                AppEvent::RemoteControlChanged => {}
                AppEvent::Backup(message, finished) => {
                    self.backup_status = message;
                    if finished {
                        if let Some((id, _)) = self.backup.take() {
                            self.sync_schedule.finished(id, Instant::now());
                        }
                        self.sync_stats_cache.clear();
                    }
                }
                AppEvent::Listening => self.listening = true,
                AppEvent::PeerReachable {
                    ip,
                    rtt_ms,
                    transport,
                } => {
                    self.reachable_ip = Some(ip);
                    self.peer_hint_ip = Some(ip);
                    if rtt_ms.is_some() {
                        self.reachable_rtt_ms = rtt_ms;
                    }
                    self.reachable_transport = Some(transport);
                    self.last_seen = Some(Instant::now());
                    self.probe_error.clear();
                }
                AppEvent::PeerFeatures(features) => {
                    if self.peer_features.as_ref() != Some(&features) {
                        self.clear_phone_data();
                    }
                    if let Some((id, flag)) = &self.backup
                        && self.sync_pairs.iter().any(|p| {
                            p.id == *id
                                && !crate::backup::can_sync(
                                    p,
                                    &features,
                                    self.reachable_transport.as_ref(),
                                )
                        })
                    {
                        flag.store(true, Ordering::Relaxed);
                    }
                    if !features.remote_control {
                        self.remote_client_session_id = None;
                        self.remote_screen_tex = None;
                        self.requesting_control = false;
                    }
                    self.peer_features = Some(features);
                }
                AppEvent::PeerUnreachable(msg) => {
                    self.reset_control();
                    self.clear_phone_folder();
                    self.phone_roots.clear();
                    self.invalidate_sync_connection();
                    self.clear_phone_data();
                    self.probe_error = msg;
                    self.last_seen = None;
                }
                AppEvent::InboxUpdated => match storage::list_inbox(&self.db) {
                    Ok(items) => self.inbox_items = items,
                    Err(err) => self.error_banner = err.to_string(),
                },
                AppEvent::ClipboardArrived(text) => {
                    if self.shared_clipboard {
                        self.last_clipboard_seen = Some(text.clone());
                        self.last_clipboard_image_hash = None;
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            let _ = cb.set_text(text);
                        }
                    }
                }
                AppEvent::ClipboardImageArrived { path } => {
                    if self.shared_clipboard
                        && let Ok(img) = image::open(&path)
                    {
                        let rgba = img.into_rgba8();
                        let hash = meldhop_transfer::sha256_image_rgba(
                            rgba.width(),
                            rgba.height(),
                            rgba.as_raw(),
                        );
                        self.last_clipboard_image_hash = Some(hash);
                        self.last_clipboard_seen = None;
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            let _ = cb.set_image(arboard::ImageData {
                                width: rgba.width() as usize,
                                height: rgba.height() as usize,
                                bytes: std::borrow::Cow::Borrowed(rgba.as_raw()),
                            });
                        }
                    }
                }
                AppEvent::ClipboardUpdated => {
                    if let Ok(entries) = storage::list_clipboard(&self.db) {
                        self.clipboard_entries = entries;
                    }
                }
                AppEvent::DownloadsUpdated => {
                    if let Ok(entries) = storage::list_download_handoffs(&self.db) {
                        self.download_handoffs = entries;
                    }
                }
                AppEvent::ManagedDownloadFinished { id, error } => {
                    self.active_downloads.remove(&id);
                    if let Some(err) = error {
                        self.error_banner = err;
                    }
                }
                AppEvent::TransferProgress {
                    id,
                    inbox_id,
                    label,
                    transferred,
                    total,
                } => {
                    if let Some(active) = &mut self.active_transfer
                        && active.id == id
                    {
                        if active.transferred == 0 && transferred > 0 {
                            self.active_transfer_started_at = Some(Instant::now());
                        }
                        active.label = label;
                        active.transferred = transferred;
                        active.total = total;
                    }
                    if let Some(iid) = inbox_id
                        && let Some(item) = self.in_flight_items.get_mut(&iid)
                    {
                        item.transferred = transferred;
                        item.total = total;
                    }
                }
                AppEvent::TransferItemUpdated {
                    inbox_id,
                    receipt,
                    detail,
                } => {
                    if !matches!(receipt.as_str(), "sending" | "awaiting_confirmation") {
                        self.in_flight_items.remove(&inbox_id);
                    }
                    if receipt == "delivered" {
                        self.retry_sources.remove(&inbox_id);
                        if self.pending_note_inbox_id == Some(inbox_id) {
                            let current = self.compose_text.trim();
                            let matches_sent = self
                                .inbox_items
                                .iter()
                                .find(|i| i.id == inbox_id)
                                .is_some_and(|i| {
                                    i.title == current
                                        || i.title
                                            .strip_prefix("> ")
                                            .and_then(|rest| rest.split_once('\n'))
                                            .is_some_and(|(_, body)| body == current)
                                });
                            if matches_sent {
                                self.compose_text.clear();
                                self.reply_quote = None;
                            }
                            self.pending_note_inbox_id = None;
                        }
                    } else if receipt == "failed" && self.pending_note_inbox_id == Some(inbox_id) {
                        self.pending_note_inbox_id = None;
                    }
                    if let Some(item) = Arc::make_mut(&mut self.inbox_items)
                        .iter_mut()
                        .find(|i| i.id == inbox_id)
                    {
                        item.receipt = receipt;
                        item.receipt_detail = detail;
                    }
                }
                AppEvent::TransferFinished { id, ok, detail } => {
                    self.in_flight_items
                        .retain(|_, item| item.transfer_id != id);
                    if let Some(active) = self.active_transfer.take_if(|a| a.id == id) {
                        self.active_transfer_started_at = None;
                        if ok && active.label.starts_with("Copying ") {
                            self.paused_pull = None;
                            self.copied_to_pc_toast = Some((detail.clone(), Instant::now()));
                        }
                    }
                    if !ok && self.tab != NavTab::Workspace {
                        self.error_banner = detail;
                    }
                }
                AppEvent::PhoneRoots(roots) => {
                    self.phone_roots = roots;
                    if self
                        .file_clipboard
                        .as_ref()
                        .is_some_and(|(id, _)| !self.phone_roots.iter().any(|r| &r.id == id))
                    {
                        self.file_clipboard = None;
                    }
                    if self
                        .paused_pull
                        .as_ref()
                        .is_some_and(|(id, _, _)| !self.phone_roots.iter().any(|r| &r.id == id))
                    {
                        self.paused_pull = None;
                    }
                    if let Some(current) = &self.phone_current_root {
                        if let Some(updated) = self.phone_roots.iter().find(|r| r.id == current.id)
                        {
                            self.phone_current_root = Some(updated.clone());
                        } else {
                            self.clear_phone_folder();
                        }
                    }
                    self.phone_browse_loading = false;
                    self.phone_browse_error.clear();
                }
                AppEvent::PhoneFolder(listing) => {
                    if !accept_listing(
                        self.phone_current_root.as_ref(),
                        &self.phone_roots,
                        &listing,
                    ) {
                        self.phone_browse_loading = false;
                        continue;
                    }
                    self.selected_file_ids.clear();
                    self.phone_listing = Some(listing.into());
                    self.phone_browse_loading = false;
                    self.phone_browse_error.clear();
                }
                AppEvent::PhoneBrowseError(err) => {
                    self.phone_browse_loading = false;
                    self.clear_phone_folder();
                    self.phone_browse_error = err;
                }
                AppEvent::FileOpStatus {
                    ok,
                    message,
                    refresh_root,
                } => {
                    if !ok {
                        self.phone_browse_error = message;
                    } else {
                        self.phone_browse_error.clear();
                        if let Some((rid, fid)) = refresh_root
                            && let Some(peer) = self.peer.clone()
                        {
                            self.phone_browse_loading = true;
                            net::spawn_list_folder(
                                &self.runtime,
                                peer,
                                self.effective_hint_ip(),
                                rid,
                                fid,
                                self.events(ctx),
                            );
                        }
                    }
                }
                AppEvent::PhoneSummary(mut summary) => {
                    let f = self.phone_access();
                    if f.phone_enabled() {
                        f.filter_summary(&mut summary);
                        self.phone_summary = Some(summary);
                    }
                }
                AppEvent::SensitivePreviewResult {
                    item_id,
                    ok,
                    preview,
                } => {
                    if !self.phone_access().notifications {
                        continue;
                    }
                    if ok {
                        self.ephemeral_preview = Some((item_id, preview, Instant::now()));
                    } else {
                        self.device_response = preview;
                    }
                }
                AppEvent::UpdateCheckResult(result) => {
                    self.update_state = match result {
                        Ok(Some(info)) => UpdateState::Available(info),
                        Ok(None) => UpdateState::UpToDate,
                        Err(err) => UpdateState::Error(err),
                    };
                }
                AppEvent::UpdateProgress { transferred, total } => {
                    if let UpdateState::Downloading {
                        transferred: done,
                        total: expected,
                        ..
                    } = &mut self.update_state
                    {
                        *done = transferred;
                        if total > 0 {
                            *expected = total;
                        }
                    }
                }
                AppEvent::UpdateDownloadFinished(result) => {
                    self.update_state = match result {
                        Ok(verified) => UpdateState::Ready(verified),
                        Err(err) => UpdateState::Error(err),
                    };
                }
                AppEvent::Error(err) => {
                    self.stop_pairing();
                    self.stop_listener();
                    self.error_banner = err;
                }
                AppEvent::ShareError(err) => self.error_banner = err,
            }
        }
    }

    pub(super) fn today_local_date(&self) -> String {
        self.db
            .query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))
            .unwrap_or_default()
    }

    pub(super) fn peer_label(&self) -> &str {
        self.peer
            .as_ref()
            .map(|p| p.name.as_str())
            .unwrap_or("Paired device")
    }

    pub(super) fn render_error_banner(&mut self, ui: &mut egui::Ui) {
        let p = &self.palette;
        let msg = self.error_banner.clone();
        egui::Frame::new()
            .fill(p.error_container)
            .corner_radius(CornerRadius::same(R_CARD))
            .inner_margin(Margin::symmetric(MD as i8, SM as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(msg)
                            .role(Type::BodySm)
                            .color(p.on_error_container),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if components::secondary_button(ui, p, "Dismiss").clicked() {
                            self.error_banner.clear();
                        }
                    });
                });
            });
    }
}

impl eframe::App for MeldHopApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.theme_applied {
            let file = if self.appearance.use_file_theme {
                theme_file::load_theme_file(&self.theme_file_path())
                    .ok()
                    .inspect(|f| theme_file::set_file_theme(Some(*f)))
            } else {
                None
            };
            theme::set_active_look(self.appearance.resolve_look(file.as_ref()));
            self.palette = self
                .appearance
                .resolve_palette(self.appearance.mode.is_dark(), file.as_ref());
            apply_visuals(ctx, &self.palette);
            theme::apply_accessibility(ctx, &self.palette, &self.accessibility);
            self.theme_applied = true;
            if self.localsend_prefs.always_on_top {
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                    egui::WindowLevel::AlwaysOnTop,
                ));
            }
            if !self.window_placement_applied && self.localsend_prefs.save_window_placement {
                self.window_placement_applied = true;
                if let Some([w, h]) = self.localsend_prefs.window_size
                    && w >= MIN_WINDOW_SIZE[0]
                    && h >= MIN_WINDOW_SIZE[1]
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
                }
                if let Some([x, y]) = self.localsend_prefs.window_pos
                    && x > -4000
                    && y > -4000
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                        x as f32, y as f32,
                    )));
                }
            }
            self.ensure_localsend(ctx);
            if self.tab == NavTab::Files {
                self.maybe_fetch_phone_roots(ctx);
            }
        } else if self.last_theme_check.elapsed() >= Duration::from_millis(1500) {
            self.last_theme_check = Instant::now();
            if self.appearance.use_file_theme {
                self.sync_theme_file(ctx, false);
            }
            if self.appearance.mode == ThemeMode::System {
                let dark = ThemeMode::System.is_dark();
                if dark != self.palette.is_dark && !self.appearance.use_file_theme {
                    self.reapply_palette(ctx);
                }
            }
        }

        if self.tray_enabled && self.tray.is_none() && !self.tray_quitting {
            self.tray = crate::system::TrayController::spawn(ctx.clone());
        }
        while let Some(action) = self.tray.as_ref().and_then(|t| t.poll()) {
            match action {
                crate::system::TrayAction::ShowWindow => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                crate::system::TrayAction::TogglePauseSync => self.toggle_all_sync_paused(),
                crate::system::TrayAction::Quit => {
                    self.tray_quitting = true;
                    self.tray = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if self.minimize_to_tray
            && !self.tray_quitting
            && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        self.poll_events(ctx);
        self.poll_localsend_events(ctx);
        self.poll_network_switch(ctx);
        self.poll_folder_sync(ctx);
        self.ensure_listener(ctx);
        self.poll_shared_clipboard(ctx);

        if self.localsend_prefs.save_window_placement
            && !self.mini.active()
            && self.last_placement_save.elapsed() >= Duration::from_secs(5)
        {
            self.last_placement_save = Instant::now();
            let (outer, inner, maxd) = ctx.input(|i| {
                let v = i.viewport();
                (v.outer_rect, v.inner_rect, v.maximized.unwrap_or(false))
            });
            if !maxd
                && let (Some(o), Some(inn)) = (outer, inner)
                && inn.width() >= MIN_WINDOW_SIZE[0]
                && inn.height() >= MIN_WINDOW_SIZE[1]
            {
                let pos = [o.left() as i32, o.top() as i32];
                let sz = [inn.width(), inn.height()];
                if self.localsend_prefs.window_pos != Some(pos)
                    || self.localsend_prefs.window_size != Some(sz)
                {
                    self.localsend_prefs.window_pos = Some(pos);
                    self.localsend_prefs.window_size = Some(sz);
                    let _ = self.localsend_prefs.save(&self.db);
                }
            }
        }

        // Drain offline queue in FIFO order once reachable.
        if self.is_peer_online()
            && self.active_transfer.is_none()
            && self.in_flight_items.is_empty()
            && let Some(queued) = self
                .inbox_items
                .iter()
                .filter(|i| {
                    i.receipt == "queued"
                        && i.direction == "sent"
                        && (i.kind == "file" || i.kind == "text")
                })
                .min_by_key(|i| i.id)
                .cloned()
        {
            if queued.kind == "text" {
                let wire = if self.peer_features.as_ref().is_some_and(|f| f.backfill_v1)
                    && let Ok(Some(mid)) = storage::inbox_msg_id(&self.db, queued.id)
                {
                    Share::SyncText {
                        msg_id: mid,
                        text: queued.title.clone(),
                    }
                } else {
                    Share::Text {
                        text: queued.title.clone(),
                    }
                };
                if let Err(err) = wire.validate() {
                    let msg = err.to_string();
                    let _ =
                        storage::update_inbox_receipt(&self.db, queued.id, "failed", Some(&msg));
                    if let Ok(items) = storage::list_inbox(&self.db) {
                        self.inbox_items = items;
                    }
                    self.error_banner = msg;
                } else {
                    self.send_share_item(ctx, wire, Some(queued.id));
                }
            } else if queued.file.as_ref().is_some_and(|p| p.is_file()) {
                self.retry_failed_item(ctx, &queued);
            } else {
                let _ = storage::update_inbox_receipt(
                    &self.db,
                    queued.id,
                    "failed",
                    Some("Original file unavailable"),
                );
                if let Ok(items) = storage::list_inbox(&self.db) {
                    self.inbox_items = items;
                }
            }
        }

        if self.peer.is_some() {
            let interval = if self.shared_clipboard {
                Duration::from_millis(80)
            } else {
                Duration::from_secs(2)
            };
            ctx.request_repaint_after(interval);
            if self
                .last_probe
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(18))
            {
                self.trigger_probe(ctx);
            }
        }

        // Pasting an image in the mini window always stages it locally.
        if (self.mini.active() || (self.tab == NavTab::Workspace && !self.saved_only))
            && self.navigation.finder.is_none()
            && self.clipboard_modal.is_none()
            && self.preview_modal.is_none()
            && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::V))
            && let Ok(mut clipboard) = arboard::Clipboard::new()
            && clipboard.get_text().is_err()
            && let Ok(image) = clipboard.get_image()
            && let Err(e) = self.stage_image(image)
        {
            self.error_banner = e.to_string();
        }

        // Global OS file drop handling
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if self.mini.active() && !dropped.is_empty() {
            // A drop in the floating window always stages locally, regardless
            // of the folder or view left open behind it.
            self.queue_paths(&dropped);
        } else if self.tab != NavTab::Settings
            && self.navigation.finder.is_none()
            && !dropped.is_empty()
            && !(self.tab == NavTab::Workspace && self.saved_only)
        {
            if self.tab == NavTab::Files
                && self.files_tab == FilesSubTab::PairedDevice
                && let Some(root) = self.phone_current_root.clone()
                && let Some(peer) = self.peer.clone()
            {
                let writable =
                    root.writable && self.peer_features.as_ref().is_some_and(|f| f.browse_write);
                if writable {
                    let folder_id = self.phone_breadcrumbs.last().map(|(id, _)| id.clone());
                    let files: Vec<(String, PathBuf)> = dropped
                        .iter()
                        .filter(|p| p.is_file())
                        .filter_map(|p| {
                            p.file_name()
                                .and_then(|n| n.to_str())
                                .map(|n| (n.to_string(), p.clone()))
                        })
                        .collect();
                    if !files.is_empty() {
                        let (id, cancel) = net::spawn_upload_to_root(
                            &self.runtime,
                            peer,
                            self.effective_hint_ip(),
                            root.id,
                            folder_id,
                            files,
                            self.events(ctx),
                        );
                        self.active_transfer = Some(ActiveTransfer {
                            id,
                            label: "Uploading dropped files…".into(),
                            transferred: 0,
                            total: 0,
                            cancel,
                        });
                    }
                } else {
                    self.phone_browse_error =
                        "This paired folder is read-only; dropped files staged in Workspace instead.".into();
                    self.queue_paths(&dropped);
                    self.tab = NavTab::Workspace;
                }
            } else {
                self.queue_paths(&dropped);
                self.tab = NavTab::Workspace;
            }
        }

        self.render_panels(ctx);
        self.update_mini_shape(ctx, frame);
    }
}

impl MeldHopApp {
    pub(super) fn disconnect_remote(&mut self, ctx: &egui::Context) {
        crate::device::revoke_session();
        if let Some(sid) = self.remote_client_session_id.take()
            && let Some(peer) = self.peer.clone()
        {
            self.device_response.clear();
            crate::device::request_end_remote_session(
                &self.runtime,
                peer,
                self.effective_hint_ip(),
                sid,
                self.events(ctx),
            );
        }
        self.remote_screen_tex = None;
    }

    pub fn render_panels(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        self.navigation_keys(ctx);
        if self.render_mini_if_active(ctx) {
            return;
        }
        if self.accessibility.reduce_motion || !self.accessibility.smooth_scrolling {
            // Keep native precision touchpad deltas. Skip egui's multi-frame wheel tail.
            ctx.input_mut(|i| {
                if !i.modifiers.command {
                    i.smooth_scroll_delta = i.raw_scroll_delta;
                }
            });
        }
        let narrow = ctx.viewport_rect().width() < COLLAPSE_AT;
        let expanded = ctx.animate_bool_with_time_and_easing(
            egui::Id::new("sidebar_expanded"),
            !self.sidebar_collapsed && !narrow,
            if self.accessibility.reduce_motion || narrow {
                0.
            } else {
                ENTER
            },
            egui::emath::easing::cubic_out,
        );
        let sidebar_width = egui::lerp(RAIL..=SIDEBAR, expanded).round();
        let screen = ctx.viewport_rect();
        let look = active_look();
        let background = ctx.layer_painter(egui::LayerId::background());
        let tinted = self.accessibility.tint_background && !self.accessibility.high_contrast;
        let animate_bg = visual::backdrop_should_animate(
            &look,
            self.accessibility.reduce_motion || !self.accessibility.animated_backgrounds,
            tinted,
        );
        if tinted {
            let now = ctx.input(|i| i.time);
            backdrop_animated(&background, screen, &p, now, animate_bg);
            if animate_bg {
                ctx.request_repaint_after(Duration::from_millis(33));
            }
        } else {
            background.rect_filled(screen, 0, look.canvas(&p));
        }
        let sidebar_fill = if tinted {
            visual::frosted_fill(
                p.surface_container_lowest,
                look.sidebar_alpha(p.is_dark),
                p.is_dark,
            )
        } else {
            p.surface_container_lowest
        };
        let sidebar_rect = screen.with_max_x(screen.left() + sidebar_width);
        background.rect_filled(sidebar_rect, 0, sidebar_fill);
        if !self.accessibility.high_contrast && look.border_alpha > 0.001 {
            background.vline(
                sidebar_rect.right(),
                sidebar_rect.y_range(),
                Stroke::new(
                    1.0_f32,
                    if p.is_dark {
                        Color32::from_white_alpha((look.border_alpha * 130.0).clamp(0.0, 255.0) as u8)
                    } else {
                        Color32::from_black_alpha((look.border_alpha * 90.0).clamp(0.0, 255.0) as u8)
                    },
                ),
            );
        }
        chrome::title_bar(ctx, p, Some(self), sidebar_width);
        if let Some(share) = &self.active_lan_share {
            let snap = share.snapshot();
            if snap.active
                && let Some(remote) = snap
                    .requests
                    .iter()
                    .find(|r| r.media == Some(crate::lan_share::RequestDecision::Approved))
            {
                egui::TopBottomPanel::top("web_media_active").show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Browser media remote active · {}",
                                remote.peer_ip
                            ))
                            .color(p.on_surface),
                        );
                        if components::danger_button(ui, &p, "Stop remote").clicked() {
                            share.decide_media(&remote.id, false);
                        }
                    });
                });
            }
        }
        let incoming_session = crate::device::active_session_info();
        let remote_active = incoming_session.is_some() || self.remote_client_session_id.is_some();
        if remote_active {
            egui::TopBottomPanel::top("remote_control_active_banner")
                .show_separator_line(false)
                .frame(
                    egui::Frame::new()
                        .fill(p.surface_container)
                        .inner_margin(Margin::symmetric(LG as i8, SM as i8)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let summary = match (&incoming_session, &self.remote_client_session_id) {
                            (Some((_, pname)), Some(_)) => {
                                format!("Bidirectional remote control active with {pname}")
                            }
                            (Some((_, pname)), None) => {
                                format!("Remote control active · {pname} connected to this PC")
                            }
                            (None, Some(_)) => format!("Controlling {}", self.peer_label()),
                            (None, None) => unreachable!(),
                        };
                        ui.label(RichText::new(summary).role(Type::LabelMd).color(p.primary));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if components::danger_button(ui, &p, "Disconnect remote").clicked() {
                                self.disconnect_remote(ctx);
                            }
                        });
                    });
                });
        }

        let content_tab = if self.tab == NavTab::Settings {
            self.navigation.background_tab()
        } else {
            self.tab
        };
        let chat = content_tab == NavTab::Workspace
            && !self.saved_only
            && self.workspace_subview == WorkspaceSubView::Chat;
        // Option E: sidebar spans full height down to the bottom edge; the centered
        // floating composer capsule sits only inside the main chat column.
        self.render_sidebar(ctx, sidebar_width, chat);
        if chat {
            self.render_workspace_composer(ctx);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| match content_tab {
                NavTab::Workspace => self.render_workspace_body(ui, ctx),
                NavTab::Files => self.render_files(ui, ctx),
                NavTab::Remote => self.render_remote(ui, ctx),
                NavTab::Devices => self.render_devices(ui, ctx),
                NavTab::Settings => unreachable!("settings are an overlay"),
            });

        if self.tab == NavTab::Settings {
            self.render_settings(ctx, remote_active);
        } else if self.navigation.finder.is_none() {
            self.render_drag_overlay(ctx);
        }
        self.render_finder(ctx, remote_active);
        self.render_modals(ctx);
    }

    pub(super) fn open_lan_share_picker(&mut self, file_path: PathBuf) {
        self.open_lan_share_files(vec![file_path]);
    }

    pub(crate) fn open_web_drop_portal(&mut self) {
        self.local_ifaces = net::local_interfaces();
        self.lan_share_error.clear();
        let default_mode = if self.localsend_prefs.web_auto_accept {
            crate::lan_share::ApprovalMode::AllowEveryone
        } else {
            crate::lan_share::ApprovalMode::ManualApprove
        };
        self.lan_share_draft = Some(LanShareDraft {
            folder: None,
            offer_media: false,
            host_note: String::new(),
            file_paths: Vec::new(),
            summary_name: "Web drop".into(),
            bind_ip_idx: 0,
            password: String::new(),
            approval_mode: default_mode,
            one_time: false,
            allow_upload: true,
            ttl_idx: 0,
        });
    }

    pub(super) fn open_lan_share_files(&mut self, file_paths: Vec<PathBuf>) {
        if file_paths.is_empty() {
            return;
        }
        let summary_name = if file_paths.len() == 1 {
            file_paths[0]
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("shared-file")
                .to_string()
        } else {
            format!("{} files", file_paths.len())
        };
        self.local_ifaces = net::local_interfaces();
        self.lan_share_error.clear();
        let default_mode = if self.localsend_prefs.web_auto_accept {
            crate::lan_share::ApprovalMode::AllowEveryone
        } else {
            crate::lan_share::ApprovalMode::ManualApprove
        };
        self.lan_share_draft = Some(LanShareDraft {
            folder: None,
            offer_media: false,
            host_note: String::new(),
            file_paths,
            summary_name,
            bind_ip_idx: 0,
            password: String::new(),
            approval_mode: default_mode,
            one_time: false,
            allow_upload: self.localsend_prefs.web_allow_upload,
            ttl_idx: 0,
        });
    }

    pub(super) fn poll_lan_approvals(&mut self, ctx: &egui::Context) -> usize {
        // A request must be visible even when the full interface is hidden.
        let mut pending_count = 0usize;
        let mut received = Vec::new();
        if let Some(session) = &self.active_lan_share {
            let snap = session.snapshot();
            if snap.active {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
            pending_count = snap
                .requests
                .iter()
                .filter(|r| {
                    r.decision == crate::lan_share::RequestDecision::Pending
                        || r.media == Some(crate::lan_share::RequestDecision::Pending)
                })
                .count();
            if snap.active && pending_count > 0 {
                self.lan_share_modal_open = true;
            }
            received = session.drain_received();
        }
        if !received.is_empty() {
            for item in received {
                if self.localsend_prefs.save_to_history {
                    let kind = if item.path.is_some() { "file" } else { "text" };
                    let _ = storage::insert_inbox_item(
                        &self.db,
                        &item.title,
                        &item.sender,
                        item.path.as_deref(),
                        kind,
                        "received",
                        Some(item.size as i64),
                        "delivered",
                    );
                }
                self.localsend_status_note = if item.path.is_some() {
                    format!(
                        "Web drop received {} from {} ({})",
                        item.title,
                        item.sender,
                        format_bytes(item.size)
                    )
                } else {
                    format!("Web note from {}: {}", item.sender, item.title)
                };
            }
            if let Ok(items) = storage::list_inbox(&self.db) {
                self.inbox_items = items;
            }
            ctx.request_repaint();
        }

        pending_count
    }

    fn render_web_drop_options(&self, ui: &mut egui::Ui, draft: &mut LanShareDraft) {
        let p = self.palette;
        ui.add_space(SM);
        ui.add(
            egui::TextEdit::multiline(&mut draft.host_note)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .char_limit(3000)
                .hint_text("Optional message or link for the browser"),
        );
        ui.add_space(SM);
        ui.horizontal_wrapped(|ui| {
            if components::secondary_button(ui, &p, "Add files").clicked()
                && let Some(files) = rfd::FileDialog::new().pick_files()
            {
                for path in files {
                    if !draft.file_paths.contains(&path) {
                        draft.file_paths.push(path);
                    }
                }
                if draft.file_paths.len() == 1 {
                    draft.summary_name = draft.file_paths[0]
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                }
            }
            if !draft.file_paths.is_empty()
                && components::soft_button(ui, &p, true, "Clear files").clicked()
            {
                draft.file_paths.clear();
                draft.summary_name = "Web drop".into();
            }
            if components::secondary_button(
                ui,
                &p,
                if draft.folder.is_some() {
                    "Change folder"
                } else {
                    "Share a folder"
                },
            )
            .clicked()
                && let Some(path) = rfd::FileDialog::new().pick_folder()
            {
                draft.folder = Some(path);
            }
            if draft.folder.is_some()
                && components::soft_button(ui, &p, true, "Remove folder").clicked()
            {
                draft.folder = None;
            }
        });
        if draft.file_paths.len() == 1 {
            ui.label(RichText::new(&draft.summary_name).role(Type::BodySm));
        } else if draft.file_paths.len() > 1 {
            ui.collapsing(format!("Review {} files", draft.file_paths.len()), |ui| {
                let mut remove = None;
                for (index, path) in draft.file_paths.iter().enumerate() {
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Remove").clicked() {
                            remove = Some(index);
                        }
                        ui.label(
                            path.file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .as_ref(),
                        );
                    });
                }
                if let Some(index) = remove {
                    draft.file_paths.remove(index);
                    if draft.file_paths.len() == 1 {
                        draft.summary_name = draft.file_paths[0]
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                    }
                }
            });
        }
        if let Some(folder) = &draft.folder {
            ui.label(RichText::new(folder.display().to_string()).role(Type::BodySm));
            ui.label("Approved browsers can read and sync this folder and its subfolders. Uploads stay in your inbox.");
        }
        ui.checkbox(
            &mut draft.allow_upload,
            "Receive files and messages from the browser",
        );
        ui.checkbox(&mut draft.offer_media, "Offer a media remote for this PC");
        if draft.offer_media {
            ui.label("Playback and volume only. Approve controls separately when your phone asks.");
        }
        let extended = draft.folder.is_some() || draft.offer_media;
        if extended {
            draft.approval_mode = crate::lan_share::ApprovalMode::ManualApprove;
            draft.one_time = false;
        }

        if self.local_ifaces.is_empty() {
            ui.label(RichText::new("No Wi-Fi or Ethernet connection found.").color(p.error));
        } else {
            draft.bind_ip_idx = draft.bind_ip_idx.min(self.local_ifaces.len() - 1);
        }
        let iface = self
            .local_ifaces
            .get(draft.bind_ip_idx)
            .map(|iface| iface.name.as_str())
            .unwrap_or("No network");
        let expiry = ["15 min", "1 hour", "Until stopped"][draft.ttl_idx];
        let mode = match draft.approval_mode {
            crate::lan_share::ApprovalMode::ManualApprove => "Ask me first",
            crate::lan_share::ApprovalMode::AllowEveryone => "Anyone with the link",
        };
        let pin = if draft.password.is_empty() {
            ""
        } else {
            " · PIN on"
        };
        let once = if draft.one_time {
            " · One download"
        } else {
            ""
        };
        egui::CollapsingHeader::new(format!("{iface} · {mode} · {expiry}{pin}{once}"))
            .id_salt("link_options")
            .show(ui, |ui| {
                ui.label(RichText::new("Network interface").role(Type::LabelMd));
                ui.horizontal_wrapped(|ui| {
                    for (i, iface) in self.local_ifaces.iter().enumerate() {
                        let label = format!("{} ({})", iface.name, iface.ip);
                        if components::filter_pill(ui, &p, draft.bind_ip_idx == i, &label).clicked()
                        {
                            draft.bind_ip_idx = i;
                        }
                    }
                });
                ui.add_space(SM);
                ui.label(RichText::new("Approval mode").role(Type::LabelMd));
                ui.horizontal_wrapped(|ui| {
                    if components::filter_pill(
                        ui,
                        &p,
                        draft.approval_mode == crate::lan_share::ApprovalMode::ManualApprove,
                        "Ask me first",
                    )
                    .clicked()
                    {
                        draft.approval_mode = crate::lan_share::ApprovalMode::ManualApprove;
                    }
                    if !extended
                        && components::filter_pill(
                            ui,
                            &p,
                            draft.approval_mode == crate::lan_share::ApprovalMode::AllowEveryone,
                            "Allow everyone with link",
                        )
                        .clicked()
                    {
                        draft.approval_mode = crate::lan_share::ApprovalMode::AllowEveryone;
                    }
                });
                ui.add_space(SM);
                ui.label(RichText::new("Optional password / PIN").role(Type::LabelMd));
                ui.add(
                    egui::TextEdit::singleline(&mut draft.password)
                        .password(true)
                        .hint_text("Leave empty for no password")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(SM);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Expires").role(Type::LabelMd));
                    for (idx, lbl) in ["15 min", "1 hour", "Until stopped"].iter().enumerate() {
                        if components::filter_pill(ui, &p, draft.ttl_idx == idx, lbl).clicked() {
                            draft.ttl_idx = idx;
                        }
                    }
                });
                if !extended {
                    ui.checkbox(&mut draft.one_time, "Stop after one download");
                }
            })
            .header_response
            .on_hover_text("Network, approval, expiry and PIN");
        ui.label(
            RichText::new("Use trusted Wi-Fi. This temporary link is unencrypted.")
                .role(Type::BodySm)
                .color(p.on_surface_variant),
        );

        if !self.lan_share_error.is_empty() {
            ui.label(
                RichText::new(&self.lan_share_error)
                    .role(Type::BodySm)
                    .color(p.error),
            );
        }
    }

    pub(super) fn render_lan_share_modals(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let pending_count = self.poll_lan_approvals(ctx);
        if let Some(mut draft) = self.lan_share_draft.take() {
            let mut keep_open = true;
            egui::Modal::new(egui::Id::new("lan_share_setup"))
                .frame(
                    egui::Frame::popup(&ctx.style())
                        .corner_radius(CornerRadius::same(R_CARD))
                        .inner_margin(18),
                )
                .show(ctx, |ui| {
                    ui.set_width((ctx.viewport_rect().width() - 76.).clamp(280., 486.));
                    ui.set_max_height(ctx.viewport_rect().height() - 78.);
                    ui.heading("Share via Wi-Fi link");
                    ui.label(
                        RichText::new(
                            "Scan with your phone camera on the same Wi-Fi. No app needed.",
                        )
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                    );
                    egui::ScrollArea::vertical()
                        .max_height(ctx.viewport_rect().height() - 218.)
                        .show(ui, |ui| {
                            self.render_web_drop_options(ui, &mut draft);
                        });
                    ui.separator();
                    let extended = draft.folder.is_some() || draft.offer_media;
                    ui.add_space(MD);
                    ui.horizontal(|ui| {
                        if components::secondary_button(ui, &p, "Cancel").clicked() {
                            keep_open = false;
                            self.lan_share_error.clear();
                        }
                        let can_start = !self.local_ifaces.is_empty()
                            && (extended
                                || draft.allow_upload
                                || !draft.file_paths.is_empty()
                                || !draft.host_note.trim().is_empty());
                        if components::primary_button(ui, &p, can_start, "Start sharing").clicked()
                        {
                            let ip = self.local_ifaces[draft.bind_ip_idx].ip;
                            let ttl = match draft.ttl_idx {
                                0 => Some(Duration::from_secs(15 * 60)),
                                1 => Some(Duration::from_secs(60 * 60)),
                                _ => None,
                            };
                            let pw = (!draft.password.trim().is_empty())
                                .then_some(draft.password.as_str());
                            let opts = crate::lan_share::ShareOptions {
                                folder: draft.folder.clone(),
                                offer_media: draft.offer_media,
                                #[cfg(test)]
                                dispatch: None,
                                host_note: draft.host_note.clone(),
                                allow_upload: draft.allow_upload,
                                receive_dir: Some(
                                    self.localsend_prefs.effective_receive_dir(&self.root),
                                ),
                            };
                            match crate::lan_share::LanShareSession::start_with_options(
                                &self.runtime,
                                ip,
                                draft.file_paths.clone(),
                                pw,
                                draft.approval_mode,
                                draft.one_time,
                                ttl,
                                opts,
                            ) {
                                Ok(session) => {
                                    self.lan_share_qr = session.qr.as_ref().map(|qr| {
                                        let side = qr.width();
                                        let quiet = 4usize;
                                        let total = side + quiet * 2;
                                        let mut pixels = vec![Color32::WHITE; total * total];
                                        for y in 0..side {
                                            for x in 0..side {
                                                if qr[(x, y)] == qrcode::Color::Dark {
                                                    pixels[(y + quiet) * total + (x + quiet)] =
                                                        Color32::BLACK;
                                                }
                                            }
                                        }
                                        ctx.load_texture(
                                            "lan_share_qr",
                                            egui::ColorImage {
                                                size: [total, total],
                                                source_size: egui::vec2(total as f32, total as f32),
                                                pixels,
                                            },
                                            egui::TextureOptions::NEAREST,
                                        )
                                    });
                                    self.active_lan_share = Some(session);
                                    self.lan_share_modal_open = true;
                                    self.lan_share_error.clear();
                                    keep_open = false;
                                }
                                Err(e) => self.lan_share_error = e.to_string(),
                            }
                        }
                    });
                });
            if keep_open {
                self.lan_share_draft = Some(draft);
            }
        }

        if self.lan_share_modal_open
            && let Some(session) = &self.active_lan_share
        {
            let snap = session.snapshot();
            let mut stop_now = false;
            let mut hide_now = false;
            let mut decisions = Vec::new();
            let mut new_mode = None;
            egui::Modal::new(egui::Id::new("lan_share_active"))
                .frame(
                    egui::Frame::popup(&ctx.style())
                        .corner_radius(CornerRadius::same(R_CARD))
                        .inner_margin(18),
                )
                .show(ctx, |ui| {
                    ui.set_width((ctx.viewport_rect().width() - 76.).clamp(280., 510.));
                    ui.set_max_height(ctx.viewport_rect().height() - 78.);
                    egui::ScrollArea::vertical()
                        .max_height(ctx.viewport_rect().height() - 140.)
                        .show(ui, |ui| {
                            ui.heading(if snap.active {
                                "Wi-Fi share active"
                            } else {
                                "Wi-Fi share ended"
                            });
                            let files_note = if snap.file_count > 1 {
                                format!("{} (individual or .zip)", snap.file_name)
                            } else {
                                snap.file_name.clone()
                            };
                            ui.label(
                                RichText::new(format!(
                                    "{files_note}  ·  {}",
                                    format_bytes(snap.file_size)
                                ))
                                .role(Type::BodyMd)
                                .color(p.on_surface),
                            );
                            if let Some(name) = &snap.folder_name {
                                ui.label(format!("Read-only folder · {name} and subfolders"));
                            }
                            if snap.offer_media {
                                ui.label("Playback and volume require separate approval.");
                            }
                            if snap.active && snap.folder_name.is_none() && !snap.offer_media {
                                ui.add_space(XS);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("Access").role(Type::LabelMd));
                                    if components::filter_pill(
                                        ui,
                                        &p,
                                        snap.approval_mode
                                            == crate::lan_share::ApprovalMode::ManualApprove,
                                        "Ask me first",
                                    )
                                    .clicked()
                                    {
                                        new_mode =
                                            Some(crate::lan_share::ApprovalMode::ManualApprove);
                                    }
                                    if components::filter_pill(
                                        ui,
                                        &p,
                                        snap.approval_mode
                                            == crate::lan_share::ApprovalMode::AllowEveryone,
                                        "Allow everyone",
                                    )
                                    .clicked()
                                    {
                                        new_mode =
                                            Some(crate::lan_share::ApprovalMode::AllowEveryone);
                                    }
                                });
                            }
                            let mode_txt = match snap.approval_mode {
                                crate::lan_share::ApprovalMode::ManualApprove => {
                                    "Ask before download"
                                }
                                crate::lan_share::ApprovalMode::AllowEveryone => "Allow everyone",
                            };
                            let pw_txt = if snap.password_enabled {
                                "Password on"
                            } else {
                                "No password"
                            };
                            let once_txt = if snap.one_time { " · One-time" } else { "" };
                            let up_txt = if snap.allow_upload {
                                " · Two-way upload on"
                            } else {
                                ""
                            };
                            let exp_txt = snap
                                .expires_in_secs
                                .map(|s| format!(" · expires in {}m {}s", s / 60, s % 60))
                                .unwrap_or_default();
                            ui.label(
                    RichText::new(format!(
                        "{mode_txt} · {pw_txt}{once_txt}{up_txt} · {} down · {} up{exp_txt}",
                        snap.downloads_completed, snap.uploads_completed
                    ))
                    .role(Type::BodySm)
                    .color(p.on_surface_variant),
                );
                            if snap.active {
                                ui.add_space(SM);
                                if let Some(tex) = &self.lan_share_qr {
                                    ui.horizontal(|ui| {
                                        ui.image((tex.id(), egui::vec2(164., 164.)));
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new("Scan with any phone camera")
                                                    .role(Type::LabelMd)
                                                    .color(p.on_surface),
                                            );
                                            ui.add_space(XS);
                                            ui.label(
                                                RichText::new(&snap.url)
                                                    .role(Type::MonoSm)
                                                    .color(p.primary),
                                            );
                                            ui.add_space(XS);
                                            if components::soft_button(ui, &p, true, "Copy link")
                                                .clicked()
                                            {
                                                ctx.copy_text(snap.url.clone());
                                            }
                                        });
                                    });
                                }
                            } else {
                                ui.label(
                                    RichText::new(&snap.status_note)
                                        .role(Type::BodySm)
                                        .color(p.on_surface_variant),
                                );
                            }

                            if snap.active && !snap.requests.is_empty() {
                                ui.add_space(SM);
                                ui.separator();
                                ui.label(
                                    RichText::new(format!(
                                        "Incoming requests ({pending_count} pending)"
                                    ))
                                    .role(Type::LabelMd),
                                );
                                for req in &snap.requests {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {}{}",
                                                req.client_hint,
                                                req.peer_ip,
                                                if req.id.starts_with("ls-") {
                                                    String::new()
                                                } else {
                                                    format!(
                                                        " · {}",
                                                        crate::lan_share::approval_code(&req.id)
                                                    )
                                                }
                                            ))
                                            .role(Type::BodySm)
                                            .color(p.on_surface),
                                        );
                                        match req.decision {
                                            crate::lan_share::RequestDecision::Pending => {
                                                if components::primary_button(
                                                    ui, &p, true, "Approve",
                                                )
                                                .clicked()
                                                {
                                                    decisions.push((
                                                        req.id.clone(),
                                                        crate::lan_share::RequestDecision::Approved,
                                                    ));
                                                }
                                                if components::danger_button(ui, &p, "Deny")
                                                    .clicked()
                                                {
                                                    decisions.push((
                                                        req.id.clone(),
                                                        crate::lan_share::RequestDecision::Denied,
                                                    ));
                                                }
                                            }
                                            crate::lan_share::RequestDecision::Approved => {
                                                ui.label(
                                                    RichText::new("Approved").color(p.success),
                                                );
                                                if snap.approval_mode
                                                    == crate::lan_share::ApprovalMode::ManualApprove
                                                    && components::soft_button(
                                                        ui,
                                                        &p,
                                                        true,
                                                        "Revoke access",
                                                    )
                                                    .clicked()
                                                {
                                                    decisions.push((
                                                        req.id.clone(),
                                                        crate::lan_share::RequestDecision::Denied,
                                                    ));
                                                }
                                            }
                                            crate::lan_share::RequestDecision::Denied => {
                                                ui.label(RichText::new("Denied").color(p.error));
                                            }
                                        }
                                    });
                                    if req.media == Some(crate::lan_share::RequestDecision::Pending)
                                    {
                                        ui.label(
                                            "Allow this browser to change playback and volume?",
                                        );
                                        ui.horizontal_wrapped(|ui| {
                                            if components::primary_button(
                                                ui,
                                                &p,
                                                true,
                                                "Allow remote",
                                            )
                                            .clicked()
                                            {
                                                session.decide_media(&req.id, true);
                                            }
                                            if components::danger_button(ui, &p, "Deny remote")
                                                .clicked()
                                            {
                                                session.decide_media(&req.id, false);
                                            }
                                        });
                                    } else if req.media
                                        == Some(crate::lan_share::RequestDecision::Approved)
                                    {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new("Media remote active")
                                                    .color(p.success),
                                            );
                                            if components::danger_button(ui, &p, "Stop remote")
                                                .clicked()
                                            {
                                                session.decide_media(&req.id, false);
                                            }
                                        });
                                    }
                                }
                            }
                        });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if snap.active {
                            if components::danger_button(ui, &p, "Stop sharing").clicked() {
                                stop_now = true;
                            }
                            if components::secondary_button(ui, &p, "Hide").clicked() {
                                hide_now = true;
                            }
                        } else if components::primary_button(ui, &p, true, "Close").clicked() {
                            stop_now = true;
                        }
                    });
                });
            if let Some(m) = new_mode {
                session.set_approval_mode(m);
            }
            for (rid, dec) in decisions {
                session.set_decision(&rid, dec);
            }
            if hide_now {
                self.lan_share_modal_open = false;
            }
            if stop_now {
                session.stop();
                self.active_lan_share = None;
                self.lan_share_qr = None;
                self.lan_share_modal_open = false;
            }
        }
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let forget_target = self
            .confirm_forget_peer
            .clone()
            .or_else(|| self.confirm_forget.then(|| self.peer.clone()).flatten());
        if let Some(peer) = forget_target {
            egui::Modal::new(egui::Id::new("forget")).show(ctx, |ui| {
                ui.heading(format!("Forget {}?", peer.name));
                ui.label(
                    "Stops transfers and revokes shared folders. Local history stays on this PC.",
                );
                ui.add_space(MD);
                ui.horizontal(|ui| {
                    if components::secondary_button(ui, &p, "Cancel").clicked() {
                        self.confirm_forget = false;
                        self.confirm_forget_peer = None;
                    }
                    if components::danger_button(ui, &p, "Forget device").clicked() {
                        self.confirm_forget = false;
                        self.confirm_forget_peer = None;
                        if let Err(err) = storage::forget(&peer) {
                            self.error_banner = err.to_string();
                        } else {
                            self.reload_workspace(ctx);
                        }
                    }
                });
            });
        }

        if let Some((target_peer, mut draft)) = self.rename_peer_modal.take() {
            let mut keep_open = true;
            egui::Modal::new(egui::Id::new("rename_peer")).show(ctx, |ui| {
                ui.heading("Rename device");
                ui.label(
                    RichText::new(format!(
                        "Fingerprint: {}",
                        &trusted::peer_fingerprint(&target_peer)[..8]
                    ))
                    .role(Type::MonoSm)
                    .color(p.on_surface_variant),
                );
                ui.add_space(SM);
                let enter = ui
                    .add(
                        egui::TextEdit::singleline(&mut draft)
                            .hint_text("Device name")
                            .char_limit(64)
                            .desired_width(PREVIEW_WIDTH),
                    )
                    .lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(MD);
                ui.horizontal(|ui| {
                    if components::secondary_button(ui, &p, "Cancel").clicked() {
                        keep_open = false;
                    }
                    let save_clicked =
                        components::primary_button(ui, &p, !draft.trim().is_empty(), "Save")
                            .clicked()
                            || (enter && !draft.trim().is_empty());
                    if save_clicked {
                        keep_open = false;
                        match storage::rename_peer(&target_peer, &draft) {
                            Ok(updated) => {
                                if self
                                    .peer
                                    .as_ref()
                                    .is_some_and(|cur| cur.certificate == updated.certificate)
                                {
                                    self.peer = Some(updated.clone());
                                }
                                if let Some(entry) = self
                                    .peers
                                    .iter_mut()
                                    .find(|cur| cur.certificate == updated.certificate)
                                {
                                    *entry = updated;
                                }
                            }
                            Err(err) => self.error_banner = err.to_string(),
                        }
                    }
                });
            });
            if keep_open {
                self.rename_peer_modal = Some((target_peer, draft));
            }
        }

        self.render_preview_modal(ctx);
        self.render_clipboard_modal(ctx);
        self.render_request_folder_modal(ctx);
        self.render_lan_share_modals(ctx);
        self.render_localsend_approval_modal(ctx);

        if self.control.as_ref().is_some_and(|(_, tx)| tx.is_closed()) {
            self.control = None;
        }
        if let Some((action, _)) = &self.control {
            let mut choice = None;
            egui::Modal::new(egui::Id::new("control")).show(ctx, |ui| {
                ui.heading("Remote control request");
                ui.label(format!(
                    "Allow {} to run {action:?} once?",
                    self.peer_label()
                ));
                ui.add_space(MD);
                ui.horizontal(|ui| {
                    if components::secondary_button(ui, &p, "Deny").clicked()
                        || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        choice = Some(false);
                    }
                    if components::primary_button(ui, &p, true, "Allow once").clicked() {
                        choice = Some(true);
                    }
                });
            });
            if let Some(allow) = choice
                && let Some((_, tx)) = self.control.take()
            {
                let _ = tx.send(allow);
            }
        }

        if self
            .control_session_req
            .as_ref()
            .is_some_and(|(_, tx)| tx.is_closed())
        {
            self.control_session_req = None;
        }
        if let Some((pname, _)) = &self.control_session_req {
            let pname = pname.clone();
            let mut choice = None;
            egui::Modal::new(egui::Id::new("control_session_req")).show(ctx, |ui| {
                ui.heading("Interactive remote session");
                ui.label(format!(
                    "Allow {pname} to view screen previews and send touchpad, keyboard, shortcut, and app-launch inputs until you click Disconnect?"
                ));
                ui.add_space(MD);
                ui.horizontal(|ui| {
                    if components::secondary_button(ui, &p, "Deny").clicked()
                        || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        choice = Some(false);
                    }
                    if components::primary_button(ui, &p, true, "Approve session").clicked() {
                        choice = Some(true);
                    }
                });
            });
            if let Some(allow) = choice
                && let Some((_, tx)) = self.control_session_req.take()
            {
                let _ = tx.send(allow);
            }
        }

        if self
            .control_power_confirm
            .as_ref()
            .is_some_and(|(_, tx)| tx.is_closed())
        {
            self.control_power_confirm = None;
        }
        if let Some((op, _)) = &self.control_power_confirm {
            let op = op.clone();
            let mut choice = None;
            egui::Modal::new(egui::Id::new("control_power_confirm")).show(ctx, |ui| {
                ui.heading("Confirm power action");
                ui.label(format!(
                    "{} requested power action: '{op}'. Execute on this PC?",
                    self.peer_label()
                ));
                ui.add_space(MD);
                ui.horizontal(|ui| {
                    if components::secondary_button(ui, &p, "Cancel").clicked()
                        || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        choice = Some(false);
                    }
                    if components::danger_button(ui, &p, &format!("Confirm {op}")).clicked() {
                        choice = Some(true);
                    }
                });
            });
            if let Some(allow) = choice
                && let Some((_, tx)) = self.control_power_confirm.take()
            {
                let _ = tx.send(allow);
            }
        }

        if let Some((folder, entries)) = self.versions_modal.clone() {
            let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            let mut restored_msg: Option<Result<PathBuf>> = None;
            egui::Modal::new(egui::Id::new("sync_versions_modal")).show(ctx, |ui| {
                ui.set_width(DIALOG);
                ui.heading("Archived & safely deleted versions");
                ui.label(
                    RichText::new(folder.display().to_string())
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
                ui.add_space(SM);
                if entries.is_empty() {
                    ui.label("No archived or safely trashed versions in .meldhop-versions yet.");
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(PREVIEW_WIDTH)
                        .show(ui, |ui| {
                            for ver in &entries {
                                egui::Frame::new()
                                    .fill(p.surface)
                                    .corner_radius(CornerRadius::same(R_CHIP))
                                    .inner_margin(Margin::same(SM as i8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let kind_tag =
                                                if ver.is_trash { "[Trash]" } else { "[Version]" };
                                            ui.label(format!(
                                                "{kind_tag} {} ({})",
                                                ver.original_rel,
                                                format_bytes(ver.size)
                                            ));
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if components::soft_button(
                                                        ui, &p, true, "Restore",
                                                    )
                                                    .clicked()
                                                    {
                                                        restored_msg =
                                                            Some(crate::backup::restore_version(
                                                                &folder,
                                                                &ver.archived_rel,
                                                            ));
                                                    }
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(XS);
                            }
                        });
                }
                ui.add_space(SM);
                if components::secondary_button(ui, &p, "Close").clicked() {
                    close = true;
                }
            });
            if let Some(res) = restored_msg {
                match res {
                    Ok(path) => {
                        self.backup_status = format!(
                            "Restored {}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        );
                        self.sync_stats_cache.clear();
                    }
                    Err(e) => self.error_banner = e.to_string(),
                }
                close = true;
            }
            if close {
                self.versions_modal = None;
            }
        }

        if let Some((rid, entry, mut name_buf)) = self.rename_entry_modal.clone() {
            let mut action = None;
            egui::Modal::new(egui::Id::new("rename_remote_entry")).show(ctx, |ui| {
                ui.heading(format!("Rename {}", entry.name));
                ui.add(egui::TextEdit::singleline(&mut name_buf).desired_width(FIELD));
                if let Some((_, _, orig)) = &mut self.rename_entry_modal {
                    *orig = name_buf.clone();
                }
                ui.add_space(SM);
                ui.horizontal(|ui| {
                    if components::secondary_button(ui, &p, "Cancel").clicked()
                        || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        action = Some(false);
                    }
                    if components::primary_button(ui, &p, !name_buf.trim().is_empty(), "Rename")
                        .clicked()
                    {
                        action = Some(true);
                    }
                });
            });
            match action {
                Some(false) => self.rename_entry_modal = None,
                Some(true) => {
                    self.rename_entry_modal = None;
                    if let Some(peer) = self.peer.clone() {
                        let fid = self.phone_breadcrumbs.last().map(|(id, _)| id.clone());
                        net::spawn_remote_file_op(
                            &self.runtime,
                            peer,
                            self.effective_hint_ip(),
                            Share::RenameEntry {
                                root_id: rid.clone(),
                                entry_id: entry.id,
                                new_name: name_buf.trim().to_string(),
                            },
                            Some((rid, fid)),
                            self.events(ctx),
                        );
                    }
                }
                None => {}
            }
        }

        if let Some((rid, entries)) = self.delete_entry_modal.clone() {
            let mut choice = None;
            egui::Modal::new(egui::Id::new("delete_remote_entry")).show(ctx, |ui| {
                ui.heading("Confirm permanent delete");
                ui.label(if entries.len() == 1 {
                    format!("Delete '{}' from your paired folder?", entries[0].name)
                } else {
                    format!(
                        "Delete {} selected items from your paired folder?",
                        entries.len()
                    )
                });
                ui.add_space(SM);
                ui.horizontal(|ui| {
                    if components::secondary_button(ui, &p, "Cancel").clicked()
                        || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        choice = Some(false);
                    }
                    if components::danger_button(ui, &p, "Delete").clicked() {
                        choice = Some(true);
                    }
                });
            });
            match choice {
                Some(false) => self.delete_entry_modal = None,
                Some(true) => {
                    self.delete_entry_modal = None;
                    if let Some(peer) = self.peer.clone() {
                        let fid = self.phone_breadcrumbs.last().map(|(id, _)| id.clone());
                        for e in entries {
                            self.selected_file_ids.remove(&e.id);
                            net::spawn_remote_file_op(
                                &self.runtime,
                                peer.clone(),
                                self.effective_hint_ip(),
                                Share::DeleteEntry {
                                    root_id: rid.clone(),
                                    entry_id: e.id,
                                },
                                Some((rid.clone(), fid.clone())),
                                self.events(ctx),
                            );
                        }
                    }
                }
                None => {}
            }
        }

        if let Some(entry) = self.props_entry_modal.clone() {
            let mut close = false;
            egui::Modal::new(egui::Id::new("props_remote_entry")).show(ctx, |ui| {
                ui.set_width(SMALL_DIALOG);
                ui.heading("Properties");
                ui.label(format!("Name: {}", entry.name));
                ui.label(format!(
                    "Type: {}",
                    if entry.is_dir {
                        "Folder"
                    } else {
                        components::file_type_tag(&entry.name, "file")
                    }
                ));
                if !entry.is_dir {
                    ui.label(format!("Size: {}", format_bytes(entry.size)));
                }
                ui.label(
                    RichText::new(format!("ID: {}", entry.id))
                        .role(Type::BodySm)
                        .color(p.on_surface_variant),
                );
                ui.add_space(SM);
                if components::secondary_button(ui, &p, "Close").clicked()
                    || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    close = true;
                }
            });
            if close {
                self.props_entry_modal = None;
            }
        }
    }
}

fn accept_listing(
    current: Option<&RemoteRoot>,
    grants: &[RemoteRoot],
    listing: &FolderListing,
) -> bool {
    current.is_some_and(|r| r.id == listing.root_id && grants.contains(r))
}

#[test]
fn delayed_listing_requires_current_grant() {
    let root = RemoteRoot {
        id: "a".into(),
        name: "test".into(),
        writable: false,
    };
    let grants = std::slice::from_ref(&root);
    let mut listing = FolderListing {
        root_id: root.id.clone(),
        ..Default::default()
    };
    assert!(accept_listing(Some(&root), grants, &listing));
    assert!(!accept_listing(Some(&root), &[], &listing));
    assert!(!accept_listing(None, grants, &listing));
    listing.root_id = "b".into();
    assert!(!accept_listing(Some(&root), grants, &listing));
}
