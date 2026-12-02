use crossbeam_channel::Sender;

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, Clone)]
pub enum MediaAction {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    SeekTo(f64),
    SeekRelative(f64),
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, Clone)]
pub enum MediaCmd {
    SetMetadata {
        title: String,
        artist: String,
        duration_secs: f64,
    },
    SetPlaying {
        playing: bool,
        position_secs: f64,
    },
}

#[derive(Clone)]
pub struct MediaController {
    tx: Option<std::sync::mpsc::Sender<MediaCmd>>,
}

#[cfg(target_os = "windows")]
fn safe_secs(secs: f64) -> f64 {
    if secs.is_finite() {
        secs.clamp(0.0, 86_400.0)
    } else {
        0.0
    }
}

impl MediaController {
    #[cfg(target_os = "windows")]
    pub fn start(
        hwnd: Option<*mut std::ffi::c_void>,
        action_tx: Sender<MediaAction>,
        repaint: std::sync::Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        use std::time::Duration;

        use souvlaki::{
            MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
            PlatformConfig, SeekDirection,
        };
        use windows_sys::Win32::System::Com::{
            CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED,
        };

        // Guard against missing HWND: souvlaki calls `config.hwnd.expect(...)` on Windows!
        let Some(hwnd_raw) = hwnd else {
            return Self { tx: None };
        };
        let hwnd_addr = hwnd_raw as usize;
        if hwnd_addr == 0 {
            return Self { tx: None };
        }

        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<MediaCmd>();

        let spawned = std::thread::Builder::new()
            .name("media-controls".into())
            .spawn(move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                    let hr = unsafe {
                        CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32)
                    };
                    let com_init = hr >= 0;

                    let config = PlatformConfig {
                        display_name: "MotlySCL",
                        dbus_name: "motly_scl",
                        hwnd: Some(hwnd_addr as *mut std::ffi::c_void),
                    };

                    if let Ok(mut controls) = MediaControls::new(config) {
                        let _ = controls.attach(move |event: MediaControlEvent| {
                            let mapped = match event {
                                MediaControlEvent::Play => Some(MediaAction::Play),
                                MediaControlEvent::Pause => Some(MediaAction::Pause),
                                MediaControlEvent::Toggle => Some(MediaAction::Toggle),
                                MediaControlEvent::Next => Some(MediaAction::Next),
                                MediaControlEvent::Previous => Some(MediaAction::Previous),
                                MediaControlEvent::SetPosition(MediaPosition(dur)) => {
                                    Some(MediaAction::SeekTo(dur.as_secs_f64()))
                                }
                                MediaControlEvent::Seek(dir) => {
                                    Some(MediaAction::SeekRelative(match dir {
                                        SeekDirection::Forward => 10.0,
                                        SeekDirection::Backward => -10.0,
                                    }))
                                }
                                _ => None,
                            };
                            if let Some(action) = mapped {
                                let _ = action_tx.send(action);
                                repaint();
                            }
                        });

                        while let Ok(cmd) = cmd_rx.recv() {
                            match cmd {
                                MediaCmd::SetMetadata {
                                    title,
                                    artist,
                                    duration_secs,
                                } => {
                                    let dur = safe_secs(duration_secs);
                                    let _ = controls.set_metadata(MediaMetadata {
                                        title: Some(&title),
                                        artist: Some(&artist),
                                        duration: (dur > 0.0)
                                            .then(|| Duration::from_secs_f64(dur)),
                                        ..Default::default()
                                    });
                                }
                                MediaCmd::SetPlaying {
                                    playing,
                                    position_secs,
                                } => {
                                    let pos = safe_secs(position_secs);
                                    let progress =
                                        Some(MediaPosition(Duration::from_secs_f64(pos)));
                                    let state = if playing {
                                        MediaPlayback::Playing { progress }
                                    } else {
                                        MediaPlayback::Paused { progress }
                                    };
                                    let _ = controls.set_playback(state);
                                }
                            }
                        }
                    }

                    if com_init {
                        unsafe {
                            CoUninitialize();
                        }
                    }
                }));
            });

        if spawned.is_ok() {
            Self { tx: Some(cmd_tx) }
        } else {
            Self { tx: None }
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn start(
        _hwnd: Option<*mut std::ffi::c_void>,
        _action_tx: Sender<MediaAction>,
        _repaint: std::sync::Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self { tx: None }
    }

    pub fn set_metadata(&self, title: &str, artist: &str, duration_secs: f64) {
        if let Some(ref tx) = self.tx {
            let _ = tx.send(MediaCmd::SetMetadata {
                title: title.to_string(),
                artist: artist.to_string(),
                duration_secs,
            });
        }
    }

    pub fn set_playback(&self, playing: bool, position_secs: f64) {
        if let Some(ref tx) = self.tx {
            let _ = tx.send(MediaCmd::SetPlaying {
                playing,
                position_secs,
            });
        }
    }
}
