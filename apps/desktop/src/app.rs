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
use nexrelay_protocol::{FolderListing, Peer, RemoteRoot, Share};
use nexrelay_transfer::trusted::{self, Identity};
use rusqlite::Connection;
use tokio::{runtime::Runtime, sync::oneshot, task::JoinHandle};
use walkdir::WalkDir;

use crate::{
    net::{self, AppEvent, Events, LocalInterface, TransportKind},
    storage::{
        self, ClipboardEntry, DownloadHandoffEntry, InboxItem, ItemCategory, SyncPair, format_bytes,
    },
};

// Light theme palette (Figma nextrelay tokens)
const BG_WORKSPACE: Color32 = Color32::from_rgb(248, 250, 252); // #F8FAFC
const BG_SURFACE: Color32 = Color32::from_rgb(255, 255, 255); // #FFFFFF
const BG_PILL: Color32 = Color32::from_rgb(241, 245, 249); // #F1F5F9
const BORDER_SUBTLE: Color32 = Color32::from_rgb(226, 232, 240); // #E2E8F0
const BORDER_CARD: Color32 = Color32::from_rgb(216, 224, 234); // #D8E0EA
const BORDER_STRONG: Color32 = Color32::from_rgb(203, 213, 225); // #CBD5E1
const TEXT_PRIMARY: Color32 = Color32::from_rgb(15, 23, 42); // #0F172A
const TEXT_SECONDARY: Color32 = Color32::from_rgb(71, 85, 105); // #475569
const TEXT_TAG: Color32 = Color32::from_rgb(82, 97, 121); // #526179
const TEXT_MUTED: Color32 = Color32::from_rgb(100, 116, 139); // #64748B
const BLUE_ACCENT: Color32 = Color32::from_rgb(37, 99, 235); // #2563EB
const BLUE_HOVER: Color32 = Color32::from_rgb(26, 74, 196); // #1A4AC4
const BLUE_DARK: Color32 = Color32::from_rgb(29, 78, 216); // #1D4ED8
const BLUE_SOFT_BG: Color32 = Color32::from_rgb(239, 246, 255); // #EFF6FF
const DROP_HOVER_BG: Color32 = Color32::from_rgb(217, 232, 255); // #D9E8FF
const BLUE_SOFT_BORDER: Color32 = Color32::from_rgb(191, 219, 254); // #BFDBFE
const HERO_BLUE_BG: Color32 = Color32::from_rgb(240, 247, 255); // #F0F7FF
const HERO_BLUE_BORDER: Color32 = Color32::from_rgb(204, 222, 245); // #CCDEF5
const THUMB_BG: Color32 = Color32::from_rgb(229, 240, 252); // #E5F0FC
const CLIP_PILL_BG: Color32 = Color32::from_rgb(232, 240, 255); // #E8F0FF
const CLIP_PILL_TEXT: Color32 = Color32::from_rgb(28, 48, 87); // #1C3057
const BTN_DISABLED_BG: Color32 = Color32::from_rgb(229, 235, 242); // #E5EBF2
const PAIRING_SURFACE: Color32 = Color32::from_rgb(242, 247, 252); // #F2F7FC
const PAIRING_BTN: Color32 = Color32::from_rgb(26, 71, 191); // #1A47BF
const EMERALD_BG: Color32 = Color32::from_rgb(236, 253, 245); // #ECFDF5
const EMERALD_BORDER: Color32 = Color32::from_rgb(167, 243, 208); // #A7F3D0
const EMERALD_ACCENT: Color32 = Color32::from_rgb(16, 185, 129); // #10B981
const EMERALD_TEXT: Color32 = Color32::from_rgb(6, 95, 70); // #065F46
const AMBER_BG: Color32 = Color32::from_rgb(255, 251, 235); // #FFFBEB
const AMBER_BORDER: Color32 = Color32::from_rgb(252, 211, 77); // #FCD34D
const AMBER_ACCENT: Color32 = Color32::from_rgb(217, 119, 6); // #D97706
const AMBER_TEXT: Color32 = Color32::from_rgb(146, 64, 14); // #92400E
const RED_BG: Color32 = Color32::from_rgb(254, 242, 242); // #FEF2F2
const RED_ACCENT: Color32 = Color32::from_rgb(239, 68, 68); // #EF4444
const RED_TEXT: Color32 = Color32::from_rgb(153, 27, 27); // #991B1B
const SLATE_DOT: Color32 = Color32::from_rgb(148, 163, 184); // #94A3B8

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Workspace,
    Files,
    Devices,
}

impl NavTab {
    fn label(self) -> &'static str {
        match self {
            Self::Workspace => "Workspace",
            Self::Files => "Files",
            Self::Devices => "Devices",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilesSubTab {
    SharedFromPeer,
    FolderSync,
    Downloads,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileSort {
    Name,
    Size,
    Date,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileBrowseFilter {
    All,
    Folders,
    Images,
    Docs,
    Videos,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InboxFilter {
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
enum DirectionFilter {
    All,
    Received,
    Sent,
}

#[derive(Clone)]
enum RetryPayload {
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
enum ClipboardModalDraft {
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

struct ActiveTransfer {
    id: u64,
    label: String,
    transferred: u64,
    total: u64,
    cancel: Arc<AtomicBool>,
}

struct InFlightItem {
    transfer_id: u64,
    transferred: u64,
    total: u64,
    cancel: Arc<AtomicBool>,
}

#[derive(Clone, PartialEq, Eq)]
enum CopyFeedbackTarget {
    Timeline(i64),
    Clipboard(usize),
    Download(usize),
}

#[derive(Clone)]
struct SyncFolderStats {
    files: usize,
    bytes: u64,
}

struct PreviewModal {
    title: String,
    path: PathBuf,
    size_bytes: Option<i64>,
    arrived: String,
    texture: Option<egui::TextureHandle>,
}

struct StatusBadge {
    text: String,
    bg: Color32,
    border: Color32,
    dot: Color32,
    text_color: Color32,
    sidebar_sub: String,
}

fn semibold() -> egui::FontFamily {
    egui::FontFamily::Name("Semibold".into())
}
pub fn configure_ui(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let windows = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Fonts");
    let mut bold = fonts.families[&egui::FontFamily::Proportional].clone();
    for (file, key) in [
        ("segoeui.ttf", "Segoe UI"),
        ("seguisb.ttf", "Segoe UI Semibold"),
        ("seguisym.ttf", "Segoe UI Symbol"),
    ] {
        if let Ok(data) = std::fs::read(windows.join(file)) {
            fonts
                .font_data
                .insert(key.into(), Arc::new(egui::FontData::from_owned(data)));
            match file {
                "segoeui.ttf" => {
                    fonts
                        .families
                        .get_mut(&egui::FontFamily::Proportional)
                        .unwrap()
                        .insert(0, key.into());
                }
                "seguisb.ttf" => {
                    bold.insert(0, key.into());
                }
                _ => {
                    let prop = fonts
                        .families
                        .get_mut(&egui::FontFamily::Proportional)
                        .unwrap();
                    prop.insert(1.min(prop.len()), key.into());
                    bold.insert(1.min(bold.len()), key.into());
                }
            }
        }
    }
    fonts.families.insert(semibold(), bold);
    ctx.set_fonts(fonts);
    ctx.set_visuals(build_light_visuals());
    ctx.style_mut(|style| style.spacing.button_padding = egui::vec2(9., 4.));
}
fn build_light_visuals() -> egui::Visuals {
    let mut v = egui::Visuals::light();
    v.dark_mode = false;
    v.override_text_color = Some(TEXT_PRIMARY);
    v.panel_fill = BG_WORKSPACE;
    v.window_fill = BG_SURFACE;
    v.faint_bg_color = BG_PILL;
    v.extreme_bg_color = BG_SURFACE;
    v.window_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    v.window_corner_radius = CornerRadius::same(12);
    v.selection.bg_fill = BLUE_SOFT_BG;
    v.selection.stroke = Stroke::new(1.0_f32, BLUE_ACCENT);

    v.widgets.noninteractive.bg_fill = BG_SURFACE;
    v.widgets.noninteractive.weak_bg_fill = BG_PILL;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

    v.widgets.inactive.bg_fill = BG_PILL;
    v.widgets.inactive.weak_bg_fill = BG_PILL;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    v.widgets.inactive.corner_radius = CornerRadius::same(8);

    v.widgets.hovered.bg_fill = BORDER_SUBTLE;
    v.widgets.hovered.weak_bg_fill = BORDER_SUBTLE;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    v.widgets.hovered.corner_radius = CornerRadius::same(8);

    v.widgets.active.bg_fill = BLUE_SOFT_BG;
    v.widgets.active.weak_bg_fill = BLUE_SOFT_BG;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, BLUE_ACCENT);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, BLUE_DARK);
    v.widgets.active.corner_radius = CornerRadius::same(8);

    v.widgets.open.bg_fill = BG_SURFACE;
    v.widgets.open.weak_bg_fill = BG_PILL;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, BLUE_ACCENT);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    v
}

fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
}

fn pill_badge(
    ui: &mut egui::Ui,
    text: &str,
    bg: Color32,
    border: Color32,
    text_color: Color32,
    dot_color: Option<Color32>,
) {
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if let Some(dot) = dot_color {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(7.0, 7.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 3.5, dot);
                }
                ui.label(
                    RichText::new(text)
                        .size(11.5)
                        .color(text_color)
                        .family(semibold())
                        .strong(),
                );
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn button_with_colors(
    ui: &mut egui::Ui,
    enabled: bool,
    label: impl Into<String>,
    text_size: f32,
    bold: bool,
    normal_fill: Color32,
    hover_fill: Color32,
    normal_stroke: Stroke,
    text_color: Color32,
    radius: u8,
    min_size: Vec2,
) -> egui::Response {
    let label = label.into();
    let rich = if bold {
        RichText::new(label)
            .size(text_size)
            .color(text_color)
            .family(semibold())
            .strong()
    } else {
        RichText::new(label).size(text_size).color(text_color)
    };
    ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        visuals.widgets.inactive.bg_fill = normal_fill;
        visuals.widgets.inactive.weak_bg_fill = normal_fill;
        visuals.widgets.inactive.bg_stroke = normal_stroke;
        visuals.widgets.hovered.bg_fill = hover_fill;
        visuals.widgets.hovered.weak_bg_fill = hover_fill;
        visuals.widgets.hovered.bg_stroke = normal_stroke;
        visuals.widgets.active.bg_fill = hover_fill;
        visuals.widgets.active.weak_bg_fill = hover_fill;
        visuals.widgets.active.bg_stroke = normal_stroke;
        let btn = egui::Button::new(rich)
            .frame(true)
            .corner_radius(CornerRadius::same(radius))
            .min_size(min_size);
        let resp = ui.add_enabled(enabled, btn);
        if resp.has_focus() {
            ui.painter().rect_stroke(
                resp.rect.expand(2.0),
                radius,
                Stroke::new(1.5_f32, BLUE_ACCENT),
                egui::StrokeKind::Outside,
            );
        }
        if enabled && resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    })
    .inner
}

fn primary_button(ui: &mut egui::Ui, enabled: bool, label: &str) -> egui::Response {
    let (fill, hover, text_color) = if enabled {
        (BLUE_ACCENT, BLUE_HOVER, Color32::WHITE)
    } else {
        (BTN_DISABLED_BG, BTN_DISABLED_BG, TEXT_MUTED)
    };
    button_with_colors(
        ui,
        enabled,
        label,
        12.5,
        true,
        fill,
        hover,
        Stroke::NONE,
        text_color,
        6,
        egui::vec2(0.0, 32.0),
    )
}

fn soft_blue_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    button_with_colors(
        ui,
        true,
        label,
        12.0,
        true,
        BLUE_SOFT_BG,
        DROP_HOVER_BG,
        Stroke::new(1.0_f32, BLUE_SOFT_BORDER),
        BLUE_DARK,
        6,
        egui::vec2(0.0, 30.0),
    )
}

fn clip_pill_button(ui: &mut egui::Ui, active: bool, label: &str) -> egui::Response {
    if active {
        button_with_colors(
            ui,
            true,
            label,
            12.0,
            true,
            BLUE_ACCENT,
            BLUE_HOVER,
            Stroke::NONE,
            Color32::WHITE,
            8,
            egui::vec2(0.0, 32.0),
        )
    } else {
        button_with_colors(
            ui,
            true,
            label,
            12.0,
            true,
            CLIP_PILL_BG,
            DROP_HOVER_BG,
            Stroke::NONE,
            CLIP_PILL_TEXT,
            8,
            egui::vec2(0.0, 32.0),
        )
    }
}

fn secondary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    button_with_colors(
        ui,
        true,
        label,
        12.0,
        false,
        BG_SURFACE,
        BG_PILL,
        Stroke::new(1.0_f32, BORDER_STRONG),
        TEXT_PRIMARY,
        6,
        egui::vec2(0.0, 30.0),
    )
}

fn file_type_tag(title: &str, kind: &str) -> &'static str {
    if kind == "clipboard" {
        return "CLIP";
    }
    let lower = title.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return "LINK";
    }
    if lower.ends_with(".pdf") {
        "PDF"
    } else if lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".webp")
    {
        "IMG"
    } else if lower.ends_with(".zip") || lower.ends_with(".tar") || lower.ends_with(".7z") {
        "ZIP"
    } else if kind == "file" {
        "FILE"
    } else if kind == "download" {
        "DL"
    } else {
        "NOTE"
    }
}

fn format_time_short(arrived: &str) -> String {
    if let Some(time_part) = arrived.split_whitespace().nth(1) {
        let mut parts = time_part.split(':');
        if let (Some(h), Some(m)) = (parts.next(), parts.next())
            && let Ok(hour) = h.parse::<u32>()
        {
            let suffix = if hour >= 12 { "PM" } else { "AM" };
            let h12 = match hour % 12 {
                0 => 12,
                n => n,
            };
            return format!("{h12}:{m} {suffix}");
        }
    }
    arrived.to_string()
}

fn filter_pill(ui: &mut egui::Ui, selected: bool, label: &str) -> egui::Response {
    let (fill, stroke, color) = if selected {
        (
            BLUE_SOFT_BG,
            Stroke::new(1.0_f32, BLUE_SOFT_BORDER),
            BLUE_ACCENT,
        )
    } else {
        (BG_PILL, Stroke::new(1.0_f32, BORDER_SUBTLE), TEXT_MUTED)
    };
    let text = if selected {
        RichText::new(label)
            .size(12.0)
            .color(color)
            .family(semibold())
            .strong()
    } else {
        RichText::new(label).size(12.0).color(color)
    };
    let btn = egui::Button::new(text)
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(255))
        .min_size(egui::vec2(0.0, 25.0));
    ui.add(btn)
}

fn header_bar_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_SURFACE)
        .inner_margin(Margin::symmetric(18, 10))
}

fn draw_bottom_border(ui: &egui::Ui) {
    let rect = ui.min_rect();
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0_f32, BORDER_SUBTLE),
    );
}

pub struct NexRelayApp {
    runtime: Arc<Runtime>,
    peers: Vec<Peer>,
    root: PathBuf,
    db: Connection,
    nav_icons: HashMap<(&'static str, bool), egui::TextureHandle>,
    theme_applied: bool,
    tab: NavTab,
    files_tab: FilesSubTab,

    // Identity & peer state
    peer: Option<Peer>,
    peer_fingerprint: String,
    peer_hint_ip: Option<Ipv4Addr>,
    manual_ip_input: String,
    peer_permissions: storage::PeerPermissions,
    peer_features: Option<nexrelay_protocol::Features>,
    listening: bool,
    reachable_ip: Option<Ipv4Addr>,
    reachable_rtt_ms: Option<u64>,
    reachable_transport: Option<TransportKind>,
    last_seen: Option<Instant>,
    last_probe: Option<Instant>,
    probe_error: String,

    // Worker / pairing / tray / network
    listener_worker: Option<JoinHandle<()>>,
    pairing_worker: Option<JoinHandle<()>>,
    tray_enabled: bool,
    tray: Option<crate::system::TrayController>,
    tray_quitting: bool,
    minimize_to_tray: bool,
    start_with_windows: bool,
    last_iface_check: Instant,
    last_iface_sig: Vec<(String, Ipv4Addr)>,
    event_tx: mpsc::Sender<AppEvent>,
    event_rx: mpsc::Receiver<AppEvent>,
    adding_device: bool,
    pairing_ip_input: String,
    local_ifaces: Vec<LocalInterface>,
    qr: Option<egui::TextureHandle>,
    confirm_forget: bool,
    device_response: String,
    control: Option<(nexrelay_protocol::Action, oneshot::Sender<bool>)>,
    control_session_req: Option<(String, oneshot::Sender<bool>)>,
    control_power_confirm: Option<(String, oneshot::Sender<bool>)>,
    remote_client_session_id: Option<String>,
    remote_text_input: String,
    remote_screen_tex: Option<egui::TextureHandle>,
    approval: Option<(String, oneshot::Sender<bool>)>,

    // Timeline & composer
    inbox_items: Vec<InboxItem>,
    inbox_search: String,
    inbox_filter: InboxFilter,
    direction_filter: DirectionFilter,
    saved_only: bool,
    thumbnails: HashMap<i64, Option<egui::TextureHandle>>,
    preview_modal: Option<PreviewModal>,
    staged_files: Vec<(String, PathBuf, u64)>,
    compose_text: String,
    active_transfer: Option<ActiveTransfer>,
    in_flight_items: HashMap<i64, InFlightItem>,
    retry_sources: HashMap<i64, RetryPayload>,
    pending_note_inbox_id: Option<i64>,
    attachment_removed_hint: bool,
    show_timeline_filters: bool,
    scroll_to_earlier_requested: bool,
    clipboard_modal: Option<ClipboardModalDraft>,
    clipboard_submitted_at: Option<Instant>,
    copied_to_pc_toast: Option<(String, Instant)>,
    devices_details_open: bool,
    devices_clipboard_history_open: bool,
    copy_feedback: Option<(CopyFeedbackTarget, Instant)>,

    // Clipboard
    shared_clipboard: bool,
    last_clipboard_seen: Option<String>,
    last_clipboard_image_hash: Option<[u8; 32]>,
    last_clipboard_poll: Instant,
    clipboard_entries: Vec<ClipboardEntry>,

    // Phone files
    phone_roots: Vec<RemoteRoot>,
    phone_listing: Option<FolderListing>,
    phone_breadcrumbs: Vec<(String, String)>, // (folder_id, name)
    phone_current_root: Option<RemoteRoot>,
    phone_browse_loading: bool,
    phone_browse_error: String,
    file_search: String,
    file_sort: FileSort,
    file_sort_desc: bool,
    file_filter: FileBrowseFilter,
    file_grid: bool,
    file_favs_only: bool,
    selected_file_ids: std::collections::HashSet<String>,
    file_clipboard: Option<(String, nexrelay_protocol::RemoteEntry)>,
    new_folder_name: String,
    rename_entry_modal: Option<(String, nexrelay_protocol::RemoteEntry, String)>,
    delete_entry_modal: Option<(String, Vec<nexrelay_protocol::RemoteEntry>)>,
    props_entry_modal: Option<nexrelay_protocol::RemoteEntry>,
    active_transfer_started_at: Option<Instant>,
    paused_pull: Option<(String, nexrelay_protocol::RemoteEntry, Option<PathBuf>)>,
    phone_summary: Option<nexrelay_protocol::PhoneSummaryPayload>,
    ephemeral_preview: Option<(String, String, Instant)>,

    // Folder sync
    backup: Option<(i64, Arc<AtomicBool>)>,
    backup_status: String,
    sync_pairs: Vec<SyncPair>,
    sync_pc_folder_input: String,
    sync_phone_folder_idx: usize,
    sync_phone_manual_name: String,
    sync_direction_idx: usize,
    sync_conflict_idx: usize,
    sync_exclusions_input: String,
    sync_max_mb_input: String,
    sync_network_idx: usize,
    sync_safe_delete: bool,
    sync_stats_cache: HashMap<String, SyncFolderStats>,
    versions_modal: Option<(PathBuf, Vec<crate::backup::VersionedFile>)>,

    // Downloads
    download_handoffs: Vec<DownloadHandoffEntry>,
    dl_url_input: String,
    dl_filename_input: String,
    active_downloads: HashMap<i64, Arc<AtomicBool>>,

    error_banner: String,
}

impl NexRelayApp {
    pub fn new(runtime: Runtime) -> Result<Self> {
        Self::load(Arc::new(runtime))
    }

    pub fn mark_theme_applied(&mut self) {
        self.theme_applied = true;
    }

    fn reload_workspace(&mut self, ctx: &egui::Context) {
        crate::device::revoke_session();
        if let Some((_, cancel)) = self.backup.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.stop_listener();
        self.stop_pairing();
        for active in self.in_flight_items.values() {
            active.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(active) = &self.active_transfer {
            active.cancel.store(true, Ordering::Relaxed);
        }
        match Self::load(self.runtime.clone()) {
            Ok(next) => {
                *self = next;
                ctx.request_repaint();
            }
            Err(error) => {
                self.peer = None;
                self.error_banner = error.to_string();
            }
        }
    }

    fn load(runtime: Arc<Runtime>) -> Result<Self> {
        if storage::read_credential::<Identity>("identity")?.is_none() {
            storage::save_credential("identity", &Identity::create("My PC".into())?)?;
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
        app.tray_enabled = true;
        Ok(app)
    }

    fn from_profile(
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

        let local_ifaces = net::local_interfaces();
        let mut last_iface_sig: Vec<(String, Ipv4Addr)> = local_ifaces
            .iter()
            .map(|i| (i.name.clone(), i.ip))
            .collect();
        last_iface_sig.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        let minimize_to_tray =
            storage::get_setting(&db, "minimize_to_tray")?.as_deref() == Some("true");
        let start_with_windows = crate::system::is_startup_enabled();
        let default_pair_ip = local_ifaces
            .iter()
            .find(|i| !i.likely_hotspot)
            .or_else(|| local_ifaces.first())
            .map(|i| i.ip.to_string())
            .unwrap_or_default();

        storage::fail_stale_sending_items(&db)?;
        let inbox_items = storage::list_inbox(&db)?;
        let clipboard_entries = storage::list_clipboard(&db)?;
        let sync_pairs = storage::list_sync_pairs(&db)?;
        let download_handoffs = storage::list_download_handoffs(&db)?;

        let (event_tx, event_rx) = mpsc::channel();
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
            nav_icons: HashMap::new(),
            theme_applied: false,
            tab: NavTab::Workspace,
            files_tab: FilesSubTab::SharedFromPeer,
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
            qr: None,
            approval: None,
            confirm_forget: false,
            control: None,
            control_session_req: None,
            control_power_confirm: None,
            remote_client_session_id: None,
            remote_text_input: String::new(),
            remote_screen_tex: None,
            device_response: String::new(),
            inbox_items,
            inbox_search: String::new(),
            inbox_filter: InboxFilter::All,
            direction_filter: DirectionFilter::All,
            saved_only: false,
            thumbnails: HashMap::new(),
            preview_modal: None,
            staged_files: Vec::new(),
            compose_text: String::new(),
            active_transfer: None,
            in_flight_items: HashMap::new(),
            retry_sources: HashMap::new(),
            pending_note_inbox_id: None,
            attachment_removed_hint: false,
            show_timeline_filters: false,
            scroll_to_earlier_requested: false,
            clipboard_modal: None,
            clipboard_submitted_at: None,
            copied_to_pc_toast: None,
            devices_details_open: false,
            devices_clipboard_history_open: false,
            copy_feedback: None,
            shared_clipboard,
            last_clipboard_seen: initial_clip,
            last_clipboard_image_hash: initial_clip_img,
            last_clipboard_poll: Instant::now(),
            clipboard_entries,
            phone_roots: Vec::new(),
            phone_listing: None,
            phone_breadcrumbs: Vec::new(),
            phone_current_root: None,
            phone_browse_loading: false,
            phone_browse_error: String::new(),
            file_search: String::new(),
            file_sort: FileSort::Name,
            file_sort_desc: false,
            file_filter: FileBrowseFilter::All,
            file_grid: false,
            file_favs_only: false,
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
            sync_pairs,
            sync_pc_folder_input: String::new(),
            sync_phone_folder_idx: 0,
            sync_phone_manual_name: String::new(),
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
            error_banner: String::new(),
        })
    }

    fn events(&self, ctx: &egui::Context) -> Events {
        Events(self.event_tx.clone(), ctx.clone())
    }

    fn effective_hint_ip(&self) -> Option<Ipv4Addr> {
        self.manual_ip_input
            .trim()
            .parse::<Ipv4Addr>()
            .ok()
            .or(self.reachable_ip)
            .or(self.peer_hint_ip)
    }

    fn ensure_listener(&mut self, ctx: &egui::Context) {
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

    fn stop_listener(&mut self) {
        if let Some(h) = self.listener_worker.take() {
            h.abort();
        }
        self.listening = false;
        self.reachable_ip = None;
        self.reachable_rtt_ms = None;
        self.reachable_transport = None;
        self.last_seen = None;
    }

    fn stop_pairing(&mut self) {
        if let Some(h) = self.pairing_worker.take() {
            h.abort();
        }
        self.qr = None;
        self.approval = None;
    }

    fn trigger_probe(&mut self, ctx: &egui::Context) {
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

    fn maybe_fetch_phone_roots(&mut self, ctx: &egui::Context) {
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

    fn status_badge(&self) -> StatusBadge {
        if self.peer.is_none() {
            return StatusBadge {
                text: "Not paired".into(),
                bg: BG_PILL,
                border: BORDER_SUBTLE,
                dot: SLATE_DOT,
                text_color: TEXT_MUTED,
                sidebar_sub: "Not paired".into(),
            };
        }
        let transport = self
            .reachable_transport
            .as_ref()
            .map(|t| t.label())
            .unwrap_or("Local Wi-Fi");
        let text = match self.reachable_rtt_ms {
            Some(ms) => format!("{transport} · {ms} ms"),
            None => transport.to_string(),
        };
        if let Some(seen) = self.last_seen
            && seen.elapsed() < Duration::from_secs(45)
        {
            return StatusBadge {
                text,
                bg: BG_SURFACE,
                border: BORDER_CARD,
                dot: EMERALD_ACCENT,
                text_color: EMERALD_TEXT,
                sidebar_sub: format!("{transport} · Paired"),
            };
        }
        if self.listening {
            return StatusBadge {
                text: "Connection lost".into(),
                bg: AMBER_BG,
                border: AMBER_BORDER,
                dot: AMBER_ACCENT,
                text_color: AMBER_TEXT,
                sidebar_sub: "Peer unreachable".into(),
            };
        }
        StatusBadge {
            text: "Offline".into(),
            bg: AMBER_BG,
            border: AMBER_BORDER,
            dot: AMBER_ACCENT,
            text_color: AMBER_TEXT,
            sidebar_sub: "Offline".into(),
        }
    }

    fn poll_network_switch(&mut self, ctx: &egui::Context) {
        if self.last_iface_check.elapsed() < Duration::from_secs(4) {
            return;
        }
        self.last_iface_check = Instant::now();
        let next_ifaces = net::local_interfaces();
        let mut next_sig: Vec<(String, Ipv4Addr)> =
            next_ifaces.iter().map(|i| (i.name.clone(), i.ip)).collect();
        next_sig.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        if next_sig != self.last_iface_sig {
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

    fn toggle_all_sync_paused(&mut self) {
        let any_active = self.sync_pairs.iter().any(|p| !p.paused);
        if any_active && let Some((_, cancel)) = self.backup.take() {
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

    fn poll_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.event_rx.try_recv() {
            match event {
                AppEvent::Qr(qr) => {
                    let width = qr.width();
                    let side = width + 8;
                    let mut pixels = vec![Color32::WHITE; side * side];
                    for (i, color) in qr.into_colors().into_iter().enumerate() {
                        if color == qrcode::Color::Dark {
                            pixels[(i / width + 4) * side + i % width + 4] = Color32::BLACK;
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
                AppEvent::RemoteClientSession {
                    session_id,
                    message,
                } => {
                    self.remote_client_session_id = session_id;
                    if self.remote_client_session_id.is_none() {
                        self.remote_screen_tex = None;
                    }
                    self.device_response = message;
                }
                AppEvent::RemoteScreenFrame(frame) => {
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
                        self.backup = None;
                        self.sync_stats_cache.clear();
                    }
                }
                AppEvent::Listening => {
                    self.listening = true;
                }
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
                    self.peer_features = Some(features);
                }
                AppEvent::PeerUnreachable(msg) => {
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
                        let hash = nexrelay_transfer::sha256_image_rgba(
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
                            if self
                                .inbox_items
                                .iter()
                                .any(|i| i.id == inbox_id && i.title == self.compose_text.trim())
                            {
                                self.compose_text.clear();
                            }
                            self.pending_note_inbox_id = None;
                        }
                    } else if receipt == "failed" && self.pending_note_inbox_id == Some(inbox_id) {
                        self.pending_note_inbox_id = None;
                    }
                    if let Some(item) = self.inbox_items.iter_mut().find(|i| i.id == inbox_id) {
                        item.receipt = receipt;
                        item.receipt_detail = detail;
                    }
                }
                AppEvent::TransferFinished { id, ok, detail } => {
                    self.in_flight_items
                        .retain(|_, item| item.transfer_id != id);
                    if let Some(active) = self.active_transfer.take_if(|a| a.id == id) {
                        self.active_transfer_started_at = None;
                        if active.id == id && ok && active.label.starts_with("Copying ") {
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
                    self.phone_browse_loading = false;
                    self.phone_browse_error.clear();
                }
                AppEvent::PhoneFolder(listing) => {
                    self.selected_file_ids.clear();
                    self.phone_listing = Some(listing);
                    self.phone_browse_loading = false;
                    self.phone_browse_error.clear();
                }
                AppEvent::PhoneBrowseError(err) => {
                    self.phone_browse_loading = false;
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
                AppEvent::PhoneSummary(summary) => {
                    self.phone_summary = Some(summary);
                }
                AppEvent::SensitivePreviewResult {
                    item_id,
                    ok,
                    preview,
                } => {
                    if ok {
                        self.ephemeral_preview = Some((item_id, preview, Instant::now()));
                    } else {
                        self.device_response = preview;
                    }
                }
                AppEvent::Error(err) => {
                    self.stop_pairing();
                    self.stop_listener();
                    self.error_banner = err;
                }
                AppEvent::ShareError(err) => {
                    self.error_banner = err;
                }
            }
        }
    }

    fn current_clipboard_image_hash() -> Option<[u8; 32]> {
        let mut cb = arboard::Clipboard::new().ok()?;
        if cb.get_text().is_ok_and(|t| !t.is_empty()) {
            return None;
        }
        let image = cb.get_image().ok()?;
        let width = u32::try_from(image.width).ok()?;
        let height = u32::try_from(image.height).ok()?;
        Some(nexrelay_transfer::sha256_image_rgba(
            width,
            height,
            &image.bytes,
        ))
    }

    fn should_sync_clipboard_text(&self, text: &str) -> bool {
        self.shared_clipboard
            && !text.is_empty()
            && text.len() <= nexrelay_protocol::CLIPBOARD_LIMIT
            && !nexrelay_protocol::private_clip(text)
            && self.last_clipboard_seen.as_deref() != Some(text)
    }

    fn should_sync_clipboard_image(&self, rgba_hash: [u8; 32]) -> bool {
        self.shared_clipboard && self.last_clipboard_image_hash != Some(rgba_hash)
    }

    fn poll_shared_clipboard(&mut self, ctx: &egui::Context) {
        if !self.shared_clipboard || self.peer.is_none() {
            return;
        }
        if self.last_clipboard_poll.elapsed() < Duration::from_millis(900) {
            return;
        }
        self.last_clipboard_poll = Instant::now();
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
                let rgba_hash = nexrelay_transfer::sha256_image_rgba(width, height, &image.bytes);
                if self.should_sync_clipboard_image(rgba_hash)
                    && let Ok((path, name, _w, _h, size, sha256_hex)) =
                        self.encode_clipboard_png(&image, width, height)
                    && size <= nexrelay_protocol::CLIPBOARD_IMAGE_LIMIT
                {
                    self.last_clipboard_image_hash = Some(rgba_hash);
                    self.last_clipboard_seen = None;
                    self.send_clipboard_image(ctx, path, name, size, sha256_hex);
                }
            }
        }
    }

    fn open_clipboard_modal(&mut self) {
        self.error_banner.clear();
        if let Ok(mut cb) = arboard::Clipboard::new() {
            if let Ok(text) = cb.get_text()
                && !text.is_empty()
            {
                if nexrelay_protocol::private_clip(&text) {
                    self.error_banner =
                        "This clipboard may contain a private code. Sharing blocked.".into();
                } else if text.len() > nexrelay_protocol::CLIPBOARD_LIMIT {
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
                        let rgba_hash = nexrelay_transfer::sha256_image_rgba(w, h, &image.bytes);
                        let (path, name, w, h, size, sha256_hex) =
                            self.encode_clipboard_png(&image, w, h)?;
                        anyhow::ensure!(
                            size <= nexrelay_protocol::CLIPBOARD_IMAGE_LIMIT,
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
            self.error_banner = "Windows clipboard has no text or image to send.".into();
            return;
        }
        self.error_banner = "Could not open Windows clipboard.".into();
    }

    fn send_clipboard_text(&mut self, ctx: &egui::Context, text: String) {
        self.last_clipboard_seen = Some(text.clone());
        self.last_clipboard_image_hash = None;
        if self
            .send_share_item(ctx, Share::Clipboard { text }, None)
            .is_some()
        {
            self.clipboard_submitted_at = Some(Instant::now());
        }
    }

    fn send_clipboard_image(
        &mut self,
        ctx: &egui::Context,
        path: PathBuf,
        name: String,
        size: u64,
        sha256_hex: String,
    ) {
        if self
            .send_share_item_with_source(
                ctx,
                Share::ClipboardImage { name, sha256_hex },
                Some((path, size)),
                None,
            )
            .is_some()
        {
            self.clipboard_submitted_at = Some(Instant::now());
        }
    }

    fn send_share_item(
        &mut self,
        ctx: &egui::Context,
        item: Share,
        existing_inbox_id: Option<i64>,
    ) -> Option<i64> {
        self.send_share_item_with_source(ctx, item, None, existing_inbox_id)
    }

    fn send_share_item_with_source(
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
        let offline = self
            .last_seen
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(45));
        let is_queueable_note =
            matches!(item, Share::Text { .. } | Share::SyncText { .. }) && offline;
        let msg_id = match &item {
            Share::SyncText { msg_id, .. } => Some(msg_id.clone()),
            Share::Text { .. } => Some(storage::new_message_id()),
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
                let _ = storage::update_inbox_receipt(&self.db, eid, initial_receipt, None);
                Some(eid)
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
                .ok()
            };
            if let Some(id) = id {
                self.retry_sources.insert(id, retry_payload);
                if let Ok(items) = storage::list_inbox(&self.db) {
                    self.inbox_items = items;
                }
            }
            id
        } else {
            existing_inbox_id
        };
        if is_queueable_note {
            self.compose_text.clear();
            return None;
        }
        let label = match &wire_item {
            Share::Clipboard { .. } | Share::ClipboardImage { .. } => "Sending clipboard",
            Share::DownloadHandoff { .. } => "Sending download link",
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

    fn retry_failed_item(&mut self, ctx: &egui::Context, item: &InboxItem) {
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

    fn resend_existing_file(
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
        let label = format!("Sending {name}");
        let (id, cancel) = net::spawn_send_files(
            &self.runtime,
            peer,
            self.effective_hint_ip(),
            vec![(inbox_id, name, path)],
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
            label,
            transferred: 0,
            total: size,
            cancel,
        });
    }

    fn encode_clipboard_png(
        &self,
        image: &arboard::ImageData<'_>,
        width: u32,
        height: u32,
    ) -> Result<(PathBuf, String, u32, u32, u64, String)> {
        let dir = self.root.join("pasted");
        std::fs::create_dir_all(&dir)?;
        let mut staged = tempfile::Builder::new()
            .prefix("Clipboard-")
            .suffix(".png")
            .tempfile_in(&dir)?;
        image::write_buffer_with_format(
            &mut staged,
            &image.bytes,
            width,
            height,
            image::ColorType::Rgba8,
            image::ImageFormat::Png,
        )?;
        let (_, path) = staged.keep()?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Clipboard.png")
            .to_string();
        let size = std::fs::metadata(&path)?.len();
        let sha256_hex = nexrelay_transfer::sha256_file_hex(&path)?;
        Ok((path, name, width, height, size, sha256_hex))
    }

    fn stage_image(&mut self, image: arboard::ImageData<'_>) -> Result<()> {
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

    fn queue_paths(&mut self, paths: &[PathBuf]) {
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

    fn send_staged_files(&mut self, ctx: &egui::Context) {
        self.error_banner.clear();
        let Some(peer) = self.peer.clone() else {
            self.error_banner = "Pair a device under Devices first.".into();
            return;
        };
        if self.staged_files.is_empty() {
            return;
        }
        let offline = self
            .last_seen
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(45));
        let staged = self.staged_files.clone();
        let Ok(tx) = self.db.unchecked_transaction() else {
            self.error_banner = "Could not save outbox".into();
            return;
        };
        self.attachment_removed_hint = false;
        let mut batch: Vec<(i64, String, PathBuf)> = Vec::with_capacity(staged.len());
        let mut sizes: Vec<(i64, u64)> = Vec::with_capacity(staged.len());
        for (name, path, size) in staged {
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
                    self.retry_sources.insert(
                        inbox_id,
                        RetryPayload::File {
                            name: name.clone(),
                            path: path.clone(),
                            size,
                        },
                    );
                    sizes.push((inbox_id, size));
                    batch.push((inbox_id, name, path));
                }
                Err(err) => {
                    self.error_banner = err.to_string();
                    return;
                }
            }
        }
        if let Err(e) = tx.commit() {
            self.error_banner = e.to_string();
            return;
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

    fn copy_text_with_feedback(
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

    fn is_copied_recently(&self, target: &CopyFeedbackTarget) -> bool {
        self.copy_feedback
            .as_ref()
            .is_some_and(|(t, at)| t == target && at.elapsed() < Duration::from_secs(2))
    }

    fn peer_label(&self) -> &str {
        self.peer
            .as_ref()
            .map(|p| p.name.as_str())
            .unwrap_or("Paired phone")
    }

    fn thumbnail_for(
        &mut self,
        ctx: &egui::Context,
        item: &InboxItem,
    ) -> Option<egui::TextureHandle> {
        if let Some(cached) = self.thumbnails.get(&item.id) {
            return cached.clone();
        }
        let path = item.file.as_ref()?;
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
            self.thumbnails.insert(item.id, None);
            return None;
        }
        let loaded = std::fs::read(path)
            .ok()
            .and_then(|bytes| image::load_from_memory(&bytes).ok())
            .map(|img| {
                let thumb = img.thumbnail(112, 112).to_rgba8();
                let size = [thumb.width() as usize, thumb.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, thumb.as_raw());
                ctx.load_texture(
                    format!("thumb-{}", item.id),
                    color,
                    egui::TextureOptions::LINEAR,
                )
            });
        self.thumbnails.insert(item.id, loaded.clone());
        loaded
    }

    fn open_preview_modal(&mut self, ctx: &egui::Context, item: &InboxItem, path: &Path) {
        let texture = std::fs::read(path)
            .ok()
            .and_then(|bytes| image::load_from_memory(&bytes).ok())
            .map(|img| {
                let preview = img.thumbnail(1024, 1024).to_rgba8();
                let size = [preview.width() as usize, preview.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, preview.as_raw());
                ctx.load_texture(
                    format!("preview-{}", item.id),
                    color,
                    egui::TextureOptions::LINEAR,
                )
            });
        self.preview_modal = Some(PreviewModal {
            title: item.title.clone(),
            path: path.to_path_buf(),
            size_bytes: item.size_bytes,
            arrived: item.arrived.clone(),
            texture,
        });
    }
}

impl eframe::App for NexRelayApp {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if !self.theme_applied {
            configure_ui(ctx);
            self.theme_applied = true;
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
                crate::system::TrayAction::TogglePauseSync => {
                    self.toggle_all_sync_paused();
                }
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
        self.poll_network_switch(ctx);
        self.ensure_listener(ctx);
        self.poll_shared_clipboard(ctx);
        if self
            .last_seen
            .is_some_and(|t| t.elapsed() < Duration::from_secs(45))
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
                self.send_share_item(ctx, wire, Some(queued.id));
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

        // Periodic background reachability refresh when paired
        if self.peer.is_some() {
            ctx.request_repaint_after(Duration::from_secs(2));
            if self
                .last_probe
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(18))
            {
                self.trigger_probe(ctx);
            }
        }

        if self.tab == NavTab::Workspace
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
        // Global file drop support
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            if self.tab == NavTab::Files
                && self.files_tab == FilesSubTab::SharedFromPeer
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
                        "This phone folder is read-only; drop to Workspace instead.".into();
                }
            } else {
                self.queue_paths(&dropped);
                self.tab = NavTab::Workspace;
            }
        }

        self.render_panels(ctx);
    }
}
impl NexRelayApp {
    fn render_panels(&mut self, ctx: &egui::Context) {
        let incoming_session = crate::device::active_session_info();
        if incoming_session.is_some() || self.remote_client_session_id.is_some() {
            egui::TopBottomPanel::top("remote_control_active_banner")
                .frame(
                    egui::Frame::new()
                        .fill(BLUE_SOFT_BG)
                        .stroke(Stroke::new(1.0_f32, BLUE_ACCENT))
                        .inner_margin(Margin::symmetric(16, 6)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let summary = match (&incoming_session, &self.remote_client_session_id) {
                            (Some((_, pname)), Some(_)) => {
                                format!("Bidirectional remote control active with {pname}")
                            }
                            (Some((_, pname)), None) => {
                                format!("Remote control active: {pname} is controlling this PC")
                            }
                            (None, Some(_)) => format!("Controlling {}", self.peer_label()),
                            (None, None) => unreachable!(),
                        };
                        ui.label(
                            RichText::new(summary)
                                .size(12.5)
                                .color(BLUE_DARK)
                                .family(semibold())
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if primary_button(ui, true, "Stop remote control").clicked() {
                                crate::device::revoke_session();
                                if let Some(sid) = self.remote_client_session_id.take()
                                    && let Some(peer) = self.peer.clone()
                                {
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
                        });
                    });
                });
        }
        self.render_sidebar(ctx);

        if self.tab == NavTab::Workspace {
            self.render_workspace_composer(ctx);
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG_WORKSPACE)
                    .inner_margin(Margin::ZERO),
            )
            .show(ctx, |ui| match self.tab {
                NavTab::Workspace => self.render_workspace_body(ui, ctx),
                NavTab::Files => self.render_files(ui, ctx),
                NavTab::Devices => self.render_devices(ui, ctx),
            });

        if self.confirm_forget
            && let Some(peer) = self.peer.clone()
        {
            egui::Modal::new(egui::Id::new("forget")).show(ctx,|ui|{
                ui.heading(format!("Forget {}?",peer.name));
                ui.label("This stops transfers and revokes shared folders. Local files and history stay on this PC.");
                ui.horizontal(|ui|{
                    if secondary_button(ui,"Cancel").clicked(){self.confirm_forget=false;}
                    if primary_button(ui,true,"Forget device").clicked(){
                        self.confirm_forget=false;
                        if let Err(err)=storage::forget(&peer){self.error_banner=err.to_string();}else{self.reload_workspace(ctx);}
                    }
                });
            });
        }
        self.render_preview_modal(ctx);
        self.render_clipboard_modal(ctx);
        if self.control.as_ref().is_some_and(|(_, tx)| tx.is_closed()) {
            self.control = None;
        }
        if let Some((action, _)) = &self.control {
            let mut choice = None;
            egui::Modal::new(egui::Id::new("control")).show(ctx, |ui| {
                ui.heading("Remote control request");
                ui.label(format!(
                    "Allow {} to use {action:?} once?",
                    self.peer_label()
                ));
                ui.horizontal(|ui| {
                    if secondary_button(ui, "Deny").clicked()
                        || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        choice = Some(false);
                    }
                    if primary_button(ui, true, "Allow once").clicked() {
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
                ui.heading("Interactive remote control request");
                ui.label(format!(
                    "Allow {pname} to view screen previews and send touchpad, keyboard, shortcut, and app-launch inputs until you click Stop?"
                ));
                ui.horizontal(|ui| {
                    if secondary_button(ui, "Deny").clicked()
                        || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        choice = Some(false);
                    }
                    if primary_button(ui, true, "Approve session").clicked() {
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
                    "{} requested power action: '{op}'. Confirm execution on this PC?",
                    self.peer_label()
                ));
                ui.horizontal(|ui| {
                    if secondary_button(ui, "Cancel").clicked()
                        || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        choice = Some(false);
                    }
                    if primary_button(ui, true, &format!("Confirm {op}")).clicked() {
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
                ui.set_width(520.0);
                ui.heading("Archived & safely deleted versions");
                ui.label(
                    RichText::new(folder.display().to_string())
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
                ui.add_space(6.0);
                if entries.is_empty() {
                    ui.label("No archived or safely trashed versions in .nexrelay-versions yet.");
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for ver in &entries {
                                egui::Frame::new()
                                    .fill(BG_WORKSPACE)
                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::same(8))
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
                                                    if soft_blue_button(ui, "Restore").clicked() {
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
                                ui.add_space(4.0);
                            }
                        });
                }
                ui.add_space(6.0);
                if secondary_button(ui, "Close").clicked() {
                    close = true;
                }
            });
            if let Some(res) = restored_msg {
                match res {
                    Ok(p) => {
                        self.backup_status = format!(
                            "Restored {}",
                            p.file_name().unwrap_or_default().to_string_lossy()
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
                ui.add(egui::TextEdit::singleline(&mut name_buf).desired_width(280.0));
                if let Some((_, _, orig)) = &mut self.rename_entry_modal {
                    *orig = name_buf.clone();
                }
                ui.horizontal(|ui| {
                    if secondary_button(ui, "Cancel").clicked()
                        || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        action = Some(false);
                    }
                    if primary_button(ui, !name_buf.trim().is_empty(), "Rename").clicked() {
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
                    format!("Delete '{}' from your phone folder?", entries[0].name)
                } else {
                    format!(
                        "Delete {} selected items from your phone folder?",
                        entries.len()
                    )
                });
                ui.horizontal(|ui| {
                    if secondary_button(ui, "Cancel").clicked()
                        || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        choice = Some(false);
                    }
                    if primary_button(ui, true, "Delete").clicked() {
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
                ui.heading("File properties");
                ui.label(format!("Name: {}", entry.name));
                ui.label(format!(
                    "Type: {}",
                    if entry.is_dir {
                        "Folder"
                    } else {
                        file_type_tag(&entry.name, "file")
                    }
                ));
                if !entry.is_dir {
                    ui.label(format!("Size: {}", format_bytes(entry.size)));
                }
                ui.label(format!("Token ID: {}", entry.id));
                if secondary_button(ui, "Close").clicked()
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

impl NexRelayApp {
    fn render_error_banner(&mut self, ui: &mut egui::Ui) {
        if self.error_banner.is_empty() {
            return;
        }
        let err = self.error_banner.clone();
        egui::Frame::new()
            .fill(RED_BG)
            .stroke(Stroke::new(1.0_f32, RED_ACCENT))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(err).size(12.5).color(RED_TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, "Dismiss").clicked() {
                            self.error_banner.clear();
                        }
                    });
                });
            });
    }

    fn render_sidebar(&mut self, ctx: &egui::Context) {
        let badge = self.status_badge();
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(if ctx.content_rect().width() < 950.0 {
                174.0
            } else {
                224.0
            })
            .frame(
                egui::Frame::new()
                    .fill(BG_WORKSPACE)
                    .inner_margin(Margin::symmetric(13, 15)),
            )
            .show(ctx, |ui| {
                // Brand header: NR blue rounded badge (26x26 r=8) + NexRelay + Local Workspace
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(30.0, 25.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(8), BLUE_ACCENT);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "NR",
                        egui::FontId::proportional(12.5),
                        Color32::WHITE,
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("NexRelay")
                                .size(14.0)
                                .color(TEXT_PRIMARY)
                                .family(semibold())
                                .strong(),
                        );
                        ui.label(RichText::new("Local Workspace").size(11.0).color(TEXT_TAG));
                    });
                });

                ui.add_space(18.0);

                // 3 primary navigation items (r=12, active #EFF6FF + #BFDBFE + #2563EB)
                for nav in [NavTab::Workspace, NavTab::Files, NavTab::Devices] {
                    let selected = self.tab == nav;
                    let (fill, hover_fill, stroke, text_color) = if selected {
                        (
                            BLUE_SOFT_BG,
                            DROP_HOVER_BG,
                            Stroke::new(1.0_f32, BLUE_SOFT_BORDER),
                            BLUE_ACCENT,
                        )
                    } else {
                        (Color32::TRANSPARENT, BG_PILL, Stroke::NONE, TEXT_PRIMARY)
                    };
                    let data: &[u8] = match (nav, selected) {
                        (NavTab::Workspace, true) => {
                            include_bytes!("../../../assets/nav/workspace_active.png")
                        }
                        (NavTab::Workspace, false) => {
                            include_bytes!("../../../assets/nav/workspace.png")
                        }
                        (NavTab::Files, true) => {
                            include_bytes!("../../../assets/nav/files_active.png")
                        }
                        (NavTab::Files, false) => include_bytes!("../../../assets/nav/files.png"),
                        (NavTab::Devices, true) => {
                            include_bytes!("../../../assets/nav/devices_active.png")
                        }
                        (NavTab::Devices, false) => {
                            include_bytes!("../../../assets/nav/devices.png")
                        }
                    };
                    let texture: egui::TextureHandle = self
                        .nav_icons
                        .entry((nav.label(), selected))
                        .or_insert_with(|| {
                            let image = image::load_from_memory(data)
                                .expect("embedded navigation PNG")
                                .to_rgba8();
                            ctx.load_texture(
                                nav.label(),
                                egui::ColorImage::from_rgba_unmultiplied(
                                    [image.width() as usize, image.height() as usize],
                                    image.as_raw(),
                                ),
                                egui::TextureOptions::LINEAR,
                            )
                        })
                        .clone();
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), if selected { 40.0 } else { 38.0 }),
                        egui::Sense::click(),
                    );
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            selected,
                            nav.label(),
                        )
                    });
                    let hovered = response.hovered();
                    ui.painter().rect(
                        rect,
                        12,
                        if hovered { hover_fill } else { fill },
                        if response.has_focus() {
                            Stroke::new(1.5_f32, BLUE_ACCENT)
                        } else {
                            stroke
                        },
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().image(
                        texture.id(),
                        egui::Rect::from_center_size(
                            rect.left_center() + egui::vec2(21., 0.),
                            egui::vec2(18., 18.),
                        ),
                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                        Color32::WHITE,
                    );
                    ui.painter().text(
                        rect.left_center() + egui::vec2(41., 0.),
                        egui::Align2::LEFT_CENTER,
                        nav.label(),
                        egui::FontId::proportional(13.),
                        text_color,
                    );
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.tab = nav;
                        if nav == NavTab::Files && self.files_tab == FilesSubTab::SharedFromPeer {
                            self.maybe_fetch_phone_roots(ctx);
                        }
                    }
                    ui.add_space(4.0);
                }

                if self.peer.is_some() {
                    let mut switch = None;
                    ui.menu_button(
                        if self.saved_only {
                            "Saved messages"
                        } else {
                            "+ New chat"
                        },
                        |ui| {
                            if ui
                                .button(if self.saved_only {
                                    "All messages"
                                } else {
                                    "Saved messages"
                                })
                                .clicked()
                            {
                                self.tab = NavTab::Workspace;
                                self.saved_only = !self.saved_only;
                                ui.close();
                            }
                            for peer in &self.peers {
                                if ui
                                    .button(format!(
                                        "{} · {}",
                                        peer.name,
                                        &trusted::peer_fingerprint(peer)[..4]
                                    ))
                                    .clicked()
                                {
                                    switch = Some(peer.clone());
                                    ui.close();
                                }
                            }
                            if ui.button("Add device…").clicked() {
                                self.tab = NavTab::Devices;
                                self.adding_device = true;
                                self.local_ifaces = net::local_interfaces();
                                ui.close();
                            }
                        },
                    );
                    if let Some(peer) = switch
                        && self
                            .peer
                            .as_ref()
                            .is_none_or(|p| p.certificate != peer.certificate)
                    {
                        if self.active_transfer.is_some() || !self.in_flight_items.is_empty() {
                            self.error_banner =
                                "Finish or cancel the current transfer before switching chats."
                                    .into();
                        } else if let Err(e) = storage::save_credential("phone", &peer) {
                            self.error_banner = e.to_string();
                        } else {
                            self.reload_workspace(ctx);
                        }
                    }
                }
                // Bottom paired-device card (Figma PairedPeerCard #FFFFFF, 1px #D8E0EA, r=12)
                let footer_h = if self.active_transfer.is_some() {
                    148.0
                } else {
                    60.0
                };
                let spacer = (ui.available_height() - footer_h).max(16.0);
                ui.add_space(spacer);

                if let Some(active) = &self.active_transfer {
                    egui::Frame::new()
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(1.0_f32, BLUE_SOFT_BORDER))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&active.label)
                                        .size(12.0)
                                        .color(TEXT_PRIMARY)
                                        .family(semibold())
                                        .strong(),
                                )
                                .truncate(),
                            );
                            ui.add_space(4.0);
                            let frac = if active.total > 0 {
                                (active.transferred as f32 / active.total as f32).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            ui.add(egui::ProgressBar::new(frac).show_percentage());
                            ui.add_space(4.0);
                            if secondary_button(ui, "Cancel").clicked() {
                                active.cancel.store(true, Ordering::Relaxed);
                            }
                        });
                    ui.add_space(8.0);
                }

                egui::Frame::new()
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER_CARD))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.painter().circle_filled(
                                egui::pos2(ui.max_rect().right() - 4., ui.cursor().top() + 8.),
                                4.,
                                badge.dot,
                            );
                            let name = self
                                .peer
                                .as_ref()
                                .map(|p| p.name.as_str())
                                .unwrap_or("No device paired");
                            ui.add(
                                egui::Label::new(
                                    RichText::new(name)
                                        .size(13.0)
                                        .color(TEXT_PRIMARY)
                                        .family(semibold())
                                        .strong(),
                                )
                                .truncate(),
                            );
                        });
                        ui.add_space(2.0);
                        ui.label(RichText::new(&badge.sidebar_sub).size(11.0).color(TEXT_TAG));
                    });

                // 1px right divider line
                let panel_rect = ui.clip_rect();
                ui.painter().vline(
                    panel_rect.right(),
                    panel_rect.y_range(),
                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                );
            });
    }

    fn today_local_date(&self) -> String {
        self.db
            .query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))
            .unwrap_or_default()
    }

    fn render_workspace_body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let peer_title = self.peer_label().to_string();
        let badge = self.status_badge();

        // White top header (63px, #FFFFFF, 1px #E2E8F0)
        egui::Frame::new()
            .fill(BG_SURFACE)
            .inner_margin(Margin::symmetric(20, 12))
            .show(ui, |ui| {
                ui.set_min_height(38.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let wide = ui.available_width() > 760.0;
                    ui.label(
                        RichText::new(
                            peer_title
                                .chars()
                                .take(if wide { 26 } else { 12 })
                                .collect::<String>(),
                        )
                        .size(16.0)
                        .color(TEXT_PRIMARY)
                        .family(semibold())
                        .strong(),
                    );
                    if wide && self.peer.is_some() {
                        ui.label(RichText::new("Android Phone").size(11.0).color(TEXT_TAG));
                    }
                    pill_badge(
                        ui,
                        &badge.text,
                        badge.bg,
                        badge.border,
                        badge.text_color,
                        Some(badge.dot),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let filter_active = self.show_timeline_filters
                            || self.inbox_filter != InboxFilter::All
                            || self.direction_filter != DirectionFilter::All;
                        if filter_pill(ui, filter_active, "Filters").clicked() {
                            self.show_timeline_filters = !self.show_timeline_filters;
                        }
                        if !self.inbox_search.is_empty() && secondary_button(ui, "Clear").clicked()
                        {
                            self.inbox_search.clear();
                        }
                        let search_frame = egui::Frame::new()
                            .fill(BG_WORKSPACE)
                            .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(10, 6));
                        search_frame.show(ui, |ui| {
                            ui.add_sized(
                                [(ui.available_width() - 26.0).clamp(68.0, 245.0), 20.0],
                                egui::TextEdit::singleline(&mut self.inbox_search)
                                    .frame(false)
                                    .hint_text("Search files, screenshots, notes, and links"),
                            );
                        });
                        if self.peer.is_none() && primary_button(ui, true, "Pair device").clicked()
                        {
                            self.tab = NavTab::Devices;
                            self.adding_device = true;
                            self.local_ifaces = net::local_interfaces();
                        }
                    });
                });
            });
        draw_bottom_border(ui);

        // Optional compact category & direction filter bar when opened or active
        if self.show_timeline_filters
            || self.inbox_filter != InboxFilter::All
            || self.direction_filter != DirectionFilter::All
        {
            egui::Frame::new()
                .fill(BG_SURFACE)
                .inner_margin(Margin::symmetric(20, 7))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (f, label) in [
                            (InboxFilter::All, "All"),
                            (InboxFilter::Files, "Files"),
                            (InboxFilter::Screenshots, "Screenshots"),
                            (InboxFilter::Photos, "Photos"),
                            (InboxFilter::Videos, "Videos"),
                            (InboxFilter::Documents, "Docs"),
                            (InboxFilter::NotesAndLinks, "Notes & Links"),
                            (InboxFilter::Clipboard, "Clipboard"),
                        ] {
                            if filter_pill(ui, self.inbox_filter == f, label).clicked() {
                                self.inbox_filter = f;
                            }
                        }
                        ui.separator();
                        let to_label = format!("To {peer_title}");
                        let from_label = format!("From {peer_title}");
                        if filter_pill(ui, self.direction_filter == DirectionFilter::All, "Both")
                            .clicked()
                        {
                            self.direction_filter = DirectionFilter::All;
                        }
                        if filter_pill(
                            ui,
                            self.direction_filter == DirectionFilter::Received,
                            &from_label,
                        )
                        .clicked()
                        {
                            self.direction_filter = DirectionFilter::Received;
                        }
                        if filter_pill(
                            ui,
                            self.direction_filter == DirectionFilter::Sent,
                            &to_label,
                        )
                        .clicked()
                        {
                            self.direction_filter = DirectionFilter::Sent;
                        }
                    });
                });
            draw_bottom_border(ui);
        }

        if !self.error_banner.is_empty() {
            egui::Frame::new()
                .fill(BG_WORKSPACE)
                .inner_margin(Margin::symmetric(20, 8))
                .show(ui, |ui| {
                    self.render_error_banner(ui);
                });
        }

        let query = self.inbox_search.trim().to_ascii_lowercase();
        let filtered: Vec<InboxItem> = self
            .inbox_items
            .iter()
            .filter(|item| {
                if self.saved_only && !storage::item_flags(&self.db, item.id).unwrap_or_default().1
                {
                    return false;
                }
                if !query.is_empty()
                    && !item.title.to_ascii_lowercase().contains(&query)
                    && !item.sender.to_ascii_lowercase().contains(&query)
                    && !item
                        .category()
                        .label()
                        .to_ascii_lowercase()
                        .contains(&query)
                {
                    return false;
                }
                match self.direction_filter {
                    DirectionFilter::All => {}
                    DirectionFilter::Received if item.direction != "received" => return false,
                    DirectionFilter::Sent if item.direction != "sent" => return false,
                    _ => {}
                }
                let cat = item.category();
                match self.inbox_filter {
                    InboxFilter::All => true,
                    InboxFilter::Files => matches!(
                        cat,
                        ItemCategory::File | ItemCategory::Document | ItemCategory::Video
                    ),
                    InboxFilter::Screenshots => matches!(cat, ItemCategory::Screenshot),
                    InboxFilter::Photos => matches!(cat, ItemCategory::Photo),
                    InboxFilter::Videos => matches!(cat, ItemCategory::Video),
                    InboxFilter::Documents => matches!(cat, ItemCategory::Document),
                    InboxFilter::NotesAndLinks => {
                        matches!(cat, ItemCategory::Link | ItemCategory::Note)
                    }
                    InboxFilter::Clipboard => matches!(cat, ItemCategory::Clipboard),
                }
            })
            .cloned()
            .collect();

        let today_date = self.today_local_date();
        let (today_items, earlier_items): (Vec<InboxItem>, Vec<InboxItem>) = filtered
            .into_iter()
            .partition(|item| !today_date.is_empty() && item.arrived.starts_with(&today_date));
        let has_earlier = !earlier_items.is_empty();

        // Main scrollable timeline area (#F8FAFC, 568px column)
        let scroll_h = (ui.available_height() - 28.0).max(120.0);
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), scroll_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::new()
                    .fill(BG_WORKSPACE)
                    .inner_margin(Margin::symmetric(32, 20))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("timeline_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let col_w = ui.available_width().min(568.0);
                                ui.horizontal(|ui| {
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(col_w, 0.0),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            if today_items.is_empty() && earlier_items.is_empty() {
                                                egui::Frame::new()
                                                    .fill(BG_SURFACE)
                                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                                    .corner_radius(CornerRadius::same(16))
                                                    .inner_margin(Margin::same(16))
                                                    .show(ui, |ui| {
                                                        ui.set_width(ui.available_width());
                                                        let msg = if query.is_empty() {
                                                            "No items yet. Drop files below, write a note, or send from your phone."
                                                        } else {
                                                            "No items match your search."
                                                        };
                                                        ui.label(
                                                            RichText::new(msg)
                                                                .size(13.0)
                                                                .color(TEXT_MUTED),
                                                        );
                                                    });
                                                return;
                                            }

                                            if !today_items.is_empty() {
                                                pill_badge(
                                                    ui,
                                                    "Today",
                                                    BG_SURFACE,
                                                    BORDER_SUBTLE,
                                                    TEXT_SECONDARY,
                                                    None,
                                                );
                                                ui.add_space(12.0);
                                                for item in &today_items {
                                                    self.render_timeline_row(ui, ctx, item, false);
                                                }
                                            }

                                            if !earlier_items.is_empty() {
                                                if !today_items.is_empty() {
                                                    ui.add_space(4.0);
                                                }
                                                let earlier_hdr = ui.label(
                                                    RichText::new("Earlier in this workspace")
                                                        .size(12.0)
                                                        .color(TEXT_SECONDARY)
                                                        .family(semibold()).strong(),
                                                );
                                                if self.scroll_to_earlier_requested {
                                                    earlier_hdr.scroll_to_me(Some(egui::Align::TOP));
                                                    self.scroll_to_earlier_requested = false;
                                                }
                                                ui.add_space(8.0);
                                                for item in &earlier_items {
                                                    self.render_timeline_row(ui, ctx, item, true);
                                                }
                                            } else {
                                                self.scroll_to_earlier_requested = false;
                                            }
                                        },
                                    );
                                });
                            });
                    });
            },
        );

        // Timeline scroll controls strip (26px, #F1F5F9, 1px #E2E8F0)
        egui::Frame::new()
            .fill(BG_PILL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .inner_margin(Margin::symmetric(20, 4))
            .show(ui, |ui| {
                ui.set_min_height(18.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Scrollable timeline")
                            .size(11.0)
                            .color(TEXT_TAG),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if has_earlier {
                            let resp = ui.add(
                                egui::Button::new(
                                    RichText::new("Jump to older items ↓")
                                        .size(11.0)
                                        .color(BLUE_DARK)
                                        .family(semibold())
                                        .strong(),
                                )
                                .frame(false),
                            );
                            if resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                self.scroll_to_earlier_requested = true;
                            }
                        } else {
                            ui.label(
                                RichText::new("All items in view")
                                    .size(11.0)
                                    .color(TEXT_MUTED),
                            );
                        }
                    });
                });
            });
    }

    fn render_timeline_row(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        item: &InboxItem,
        compact: bool,
    ) {
        let cat = item.category();
        let thumb = self.thumbnail_for(ctx, item);
        let peer_name = if item.sender.trim().is_empty() {
            self.peer_label().to_string()
        } else {
            item.sender.clone()
        };
        let is_sent = item.direction == "sent";
        let direction_label = if is_sent {
            format!("To {peer_name}")
        } else {
            format!("From {peer_name}")
        };
        let time_short = format_time_short(&item.arrived);

        if compact {
            egui::Frame::new()
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} · {direction_label}", cat.label()))
                                .size(10.5)
                                .color(TEXT_TAG),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(&item.arrived).size(10.5).color(TEXT_MUTED));
                        });
                    });
                    ui.add_space(3.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&item.title)
                                .size(13.0)
                                .color(TEXT_PRIMARY)
                                .family(semibold())
                                .strong(),
                        )
                        .wrap(),
                    );
                    ui.add_space(6.0);
                    self.render_item_actions(ui, ctx, item, cat, false);
                });
            ui.add_space(10.0);
            return;
        }

        // Figma state cards: Waiting (#EFF6FF/#BFDBFE), Connection lost (#FFFBEB/#FCD34D + Retry), Delivered/Received (#FFFFFF)
        let (card_fill, card_border) = if item.is_sending() {
            (BLUE_SOFT_BG, BLUE_SOFT_BORDER)
        } else if item.is_failed() {
            (AMBER_BG, AMBER_BORDER)
        } else if is_sent {
            (BG_SURFACE, BORDER_STRONG)
        } else {
            (BG_SURFACE, BORDER_SUBTLE)
        };

        egui::Frame::new()
            .fill(card_fill)
            .stroke(Stroke::new(1.0_f32, card_border))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                // Top header strip (status + direction + time)
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if is_sent {
                        pill_badge(
                            ui,
                            &direction_label,
                            BLUE_SOFT_BG,
                            BLUE_SOFT_BORDER,
                            BLUE_DARK,
                            None,
                        );
                    } else {
                        pill_badge(
                            ui,
                            &direction_label,
                            BG_PILL,
                            BORDER_SUBTLE,
                            TEXT_PRIMARY,
                            None,
                        );
                    }
                    pill_badge(
                        ui,
                        cat.label(),
                        BG_PILL,
                        BORDER_SUBTLE,
                        TEXT_SECONDARY,
                        None,
                    );
                    let status_label = item.delivery_status_label();
                    if item.is_sending() {
                        pill_badge(
                            ui,
                            status_label,
                            BG_SURFACE,
                            BLUE_SOFT_BORDER,
                            BLUE_DARK,
                            Some(BLUE_ACCENT),
                        );
                    } else if item.is_failed() {
                        pill_badge(
                            ui,
                            status_label,
                            BG_SURFACE,
                            AMBER_BORDER,
                            AMBER_TEXT,
                            Some(AMBER_ACCENT),
                        );
                    } else {
                        pill_badge(
                            ui,
                            status_label,
                            EMERALD_BG,
                            EMERALD_BORDER,
                            EMERALD_TEXT,
                            Some(EMERALD_ACCENT),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{time_short} · {}",
                                if is_sent { "Sent" } else { "Received" }
                            ))
                            .size(10.5)
                            .color(TEXT_TAG),
                        );
                    });
                });

                ui.add_space(10.0);

                // Content block: image preview container (#E5F0FC on left, meta + actions on right) OR type badge + title
                let mut rendered_thumb_actions = false;
                if let Some(tex) = thumb {
                    let compact_actions =
                        !item.is_awaiting_confirmation() && !item.is_sending() && !item.is_failed();
                    rendered_thumb_actions = compact_actions;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        egui::Frame::new()
                            .fill(THUMB_BG)
                            .stroke(Stroke::new(1.0_f32, BORDER_CARD))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(6))
                            .show(ui, |ui| {
                                let sized =
                                    egui::load::SizedTexture::new(tex.id(), tex.size_vec2());
                                let img = egui::Image::new(sized)
                                    .max_size(egui::vec2(212.0, 84.0))
                                    .maintain_aspect_ratio(true)
                                    .corner_radius(CornerRadius::same(8))
                                    .sense(egui::Sense::click());
                                let mut resp = None;
                                ui.allocate_ui_with_layout(
                                    egui::vec2(212.0, 84.0),
                                    egui::Layout::centered_and_justified(egui::Direction::TopDown),
                                    |ui| {
                                        resp = Some(ui.add(img).on_hover_text("Click to preview"));
                                    },
                                );
                                if let Some(resp) = resp {
                                    if resp.hovered() {
                                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if resp.clicked()
                                        && let Some(path) = item.file.as_deref()
                                    {
                                        self.open_preview_modal(ctx, item, path);
                                    }
                                }
                            });
                        ui.vertical(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&item.title)
                                        .size(13.5)
                                        .color(TEXT_PRIMARY)
                                        .family(semibold())
                                        .strong(),
                                )
                                .wrap(),
                            );
                            if let Some(b) = item.size_bytes {
                                let dims = if tex.size()[0] > 0 && tex.size()[1] > 0 {
                                    format!(" · {} × {}", tex.size()[0], tex.size()[1])
                                } else {
                                    String::new()
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "{}{} · {}",
                                        format_bytes(b.max(0) as u64),
                                        dims,
                                        if is_sent {
                                            format!("To {peer_name}")
                                        } else {
                                            format!("From {peer_name}")
                                        },
                                    ))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                                );
                            }
                            if compact_actions {
                                ui.add_space(6.0);
                                self.render_item_actions(ui, ctx, item, cat.clone(), true);
                            }
                        });
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let tag = file_type_tag(&item.title, &item.kind);
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(36.0, 34.0), egui::Sense::hover());
                        ui.painter().rect(
                            rect,
                            CornerRadius::same(8),
                            BG_PILL,
                            Stroke::new(1.0_f32, BORDER_STRONG),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            tag,
                            egui::FontId::proportional(10.0),
                            TEXT_SECONDARY,
                        );
                        ui.vertical(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&item.title)
                                        .size(13.5)
                                        .color(TEXT_PRIMARY)
                                        .family(semibold())
                                        .strong(),
                                )
                                .wrap(),
                            );
                            let size_str = item
                                .size_bytes
                                .map(|b| format!(" · {}", format_bytes(b.max(0) as u64)))
                                .unwrap_or_default();
                            ui.label(
                                RichText::new(format!("{}{}", item.arrived, size_str))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                    });
                }

                // In-flight confirmation / progress or Connection lost + Retry banner
                if item.is_awaiting_confirmation() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!(
                            "Keep this workspace open while {peer_name} confirms receipt."
                        ))
                        .size(12.0)
                        .color(BLUE_DARK),
                    );
                    if let Some(inflight) = self.in_flight_items.get(&item.id) {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spinner();
                            if secondary_button(ui, "Cancel").clicked() {
                                inflight.cancel.store(true, Ordering::Relaxed);
                            }
                        });
                    }
                } else if item.is_sending()
                    && let Some(inflight) = self.in_flight_items.get(&item.id)
                {
                    ui.add_space(8.0);
                    let frac = if inflight.total > 0 {
                        (inflight.transferred as f32 / inflight.total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    ui.horizontal(|ui| {
                        if inflight.total > 0 {
                            ui.add(
                                egui::ProgressBar::new(frac)
                                    .desired_width(200.0)
                                    .show_percentage(),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} / {}",
                                    format_bytes(inflight.transferred),
                                    format_bytes(inflight.total)
                                ))
                                .size(11.5)
                                .color(TEXT_MUTED),
                            );
                        } else {
                            ui.spinner();
                            ui.label(
                                RichText::new(format!("Waiting for {peer_name} confirmation…"))
                                    .size(11.5)
                                    .color(BLUE_DARK),
                            );
                        }
                        if secondary_button(ui, "Cancel").clicked() {
                            inflight.cancel.store(true, Ordering::Relaxed);
                        }
                    });
                } else if item.is_failed() {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let msg = if is_sent && !self.compose_text.trim().is_empty() {
                            "Your note draft is kept below. Retry when the device reconnects."
                        } else {
                            item.receipt_detail
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .unwrap_or("Retry when the device reconnects.")
                        };
                        ui.add(
                            egui::Label::new(RichText::new(msg).size(12.0).color(AMBER_TEXT))
                                .wrap(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if is_sent && primary_button(ui, true, "Retry").clicked() {
                                self.retry_failed_item(ctx, item);
                            }
                        });
                    });
                }

                if !rendered_thumb_actions {
                    ui.add_space(8.0);
                    self.render_item_actions(ui, ctx, item, cat, true);
                }
            });
        ui.add_space(12.0);
    }

    fn render_item_actions(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        item: &InboxItem,
        cat: ItemCategory,
        allow_view_primary: bool,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if item.receipt == "queued" && secondary_button(ui, "Cancel queued send").clicked() {
                let _ = storage::update_inbox_receipt(
                    &self.db,
                    item.id,
                    "failed",
                    Some("Cancelled before sending"),
                );
                if let Ok(items) = storage::list_inbox(&self.db) {
                    self.inbox_items = items;
                }
            }
            if !item.is_sending() {
                let (pinned, saved) = storage::item_flags(&self.db, item.id).unwrap_or_default();
                ui.push_id(item.id, |ui| {
                    ui.menu_button(if pinned { "Pinned · More" } else { "More" }, |ui| {
                        let mut flags = None;
                        if ui.button(if pinned { "Unpin" } else { "Pin" }).clicked() {
                            flags = Some((!pinned, saved, false));
                        }
                        if ui
                            .button(if saved {
                                "Remove from saved"
                            } else {
                                "Save message"
                            })
                            .clicked()
                        {
                            flags = Some((pinned, !saved, false));
                        }
                        if ui.button("Reply in composer").clicked() {
                            self.compose_text = format!(
                                "> {}\n{}",
                                item.title.chars().take(180).collect::<String>(),
                                self.compose_text
                            );
                            ui.close();
                        }
                        if !self.in_flight_items.is_empty() || self.active_transfer.is_some() {
                            ui.label("Forwarding available after transfer.");
                        } else {
                            ui.menu_button("Forward to…", |ui| {
                                for peer in self.peers.clone() {
                                    if ui
                                        .button(format!(
                                            "{} · {}",
                                            peer.name,
                                            &trusted::peer_fingerprint(&peer)[..4]
                                        ))
                                        .clicked()
                                    {
                                        if let Err(e) = storage::save_credential("phone", &peer) {
                                            self.error_banner = e.to_string();
                                            return;
                                        }
                                        self.reload_workspace(ctx);
                                        if self
                                            .peer
                                            .as_ref()
                                            .is_some_and(|p| p.certificate == peer.certificate)
                                        {
                                            if let Some(path) = &item.file {
                                                self.queue_paths(std::slice::from_ref(path));
                                            } else {
                                                self.compose_text = item.title.clone();
                                            }
                                        }
                                        ui.close();
                                    }
                                }
                            });
                        }
                        if ui.button("Remove from this timeline only").clicked() {
                            flags = Some((false, false, true));
                        }
                        if let Some((pin, save, hide)) = flags {
                            match storage::mark_item(&self.db, item.id, pin, save, hide)
                                .and_then(|_| storage::list_inbox(&self.db))
                            {
                                Ok(items) => self.inbox_items = items,
                                Err(err) => self.error_banner = err.to_string(),
                            }
                            ui.close();
                        }
                    })
                });
            }
            if let Some(path) = &item.file {
                if path.exists() {
                    let is_img = matches!(cat, ItemCategory::Screenshot | ItemCategory::Photo);
                    if allow_view_primary && is_img && primary_button(ui, true, "View").clicked() {
                        self.open_preview_modal(ctx, item, path);
                    }
                    let open_clicked = if allow_view_primary && !is_img {
                        primary_button(ui, true, "Open").clicked()
                    } else {
                        secondary_button(ui, "Open").clicked()
                    };
                    if open_clicked && let Err(e) = storage::open_local_file(path) {
                        self.error_banner = e.to_string();
                    }
                    if secondary_button(ui, "Show in folder").clicked()
                        && let Err(e) = storage::reveal_local_file(path)
                    {
                        self.error_banner = e.to_string();
                    }
                } else if !item.is_failed() {
                    ui.label(
                        RichText::new("File moved or removed from local storage.")
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                }
            } else {
                if cat == ItemCategory::Link
                    && let Some(url) = item.link_url()
                    && soft_blue_button(ui, "Open link").clicked()
                    && let Err(e) = storage::open_validated_url(url)
                {
                    self.error_banner = e.to_string();
                }
                let copy_target = CopyFeedbackTarget::Timeline(item.id);
                if secondary_button(ui, "Copy").clicked() {
                    let text = item
                        .link_url()
                        .map(str::to_string)
                        .unwrap_or_else(|| item.title.clone());
                    self.copy_text_with_feedback(ctx, text, copy_target.clone());
                }
                if self.is_copied_recently(&copy_target) {
                    ui.label(
                        RichText::new("Copied")
                            .size(12.0)
                            .color(EMERALD_TEXT)
                            .family(semibold())
                            .strong(),
                    );
                }
            }
        });
    }

    fn render_workspace_composer(&mut self, ctx: &egui::Context) {
        let os_hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let border_color = if os_hovering {
            BLUE_ACCENT
        } else {
            BORDER_CARD
        };

        egui::TopBottomPanel::bottom("workspace_composer")
            .frame(
                egui::Frame::new()
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, border_color))
                    .inner_margin(Margin::symmetric(20, 10)),
            )
            .show(ctx, |ui| {
                let col_w = ui.available_width();
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(col_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            // Staged attachment card (Figma 4:442: #EFF6FF, 1px #BFDBFE, r=12)
                            if !self.staged_files.is_empty() {
                                let total_size: u64 =
                                    self.staged_files.iter().map(|(_, _, s)| *s).sum();
                                egui::Frame::new()
                                    .fill(BLUE_SOFT_BG)
                                    .stroke(Stroke::new(1.0_f32, BLUE_SOFT_BORDER))
                                    .corner_radius(CornerRadius::same(12))
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        if self.staged_files.len() == 1 {
                                            let name = self.staged_files[0].0.clone();
                                            let size = self.staged_files[0].2;
                                            let tag = file_type_tag(&name, "file");
                                            let mut remove_clicked = false;
                                            ui.horizontal(|ui| {
                                                let (rect, _) = ui.allocate_exact_size(
                                                    egui::vec2(38.0, 34.0),
                                                    egui::Sense::hover(),
                                                );
                                                ui.painter().rect(
                                                    rect,
                                                    CornerRadius::same(8),
                                                    BG_SURFACE,
                                                    Stroke::new(1.0_f32, BLUE_SOFT_BORDER),
                                                    egui::StrokeKind::Inside,
                                                );
                                                ui.painter().text(
                                                    rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    tag,
                                                    egui::FontId::proportional(10.0),
                                                    BLUE_DARK,
                                                );
                                                ui.vertical(|ui| {
                                                    ui.label(
                                                        RichText::new(name)
                                                            .size(12.5)
                                                            .color(TEXT_PRIMARY)
                                                            .family(semibold())
                                                            .strong(),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "Staged · {}",
                                                            format_bytes(size)
                                                        ))
                                                        .size(11.0)
                                                        .color(BLUE_DARK),
                                                    );
                                                });
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if secondary_button(ui, "Remove").clicked()
                                                        {
                                                            remove_clicked = true;
                                                        }
                                                    },
                                                );
                                            });
                                            if remove_clicked {
                                                self.staged_files.clear();
                                                if !self.compose_text.trim().is_empty() {
                                                    self.attachment_removed_hint = true;
                                                }
                                            }
                                        } else {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Staged: {} files ({})",
                                                        self.staged_files.len(),
                                                        format_bytes(total_size)
                                                    ))
                                                    .size(12.5)
                                                    .color(BLUE_DARK)
                                                    .family(semibold())
                                                    .strong(),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if secondary_button(ui, "Clear").clicked() {
                                                            self.staged_files.clear();
                                                            if !self.compose_text.trim().is_empty()
                                                            {
                                                                self.attachment_removed_hint = true;
                                                            }
                                                        }
                                                    },
                                                );
                                            });
                                            ui.add_space(4.0);
                                            let mut remove_idx = None;
                                            egui::ScrollArea::vertical()
                                                .id_salt("staged_files")
                                                .max_height(72.0)
                                                .show(ui, |ui| {
                                                    for (idx, (name, _, size)) in
                                                        self.staged_files.iter().enumerate()
                                                    {
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "{name} ({})",
                                                                    format_bytes(*size)
                                                                ))
                                                                .size(11.5)
                                                                .color(TEXT_PRIMARY),
                                                            );
                                                            if secondary_button(ui, "Remove")
                                                                .clicked()
                                                            {
                                                                remove_idx = Some(idx);
                                                            }
                                                        });
                                                    }
                                                });
                                            if let Some(idx) = remove_idx {
                                                self.staged_files.remove(idx);
                                                if self.staged_files.is_empty()
                                                    && !self.compose_text.trim().is_empty()
                                                {
                                                    self.attachment_removed_hint = true;
                                                }
                                            }
                                        }
                                    });
                                ui.add_space(8.0);
                            }

                            // Draft / feedback banner (4:575 / 4:577 / Clipboard submitted)
                            if self.pending_note_inbox_id.is_some() {
                                ui.label(
                                    RichText::new("Draft kept until receiver confirmation")
                                        .size(11.5)
                                        .color(BLUE_DARK)
                                        .family(semibold())
                                        .strong(),
                                );
                                ui.add_space(4.0);
                            } else if self.attachment_removed_hint
                                && !self.compose_text.trim().is_empty()
                            {
                                ui.label(
                                    RichText::new("Attachment removed · Your note is still here")
                                        .size(11.5)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(4.0);
                            } else if self
                                .clipboard_submitted_at
                                .is_some_and(|t| t.elapsed() < Duration::from_secs(4))
                            {
                                pill_badge(
                                    ui,
                                    "Clipboard submitted",
                                    EMERALD_BG,
                                    EMERALD_BORDER,
                                    EMERALD_TEXT,
                                    Some(EMERALD_ACCENT),
                                );
                                ui.add_space(6.0);
                            }

                            // Figma Drop files here bar (33px tall, #EFF6FF -> #D9E8FF on hover, 1px #2563EB, r=8)
                            let (drop_rect, drop_resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 33.0),
                                egui::Sense::click(),
                            );
                            let drop_bg = if os_hovering || drop_resp.hovered() {
                                DROP_HOVER_BG
                            } else {
                                BLUE_SOFT_BG
                            };
                            if drop_resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            ui.painter().rect_filled(drop_rect, 8, drop_bg);
                            let mut edge = vec![
                                drop_rect.left_top(),
                                drop_rect.right_top(),
                                drop_rect.right_bottom(),
                                drop_rect.left_bottom(),
                            ];
                            edge.push(edge[0]);
                            ui.painter().extend(egui::Shape::dashed_line(
                                &edge,
                                Stroke::new(
                                    if drop_resp.has_focus() {
                                        2.0_f32
                                    } else {
                                        1.0_f32
                                    },
                                    BLUE_ACCENT,
                                ),
                                5.,
                                4.,
                            ));
                            ui.painter().text(
                                drop_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "Drop files here   Photos, documents, and other files",
                                egui::FontId::proportional(12.),
                                TEXT_SECONDARY,
                            );
                            if drop_resp.clicked()
                                && let Some(files) = rfd::FileDialog::new().pick_files()
                            {
                                self.queue_paths(&files);
                            }

                            ui.add_space(8.0);

                            // Figma Note and Send row: Attach files | Folder | Send clipboard | Input (Ctrl+V) | Send ↵
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if button_with_colors(
                                    ui,
                                    true,
                                    "Attach files",
                                    12.0,
                                    false,
                                    BG_PILL,
                                    BORDER_SUBTLE,
                                    Stroke::NONE,
                                    TEXT_PRIMARY,
                                    6,
                                    egui::vec2(0.0, 34.0),
                                )
                                .clicked()
                                    && let Some(files) = rfd::FileDialog::new().pick_files()
                                {
                                    self.queue_paths(&files);
                                }
                                if button_with_colors(
                                    ui,
                                    true,
                                    "Folder…",
                                    12.0,
                                    false,
                                    BG_PILL,
                                    BORDER_SUBTLE,
                                    Stroke::NONE,
                                    TEXT_PRIMARY,
                                    6,
                                    egui::vec2(0.0, 34.0),
                                )
                                .clicked()
                                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                                {
                                    self.queue_paths(&[folder]);
                                }
                                if soft_blue_button(ui, "Send clipboard").clicked() {
                                    self.open_clipboard_modal();
                                }

                                let input_w = (ui.available_width() - 96.0).max(90.0);
                                let input_frame = egui::Frame::new()
                                    .fill(BG_WORKSPACE)
                                    .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                                    .corner_radius(CornerRadius::same(12))
                                    .inner_margin(Margin::symmetric(10, 7));
                                input_frame.show(ui, |ui| {
                                    ui.add_sized(
                                        [input_w - 22.0, 22.0],
                                        egui::TextEdit::multiline(&mut self.compose_text)
                                            .desired_width(input_w - 22.0)
                                            .frame(false)
                                            .hint_text("Write a note or paste a link · Ctrl+V")
                                            .desired_rows(1),
                                    );
                                });
                                let has_text = !self.compose_text.trim().is_empty();
                                let has_files = !self.staged_files.is_empty();
                                let send_enabled = self.peer.is_some()
                                    && (has_files
                                        || (has_text && self.pending_note_inbox_id.is_none()));
                                let enter_submit = send_enabled
                                    && ctx.input(|i| {
                                        i.modifiers.ctrl && i.key_pressed(egui::Key::Enter)
                                    });
                                if primary_button(ui, send_enabled, "Send ↵").clicked()
                                    || enter_submit
                                {
                                    if has_files {
                                        self.send_staged_files(ctx);
                                    }
                                    if has_text && self.pending_note_inbox_id.is_none() {
                                        let text = self.compose_text.trim().to_string();
                                        if !text.is_empty() {
                                            self.pending_note_inbox_id = self.send_share_item(
                                                ctx,
                                                Share::Text { text },
                                                None,
                                            );
                                        }
                                    }
                                }
                            });
                            if self.peer.is_none() {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("Pair a device under Devices to send.")
                                        .size(11.5)
                                        .color(TEXT_MUTED),
                                );
                            }
                        },
                    );
                });
            });
    }

    fn render_clipboard_modal(&mut self, ctx: &egui::Context) {
        let Some(draft) = self.clipboard_modal.clone() else {
            return;
        };
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut submit = false;
        let screen = ctx.viewport_rect();

        egui::Area::new(egui::Id::new("clipboard_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(110));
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
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(18)),
            )
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new("Send clipboard")
                        .size(16.0)
                        .color(TEXT_PRIMARY)
                        .family(semibold())
                        .strong(),
                );
                ui.add_space(4.0);
                let subtitle = match &draft {
                    ClipboardModalDraft::Text(_) => format!(
                        "Review the current Windows clipboard text before sending to {}.",
                        self.peer_label()
                    ),
                    ClipboardModalDraft::Image { .. } => format!(
                        "Review the current Windows clipboard image before sending to {}.",
                        self.peer_label()
                    ),
                };
                ui.label(RichText::new(subtitle).size(12.0).color(TEXT_MUTED));
                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(BG_WORKSPACE)
                    .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match &draft {
                            ClipboardModalDraft::Text(preview_text) => {
                                egui::ScrollArea::vertical()
                                    .id_salt("clip_modal_scroll")
                                    .max_height(160.0)
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(preview_text)
                                                    .size(12.5)
                                                    .color(TEXT_PRIMARY),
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
                                    .size(12.5)
                                    .color(TEXT_PRIMARY),
                                );
                            }
                        }
                    });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(ui, true, "Send clipboard").clicked() {
                            submit = true;
                        }
                        if secondary_button(ui, "Cancel").clicked() {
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

    fn render_preview_modal(&mut self, ctx: &egui::Context) {
        let Some(modal) = &self.preview_modal else {
            return;
        };

        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let screen = ctx.viewport_rect();

        egui::Area::new(egui::Id::new("preview_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(120));
                if resp.clicked() {
                    close = true;
                }
            });

        let title = modal.title.clone();
        let path = modal.path.clone();
        let size_str = modal
            .size_bytes
            .map(|b| format!(" · {}", format_bytes(b.max(0) as u64)))
            .unwrap_or_default();
        let meta = format!("{}{}", modal.arrived, size_str);
        let tex_info = modal.texture.as_ref().map(|t| (t.id(), t.size_vec2()));

        egui::Window::new("Image preview")
            .id(egui::Id::new("preview_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .frame(
                egui::Frame::new()
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                let max_w = (screen.width() * 0.78).clamp(320.0, 760.0);
                let max_h = (screen.height() * 0.62).clamp(200.0, 520.0);
                ui.set_max_width(max_w);

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(&title)
                                .size(15.0)
                                .color(TEXT_PRIMARY)
                                .family(semibold())
                                .strong(),
                        );
                        ui.label(RichText::new(&meta).size(11.5).color(TEXT_MUTED));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, "Close").clicked() {
                            close = true;
                        }
                    });
                });

                ui.add_space(10.0);

                if let Some((tex_id, orig)) = tex_info {
                    let scale = (max_w / orig.x.max(1.0))
                        .min(max_h / orig.y.max(1.0))
                        .min(1.0);
                    let display_size = orig * scale;
                    ui.centered_and_justified(|ui| {
                        ui.add(
                            egui::Image::new((tex_id, display_size))
                                .corner_radius(CornerRadius::same(8)),
                        );
                    });
                } else {
                    ui.label(
                        RichText::new("Preview unavailable for this file.")
                            .size(13.0)
                            .color(TEXT_MUTED),
                    );
                }

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if path.exists() {
                        if primary_button(ui, true, "Open in system app").clicked()
                            && let Err(e) = storage::open_local_file(&path)
                        {
                            self.error_banner = e.to_string();
                        }
                        if secondary_button(ui, "Show in folder").clicked()
                            && let Err(e) = storage::reveal_local_file(&path)
                        {
                            self.error_banner = e.to_string();
                        }
                    } else {
                        ui.label(
                            RichText::new("File moved or removed from local storage.")
                                .size(12.0)
                                .color(TEXT_MUTED),
                        );
                    }
                });
            });

        if close {
            self.preview_modal = None;
        }
    }

    fn render_files(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let peer_name = self.peer_label().to_string();
        let badge = self.status_badge();
        let is_online = self.peer.is_some()
            && self
                .last_seen
                .is_some_and(|s| s.elapsed() < Duration::from_secs(45));

        // Top white header (61px) with centered Figma sub-tabs + right Connected badge
        egui::Frame::new()
            .fill(BG_SURFACE)
            .inner_margin(Margin::symmetric(20, 12))
            .show(ui, |ui| {
                ui.set_min_height(37.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Files")
                            .size(17.0)
                            .color(TEXT_PRIMARY)
                            .family(semibold())
                            .strong(),
                    );
                    ui.add_space(((ui.available_width() - 350.) * 0.46).max(8.));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (sub, label) in [
                            (FilesSubTab::SharedFromPeer, "Shared"),
                            (FilesSubTab::FolderSync, "Folder sync"),
                            (FilesSubTab::Downloads, "Downloads"),
                        ] {
                            let active = self.files_tab == sub;
                            let (fill, hover_fill, stroke, color) = if active {
                                (
                                    BLUE_SOFT_BG,
                                    DROP_HOVER_BG,
                                    Stroke::new(1.0_f32, BLUE_SOFT_BORDER),
                                    BLUE_ACCENT,
                                )
                            } else {
                                (BG_PILL, BORDER_SUBTLE, Stroke::NONE, TEXT_SECONDARY)
                            };
                            if button_with_colors(
                                ui,
                                true,
                                label,
                                12.5,
                                active,
                                fill,
                                hover_fill,
                                stroke,
                                color,
                                10,
                                egui::vec2(0.0, 30.0),
                            )
                            .clicked()
                            {
                                self.files_tab = sub;
                                if sub == FilesSubTab::SharedFromPeer {
                                    self.maybe_fetch_phone_roots(ctx);
                                }
                            }
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let status_text = if self.peer.is_none() {
                            "Not paired".to_string()
                        } else if is_online {
                            format!("Connected to {peer_name}")
                        } else {
                            format!("{peer_name} · Offline")
                        };
                        pill_badge(
                            ui,
                            &status_text,
                            badge.bg,
                            badge.border,
                            badge.text_color,
                            Some(badge.dot),
                        );
                    });
                });
            });
        draw_bottom_border(ui);

        if let Some((detail, at)) = self.copied_to_pc_toast.clone()
            && at.elapsed() < Duration::from_secs(5)
        {
            egui::Frame::new()
                .fill(BG_WORKSPACE)
                .inner_margin(Margin::symmetric(20, 8))
                .show(ui, |ui| {
                    pill_badge(
                        ui,
                        &format!("Copied to PC · {detail}"),
                        EMERALD_BG,
                        EMERALD_BORDER,
                        EMERALD_TEXT,
                        Some(EMERALD_ACCENT),
                    );
                });
        }

        if !self.error_banner.is_empty() {
            egui::Frame::new()
                .fill(BG_WORKSPACE)
                .inner_margin(Margin::symmetric(18, 8))
                .show(ui, |ui| {
                    self.render_error_banner(ui);
                });
        }

        match self.files_tab {
            FilesSubTab::SharedFromPeer => self.render_shared_from_peer(ui, ctx),
            FilesSubTab::FolderSync => self.render_folder_sync(ui),
            FilesSubTab::Downloads => self.render_downloads(ui, ctx),
        }
    }

    fn render_shared_from_peer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.peer.is_none() {
            egui::Frame::new()
                .fill(BG_WORKSPACE)
                .inner_margin(Margin::same(18))
                .show(ui, |ui| {
                    card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new("Pair your phone under Devices to browse folders you grant on Android.")
                                .size(13.5)
                                .color(TEXT_MUTED),
                        );
                    });
                });
            return;
        }

        let peer_name = self.peer_label().to_string();
        let avail_h = ui.available_height();
        let avail_w = ui.available_width();
        let left_w = 240.0_f32.min((avail_w * 0.38).max(180.0));
        let right_w = (avail_w - left_w).max(200.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;

            // Left column (~240px, #F8FAFC)
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::new()
                        .fill(BG_WORKSPACE)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_min_height(avail_h - 28.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("Folders on {peer_name}"))
                                            .size(13.0)
                                            .color(TEXT_PRIMARY)
                                            .family(semibold()).strong(),
                                    )
                                    .truncate(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.add_enabled(self.last_seen.is_some_and(|t|t.elapsed()<Duration::from_secs(45)),egui::Button::new("Refresh")).clicked()
                                            && let Some(peer) = self.peer.clone()
                                        {
                                            self.phone_browse_loading = true;
                                            self.phone_browse_error.clear();
                                            net::spawn_list_roots(
                                                &self.runtime,
                                                peer,
                                                self.effective_hint_ip(),
                                                self.events(ctx),
                                            );
                                        }
                                    },
                                );
                            });
                            ui.add_space(10.0);

                            egui::ScrollArea::vertical()
                                .id_salt("phone_roots_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if self.phone_roots.is_empty() {
                                        ui.label(
                                            RichText::new("No granted folders visible yet. On Android, open Files and tap Choose local folder, then click Refresh.")
                                                .size(12.0)
                                                .color(TEXT_MUTED),
                                        );
                                    } else {
                                        for root in self.phone_roots.clone() {
                                            if self.file_favs_only && !crate::roots::is_favorite_root(&self.db, &root.id) {
                                                continue;
                                            }
                                            let selected = self
                                                .phone_current_root
                                                .as_ref()
                                                .is_some_and(|r| r.id == root.id);
                                            let (fill, stroke, color) = if selected {
                                                (
                                                    BLUE_SOFT_BG,
                                                    Stroke::new(1.0_f32, BLUE_SOFT_BORDER),
                                                    BLUE_ACCENT,
                                                )
                                            } else {
                                                (BG_SURFACE, Stroke::new(1.0_f32, BORDER_SUBTLE), TEXT_PRIMARY)
                                            };
                                            let is_fav = crate::roots::is_favorite_root(&self.db, &root.id);
                                            let badge_txt = if root.writable { " · R/W" } else { "" };
                                            let title_str = format!("{}{}{}", if is_fav { "★ " } else { "" }, root.name, badge_txt);
                                            let text = if selected {
                                                RichText::new(title_str)
                                                    .size(13.0)
                                                    .color(color)
                                                    .family(semibold()).strong()
                                            } else {
                                                RichText::new(title_str).size(13.0).color(color)
                                            };
                                            ui.horizontal(|ui| {
                                                let btn = egui::Button::new(text)
                                                    .min_size(egui::vec2((ui.available_width() - 32.0).max(80.0), 34.0))
                                                    .fill(fill)
                                                    .stroke(stroke)
                                                    .corner_radius(CornerRadius::same(8));
                                                if ui.add(btn).clicked()
                                                    && let Some(peer) = self.peer.clone()
                                                {
                                                    self.phone_current_root = Some(root.clone());
                                                    self.phone_breadcrumbs.clear();
                                                    self.phone_browse_loading = true;
                                                    self.phone_browse_error.clear();
                                                    net::spawn_list_folder(
                                                        &self.runtime,
                                                        peer,
                                                        self.effective_hint_ip(),
                                                        root.id.clone(),
                                                        None,
                                                        self.events(ctx),
                                                    );
                                                }
                                                if secondary_button(ui, if is_fav { "★" } else { "☆" }).clicked() {
                                                    let _ = crate::roots::toggle_favorite_root(&self.db, &root.id);
                                                }
                                            });
                                            ui.add_space(4.0);
                                        }
                                    }
                                    ui.add_space(12.0);
                                    ui.separator();
                                    ui.add_space(8.0);
                                    ui.collapsing(format!("PC folders shared with {peer_name}"),|ui|{
                                        if secondary_button(ui,"+ Share PC folder…").clicked()
                                            && let Some(path)=rfd::FileDialog::new().pick_folder()
                                            && let Err(e)=crate::roots::grant(&self.db,&path){self.error_banner=e.to_string();}
                                        match crate::roots::roots(&self.db){
                                            Ok(roots)=>for mut root in roots{
                                                ui.vertical(|ui|{
                                                    ui.label(
                                                        RichText::new(crate::roots::resolve(&self.db,&root.id,None).map(|p|p.display().to_string()).unwrap_or(root.name.clone()))
                                                            .size(11.5)
                                                            .color(TEXT_PRIMARY),
                                                    );
                                                    ui.horizontal(|ui|{
                                                        if ui.checkbox(&mut root.writable, "Writable").changed() {
                                                            let _ = crate::roots::set_writable(&self.db, &root.id, root.writable);
                                                        }
                                                        if secondary_button(ui,"Revoke").clicked() && let Err(e)=crate::roots::revoke(&self.db,&root.id){self.error_banner=e.to_string();}
                                                    });
                                                });
                                            }
                                            Err(e)=>self.error_banner=e.to_string()
                                        }
                                    });
                                });
                        });
                    let r = ui.min_rect();
                    ui.painter().vline(
                        r.right(),
                        r.y_range(),
                        Stroke::new(1.0_f32, BORDER_SUBTLE),
                    );
                },
            );

            // Right column (#FFFFFF)
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::new()
                        .fill(BG_SURFACE)
                        .inner_margin(Margin::same(16))
                        .show(ui, |ui| {
                            ui.set_min_size(egui::vec2(right_w - 32.0, avail_h - 32.0));

                            if !self.phone_browse_error.is_empty() {
                                egui::Frame::new()
                                    .fill(RED_BG)
                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(254, 202, 202)))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(10, 7))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new(&self.phone_browse_error)
                                                .size(12.5)
                                                .color(RED_TEXT),
                                        );
                                    });
                                ui.add_space(8.0);
                            }

                            if let Some(root) = self.phone_current_root.clone() {
                                // Breadcrumbs bar
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if secondary_button(ui, &root.name).clicked()
                                        && let Some(peer) = self.peer.clone()
                                    {
                                        self.phone_breadcrumbs.clear();
                                        self.phone_browse_loading = true;
                                        net::spawn_list_folder(
                                            &self.runtime,
                                            peer,
                                            self.effective_hint_ip(),
                                            root.id.clone(),
                                            None,
                                            self.events(ctx),
                                        );
                                    }
                                    for (idx, (fid, fname)) in
                                        self.phone_breadcrumbs.clone().into_iter().enumerate()
                                    {
                                        ui.label(RichText::new(">").color(TEXT_MUTED));
                                        if secondary_button(ui, &fname).clicked()
                                            && let Some(peer) = self.peer.clone()
                                        {
                                            self.phone_breadcrumbs.truncate(idx + 1);
                                            self.phone_browse_loading = true;
                                            net::spawn_list_folder(
                                                &self.runtime,
                                                peer,
                                                self.effective_hint_ip(),
                                                root.id.clone(),
                                                Some(fid),
                                                self.events(ctx),
                                            );
                                        }
                                    }
                                    if self.phone_browse_loading {
                                        ui.spinner();
                                        ui.label(
                                            RichText::new("Contacting phone…")
                                                .size(12.0)
                                                .color(TEXT_MUTED),
                                        );
                                    }
                                });

                                if let Some(active) = &self.active_transfer {
                                    ui.add_space(6.0);
                                    egui::Frame::new()
                                        .fill(BLUE_SOFT_BG)
                                        .stroke(Stroke::new(1.0_f32, BLUE_SOFT_BORDER))
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::symmetric(10, 6))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let frac = if active.total > 0 {
                                                    (active.transferred as f32 / active.total as f32).clamp(0.0, 1.0)
                                                } else {
                                                    0.0
                                                };
                                                let speed = self
                                                    .active_transfer_started_at
                                                    .map(|t| t.elapsed().as_secs_f64().max(0.1))
                                                    .map(|secs| format!("{}/s", format_bytes((active.transferred as f64 / secs) as u64)))
                                                    .unwrap_or_default();
                                                ui.label(RichText::new(format!("{} · {} {}", active.label, format_bytes(active.transferred), speed)).size(12.0).color(BLUE_DARK));
                                                ui.add(egui::ProgressBar::new(frac).desired_width(140.0).show_percentage());
                                                if secondary_button(ui, "Pause").clicked() || secondary_button(ui, "Cancel").clicked() {
                                                    active.cancel.store(true, Ordering::Relaxed);
                                                }
                                            });
                                        });
                                } else if let Some((prid, pentry, pfolder)) = self.paused_pull.clone() {
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(format!("Paused: {}", pentry.name)).size(12.0).color(AMBER_TEXT));
                                        if soft_blue_button(ui, "Resume").clicked() && let Some(peer) = self.peer.clone() {
                                            let (id, cancel) = net::spawn_pull_file(
                                                &self.runtime,
                                                peer,
                                                self.effective_hint_ip(),
                                                prid,
                                                pentry.id.clone(),
                                                pentry.name.clone(),
                                                pfolder,
                                                self.root.clone(),
                                                self.events(ctx),
                                            );
                                            self.active_transfer_started_at = Some(Instant::now());
                                            self.active_transfer = Some(ActiveTransfer {
                                                id,
                                                label: format!("Copying {}", pentry.name),
                                                transferred: 0,
                                                total: pentry.size,
                                                cancel,
                                            });
                                        }
                                        if secondary_button(ui, "Discard").clicked() {
                                            self.paused_pull = None;
                                        }
                                    });
                                }

                                ui.add_space(8.0);
                                ui.separator();
                                ui.add_space(6.0);

                                if let Some(listing) = self.phone_listing.clone() {
                                    let root_writable = root.writable && self.peer_features.as_ref().is_some_and(|f| f.browse_write);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.file_search)
                                                .hint_text("Search folder…")
                                                .desired_width(140.0),
                                        );
                                        for (flt, lbl) in [
                                            (FileBrowseFilter::All, "All"),
                                            (FileBrowseFilter::Folders, "Folders"),
                                            (FileBrowseFilter::Images, "Images"),
                                            (FileBrowseFilter::Docs, "Docs"),
                                            (FileBrowseFilter::Videos, "Videos"),
                                        ] {
                                            if filter_pill(ui, self.file_filter == flt, lbl).clicked() {
                                                self.file_filter = flt;
                                            }
                                        }
                                        for (srt, lbl) in [(FileSort::Name, "Name"), (FileSort::Size, "Size"), (FileSort::Date, "Date")] {
                                            if filter_pill(ui, self.file_sort == srt, lbl).clicked() {
                                                if self.file_sort == srt {
                                                    self.file_sort_desc = !self.file_sort_desc;
                                                } else {
                                                    self.file_sort = srt;
                                                    self.file_sort_desc = false;
                                                }
                                            }
                                        }
                                        if secondary_button(ui, if self.file_grid { "List" } else { "Grid" }).clicked() {
                                            self.file_grid = !self.file_grid;
                                        }
                                        if filter_pill(ui, self.file_favs_only, "★").clicked() {
                                            self.file_favs_only = !self.file_favs_only;
                                        }
                                        if let (Some(free), Some(total)) = (listing.free_bytes, listing.total_bytes) {
                                            ui.label(
                                                RichText::new(format!("{} free / {}", format_bytes(free), format_bytes(total)))
                                                    .size(11.5)
                                                    .color(TEXT_MUTED),
                                            );
                                        }
                                    });
                                    ui.add_space(6.0);

                                    if root_writable {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            ui.add(
                                                egui::TextEdit::singleline(&mut self.new_folder_name)
                                                    .hint_text("New folder name")
                                                    .desired_width(140.0),
                                            );
                                            if secondary_button(ui, "Create folder").clicked()
                                                && !self.new_folder_name.trim().is_empty()
                                                && let Some(peer) = self.peer.clone()
                                            {
                                                let name = self.new_folder_name.trim().to_string();
                                                self.new_folder_name.clear();
                                                let fid = self.phone_breadcrumbs.last().map(|(id, _)| id.clone());
                                                net::spawn_remote_file_op(
                                                    &self.runtime,
                                                    peer,
                                                    self.effective_hint_ip(),
                                                    Share::CreateFolder {
                                                        root_id: root.id.clone(),
                                                        folder_id: fid.clone(),
                                                        name,
                                                    },
                                                    Some((root.id.clone(), fid)),
                                                    self.events(ctx),
                                                );
                                            }
                                            if soft_blue_button(ui, "Upload files…").clicked()
                                                && let Some(picked) = rfd::FileDialog::new().pick_files()
                                                && let Some(peer) = self.peer.clone()
                                            {
                                                let fid = self.phone_breadcrumbs.last().map(|(id, _)| id.clone());
                                                let files: Vec<(String, PathBuf)> = picked
                                                    .iter()
                                                    .filter(|p| p.is_file())
                                                    .filter_map(|p| {
                                                        p.file_name().and_then(|n| n.to_str()).map(|n| (n.to_string(), p.clone()))
                                                    })
                                                    .collect();
                                                if !files.is_empty() {
                                                    let (id, cancel) = net::spawn_upload_to_root(
                                                        &self.runtime,
                                                        peer,
                                                        self.effective_hint_ip(),
                                                        root.id.clone(),
                                                        fid,
                                                        files,
                                                        self.events(ctx),
                                                    );
                                                    self.active_transfer_started_at = Some(Instant::now());
                                                    self.active_transfer = Some(ActiveTransfer {
                                                        id,
                                                        label: "Uploading to phone…".into(),
                                                        transferred: 0,
                                                        total: 0,
                                                        cancel,
                                                    });
                                                }
                                            }
                                            if let Some((clip_rid, clip_entry)) = self.file_clipboard.clone()
                                                && clip_rid == root.id
                                                && soft_blue_button(ui, &format!("Move '{}' here", clip_entry.name)).clicked()
                                                && let Some(peer) = self.peer.clone()
                                            {
                                                let fid = self.phone_breadcrumbs.last().map(|(id, _)| id.clone());
                                                self.file_clipboard = None;
                                                net::spawn_remote_file_op(
                                                    &self.runtime,
                                                    peer,
                                                    self.effective_hint_ip(),
                                                    Share::MoveEntry {
                                                        root_id: root.id.clone(),
                                                        entry_id: clip_entry.id,
                                                        target_folder_id: fid.clone(),
                                                    },
                                                    Some((root.id.clone(), fid)),
                                                    self.events(ctx),
                                                );
                                            }
                                        });
                                        ui.add_space(6.0);
                                    }

                                    let mut entries: Vec<_> = listing
                                        .entries
                                        .into_iter()
                                        .filter(|e| {
                                            if !self.file_search.trim().is_empty()
                                                && !e.name.to_ascii_lowercase().contains(&self.file_search.trim().to_ascii_lowercase())
                                            {
                                                return false;
                                            }
                                            let ext = Path::new(&e.name).extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
                                            match self.file_filter {
                                                FileBrowseFilter::All => true,
                                                FileBrowseFilter::Folders => e.is_dir,
                                                FileBrowseFilter::Images => !e.is_dir && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "heic" | "bmp"),
                                                FileBrowseFilter::Docs => !e.is_dir && matches!(ext.as_str(), "pdf" | "doc" | "docx" | "txt" | "md" | "xlsx" | "pptx" | "csv"),
                                                FileBrowseFilter::Videos => !e.is_dir && matches!(ext.as_str(), "mp4" | "mkv" | "mov" | "webm" | "avi"),
                                            }
                                        })
                                        .collect();

                                    entries.sort_by(|a, b| {
                                        let cmp = b.is_dir.cmp(&a.is_dir).then_with(|| match self.file_sort {
                                            FileSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                                            FileSort::Size => a.size.cmp(&b.size),
                                            FileSort::Date => a.modified_ms.unwrap_or(0).cmp(&b.modified_ms.unwrap_or(0)),
                                        });
                                        if self.file_sort_desc { cmp.reverse() } else { cmp }
                                    });

                                    if !self.selected_file_ids.is_empty() {
                                        let sel_entries: Vec<_> = entries.iter().filter(|e| self.selected_file_ids.contains(&e.id)).cloned().collect();
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(RichText::new(format!("{} selected", sel_entries.len())).size(12.0).color(BLUE_DARK));
                                            if secondary_button(ui, "Clear").clicked() {
                                                self.selected_file_ids.clear();
                                            }
                                            if root_writable && secondary_button(ui, "Delete selected…").clicked() && !sel_entries.is_empty() {
                                                self.delete_entry_modal = Some((root.id.clone(), sel_entries.clone()));
                                            }
                                            if let Some(first_file) = sel_entries.iter().find(|e| !e.is_dir)
                                                && soft_blue_button(ui, "Copy selected to PC").clicked()
                                                && let Some(peer) = self.peer.clone()
                                            {
                                                let (id, cancel) = net::spawn_pull_file(
                                                    &self.runtime,
                                                    peer,
                                                    self.effective_hint_ip(),
                                                    root.id.clone(),
                                                    first_file.id.clone(),
                                                    first_file.name.clone(),
                                                    None,
                                                    self.root.clone(),
                                                    self.events(ctx),
                                                );
                                                self.paused_pull = Some((root.id.clone(), first_file.clone(), None));
                                                self.active_transfer_started_at = Some(Instant::now());
                                                self.active_transfer = Some(ActiveTransfer {
                                                    id,
                                                    label: format!("Copying {}", first_file.name),
                                                    transferred: 0,
                                                    total: first_file.size,
                                                    cancel,
                                                });
                                            }
                                        });
                                        ui.add_space(6.0);
                                    }

                                    egui::ScrollArea::vertical()
                                        .id_salt("phone_listing_scroll")
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            if entries.is_empty() {
                                                ui.label(
                                                    RichText::new("No matching files in this folder.")
                                                        .size(13.0)
                                                        .color(TEXT_MUTED),
                                                );
                                                return;
                                            }
                                            for entry in entries {
                                                egui::Frame::new()
                                                    .fill(BG_WORKSPACE)
                                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                                    .corner_radius(CornerRadius::same(8))
                                                    .inner_margin(Margin::symmetric(12, 8))
                                                    .show(ui, |ui| {
                                                        ui.set_width(ui.available_width());
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 8.0;
                                                            let mut checked = self.selected_file_ids.contains(&entry.id);
                                                            if ui.checkbox(&mut checked, "").changed() {
                                                                if checked {
                                                                    self.selected_file_ids.insert(entry.id.clone());
                                                                } else {
                                                                    self.selected_file_ids.remove(&entry.id);
                                                                }
                                                            }
                                                            if entry.is_dir {
                                                                pill_badge(
                                                                    ui,
                                                                    "Folder",
                                                                    BLUE_SOFT_BG,
                                                                    BLUE_SOFT_BORDER,
                                                                    BLUE_DARK,
                                                                    None,
                                                                );
                                                            } else {
                                                                pill_badge(
                                                                    ui,
                                                                    file_type_tag(&entry.name, "file"),
                                                                    BG_PILL,
                                                                    BORDER_SUBTLE,
                                                                    TEXT_MUTED,
                                                                    None,
                                                                );
                                                            }
                                                            ui.label(
                                                                RichText::new(&entry.name)
                                                                    .size(13.0)
                                                                    .color(TEXT_PRIMARY)
                                                                    .family(semibold()).strong(),
                                                            );
                                                            if !entry.is_dir {
                                                                ui.label(
                                                                    RichText::new(format!(
                                                                        "· {}",
                                                                        format_bytes(entry.size)
                                                                    ))
                                                                    .size(12.0)
                                                                    .color(TEXT_MUTED),
                                                                );
                                                            }
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    if root_writable {
                                                                        if secondary_button(ui, "Delete").clicked() {
                                                                            self.delete_entry_modal = Some((root.id.clone(), vec![entry.clone()]));
                                                                        }
                                                                        if secondary_button(ui, "Rename").clicked() {
                                                                            self.rename_entry_modal = Some((root.id.clone(), entry.clone(), entry.name.clone()));
                                                                        }
                                                                        if secondary_button(ui, "Move").clicked() {
                                                                            self.file_clipboard = Some((root.id.clone(), entry.clone()));
                                                                        }
                                                                    }
                                                                    if secondary_button(ui, "Info").clicked() {
                                                                        self.props_entry_modal = Some(entry.clone());
                                                                    }
                                                                    if entry.is_dir {
                                                                        if secondary_button(
                                                                            ui, "Open",
                                                                        )
                                                                        .clicked()
                                                                            && let Some(peer) =
                                                                                self.peer.clone()
                                                                        {
                                                                            self.phone_breadcrumbs
                                                                                .push((
                                                                                    entry
                                                                                        .id
                                                                                        .clone(),
                                                                                    entry
                                                                                        .name
                                                                                        .clone(),
                                                                                ));
                                                                            self.phone_browse_loading =
                                                                                true;
                                                                            net::spawn_list_folder(
                                                                                &self.runtime,
                                                                                peer,
                                                                                self.effective_hint_ip(),
                                                                                root.id.clone(),
                                                                                Some(
                                                                                    entry
                                                                                        .id
                                                                                        .clone(),
                                                                                ),
                                                                                self.events(ctx),
                                                                            );
                                                                        }
                                                                    } else {
                                                                        if secondary_button(
                                                                            ui,
                                                                            "Save to folder…",
                                                                        )
                                                                        .clicked()
                                                                            && let Some(folder) =
                                                                                rfd::FileDialog::new()
                                                                                    .pick_folder()
                                                                            && let Some(peer) =
                                                                                self.peer.clone()
                                                                        {
                                                                            let (id, cancel) =
                                                                                net::spawn_pull_file(
                                                                                    &self.runtime,
                                                                                    peer,
                                                                                    self.effective_hint_ip(),
                                                                                    root.id.clone(),
                                                                                    entry
                                                                                        .id
                                                                                        .clone(),
                                                                                    entry
                                                                                        .name
                                                                                        .clone(),
                                                                                    Some(folder.clone()),
                                                                                    self.root
                                                                                        .clone(),
                                                                                    self.events(
                                                                                        ctx,
                                                                                    ),
                                                                                );
                                                                            self.paused_pull = Some((root.id.clone(), entry.clone(), Some(folder)));
                                                                            self.active_transfer_started_at = Some(Instant::now());
                                                                            self.active_transfer =
                                                                                Some(ActiveTransfer {
                                                                                    id,
                                                                                    label: format!(
                                                                                        "Copying {}",
                                                                                        entry.name
                                                                                    ),
                                                                                    transferred: 0,
                                                                                    total: entry
                                                                                        .size,
                                                                                    cancel,
                                                                                });
                                                                        }
                                                                        if soft_blue_button(
                                                                            ui,
                                                                            "Copy to PC",
                                                                        )
                                                                        .clicked()
                                                                            && let Some(peer) =
                                                                                self.peer.clone()
                                                                        {
                                                                            let (id, cancel) =
                                                                                net::spawn_pull_file(
                                                                                    &self.runtime,
                                                                                    peer,
                                                                                    self.effective_hint_ip(),
                                                                                    root.id.clone(),
                                                                                    entry
                                                                                        .id
                                                                                        .clone(),
                                                                                    entry
                                                                                        .name
                                                                                        .clone(),
                                                                                    None,
                                                                                    self.root
                                                                                        .clone(),
                                                                                    self.events(
                                                                                        ctx,
                                                                                    ),
                                                                                );
                                                                            self.paused_pull = Some((root.id.clone(), entry.clone(), None));
                                                                            self.active_transfer_started_at = Some(Instant::now());
                                                                            self.active_transfer =
                                                                                Some(ActiveTransfer {
                                                                                    id,
                                                                                    label: format!(
                                                                                        "Copying {}",
                                                                                        entry.name
                                                                                    ),
                                                                                    transferred: 0,
                                                                                    total: entry
                                                                                        .size,
                                                                                    cancel,
                                                                                });
                                                                        }
                                                                    }
                                                                },
                                                            );
                                                        });
                                                    });
                                                ui.add_space(6.0);
                                            }
                                        });
                                }
                            } else {
                                ui.horizontal(|ui| {
                                    if self.phone_browse_loading {
                                        ui.spinner();
                                        ui.label(
                                            RichText::new("Loading granted folders…")
                                                .size(13.0)
                                                .color(TEXT_MUTED),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new("Select a folder on the left to browse files shared from your phone.")
                                                .size(13.0)
                                                .color(TEXT_MUTED),
                                        );
                                    }
                                });
                            }
                        });
                },
            );
        });
    }

    fn render_folder_sync(&mut self, ui: &mut egui::Ui) {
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
                                            self.sync_phone_manual_name = "DCIM/Camera".into();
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
                                    ui.add(
                                        egui::TextEdit::singleline(
                                            &mut self.sync_phone_manual_name,
                                        )
                                        .hint_text("e.g. Pictures/Screenshots")
                                        .desired_width(220.0),
                                    );
                                }
                            });
                            ui.add_space(6.0);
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
                            if primary_button(ui, true, "Save sync pair").clicked() {
                                let pc_path = self.sync_pc_folder_input.trim().to_string();
                                let (rid, rname) = if let Some(r) =
                                    self.phone_roots.get(self.sync_phone_folder_idx)
                                {
                                    (r.id.clone(), r.name.clone())
                                } else {
                                    let manual = self.sync_phone_manual_name.trim().to_string();
                                    (manual.clone(), manual)
                                };
                                let max_mb = self.sync_max_mb_input.trim().parse::<i64>().unwrap_or(0).max(0);
                                let net_pref = if self.sync_network_idx == 1 { "direct" } else { "any" };
                                if pc_path.is_empty() || rname.is_empty() {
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
                                    self.sync_phone_manual_name.clear();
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
                                    if let Some(peer) = self.peer.clone() {
                                        let ready = self.last_seen.is_some_and(|t| t.elapsed() < Duration::from_secs(45))
                                            && self.backup.is_none()
                                            && !pair.paused;
                                        if primary_button(ui, ready, "Sync now").clicked() {
                                            self.backup_status = "Syncing folder pair…".into();
                                            self.backup = Some((
                                                pair.id,
                                                crate::backup::start(
                                                    &self.runtime,
                                                    peer,
                                                    self.effective_hint_ip(),
                                                    self.root.clone(),
                                                    pair.clone(),
                                                    self.events(ui.ctx()),
                                                ),
                                            ));
                                        }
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

    fn render_downloads(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Frame::new()
            .fill(BG_WORKSPACE)
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("downloads_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("DOWNLOADS")
                                .size(10.5)
                                .color(TEXT_TAG)
                                .family(semibold()).strong(),
                        );
                        ui.label(
                            RichText::new("Send a download link")
                                .size(17.0)
                                .color(TEXT_PRIMARY)
                                .family(semibold()).strong(),
                        );
                        ui.add_space(10.0);
                        card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("Link handoff")
                                    .size(14.5)
                                    .color(TEXT_PRIMARY)
                                    .family(semibold()).strong(),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new("Send a download link to your phone or run Windows HTTPS downloads with Range, ETag, and SHA-256 checkpoint resume.")
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                            );
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("URL:").size(12.5).color(TEXT_MUTED));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.dl_url_input)
                                        .hint_text("https://example.com/archive.zip")
                                        .desired_width(360.0),
                                );
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Filename:").size(12.5).color(TEXT_MUTED));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.dl_filename_input)
                                        .hint_text("Optional display filename")
                                        .desired_width(260.0),
                                );
                            });
                            ui.add_space(10.0);
                            let can_send = !self.dl_url_input.trim().is_empty();
                            if primary_button(ui, can_send, "Send download link").clicked() {
                                let url = self.dl_url_input.trim().to_string();
                                let filename = {
                                    let f = self.dl_filename_input.trim();
                                    (!f.is_empty()).then(|| f.to_string())
                                };
                                if self
                                    .send_share_item(
                                        ctx,
                                        Share::DownloadHandoff {
                                            url,
                                            filename,
                                            bytes_done: 0,
                                            total_bytes: None,
                                            resumable: false,
                                        },
                                        None,
                                    )
                                    .is_some()
                                {
                                    self.dl_url_input.clear();
                                    self.dl_filename_input.clear();
                                }
                            }
                        });

                        ui.add_space(12.0);
                        let peer_name = self.peer_label().to_string();
                        let handoffs = self.download_handoffs.clone();
                        if handoffs.is_empty() {
                            card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new("No download links shared yet.")
                                        .size(13.0)
                                        .color(TEXT_MUTED),
                                );
                            });
                            return;
                        }
                        for (idx, dl) in handoffs.iter().enumerate() {
                            card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let title = dl.filename.as_deref().unwrap_or(&dl.url);
                                ui.label(
                                    RichText::new(title)
                                        .size(13.5)
                                        .color(TEXT_PRIMARY)
                                        .family(semibold()).strong(),
                                );
                                ui.label(RichText::new(&dl.url).size(12.0).color(BLUE_DARK));
                                let dir_label = if dl.direction == "sent" {
                                    format!("To {peer_name}")
                                } else {
                                    format!("From {peer_name}")
                                };
                                let total_str = dl
                                    .total_bytes
                                    .filter(|t| *t > 0)
                                    .map(|t| {
                                        if dl.bytes_done > 0 {
                                            format!(
                                                " · {} / {}",
                                                format_bytes(dl.bytes_done.max(0) as u64),
                                                format_bytes(t.max(0) as u64)
                                            )
                                        } else {
                                            format!(" · {}", format_bytes(t.max(0) as u64))
                                        }
                                    })
                                    .unwrap_or_default();
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(format!(
                                        "{dir_label}{total_str}{} · Status: {} · {}",
                                        if dl.resumable { " · Resumable" } else { "" },
                                        dl.status,
                                        dl.created_at
                                    ))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                                );
                                let dl_dir = crate::download_manager::download_dir(&self.root, dl.id);
                                if let Some((part_path, p_bytes, p_total, p_name)) =
                                    crate::download_manager::verified_partial_file(&dl_dir)
                                {
                                    let frac = if p_total > 0 {
                                        (p_bytes as f32 / p_total as f32).clamp(0.0, 1.0)
                                    } else {
                                        0.0
                                    };
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::ProgressBar::new(frac)
                                            .desired_width(260.0)
                                            .text(format!(
                                                "Verified partial: {} / {}",
                                                format_bytes(p_bytes),
                                                format_bytes(p_total)
                                            )),
                                    );
                                    if dl.status == "Restart required" {
                                        ui.label(
                                            RichText::new("Resource changed or Range ignored on server. Use Restart cleanly.")
                                                .size(11.5)
                                                .color(RED_TEXT),
                                        );
                                    }
                                    let _ = (&part_path, &p_name);
                                } else if let Some((_path, sha, total)) =
                                    crate::download_manager::completed_file(&dl_dir)
                                {
                                    ui.label(
                                        RichText::new(format!(
                                            "Verified complete ({}) · SHA-256 {}",
                                            format_bytes(total),
                                            &sha[..12.min(sha.len())]
                                        ))
                                        .size(11.5)
                                        .color(EMERALD_TEXT),
                                    );
                                }
                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    if dl.url.to_ascii_lowercase().starts_with("https://") {
                                        if let Some((completed_path, _, _)) =
                                            crate::download_manager::completed_file(&dl_dir)
                                        {
                                            if primary_button(ui, true, "Open file").clicked()
                                                && let Err(e) = storage::open_local_file(&completed_path)
                                            {
                                                self.error_banner = e.to_string();
                                            }
                                            if secondary_button(ui, "Show in folder").clicked()
                                                && let Err(e) = storage::reveal_local_file(&completed_path)
                                            {
                                                self.error_banner = e.to_string();
                                            }
                                            if secondary_button(ui, "Restart cleanly").clicked() {
                                                let pause = net::spawn_managed_download(
                                                    &self.runtime,
                                                    dl.id,
                                                    dl.url.clone(),
                                                    dl.filename.clone(),
                                                    true,
                                                    self.root.clone(),
                                                    self.events(ctx),
                                                );
                                                self.active_downloads.insert(dl.id, pause);
                                            }
                                        } else if let Some(pause_flag) = self.active_downloads.get(&dl.id) {
                                            if secondary_button(ui, "Pause").clicked() {
                                                pause_flag.store(true, Ordering::Relaxed);
                                            }
                                        } else if let Some((part_path, p_bytes, p_total, p_name)) =
                                            crate::download_manager::verified_partial_file(&dl_dir)
                                        {
                                            if dl.status != "Restart required"
                                                && primary_button(
                                                    ui,
                                                    true,
                                                    &format!("Resume ({})", format_bytes(p_bytes)),
                                                )
                                                .clicked()
                                            {
                                                let pause = net::spawn_managed_download(
                                                    &self.runtime,
                                                    dl.id,
                                                    dl.url.clone(),
                                                    dl.filename.clone(),
                                                    false,
                                                    self.root.clone(),
                                                    self.events(ctx),
                                                );
                                                self.active_downloads.insert(dl.id, pause);
                                            }
                                            if secondary_button(ui, "Restart cleanly").clicked() {
                                                let pause = net::spawn_managed_download(
                                                    &self.runtime,
                                                    dl.id,
                                                    dl.url.clone(),
                                                    dl.filename.clone(),
                                                    true,
                                                    self.root.clone(),
                                                    self.events(ctx),
                                                );
                                                self.active_downloads.insert(dl.id, pause);
                                            }
                                            if self.peer.is_some()
                                                && soft_blue_button(ui, "Send partial to phone").clicked()
                                            {
                                                let part_name = format!("{p_name}.part");
                                                let part_len = std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(p_bytes);
                                                if let Some(peer) = self.peer.clone() {
                                                    let iid = storage::insert_inbox_item(
                                                        &self.db,
                                                        &part_name,
                                                        &peer.name,
                                                        Some(&part_path),
                                                        "file",
                                                        "sent",
                                                        Some(part_len as i64),
                                                        "sending",
                                                    )
                                                    .ok();
                                                    if let Some(id_val) = iid {
                                                        net::spawn_send_files(
                                                            &self.runtime,
                                                            peer,
                                                            self.effective_hint_ip(),
                                                            vec![(id_val, part_name, part_path)],
                                                            self.root.clone(),
                                                            self.events(ctx),
                                                        );
                                                    }
                                                }
                                                self.send_share_item(
                                                    ctx,
                                                    Share::DownloadHandoff {
                                                        url: dl.url.clone(),
                                                        filename: Some(p_name),
                                                        bytes_done: p_bytes,
                                                        total_bytes: Some(p_total),
                                                        resumable: true,
                                                    },
                                                    None,
                                                );
                                            }
                                        } else if primary_button(ui, true, "Download on PC").clicked() {
                                            let pause = net::spawn_managed_download(
                                                &self.runtime,
                                                dl.id,
                                                dl.url.clone(),
                                                dl.filename.clone(),
                                                false,
                                                self.root.clone(),
                                                self.events(ctx),
                                            );
                                            self.active_downloads.insert(dl.id, pause);
                                        }
                                    }
                                    if soft_blue_button(ui, "Open in browser").clicked()
                                        && let Err(e) = storage::open_validated_url(&dl.url)
                                    {
                                        self.error_banner = e.to_string();
                                    }
                                    let target = CopyFeedbackTarget::Download(idx);
                                    if secondary_button(ui, "Copy URL").clicked() {
                                        self.copy_text_with_feedback(
                                            ctx,
                                            dl.url.clone(),
                                            target.clone(),
                                        );
                                    }
                                    if self.is_copied_recently(&target) {
                                        ui.label(
                                            RichText::new("Copied")
                                                .size(12.0)
                                                .color(EMERALD_TEXT)
                                                .family(semibold()).strong(),
                                        );
                                    }
                                });
                            });
                            ui.add_space(8.0);
                        }
                    });
            });
    }

    fn render_devices(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        header_bar_frame().show(ui, |ui| {
            ui.set_min_height(37.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Devices")
                        .size(17.0)
                        .color(TEXT_PRIMARY)
                        .family(semibold())
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.adding_device {
                        "Close Add device"
                    } else {
                        "Add device"
                    };
                    if primary_button(ui, true, label).clicked() {
                        self.adding_device = !self.adding_device;
                        if !self.adding_device {
                            self.stop_pairing();
                        } else {
                            self.local_ifaces = net::local_interfaces();
                        }
                    }
                });
            });
        });
        draw_bottom_border(ui);

        egui::Frame::new()
            .fill(if self.peer.is_some() && self.last_seen.is_none_or(|t|t.elapsed()>=Duration::from_secs(45)){AMBER_BG}else{BG_WORKSPACE})
            .inner_margin(Margin::same(24))
            .show(ui, |ui| {
                if !self.error_banner.is_empty() {
                    self.render_error_banner(ui);
                    ui.add_space(10.0);
                }

                egui::ScrollArea::vertical()
                    .id_salt("devices_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let badge = self.status_badge();
                        let is_online = self.peer.is_some()
                            && self
                                .last_seen
                                .is_some_and(|s| s.elapsed() < Duration::from_secs(45));

                        if let Some(peer) = self.peer.clone() {
                            let (hero_bg, hero_border) = if is_online {
                                (HERO_BLUE_BG, HERO_BLUE_BORDER)
                            } else {
                                (AMBER_BG, AMBER_BORDER)
                            };
                            egui::Frame::new()
                                .fill(hero_bg)
                                .stroke(Stroke::new(1.0_f32, hero_border))
                                .corner_radius(CornerRadius::same(16))
                                .inner_margin(Margin::same(16))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            if !is_online {
                                                ui.label(RichText::new(format!("{} is unreachable",peer.name)).size(14.).color(AMBER_TEXT).family(semibold()).strong());
                                                ui.label(RichText::new("Your history is available. Connect both devices to the same Wi-Fi or hotspot, then retry.").size(12.).color(AMBER_TEXT));
                                            } else {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(
                                                    RichText::new(&peer.name)
                                                        .size(16.5)
                                                        .color(TEXT_PRIMARY)
                                                        .family(semibold()).strong(),
                                                );
                                                pill_badge(
                                                    ui,
                                                    &badge.text,
                                                    badge.bg,
                                                    badge.border,
                                                    badge.text_color,
                                                    Some(badge.dot),
                                                );
                                            });
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new("Paired once · Auto-reconnects on Wi-Fi / Hotspot")
                                                    .size(12.0)
                                                    .color(TEXT_SECONDARY),
                                            );
                                            }
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if self.devices_details_open && secondary_button(ui, "Forget…").clicked() {
                                                    self.confirm_forget=true;
                                                }
                                                if is_online {
                                                    if secondary_button(ui, "Check connection")
                                                        .clicked()
                                                    {
                                                        self.trigger_probe(ctx);
                                                    }
                                                } else if primary_button(ui, true, "Reconnect")
                                                    .clicked()
                                                {
                                                    self.error_banner.clear();
                                                    if self.listener_worker.is_none() {
                                                        self.ensure_listener(ctx);
                                                    }
                                                    self.trigger_probe(ctx);
                                                }
                                            },
                                        );
                                    });
                                });
                        } else {
                            card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new("No device paired yet")
                                                .size(15.0)
                                                .color(TEXT_PRIMARY)
                                                .family(semibold()).strong(),
                                        );
                                        ui.label(
                                            RichText::new("Pair your Android phone once via QR code to transfer files, notes, and clipboard locally.")
                                                .size(12.5)
                                                .color(TEXT_MUTED),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if !self.adding_device
                                                && primary_button(ui, true, "+ Add device")
                                                    .clicked()
                                            {
                                                self.adding_device = true;
                                                self.local_ifaces = net::local_interfaces();
                                            }
                                        },
                                    );
                                });
                            });

                        }
                        if self.adding_device {
                            ui.add_space(10.0);
                            self.render_pairing_panel(ui, ctx);
                        }

                        ui.add_space(12.0);

                        // Clipboard preference & Connection details card (Figma 36:2 / 36:104 / 36:155)
                        card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("Clipboard preference & Connection details")
                                    .size(14.5)
                                    .color(TEXT_PRIMARY)
                                    .family(semibold()).strong(),
                            );
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 8.0;
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    let clip_label = if self.shared_clipboard {
                                        "Shared clipboard · On"
                                    } else {
                                        "Shared clipboard · Off"
                                    };
                                    if clip_pill_button(ui, self.shared_clipboard, clip_label).clicked()
                                    {
                                        self.shared_clipboard = !self.shared_clipboard;
                                        let _ = storage::set_setting(
                                            &self.db,
                                            "shared_clipboard",
                                            if self.shared_clipboard {
                                                "true"
                                            } else {
                                                "false"
                                            },
                                        );
                                        if self.shared_clipboard {
                                            self.last_clipboard_seen = arboard::Clipboard::new()
                                                .ok()
                                                .and_then(|mut c| c.get_text().ok());
                                            self.last_clipboard_image_hash =
                                                Self::current_clipboard_image_hash();
                                        }
                                    }
                                    if soft_blue_button(ui, "Send clipboard").clicked() {
                                        self.open_clipboard_modal();
                                    }
                                });
                                let details_label = if self.devices_details_open {
                                    "Connection details ▴"
                                } else {
                                    "Connection details ▾"
                                };
                                if clip_pill_button(ui, self.devices_details_open, details_label)
                                    .clicked()
                                {
                                    self.devices_details_open = !self.devices_details_open;
                                }
                            });
                            if !self.devices_details_open {return;}
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Shared clipboard is opt-in and off by default. On Android 10+, background clipboard reads are restricted by the OS, so use the explicit Send clipboard action whenever needed.")
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );

                            if self.devices_details_open {
                                ui.add_space(10.0);
                                egui::Frame::new()
                                    .fill(BG_WORKSPACE)
                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        if let Some(ip) = self.reachable_ip.or(self.peer_hint_ip) {
                                            ui.label(
                                                RichText::new(format!("Local IP · {ip}:46272"))
                                                    .size(12.0)
                                                    .color(TEXT_PRIMARY),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new("Local IP · Discovering automatically")
                                                    .size(12.0)
                                                    .color(TEXT_MUTED),
                                            );
                                        }
                                        ui.label(
                                            RichText::new("Transport · QUIC / mutual TLS")
                                                .size(12.0)
                                                .color(TEXT_PRIMARY),
                                        );
                                        let rtt_str = self
                                            .reachable_rtt_ms
                                            .map(|ms| format!("{ms} ms"))
                                            .unwrap_or_else(|| "Not measured yet".to_string());
                                        ui.label(
                                            RichText::new(format!("Latency (RTT) · {rtt_str}"))
                                                .size(12.0)
                                                .color(TEXT_MUTED),
                                        );
                                        if !self.peer_fingerprint.is_empty() {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Key fingerprint · {}",
                                                    self.peer_fingerprint
                                                ))
                                                .size(12.0)
                                                .color(TEXT_MUTED),
                                            );
                                        }
                                        if let Some(f) = &self.peer_features {
                                            let caps = [
                                                f.resume_v1.then_some("Resume v1"),
                                                f.browse.then_some("Files"),
                                                f.browse_write.then_some("Write"),
                                                f.media.then_some("Media"),
                                                f.phone_status.then_some("Status"),
                                                f.remote_control.then_some("Remote"),
                                                f.notifications.then_some("Notifications"),
                                            ]
                                            .into_iter()
                                            .flatten()
                                            .collect::<Vec<_>>()
                                            .join(" · ");
                                            if !caps.is_empty() {
                                                ui.label(
                                                    RichText::new(format!("Capabilities · {caps}"))
                                                        .size(12.0)
                                                        .color(TEXT_MUTED),
                                                );
                                            }
                                        }
                                        if !self.probe_error.is_empty() {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Last probe · {}",
                                                    self.probe_error
                                                ))
                                                .size(12.0)
                                                .color(AMBER_TEXT),
                                            );
                                        }

                                        ui.add_space(8.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new("This PC's IPv4 addresses:")
                                                    .size(12.0)
                                                    .color(TEXT_PRIMARY)
                                                    .family(semibold()).strong(),
                                            );
                                            if secondary_button(ui, "Refresh IPs").clicked() {
                                                self.local_ifaces = net::local_interfaces();
                                            }
                                        });
                                        for iface in &self.local_ifaces {
                                            let kind = if iface.likely_hotspot {
                                                "Hotspot"
                                            } else {
                                                "LAN/Wi-Fi"
                                            };
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} ({kind}): {}",
                                                    iface.name, iface.ip
                                                ))
                                                .size(12.0)
                                                .color(TEXT_MUTED),
                                            );
                                        }

                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new("Hotspot / LAN IPv4 fallback")
                                                .size(12.0)
                                                .color(TEXT_PRIMARY)
                                                .family(semibold()).strong(),
                                        );
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut self.manual_ip_input,
                                                )
                                                .hint_text("Auto (mDNS + last seen)")
                                                .desired_width(190.0),
                                            );
                                            if primary_button(ui, true, "Save & probe").clicked() {
                                                let trimmed =
                                                    self.manual_ip_input.trim().to_string();
                                                if trimmed.is_empty()
                                                    || trimmed.parse::<Ipv4Addr>().is_ok()
                                                {
                                                    let _ = storage::set_setting(
                                                        &self.db,
                                                        "manual_peer_ip",
                                                        &trimmed,
                                                    );
                                                    self.trigger_probe(ctx);
                                                } else {
                                                    self.error_banner =
                                                        "Enter a valid IPv4 address.".into();
                                                }
                                            }
                                        });
                                        ui.add_space(10.0);
                                        ui.label(
                                            RichText::new("Desktop startup & tray")
                                                .size(12.0)
                                                .color(TEXT_PRIMARY)
                                                .family(semibold()).strong(),
                                        );
                                        if ui
                                            .checkbox(
                                                &mut self.start_with_windows,
                                                "Start NexRelay when signing in to Windows",
                                            )
                                            .changed()
                                            && let Err(e) = crate::system::set_startup_enabled(
                                                self.start_with_windows,
                                            )
                                        {
                                            self.start_with_windows =
                                                crate::system::is_startup_enabled();
                                            self.error_banner = e.to_string();
                                        }
                                        if ui
                                            .checkbox(
                                                &mut self.minimize_to_tray,
                                                "Minimize to system tray when closing window",
                                            )
                                            .changed()
                                        {
                                            let _ = storage::set_setting(
                                                &self.db,
                                                "minimize_to_tray",
                                                if self.minimize_to_tray { "true" } else { "false" },
                                            );
                                        }
                                        ui.add_space(8.0);
                                        ui.label(
                                            RichText::new("Modular future transports (extension points — not active):")
                                                .size(12.0)
                                                .color(TEXT_PRIMARY)
                                                .family(semibold()).strong(),
                                        );
                                        for desc in nexrelay_transfer::transports::registered_future_transports() {
                                            ui.label(
                                                RichText::new(format!("• {} — {}", desc.name, desc.note))
                                                    .size(11.5)
                                                    .color(TEXT_MUTED),
                                            );
                                        }
                                    });
                            }

                            ui.add_space(10.0);
                            if secondary_button(
                                ui,
                                &format!(
                                    "{} Clipboard history ({})",
                                    if self.devices_clipboard_history_open {
                                        "Hide"
                                    } else {
                                        "Show"
                                    },
                                    self.clipboard_entries.len()
                                ),
                            )
                            .clicked()
                            {
                                self.devices_clipboard_history_open =
                                    !self.devices_clipboard_history_open;
                            }

                            if self.devices_clipboard_history_open {
                                ui.add_space(6.0);
                                ui.label("Unpinned clips expire after 7 days. Clearing this list keeps Workspace messages.");
                                if secondary_button(ui,"Clear clipboard history").clicked(){
                                    match storage::change_clipboard(&self.db,None){Ok(v)=>self.clipboard_entries=v,Err(e)=>self.error_banner=e.to_string()}
                                }
                                if self.clipboard_entries.is_empty() {
                                    ui.label(
                                        RichText::new("No clipboard items sent or received yet.")
                                            .size(12.0)
                                            .color(TEXT_MUTED),
                                    );
                                } else {
                                    egui::ScrollArea::vertical()
                                        .id_salt("clipboard_history_scroll")
                                        .max_height(220.0)
                                        .show(ui, |ui| {
                                            for (idx, entry) in self
                                                .clipboard_entries
                                                .clone()
                                                .into_iter()
                                                .enumerate()
                                            {
                                                let dir_label = if entry.direction == "sent" {
                                                    format!("To {}", entry.peer_name)
                                                } else {
                                                    format!("From {}", entry.peer_name)
                                                };
                                                egui::Frame::new()
                                                    .fill(BG_WORKSPACE)
                                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                                    .corner_radius(CornerRadius::same(8))
                                                    .inner_margin(Margin::same(10))
                                                    .show(ui, |ui| {
                                                        ui.set_width(ui.available_width());
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&entry.text)
                                                                    .size(12.5)
                                                                    .color(TEXT_PRIMARY),
                                                            )
                                                            .wrap(),
                                                        );
                                                        ui.add_space(2.0);
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{dir_label} · {}",
                                                                entry.created_at
                                                            ))
                                                            .size(11.5)
                                                            .color(TEXT_MUTED),
                                                        );
                                                        ui.add_space(6.0);
                                                        ui.horizontal(|ui| {
                                                            let target =
                                                                CopyFeedbackTarget::Clipboard(idx);
                                                            if secondary_button(ui,if entry.pinned{"Unpin"}else{"Pin"}).clicked(){
                                                                match storage::change_clipboard(&self.db,Some(entry.id)){Ok(v)=>self.clipboard_entries=v,Err(e)=>self.error_banner=e.to_string()}
                                                            }
                                                            if let Some(ref img_path) = entry.file_path {
                                                                let p = PathBuf::from(img_path);
                                                                if secondary_button(ui, "Open").clicked()
                                                                    && let Err(e) = storage::open_local_file(&p)
                                                                {
                                                                    self.error_banner = e.to_string();
                                                                }
                                                                if secondary_button(ui, "Copy image").clicked()
                                                                    && let Ok(img) = image::open(&p)
                                                                {
                                                                        let rgba = img.into_rgba8();
                                                                        let hash = nexrelay_transfer::sha256_image_rgba(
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
                                                                    self.copy_feedback = Some((target.clone(), Instant::now()));
                                                                }
                                                            } else if secondary_button(ui, "Copy").clicked() {
                                                                self.copy_text_with_feedback(
                                                                    ctx,
                                                                    entry.text.clone(),
                                                                    target.clone(),
                                                                );
                                                            }
                                                            if self.is_copied_recently(&target) {
                                                                ui.label(
                                                                    RichText::new("Copied")
                                                                        .size(12.0)
                                                                        .color(EMERALD_TEXT)
                                                                        .family(semibold()).strong(),
                                                                );
                                                            }
                                                            if soft_blue_button(ui, "Send again")
                                                                .clicked()
                                                            {
                                                                if let Some(ref img_path) = entry.file_path {
                                                                    let p = PathBuf::from(img_path);
                                                                    if let Ok(sha) = nexrelay_transfer::sha256_file_hex(&p)
                                                                        && let Ok(meta) = std::fs::metadata(&p)
                                                                    {
                                                                        let name = p
                                                                            .file_name()
                                                                            .and_then(|s| s.to_str())
                                                                            .unwrap_or("Clipboard.png")
                                                                            .to_string();
                                                                        self.send_clipboard_image(ctx, p, name, meta.len(), sha);
                                                                    }
                                                                } else {
                                                                    let text = entry.text.clone();
                                                                    self.send_share_item(
                                                                        ctx,
                                                                        Share::Clipboard { text },
                                                                        None,
                                                                    );
                                                                }
                                                            }
                                                        });
                                                    });
                                                ui.add_space(6.0);
                                            }
                                        });
                                }
                            }
                        });

                        ui.add_space(12.0);

                        if (is_online || self.devices_details_open) && let Some(peer)=self.peer.clone(){
                            card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new(format!("Permissions for {}", peer.name))
                                        .size(14.5)
                                        .color(TEXT_PRIMARY)
                                        .family(semibold()).strong(),
                                );
                                ui.add_space(4.0);
                                let mut dirty = false;
                                if ui.checkbox(&mut self.peer_permissions.allow_browse, "Allow browsing PC folders you explicitly share").changed() {
                                    if !self.peer_permissions.allow_browse {
                                        self.peer_permissions.allow_browse_write = false;
                                    }
                                    dirty = true;
                                }
                                ui.add_enabled_ui(self.peer_permissions.allow_browse, |ui| {
                                    if ui.checkbox(&mut self.peer_permissions.allow_browse_write, "Allow writing/renaming/deleting in shared writable PC folders").changed() {
                                        dirty = true;
                                    }
                                });
                                if ui.checkbox(&mut self.peer_permissions.allow_media_controls, "Allow media and volume controls (requires prompt approval)").changed() {
                                    dirty = true;
                                }
                                if ui.checkbox(&mut self.peer_permissions.allow_remote_control, "Allow interactive remote control sessions (requires host approval)").changed() {
                                    if !self.peer_permissions.allow_remote_control {
                                        crate::device::revoke_session();
                                    }
                                    dirty = true;
                                }
                                if dirty && let Err(e) = storage::write_peer_permissions(&self.db, &self.peer_permissions) {
                                    self.error_banner = e.to_string();
                                }
                            });
                            ui.add_space(12.0);
                            card_frame().show(ui,|ui|{
                                use nexrelay_protocol::{Action, ControlCommand};
                                ui.strong("Phone controls");
                                ui.label("Keep NexRelay open on your phone to approve each action.");
                                let caps = self.peer_features.as_ref();
                                let media_ok = is_online && caps.is_none_or(|f| f.media);
                                let status_ok = is_online && caps.is_none_or(|f| f.phone_status);
                                let remote_ok = is_online && caps.is_some_and(|f| f.remote_control);
                                ui.horizontal_wrapped(|ui|{
                                    for (name,action,allowed) in [
                                        ("Play / pause",Action::PlayPause,media_ok),
                                        ("Previous",Action::Previous,media_ok),
                                        ("Next",Action::Next,media_ok),
                                        ("Volume −",Action::VolumeDown,media_ok),
                                        ("Volume +",Action::VolumeUp,media_ok),
                                        ("Mute",Action::Mute,media_ok),
                                        ("Ring",Action::Ring,is_online),
                                        ("Phone status",Action::Status,status_ok),
                                    ]{
                                        if primary_button(ui,allowed,name).clicked(){
                                            self.device_response="Waiting for phone…".into();
                                            crate::device::request(&self.runtime,peer.clone(),self.effective_hint_ip(),action,self.events(ctx));
                                        }
                                    }
                                });
                                ui.add_space(8.0);
                                ui.separator();
                                ui.add_space(6.0);
                                ui.strong("Interactive phone remote & mirroring");
                                ui.label(
                                    RichText::new("Android requires explicit permission per session and restricts silent OS-wide pointer injection or background screen capture outside approved UI/Accessibility/MediaProjection APIs.")
                                        .size(11.5)
                                        .color(TEXT_MUTED),
                                );
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    if self.remote_client_session_id.is_none() {
                                        if primary_button(ui, remote_ok, "Start phone session").clicked() {
                                            self.device_response = "Waiting for phone approval…".into();
                                            crate::device::request_start_remote_session(
                                                &self.runtime,
                                                peer.clone(),
                                                self.effective_hint_ip(),
                                                self.events(ctx),
                                            );
                                        }
                                    } else if let Some(sid) = self.remote_client_session_id.clone() {
                                        if secondary_button(ui, "Stop phone session").clicked() {
                                            self.remote_client_session_id = None;
                                            self.remote_screen_tex = None;
                                            crate::device::request_end_remote_session(
                                                &self.runtime,
                                                peer.clone(),
                                                self.effective_hint_ip(),
                                                sid.clone(),
                                                self.events(ctx),
                                            );
                                        }
                                        if soft_blue_button(ui, "Refresh screen preview").clicked() {
                                            crate::device::request_screen_preview(
                                                &self.runtime,
                                                peer.clone(),
                                                self.effective_hint_ip(),
                                                sid.clone(),
                                                self.events(ctx),
                                            );
                                        }
                                        for (label, cmd) in [
                                            ("Back", ControlCommand::Gesture { name: "back".into() }),
                                            ("Home", ControlCommand::Gesture { name: "home".into() }),
                                            ("Recents", ControlCommand::Gesture { name: "recents".into() }),
                                            ("Scroll ↑", ControlCommand::Scroll { dx: 0, dy: -240 }),
                                            ("Scroll ↓", ControlCommand::Scroll { dx: 0, dy: 240 }),
                                            ("Tap", ControlCommand::PointerTap { button: 0 }),
                                            ("Open Browser", ControlCommand::LaunchApp { app_id: "browser".into() }),
                                            ("Open Settings", ControlCommand::LaunchApp { app_id: "settings".into() }),
                                            ("Open Files", ControlCommand::LaunchApp { app_id: "files".into() }),
                                            ("Open Camera", ControlCommand::LaunchApp { app_id: "camera".into() }),
                                        ] {
                                            if secondary_button(ui, label).clicked() {
                                                crate::device::request_control_command(
                                                    &self.runtime,
                                                    peer.clone(),
                                                    self.effective_hint_ip(),
                                                    sid.clone(),
                                                    cmd,
                                                    self.events(ctx),
                                                );
                                            }
                                        }
                                    }
                                });
                                if let Some(sid) = self.remote_client_session_id.clone() {
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.remote_text_input)
                                                .hint_text("Type text to send to phone composer / screen")
                                                .desired_width(240.0),
                                        );
                                        if primary_button(ui, !self.remote_text_input.is_empty(), "Send text").clicked() {
                                            let text = std::mem::take(&mut self.remote_text_input);
                                            crate::device::request_control_command(
                                                &self.runtime,
                                                peer.clone(),
                                                self.effective_hint_ip(),
                                                sid.clone(),
                                                ControlCommand::TypeText { text },
                                                self.events(ctx),
                                            );
                                        }
                                    });
                                    if let Some(tex) = &self.remote_screen_tex {
                                        ui.add_space(8.0);
                                        let sized = egui::load::SizedTexture::new(tex.id(), tex.size_vec2());
                                        ui.add(egui::Image::new(sized).max_size(egui::vec2(260.0, 420.0)).maintain_aspect_ratio(true));
                                    }
                                }
                                if !self.device_response.is_empty(){ui.label(&self.device_response);}
                            });

                            ui.add_space(12.0);
                            card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let phone_int_ok = is_online && self.peer_features.as_ref().is_some_and(|f| f.phone_status || f.notifications);
                                ui.horizontal(|ui| {
                                    ui.strong("Phone integration (telemetry, masked notifications, DND, calls)");
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if soft_blue_button(ui, "Refresh summary").clicked() && phone_int_ok {
                                            net::spawn_phone_summary(&self.runtime, peer.clone(), self.effective_hint_ip(), self.events(ctx));
                                        }
                                    });
                                });
                                ui.label(
                                    RichText::new("Sensitive notification content is masked by default. OTPs are blocked completely from logging, storage, or temporary previews.")
                                        .size(11.5)
                                        .color(TEXT_MUTED),
                                );
                                if let Some((eid, _, ts)) = &self.ephemeral_preview
                                    && ts.elapsed() > Duration::from_secs(15)
                                {
                                    let _ = eid;
                                    self.ephemeral_preview = None;
                                }
                                if let Some(summary) = self.phone_summary.clone() {
                                    let t = &summary.telemetry;
                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "Battery {}% ({}) · {} · Storage {} free / {} · Call: {}",
                                                t.battery_percent,
                                                if t.charging { "charging" } else { "battery" },
                                                t.network_label,
                                                format_bytes(t.storage_free_bytes),
                                                format_bytes(t.storage_total_bytes),
                                                summary.active_call_state.as_deref().unwrap_or("Unavailable"),
                                            ))
                                            .size(12.0)
                                            .color(TEXT_PRIMARY),
                                        );
                                        if is_online && secondary_button(ui, if t.dnd_enabled { "DND: On (Turn off)" } else { "DND: Off (Turn on)" }).clicked() {
                                            net::spawn_phone_set_dnd(&self.runtime, peer.clone(), self.effective_hint_ip(), !t.dnd_enabled, self.events(ctx));
                                        }
                                    });
                                    if !summary.restrictions.is_empty() {
                                        ui.label(RichText::new(&summary.restrictions).size(11.5).color(AMBER_TEXT));
                                    }
                                    if !summary.notifications.is_empty() {
                                        ui.add_space(6.0);
                                        ui.label(RichText::new("Notifications:").size(12.5).family(semibold()).strong());
                                        for n in summary.notifications.iter().take(8) {
                                            ui.horizontal_wrapped(|ui| {
                                                let shown = if let Some((eid, preview, _)) = &self.ephemeral_preview
                                                    && eid == &n.id
                                                {
                                                    preview.as_str()
                                                } else {
                                                    n.masked_preview.as_str()
                                                };
                                                ui.label(RichText::new(format!("[{}] {}: {}", n.app_name, n.title, shown)).size(12.0));
                                                if n.is_sensitive && is_online && secondary_button(ui, "Request preview").clicked() {
                                                    net::spawn_request_sensitive_preview(&self.runtime, peer.clone(), self.effective_hint_ip(), n.id.clone(), self.events(ctx));
                                                }
                                            });
                                        }
                                    }
                                    if !summary.recent_calls.is_empty() {
                                        ui.add_space(4.0);
                                        ui.label(RichText::new(format!("Recent calls: {}", summary.recent_calls.iter().take(5).map(|c| format!("{} ({})", if c.name.is_empty() { &c.number } else { &c.name }, c.kind)).collect::<Vec<_>>().join(", "))).size(11.5).color(TEXT_MUTED));
                                    }
                                    if !summary.contacts.is_empty() {
                                        ui.label(RichText::new(format!("Contacts loaded: {}", summary.contacts.len())).size(11.5).color(TEXT_MUTED));
                                    }
                                } else if !phone_int_ok && is_online {
                                    ui.label(RichText::new("Enable phone status or notifications permission on your phone under Devices to view telemetry and masked alerts.").size(12.0).color(TEXT_MUTED));
                                }
                            });
                        }
                    });
            });
    }

    fn render_pairing_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Frame::new()
            .fill(PAIRING_SURFACE)
            .stroke(Stroke::new(1.0_f32, HERO_BLUE_BORDER))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let card_w = ui.available_width().min(440.0);
                let side_pad = ((ui.available_width() - card_w) * 0.5).max(0.0);
                ui.horizontal(|ui| {
                    if side_pad > 0.0 {
                        ui.add_space(side_pad);
                    }
                    ui.allocate_ui_with_layout(
                        egui::vec2(card_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::Frame::new()
                                .fill(BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, BORDER_CARD))
                                .corner_radius(CornerRadius::same(16))
                                .inner_margin(Margin::same(18))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    if let Some((name, _)) = &self.approval {
                                        ui.label(
                                            RichText::new(format!("Pair with {name}?"))
                                                .size(16.0)
                                                .color(TEXT_PRIMARY)
                                                .family(semibold()).strong(),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new("Confirm this matches the device scanning your pairing QR code.")
                                                .size(12.0)
                                                .color(TEXT_MUTED),
                                        );
                                        ui.add_space(10.0);
                                        ui.horizontal(|ui| {
                                            let approve = button_with_colors(
                                                ui,
                                                true,
                                                "Approve",
                                                13.0,
                                                true,
                                                PAIRING_BTN,
                                                BLUE_HOVER,
                                                Stroke::NONE,
                                                Color32::WHITE,
                                                8,
                                                egui::vec2(0.0, 34.0),
                                            )
                                            .clicked();
                                            let decline =
                                                secondary_button(ui, "Decline").clicked();
                                            if (approve || decline)
                                                && let Some((_, tx)) = self.approval.take()
                                            {
                                                let _ = tx.send(approve);
                                            }
                                        });
                                    } else if let Some(tex) = &self.qr {
                                        ui.label(
                                            RichText::new("Pair your phone")
                                                .size(16.0)
                                                .color(TEXT_PRIMARY)
                                                .family(semibold()).strong(),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new("Scan with + Add device in NexRelay on Android.")
                                                .size(12.0)
                                                .color(TEXT_MUTED),
                                        );
                                        ui.add_space(10.0);
                                        let modules = tex.size()[0] as f32;
                                        let scale = ctx.pixels_per_point();
                                        let side = (ui.available_width().min(300.0) * scale
                                            / modules)
                                            .floor()
                                            .max(1.0)
                                            * modules
                                            / scale;
                                        ui.image((tex.id(), egui::Vec2::splat(side)));
                                        ui.add_space(10.0);
                                        if secondary_button(ui, "Cancel QR").clicked() {
                                            self.stop_pairing();
                                        }
                                    } else {
                                        ui.label(
                                            RichText::new("Pair your phone")
                                                .size(16.0)
                                                .color(TEXT_PRIMARY)
                                                .family(semibold()).strong(),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new("Select or enter this PC's hotspot or local Wi-Fi IPv4 address:")
                                                .size(12.5)
                                                .color(TEXT_MUTED),
                                        );
                                        ui.add_space(8.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            for iface in &self.local_ifaces {
                                                let tag = if iface.likely_hotspot {
                                                    "Hotspot"
                                                } else {
                                                    "LAN/Wi-Fi"
                                                };
                                                if secondary_button(
                                                    ui,
                                                    &format!(
                                                        "{} ({tag}: {})",
                                                        iface.name, iface.ip
                                                    ),
                                                )
                                                .clicked()
                                                {
                                                    self.pairing_ip_input = iface.ip.to_string();
                                                }
                                            }
                                            if secondary_button(ui, "Refresh IPs").clicked() {
                                                self.local_ifaces = net::local_interfaces();
                                            }
                                        });
                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut self.pairing_ip_input,
                                                )
                                                .desired_width(180.0),
                                            );
                                            if button_with_colors(
                                                ui,
                                                true,
                                                "Show pairing QR",
                                                12.5,
                                                true,
                                                PAIRING_BTN,
                                                BLUE_HOVER,
                                                Stroke::NONE,
                                                Color32::WHITE,
                                                8,
                                                egui::vec2(0.0, 34.0),
                                            )
                                            .clicked()
                                            {
                                                match self
                                                    .pairing_ip_input
                                                    .trim()
                                                    .parse::<Ipv4Addr>()
                                                {
                                                    Ok(addr) => {
                                                        self.error_banner.clear();
                                                        self.pairing_worker =
                                                            Some(net::spawn_pairing(
                                                                &self.runtime,
                                                                addr,
                                                                self.events(ctx),
                                                            ));
                                                    }
                                                    Err(_) => {
                                                        self.error_banner =
                                                            "Enter a valid local IPv4 address."
                                                                .into();
                                                    }
                                                }
                                            }
                                        });
                                    }
                                });
                        },
                    );
                });
            });
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn desktop_layout_and_draft_at_multiple_sizes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let peer = Identity::create("My Nord".into())?.peer;
        let mut app = NexRelayApp::from_profile(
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
        std::fs::File::create(&pdf)?.set_len(2400000)?;
        for (width, height, scale) in [(1280., 800., 1.), (740., 500., 1.25), (1050., 660., 1.5)] {
            for (index, tab) in [
                NavTab::Workspace,
                NavTab::Workspace,
                NavTab::Files,
                NavTab::Devices,
            ]
            .into_iter()
            .enumerate()
            {
                if index == 1 {
                    app.queue_paths(std::slice::from_ref(&pdf));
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
        Ok(())
    }

    #[test]
    fn clipboard_echo_suppression_and_image_dedup() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let peer = Identity::create("My Nord".into())?.peer;
        let mut app = NexRelayApp::from_profile(
            Arc::new(Runtime::new()?),
            dir.path().to_owned(),
            Some(peer.clone()),
            vec![peer],
            None,
        )?;
        assert!(!app.shared_clipboard);
        assert!(!app.should_sync_clipboard_text("hello"));

        app.shared_clipboard = true;
        // Private codes must never be synced.
        assert!(!app.should_sync_clipboard_text("Your OTP code is 492817"));

        // Arriving clipboard text populates last_clipboard_seen so echo poll suppresses it.
        app.last_clipboard_seen = Some("hello from phone".into());
        assert!(!app.should_sync_clipboard_text("hello from phone"));
        assert!(app.should_sync_clipboard_text("new text on PC"));

        // Arriving clipboard image hash populates last_clipboard_image_hash for echo suppression.
        let hash1 = nexrelay_transfer::sha256_image_rgba(2, 2, &[1; 16]);
        let hash2 = nexrelay_transfer::sha256_image_rgba(2, 2, &[2; 16]);
        app.last_clipboard_image_hash = Some(hash1);
        assert!(!app.should_sync_clipboard_image(hash1));
        assert!(app.should_sync_clipboard_image(hash2));
        Ok(())
    }
}
