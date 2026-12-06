use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossbeam_channel::Sender;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

use crate::api::MOTLY_AUTH_API_HOST;
use crate::config::normalize_oauth_api_host;
use crate::models::AppEvent;

use super::discord::{PresenceSnapshot, PresenceTrack};

pub const LISTENBRAINZ_API_BASE: &str = "https://api.listenbrainz.org";
const NOW_PLAYING_DEBOUNCE: Duration = Duration::from_secs(2);
const MIN_SCROBBLE_TRACK_MS: u64 = 30_000;
const MAX_SCROBBLE_THRESHOLD_SECS: f64 = 240.0;
const MAX_PENDING_SCROBBLES: usize = 32;
const MAX_RETRY_ATTEMPTS: u8 = 5;
const HTTP_TIMEOUT: Duration = Duration::from_secs(8);
const LASTFM_LOGIN_TIMEOUT_SECS: u64 = 180;
const LASTFM_POLL_INTERVAL: Duration = Duration::from_millis(1500);

#[derive(Clone, PartialEq, Eq)]
pub struct ScrobbleConfig {
    pub enable_scrobbling: bool,
    pub lastfm_enabled: bool,
    pub lastfm_session_key: Option<String>,
    pub listenbrainz_enabled: bool,
    pub listenbrainz_token: Option<String>,
    pub api_host: String,
}

impl fmt::Debug for ScrobbleConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScrobbleConfig")
            .field("enable_scrobbling", &self.enable_scrobbling)
            .field("lastfm_enabled", &self.lastfm_enabled)
            .field("lastfm_session_key_set", &self.lastfm_session_key.is_some())
            .field("listenbrainz_enabled", &self.listenbrainz_enabled)
            .field(
                "listenbrainz_token_set",
                &self.listenbrainz_token.is_some(),
            )
            .field("api_host", &self.api_host)
            .finish()
    }
}

impl ScrobbleConfig {
    pub fn has_active_sink(&self) -> bool {
        self.enable_scrobbling && (self.lastfm_ready() || self.listenbrainz_ready())
    }

    pub fn lastfm_ready(&self) -> bool {
        self.enable_scrobbling
            && self.lastfm_enabled
            && self
                .lastfm_session_key
                .as_deref()
                .is_some_and(|k| !k.trim().is_empty())
    }

    pub fn listenbrainz_ready(&self) -> bool {
        self.enable_scrobbling
            && self.listenbrainz_enabled
            && self
                .listenbrainz_token
                .as_deref()
                .is_some_and(|t| !t.trim().is_empty())
    }
}

#[derive(Debug)]
pub enum ScrobbleCmd {
    UpdatePlayback(PresenceSnapshot),
    UpdateConfig(ScrobbleConfig),
    Shutdown(Option<oneshot::Sender<()>>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ScrobbleTrack {
    track_id: u64,
    artist: String,
    title: String,
    duration_secs: u64,
    origin_url: Option<String>,
}

impl ScrobbleTrack {
    fn from_presence(track: &PresenceTrack) -> Option<Self> {
        let title = track.title.trim();
        if title.is_empty() {
            return None;
        }
        let artist = if track.artist.trim().is_empty() {
            "Unknown Artist".to_string()
        } else {
            track.artist.trim().to_string()
        };
        Some(Self {
            track_id: track.track_id,
            artist,
            title: title.to_string(),
            duration_secs: track.duration_ms / 1000,
            origin_url: track
                .permalink_url
                .as_deref()
                .map(str::trim)
                .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
                .map(str::to_string),
        })
    }

    fn same_identity(&self, other: &Self) -> bool {
        self.track_id == other.track_id && self.title == other.title && self.artist == other.artist
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TimerKind {
    NowPlaying,
    Scrobble,
}

#[derive(Clone, Debug)]
struct PendingScrobble {
    track: ScrobbleTrack,
    listened_at: i64,
    need_lastfm: bool,
    need_listenbrainz: bool,
    attempts: u8,
}

/// Pure monotonic playback tracker for accurate scrobble thresholds (no polling timer).
#[derive(Debug, Default)]
struct ScrobbleTracker {
    track: Option<ScrobbleTrack>,
    duration_ms: u64,
    started_unix: i64,
    accumulated_secs: f64,
    play_resumed_at: Option<Instant>,
    now_playing_due: Option<Instant>,
    now_playing_sent: bool,
    scrobbled: bool,
}

impl ScrobbleTracker {
    fn current_elapsed_secs(&self, now: Instant) -> f64 {
        let running = self
            .play_resumed_at
            .map(|t| now.saturating_duration_since(t).as_secs_f64())
            .unwrap_or(0.0);
        self.accumulated_secs + running
    }

    fn scrobble_threshold_secs(&self) -> Option<f64> {
        if self.duration_ms < MIN_SCROBBLE_TRACK_MS {
            return None;
        }
        let dur_secs = self.duration_ms as f64 / 1000.0;
        Some((dur_secs * 0.5).min(MAX_SCROBBLE_THRESHOLD_SECS))
    }

    fn clear(&mut self) {
        self.track = None;
        self.duration_ms = 0;
        self.started_unix = 0;
        self.accumulated_secs = 0.0;
        self.play_resumed_at = None;
        self.now_playing_due = None;
        self.now_playing_sent = false;
        self.scrobbled = false;
    }

    fn on_snapshot(&mut self, snapshot: &PresenceSnapshot, now: Instant, now_unix: i64) {
        if let Some(resumed) = self.play_resumed_at.take() {
            self.accumulated_secs += now.saturating_duration_since(resumed).as_secs_f64();
        }

        if snapshot.is_preview {
            self.clear();
            return;
        }
        let Some(ref ptrack) = snapshot.track else {
            self.clear();
            return;
        };
        let Some(parsed) = ScrobbleTrack::from_presence(ptrack) else {
            self.clear();
            return;
        };

        let replayed_after_scrobble = self.scrobbled
            && snapshot.position_secs <= 3.0
            && snapshot.is_playing
            && self
                .track
                .as_ref()
                .is_some_and(|t| t.same_identity(&parsed));
        let same_track = self
            .track
            .as_ref()
            .is_some_and(|t| t.same_identity(&parsed));

        if !same_track || replayed_after_scrobble {
            self.track = Some(parsed);
            self.duration_ms = ptrack.duration_ms;
            self.started_unix = now_unix.max(1);
            self.accumulated_secs = 0.0;
            self.now_playing_sent = false;
            self.scrobbled = false;
            self.now_playing_due = None;
        } else {
            self.duration_ms = ptrack.duration_ms;
        }

        if snapshot.is_playing {
            self.play_resumed_at = Some(now);
            if !self.now_playing_sent && self.now_playing_due.is_none() {
                self.now_playing_due = Some(now + NOW_PLAYING_DEBOUNCE);
            }
        } else {
            self.now_playing_due = None;
        }
    }

    fn next_deadline(&self) -> Option<(Instant, TimerKind)> {
        let resumed = self.play_resumed_at?;
        let mut best: Option<(Instant, TimerKind)> = None;
        if let Some(np_due) = self.now_playing_due {
            best = Some((np_due, TimerKind::NowPlaying));
        }
        if !self.scrobbled {
            if let Some(thresh) = self.scrobble_threshold_secs() {
                let rem = (thresh - self.accumulated_secs).max(0.0);
                let scrobble_due = resumed + Duration::from_secs_f64(rem);
                if best.is_none_or(|(d, _)| scrobble_due < d) {
                    best = Some((scrobble_due, TimerKind::Scrobble));
                }
            }
        }
        best
    }

    fn take_now_playing(&mut self) -> Option<ScrobbleTrack> {
        self.now_playing_due = None;
        if self.now_playing_sent {
            return None;
        }
        let track = self.track.clone()?;
        self.now_playing_sent = true;
        Some(track)
    }

    fn take_scrobble(
        &mut self,
        now: Instant,
        now_unix: i64,
        cfg: &ScrobbleConfig,
    ) -> Option<PendingScrobble> {
        if self.scrobbled {
            return None;
        }
        let thresh = self.scrobble_threshold_secs()?;
        if self.current_elapsed_secs(now) + 0.05 < thresh {
            return None;
        }
        let track = self.track.clone()?;
        self.scrobbled = true;
        let listened_at = if self.started_unix > 0 {
            self.started_unix
        } else {
            now_unix.max(1)
        };
        if !cfg.has_active_sink() {
            return None;
        }
        Some(PendingScrobble {
            track,
            listened_at,
            need_lastfm: cfg.lastfm_ready(),
            need_listenbrainz: cfg.listenbrainz_ready(),
            attempts: 0,
        })
    }
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

async fn send_lastfm_now_playing(
    http: &reqwest::Client,
    cfg: &ScrobbleConfig,
    track: &ScrobbleTrack,
) {
    let Some(sk) = cfg.lastfm_session_key.as_deref() else {
        return;
    };
    if !cfg.lastfm_ready() {
        return;
    }
    let url = format!("{}/lastfm/now-playing", cfg.api_host.trim_end_matches('/'));
    let _ = http
        .post(&url)
        .json(&json!({
            "session_key": sk,
            "artist": track.artist,
            "track": track.title,
            "duration_secs": track.duration_secs.min(86_400),
        }))
        .timeout(HTTP_TIMEOUT)
        .send()
        .await;
}

async fn send_listenbrainz_now_playing(
    http: &reqwest::Client,
    cfg: &ScrobbleConfig,
    track: &ScrobbleTrack,
) {
    let Some(token) = cfg.listenbrainz_token.as_deref() else {
        return;
    };
    if !cfg.listenbrainz_ready() {
        return;
    }
    let url = format!("{LISTENBRAINZ_API_BASE}/1/submit-listens");
    let body = build_listenbrainz_payload_for_track("playing_now", None, track);
    let _ = http
        .post(&url)
        .header("Authorization", format!("Token {}", token.trim()))
        .json(&body)
        .timeout(HTTP_TIMEOUT)
        .send()
        .await;
}

pub fn build_listenbrainz_payload(
    listen_type: &str,
    listened_at: Option<i64>,
    track_meta_args: &ScrobbleTrackRef<'_>,
) -> serde_json::Value {
    let mut additional = serde_json::Map::new();
    additional.insert("media_player".to_string(), json!("MotlySCL"));
    additional.insert("submission_client".to_string(), json!("MotlySCL"));
    if track_meta_args.duration_secs > 0 {
        additional.insert(
            "duration_ms".to_string(),
            json!(track_meta_args.duration_secs.saturating_mul(1000)),
        );
    }
    if let Some(url) = track_meta_args.origin_url {
        additional.insert("origin_url".to_string(), json!(url));
    }
    let mut item = serde_json::Map::new();
    if let Some(ts) = listened_at {
        item.insert("listened_at".to_string(), json!(ts));
    }
    item.insert(
        "track_metadata".to_string(),
        json!({
            "artist_name": track_meta_args.artist,
            "track_name": track_meta_args.title,
            "additional_info": serde_json::Value::Object(additional),
        }),
    );
    json!({
        "listen_type": listen_type,
        "payload": [serde_json::Value::Object(item)],
    })
}

pub struct ScrobbleTrackRef<'a> {
    pub artist: &'a str,
    pub title: &'a str,
    pub duration_secs: u64,
    pub origin_url: Option<&'a str>,
}

impl ScrobbleTrack {
    fn as_ref(&self) -> ScrobbleTrackRef<'_> {
        ScrobbleTrackRef {
            artist: &self.artist,
            title: &self.title,
            duration_secs: self.duration_secs,
            origin_url: self.origin_url.as_deref(),
        }
    }
}

fn build_listenbrainz_payload_for_track(
    listen_type: &str,
    listened_at: Option<i64>,
    track: &ScrobbleTrack,
) -> serde_json::Value {
    let r = track.as_ref();
    build_listenbrainz_payload(listen_type, listened_at, &r)
}

async fn send_lastfm_scrobble_one(
    http: &reqwest::Client,
    cfg: &ScrobbleConfig,
    item: &PendingScrobble,
) -> SinkDelivery {
    if !cfg.lastfm_ready() {
        return SinkDelivery::Drop;
    }
    let Some(sk) = cfg.lastfm_session_key.as_deref() else {
        return SinkDelivery::Drop;
    };
    let url = format!("{}/lastfm/scrobble", cfg.api_host.trim_end_matches('/'));
    match http
        .post(&url)
        .json(&json!({
            "session_key": sk,
            "artist": item.track.artist,
            "track": item.track.title,
            "duration_secs": item.track.duration_secs.min(86_400),
            "timestamp": item.listened_at,
        }))
        .timeout(HTTP_TIMEOUT)
        .send()
        .await
    {
        Ok(resp) => {
            let status = resp.status();
            if status.is_success() || status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::BAD_REQUEST {
                SinkDelivery::DoneOrPermanent
            } else {
                SinkDelivery::Retry
            }
        }
        Err(_) => SinkDelivery::Retry,
    }
}

async fn send_listenbrainz_scrobble_one(
    http: &reqwest::Client,
    cfg: &ScrobbleConfig,
    item: &PendingScrobble,
) -> SinkDelivery {
    if !cfg.listenbrainz_ready() {
        return SinkDelivery::Drop;
    }
    let Some(token) = cfg.listenbrainz_token.as_deref() else {
        return SinkDelivery::Drop;
    };
    let url = format!("{LISTENBRAINZ_API_BASE}/1/submit-listens");
    let body =
        build_listenbrainz_payload_for_track("single", Some(item.listened_at), &item.track);
    match http
        .post(&url)
        .header("Authorization", format!("Token {}", token.trim()))
        .json(&body)
        .timeout(HTTP_TIMEOUT)
        .send()
        .await
    {
        Ok(resp) => {
            let status = resp.status();
            if status.is_success()
                || status == reqwest::StatusCode::UNAUTHORIZED
                || status == reqwest::StatusCode::FORBIDDEN
                || status == reqwest::StatusCode::BAD_REQUEST
            {
                SinkDelivery::DoneOrPermanent
            } else {
                SinkDelivery::Retry
            }
        }
        Err(_) => SinkDelivery::Retry,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SinkDelivery {
    DoneOrPermanent,
    Drop,
    Retry,
}

async fn deliver_scrobble(
    http: &reqwest::Client,
    cfg: &ScrobbleConfig,
    item: &mut PendingScrobble,
) -> bool {
    if item.need_lastfm {
        match send_lastfm_scrobble_one(http, cfg, item).await {
            SinkDelivery::DoneOrPermanent | SinkDelivery::Drop => item.need_lastfm = false,
            SinkDelivery::Retry => {}
        }
    }
    if item.need_listenbrainz {
        match send_listenbrainz_scrobble_one(http, cfg, item).await {
            SinkDelivery::DoneOrPermanent | SinkDelivery::Drop => item.need_listenbrainz = false,
            SinkDelivery::Retry => {}
        }
    }
    !item.need_lastfm && !item.need_listenbrainz
}

fn push_retry(queue: &mut VecDeque<PendingScrobble>, mut item: PendingScrobble) {
    item.attempts = item.attempts.saturating_add(1);
    if item.attempts >= MAX_RETRY_ATTEMPTS {
        return;
    }
    if queue.len() >= MAX_PENDING_SCROBBLES {
        queue.pop_front();
    }
    queue.push_back(item);
}

pub async fn run_scrobble_worker(
    http: reqwest::Client,
    mut rx: mpsc::Receiver<ScrobbleCmd>,
    initial_cfg: ScrobbleConfig,
    initial_snapshot: PresenceSnapshot,
) {
    let mut cfg = initial_cfg;
    let mut tracker = ScrobbleTracker::default();
    let mut retry_queue: VecDeque<PendingScrobble> = VecDeque::new();
    let mut retry_due: Option<Instant> = None;

    tracker.on_snapshot(&initial_snapshot, Instant::now(), now_unix_secs());

    loop {
        let next_playback = tracker.next_deadline();
        let next_deadline = match (next_playback, retry_due) {
            (Some((pd, kind)), Some(rd)) => {
                if pd <= rd {
                    Some((pd, Some(kind)))
                } else {
                    Some((rd, None))
                }
            }
            (Some((pd, kind)), None) => Some((pd, Some(kind))),
            (None, Some(rd)) => Some((rd, None)),
            (None, None) => None,
        };

        let timer_fut = async {
            match next_deadline {
                Some((deadline, _)) => tokio::time::sleep_until(deadline).await,
                None => std::future::pending::<()>().await,
            }
        };

        tokio::select! {
            biased;
            cmd = rx.recv() => {
                let Some(cmd) = cmd else {
                    break;
                };
                match cmd {
                    ScrobbleCmd::UpdatePlayback(snap) => {
                        tracker.on_snapshot(&snap, Instant::now(), now_unix_secs());
                    }
                    ScrobbleCmd::UpdateConfig(next) => {
                        cfg = next;
                        if !cfg.has_active_sink() {
                            tracker.clear();
                            retry_queue.clear();
                            retry_due = None;
                        }
                    }
                    ScrobbleCmd::Shutdown(ack) => {
                        if let Some(tx) = ack {
                            let _ = tx.send(());
                        }
                        break;
                    }
                }
            }
            _ = timer_fut => {
                match next_deadline.and_then(|(_, kind)| kind) {
                    Some(TimerKind::NowPlaying) => {
                        if let Some(track) = tracker.take_now_playing() {
                            tokio::join!(
                                send_lastfm_now_playing(&http, &cfg, &track),
                                send_listenbrainz_now_playing(&http, &cfg, &track),
                            );
                        }
                    }
                    Some(TimerKind::Scrobble) => {
                        if let Some(mut item) = tracker.take_scrobble(Instant::now(), now_unix_secs(), &cfg) {
                            if !deliver_scrobble(&http, &cfg, &mut item).await {
                                let backoff = Duration::from_secs(30);
                                push_retry(&mut retry_queue, item);
                                retry_due = Some(Instant::now() + backoff);
                            }
                        }
                    }
                    None => {
                        retry_due = None;
                        let batch_len = retry_queue.len();
                        let mut any_failed = false;
                        let mut max_attempt = 1u8;
                        for _ in 0..batch_len {
                            let Some(mut item) = retry_queue.pop_front() else {
                                break;
                            };
                            if !deliver_scrobble(&http, &cfg, &mut item).await {
                                max_attempt = max_attempt.max(item.attempts + 1);
                                push_retry(&mut retry_queue, item);
                                any_failed = true;
                            }
                        }
                        if any_failed && !retry_queue.is_empty() {
                            let wait_secs = (30u64).saturating_mul(1u64 << (max_attempt.min(3) - 1));
                            retry_due = Some(Instant::now() + Duration::from_secs(wait_secs));
                        }
                    }
                }
            }
        }
    }
}

#[derive(Deserialize)]
struct LastFmStartLoginResp {
    url: String,
    #[serde(rename = "loginRequestId")]
    login_request_id: String,
}

#[derive(Deserialize)]
struct LastFmStatusResp {
    status: String,
    session_key: Option<String>,
    username: Option<String>,
    error: Option<String>,
}

fn lastfm_candidate_hosts(custom_host: Option<&str>) -> Vec<String> {
    let mut hosts = Vec::new();
    if let Some(h) = custom_host
        .and_then(normalize_oauth_api_host)
        .filter(|host| host == MOTLY_AUTH_API_HOST)
    {
        hosts.push(h);
    }
    let primary = MOTLY_AUTH_API_HOST.trim_end_matches('/').to_string();
    if !hosts.iter().any(|h| h == &primary) {
        hosts.push(primary);
    }
    hosts
}

/// Validates that a gateway-supplied Last.fm authorize URL strictly points to Last.fm's HTTPS auth endpoint.
pub fn is_valid_lastfm_authorize_url(raw: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw.trim()) else {
        return false;
    };
    parsed.scheme() == "https"
        && matches!(parsed.host_str(), Some("www.last.fm" | "last.fm"))
        && parsed.path().starts_with("/api/auth")
        && parsed.username().is_empty()
        && parsed.password().is_none()
}

pub async fn start_lastfm_browser_login(
    http: reqwest::Client,
    custom_host: Option<String>,
    auth_gen: u64,
    cancel: Arc<AtomicBool>,
    event_tx: Sender<AppEvent>,
    wake: Arc<dyn Fn() + Send + Sync>,
) {
    let candidates = lastfm_candidate_hosts(custom_host.as_deref());
    let mut started: Option<(String, LastFmStartLoginResp)> = None;
    let mut last_err = "Could not connect to Last.fm login gateway".to_string();

    for host in &candidates {
        if cancel.load(Ordering::Acquire) {
            return;
        }
        let url = format!("{host}/lastfm/login");
        match http.get(&url).timeout(HTTP_TIMEOUT).send().await {
            Ok(resp) if resp.status().is_success() => {
                match resp.json::<LastFmStartLoginResp>().await {
                    Ok(parsed) if !parsed.url.is_empty() && !parsed.login_request_id.is_empty() => {
                        if is_valid_lastfm_authorize_url(&parsed.url) {
                            started = Some((host.clone(), parsed));
                            break;
                        }
                        last_err =
                            "Invalid Last.fm authorization URL returned by gateway".to_string();
                    }
                    Ok(_) => last_err = "Invalid Last.fm gateway response".to_string(),
                    Err(e) => last_err = format!("Failed to parse Last.fm login URL: {e}"),
                }
            }
            Ok(resp) if resp.status() == reqwest::StatusCode::SERVICE_UNAVAILABLE => {
                last_err =
                    "Last.fm integration is not configured on this auth server yet".to_string();
            }
            Ok(resp) => {
                last_err = format!("Last.fm gateway HTTP {}", resp.status().as_u16());
            }
            Err(e) => {
                last_err = format!("Network error reaching {host}: {e}");
            }
        }
    }

    let Some((active_host, login)) = started else {
        let _ = event_tx.send(AppEvent::LastFmAuthFailed {
            auth_gen,
            error: last_err,
        });
        wake();
        return;
    };

    let _ = webbrowser::open(&login.url);
    let _ = event_tx.send(AppEvent::LastFmAuthStarted {
        auth_gen,
        authorize_url: login.url,
    });
    wake();

    let status_url = format!(
        "{active_host}/lastfm/login/status?id={}",
        urlencoding::encode(&login.login_request_id)
    );
    let deadline = Instant::now() + Duration::from_secs(LASTFM_LOGIN_TIMEOUT_SECS);

    loop {
        if cancel.load(Ordering::Acquire) {
            return;
        }
        if Instant::now() >= deadline {
            let _ = event_tx.send(AppEvent::LastFmAuthFailed {
                auth_gen,
                error: "Last.fm sign-in timed out after 3 minutes".to_string(),
            });
            wake();
            return;
        }

        tokio::time::sleep(LASTFM_POLL_INTERVAL).await;
        if cancel.load(Ordering::Acquire) {
            return;
        }

        let Ok(resp) = http.get(&status_url).timeout(HTTP_TIMEOUT).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(st) = resp.json::<LastFmStatusResp>().await else {
            continue;
        };

        match st.status.as_str() {
            "completed" => {
                let Some(sk) = st.session_key.filter(|s| !s.trim().is_empty()) else {
                    let _ = event_tx.send(AppEvent::LastFmAuthFailed {
                        auth_gen,
                        error: "Last.fm sign-in finished without a session key".to_string(),
                    });
                    wake();
                    return;
                };
                let username = st
                    .username
                    .filter(|u| !u.trim().is_empty())
                    .unwrap_or_else(|| "Last.fm".to_string());
                let _ = event_tx.send(AppEvent::LastFmAuthVerified {
                    auth_gen,
                    username,
                    session_key: sk,
                });
                wake();
                return;
            }
            "failed" | "expired" => {
                let _ = event_tx.send(AppEvent::LastFmAuthFailed {
                    auth_gen,
                    error: st
                        .error
                        .unwrap_or_else(|| format!("Last.fm sign-in {}", st.status)),
                });
                wake();
                return;
            }
            _ => {}
        }
    }
}

#[derive(Deserialize)]
struct ListenBrainzValidateResp {
    #[serde(default)]
    valid: bool,
    user_name: Option<String>,
    message: Option<String>,
    error: Option<String>,
}

pub async fn validate_listenbrainz_token(
    http: reqwest::Client,
    gen: u64,
    token: String,
    event_tx: Sender<AppEvent>,
    wake: Arc<dyn Fn() + Send + Sync>,
) {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        let _ = event_tx.send(AppEvent::ListenBrainzValidated {
            gen,
            valid: false,
            username: None,
            error: Some("Token is empty".to_string()),
        });
        wake();
        return;
    }
    let url = format!("{LISTENBRAINZ_API_BASE}/1/validate-token");
    let event = match http
        .get(&url)
        .header("Authorization", format!("Token {trimmed}"))
        .timeout(HTTP_TIMEOUT)
        .send()
        .await
    {
        Ok(resp) => {
            let status = resp.status();
            match resp.json::<ListenBrainzValidateResp>().await {
                Ok(body) if body.valid => AppEvent::ListenBrainzValidated {
                    gen,
                    valid: true,
                    username: body.user_name,
                    error: None,
                },
                Ok(body) => AppEvent::ListenBrainzValidated {
                    gen,
                    valid: false,
                    username: None,
                    error: Some(
                        body.error
                            .or(body.message)
                            .unwrap_or_else(|| format!("Invalid token (HTTP {})", status.as_u16())),
                    ),
                },
                Err(e) => AppEvent::ListenBrainzValidated {
                    gen,
                    valid: false,
                    username: None,
                    error: Some(format!("HTTP {}: {e}", status.as_u16())),
                },
            }
        }
        Err(e) => AppEvent::ListenBrainzValidated {
            gen,
            valid: false,
            username: None,
            error: Some(format!("Network error: {e}")),
        },
    };
    let _ = event_tx.send(event);
    wake();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(duration_ms: u64) -> PresenceTrack {
        PresenceTrack {
            track_id: 99,
            title: "Nightcall".to_string(),
            artist: "Kavinsky".to_string(),
            duration_ms,
            artwork_url: None,
            permalink_url: Some("https://soundcloud.com/kavinsky/nightcall".to_string()),
        }
    }

    fn enabled_cfg() -> ScrobbleConfig {
        ScrobbleConfig {
            enable_scrobbling: true,
            lastfm_enabled: true,
            lastfm_session_key: Some("lfm-sk-123".to_string()),
            listenbrainz_enabled: true,
            listenbrainz_token: Some("lb-tok-456".to_string()),
            api_host: "https://motlysuana.org".to_string(),
        }
    }

    #[test]
    fn tracker_enforces_30s_minimum_and_50_percent_capped_at_240s() {
        let t0 = Instant::now();
        let mut tracker = ScrobbleTracker::default();
        let short = PresenceSnapshot {
            track: Some(track(29_000)),
            is_playing: true,
            position_secs: 0.0,
            is_preview: false,
            artwork_off: false,
        };
        tracker.on_snapshot(&short, t0, 1_700_000_000);
        assert!(tracker.scrobble_threshold_secs().is_none());

        let medium = PresenceSnapshot {
            track: Some(track(200_000)),
            is_playing: true,
            position_secs: 0.0,
            is_preview: false,
            artwork_off: false,
        };
        tracker.on_snapshot(&medium, t0, 1_700_000_000);
        assert_eq!(tracker.scrobble_threshold_secs(), Some(100.0));

        let long = PresenceSnapshot {
            track: Some(track(900_000)),
            is_playing: true,
            position_secs: 0.0,
            is_preview: false,
            artwork_off: false,
        };
        tracker.on_snapshot(&long, t0, 1_700_000_000);
        assert_eq!(tracker.scrobble_threshold_secs(), Some(240.0));
    }

    #[test]
    fn tracker_ignores_previews_and_pauses_monotonic_elapsed_time() {
        let cfg = enabled_cfg();
        let t0 = Instant::now();
        let mut tracker = ScrobbleTracker::default();

        let preview = PresenceSnapshot {
            track: Some(track(120_000)),
            is_playing: true,
            position_secs: 0.0,
            is_preview: true,
            artwork_off: false,
        };
        tracker.on_snapshot(&preview, t0, 1_700_000_000);
        assert!(tracker.next_deadline().is_none());

        // Seeking forward does NOT grant fake elapsed seconds.
        let playing = PresenceSnapshot {
            track: Some(track(120_000)),
            is_playing: true,
            position_secs: 110.0,
            is_preview: false,
            artwork_off: false,
        };
        tracker.on_snapshot(&playing, t0, 1_700_000_000);
        assert!(tracker.take_scrobble(t0 + Duration::from_secs(10), 1_700_000_010, &cfg).is_none());

        // Pausing cancels pending 2s now-playing debounce and freezes timer.
        let paused = PresenceSnapshot {
            is_playing: false,
            ..playing.clone()
        };
        tracker.on_snapshot(&paused, t0 + Duration::from_secs(1), 1_700_000_001);
        assert!(tracker.next_deadline().is_none());

        // Resume later and pass remaining 59s -> scrobble fires once!
        let t_resume = t0 + Duration::from_secs(500);
        tracker.on_snapshot(&playing, t_resume, 1_700_000_500);
        let item = tracker
            .take_scrobble(t_resume + Duration::from_secs(59), 1_700_000_559, &cfg)
            .expect("scrobble fires after 60s cumulative play");
        assert!(item.need_lastfm);
        assert!(item.need_listenbrainz);
        assert!(tracker.take_scrobble(t_resume + Duration::from_secs(70), 1_700_000_570, &cfg).is_none());
    }

    #[test]
    fn retry_queue_caps_at_max_pending_without_unbounded_growth() {
        let mut queue = VecDeque::new();
        let tr = ScrobbleTrack {
            track_id: 1,
            artist: "Artist".to_string(),
            title: "Song".to_string(),
            duration_secs: 180,
            origin_url: None,
        };
        for i in 0..40 {
            push_retry(
                &mut queue,
                PendingScrobble {
                    track: tr.clone(),
                    listened_at: i,
                    need_lastfm: true,
                    need_listenbrainz: false,
                    attempts: 0,
                },
            );
        }
        assert_eq!(queue.len(), MAX_PENDING_SCROBBLES);
        assert_eq!(queue.front().expect("oldest retained").listened_at, 8);
    }

    #[test]
    fn debug_redacts_scrobble_secrets() {
        let dbg = format!("{:?}", enabled_cfg());
        assert!(!dbg.contains("lfm-sk-123"));
        assert!(!dbg.contains("lb-tok-456"));
        assert!(dbg.contains("lastfm_session_key_set: true"));
    }

    #[test]
    fn lastfm_candidate_hosts_rejects_untrusted_hosts() {
        assert_eq!(
            lastfm_candidate_hosts(Some("https://evil.com")),
            vec![MOTLY_AUTH_API_HOST.to_string()]
        );
        assert_eq!(
            lastfm_candidate_hosts(Some("http://127.0.0.1.evil.com")),
            vec![MOTLY_AUTH_API_HOST.to_string()]
        );
        assert_eq!(
            lastfm_candidate_hosts(Some("https://api.scdinternal.site")),
            vec![MOTLY_AUTH_API_HOST.to_string()]
        );
        assert_eq!(
            lastfm_candidate_hosts(Some("https://motlysuana.org/")),
            vec![MOTLY_AUTH_API_HOST.to_string()]
        );
    }

    #[test]
    fn lastfm_authorize_url_validation_allows_only_lastfm_https_auth() {
        assert!(is_valid_lastfm_authorize_url(
            "https://www.last.fm/api/auth/?api_key=abc&cb=https%3A%2F%2Fmotlysuana.org%2Flastfm%2Fcallback"
        ));
        assert!(is_valid_lastfm_authorize_url(
            "https://last.fm/api/auth?api_key=abc"
        ));
        assert!(!is_valid_lastfm_authorize_url(
            "http://www.last.fm/api/auth/?api_key=abc"
        ));
        assert!(!is_valid_lastfm_authorize_url(
            "https://evil.com/api/auth/?api_key=abc"
        ));
        assert!(!is_valid_lastfm_authorize_url("file:///etc/passwd"));
        assert!(!is_valid_lastfm_authorize_url(
            "https://user@www.last.fm/api/auth/?api_key=abc"
        ));
        assert!(!is_valid_lastfm_authorize_url(
            "https://www.last.fm/user/someone"
        ));
    }
}
