#[cfg(feature = "demo-capture")]
pub mod demo;
pub mod icons;
pub mod main_view;
pub mod now_playing;
pub mod player_bar;
pub mod settings_view;
pub mod shader;
pub mod sidebar;
pub mod theme;
pub mod titlebar;
pub mod widgets;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossbeam_channel::{Receiver, Sender};
use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::api::SoundCloudClient;
use crate::artwork::{ArtworkCache, BgArt};
use crate::audio::{
    list_output_devices, AudioEngine, EqParams, HeadlessController, MediaAction, MediaController,
    PlayTrackRequest,
};
use crate::config::{normalize_oauth_token, AppConfig, BackdropStyle};
use crate::models::{
    AppEvent, NavTab, Playlist, RepeatMode, SettingsTab, StreamQuality, Toast, ToastKind, Track,
    User,
};
use crate::platform::{TrayAction, TrayController};
use crate::ui::main_view::{render_main_view, MainViewProps};
use crate::ui::player_bar::{render_player_bar, PlayerBarProps};
use crate::ui::shader::{BackdropParams, CoverBackdrop};
use crate::ui::sidebar::{render_sidebar, SidebarProps};
use crate::ui::theme::{
    apply_theme, ease_in_out, lerp_color, resolve_accent, semibold, shade, with_alpha, BG_BASE,
    ERROR_RED, GLASS_MODAL, GREEN_GO, TEXT_PRIMARY,
};
use crate::ui::titlebar::{handle_resize_edges, render_window_controls};
use crate::ui::widgets::{ambient_backdrop, soft_shadow, vgradient};

const SEARCH_PAGE_SIZE: usize = 25;
const TOAST_LIFETIME_SECS: f64 = 4.0;
const BG_CROSSFADE_SECS: f64 = 0.85;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HideStage {
    Visible,
    /// Drains any already-queued eframe `windows_next_repaint_times` on the next frame
    /// BEFORE calling `ShowWindow(SW_HIDE)`, so `winit` parks cleanly in `ControlFlow::Wait`
    /// at 0.0% CPU instead of trapping in `ControlFlow::Poll`.
    Draining,
    Hidden,
}

pub struct MotlyApp {
    rt: tokio::runtime::Handle,
    egui_ctx: egui::Context,
    cfg_path: PathBuf,
    cache_dir: PathBuf,
    crash_log_path: PathBuf,
    config: AppConfig,
    client: SoundCloudClient,
    audio: AudioEngine,
    headless: HeadlessController,
    artwork: ArtworkCache,
    media: MediaController,
    tray: Option<TrayController>,
    backdrop: Option<CoverBackdrop>,
    window_hidden: Arc<AtomicBool>,
    hide_stage: HideStage,
    frameless: bool,

    event_tx: Sender<AppEvent>,
    event_rx: Receiver<AppEvent>,
    media_rx: Receiver<MediaAction>,
    tray_rx: Receiver<TrayAction>,

    active_tab: NavTab,
    settings_tab: SettingsTab,
    now_playing_open: bool,
    user: Option<User>,
    token_input: String,
    auth_busy: bool,
    auth_error: Option<String>,

    output_devices: Vec<String>,
    cache_bytes: u64,
    cache_tracks: usize,

    search_query: String,
    search_results: Vec<Track>,
    search_has_more: bool,
    search_busy: bool,
    search_error: Option<String>,

    likes_tracks: Vec<Track>,
    likes_filter: String,
    likes_next_href: Option<String>,
    likes_busy: bool,
    likes_error: Option<String>,

    playlists: Vec<Playlist>,
    selected_playlist_id: Option<u64>,
    pending_play_playlist_id: Option<u64>,
    playlists_busy: bool,
    playlists_error: Option<String>,

    queue: Vec<Track>,
    queue_index: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
    current_quality: Option<StreamQuality>,
    active_load_gen: u64,
    is_buffering: bool,
    drag_seek_secs: Option<f64>,
    muted_restore: Option<f32>,
    last_media_playing: Option<bool>,

    // Backdrop & accent animation state
    accent_color: egui::Color32,
    bg_art_url: Option<String>,
    bg_art_changed: f64,
    bg_time: f64,
    last_frame_time: f64,

    toast: Option<Toast>,
    explicit_quit: bool,
}

impl MotlyApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        rt: tokio::runtime::Handle,
        cfg_path: PathBuf,
        cache_dir: PathBuf,
        crash_log_path: PathBuf,
        config: AppConfig,
    ) -> Self {
        apply_theme(&cc.egui_ctx);

        let (event_tx, event_rx) = crossbeam_channel::unbounded();
        let (media_tx, media_rx) = crossbeam_channel::unbounded();
        let (tray_tx, tray_rx) = crossbeam_channel::unbounded();

        let window_hidden = Arc::new(AtomicBool::new(false));
        let ctx_repaint = cc.egui_ctx.clone();
        let hidden_for_wake = window_hidden.clone();
        let wake_ui: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            if !hidden_for_wake.load(Ordering::Acquire) {
                ctx_repaint.request_repaint();
            }
        });

        let hwnd_ptr: Option<*mut std::ffi::c_void> = cc
            .window_handle()
            .ok()
            .and_then(|h| match h.as_raw() {
                RawWindowHandle::Win32(win) => Some(win.hwnd.get() as *mut std::ffi::c_void),
                _ => None,
            });
        let hwnd_isize: Option<isize> = hwnd_ptr.map(|p| p as isize);

        let eq_params = Arc::new(EqParams::default());
        eq_params.set(config.eq_enabled, &config.eq_gains, config.eq_no_clip);

        let client = SoundCloudClient::new(config.oauth_token.clone(), config.client_id.clone())
            .expect("HTTP client creation");
        let audio = AudioEngine::new(
            cache_dir.clone(),
            config.volume,
            config.playback_speed,
            config.output_device.clone(),
            eq_params,
            event_tx.clone(),
            window_hidden.clone(),
            wake_ui.clone(),
        );
        let artwork = ArtworkCache::new(rt.clone(), window_hidden.clone());
        let media = MediaController::start(hwnd_ptr, media_tx, window_hidden.clone(), wake_ui.clone());

        // Tray uses raw request_repaint on Show/Quit AFTER unhiding the HWND.
        let ctx_tray_wake = cc.egui_ctx.clone();
        let tray_wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            ctx_tray_wake.request_repaint();
        });
        let tray = TrayController::init(hwnd_isize, tray_tx, window_hidden.clone(), tray_wake);

        let headless = HeadlessController::spawn(
            rt.clone(),
            client.clone(),
            audio.clone(),
            media.clone(),
            event_tx.clone(),
            window_hidden.clone(),
            wake_ui.clone(),
        );
        audio.attach_headless_tx(headless.tx.clone());
        media.attach_headless_tx(headless.tx.clone());
        if let Some(ref t) = tray {
            t.attach_headless_tx(headless.tx.clone());
        }

        let backdrop = cc.gl.as_ref().and_then(|gl| CoverBackdrop::new(gl));
        let output_devices = list_output_devices();
        let (cache_bytes, cache_tracks) = audio.cache_stats();
        let has_saved_token = config.oauth_token.is_some();
        let frameless = config.frameless_titlebar;
        let initial_accent = resolve_accent(config.accent_mode, None);

        let mut app = Self {
            rt,
            egui_ctx: cc.egui_ctx.clone(),
            cfg_path,
            cache_dir,
            crash_log_path,
            config,
            client,
            audio,
            headless,
            artwork,
            media,
            tray,
            backdrop,
            window_hidden,
            hide_stage: HideStage::Visible,
            frameless,
            event_tx,
            event_rx,
            media_rx,
            tray_rx,
            active_tab: if has_saved_token {
                NavTab::Likes
            } else {
                NavTab::Search
            },
            settings_tab: SettingsTab::Audio,
            now_playing_open: false,
            user: None,
            token_input: String::new(),
            auth_busy: false,
            auth_error: None,
            output_devices,
            cache_bytes,
            cache_tracks,
            search_query: String::new(),
            search_results: Vec::new(),
            search_has_more: false,
            search_busy: false,
            search_error: None,
            likes_tracks: Vec::new(),
            likes_filter: String::new(),
            likes_next_href: None,
            likes_busy: false,
            likes_error: None,
            playlists: Vec::new(),
            selected_playlist_id: None,
            pending_play_playlist_id: None,
            playlists_busy: false,
            playlists_error: None,
            queue: Vec::new(),
            queue_index: None,
            shuffle: false,
            repeat: RepeatMode::Off,
            current_quality: None,
            active_load_gen: 0,
            is_buffering: false,
            drag_seek_secs: None,
            muted_restore: None,
            last_media_playing: None,
            accent_color: initial_accent,
            bg_art_url: None,
            bg_art_changed: -10.0,
            bg_time: 0.0,
            last_frame_time: 0.0,
            toast: None,
            explicit_quit: false,
        };

        if has_saved_token {
            app.trigger_verify_auth();
        }

        #[cfg(feature = "demo-capture")]
        if let Some(d) = demo::build_demo(&cc.egui_ctx, &mut app.artwork) {
            app.frameless = true;
            app.user = Some(d.user);
            app.likes_tracks = d.tracks.clone();
            app.playlists = d.playlists;
            app.queue = d.tracks;
            app.queue_index = Some(0);
            app.active_tab = d.active_tab;
            app.settings_tab = d.settings_tab;
            app.now_playing_open = d.now_playing_open;
            app.current_quality = Some(d.quality);
            app.config.eq_enabled = d.eq_enabled;
            app.config.eq_gains = d.eq_gains;
            app.output_devices = d.output_devices;
            app.cache_bytes = d.cache_bytes;
            app.cache_tracks = d.cache_tracks;
            app.drag_seek_secs = Some(108.0);
            app.bg_art_changed = -10.0;
            app.accent_color = egui::Color32::from_rgb(255, 96, 36);
            if let Some(bg) = app
                .artwork
                .bg_art_for(app.queue[0].artwork_url.as_deref())
                .cloned()
            {
                if let Some(ref shader) = app.backdrop {
                    shader.set_art(bg);
                }
                app.bg_art_url = app.queue[0].artwork_url.clone();
            }
        }

        app
    }

    fn wake_ui_closure(&self) -> Arc<dyn Fn() + Send + Sync> {
        let ctx = self.egui_ctx.clone();
        let hidden = self.window_hidden.clone();
        Arc::new(move || {
            if !hidden.load(Ordering::Acquire) {
                ctx.request_repaint();
            }
        })
    }

    fn sync_headless(&self) {
        self.headless.sync_from_ui(
            &self.queue,
            self.queue_index,
            self.repeat,
            self.config.prefer_hq,
            self.config.audio_cache_limit_mb,
            self.active_load_gen,
            self.is_buffering,
        );
    }

    fn show_toast(&mut self, ctx: &egui::Context, kind: ToastKind, msg: impl Into<String>) {
        self.toast = Some(Toast {
            message: msg.into(),
            kind,
            created_at: ctx.input(|i| i.time),
        });
    }

    fn save_config(&self) {
        let _ = self.config.save_to(&self.cfg_path);
    }

    fn current_track(&self) -> Option<&Track> {
        self.queue_index.and_then(|idx| self.queue.get(idx))
    }

    fn begin_hide_to_tray(&mut self, ctx: &egui::Context) {
        if self.tray.is_none() || self.hide_stage != HideStage::Visible {
            return;
        }
        self.sync_headless();
        self.hide_stage = HideStage::Draining;
        // Overwrite any future `request_repaint_after` with immediate drain so frame N+1
        // empties `eframe`'s `windows_next_repaint_times` before `SW_HIDE`.
        ctx.request_repaint();
    }

    fn trigger_verify_auth(&mut self) {
        if self.auth_busy {
            return;
        }
        self.auth_busy = true;
        self.auth_error = None;
        let client = self.client.clone();
        let tx = self.event_tx.clone();
        let wake = self.wake_ui_closure();
        self.rt.spawn(async move {
            match client.verify_token_and_fetch_me().await {
                Ok(user) => {
                    let cid = client.current_client_id().await;
                    let _ = tx.send(AppEvent::AuthVerified {
                        user,
                        client_id: cid,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::AuthFailed(e));
                }
            }
            wake();
        });
    }

    fn sign_in_with_token(&mut self, raw: &str) {
        let Some(token) = normalize_oauth_token(raw) else {
            self.auth_error = Some("Invalid oauth_token format".to_string());
            return;
        };
        self.config.oauth_token = Some(token.clone());
        self.save_config();
        let client = self.client.clone();
        self.rt.block_on(client.set_oauth_token(Some(token)));
        self.token_input.clear();
        self.trigger_verify_auth();
    }

    fn logout(&mut self, ctx: &egui::Context) {
        self.user = None;
        self.config.oauth_token = None;
        self.save_config();
        self.likes_tracks.clear();
        self.likes_next_href = None;
        self.playlists.clear();
        self.selected_playlist_id = None;
        self.pending_play_playlist_id = None;
        self.auth_error = None;
        let client = self.client.clone();
        self.rt.block_on(client.set_oauth_token(None));
        self.show_toast(ctx, ToastKind::Info, "Signed out");
    }

    fn trigger_search(&mut self, query: String, append: bool) {
        let trimmed = query.trim().to_string();
        if trimmed.is_empty() || self.search_busy {
            return;
        }
        self.active_tab = NavTab::Search;
        self.now_playing_open = false;
        self.search_busy = true;
        self.search_error = None;
        let offset = if append { self.search_results.len() } else { 0 };
        let client = self.client.clone();
        let tx = self.event_tx.clone();
        let wake = self.wake_ui_closure();
        self.rt.spawn(async move {
            match client.search_tracks(&trimmed, SEARCH_PAGE_SIZE, offset).await {
                Ok((tracks, has_more)) => {
                    let _ = tx.send(AppEvent::SearchResults {
                        tracks,
                        has_more,
                        append,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::SearchFailed(e));
                }
            }
            wake();
        });
    }

    fn trigger_likes(&mut self, append: bool) {
        let Some(uid) = self.user.as_ref().map(|u| u.id) else {
            return;
        };
        if self.likes_busy {
            return;
        }
        let next = if append {
            self.likes_next_href.clone()
        } else {
            None
        };
        if append && next.is_none() {
            return;
        }
        self.likes_busy = true;
        self.likes_error = None;
        let client = self.client.clone();
        let tx = self.event_tx.clone();
        let wake = self.wake_ui_closure();
        self.rt.spawn(async move {
            match client.fetch_likes(uid, next.as_deref()).await {
                Ok((tracks, next_href)) => {
                    let _ = tx.send(AppEvent::LikesLoaded {
                        tracks,
                        next_href,
                        append,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::LikesFailed(e));
                }
            }
            wake();
        });
    }

    fn trigger_playlists(&mut self) {
        let Some(uid) = self.user.as_ref().map(|u| u.id) else {
            return;
        };
        if self.playlists_busy {
            return;
        }
        self.playlists_busy = true;
        self.playlists_error = None;
        let client = self.client.clone();
        let tx = self.event_tx.clone();
        let wake = self.wake_ui_closure();
        self.rt.spawn(async move {
            match client.fetch_playlists(uid).await {
                Ok(pls) => {
                    let _ = tx.send(AppEvent::PlaylistsLoaded(pls));
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::PlaylistsFailed(e));
                }
            }
            wake();
        });
    }

    fn trigger_playlist_tracks(&mut self, playlist_id: u64, open_view: bool) {
        if open_view {
            self.active_tab = NavTab::Playlists;
            self.now_playing_open = false;
            self.selected_playlist_id = Some(playlist_id);
        }
        self.playlists_busy = true;
        let client = self.client.clone();
        let tx = self.event_tx.clone();
        let wake = self.wake_ui_closure();
        self.rt.spawn(async move {
            match client.fetch_playlist_tracks(playlist_id).await {
                Ok(tracks) => {
                    let _ = tx.send(AppEvent::PlaylistTracksLoaded {
                        playlist_id,
                        tracks,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::PlaylistTracksFailed(e));
                }
            }
            wake();
        });
    }

    fn shuffle_upcoming_queue(&mut self) {
        if self.queue.len() <= 1 {
            return;
        }
        let mut seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        if seed == 0 {
            seed = 0xDEAD_BEEF_CAFE_BABE;
        }
        let mut next_u64 = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };

        if let Some(cur) = self.queue_index {
            if cur < self.queue.len() {
                self.queue.swap(0, cur);
                self.queue_index = Some(0);
                let tail = &mut self.queue[1..];
                for i in (1..tail.len()).rev() {
                    let j = (next_u64() as usize) % (i + 1);
                    tail.swap(i, j);
                }
                self.sync_headless();
                return;
            }
        }
        for i in (1..self.queue.len()).rev() {
            let j = (next_u64() as usize) % (i + 1);
            self.queue.swap(i, j);
        }
        self.sync_headless();
    }

    fn play_queue_at(&mut self, index: usize) {
        let Some(track) = self.queue.get(index).cloned() else {
            return;
        };
        self.queue_index = Some(index);
        self.is_buffering = true;
        self.current_quality = None;
        self.drag_seek_secs = None;
        self.last_media_playing = Some(true);

        self.media
            .set_metadata(&track.title, &track.artist, track.duration_ms as f64 / 1000.0);
        self.media.set_playback(true, 0.0);

        let wake = self.wake_ui_closure();
        self.active_load_gen = self.audio.play_track(
            &self.rt,
            self.client.clone(),
            PlayTrackRequest {
                track_id: track.id,
                duration_hint_ms: track.duration_ms,
                prefer_hq: self.config.prefer_hq,
                cache_limit_mb: self.config.audio_cache_limit_mb,
            },
            self.event_tx.clone(),
            wake,
        );
        self.sync_headless();
    }

    fn play_next(&mut self, from_ended: bool) {
        if self.queue.is_empty() {
            return;
        }
        if from_ended && self.repeat == RepeatMode::One {
            if let Some(cur) = self.queue_index {
                self.play_queue_at(cur);
                return;
            }
        }
        let next_idx = match self.queue_index {
            Some(i) if i + 1 < self.queue.len() => Some(i + 1),
            _ if !from_ended || self.repeat == RepeatMode::All => Some(0),
            _ => None,
        };
        if let Some(idx) = next_idx {
            self.play_queue_at(idx);
        }
    }

    fn play_prev(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        let snap = self.audio.snapshot();
        if snap.position_secs > 3.0 {
            let _ = self.audio.seek(0.0);
            return;
        }
        let prev_idx = match self.queue_index {
            Some(i) if i > 0 => i - 1,
            _ => self.queue.len() - 1,
        };
        self.play_queue_at(prev_idx);
    }

    fn toggle_play_or_start(&mut self) {
        let snap = self.audio.snapshot();
        if snap.has_track {
            let now_playing = self.audio.toggle_pause();
            self.media.set_playback(now_playing, snap.position_secs);
            self.last_media_playing = Some(now_playing);
        } else if !self.queue.is_empty() {
            let idx = self.queue_index.unwrap_or(0);
            self.play_queue_at(idx);
        }
    }

    fn toggle_like(&mut self, ctx: &egui::Context, track_id: u64, now_liked: bool) {
        let Some(uid) = self.user.as_ref().map(|u| u.id) else {
            self.active_tab = NavTab::Settings;
            self.settings_tab = SettingsTab::Account;
            self.now_playing_open = false;
            self.show_toast(ctx, ToastKind::Info, "Sign in with oauth_token to like tracks");
            return;
        };
        self.apply_like_state(track_id, now_liked);

        let client = self.client.clone();
        let tx = self.event_tx.clone();
        let wake = self.wake_ui_closure();
        self.rt.spawn(async move {
            if let Err(e) = client.set_track_liked(uid, track_id, now_liked).await {
                let _ = tx.send(AppEvent::LikeToggleFailed {
                    track_id,
                    revert_to: !now_liked,
                    error: e,
                });
                wake();
            }
        });
    }

    fn apply_like_state(&mut self, track_id: u64, liked: bool) {
        for list in [
            &mut self.search_results,
            &mut self.likes_tracks,
            &mut self.queue,
        ] {
            for t in list.iter_mut() {
                if t.id == track_id {
                    t.liked = liked;
                }
            }
        }
        for pl in &mut self.playlists {
            for t in &mut pl.tracks {
                if t.id == track_id {
                    t.liked = liked;
                }
            }
        }
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        if let Some(synced) = self.headless.take_ui_sync() {
            self.queue_index = synced.queue_index;
            self.active_load_gen = synced.active_load_gen;
            self.is_buffering = synced.is_buffering;
        }

        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                AppEvent::AuthVerified { user, client_id } => {
                    self.auth_busy = false;
                    self.auth_error = None;
                    if let Some(cid) = client_id {
                        if self.config.client_id.as_deref() != Some(cid.as_str()) {
                            self.config.client_id = Some(cid);
                            self.save_config();
                        }
                    }
                    let welcome = format!("Signed in as {}", user.username);
                    self.user = Some(user);
                    self.show_toast(ctx, ToastKind::Success, welcome);
                    self.trigger_likes(false);
                    self.trigger_playlists();
                }
                AppEvent::AuthFailed(err) => {
                    self.auth_busy = false;
                    self.auth_error = Some(err.clone());
                    self.show_toast(ctx, ToastKind::Error, err);
                }
                AppEvent::SearchResults {
                    tracks,
                    has_more,
                    append,
                } => {
                    self.search_busy = false;
                    self.search_has_more = has_more;
                    if append {
                        self.search_results.extend(tracks);
                    } else {
                        self.search_results = tracks;
                    }
                }
                AppEvent::SearchFailed(err) => {
                    self.search_busy = false;
                    self.search_error = Some(err.clone());
                    self.show_toast(ctx, ToastKind::Error, err);
                }
                AppEvent::LikesLoaded {
                    tracks,
                    next_href,
                    append,
                } => {
                    self.likes_busy = false;
                    self.likes_next_href = next_href;
                    if append {
                        self.likes_tracks.extend(tracks);
                    } else {
                        self.likes_tracks = tracks;
                    }
                }
                AppEvent::LikesFailed(err) => {
                    self.likes_busy = false;
                    self.likes_error = Some(err.clone());
                    self.show_toast(ctx, ToastKind::Error, err);
                }
                AppEvent::PlaylistsLoaded(pls) => {
                    self.playlists_busy = false;
                    self.playlists = pls;
                }
                AppEvent::PlaylistsFailed(err) => {
                    self.playlists_busy = false;
                    self.playlists_error = Some(err.clone());
                    self.show_toast(ctx, ToastKind::Error, err);
                }
                AppEvent::PlaylistTracksLoaded {
                    playlist_id,
                    tracks,
                } => {
                    self.playlists_busy = false;
                    if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
                        pl.tracks = tracks.clone();
                    }
                    if self.pending_play_playlist_id == Some(playlist_id) {
                        self.pending_play_playlist_id = None;
                        if !tracks.is_empty() {
                            self.queue = tracks;
                            self.play_queue_at(0);
                        }
                    }
                }
                AppEvent::PlaylistTracksFailed(err) => {
                    self.playlists_busy = false;
                    self.pending_play_playlist_id = None;
                    self.playlists_error = Some(err.clone());
                    self.show_toast(ctx, ToastKind::Error, err);
                }
                AppEvent::LikeToggleFailed {
                    track_id,
                    revert_to,
                    error,
                } => {
                    self.apply_like_state(track_id, revert_to);
                    self.show_toast(ctx, ToastKind::Error, error);
                }
                AppEvent::TrackLoadReady {
                    generation,
                    quality,
                } => {
                    if generation == self.active_load_gen {
                        self.is_buffering = false;
                        self.current_quality = Some(quality);
                        let (b, c) = self.audio.cache_stats();
                        self.cache_bytes = b;
                        self.cache_tracks = c;
                    }
                }
                AppEvent::TrackLoadFailed { generation, error } => {
                    if generation == self.active_load_gen {
                        self.is_buffering = false;
                        self.show_toast(ctx, ToastKind::Error, format!("Playback failed: {error}"));
                    }
                }
                AppEvent::AudioEnded => {
                    self.play_next(true);
                }
            }
        }

        while let Ok(action) = self.media_rx.try_recv() {
            match action {
                MediaAction::Play => self.audio.play(),
                MediaAction::Pause => self.audio.pause(),
                MediaAction::Toggle => self.toggle_play_or_start(),
                MediaAction::Next => self.play_next(false),
                MediaAction::Previous => self.play_prev(),
                MediaAction::SeekTo(secs) => {
                    let _ = self.audio.seek(secs);
                }
                MediaAction::SeekRelative(delta) => {
                    let cur = self.audio.snapshot().position_secs;
                    let _ = self.audio.seek((cur + delta).max(0.0));
                }
            }
        }

        while let Ok(action) = self.tray_rx.try_recv() {
            match action {
                TrayAction::HideRequested => self.begin_hide_to_tray(ctx),
                TrayAction::ShowRequested => {
                    self.hide_stage = HideStage::Visible;
                    if let Some(ref tray) = self.tray {
                        tray.mark_shown();
                    }
                }
                TrayAction::PlayPause => self.toggle_play_or_start(),
                TrayAction::Next => self.play_next(false),
                TrayAction::Previous => self.play_prev(),
                TrayAction::Quit => {
                    self.explicit_quit = true;
                    self.audio.stop();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn paint_backdrop(
        &mut self,
        ctx: &egui::Context,
        now: f64,
        is_playing: bool,
        current_art_url: Option<&str>,
    ) -> bool {
        let dt = (now - self.last_frame_time).clamp(0.0, 0.1);
        self.last_frame_time = now;

        // Upload new 64×64 blurred cover into GPU shader when track artwork becomes ready
        let desired_url = current_art_url.map(str::to_string);
        if desired_url != self.bg_art_url {
            if let Some(bg_art) = self.artwork.bg_art_for(current_art_url).cloned() {
                if let Some(ref shader) = self.backdrop {
                    shader.set_art(bg_art);
                }
                self.bg_art_url = desired_url;
                self.bg_art_changed = now;
            } else if current_art_url.is_none() && self.bg_art_url.is_some() {
                if let Some(ref shader) = self.backdrop {
                    shader.set_art(BgArt::idle());
                }
                self.bg_art_url = None;
                self.bg_art_changed = now;
            }
        }

        let animated = self.config.backdrop_style == BackdropStyle::Kawarp && is_playing;
        if animated {
            self.bg_time += dt;
        }

        let screen = ctx.content_rect();
        let bg_painter = ctx.layer_painter(egui::LayerId::background());
        let brightness = self.config.bg_brightness;
        let blend = ease_in_out(((now - self.bg_art_changed) / BG_CROSSFADE_SECS) as f32);
        let crossfading = blend < 1.0;

        match self.config.backdrop_style {
            BackdropStyle::Kawarp | BackdropStyle::StaticCover => {
                if let Some(ref shader) = self.backdrop {
                    let is_static = self.config.backdrop_style == BackdropStyle::StaticCover;
                    let dim = if self.now_playing_open {
                        (0.46 * brightness).clamp(0.14, 0.72)
                    } else {
                        (0.28 * brightness).clamp(0.10, 0.52)
                    };
                    shader.paint(
                        &bg_painter,
                        screen,
                        BackdropParams {
                            time: self.bg_time as f32,
                            blend,
                            intensity: if is_static { 0.0 } else { 0.19 },
                            scale: 1.24,
                            saturation: if self.now_playing_open { 1.38 } else { 1.22 },
                            dim,
                            contrast: 1.05,
                            dither: 0.012,
                        },
                    );
                    // Readability vignette scrim (identical to ytm-rs shell.rs)
                    let top_s = if self.now_playing_open { 0.12 } else { 0.16 };
                    let bot_s = if self.now_playing_open { 0.36 } else { 0.52 };
                    vgradient(&bg_painter, screen, shade(top_s), shade(bot_s));
                } else {
                    ambient_backdrop(&bg_painter, screen, self.accent_color, brightness);
                }
            }
            BackdropStyle::AmbientGlow => {
                ambient_backdrop(&bg_painter, screen, self.accent_color, brightness);
            }
            BackdropStyle::SolidDark => {
                bg_painter.rect_filled(screen, 0.0, BG_BASE);
            }
        }

        crossfading
    }

    fn render_toast(&mut self, ctx: &egui::Context, now: f64) -> bool {
        let Some(ref toast) = self.toast else {
            return false;
        };
        let age = now - toast.created_at;
        if age >= TOAST_LIFETIME_SECS {
            self.toast = None;
            return false;
        }
        let fade_in = (age / 0.16).clamp(0.0, 1.0) as f32;
        let fade_out = ((TOAST_LIFETIME_SECS - age) / 0.32).clamp(0.0, 1.0) as f32;
        let alpha = fade_in.min(fade_out);

        let dot_col = match toast.kind {
            ToastKind::Info => self.accent_color,
            ToastKind::Success => GREEN_GO,
            ToastKind::Error => ERROR_RED,
        };

        let screen = ctx.content_rect();
        let over = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("motly_toast"),
        ));
        let max_w = (screen.width() * 0.45).clamp(200.0, 420.0);
        let mut job = egui::text::LayoutJob::single_section(
            toast.message.clone(),
            egui::text::TextFormat::simple(semibold(12.5), with_alpha(TEXT_PRIMARY, alpha)),
        );
        job.wrap.max_width = max_w - 34.0;
        let galley = ctx.fonts_mut(|f| f.layout_job(job));
        let box_size = galley.size() + egui::vec2(34.0, 18.0);
        let rect = egui::Rect::from_min_size(
            egui::pos2(
                screen.right() - box_size.x - 18.0,
                screen.bottom() - 98.0 - box_size.y,
            ),
            box_size,
        );

        soft_shadow(&over, rect, 10.0, 16.0, 0.45 * alpha);
        over.rect_filled(
            rect,
            egui::CornerRadius::same(10),
            with_alpha(GLASS_MODAL, 0.96 * alpha),
        );
        over.rect_stroke(
            rect,
            egui::CornerRadius::same(10),
            egui::Stroke::new(1.0_f32, with_alpha(dot_col, 0.42 * alpha)),
            egui::StrokeKind::Inside,
        );
        over.circle_filled(
            egui::pos2(rect.left() + 14.0, rect.center().y),
            3.8,
            with_alpha(dot_col, alpha),
        );
        over.galley(
            egui::pos2(rect.left() + 24.0, rect.top() + 9.0),
            galley,
            with_alpha(TEXT_PRIMARY, alpha),
        );

        true
    }
}

impl eframe::App for MotlyApp {
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let (Some(bg), Some(gl)) = (&self.backdrop, gl) {
            bg.destroy(gl);
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // ── 1. Quit & Zero-CPU Drained Hide-to-Tray State Machine ────────────
        let tray_quit = self.tray.as_ref().is_some_and(|t| t.quit_requested());
        if tray_quit && !self.explicit_quit {
            self.explicit_quit = true;
            self.window_hidden.store(false, Ordering::Release);
            self.hide_stage = HideStage::Visible;
            self.audio.stop();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.explicit_quit {
            if self.config.close_to_tray && self.tray.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.begin_hide_to_tray(ctx);
                return;
            }
            self.audio.stop();
        }

        // Frame N+1 of hide: `windows_next_repaint_times` is now guaranteed empty;
        // draw ZERO widgets, schedule ZERO repaints, and hide HWND so `winit` enters
        // kernel `ControlFlow::Wait` (`WaitMessage()`) at 0.0% CPU!
        if self.hide_stage == HideStage::Draining {
            self.hide_stage = HideStage::Hidden;
            if let Some(ref tray) = self.tray {
                tray.hide_now();
            }
            return;
        }

        if self.window_hidden.load(Ordering::Acquire) {
            self.hide_stage = HideStage::Hidden;
            return;
        }
        self.hide_stage = HideStage::Visible;

        // Minimized to taskbar: skip all UI/shader rendering and sleep cleanly!
        let minimized = ctx.input(|i| i.viewport().minimized == Some(true));
        if minimized {
            self.drain_events(ctx);
            return;
        }

        let now = ctx.input(|i| i.time);
        self.drain_events(ctx);
        self.artwork.drain_ready(ctx);

        #[cfg_attr(not(feature = "demo-capture"), allow(unused_mut))]
        let mut snap = self.audio.snapshot();
        #[cfg(feature = "demo-capture")]
        if std::env::var_os("MOTLY_DEMO_VIEW").is_some() && !snap.has_track {
            snap.has_track = true;
            snap.is_playing = true;
            snap.position_secs = 108.0;
            snap.duration_secs = 222.0;
        }
        let current_track_cloned = self.current_track().cloned();

        if snap.has_track && self.last_media_playing != Some(snap.is_playing) {
            self.last_media_playing = Some(snap.is_playing);
            self.media.set_playback(snap.is_playing, snap.position_secs);
        }
        if let Some(ref tray) = self.tray {
            let meta = current_track_cloned
                .as_ref()
                .map(|t| (t.title.as_str(), t.artist.as_str()));
            tray.update_now_playing(meta, snap.is_playing);
        }

        // Smooth converging accent color interpolation (fixed-point bug eliminated!)
        let extracted = self.artwork.accent_for(
            current_track_cloned
                .as_ref()
                .and_then(|t| t.artwork_url.as_deref()),
        );
        let target_accent = resolve_accent(self.config.accent_mode, extracted);
        let accent_shifting = self.accent_color != target_accent;
        if accent_shifting {
            self.accent_color = lerp_color(self.accent_color, target_accent, 0.14);
        }

        // Global keyboard shortcuts when no text input holds focus
        if !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.now_playing_open {
                self.now_playing_open = false;
            } else if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                self.toggle_play_or_start();
            } else if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::ArrowRight)) {
                self.play_next(false);
            } else if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::ArrowLeft)) {
                self.play_prev();
            }
        }

        // Frameless 8-way resize edges
        handle_resize_edges(ctx, self.frameless);

        // ── 2. Full-Bleed GPU Kawarp / Ambient Backdrop ──────────────────────
        let crossfading = self.paint_backdrop(
            ctx,
            now,
            snap.is_playing,
            current_track_cloned
                .as_ref()
                .and_then(|t| t.artwork_url.as_deref()),
        );

        // ── 3. Edge-to-Edge Translucent Player Bar (Bottom) ──────────────────
        let eq_or_speed =
            self.audio.eq_active() || (self.config.playback_speed - 1.0).abs() > 0.01;
        let bar_action = render_player_bar(
            ctx,
            PlayerBarProps {
                artwork: &mut self.artwork,
                current_track: current_track_cloned.as_ref(),
                snap: &snap,
                quality: self.current_quality,
                buffering: self.is_buffering,
                shuffle: self.shuffle,
                repeat: self.repeat,
                eq_or_speed_active: eq_or_speed,
                now_playing_open: self.now_playing_open,
                queue_open: !self.now_playing_open && self.active_tab == NavTab::Queue,
                drag_seek: &mut self.drag_seek_secs,
                volume: &mut self.config.volume,
                muted_restore: &mut self.muted_restore,
                accent: self.accent_color,
                time: now,
            },
        );

        if bar_action.toggle_play {
            self.toggle_play_or_start();
        }
        if bar_action.next {
            self.play_next(false);
        }
        if bar_action.prev {
            self.play_prev();
        }
        if bar_action.toggle_shuffle {
            self.shuffle = !self.shuffle;
            if self.shuffle {
                self.shuffle_upcoming_queue();
                self.show_toast(ctx, ToastKind::Info, "Queue shuffled");
            }
        }
        if bar_action.cycle_repeat {
            self.repeat = self.repeat.next();
            self.sync_headless();
            self.show_toast(ctx, ToastKind::Info, self.repeat.label());
        }
        if let Some(secs) = bar_action.seek_secs {
            if let Err(e) = self.audio.seek(secs) {
                self.show_toast(ctx, ToastKind::Info, e);
            } else {
                self.media.set_playback(snap.is_playing, secs);
            }
        }
        if let Some(vol) = bar_action.volume_changed {
            self.audio.set_volume(vol);
        }
        if bar_action.volume_committed.is_some() {
            self.save_config();
        }
        if let Some((tid, liked)) = bar_action.toggle_like {
            self.toggle_like(ctx, tid, liked);
        }
        if bar_action.toggle_now_playing {
            self.now_playing_open = !self.now_playing_open;
        }
        if bar_action.open_queue {
            self.now_playing_open = false;
            self.active_tab = NavTab::Queue;
        }
        if bar_action.open_audio_settings {
            self.now_playing_open = false;
            self.active_tab = NavTab::Settings;
            self.settings_tab = SettingsTab::Equalizer;
            self.output_devices = list_output_devices();
        }

        // ── 4. Seamless Translucent Sidebar (Hidden while Now Playing covers stage) ─
        if !self.now_playing_open {
            let side_action = render_sidebar(
                ctx,
                SidebarProps {
                    active_tab: &mut self.active_tab,
                    now_playing_open: self.now_playing_open,
                    collapsed: &mut self.config.sidebar_collapsed,
                    artwork: &mut self.artwork,
                    playlists: &self.playlists,
                    selected_playlist_id: self.selected_playlist_id,
                    likes_count: self.likes_tracks.len(),
                    queue_count: self.queue.len(),
                    accent: self.accent_color,
                    frameless: self.frameless,
                },
            );
            if let Some(tab) = side_action.tab_clicked {
                self.now_playing_open = false;
                if tab == NavTab::Playlists {
                    self.selected_playlist_id = None;
                } else if tab == NavTab::Settings {
                    self.output_devices = list_output_devices();
                    let (b, c) = self.audio.cache_stats();
                    self.cache_bytes = b;
                    self.cache_tracks = c;
                }
            }
            if let Some(pid) = side_action.open_playlist {
                self.trigger_playlist_tracks(pid, true);
            }
            if side_action.collapsed_changed {
                self.save_config();
            }
        }

        // ── 5. Main Stage / Now Playing / Settings ───────────────────────────
        let selected_pl = self
            .selected_playlist_id
            .and_then(|id| self.playlists.iter().find(|p| p.id == id))
            .cloned();
        let cfg_str = self.cfg_path.display().to_string();
        let cache_str = self.cache_dir.display().to_string();
        let crash_str = self.crash_log_path.display().to_string();

        let main_action = render_main_view(
            ctx,
            MainViewProps {
                active_tab: self.active_tab,
                settings_tab: &mut self.settings_tab,
                now_playing_open: self.now_playing_open,
                config: &mut self.config,
                artwork: &mut self.artwork,
                user: self.user.as_ref(),
                token_input: &mut self.token_input,
                auth_busy: self.auth_busy,
                auth_error: self.auth_error.as_deref(),
                output_devices: &self.output_devices,
                cache_bytes: self.cache_bytes,
                cache_tracks: self.cache_tracks,
                cfg_path: &cfg_str,
                cache_path: &cache_str,
                crash_log_path: &crash_str,
                current_track: current_track_cloned.as_ref(),
                current_quality: self.current_quality,
                is_playing: snap.is_playing,
                search_query: &mut self.search_query,
                search_results: &self.search_results,
                search_has_more: self.search_has_more,
                search_busy: self.search_busy,
                search_error: self.search_error.as_deref(),
                likes_tracks: &self.likes_tracks,
                likes_filter: &mut self.likes_filter,
                likes_has_more: self.likes_next_href.is_some(),
                likes_busy: self.likes_busy,
                likes_error: self.likes_error.as_deref(),
                playlists: &self.playlists,
                selected_playlist: selected_pl.as_ref(),
                playlists_busy: self.playlists_busy,
                playlists_error: self.playlists_error.as_deref(),
                queue: &self.queue,
                queue_index: self.queue_index,
                accent: self.accent_color,
                time: now,
                frameless: self.frameless,
            },
        );

        // Handle main view actions
        if let Some(q) = main_action.submit_search {
            self.trigger_search(q, false);
        }
        if main_action.load_more_search {
            let q = self.search_query.clone();
            self.trigger_search(q, true);
        }
        if let Some((idx, list)) = main_action.play_track_in_list {
            self.queue = list;
            self.play_queue_at(idx);
        }
        if let Some(list) = main_action.play_shuffled_list {
            if !list.is_empty() {
                self.queue = list;
                self.queue_index = None;
                self.shuffle = true;
                self.shuffle_upcoming_queue();
                self.play_queue_at(0);
            }
        }
        if let Some(idx) = main_action.play_queue_index.or(main_action.now_playing.play_queue_index) {
            self.play_queue_at(idx);
        }
        if let Some(idx) = main_action
            .remove_queue_index
            .or(main_action.now_playing.remove_queue_index)
        {
            if idx < self.queue.len() {
                self.queue.remove(idx);
                if let Some(cur) = self.queue_index {
                    if idx == cur {
                        self.audio.stop();
                        self.queue_index = None;
                    } else if idx < cur {
                        self.queue_index = Some(cur - 1);
                    }
                }
                self.sync_headless();
            }
        }
        if main_action.shuffle_queue || main_action.now_playing.shuffle_queue {
            self.shuffle = true;
            self.shuffle_upcoming_queue();
            self.show_toast(ctx, ToastKind::Info, "Queue shuffled");
        }
        if main_action.clear_queue || main_action.now_playing.clear_queue {
            self.audio.stop();
            self.queue.clear();
            self.queue_index = None;
            self.current_quality = None;
            self.now_playing_open = false;
            self.sync_headless();
        }
        if let Some(track) = main_action.enqueue_track {
            let title = track.title.clone();
            self.queue.push(track);
            self.sync_headless();
            self.show_toast(ctx, ToastKind::Info, format!("Added '{title}' to queue"));
        }
        if let Some((tid, liked)) = main_action.toggle_like.or(main_action.now_playing.toggle_like) {
            self.toggle_like(ctx, tid, liked);
        }
        if main_action.load_more_likes {
            self.trigger_likes(true);
        }
        if main_action.refresh_likes {
            self.trigger_likes(false);
        }
        if let Some(pid) = main_action.open_playlist {
            self.trigger_playlist_tracks(pid, true);
        }
        if let Some(pid) = main_action.play_playlist {
            let loaded = self
                .playlists
                .iter()
                .find(|p| p.id == pid)
                .map(|p| p.tracks.clone())
                .unwrap_or_default();
            if !loaded.is_empty() {
                self.queue = loaded;
                self.play_queue_at(0);
            } else {
                self.pending_play_playlist_id = Some(pid);
                self.trigger_playlist_tracks(pid, false);
            }
        }
        if main_action.close_playlist {
            self.selected_playlist_id = None;
        }
        if main_action.refresh_playlists {
            self.trigger_playlists();
        }
        if main_action.open_account_settings {
            self.now_playing_open = false;
            self.active_tab = NavTab::Settings;
            self.settings_tab = SettingsTab::Account;
        }
        if main_action.now_playing.close {
            self.now_playing_open = false;
        }
        if let Some(url) = main_action.now_playing.copy_link {
            ctx.copy_text(url);
            self.show_toast(ctx, ToastKind::Success, "Track link copied");
        }

        // Handle Settings actions
        let st = main_action.settings;
        if st.eq_changed {
            self.audio.set_eq(
                self.config.eq_enabled,
                &self.config.eq_gains,
                self.config.eq_no_clip,
            );
        }
        if let Some(spd) = st.speed_changed {
            self.audio.set_speed(spd);
        }
        if let Some(dev) = st.output_device_changed {
            let label = dev.as_deref().unwrap_or("System Default").to_string();
            self.audio.set_output_device(dev);
            self.show_toast(ctx, ToastKind::Info, format!("Audio output: {label}"));
        }
        if st.refresh_devices {
            self.output_devices = list_output_devices();
        }
        if st.clear_cache {
            match self.audio.clear_cache() {
                Ok(n) => {
                    let (b, c) = self.audio.cache_stats();
                    self.cache_bytes = b;
                    self.cache_tracks = c;
                    self.show_toast(
                        ctx,
                        ToastKind::Success,
                        format!("Cleared {n} cached audio files"),
                    );
                }
                Err(e) => self.show_toast(ctx, ToastKind::Error, e),
            }
        }
        if st.refresh_cache_stats {
            let (b, c) = self.audio.cache_stats();
            self.cache_bytes = b;
            self.cache_tracks = c;
        }
        if let Some(tok) = st.sign_in_token {
            self.sign_in_with_token(&tok);
        }
        if st.logout {
            self.logout(ctx);
        }
        if st.refresh_library {
            self.trigger_likes(false);
            self.trigger_playlists();
            self.show_toast(ctx, ToastKind::Info, "Syncing SoundCloud library...");
        }
        if st.config_changed {
            self.save_config();
            self.sync_headless();
        }

        // ── 6. Frameless Window Buttons + Toast Overlay ──────────────────────
        render_window_controls(ctx, self.frameless);
        let toast_active = self.render_toast(ctx, now);

        // ── 7. Ultra-Low-CPU Frame Pacing (ytm-rs model) ─────────────────────
        // Never schedule repaints while draining/hidden!
        if self.hide_stage == HideStage::Visible {
            if self.is_buffering || crossfading || accent_shifting {
                ctx.request_repaint_after(Duration::from_millis(33));
            } else if snap.is_playing {
                if self.config.backdrop_style == BackdropStyle::Kawarp {
                    // 24 fps on immersive Now Playing, 15 fps on browse pages (ultra smooth & <1% CPU)
                    let ms = if self.now_playing_open { 40 } else { 66 };
                    ctx.request_repaint_after(Duration::from_millis(ms));
                } else {
                    // Static backdrop: 4 fps for smooth seek line & timestamp ticks (~0.2% CPU)
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
            } else if toast_active {
                ctx.request_repaint_after(Duration::from_millis(66));
            }
        }
    }
}
