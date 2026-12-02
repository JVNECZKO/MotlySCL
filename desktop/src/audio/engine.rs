use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::num::{NonZeroU16, NonZeroU32};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait};
use crossbeam_channel::Sender as CbSender;
use rodio::mixer::Mixer;
use rodio::stream::{DeviceSinkBuilder, MixerDeviceSink};
use rodio::Player;

use crate::api::SoundCloudClient;
use crate::audio::cache::{
    get_live, is_valid_cached_file, register_live, AudioCache, DiskStreamSink, GrowingReader,
    STREAM_WAITING,
};
use crate::audio::decode::{create_player_from_reader, is_ogg_opus};
use crate::audio::eq::{EqParams, Gains};
use crate::audio::headless::BgAction;
use crate::models::{AppEvent, StreamQuality};

const STREAM_START_BYTES: u64 = 128 * 1024;
const DEVICE_RETRY_MIN_MS: u64 = 1_000;
const DEVICE_RETRY_MAX_MS: u64 = 30_000;
const DEVICE_INIT_WAIT_MS: u64 = 600;
const WATCHER_INTERVAL_MS: u64 = 500;
const STALL_THRESHOLD_MS: u64 = 3_000;
const STALL_COOLDOWN_MS: u64 = 10_000;
const ENDED_SUPPRESS_MS: u64 = 1_200;

enum AudioThreadCmd {
    Reconnect,
    SwitchDevice(Option<String>),
}

#[derive(Debug, Clone, Default)]
pub struct PlaybackSnapshot {
    pub has_track: bool,
    pub is_playing: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
}

pub struct PlayTrackRequest {
    pub track_id: u64,
    pub duration_hint_ms: u64,
    pub prefer_hq: bool,
    pub cache_limit_mb: u64,
}

struct ActiveSource {
    track_id: u64,
    cached_path: Option<PathBuf>,
    duration_secs: f64,
}

fn lock_unpoisoned<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lists available OS audio output device names for the Settings device selector.
pub fn list_output_devices() -> Vec<String> {
    let host = cpal::default_host();
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    let mut names = BTreeSet::new();
    for dev in devices {
        if let Ok(desc) = dev.description() {
            let name = desc.name().trim().to_string();
            if !name.is_empty() {
                names.insert(name);
            }
        }
    }
    names.into_iter().collect()
}

/// Streaming low-RAM audio engine backed by `rodio` + `cpal` + lock-free 10-band EQ.
/// Holds only file paths on disk (never full-track byte buffers in RAM).
#[derive(Clone)]
pub struct AudioEngine {
    player: Arc<Mutex<Option<Player>>>,
    mixer: Arc<Mutex<Mixer>>,
    volume: Arc<Mutex<f32>>,
    speed: Arc<Mutex<f32>>,
    selected_device: Arc<Mutex<Option<String>>>,
    eq_params: Arc<EqParams>,
    active: Arc<Mutex<Option<ActiveSource>>>,
    position_secs: Arc<Mutex<f64>>,
    has_track: Arc<AtomicBool>,
    ended_notified: Arc<AtomicBool>,
    suppress_ended_until_ms: Arc<AtomicU64>,
    device_ready: Arc<AtomicBool>,
    device_error: Arc<AtomicBool>,
    device_reconnected: Arc<AtomicBool>,
    load_gen: Arc<AtomicU64>,
    audio_tx: Sender<AudioThreadCmd>,
    bg_tx: Arc<Mutex<Option<CbSender<BgAction>>>>,
    window_hidden: Arc<AtomicBool>,
    pub cache: AudioCache,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn open_device_sink(
    preferred_name: Option<&str>,
    reconnect_tx: &Sender<AudioThreadCmd>,
    error_flag: &Arc<AtomicBool>,
) -> Result<MixerDeviceSink, String> {
    let sent = Arc::new(AtomicBool::new(false));
    let sent_clone = sent.clone();
    let tx = reconnect_tx.clone();
    let err_flag = error_flag.clone();

    let builder = if let Some(target_name) = preferred_name.filter(|s| !s.trim().is_empty()) {
        let host = cpal::default_host();
        let matched = host
            .output_devices()
            .ok()
            .and_then(|mut devs| {
                devs.find(|d| {
                    d.description()
                        .ok()
                        .is_some_and(|desc| desc.name() == target_name)
                })
            });
        match matched {
            Some(dev) => DeviceSinkBuilder::from_device(dev)
                .map_err(|e| format!("Audio device error: {e}"))?,
            None => DeviceSinkBuilder::from_default_device()
                .map_err(|e| format!("Audio device error: {e}"))?,
        }
    } else {
        DeviceSinkBuilder::from_default_device()
            .map_err(|e| format!("Audio device error: {e}"))?
    };

    let mut sink = builder
        .with_error_callback(move |_err: cpal::StreamError| {
            err_flag.store(true, Ordering::Relaxed);
            if !sent_clone.swap(true, Ordering::Relaxed) {
                let _ = tx.send(AudioThreadCmd::Reconnect);
            }
        })
        .open_stream()
        .map_err(|e| format!("Audio stream open failed: {e}"))?;
    sink.log_on_drop(false);
    Ok(sink)
}

impl AudioEngine {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cache_dir: PathBuf,
        initial_volume: f32,
        initial_speed: f32,
        initial_device: Option<String>,
        eq_params: Arc<EqParams>,
        event_tx: CbSender<AppEvent>,
        window_hidden: Arc<AtomicBool>,
        repaint_notify: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<AudioThreadCmd>();
        let device_ready = Arc::new(AtomicBool::new(false));
        let device_error = Arc::new(AtomicBool::new(false));
        let device_reconnected = Arc::new(AtomicBool::new(false));

        let (silent_mixer, _silent_out) = rodio::mixer::mixer(
            NonZeroU16::new(2).unwrap(),
            NonZeroU32::new(48_000).unwrap(),
        );
        let shared_mixer = Arc::new(Mutex::new(silent_mixer));
        let selected_device = Arc::new(Mutex::new(initial_device.clone()));

        let mixer_thread = shared_mixer.clone();
        let ready_thread = device_ready.clone();
        let err_thread = device_error.clone();
        let reconn_thread = device_reconnected.clone();
        let tx_thread = cmd_tx.clone();
        let dev_thread = selected_device.clone();

        let _ = std::thread::Builder::new()
            .name("audio-output".into())
            .spawn(move || {
                let mut retry_ms = DEVICE_RETRY_MIN_MS;
                let mut sink = loop {
                    let wanted = lock_unpoisoned(&dev_thread).clone();
                    match open_device_sink(wanted.as_deref(), &tx_thread, &err_thread) {
                        Ok(s) => break s,
                        Err(_) => {
                            err_thread.store(true, Ordering::Relaxed);
                            std::thread::sleep(Duration::from_millis(retry_ms));
                            retry_ms = (retry_ms * 2).min(DEVICE_RETRY_MAX_MS);
                        }
                    }
                };
                *lock_unpoisoned(&mixer_thread) = sink.mixer().clone();
                err_thread.store(false, Ordering::Relaxed);
                ready_thread.store(true, Ordering::Release);
                reconn_thread.store(true, Ordering::Release);

                while let Ok(cmd) = cmd_rx.recv() {
                    let wanted = match cmd {
                        AudioThreadCmd::Reconnect => {
                            std::thread::sleep(Duration::from_millis(350));
                            lock_unpoisoned(&dev_thread).clone()
                        }
                        AudioThreadCmd::SwitchDevice(new_dev) => {
                            *lock_unpoisoned(&dev_thread) = new_dev.clone();
                            new_dev
                        }
                    };
                    if let Ok(new_sink) = open_device_sink(wanted.as_deref(), &tx_thread, &err_thread)
                    {
                        *lock_unpoisoned(&mixer_thread) = new_sink.mixer().clone();
                        drop(std::mem::replace(&mut sink, new_sink));
                        err_thread.store(false, Ordering::Relaxed);
                        ready_thread.store(true, Ordering::Release);
                        reconn_thread.store(true, Ordering::Release);
                    } else {
                        err_thread.store(true, Ordering::Relaxed);
                    }
                }
            });

        let engine = Self {
            player: Arc::new(Mutex::new(None)),
            mixer: shared_mixer,
            volume: Arc::new(Mutex::new(initial_volume.clamp(0.0, 1.0))),
            speed: Arc::new(Mutex::new(initial_speed.clamp(0.5, 2.0))),
            selected_device,
            eq_params,
            active: Arc::new(Mutex::new(None)),
            position_secs: Arc::new(Mutex::new(0.0)),
            has_track: Arc::new(AtomicBool::new(false)),
            ended_notified: Arc::new(AtomicBool::new(false)),
            suppress_ended_until_ms: Arc::new(AtomicU64::new(0)),
            device_ready,
            device_error,
            device_reconnected,
            load_gen: Arc::new(AtomicU64::new(0)),
            audio_tx: cmd_tx,
            bg_tx: Arc::new(Mutex::new(None)),
            window_hidden,
            cache: AudioCache::new(cache_dir),
        };

        engine.spawn_watcher(event_tx, repaint_notify);
        engine
    }

    pub fn attach_headless_tx(&self, tx: CbSender<BgAction>) {
        *lock_unpoisoned(&self.bg_tx) = Some(tx);
    }

    fn spawn_watcher(
        &self,
        event_tx: CbSender<AppEvent>,
        repaint_notify: Arc<dyn Fn() + Send + Sync>,
    ) {
        let engine = self.clone();
        let _ = std::thread::Builder::new()
            .name("audio-watcher".into())
            .spawn(move || {
                let mut last_pos_ms = 0u64;
                let mut last_progress = Instant::now();
                let mut stall_cooldown = Instant::now();

                loop {
                    std::thread::sleep(Duration::from_millis(WATCHER_INTERVAL_MS));

                    if engine.device_reconnected.swap(false, Ordering::Acquire) {
                        let _ = engine.reload_on_current_device();
                    }

                    if !engine.has_track.load(Ordering::Relaxed) {
                        last_pos_ms = 0;
                        last_progress = Instant::now();
                        continue;
                    }

                    let snapshot = {
                        let guard = lock_unpoisoned(&engine.player);
                        match guard.as_ref() {
                            None => None,
                            Some(p) if p.empty() => Some((true, 0.0, 0, false)),
                            Some(p) => {
                                let pos = p.get_pos();
                                Some((
                                    false,
                                    pos.as_secs_f64(),
                                    pos.as_millis() as u64,
                                    !p.is_paused(),
                                ))
                            }
                        }
                    };

                    let Some((is_empty, pos_secs, pos_ms, playing)) = snapshot else {
                        continue;
                    };

                    if is_empty {
                        let suppressed =
                            now_ms() < engine.suppress_ended_until_ms.load(Ordering::Relaxed);
                        if !engine.device_error.load(Ordering::Relaxed)
                            && !suppressed
                            && !engine.ended_notified.swap(true, Ordering::Relaxed)
                        {
                            if engine.window_hidden.load(Ordering::Acquire) {
                                if let Some(ref tx) = *lock_unpoisoned(&engine.bg_tx) {
                                    let _ = tx.send(BgAction::AudioEnded);
                                }
                            } else {
                                let _ = event_tx.send(AppEvent::AudioEnded);
                                repaint_notify();
                            }
                        }
                        continue;
                    }

                    *lock_unpoisoned(&engine.position_secs) = pos_secs;

                    let now = Instant::now();
                    if !playing
                        || pos_ms > last_pos_ms
                        || pos_ms < last_pos_ms.saturating_sub(500)
                    {
                        last_pos_ms = pos_ms;
                        last_progress = now;
                        continue;
                    }

                    if now < stall_cooldown || STREAM_WAITING.load(Ordering::Relaxed) {
                        last_progress = now;
                        continue;
                    }

                    if now.duration_since(last_progress).as_millis() as u64 > STALL_THRESHOLD_MS {
                        let _ = engine.audio_tx.send(AudioThreadCmd::Reconnect);
                        stall_cooldown = now + Duration::from_millis(STALL_COOLDOWN_MS);
                        last_progress = now;
                    }
                }
            });
    }

    async fn wait_device_ready(&self) {
        if self.device_ready.load(Ordering::Acquire) {
            return;
        }
        let deadline = Instant::now() + Duration::from_millis(DEVICE_INIT_WAIT_MS);
        while !self.device_ready.load(Ordering::Acquire) && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    fn suppress_ended(&self) {
        self.suppress_ended_until_ms
            .store(now_ms() + ENDED_SUPPRESS_MS, Ordering::Relaxed);
    }

    fn commit_player(
        &self,
        new_player: Player,
        track_id: u64,
        cached_path: Option<PathBuf>,
        duration_secs: f64,
    ) {
        self.suppress_ended();
        {
            let mut guard = lock_unpoisoned(&self.player);
            if let Some(old) = guard.take() {
                old.stop();
            }
            *guard = Some(new_player);
        }
        *lock_unpoisoned(&self.active) = Some(ActiveSource {
            track_id,
            cached_path,
            duration_secs,
        });
        *lock_unpoisoned(&self.position_secs) = 0.0;
        self.has_track.store(true, Ordering::Relaxed);
        self.ended_notified.store(false, Ordering::Relaxed);
        self.device_error.store(false, Ordering::Relaxed);
    }

    fn reload_on_current_device(&self) -> Result<(), String> {
        let (path, track_id, resume_pos, was_paused) = {
            let active = lock_unpoisoned(&self.active);
            let Some(ref src) = *active else {
                return Ok(());
            };
            let Some(ref p) = src.cached_path else {
                return Ok(());
            };
            let paused = lock_unpoisoned(&self.player)
                .as_ref()
                .map(|pl| pl.is_paused())
                .unwrap_or(false);
            let pos = *lock_unpoisoned(&self.position_secs);
            (p.clone(), src.track_id, pos, paused)
        };

        let (new_player, _) = self.build_player_from_file(&path, was_paused)?;
        if resume_pos.is_finite() && resume_pos > 0.5 {
            let _ = new_player.try_seek(Duration::from_secs_f64(resume_pos));
        }
        self.suppress_ended();
        let mut guard = lock_unpoisoned(&self.player);
        if let Some(old) = guard.take() {
            old.stop();
        }
        *guard = Some(new_player);
        let _ = track_id;
        Ok(())
    }

    fn build_player_from_file(
        &self,
        path: &PathBuf,
        start_paused: bool,
    ) -> Result<(Player, Option<f64>), String> {
        let mut file =
            File::open(path).map_err(|e| format!("Failed to open {}: {e}", path.display()))?;
        let byte_len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let mut head = [0u8; 64];
        let n = file.read(&mut head).unwrap_or(0);
        drop(file);

        let opus = is_ogg_opus(&head[..n]);
        let file =
            File::open(path).map_err(|e| format!("Failed to reopen {}: {e}", path.display()))?;
        let mixer = lock_unpoisoned(&self.mixer).clone();
        let vol = *lock_unpoisoned(&self.volume);
        let speed = *lock_unpoisoned(&self.speed);
        create_player_from_reader(
            file,
            byte_len,
            true,
            opus,
            &mixer,
            vol,
            speed,
            self.eq_params.clone(),
            start_paused,
        )
    }

    pub fn set_output_device(&self, device_name: Option<String>) {
        let _ = self.audio_tx.send(AudioThreadCmd::SwitchDevice(device_name));
    }

    pub fn set_speed(&self, speed: f32) {
        let clamped = speed.clamp(0.5, 2.0);
        *lock_unpoisoned(&self.speed) = clamped;
        if let Some(ref p) = *lock_unpoisoned(&self.player) {
            p.set_speed(clamped);
        }
    }

    pub fn set_eq(&self, enabled: bool, gains: &Gains, no_clip: bool) {
        self.eq_params.set(enabled, gains, no_clip);
    }

    pub fn eq_active(&self) -> bool {
        self.eq_params.is_active()
    }

    pub fn active_track_id(&self) -> Option<u64> {
        lock_unpoisoned(&self.active).as_ref().map(|a| a.track_id)
    }

    pub fn cache_stats(&self) -> (u64, usize) {
        self.cache.stats()
    }

    pub fn clear_cache(&self) -> Result<usize, String> {
        self.cache.clear(self.active_track_id())
    }

    #[allow(dead_code)]
    pub fn selected_device(&self) -> Option<String> {
        lock_unpoisoned(&self.selected_device).clone()
    }

    /// Plays a track by ID: uses disk cache immediately if present, otherwise streams via
    /// `.part` + `GrowingReader` starting playback as soon as 128 KB arrives.
    pub fn play_track(
        &self,
        rt: &tokio::runtime::Handle,
        client: SoundCloudClient,
        req: PlayTrackRequest,
        event_tx: CbSender<AppEvent>,
        repaint_notify: Arc<dyn Fn() + Send + Sync>,
    ) -> u64 {
        let PlayTrackRequest {
            track_id,
            duration_hint_ms,
            prefer_hq,
            cache_limit_mb,
        } = req;
        let generation = self.load_gen.fetch_add(1, Ordering::Relaxed) + 1;
        let engine = self.clone();
        let fallback_duration = (duration_hint_ms as f64) / 1000.0;

        rt.spawn(async move {
            engine.wait_device_ready().await;

            // 1. Fast cached path (opens File directly via 64 KB BufReader, zero full-track RAM).
            if let Some(cached) = engine.cache.resolve_valid_cached(track_id) {
                let engine_clone = engine.clone();
                let path_clone = cached.clone();
                let res = tokio::task::spawn_blocking(move || {
                    engine_clone.build_player_from_file(&path_clone, false)
                })
                .await
                .map_err(|e| format!("Audio decode join failed: {e}"))
                .and_then(|r| r);

                if engine.load_gen.load(Ordering::Relaxed) != generation {
                    if let Ok((p, _)) = res {
                        p.stop();
                    }
                    return;
                }
                match res {
                    Ok((player, decoded_dur)) => {
                        let dur = decoded_dur.unwrap_or(fallback_duration).max(fallback_duration);
                        let quality = engine.cache.read_quality(track_id);
                        engine.commit_player(player, track_id, Some(cached), dur);
                        let _ = event_tx.send(AppEvent::TrackLoadReady {
                            generation,
                            quality,
                        });
                        repaint_notify();
                        return;
                    }
                    Err(_) => {
                        let _ = std::fs::remove_file(&cached);
                    }
                }
            }

            // 2. Streaming download + play-while-downloading.
            let final_path = engine.cache.track_path(track_id);
            let part_path = engine.cache.part_path(track_id, generation);
            let live_guard = register_live(track_id, part_path.clone());
            let sink = match DiskStreamSink::create(part_path.clone(), live_guard.live.clone()) {
                Ok(s) => Arc::new(s),
                Err(err) => {
                    let _ = event_tx.send(AppEvent::TrackLoadFailed {
                        generation,
                        error: err,
                    });
                    repaint_notify();
                    return;
                }
            };

            let dl_client = client.clone();
            let dl_sink = sink.clone();
            let dl_final = final_path.clone();
            let dl_task = tokio::spawn(async move {
                let res = dl_client
                    .stream_track_to_sink(track_id, prefer_hq, dl_sink.as_ref())
                    .await;
                match res {
                    Ok(quality) => {
                        live_guard.complete();
                        if let Err(e) = dl_sink.finalize_to(&dl_final) {
                            Err(e)
                        } else {
                            Ok(quality)
                        }
                    }
                    Err(e) => {
                        drop(live_guard);
                        let _ = std::fs::remove_file(&part_path);
                        Err(e)
                    }
                }
            });

            // Wait until >= 128 KB lands or the download finishes cleanly/fails.
            let mut stream_started = false;
            let mut live_probe_failed = false;
            loop {
                if engine.load_gen.load(Ordering::Relaxed) != generation {
                    dl_task.abort();
                    return;
                }

                if !live_probe_failed {
                    if let Some(live) = get_live(track_id) {
                        let total = live.total();
                        let ready = live.written() >= STREAM_START_BYTES
                            || (!live.is_running() && live.written() > 0)
                            || (total > 0 && live.written() >= total);
                        if ready {
                            let live_for_decode = live.clone();
                            let engine_for_decode = engine.clone();
                            let built = tokio::task::spawn_blocking(move || {
                                let mut head = [0u8; 64];
                                let n = File::open(&live_for_decode.part_path)
                                    .and_then(|mut f| f.read(&mut head))
                                    .map_err(|e| format!("Open live stream failed: {e}"))?;
                                let opus = is_ogg_opus(&head[..n]);
                                let total = live_for_decode.total();
                                let reader = GrowingReader::open(live_for_decode)
                                    .map_err(|e| format!("GrowingReader failed: {e}"))?;
                                let mixer = lock_unpoisoned(&engine_for_decode.mixer).clone();
                                let vol = *lock_unpoisoned(&engine_for_decode.volume);
                                let speed = *lock_unpoisoned(&engine_for_decode.speed);
                                create_player_from_reader(
                                    reader,
                                    total,
                                    false,
                                    opus,
                                    &mixer,
                                    vol,
                                    speed,
                                    engine_for_decode.eq_params.clone(),
                                    false,
                                )
                            })
                            .await
                            .map_err(|e| format!("Live decode task error: {e}"))
                            .and_then(|r| r);

                            if engine.load_gen.load(Ordering::Relaxed) != generation {
                                if let Ok((p, _)) = built {
                                    p.stop();
                                }
                                dl_task.abort();
                                return;
                            }

                            match built {
                                Ok((player, decoded_dur)) => {
                                    let dur = decoded_dur
                                        .unwrap_or(fallback_duration)
                                        .max(fallback_duration);
                                    engine.commit_player(player, track_id, None, dur);
                                    let _ = event_tx.send(AppEvent::TrackLoadReady {
                                        generation,
                                        quality: if prefer_hq {
                                            StreamQuality::Hq256
                                        } else {
                                            StreamQuality::Standard
                                        },
                                    });
                                    repaint_notify();
                                    stream_started = true;
                                    break;
                                }
                                Err(_) => {
                                    live_probe_failed = true;
                                }
                            }
                        }
                    }
                }

                if dl_task.is_finished() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(35)).await;
            }

            // Await final download result so quality badge updates and final cached path is recorded.
            match dl_task.await {
                Ok(Ok(quality)) => {
                    engine.cache.write_quality(track_id, quality);
                    if engine.load_gen.load(Ordering::Relaxed) != generation {
                        return;
                    }
                    if stream_started {
                        if let Some(ref mut act) = *lock_unpoisoned(&engine.active) {
                            if act.track_id == track_id {
                                act.cached_path = Some(final_path.clone());
                            }
                        }
                        let _ = event_tx.send(AppEvent::TrackLoadReady {
                            generation,
                            quality,
                        });
                        repaint_notify();
                    } else {
                        let engine_clone = engine.clone();
                        let path_clone = final_path.clone();
                        let built = tokio::task::spawn_blocking(move || {
                            engine_clone.build_player_from_file(&path_clone, false)
                        })
                        .await
                        .map_err(|e| format!("Audio decode join failed: {e}"))
                        .and_then(|r| r);

                        if engine.load_gen.load(Ordering::Relaxed) != generation {
                            if let Ok((p, _)) = built {
                                p.stop();
                            }
                            return;
                        }
                        match built {
                            Ok((player, decoded_dur)) => {
                                let dur = decoded_dur
                                    .unwrap_or(fallback_duration)
                                    .max(fallback_duration);
                                engine.commit_player(player, track_id, Some(final_path), dur);
                                let _ = event_tx.send(AppEvent::TrackLoadReady {
                                    generation,
                                    quality,
                                });
                            }
                            Err(e) => {
                                let _ = event_tx.send(AppEvent::TrackLoadFailed {
                                    generation,
                                    error: e,
                                });
                            }
                        }
                        repaint_notify();
                    }

                    // Enforce disk LRU ceiling in the background.
                    let cache = engine.cache.clone();
                    tokio::task::spawn_blocking(move || {
                        cache.enforce_limit(cache_limit_mb, Some(track_id));
                    });
                }
                Ok(Err(err)) => {
                    if engine.load_gen.load(Ordering::Relaxed) == generation && !stream_started {
                        let _ = event_tx.send(AppEvent::TrackLoadFailed {
                            generation,
                            error: err,
                        });
                        repaint_notify();
                    }
                }
                Err(err) => {
                    if engine.load_gen.load(Ordering::Relaxed) == generation && !stream_started {
                        let _ = event_tx.send(AppEvent::TrackLoadFailed {
                            generation,
                            error: format!("Download task failed: {err}"),
                        });
                        repaint_notify();
                    }
                }
            }
        });

        generation
    }

    pub fn play(&self) {
        if self.device_error.load(Ordering::Relaxed) {
            let _ = self.audio_tx.send(AudioThreadCmd::Reconnect);
        }
        if let Some(ref p) = *lock_unpoisoned(&self.player) {
            p.play();
        }
    }

    pub fn pause(&self) {
        if let Some(ref p) = *lock_unpoisoned(&self.player) {
            p.pause();
        }
    }

    pub fn toggle_pause(&self) -> bool {
        if let Some(ref p) = *lock_unpoisoned(&self.player) {
            if p.is_paused() {
                if self.device_error.load(Ordering::Relaxed) {
                    let _ = self.audio_tx.send(AudioThreadCmd::Reconnect);
                }
                p.play();
                return true;
            } else {
                p.pause();
                return false;
            }
        }
        false
    }

    pub fn stop(&self) {
        self.has_track.store(false, Ordering::Relaxed);
        self.load_gen.fetch_add(1, Ordering::Relaxed);
        if let Some(old) = lock_unpoisoned(&self.player).take() {
            old.stop();
        }
        *lock_unpoisoned(&self.active) = None;
        *lock_unpoisoned(&self.position_secs) = 0.0;
    }

    pub fn set_volume(&self, vol: f32) {
        let clamped = vol.clamp(0.0, 1.0);
        *lock_unpoisoned(&self.volume) = clamped;
        if let Some(ref p) = *lock_unpoisoned(&self.player) {
            p.set_volume(clamped);
        }
    }

    pub fn seek(&self, target_secs: f64) -> Result<(), String> {
        if !target_secs.is_finite() {
            return Err("Invalid seek position".to_string());
        }
        let target_secs = target_secs.clamp(0.0, 86_400.0);
        self.suppress_ended();

        {
            let guard = lock_unpoisoned(&self.player);
            if let Some(ref p) = *guard {
                if p.try_seek(Duration::from_secs_f64(target_secs)).is_ok() {
                    *lock_unpoisoned(&self.position_secs) = target_secs;
                    self.ended_notified.store(false, Ordering::Relaxed);
                    return Ok(());
                }
            }
        }

        let (path, was_paused) = {
            let active = lock_unpoisoned(&self.active);
            let Some(ref src) = *active else {
                return Err("No active track".to_string());
            };
            let path = src
                .cached_path
                .clone()
                .or_else(|| {
                    is_valid_cached_file(&self.cache.track_path(src.track_id))
                        .then(|| self.cache.track_path(src.track_id))
                })
                .ok_or_else(|| "Track still downloading; seek available shortly".to_string())?;
            let paused = lock_unpoisoned(&self.player)
                .as_ref()
                .map(|p| p.is_paused())
                .unwrap_or(false);
            (path, paused)
        };

        let (new_player, _) = self.build_player_from_file(&path, was_paused)?;
        if target_secs > 0.0 {
            new_player
                .try_seek(Duration::from_secs_f64(target_secs))
                .map_err(|e| format!("Seek error: {e}"))?;
        }
        let mut guard = lock_unpoisoned(&self.player);
        if let Some(old) = guard.take() {
            old.stop();
        }
        *guard = Some(new_player);
        *lock_unpoisoned(&self.position_secs) = target_secs;
        self.ended_notified.store(false, Ordering::Relaxed);
        Ok(())
    }

    pub fn snapshot(&self) -> PlaybackSnapshot {
        let has_track = self.has_track.load(Ordering::Relaxed);
        if !has_track {
            return PlaybackSnapshot::default();
        }
        let is_playing = lock_unpoisoned(&self.player)
            .as_ref()
            .map(|p| !p.is_paused() && !p.empty())
            .unwrap_or(false);
        let position_secs = *lock_unpoisoned(&self.position_secs);
        let duration_secs = lock_unpoisoned(&self.active)
            .as_ref()
            .map(|a| a.duration_secs)
            .unwrap_or(0.0);

        PlaybackSnapshot {
            has_track,
            is_playing,
            position_secs,
            duration_secs,
        }
    }
}
