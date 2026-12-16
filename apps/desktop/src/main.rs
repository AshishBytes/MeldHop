#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod backup;
#[cfg(windows)]
mod device;
#[cfg(windows)]
mod download_manager;
#[cfg(windows)]
mod net;
#[cfg(windows)]
mod roots;
#[cfg(windows)]
mod storage;
#[cfg(windows)]
mod system;

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([740.0, 500.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "NexRelay Desktop   ·   Local workspace",
        options,
        Box::new(move |cc| {
            app::configure_ui(&cc.egui_ctx);
            let mut app = app::NexRelayApp::new(runtime)?;
            app.mark_theme_applied();
            Ok(Box::new(app))
        }),
    )?;
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("NexRelay Desktop is available on Windows.");
}
