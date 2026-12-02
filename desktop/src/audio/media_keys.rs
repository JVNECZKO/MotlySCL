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

        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<MediaCmd>();
        let hwnd_val = hwnd.map(|p| p as usize);

        std::thread::Builder::new()
            .name("media-controls".into())
            .spawn(move || {
                let config = PlatformConfig {
                    display_name: "MotlySCL",
                    dbus_name: "motly_scl",
                    hwnd: hwnd_val.map(|addr| addr as *mut std::ffi::c_void),
                };

                let Ok(mut controls) = MediaControls::new(config) else {
                    return;
                };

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
                        MediaControlEvent::Seek(dir) => Some(MediaAction::SeekRelative(match dir {
                            SeekDirection::Forward => 10.0,
                            SeekDirection::Backward => -10.0,
                        })),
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
                            let _ = controls.set_metadata(MediaMetadata {
                                title: Some(&title),
                                artist: Some(&artist),
                                duration: if duration_secs > 0.0 {
                                    Some(Duration::from_secs_f64(duration_secs))
                                } else {
                                    None
                                },
                                ..Default::default()
                            });
                        }
                        MediaCmd::SetPlaying {
                            playing,
                            position_secs,
                        } => {
                            let progress = Some(MediaPosition(Duration::from_secs_f64(
                                position_secs.max(0.0),
                            )));
                            let state = if playing {
                                MediaPlayback::Playing { progress }
                            } else {
                                MediaPlayback::Paused { progress }
                            };
                            let _ = controls.set_playback(state);
                        }
                    }
                }
            })
            .ok();

        Self { tx: Some(cmd_tx) }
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
