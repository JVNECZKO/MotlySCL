//! Multi-tier playback fallback for DRM-locked (`cbc-encrypted-hls` / `ctr-encrypted-hls`)
//! or snipped SoundCloud Go+ tracks, adapted cleanly from `LazerProOk1/soundcloud_mod`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::header::RANGE;
use reqwest::{Client, StatusCode};
use tokio::process::Command;
use tokio::sync::Mutex;

use crate::api::stream::{
    is_streamable_audio_prefix, stream_hls_from_offset, stream_progressive_from_offset,
    OffsetStreamOutcome, StreamSink,
};
use crate::api::{SoundCloudClient, SCNATIVE_API_HOSTS, SCNATIVE_STORAGE_HOSTS};
use crate::models::StreamQuality;

const YTDLP_WIN_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const YTDLP_TIMEOUT: Duration = Duration::from_secs(28);
const MAX_DURATION_DIFF_SECS: f64 = 15.0;
const YT_RANGE_CHUNK_BYTES: u64 = 512 * 1024;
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

#[derive(Debug, Clone)]
pub struct FallbackTrackMeta {
    pub track_id: u64,
    pub title: String,
    pub artist: String,
    pub cache_dir: PathBuf,
}

/// Attempts playback recovery when direct `api-v2` transcodings are Widevine-locked or unavailable:
/// Tier 1: `scnative` OAuth stream endpoint + pre-cached storage CDN (`storage.scnative.space`).
/// Tier 2: On-demand `yt-dlp` duration-matched audio fallback cached to the same `track_{id}.audio`.
pub async fn stream_go_plus_fallback(
    sc: &SoundCloudClient,
    meta: &FallbackTrackMeta,
    prefer_hq: bool,
    start_offset_secs: f64,
    duration_hint_secs: f64,
    sink: &dyn StreamSink,
    allow_ytdlp: bool,
) -> Result<OffsetStreamOutcome, String> {
    let urn_encoded = format!("soundcloud%3Atracks%3A{}", meta.track_id);
    let storage_file = format!("soundcloud_tracks_{}.m4a", meta.track_id);

    // Tier 1A: scnative OAuth stream endpoint if session_id is available
    if let Some(sid) = sc.current_session_id().await {
        let tiers: &[(&str, StreamQuality)] = if prefer_hq {
            &[
                ("hq=true&quality=hq", StreamQuality::Hq256),
                ("quality=sq", StreamQuality::Hq160),
            ]
        } else {
            &[("quality=sq", StreamQuality::Standard)]
        };

        for (q_str, quality) in tiers {
            for &host in SCNATIVE_API_HOSTS {
                let url = format!("{host}/tracks/{urn_encoded}/stream?{q_str}");
                if let Ok(resp) = sc
                    .http
                    .get(&url)
                    .header("x-session-id", &sid)
                    .timeout(Duration::from_secs(8))
                    .send()
                    .await
                {
                    if resp.status().is_success() {
                        let ct = resp
                            .headers()
                            .get(reqwest::header::CONTENT_TYPE)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        let final_url = resp.url().to_string();
                        if ct.contains("mpegurl") || final_url.contains(".m3u8") {
                            drop(resp);
                            if let Ok((_, complete)) =
                                stream_hls_from_offset(sc, &final_url, start_offset_secs, sink)
                                    .await
                            {
                                return Ok(OffsetStreamOutcome {
                                    quality: *quality,
                                    is_complete_from_zero: complete,
                                });
                            }
                        } else if stream_existing_response(resp, sink).await.is_ok() {
                            return Ok(OffsetStreamOutcome {
                                quality: *quality,
                                is_complete_from_zero: true,
                            });
                        }
                    }
                }
            }
        }
    }

    // Tier 1B: storage CDN direct `.m4a` mirrors
    for &host in SCNATIVE_STORAGE_HOSTS {
        let storage_url = format!("{host}/{storage_file}");
        if let Ok((_, complete)) = stream_progressive_from_offset(
            &sc.http,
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
            });
        }
    }

    // Tier 2: duration-matched yt-dlp fallback for DRM-locked major-label Go+ catalog
    if allow_ytdlp && !meta.title.trim().is_empty() {
        let query = if meta.artist.trim().is_empty() {
            meta.title.trim().to_string()
        } else {
            format!("{} - {}", meta.artist.trim(), meta.title.trim())
        };
        let dur_opt = (duration_hint_secs > 1.0).then_some(duration_hint_secs);
        let bin_dir = meta
            .cache_dir
            .parent()
            .map(|p| p.join("bin"))
            .unwrap_or_else(|| meta.cache_dir.join("bin"));
        if let Ok(bin) = ensure_ytdlp(&bin_dir, &sc.http).await {
            if let Ok(media_url) = find_youtube_audio_url(&bin, &query, dur_opt).await {
                if stream_in_ranges(&sc.http, &media_url, sink).await.is_ok() {
                    return Ok(OffsetStreamOutcome {
                        quality: StreamQuality::Standard,
                        is_complete_from_zero: true,
                    });
                }
            }
        }
    }

    Err("All Go+ and fallback stream sources failed".to_string())
}

async fn stream_existing_response(
    resp: reqwest::Response,
    sink: &dyn StreamSink,
) -> Result<(), String> {
    let total = resp.content_length().unwrap_or(0);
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
    Ok(())
}

/// Streams a direct audio URL in 512 KB HTTP Range slices to avoid CDN throttling.
async fn stream_in_ranges(client: &Client, url: &str, sink: &dyn StreamSink) -> Result<(), String> {
    sink.on_reset();
    sink.on_stream_origin(0.0, true);

    let first = client
        .get(url)
        .header(RANGE, format!("bytes=0-{}", YT_RANGE_CHUNK_BYTES - 1))
        .send()
        .await
        .map_err(|e| format!("Range GET failed: {e}"))?;

    if !first.status().is_success() {
        return Err(format!("Range GET HTTP {}", first.status()));
    }

    let status = first.status();
    let total = parse_total_from_range_resp(&first);
    sink.on_start(total);

    let first_bytes = first
        .bytes()
        .await
        .map_err(|e| format!("Range body failed: {e}"))?;
    if first_bytes.is_empty() || !is_streamable_audio_prefix(&first_bytes) {
        return Err("Fallback audio payload rejected".to_string());
    }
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

async fn ensure_ytdlp(bin_dir: &Path, client: &Client) -> Result<PathBuf, String> {
    if !cfg!(target_os = "windows") {
        return Ok(PathBuf::from("yt-dlp"));
    }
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

async fn run_ytdlp(bin: &Path, args: &[&str]) -> Result<String, String> {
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
    let out = tokio::time::timeout(YTDLP_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "yt-dlp timed out".to_string())?
        .map_err(|e| format!("yt-dlp launch failed: {e}"))?;
    if !out.status.success() {
        return Err("yt-dlp exited with error".to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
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

async fn find_youtube_audio_url(
    bin: &Path,
    query: &str,
    duration_secs: Option<f64>,
) -> Result<String, String> {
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
    let out = run_ytdlp(
        bin,
        &[
            "--no-warnings",
            "--no-playlist",
            "-f",
            "bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]/bestaudio[ext=mp3]/bestaudio",
            "-g",
            &watch_url,
        ],
    )
    .await?;
    out.lines()
        .find(|l| l.starts_with("http://") || l.starts_with("https://"))
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "yt-dlp returned no stream URL".to_string())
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
}
