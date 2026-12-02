#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod artwork;
mod audio;
mod config;
mod models;
mod platform;
mod ui;

use std::sync::Arc;

use eframe::egui;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

fn load_window_icon() -> Option<Arc<egui::IconData>> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}

fn main() -> eframe::Result<()> {
    let (cfg_path, cache_dir) = config::resolve_app_paths();
    let cfg = config::AppConfig::load_from(&cfg_path);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(4)
        .enable_all()
        .build()
        .expect("failed to build Tokio runtime");

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("MotlySCL")
        .with_inner_size([1120.0, 720.0])
        .with_min_inner_size([840.0, 540.0]);
    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        vsync: true,
        ..Default::default()
    };

    let rt_handle = rt.handle().clone();
    eframe::run_native(
        "MotlySCL",
        options,
        Box::new(move |cc| {
            Ok(Box::new(ui::MotlyApp::new(
                cc, rt_handle, cfg_path, cache_dir, cfg,
            )))
        }),
    )
}
