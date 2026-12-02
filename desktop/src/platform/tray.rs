use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crossbeam_channel::Sender;

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleWindow,
    PlayPause,
    Next,
    Previous,
    Quit,
}

#[cfg(target_os = "windows")]
mod win {
    use super::*;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        PostMessageW, SetForegroundWindow, ShowWindow, SW_HIDE, SW_RESTORE, SW_SHOW, WM_CLOSE,
    };

    const ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");

    pub struct TrayController {
        _tray: TrayIcon,
        hwnd: isize,
        visible: Arc<AtomicBool>,
        quit_flag: Arc<AtomicBool>,
    }

    impl TrayController {
        pub fn init(
            hwnd: Option<isize>,
            action_tx: Sender<TrayAction>,
            repaint: Arc<dyn Fn() + Send + Sync>,
        ) -> Option<Self> {
            let hwnd = hwnd?;
            let img = image::load_from_memory(ICON_PNG).ok()?.into_rgba8();
            let (w, h) = img.dimensions();
            let icon = Icon::from_rgba(img.into_raw(), w, h).ok()?;

            let menu = Menu::new();
            let item_toggle = MenuItem::new("Show / Hide", true, None);
            let item_play = MenuItem::new("Play / Pause", true, None);
            let item_next = MenuItem::new("Next Track", true, None);
            let item_prev = MenuItem::new("Previous Track", true, None);
            let item_quit = MenuItem::new("Quit", true, None);

            let id_toggle = item_toggle.id().clone();
            let id_play = item_play.id().clone();
            let id_next = item_next.id().clone();
            let id_prev = item_prev.id().clone();
            let id_quit = item_quit.id().clone();

            let _ = menu.append(&item_toggle);
            let _ = menu.append(&PredefinedMenuItem::separator());
            let _ = menu.append(&item_play);
            let _ = menu.append(&item_next);
            let _ = menu.append(&item_prev);
            let _ = menu.append(&PredefinedMenuItem::separator());
            let _ = menu.append(&item_quit);

            let tray = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip("MotlySCL")
                .with_icon(icon)
                .with_menu_on_left_click(false)
                .build()
                .ok()?;

            let visible = Arc::new(AtomicBool::new(true));
            let quit_flag = Arc::new(AtomicBool::new(false));

            let vis_click = visible.clone();
            let tx_click = action_tx.clone();
            let repaint_click = repaint.clone();
            TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    toggle_hwnd(hwnd, &vis_click);
                    let _ = tx_click.send(TrayAction::ToggleWindow);
                    repaint_click();
                }
            }));

            let vis_menu = visible.clone();
            let quit_menu = quit_flag.clone();
            MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                if event.id == id_toggle {
                    toggle_hwnd(hwnd, &vis_menu);
                    let _ = action_tx.send(TrayAction::ToggleWindow);
                    repaint();
                } else if event.id == id_play {
                    let _ = action_tx.send(TrayAction::PlayPause);
                    repaint();
                } else if event.id == id_next {
                    let _ = action_tx.send(TrayAction::Next);
                    repaint();
                } else if event.id == id_prev {
                    let _ = action_tx.send(TrayAction::Previous);
                    repaint();
                } else if event.id == id_quit {
                    quit_menu.store(true, Ordering::Release);
                    let _ = action_tx.send(TrayAction::Quit);
                    // Wake hidden Win32 window message pump immediately so exit runs cleanly.
                    unsafe {
                        PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0);
                    }
                    repaint();
                }
            }));

            Some(Self {
                _tray: tray,
                hwnd,
                visible,
                quit_flag,
            })
        }

        pub fn hide(&self) {
            hide_hwnd(self.hwnd, &self.visible);
        }

        pub fn is_visible(&self) -> bool {
            self.visible.load(Ordering::Acquire)
        }

        pub fn quit_requested(&self) -> bool {
            self.quit_flag.load(Ordering::Acquire)
        }
    }

    fn hide_hwnd(hwnd: isize, visible: &AtomicBool) {
        unsafe {
            ShowWindow(hwnd as HWND, SW_HIDE);
            // Encourage Windows to trim idle pages when minimized to system tray.
            SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        }
        visible.store(false, Ordering::Release);
    }

    fn show_hwnd(hwnd: isize, visible: &AtomicBool) {
        unsafe {
            ShowWindow(hwnd as HWND, SW_SHOW);
            ShowWindow(hwnd as HWND, SW_RESTORE);
            SetForegroundWindow(hwnd as HWND);
        }
        visible.store(true, Ordering::Release);
    }

    fn toggle_hwnd(hwnd: isize, visible: &AtomicBool) {
        if visible.load(Ordering::Acquire) {
            hide_hwnd(hwnd, visible);
        } else {
            show_hwnd(hwnd, visible);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod stub {
    use super::*;

    pub struct TrayController {
        visible: Arc<AtomicBool>,
        quit_flag: Arc<AtomicBool>,
    }

    impl TrayController {
        pub fn init(
            _hwnd: Option<isize>,
            _action_tx: Sender<TrayAction>,
            _repaint: Arc<dyn Fn() + Send + Sync>,
        ) -> Option<Self> {
            Some(Self {
                visible: Arc::new(AtomicBool::new(true)),
                quit_flag: Arc::new(AtomicBool::new(false)),
            })
        }

        pub fn hide(&self) {
            self.visible.store(false, Ordering::Release);
        }

        pub fn is_visible(&self) -> bool {
            self.visible.load(Ordering::Acquire)
        }

        pub fn quit_requested(&self) -> bool {
            self.quit_flag.load(Ordering::Acquire)
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub use stub::TrayController;
#[cfg(target_os = "windows")]
pub use win::TrayController;
