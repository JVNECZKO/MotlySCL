//! Multi-tier playback fallback for DRM-locked (`cbc-encrypted-hls` / `ctr-encrypted-hls`)
//! or snipped SoundCloud Go+ tracks, adapted cleanly from `LazerProOk1/soundcloud_mod`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE, LOCATION, RANGE};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::Mutex;
use url::Url;

use crate::api::stream::{
    is_preview_url, is_streamable_audio_prefix, stream_hls_from_offset,
    stream_progressive_from_offset, OffsetStreamOutcome, StreamSink,
};
use crate::api::zaycev::find_zaycev_audio_url;
use crate::api::{SoundCloudClient, SCNATIVE_STORAGE_HOSTS};
use crate::models::StreamQuality;

#[cfg(target_os = "windows")]
const YTDLP_WIN_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
#[cfg(target_os = "linux")]
const YTDLP_LINUX_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux";
const YTDLP_TIMEOUT: Duration = Duration::from_secs(28);
const YTDLP_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_DURATION_DIFF_SECS: f64 = 15.0;
const YT_RANGE_CHUNK_BYTES: u64 = 2 * 1024 * 1024;
const MIN_FULL_MP3_PREVIEW_THRESHOLD_BYTES: u64 = 560_000;
const BLOCKED_WORDS: [&str; 9] = [
    "cover",
    "karaoke",
    "nightcore",
    "sped up",
    "speed up",
    "slowed",
    "remix",
    "8d",
    "instrumental",
];

static YTDLP_INSTALL_LOCK: Mutex<()> = Mutex::const_new(());
static YTDLP_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct FallbackTrackMeta {
    pub track_id: u64,
    pub title: String,
    pub artist: String,
    pub cache_dir: PathBuf,
}

#[derive(Debug, Deserialize)]
pub(crate) struct YtDlpResolvedDto {
    pub url: String,
    #[serde(default)]
    pub protocol: Option<String>,
    #[serde(default)]
    pub http_headers: Option<HashMap<String, String>>,
    #[serde(default)]
    pub duration: Option<f64>,
}

/// Filters out known 30-second snippet durations so fallback search never rejects full tracks.
pub fn effective_fallback_match_duration(
    duration_hint_secs: f64,
    is_snipped_hint: bool,
) -> Option<f64> {
    if !duration_hint_secs.is_finite() || duration_hint_secs <= 1.0 {
        return None;
    }
    if is_snipped_hint && (27.0..=32.5).contains(&duration_hint_secs) {
        return None;
    }
    Some(duration_hint_secs)
}

fn build_ytdlp_header_map(headers: &Option<HashMap<String, String>>) -> HeaderMap {
    let mut map = HeaderMap::new();
    let Some(hdrs) = headers else {
        return map;
    };
    for (k, v) in hdrs {
        let low = k.to_ascii_lowercase();
        if matches!(low.as_str(), "range" | "host" | "content-length") {
            continue;
        }
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            map.insert(name, val);
        }
    }
    map
}

fn infer_oauth_stream_quality(final_url: &str, default_quality: StreamQuality) -> StreamQuality {
    let lower = final_url.to_ascii_lowercase();
    if lower.contains("aac_256") || (lower.contains("256") && lower.contains("aac")) {
        StreamQuality::Hq256
    } else if lower.contains("aac_160") || (lower.contains("160") && lower.contains("aac")) {
        StreamQuality::Hq160
    } else if lower.contains("mp3") {
        StreamQuality::SqMp3
    } else if lower.contains("opus") {
        StreamQuality::SqOpus
    } else {
        default_quality
    }
}

fn is_mpeg_response(resp: &reqwest::Response, url: &str) -> bool {
    let ct = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    ct.contains("mpeg") || ct.contains("mp3") || url.to_ascii_lowercase().contains(".mp3")
}

async fn consume_oauth_media_response(
    sc: &SoundCloudClient,
    resp: reqwest::Response,
    detected_quality: StreamQuality,
    start_offset_secs: f64,
    duration_hint_secs: f64,
    sink: &dyn StreamSink,
) -> Option<OffsetStreamOutcome> {
    let final_url = resp.url().to_string();
    if is_preview_url(&final_url) {
        return None;
    }
    let ct = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_hls = ct.contains("mpegurl") || final_url.to_ascii_lowercase().contains(".m3u8");
    if is_hls {
        drop(resp);
        if let Ok((_, complete, hls_dur)) = stream_hls_from_offset(
            sc,
            &final_url,
            start_offset_secs,
            duration_hint_secs,
            sink,
        )
        .await
        {
            return Some(OffsetStreamOutcome {
                quality: detected_quality,
                is_complete_from_zero: complete,
                resolved_duration_secs: hls_dur,
            });
        }
        return None;
    }
    if stream_existing_response(resp, duration_hint_secs, sink)
        .await
        .is_ok()
    {
        return Some(OffsetStreamOutcome {
            quality: detected_quality,
            is_complete_from_zero: true,
            resolved_duration_secs: None,
        });
    }
    None
}

/// Resolves and streams a track via the active OAuth gateway (`motlysuana.org` or fallback)
/// using `x-session-id` without forwarding credentials across third-party redirects,
/// rejecting 30-second preview clips so Go+ fallback can engage.
pub(crate) async fn try_stream_oauth_endpoint(
    sc: &SoundCloudClient,
    track_id: u64,
    prefer_hq: bool,
    start_offset_secs: f64,
    duration_hint_secs: f64,
    sink: &dyn StreamSink,
) -> Option<OffsetStreamOutcome> {
    let sid = sc.current_session_id().await?;
    let urn_encoded = format!("soundcloud%3Atracks%3A{track_id}");
    let tiers: &[(&str, StreamQuality)] = if prefer_hq {
        &[
            ("hq=true&quality=hq", StreamQuality::Hq160),
            ("quality=sq", StreamQuality::Standard),
        ]
    } else {
        &[("quality=sq", StreamQuality::Standard)]
    };

    for &host in sc.active_oauth_hosts().await {
        for (q_str, default_quality) in tiers {
            let url = format!("{host}/tracks/{urn_encoded}/stream?{q_str}");
            let Ok(resp) = sc
                .no_redirect_http
                .get(&url)
                .header("x-session-id", &sid)
                .timeout(Duration::from_secs(8))
                .send()
                .await
            else {
                break;
            };

            let status = resp.status();
            if status == StatusCode::UNAUTHORIZED {
                return None;
            }
            if matches!(status, StatusCode::NOT_FOUND | StatusCode::FORBIDDEN) {
                break;
            }

            if status.is_redirection() {
                let Some(loc) = resp
                    .headers()
                    .get(LOCATION)
                    .and_then(|v| v.to_str().ok())
                else {
                    continue;
                };
                let target_url = Url::parse(&url)
                    .ok()
                    .and_then(|base| base.join(loc).ok())
                    .map(|u| u.to_string())
                    .unwrap_or_else(|| loc.to_string());
                if is_preview_url(&target_url) {
                    break;
                }
                let detected_quality = infer_oauth_stream_quality(&target_url, *default_quality);
                if target_url.to_ascii_lowercase().contains(".m3u8") {
                    if let Ok((_, complete, hls_dur)) = stream_hls_from_offset(
                        sc,
                        &target_url,
                        start_offset_secs,
                        duration_hint_secs,
                        sink,
                    )
                    .await
                    {
                        return Some(OffsetStreamOutcome {
                            quality: detected_quality,
                            is_complete_from_zero: complete,
                            resolved_duration_secs: hls_dur,
                        });
                    }
                    continue;
                }
                if let Ok(media_resp) = sc
                    .media_http
                    .get(&target_url)
                    .timeout(Duration::from_secs(15))
                    .send()
                    .await
                {
                    if media_resp.status().is_success() {
                        if let Some(outcome) = consume_oauth_media_response(
                            sc,
                            media_resp,
                            detected_quality,
                            start_offset_secs,
                            duration_hint_secs,
                            sink,
                        )
                        .await
                        {
                            return Some(outcome);
                        }
                    }
                }
                continue;
            }

            if status.is_success() {
                let final_url = resp.url().to_string();
                let detected_quality = infer_oauth_stream_quality(&final_url, *default_quality);
                if let Some(outcome) = consume_oauth_media_response(
                    sc,
                    resp,
                    detected_quality,
                    start_offset_secs,
                    duration_hint_secs,
                    sink,
                )
                .await
                {
                    return Some(outcome);
                }
            }
        }
    }
    None
}

/// Attempts playback recovery when direct `api-v2` transcodings are Widevine-locked or unavailable:
/// Tier 1: Active OAuth gateway (if not already tried) + public storage CDN (`storage.scnative.space`).
/// Tier 2: Fast Zaycev.net HTTP MP3 lookup, then hardened `yt-dlp` duration-matched audio fallback.
#[allow(clippy::too_many_arguments)]
pub async fn stream_go_plus_fallback(
    sc: &SoundCloudClient,
    meta: &FallbackTrackMeta,
    prefer_hq: bool,
    start_offset_secs: f64,
    duration_hint_secs: f64,
    is_snipped_hint: bool,
    already_tried_oauth: bool,
    sink: &dyn StreamSink,
    allow_ytdlp: bool,
) -> Result<OffsetStreamOutcome, String> {
    let storage_file = format!("soundcloud_tracks_{}.m4a", meta.track_id);

    // Tier 1A: Active OAuth gateway stream endpoint if session_id is available and wasn't run yet
    if !already_tried_oauth {
        if let Some(outcome) = try_stream_oauth_endpoint(
            sc,
            meta.track_id,
            prefer_hq,
            start_offset_secs,
            duration_hint_secs,
            sink,
        )
        .await
        {
            return Ok(outcome);
        }
    }

    // Tier 1B: storage CDN presigned S3 `/redirect/` first, then direct mirror fallback
    for &host in SCNATIVE_STORAGE_HOSTS {
        let redirect_url = format!("{host}/redirect/{storage_file}");
        match stream_progressive_from_offset(
            &sc.media_http,
            &redirect_url,
            start_offset_secs,
            duration_hint_secs,
            sink,
        )
        .await
        {
            Ok((_, complete)) => {
                return Ok(OffsetStreamOutcome {
                    quality: StreamQuality::Hq160,
                    is_complete_from_zero: complete,
                    resolved_duration_secs: None,
                });
            }
            Err(err) if err.contains("HTTP 404") || err.contains("HTTP 410") => {
                continue;
            }
            Err(_) => {}
        }

        let storage_url = format!("{host}/{storage_file}");
        if let Ok((_, complete)) = stream_progressive_from_offset(
            &sc.media_http,
            &storage_url,
            start_offset_secs,
            duration_hint_secs,
            sink,
        )
        .await
        {
            return Ok(OffsetStreamOutcome {
                quality: StreamQuality::Hq160,
                is_complete_from_zero: complete,
                resolved_duration_secs: None,
            });
        }
    }

    // Tier 2: Zaycev.net fast HTTP MP3 + duration-matched yt-dlp fallback for DRM-locked catalog
    if allow_ytdlp && !meta.title.trim().is_empty() {
        let dur_opt = effective_fallback_match_duration(duration_hint_secs, is_snipped_hint);

        if !meta.artist.trim().is_empty() {
            if let Ok(mp3_url) = find_zaycev_audio_url(
                &sc.media_http,
                meta.artist.trim(),
                meta.title.trim(),
                dur_opt,
            )
            .await
            {
                if let Ok((_, complete)) = stream_progressive_from_offset(
                    &sc.media_http,
                    &mp3_url,
                    start_offset_secs,
                    duration_hint_secs,
                    sink,
                )
                .await
                {
                    return Ok(OffsetStreamOutcome {
                        quality: StreamQuality::SqMp3,
                        is_complete_from_zero: complete,
                        resolved_duration_secs: None,
                    });
                }
            }
        }

        let query = if meta.artist.trim().is_empty() {
            meta.title.trim().to_string()
        } else {
            format!("{} {}", meta.artist.trim(), meta.title.trim())
        };
        let bin_dir = meta
            .cache_dir
            .parent()
            .map(|p| p.join("bin"))
            .unwrap_or_else(|| meta.cache_dir.join("bin"));
        if let Ok(bin) = ensure_ytdlp(&bin_dir, &sc.media_http).await {
            if let Ok((watch_url, resolved)) = resolve_youtube_stream(&bin, &query, dur_opt).await
            {
                let mut streamed = false;
                let mut is_complete = true;
                let proto_lower = resolved
                    .protocol
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if proto_lower.contains("m3u8") || resolved.url.to_ascii_lowercase().contains(".m3u8")
                {
                    if let Ok((_, complete, _)) = stream_hls_from_offset(
                        sc,
                        &resolved.url,
                        start_offset_secs,
                        duration_hint_secs,
                        sink,
                    )
                    .await
                    {
                        streamed = true;
                        is_complete = complete;
                    }
                } else if stream_in_ranges(
                    &sc.media_http,
                    &resolved.url,
                    &resolved.http_headers,
                    sink,
                )
                .await
                .is_ok()
                {
                    streamed = true;
                }

                if !streamed
                    && download_via_ytdlp_file(&bin, &bin_dir, &watch_url, sink)
                        .await
                        .is_ok()
                {
                    streamed = true;
                    is_complete = true;
                }

                if streamed {
                    return Ok(OffsetStreamOutcome {
                        quality: StreamQuality::Standard,
                        is_complete_from_zero: is_complete,
                        resolved_duration_secs: resolved.duration.filter(|&d| d > 1.0),
                    });
                }
            }
        }
    }

    Err("All Go+ and fallback stream sources failed".to_string())
}

async fn stream_existing_response(
    resp: reqwest::Response,
    duration_hint_secs: f64,
    sink: &dyn StreamSink,
) -> Result<(), String> {
    let url_str = resp.url().to_string();
    if is_preview_url(&url_str) {
        return Err("Rejected 30s preview stream URL".to_string());
    }
    let is_mpeg = is_mpeg_response(&resp, &url_str);
    let total = resp.content_length().unwrap_or(0);
    if duration_hint_secs >= 50.0
        && is_mpeg
        && total > 0
        && total < MIN_FULL_MP3_PREVIEW_THRESHOLD_BYTES
    {
        return Err("Rejected 30s preview stream response".to_string());
    }

    sink.on_reset();
    sink.on_stream_origin(0.0, true);
    sink.on_start(total);

    let mut received = 0u64;
    let mut header_checked = false;
    let mut body = resp.bytes_stream();

    while let Some(chunk) = body.next().await {
        let chunk = chunk.map_err(|e| format!("Stream read error: {e}"))?;
        if chunk.is_empty() {
            continue;
        }
        if !header_checked {
            header_checked = true;
            if !is_streamable_audio_prefix(&chunk) {
                return Err("Stream payload did not start with valid audio bytes".to_string());
            }
        }
        received += chunk.len() as u64;
        sink.on_chunk(&chunk)?;
    }

    if received < 4096 {
        return Err("Fallback stream body too small".to_string());
    }
    if duration_hint_secs >= 50.0
        && is_mpeg
        && received < MIN_FULL_MP3_PREVIEW_THRESHOLD_BYTES
    {
        return Err("Rejected 30s preview stream body".to_string());
    }
    Ok(())
}

/// Streams a direct audio URL in 2 MB HTTP Range slices to avoid CDN throttling.
async fn stream_in_ranges(
    client: &Client,
    url: &str,
    extra_headers: &Option<HashMap<String, String>>,
    sink: &dyn StreamSink,
) -> Result<(), String> {
    let extra = build_ytdlp_header_map(extra_headers);

    let first = client
        .get(url)
        .headers(extra.clone())
        .header(RANGE, format!("bytes=0-{}", YT_RANGE_CHUNK_BYTES - 1))
        .send()
        .await
        .map_err(|e| format!("Range GET failed: {e}"))?;

    if !first.status().is_success() {
        return Err(format!("Range GET HTTP {}", first.status()));
    }

    let status = first.status();
    let total = parse_total_from_range_resp(&first);
    let first_bytes = first
        .bytes()
        .await
        .map_err(|e| format!("Range body failed: {e}"))?;
    if first_bytes.is_empty() || !is_streamable_audio_prefix(&first_bytes) {
        return Err("Fallback audio payload rejected".to_string());
    }

    sink.on_reset();
    sink.on_stream_origin(0.0, true);
    sink.on_start(total);
    sink.on_chunk(&first_bytes)?;

    if status != StatusCode::PARTIAL_CONTENT || (total > 0 && first_bytes.len() as u64 >= total) {
        return Ok(());
    }

    let mut pos = first_bytes.len() as u64;
    while total == 0 || pos < total {
        let end = if total > 0 {
            (pos + YT_RANGE_CHUNK_BYTES - 1).min(total - 1)
        } else {
            pos + YT_RANGE_CHUNK_BYTES - 1
        };
        let resp = client
            .get(url)
            .headers(extra.clone())
            .header(RANGE, format!("bytes={pos}-{end}"))
            .send()
            .await
            .map_err(|e| format!("Range chunk failed: {e}"))?;
        if resp.status() == StatusCode::RANGE_NOT_SATISFIABLE {
            break;
        }
        if !resp.status().is_success() {
            return Err(format!("Range chunk HTTP {}", resp.status()));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Range chunk body error: {e}"))?;
        if bytes.is_empty() {
            break;
        }
        pos += bytes.len() as u64;
        sink.on_chunk(&bytes)?;
    }
    Ok(())
}

fn parse_total_from_range_resp(resp: &reqwest::Response) -> u64 {
    if let Some(cr) = resp
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(slash) = cr.rfind('/') {
            if let Ok(total) = cr[slash + 1..].trim().parse::<u64>() {
                return total;
            }
        }
    }
    resp.content_length().unwrap_or(0)
}

#[cfg(target_os = "windows")]
async fn ensure_ytdlp(bin_dir: &Path, client: &Client) -> Result<PathBuf, String> {
    let bin = bin_dir.join("yt-dlp.exe");
    if bin.is_file() {
        return Ok(bin);
    }
    let _guard = YTDLP_INSTALL_LOCK.lock().await;
    if bin.is_file() {
        return Ok(bin);
    }
    tokio::fs::create_dir_all(bin_dir)
        .await
        .map_err(|e| format!("yt-dlp dir failed: {e}"))?;
    let resp = client
        .get(YTDLP_WIN_URL)
        .timeout(Duration::from_secs(45))
        .send()
        .await
        .map_err(|e| format!("yt-dlp download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("yt-dlp download HTTP {}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("yt-dlp download body failed: {e}"))?;
    let tmp = bin_dir.join("yt-dlp.exe.part");
    tokio::fs::write(&tmp, &bytes)
        .await
        .map_err(|e| format!("yt-dlp write failed: {e}"))?;
    tokio::fs::rename(&tmp, &bin)
        .await
        .map_err(|e| format!("yt-dlp install failed: {e}"))?;
    Ok(bin)
}

#[cfg(target_os = "linux")]
async fn ensure_ytdlp(bin_dir: &Path, client: &Client) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;

    if let Ok(out) = Command::new("yt-dlp").arg("--version").output().await {
        if out.status.success() {
            return Ok(PathBuf::from("yt-dlp"));
        }
    }
    let bin = bin_dir.join("yt-dlp");
    if bin.is_file() {
        return Ok(bin);
    }
    let _guard = YTDLP_INSTALL_LOCK.lock().await;
    if bin.is_file() {
        return Ok(bin);
    }
    tokio::fs::create_dir_all(bin_dir)
        .await
        .map_err(|e| format!("yt-dlp dir failed: {e}"))?;
    let resp = client
        .get(YTDLP_LINUX_URL)
        .timeout(Duration::from_secs(45))
        .send()
        .await
        .map_err(|e| format!("yt-dlp download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("yt-dlp download HTTP {}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("yt-dlp download body failed: {e}"))?;
    let tmp = bin_dir.join("yt-dlp.part");
    tokio::fs::write(&tmp, &bytes)
        .await
        .map_err(|e| format!("yt-dlp write failed: {e}"))?;
    tokio::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
        .await
        .map_err(|e| format!("yt-dlp chmod failed: {e}"))?;
    tokio::fs::rename(&tmp, &bin)
        .await
        .map_err(|e| format!("yt-dlp install failed: {e}"))?;
    Ok(bin)
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
async fn ensure_ytdlp(_bin_dir: &Path, _client: &Client) -> Result<PathBuf, String> {
    Ok(PathBuf::from("yt-dlp"))
}

async fn run_ytdlp_with_timeout(
    bin: &Path,
    args: &[&str],
    timeout_dur: Duration,
) -> Result<String, String> {
    let mut cmd = Command::new(bin);
    cmd.args(["--encoding", "utf-8"])
        .args(args)
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .kill_on_drop(true);
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = tokio::time::timeout(timeout_dur, cmd.output())
        .await
        .map_err(|_| "yt-dlp timed out".to_string())?
        .map_err(|e| format!("yt-dlp launch failed: {e}"))?;
    if !out.status.success() {
        return Err("yt-dlp exited with error".to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

async fn run_ytdlp(bin: &Path, args: &[&str]) -> Result<String, String> {
    run_ytdlp_with_timeout(bin, args, YTDLP_TIMEOUT).await
}

/// Picks the closest duration-matched result while skipping unwanted edits/covers.
pub fn pick_best_youtube_id(
    listing: &str,
    query: &str,
    duration_secs: Option<f64>,
) -> Option<String> {
    let q_lower = query.to_lowercase();
    let mut best: Option<(f64, String)> = None;
    for line in listing.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(id), Some(dur), title) = (parts.next(), parts.next(), parts.next().unwrap_or(""))
        else {
            continue;
        };
        if id.trim().is_empty() {
            continue;
        }
        let t_lower = title.to_lowercase();
        if BLOCKED_WORDS
            .iter()
            .any(|w| t_lower.contains(w) && !q_lower.contains(w))
        {
            continue;
        }
        let score = match (duration_secs, dur.parse::<f64>().ok()) {
            (Some(want), Some(got)) => {
                let diff = (want - got).abs();
                if diff > MAX_DURATION_DIFF_SECS {
                    continue;
                }
                diff
            }
            _ => 100.0 + best.as_ref().map_or(0.0, |_| 1.0),
        };
        if best.as_ref().is_none_or(|(s, _)| score < *s) {
            best = Some((score, id.trim().to_string()));
        }
    }
    best.map(|(_, id)| id)
}

pub(crate) fn parse_ytdlp_resolved_json(raw: &str) -> Result<YtDlpResolvedDto, String> {
    if let Ok(dto) = serde_json::from_str::<YtDlpResolvedDto>(raw.trim()) {
        if dto.url.starts_with("http://") || dto.url.starts_with("https://") {
            return Ok(dto);
        }
    }
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(dto) = serde_json::from_str::<YtDlpResolvedDto>(trimmed) {
            if dto.url.starts_with("http://") || dto.url.starts_with("https://") {
                return Ok(dto);
            }
        }
    }
    Err("yt-dlp JSON missing direct stream URL".to_string())
}

async fn resolve_youtube_stream(
    bin: &Path,
    query: &str,
    duration_secs: Option<f64>,
) -> Result<(String, YtDlpResolvedDto), String> {
    let search_arg = format!("ytsearch5:{query}");
    let listing = run_ytdlp(
        bin,
        &[
            "--flat-playlist",
            "--no-warnings",
            "--print",
            "%(id)s\t%(duration)s\t%(title)s",
            &search_arg,
        ],
    )
    .await?;
    let id = pick_best_youtube_id(&listing, query, duration_secs)
        .ok_or_else(|| "No duration-matched fallback audio found".to_string())?;
    let watch_url = format!("https://www.youtube.com/watch?v={id}");
    let json_out = run_ytdlp(
        bin,
        &[
            "--no-warnings",
            "--no-playlist",
            "-f",
            "bestaudio[ext=m4a][protocol^=http]/bestaudio[acodec^=mp4a][protocol^=http]/bestaudio[ext=mp3][protocol^=http]/bestaudio[protocol^=http]/bestaudio",
            "--dump-json",
            &watch_url,
        ],
    )
    .await?;
    let resolved = parse_ytdlp_resolved_json(&json_out)?;
    Ok((watch_url, resolved))
}

async fn download_via_ytdlp_file(
    bin: &Path,
    bin_dir: &Path,
    watch_url: &str,
    sink: &dyn StreamSink,
) -> Result<(), String> {
    tokio::fs::create_dir_all(bin_dir)
        .await
        .map_err(|e| format!("yt-dlp temp dir failed: {e}"))?;
    let seq = YTDLP_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = bin_dir.join(format!("ytdl_{}_{}.audio", std::process::id(), seq));
    let _ = tokio::fs::remove_file(&tmp_path).await;
    let tmp_str = tmp_path.to_string_lossy().into_owned();

    let dl_res = run_ytdlp_with_timeout(
        bin,
        &[
            "--no-warnings",
            "--no-playlist",
            "--no-part",
            "--force-overwrites",
            "-f",
            "bestaudio[ext=m4a]/bestaudio[ext=mp3]/bestaudio",
            "-o",
            &tmp_str,
            watch_url,
        ],
        YTDLP_DOWNLOAD_TIMEOUT,
    )
    .await;

    if let Err(err) = dl_res {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err);
    }

    let read_res = async {
        let mut file = tokio::fs::File::open(&tmp_path)
            .await
            .map_err(|e| format!("yt-dlp temp open failed: {e}"))?;
        let total = file.metadata().await.map(|m| m.len()).unwrap_or(0);
        if total < 8192 {
            return Err("yt-dlp downloaded file too small".to_string());
        }

        sink.on_reset();
        sink.on_stream_origin(0.0, true);
        sink.on_start(total);

        let mut buf = vec![0u8; 64 * 1024];
        let mut header_checked = false;
        let mut sent = 0u64;
        loop {
            let n = file
                .read(&mut buf)
                .await
                .map_err(|e| format!("yt-dlp temp read failed: {e}"))?;
            if n == 0 {
                break;
            }
            if !header_checked {
                header_checked = true;
                if !is_streamable_audio_prefix(&buf[..n]) {
                    return Err("yt-dlp output is not valid audio".to_string());
                }
            }
            sent += n as u64;
            sink.on_chunk(&buf[..n])?;
        }
        if sent < 8192 {
            return Err("yt-dlp output truncated".to_string());
        }
        Ok(())
    }
    .await;

    let _ = tokio::fs::remove_file(&tmp_path).await;
    read_res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_best_youtube_id_prefers_exact_duration_and_filters_nightcore() {
        let listing = "\
bad1\t200\tArtist - Song (Nightcore)
far2\t260\tArtist - Song Extended
good3\t201\tArtist - Song (Official Audio)
";
        assert_eq!(
            pick_best_youtube_id(listing, "Artist - Song", Some(200.0)).as_deref(),
            Some("good3")
        );
    }

    #[test]
    fn ignores_snipped_thirty_second_duration_and_parses_ytdlp_json() {
        assert_eq!(effective_fallback_match_duration(30.0, true), None);
        assert_eq!(
            effective_fallback_match_duration(201.6, true),
            Some(201.6)
        );
        assert_eq!(
            effective_fallback_match_duration(30.0, false),
            Some(30.0)
        );

        let raw = r#"{
            "url": "https://rr1---sn.googlevideo.com/videoplayback?mime=audio/mp4",
            "protocol": "https",
            "duration": 202.0,
            "http_headers": {
                "User-Agent": "Mozilla/5.0 Custom",
                "Accept-Language": "en-us,en;q=0.5"
            }
        }"#;
        let dto = parse_ytdlp_resolved_json(raw).expect("yt-dlp json");
        assert!(dto.url.contains("googlevideo.com"));
        assert_eq!(dto.protocol.as_deref(), Some("https"));
        assert_eq!(dto.duration, Some(202.0));
        assert_eq!(
            dto.http_headers
                .as_ref()
                .and_then(|h| h.get("User-Agent"))
                .map(String::as_str),
            Some("Mozilla/5.0 Custom")
        );
    }
}
