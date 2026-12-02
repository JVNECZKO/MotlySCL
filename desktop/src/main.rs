#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod artwork;
mod audio;
mod config;
mod models;
mod platform;
mod ui;

use std::io::Write;
use std::path::PathBuf;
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

fn install_panic_logger(log_path: PathBuf) {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let tname = thread.name().unwrap_or("unnamed");
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if let Some(parent) = log_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            let _ = writeln!(file, "[{ts}] PANIC on thread '{tname}' at {loc}: {msg}");
        }
        prev(info);
    }));
}

fn main() -> eframe::Result<()> {
    let (cfg_path, cache_dir) = config::resolve_app_paths();
    let log_path = cfg_path
        .parent()
        .map(|p| p.join("crash.log"))
        .unwrap_or_else(|| PathBuf::from("crash.log"));
    install_panic_logger(log_path.clone());

    let cfg = config::AppConfig::load_from(&cfg_path);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(4)
        .enable_all()
        .build()
        .expect("failed to build Tokio runtime");

    let frameless_win = cfg.frameless_titlebar
        || (cfg!(feature = "demo-capture") && std::env::var_os("MOTLY_DEMO_VIEW").is_some());
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("MotlySCL")
        .with_decorations(!frameless_win)
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([860.0, 540.0]);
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
                cc,
                rt_handle,
                cfg_path,
                cache_dir,
                log_path,
                cfg,
            )))
        }),
    )
}
