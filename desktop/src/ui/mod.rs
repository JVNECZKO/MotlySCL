pub mod main_view;
pub mod player_bar;
pub mod sidebar;
pub mod theme;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender};
use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::api::SoundCloudClient;
use crate::artwork::ArtworkCache;
use crate::audio::{AudioEngine, MediaAction, MediaController, PlayTrackRequest};
use crate::config::{normalize_oauth_token, AppConfig};
use crate::models::{AppEvent, NavTab, Playlist, StreamQuality, Track, User};
use crate::platform::{TrayAction, TrayController};
use crate::ui::main_view::{render_main_view, MainViewProps};
use crate::ui::player_bar::{render_player_bar, PlayerBarProps};
use crate::ui::sidebar::{render_sidebar, SidebarProps};
use crate::ui::theme::apply_theme;

const SEARCH_PAGE_SIZE: usize = 25;

pub struct MotlyApp {
    rt: tokio::runtime::Handle,
    egui_ctx: egui::Context,
    cfg_path: PathBuf,
    config: AppConfig,
    client: SoundCloudClient,
    audio: AudioEngine,
    artwork: ArtworkCache,
    media: MediaController,
    tray: Option<TrayController>,

    event_tx: Sender<AppEvent>,
    event_rx: Receiver<AppEvent>,
    media_rx: Receiver<MediaAction>,
    tray_rx: Receiver<TrayAction>,

    active_tab: NavTab,
    user: Option<User>,
    token_input: String,
    auth_busy: bool,
    auth_error: Option<String>,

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
    playlists_busy: bool,
    playlists_error: Option<String>,

    queue: Vec<Track>,
    queue_index: Option<usize>,
    current_quality: Option<StreamQuality>,
    active_load_gen: u64,
    is_buffering: bool,
    drag_seek_secs: Option<f64>,
    muted_restore: Option<f32>,
    last_media_playing: Option<bool>,
    explicit_quit: bool,
}

impl MotlyApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        rt: tokio::runtime::Handle,
        cfg_path: PathBuf,
        cache_dir: PathBuf,
        config: AppConfig,
    ) -> Self {
        apply_theme(&cc.egui_ctx);

        let (event_tx, event_rx) = crossbeam_channel::unbounded();
        let (media_tx, media_rx) = crossbeam_channel::unbounded();
        let (tray_tx, tray_rx) = crossbeam_channel::unbounded();

        let ctx_repaint = cc.egui_ctx.clone();
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(move || ctx_repaint.request_repaint());

        let hwnd_ptr: Option<*mut std::ffi::c_void> = cc
            .window_handle()
            .ok()
            .and_then(|h| match h.as_raw() {
                RawWindowHandle::Win32(win) => Some(win.hwnd.get() as *mut std::ffi::c_void),
                _ => None,
            });
        let hwnd_isize: Option<isize> = hwnd_ptr.map(|p| p as isize);

        let client = SoundCloudClient::new(config.oauth_token.clone(), config.client_id.clone())
            .expect("HTTP client creation");
        let audio = AudioEngine::new(cache_dir, config.volume, event_tx.clone(), repaint.clone());
        let artwork = ArtworkCache::new(rt.clone());
        let media = MediaController::start(hwnd_ptr, media_tx, repaint.clone());
        let tray = TrayController::init(hwnd_isize, tray_tx, repaint);

        let has_saved_token = config.oauth_token.is_some();
        let mut app = Self {
            rt,
            egui_ctx: cc.egui_ctx.clone(),
            cfg_path,
            config,
            client,
            audio,
            artwork,
            media,
            tray,
            event_tx,
            event_rx,
            media_rx,
            tray_rx,
            active_tab: if has_saved_token {
                NavTab::Likes
            } else {
                NavTab::Search
            },
            user: None,
            token_input: String::new(),
            auth_busy: false,
            auth_error: None,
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
            playlists_busy: false,
            playlists_error: None,
            queue: Vec::new(),
            queue_index: None,
            current_quality: None,
            active_load_gen: 0,
            is_buffering: false,
            drag_seek_secs: None,
            muted_restore: None,
            last_media_playing: None,
            explicit_quit: false,
        };

        if has_saved_token {
            app.trigger_verify_auth();
        }

        app
    }

    fn save_config(&self) {
        let _ = self.config.save_to(&self.cfg_path);
    }

    fn current_track(&self) -> Option<&Track> {
        self.queue_index.and_then(|idx| self.queue.get(idx))
    }

    fn trigger_verify_auth(&mut self) {
        if self.auth_busy {
            return;
        }
        self.auth_busy = true;
        self.auth_error = None;
        let client = self.client.clone();
        let tx = self.event_tx.clone();
        let ctx = self.egui_ctx.clone();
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
            ctx.request_repaint();
        });
    }

    fn sign_in_with_token(&mut self, raw: &str) {
        let Some(token) = normalize_oauth_token(raw) else {
            self.auth_error = Some("Invalid oauth_token".to_string());
            return;
        };
        self.config.oauth_token = Some(token.clone());
        self.save_config();
        let client = self.client.clone();
        self.rt.block_on(client.set_oauth_token(Some(token)));
        self.token_input.clear();
        self.trigger_verify_auth();
    }

    fn logout(&mut self) {
        self.user = None;
        self.config.oauth_token = None;
        self.save_config();
        self.likes_tracks.clear();
        self.likes_next_href = None;
        self.playlists.clear();
        self.selected_playlist_id = None;
        self.auth_error = None;
        let client = self.client.clone();
        self.rt.block_on(client.set_oauth_token(None));
    }

    fn trigger_search(&mut self, query: String, append: bool) {
        let trimmed = query.trim().to_string();
        if trimmed.is_empty() || self.search_busy {
            return;
        }
        self.search_busy = true;
        self.search_error = None;
        let offset = if append { self.search_results.len() } else { 0 };
        let client = self.client.clone();
        let tx = self.event_tx.clone();
        let ctx = self.egui_ctx.clone();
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
            ctx.request_repaint();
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
        let ctx = self.egui_ctx.clone();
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
            ctx.request_repaint();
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
        let ctx = self.egui_ctx.clone();
        self.rt.spawn(async move {
            match client.fetch_playlists(uid).await {
                Ok(pls) => {
                    let _ = tx.send(AppEvent::PlaylistsLoaded(pls));
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::PlaylistsFailed(e));
                }
            }
            ctx.request_repaint();
        });
    }

    fn trigger_playlist_tracks(&mut self, playlist_id: u64) {
        self.selected_playlist_id = Some(playlist_id);
        self.playlists_busy = true;
        let client = self.client.clone();
        let tx = self.event_tx.clone();
        let ctx = self.egui_ctx.clone();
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
            ctx.request_repaint();
        });
    }

    fn play_queue_at(&mut self, index: usize, ctx: &egui::Context) {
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

        let ctx_clone = ctx.clone();
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(move || ctx_clone.request_repaint());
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
            repaint,
        );
    }

    fn play_next(&mut self, ctx: &egui::Context) {
        if self.queue.is_empty() {
            return;
        }
        let next_idx = match self.queue_index {
            Some(i) if i + 1 < self.queue.len() => i + 1,
            _ => 0,
        };
        self.play_queue_at(next_idx, ctx);
    }

    fn play_prev(&mut self, ctx: &egui::Context) {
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
        self.play_queue_at(prev_idx, ctx);
    }

    fn toggle_play_or_start(&mut self, ctx: &egui::Context) {
        let snap = self.audio.snapshot();
        if snap.has_track {
            let now_playing = self.audio.toggle_pause();
            self.media.set_playback(now_playing, snap.position_secs);
            self.last_media_playing = Some(now_playing);
        } else if !self.queue.is_empty() {
            let idx = self.queue_index.unwrap_or(0);
            self.play_queue_at(idx, ctx);
        }
    }

    fn toggle_like(&mut self, track_id: u64, now_liked: bool) {
        let Some(uid) = self.user.as_ref().map(|u| u.id) else {
            self.auth_error = Some("Sign in to like tracks".to_string());
            return;
        };
        self.apply_like_state(track_id, now_liked);

        let client = self.client.clone();
        let tx = self.event_tx.clone();
        let ctx = self.egui_ctx.clone();
        self.rt.spawn(async move {
            if let Err(e) = client.set_track_liked(uid, track_id, now_liked).await {
                let _ = tx.send(AppEvent::LikeToggleFailed {
                    track_id,
                    revert_to: !now_liked,
                    error: e,
                });
                ctx.request_repaint();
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
                    self.user = Some(user);
                    self.trigger_likes(false);
                    self.trigger_playlists();
                }
                AppEvent::AuthFailed(err) => {
                    self.auth_busy = false;
                    self.auth_error = Some(err);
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
                    self.search_error = Some(err);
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
                    self.likes_error = Some(err);
                }
                AppEvent::PlaylistsLoaded(pls) => {
                    self.playlists_busy = false;
                    self.playlists = pls;
                }
                AppEvent::PlaylistsFailed(err) => {
                    self.playlists_busy = false;
                    self.playlists_error = Some(err);
                }
                AppEvent::PlaylistTracksLoaded {
                    playlist_id,
                    tracks,
                } => {
                    self.playlists_busy = false;
                    if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
                        pl.tracks = tracks;
                    }
                }
                AppEvent::PlaylistTracksFailed(err) => {
                    self.playlists_busy = false;
                    self.playlists_error = Some(err);
                }
                AppEvent::LikeToggleFailed {
                    track_id,
                    revert_to,
                    error,
                } => {
                    self.apply_like_state(track_id, revert_to);
                    self.auth_error = Some(error);
                }
                AppEvent::TrackLoadReady {
                    generation,
                    quality,
                } => {
                    if generation == self.active_load_gen {
                        self.is_buffering = false;
                        self.current_quality = Some(quality);
                    }
                }
                AppEvent::TrackLoadFailed { generation, error } => {
                    if generation == self.active_load_gen {
                        self.is_buffering = false;
                        self.search_error = Some(error);
                    }
                }
                AppEvent::AudioEnded => {
                    self.play_next(ctx);
                }
            }
        }

        while let Ok(action) = self.media_rx.try_recv() {
            match action {
                MediaAction::Play => self.audio.play(),
                MediaAction::Pause => self.audio.pause(),
                MediaAction::Toggle => self.toggle_play_or_start(ctx),
                MediaAction::Next => self.play_next(ctx),
                MediaAction::Previous => self.play_prev(ctx),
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
                TrayAction::ToggleWindow => {}
                TrayAction::PlayPause => self.toggle_play_or_start(ctx),
                TrayAction::Next => self.play_next(ctx),
                TrayAction::Previous => self.play_prev(ctx),
                TrayAction::Quit => {
                    self.explicit_quit = true;
                    self.audio.stop();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}

impl eframe::App for MotlyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Intercept OS window close -> hide to System Tray unless Quit was requested from Tray.
        let tray_quit = self.tray.as_ref().is_some_and(|t| t.quit_requested());
        if tray_quit && !self.explicit_quit {
            self.explicit_quit = true;
            self.audio.stop();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if ctx.input(|i| i.viewport().close_requested()) && !self.explicit_quit {
            if let Some(ref tray) = self.tray {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                tray.hide();
                return;
            }
        }

        self.drain_events(ctx);
        self.artwork.drain_ready(ctx);

        let snap = self.audio.snapshot();
        if snap.has_track && self.last_media_playing != Some(snap.is_playing) {
            self.last_media_playing = Some(snap.is_playing);
            self.media.set_playback(snap.is_playing, snap.position_secs);
        }

        // Global keyboard shortcuts when no text box holds focus.
        if !ctx.wants_keyboard_input() {
            let space = ctx.input(|i| i.key_pressed(egui::Key::Space));
            let next_key = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::ArrowRight));
            let prev_key = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::ArrowLeft));
            if space {
                self.toggle_play_or_start(ctx);
            } else if next_key {
                self.play_next(ctx);
            } else if prev_key {
                self.play_prev(ctx);
            }
        }

        let cfg_hint = self.cfg_path.display().to_string();
        let side_action = render_sidebar(
            ctx,
            SidebarProps {
                active_tab: &mut self.active_tab,
                user: self.user.as_ref(),
                token_input: &mut self.token_input,
                auth_busy: self.auth_busy,
                auth_error: self.auth_error.as_deref(),
                prefer_hq: &mut self.config.prefer_hq,
                likes_count: self.likes_tracks.len(),
                queue_count: self.queue.len(),
                config_path_hint: &cfg_hint,
            },
        );

        if let Some(tok) = side_action.sign_in_token {
            self.sign_in_with_token(&tok);
        }
        if side_action.logout {
            self.logout();
        }
        if side_action.refresh_library {
            self.trigger_likes(false);
            self.trigger_playlists();
        }
        if side_action.prefer_hq_changed.is_some() {
            self.save_config();
        }

        let current_track_cloned = self.current_track().cloned();
        let bar_action = render_player_bar(
            ctx,
            PlayerBarProps {
                artwork: &mut self.artwork,
                current_track: current_track_cloned.as_ref(),
                snap: &snap,
                quality: self.current_quality,
                buffering: self.is_buffering,
                drag_seek: &mut self.drag_seek_secs,
                volume: &mut self.config.volume,
                muted_restore: &mut self.muted_restore,
            },
        );

        if bar_action.toggle_play {
            self.toggle_play_or_start(ctx);
        }
        if bar_action.next {
            self.play_next(ctx);
        }
        if bar_action.prev {
            self.play_prev(ctx);
        }
        if let Some(secs) = bar_action.seek_secs {
            let _ = self.audio.seek(secs);
            self.media.set_playback(snap.is_playing, secs);
        }
        if let Some(vol) = bar_action.volume_changed {
            self.audio.set_volume(vol);
        }
        if bar_action.volume_committed.is_some() {
            self.save_config();
        }
        if let Some((tid, liked)) = bar_action.toggle_like {
            self.toggle_like(tid, liked);
        }
        if bar_action.open_queue {
            self.active_tab = NavTab::Queue;
        }

        let selected_pl = self
            .selected_playlist_id
            .and_then(|id| self.playlists.iter().find(|p| p.id == id))
            .cloned();

        let main_action = render_main_view(
            ctx,
            MainViewProps {
                active_tab: self.active_tab,
                artwork: &mut self.artwork,
                current_track_id: current_track_cloned.as_ref().map(|t| t.id),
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
                is_authenticated: self.user.is_some(),
            },
        );

        if let Some(q) = main_action.submit_search {
            self.trigger_search(q, false);
        }
        if main_action.load_more_search {
            let q = self.search_query.clone();
            self.trigger_search(q, true);
        }
        if let Some((idx, list)) = main_action.play_track_in_list {
            self.queue = list;
            self.play_queue_at(idx, ctx);
        }
        if let Some(idx) = main_action.play_queue_index {
            self.play_queue_at(idx, ctx);
        }
        if let Some(idx) = main_action.remove_queue_index {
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
            }
        }
        if main_action.clear_queue {
            self.audio.stop();
            self.queue.clear();
            self.queue_index = None;
            self.current_quality = None;
        }
        if let Some(track) = main_action.enqueue_track {
            self.queue.push(track);
        }
        if let Some((tid, liked)) = main_action.toggle_like {
            self.toggle_like(tid, liked);
        }
        if main_action.load_more_likes {
            self.trigger_likes(true);
        }
        if main_action.refresh_likes {
            self.trigger_likes(false);
        }
        if let Some(pid) = main_action.open_playlist {
            self.trigger_playlist_tracks(pid);
        }
        if main_action.close_playlist {
            self.selected_playlist_id = None;
        }
        if main_action.refresh_playlists {
            self.trigger_playlists();
        }

        // Low-CPU reactive repaint policy: 4 Hz while playing + visible, 0 Hz when paused or in tray.
        let window_visible = self.tray.as_ref().is_none_or(|t| t.is_visible());
        if window_visible && (snap.is_playing || self.is_buffering) {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}
