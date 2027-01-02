#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod backup;
#[cfg(windows)]
mod device;
#[cfg(windows)]
mod diagnostics;
#[cfg(windows)]
mod download_manager;
#[cfg(windows)]
mod lan_share;
#[cfg(windows)]
mod localsend;
#[cfg(windows)]
mod localsend_prefs;
#[cfg(windows)]
mod net;
#[cfg(windows)]
mod roots;
#[cfg(windows)]
mod storage;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod updater;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    use app::theme;
    let icon = load_app_icon();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_inner_size(theme::WINDOW_SIZE)
            .with_min_inner_size(theme::MIN_WINDOW_SIZE)
            .with_icon(icon),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "MeldHop — Your devices. One workspace.",
        options,
        Box::new(move |cc| {
            app::configure_ui(&cc.egui_ctx);
            Ok(Box::new(app::Startup::new(runtime)))
        }),
    )?;
    Ok(())
}

#[cfg(windows)]
fn load_app_icon() -> eframe::egui::IconData {
    let bytes = include_bytes!("../../../assets/meldhop-256.png");
    if let Ok(img) = image::load_from_memory(bytes) {
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        return eframe::egui::IconData {
            rgba: rgba.into_raw(),
            width,
            height,
        };
    }
    eframe::egui::IconData::default()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("MeldHop Desktop is available on Windows.");
}
