#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod artwork;
mod audio;
mod cast;
mod config;
mod history;
mod i18n;
mod models;
mod platform;
mod ui;
mod updater;

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

fn load_window_icon() -> Option<(Vec<u8>, u32, u32)> {
    let decoded = image::load_from_memory(APP_ICON_PNG).ok()?;
    let small = image::imageops::resize(
        &decoded.to_rgba8(),
        64,
        64,
        image::imageops::FilterType::Triangle,
    );
    Some((small.into_raw(), 64, 64))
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

#[cfg(target_os = "linux")]
fn select_linux_window_backend() {
    let force_wayland = std::env::var("MOTLY_FORCE_WAYLAND").is_ok_and(|value| value == "1");
    let wayland_available = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let xwayland_available = std::env::var_os("DISPLAY").is_some();

    // Prefer XWayland when both backends exist. This avoids compositor-specific
    // Wayland resize/maximize hangs while retaining native Wayland-only support.
    if !force_wayland && wayland_available && xwayland_available {
        std::env::remove_var("WAYLAND_DISPLAY");
    }
}

#[cfg(not(target_os = "linux"))]
fn select_linux_window_backend() {}

fn main() -> Result<(), String> {
    select_linux_window_backend();

    let (cfg_path, cache_dir) = config::resolve_app_paths();
    let log_path = cfg_path
        .parent()
        .map(|p| p.join("crash.log"))
        .unwrap_or_else(|| PathBuf::from("crash.log"));
    install_panic_logger(log_path.clone());

    let activate_slot = platform::ActivateSlot::new();
    let demo_capture_active =
        cfg!(feature = "demo-capture") && std::env::var_os("MOTLY_DEMO_VIEW").is_some();
    let _instance_guard = if demo_capture_active {
        None
    } else {
        match platform::acquire_or_activate(&cfg_path, activate_slot.clone()) {
            Ok(platform::InstanceOutcome::Primary(guard)) => Some(guard),
            Ok(platform::InstanceOutcome::ActivatedExisting) => return Ok(()),
            Err(_) => None,
        }
    };

    let cfg = config::AppConfig::load_from(&cfg_path);

    // Compact Tokio pools (512 KB thread stack saves ~8 MB virtual/RSS overhead).
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(2)
        .thread_stack_size(512 * 1024)
        .enable_all()
        .build()
        .expect("failed to build Tokio runtime");

    let frameless_win = (cfg!(target_os = "windows") && cfg.frameless_titlebar)
        || (cfg!(feature = "demo-capture") && std::env::var_os("MOTLY_DEMO_VIEW").is_some());

    let win_cfg = platform::NativeWindowConfig {
        title: "MotlySCL".to_string(),
        inner_size: [1180.0, 760.0],
        min_inner_size: [620.0, 400.0],
        decorations: !frameless_win,
        icon_rgba: load_window_icon(),
    };

    let rt_handle = rt.handle().clone();
    let window_hidden = Arc::new(AtomicBool::new(false));
    let hidden_flag = window_hidden.clone();

    platform::run_native_app(
        win_cfg,
        window_hidden,
        Some(activate_slot),
        Box::new(move |egui_ctx, window, wake_tray| {
            Box::new(ui::MotlyApp::new(
                egui_ctx,
                window,
                hidden_flag,
                wake_tray,
                rt_handle,
                cfg_path,
                cache_dir,
                log_path,
                cfg,
            ))
        }),
    )
}
