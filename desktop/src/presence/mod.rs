pub mod discord;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};

use crate::config::{AppConfig, ArtworkMode};
use crate::models::Track;

use self::discord::{
    DiscordCmd, PresenceSnapshot, PresenceTrack, normalize_client_id, run_discord_worker,
};

const CMD_CHANNEL_CAP: usize = 32;

struct PresenceInner {
    rt: tokio::runtime::Handle,
    discord_tx: Option<mpsc::Sender<DiscordCmd>>,
    discord_client_id: String,
    latest_snapshot: PresenceSnapshot,
}

impl Drop for PresenceInner {
    fn drop(&mut self) {
        if let Some(tx) = self.discord_tx.take() {
            let _ = tx.try_send(DiscordCmd::Shutdown(None));
        }
    }
}

#[derive(Clone)]
pub struct PresenceController {
    inner: Arc<Mutex<PresenceInner>>,
}

impl PresenceController {
    pub fn new(rt: tokio::runtime::Handle, config: &AppConfig) -> Self {
        let inner = PresenceInner {
            rt,
            discord_tx: None,
            discord_client_id: normalize_client_id(config.discord_client_id.as_deref()),
            latest_snapshot: PresenceSnapshot {
                artwork_off: config.artwork_mode == ArtworkMode::Off,
                ..PresenceSnapshot::default()
            },
        };
        let ctrl = Self {
            inner: Arc::new(Mutex::new(inner)),
        };
        ctrl.sync_config(config);
        ctrl
    }

    pub fn sync_config(&self, config: &AppConfig) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let next_client_id = normalize_client_id(config.discord_client_id.as_deref());
        let artwork_off = config.artwork_mode == ArtworkMode::Off;
        if g.latest_snapshot.artwork_off != artwork_off {
            g.latest_snapshot.artwork_off = artwork_off;
            if let Some(ref tx) = g.discord_tx {
                let _ = tx.try_send(DiscordCmd::Update(g.latest_snapshot.clone()));
            }
        }

        if config.enable_discord_rpc {
            if let Some(tx) = g.discord_tx.clone() {
                if next_client_id != g.discord_client_id {
                    g.discord_client_id = next_client_id.clone();
                    let _ = tx.try_send(DiscordCmd::SetClientId(next_client_id));
                }
            } else {
                g.discord_client_id = next_client_id.clone();
                let (tx, rx) = mpsc::channel(CMD_CHANNEL_CAP);
                let init_snap = g.latest_snapshot.clone();
                g.rt.spawn(run_discord_worker(rx, next_client_id, init_snap));
                g.discord_tx = Some(tx);
            }
        } else {
            g.discord_client_id = next_client_id;
            if let Some(tx) = g.discord_tx.take() {
                let _ = tx.try_send(DiscordCmd::Shutdown(None));
            }
        }
    }

    pub fn update_playback(
        &self,
        track: Option<&Track>,
        is_playing: bool,
        position_secs: f64,
        is_preview: bool,
        artwork_off: bool,
    ) {
        let next = PresenceSnapshot {
            track: track.map(|t| PresenceTrack {
                track_id: t.id,
                title: t.title.clone(),
                artist: t.artist.clone(),
                duration_ms: t.duration_ms,
                artwork_url: t.artwork_url.clone(),
                permalink_url: t.permalink_url.clone(),
            }),
            is_playing,
            position_secs: position_secs.max(0.0),
            is_preview,
            artwork_off,
        };

        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.latest_snapshot = next.clone();

        if let Some(ref tx) = g.discord_tx {
            let _ = tx.try_send(DiscordCmd::Update(next));
        }
    }

    pub fn shutdown(&self) {
        let (rt, discord_ack) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let d_ack = g.discord_tx.take().and_then(|tx| {
                let (ack_tx, ack_rx) = oneshot::channel();
                if tx.try_send(DiscordCmd::Shutdown(Some(ack_tx))).is_ok() {
                    Some(ack_rx)
                } else {
                    None
                }
            });
            (g.rt.clone(), d_ack)
        };

        // Only block briefly when invoked from outside the Tokio runtime (e.g., eframe on_exit).
        if tokio::runtime::Handle::try_current().is_err() {
            if let Some(rx) = discord_ack {
                let _ = rt.block_on(tokio::time::timeout(Duration::from_millis(450), rx));
            }
        }
    }
}
