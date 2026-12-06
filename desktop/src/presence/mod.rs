pub mod discord;
pub mod scrobble;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};

use crate::api::MOTLY_AUTH_API_HOST;
use crate::config::{AppConfig, ArtworkMode, normalize_oauth_api_host};
use crate::models::Track;

use self::discord::{
    DiscordCmd, PresenceSnapshot, PresenceTrack, normalize_client_id, run_discord_worker,
};
use self::scrobble::{ScrobbleCmd, ScrobbleConfig, run_scrobble_worker};

const CMD_CHANNEL_CAP: usize = 32;

struct PresenceInner {
    rt: tokio::runtime::Handle,
    http: reqwest::Client,
    discord_tx: Option<mpsc::Sender<DiscordCmd>>,
    scrobble_tx: Option<mpsc::Sender<ScrobbleCmd>>,
    discord_client_id: String,
    scrobble_cfg: ScrobbleConfig,
    latest_snapshot: PresenceSnapshot,
}

impl Drop for PresenceInner {
    fn drop(&mut self) {
        if let Some(tx) = self.discord_tx.take() {
            let _ = tx.try_send(DiscordCmd::Shutdown(None));
        }
        if let Some(tx) = self.scrobble_tx.take() {
            let _ = tx.try_send(ScrobbleCmd::Shutdown(None));
        }
    }
}

#[derive(Clone)]
pub struct PresenceController {
    inner: Arc<Mutex<PresenceInner>>,
}

impl PresenceController {
    pub fn new(rt: tokio::runtime::Handle, http: reqwest::Client, config: &AppConfig) -> Self {
        let inner = PresenceInner {
            rt,
            http,
            discord_tx: None,
            scrobble_tx: None,
            discord_client_id: normalize_client_id(config.discord_client_id.as_deref()),
            scrobble_cfg: scrobble_config_from_app(config),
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

        let next_scrobble = scrobble_config_from_app(config);
        if next_scrobble.has_active_sink() {
            if let Some(tx) = g.scrobble_tx.clone() {
                if next_scrobble != g.scrobble_cfg {
                    g.scrobble_cfg = next_scrobble.clone();
                    let _ = tx.try_send(ScrobbleCmd::UpdateConfig(next_scrobble));
                }
            } else {
                g.scrobble_cfg = next_scrobble.clone();
                let (tx, rx) = mpsc::channel(CMD_CHANNEL_CAP);
                let http = g.http.clone();
                let init_snap = g.latest_snapshot.clone();
                g.rt.spawn(run_scrobble_worker(http, rx, next_scrobble, init_snap));
                g.scrobble_tx = Some(tx);
            }
        } else {
            g.scrobble_cfg = next_scrobble;
            if let Some(tx) = g.scrobble_tx.take() {
                let _ = tx.try_send(ScrobbleCmd::Shutdown(None));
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
            let _ = tx.try_send(DiscordCmd::Update(next.clone()));
        }
        if let Some(ref tx) = g.scrobble_tx {
            let _ = tx.try_send(ScrobbleCmd::UpdatePlayback(next));
        }
    }

    pub fn shutdown(&self) {
        let (rt, discord_ack, scrobble_ack) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let d_ack = g.discord_tx.take().and_then(|tx| {
                let (ack_tx, ack_rx) = oneshot::channel();
                if tx.try_send(DiscordCmd::Shutdown(Some(ack_tx))).is_ok() {
                    Some(ack_rx)
                } else {
                    None
                }
            });
            let s_ack = g.scrobble_tx.take().and_then(|tx| {
                let (ack_tx, ack_rx) = oneshot::channel();
                if tx.try_send(ScrobbleCmd::Shutdown(Some(ack_tx))).is_ok() {
                    Some(ack_rx)
                } else {
                    None
                }
            });
            (g.rt.clone(), d_ack, s_ack)
        };

        // Only block briefly when invoked from outside the Tokio runtime (e.g., eframe on_exit).
        if tokio::runtime::Handle::try_current().is_err() {
            if let Some(rx) = discord_ack {
                let _ = rt.block_on(tokio::time::timeout(Duration::from_millis(450), rx));
            }
            if let Some(rx) = scrobble_ack {
                let _ = rt.block_on(tokio::time::timeout(Duration::from_millis(200), rx));
            }
        }
    }
}

fn scrobble_config_from_app(config: &AppConfig) -> ScrobbleConfig {
    let api_host = config
        .oauth_api_host
        .as_deref()
        .and_then(normalize_oauth_api_host)
        .filter(|h| h == MOTLY_AUTH_API_HOST)
        .unwrap_or_else(|| MOTLY_AUTH_API_HOST.to_string());
    ScrobbleConfig {
        enable_scrobbling: config.enable_scrobbling,
        lastfm_enabled: config.lastfm_enabled,
        lastfm_session_key: config.lastfm_session_key.clone(),
        listenbrainz_enabled: config.listenbrainz_enabled,
        listenbrainz_token: config.listenbrainz_token.clone(),
        api_host,
    }
}
