pub mod runner;
pub mod secrets;
pub mod single_instance;
pub mod tray;
#[cfg(target_os = "macos")]
pub mod macos_app;
#[cfg(target_os = "windows")]
pub mod win_frameless;

pub use runner::{run_native_app, NativeApp, NativeWindowConfig};
pub use single_instance::{acquire_or_activate, ActivateSlot, InstanceOutcome};
pub use tray::{TrayAction, TrayController};
