use std::time::Duration;

use futures_util::StreamExt;
use reqwest::header::{AUTHORIZATION, CONTENT_RANGE, RANGE};
use reqwest::{Client, Method, StatusCode};
use serde::Deserialize;
use url::Url;

use crate::api::{SoundCloudClient, SC_API_V2};
use crate::models::StreamQuality;

const HLS_PREFETCH_SEGMENTS: usize = 2;
const SEGMENT_RETRY_DELAY_MS: u64 = 200;

/// Receives streaming download bytes sequentially so audio can be written directly
/// to disk with zero whole-track RAM buffering.
pub trait StreamSink: Send + Sync {
    fn on_start(&self, total_bytes: u64);
    fn on_stream_origin(&self, _start_secs: f64, _complete_from_zero: bool) {}
    fn on_reset(&self);
    fn on_chunk(&self, bytes: &[u8]) -> Result<(), String>;
}

#[derive(Debug, Clone, Deserialize)]
pub struct TranscodingFormat {
    pub protocol: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Transcoding {
    pub url: String,
    pub preset: Option<String>,
    pub quality: Option<String>,
    pub snipped: Option<bool>,
    pub format: Option<TranscodingFormat>,
}

#[derive(Debug, Deserialize)]
struct TrackMedia {
    transcodings: Option<Vec<Transcoding>>,
}

#[derive(Debug, Deserialize)]
struct ResolvedTrackDto {
    media: Option<TrackMedia>,
    track_authorization: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TranscodingResolveResponse {
    url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HlsSegment {
    pub url: String,
    pub start_secs: f64,
    pub duration_secs: f64,
}

#[derive(Debug, Clone)]
pub struct HlsPlaylist {
    pub init_url: Option<String>,
    pub segments: Vec<HlsSegment>,
}

#[derive(Debug, Clone, Copy)]
pub struct OffsetStreamOutcome {
    pub quality: StreamQuality,
    pub is_complete_from_zero: bool,
}

pub fn build_transcoding_target(
    transcoding_url: &str,
    client_id: &str,
    track_authorization: Option<&str>,
) -> String {
    let sep = if transcoding_url.contains('?') {
        '&'
    } else {
        '?'
    };
    let mut target = format!("{transcoding_url}{sep}client_id={client_id}");
    if let Some(auth) = track_authorization.filter(|a| !a.is_empty()) {
        target.push_str("&track_authorization=");
        target.push_str(auth);
    }
    target
}

fn transcoding_priority(t: &Transcoding, prefer_hq: bool, prefer_hls_for_seek: bool) -> (u8, u8) {
    let preset = t.preset.as_deref().unwrap_or("");
    let is_hq_flag = t.quality.as_deref() == Some("hq");
    let is_progressive =
        t.format.as_ref().and_then(|f| f.protocol.as_deref()) == Some("progressive");

    let quality_rank = if prefer_hq {
        if preset == "aac_256k" || is_hq_flag {
            0
        } else if preset == "aac_160k" {
            1
        } else if preset == "mp3_1_0" {
            2
        } else if preset == "opus_0_0" {
            3
        } else if preset == "abr_sq" {
            4
        } else {
            5
        }
    } else if preset == "mp3_1_0" {
        0
    } else if preset == "aac_160k" {
        1
    } else if preset == "opus_0_0" {
        2
    } else if preset == "abr_sq" {
        3
    } else if preset == "aac_256k" || is_hq_flag {
        4
    } else {
        5
    };

    let protocol_rank = if prefer_hls_for_seek {
        if is_progressive { 1 } else { 0 }
    } else if is_progressive {
        0
    } else {
        1
    };
    (quality_rank, protocol_rank)
}

#[cfg(test)]
/// Drops encrypted/snipped/preview streams and sorts playable transcodings by quality.
pub fn rank_transcodings(transcodings: &[Transcoding], prefer_hq: bool) -> Vec<&Transcoding> {
    rank_transcodings_inner(transcodings, prefer_hq, false)
}

fn rank_transcodings_inner(
    transcodings: &[Transcoding],
    prefer_hq: bool,
    prefer_hls_for_seek: bool,
) -> Vec<&Transcoding> {
    let mut candidates: Vec<&Transcoding> = transcodings
        .iter()
        .filter(|t| {
            let encrypted = t
                .format
                .as_ref()
                .and_then(|f| f.protocol.as_deref())
                .unwrap_or("")
                .contains("encrypted");
            !encrypted && !t.snipped.unwrap_or(false) && !t.url.contains("/preview")
        })
        .collect();

    candidates.sort_by_key(|t| transcoding_priority(t, prefer_hq, prefer_hls_for_seek));
    candidates
}

fn quality_for_transcoding(t: &Transcoding) -> StreamQuality {
    match t.preset.as_deref() {
        Some("aac_256k") => StreamQuality::Hq256,
        Some("aac_160k") => StreamQuality::Hq160,
        Some("mp3_1_0") => StreamQuality::SqMp3,
        Some("opus_0_0") => StreamQuality::SqOpus,
        _ if t.quality.as_deref() == Some("hq") => StreamQuality::Hq256,
        _ => StreamQuality::Standard,
    }
}

/// Parses an HLS `.m3u8` playlist preserving exact `#EXTINF` timestamps for instant segment seek.
pub fn parse_m3u8_timed(content: &str, base_url: &str) -> HlsPlaylist {
    let base = Url::parse(base_url).unwrap_or_else(|_| Url::parse("https://localhost").unwrap());
    let mut init_url = None;
    let mut segments = Vec::new();
    let mut next_dur: Option<f64> = None;
    let mut elapsed = 0.0f64;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if let Some(start) = line.find("#EXT-X-MAP:URI=\"") {
            let rest = &line[start + 16..];
            if let Some(end) = rest.find('"') {
                init_url = Some(resolve_url(&rest[..end], &base));
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let num = rest.split(',').next().unwrap_or("").trim();
            if let Ok(d) = num.parse::<f64>() {
                if d.is_finite() && d > 0.0 {
                    next_dur = Some(d);
                }
            }
            continue;
        }
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let dur = next_dur.take().unwrap_or(10.0);
        segments.push(HlsSegment {
            url: resolve_url(line, &base),
            start_secs: elapsed,
            duration_secs: dur,
        });
        elapsed += dur;
    }

    HlsPlaylist { init_url, segments }
}

#[cfg(test)]
pub fn parse_m3u8(content: &str, base_url: &str) -> (Option<String>, Vec<String>) {
    let parsed = parse_m3u8_timed(content, base_url);
    (
        parsed.init_url,
        parsed.segments.into_iter().map(|s| s.url).collect(),
    )
}

/// Finds the HLS segment index & exact segment start timestamp covering `target_secs`.
pub fn find_hls_segment_index(segments: &[HlsSegment], target_secs: f64) -> (usize, f64) {
    if segments.is_empty() || !target_secs.is_finite() || target_secs <= 0.25 {
        return (0, 0.0);
    }
    let mut chosen = 0usize;
    for (idx, seg) in segments.iter().enumerate() {
        if seg.start_secs <= target_secs + 0.05 {
            chosen = idx;
        } else {
            break;
        }
    }
    (chosen, segments[chosen].start_secs)
}

/// Extracts initial Ogg header pages (`OpusHead` + `OpusTags`, `granule_pos == 0`) from segment 0
/// so jumping straight into segment `N` of an Ogg Opus HLS stream produces a valid Ogg container.
pub fn extract_ogg_header_pages(seg0: &[u8]) -> Option<&[u8]> {
    let mut pos = 0usize;
    let mut end_headers = 0usize;
    while pos + 27 <= seg0.len() && &seg0[pos..pos + 4] == b"OggS" {
        let gp = u64::from_le_bytes(seg0[pos + 6..pos + 14].try_into().ok()?);
        let nsegs = seg0[pos + 26] as usize;
        let table_end = pos + 27 + nsegs;
        if table_end > seg0.len() {
            break;
        }
        let body_len: usize = seg0[pos + 27..table_end].iter().map(|&b| b as usize).sum();
        let page_end = table_end + body_len;
        if page_end > seg0.len() {
            break;
        }
        if gp == 0 {
            end_headers = page_end;
            pos = page_end;
        } else {
            break;
        }
    }
    (end_headers > 0).then(|| &seg0[..end_headers])
}

/// Finds the first likely MPEG audio frame sync header (`0xFF` + `0xE0` mask) in a byte-ranged chunk.
pub fn find_mp3_frame_sync(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 4 {
        return None;
    }
    (0..bytes.len() - 3)
        .find(|&i| bytes[i] == 0xff && (bytes[i + 1] & 0xe0) == 0xe0 && (bytes[i + 2] >> 4) != 0x0f)
}

fn resolve_url(url: &str, base: &Url) -> String {
    if url.starts_with("http://") || url.starts_with("https://") {
        return url.to_string();
    }
    base.join(url)
        .map(|u| u.to_string())
        .unwrap_or_else(|_| url.to_string())
}

async fn send_media_ok(client: &Client, url: &str) -> Result<reqwest::Response, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Stream request error: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP {status}"));
    }
    Ok(resp)
}

async fn fetch_segment_with_retry(client: &Client, url: &str) -> Result<Vec<u8>, String> {
    let first = match send_media_ok(client, url).await {
        Ok(resp) => resp
            .bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| format!("Segment body error: {e}")),
        Err(e) => Err(e),
    };
    match first {
        Ok(b) => Ok(b),
        Err(err) => {
            if let Some(code_str) = err.strip_prefix("HTTP ") {
                if let Ok(code) = code_str.split_whitespace().next().unwrap_or("").parse::<u16>() {
                    if (400..500).contains(&code) && code != 408 && code != 429 {
                        return Err(err);
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(SEGMENT_RETRY_DELAY_MS)).await;
            let resp = send_media_ok(client, url).await?;
            resp.bytes()
                .await
                .map(|b| b.to_vec())
                .map_err(|e| format!("Segment body error: {e}"))
        }
    }
}

fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let slash = header_val.rfind('/')?;
    header_val[slash + 1..].trim().parse::<u64>().ok()
}

async fn stream_progressive_from_offset(
    client: &Client,
    url: &str,
    start_offset_secs: f64,
    duration_hint_secs: f64,
    sink: &dyn StreamSink,
) -> Result<(f64, bool), String> {
    if start_offset_secs <= 0.5 || duration_hint_secs <= 1.0 {
        let resp = send_media_ok(client, url).await?;
        let total = resp.content_length().unwrap_or(0);
        sink.on_reset();
        sink.on_stream_origin(0.0, true);
        sink.on_start(total);

        let mut received = 0u64;
        let mut body = resp.bytes_stream();
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(|e| format!("Progressive read error: {e}"))?;
            if chunk.is_empty() {
                continue;
            }
            received += chunk.len() as u64;
            sink.on_chunk(&chunk)?;
        }

        if received == 0 {
            return Err("Empty progressive stream".to_string());
        }
        if total > 0 && received < total {
            return Err(format!("Truncated progressive stream: {received}/{total}"));
        }
        return Ok((0.0, true));
    }

    // Probe total size cheaply using a 1-byte Range request so we can jump straight to `target_byte`.
    let probe = client
        .get(url)
        .header(RANGE, "bytes=0-0")
        .send()
        .await
        .map_err(|e| format!("Range probe error: {e}"))?;

    let total_bytes = if probe.status() == StatusCode::PARTIAL_CONTENT {
        probe
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range_total)
            .unwrap_or(0)
    } else {
        probe.content_length().unwrap_or(0)
    };
    drop(probe);

    if total_bytes < 64 * 1024 {
        return Err("Range seek unsupported on progressive stream".to_string());
    }

    let frac = (start_offset_secs / duration_hint_secs).clamp(0.0, 0.97);
    let byte_offset = (frac * total_bytes as f64) as u64;
    let resp = client
        .get(url)
        .header(RANGE, format!("bytes={byte_offset}-"))
        .send()
        .await
        .map_err(|e| format!("Range stream error: {e}"))?;

    if resp.status() != StatusCode::PARTIAL_CONTENT {
        return Err(format!("Expected 206 Partial Content, got {}", resp.status()));
    }

    let remaining = resp.content_length().unwrap_or(0);
    sink.on_reset();
    sink.on_stream_origin(start_offset_secs, false);
    sink.on_start(remaining);

    let mut synced = false;
    let mut received = 0u64;
    let mut body = resp.bytes_stream();
    while let Some(chunk) = body.next().await {
        let chunk = chunk.map_err(|e| format!("Progressive read error: {e}"))?;
        if chunk.is_empty() {
            continue;
        }
        if !synced {
            if let Some(off) = find_mp3_frame_sync(&chunk) {
                synced = true;
                let tail = &chunk[off..];
                if !tail.is_empty() {
                    received += tail.len() as u64;
                    sink.on_chunk(tail)?;
                }
                continue;
            }
        } else {
            received += chunk.len() as u64;
            sink.on_chunk(&chunk)?;
        }
    }

    if received == 0 {
        return Err("Empty byte-ranged stream".to_string());
    }
    Ok((start_offset_secs, false))
}

async fn stream_hls_from_offset(
    client: &Client,
    m3u8_url: &str,
    start_offset_secs: f64,
    sink: &dyn StreamSink,
) -> Result<(f64, bool), String> {
    let m3u8_bytes = fetch_segment_with_retry(client, m3u8_url).await?;
    let m3u8_text = String::from_utf8_lossy(&m3u8_bytes);
    let playlist = parse_m3u8_timed(&m3u8_text, m3u8_url);
    if playlist.segments.is_empty() {
        return Err("No HLS segments found in playlist".to_string());
    }

    let (start_idx, actual_start_secs) =
        find_hls_segment_index(&playlist.segments, start_offset_secs);
    let is_complete = start_idx == 0;

    sink.on_reset();
    sink.on_stream_origin(actual_start_secs, is_complete);
    sink.on_start(0);

    if let Some(ref init) = playlist.init_url {
        let init_data = fetch_segment_with_retry(client, init).await?;
        if init_data.windows(4).any(|w| w == b"enca") {
            return Err("HLS init segment is CENC encrypted".to_string());
        }
        sink.on_chunk(&init_data)?;
    } else if !is_complete {
        // Check whether segment 0 contains Ogg Opus headers needed when jumping mid-stream.
        let seg0 = fetch_segment_with_retry(client, &playlist.segments[0].url).await?;
        if seg0.starts_with(b"OggS") {
            if let Some(hdr) = extract_ogg_header_pages(&seg0) {
                sink.on_chunk(hdr)?;
            } else {
                return Err("Ogg stream missing Opus header pages for mid-track seek".to_string());
            }
        }
    }

    let mut inflight: Vec<tokio::task::JoinHandle<Result<Vec<u8>, String>>> = Vec::new();
    let mut next_idx = start_idx;
    let total_segs = playlist.segments.len();

    let fill_window = |inflight: &mut Vec<tokio::task::JoinHandle<Result<Vec<u8>, String>>>,
                       next_idx: &mut usize| {
        while *next_idx < total_segs && inflight.len() < HLS_PREFETCH_SEGMENTS {
            let c = client.clone();
            let u = playlist.segments[*next_idx].url.clone();
            inflight.push(tokio::spawn(
                async move { fetch_segment_with_retry(&c, &u).await },
            ));
            *next_idx += 1;
        }
    };

    fill_window(&mut inflight, &mut next_idx);

    while !inflight.is_empty() {
        let handle = inflight.remove(0);
        match handle.await {
            Ok(Ok(segment)) => {
                if let Err(e) = sink.on_chunk(&segment) {
                    for pending in inflight {
                        pending.abort();
                    }
                    return Err(e);
                }
            }
            Ok(Err(e)) => {
                for pending in inflight {
                    pending.abort();
                }
                return Err(format!("HLS segment failed: {e}"));
            }
            Err(e) => {
                for pending in inflight {
                    pending.abort();
                }
                return Err(format!("HLS task panicked: {e}"));
            }
        }
        fill_window(&mut inflight, &mut next_idx);
    }

    Ok((actual_start_secs, is_complete))
}

impl SoundCloudClient {
    async fn resolve_transcoding_media_url(
        &self,
        transcoding_url: &str,
        track_auth: Option<&str>,
    ) -> Result<String, String> {
        let cid = self.get_or_fetch_client_id().await?;
        let target = build_transcoding_target(transcoding_url, &cid, track_auth);
        let mut req = self.http.get(&target);
        if let Some(tok) = self.oauth_token.read().await.as_deref() {
            req = req.header(AUTHORIZATION, format!("OAuth {tok}"));
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("Transcoding resolve error: {e}"))?;
        if resp.status().is_success() {
            let resolved: TranscodingResolveResponse = resp
                .json()
                .await
                .map_err(|e| format!("Transcoding JSON decode: {e}"))?;
            return Ok(resolved.url);
        }

        let first_status = resp.status();
        if matches!(
            first_status,
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN
        ) {
            if let Ok(new_cid) = self.coalesced_refresh_client_id(Some(&cid)).await {
                if new_cid != cid {
                    let retry_url = build_transcoding_target(transcoding_url, &new_cid, track_auth);
                    let mut retry_req = self.http.get(&retry_url);
                    if let Some(tok) = self.oauth_token.read().await.as_deref() {
                        retry_req = retry_req.header(AUTHORIZATION, format!("OAuth {tok}"));
                    }
                    let retry_resp = retry_req
                        .send()
                        .await
                        .map_err(|e| format!("Transcoding retry error: {e}"))?;
                    if retry_resp.status().is_success() {
                        let resolved: TranscodingResolveResponse = retry_resp
                            .json()
                            .await
                            .map_err(|e| format!("Transcoding JSON decode: {e}"))?;
                        return Ok(resolved.url);
                    }
                }
            }
        }

        Err(format!("HTTP {first_status}"))
    }

    /// Resolves a track's highest-quality available stream from `start_offset_secs`
    /// (`0.0` for full download, or mid-track HLS segment / HTTP byte-range for instant uncached seek).
    pub async fn stream_track_from_offset(
        &self,
        track_id: u64,
        prefer_hq: bool,
        start_offset_secs: f64,
        duration_hint_secs: f64,
        sink: &dyn StreamSink,
    ) -> Result<OffsetStreamOutcome, String> {
        let track_url = format!("{SC_API_V2}/tracks/{track_id}");
        let track: ResolvedTrackDto = self.api_request_json(Method::GET, &track_url).await?;
        let transcodings = track
            .media
            .and_then(|m| m.transcodings)
            .unwrap_or_default();

        let seeking_mid = start_offset_secs > 0.5;
        let ranked = rank_transcodings_inner(&transcodings, prefer_hq, seeking_mid);
        if ranked.is_empty() {
            let has_snipped = transcodings.iter().any(|t| t.snipped.unwrap_or(false));
            if has_snipped {
                return Err(
                    "Track is preview-only; valid SoundCloud Go+ oauth_token required".to_string(),
                );
            }
            return Err("No playable stream transcodings available for track".to_string());
        }

        let auth = track.track_authorization.as_deref();
        let mut last_err = "All transcodings failed".to_string();

        for t in ranked {
            let media_url = match self.resolve_transcoding_media_url(&t.url, auth).await {
                Ok(u) => u,
                Err(e) => {
                    last_err = e;
                    continue;
                }
            };
            let is_progressive =
                t.format.as_ref().and_then(|f| f.protocol.as_deref()) == Some("progressive");
            let res = if is_progressive {
                stream_progressive_from_offset(
                    &self.http,
                    &media_url,
                    start_offset_secs,
                    duration_hint_secs,
                    sink,
                )
                .await
            } else {
                stream_hls_from_offset(&self.http, &media_url, start_offset_secs, sink).await
            };
            match res {
                Ok((_actual_start_secs, is_complete_from_zero)) => {
                    return Ok(OffsetStreamOutcome {
                        quality: quality_for_transcoding(t),
                        is_complete_from_zero,
                    });
                }
                Err(e) => last_err = e,
            }
        }

        Err(last_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_transcoding(
        preset: &str,
        protocol: &str,
        quality: Option<&str>,
        snipped: bool,
    ) -> Transcoding {
        Transcoding {
            url: format!("https://api-v2.soundcloud.com/media/{preset}"),
            preset: Some(preset.to_string()),
            quality: quality.map(str::to_string),
            snipped: Some(snipped),
            format: Some(TranscodingFormat {
                protocol: Some(protocol.to_string()),
            }),
        }
    }

    #[test]
    fn rank_transcodings_prioritizes_go_plus_hq_and_filters_snipped_encrypted() {
        let items = vec![
            mk_transcoding("mp3_1_0", "progressive", Some("sq"), false),
            mk_transcoding("aac_256k", "hls", Some("hq"), false),
            mk_transcoding("aac_160k", "hls", Some("sq"), false),
            mk_transcoding("opus_0_0", "hls", Some("sq"), false),
            mk_transcoding("aac_256k", "encrypted-hls", Some("hq"), false),
            mk_transcoding("mp3_1_0", "progressive", Some("sq"), true),
        ];

        let ranked = rank_transcodings(&items, true);
        let presets: Vec<(&str, &str)> = ranked
            .iter()
            .map(|t| {
                (
                    t.preset.as_deref().unwrap_or(""),
                    t.format
                        .as_ref()
                        .and_then(|f| f.protocol.as_deref())
                        .unwrap_or(""),
                )
            })
            .collect();

        assert_eq!(
            presets,
            vec![
                ("aac_256k", "hls"),
                ("aac_160k", "hls"),
                ("mp3_1_0", "progressive"),
                ("opus_0_0", "hls"),
            ]
        );
    }

    #[test]
    fn parse_m3u8_timed_and_segment_lookup_resolve_exact_offsets() {
        let m3u8 = "\
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-MAP:URI=\"https://cf-hls-media.sndcdn.com/init.mp4\"
#EXTINF:9.5,
https://cf-hls-media.sndcdn.com/seg0.m4s
#EXTINF:10.0,
seg1.m4s
#EXTINF:10.0,
seg2.m4s
";
        let pl = parse_m3u8_timed(m3u8, "https://cf-hls-media.sndcdn.com/playlist.m3u8");
        assert_eq!(
            pl.init_url.as_deref(),
            Some("https://cf-hls-media.sndcdn.com/init.mp4")
        );
        assert_eq!(pl.segments.len(), 3);
        assert!((pl.segments[0].start_secs - 0.0).abs() < 1e-6);
        assert!((pl.segments[1].start_secs - 9.5).abs() < 1e-6);
        assert!((pl.segments[2].start_secs - 19.5).abs() < 1e-6);

        assert_eq!(find_hls_segment_index(&pl.segments, 0.0), (0, 0.0));
        assert_eq!(find_hls_segment_index(&pl.segments, 14.0), (1, 9.5));
        assert_eq!(find_hls_segment_index(&pl.segments, 999.0), (2, 19.5));

        let (init, urls) = parse_m3u8(m3u8, "https://cf-hls-media.sndcdn.com/playlist.m3u8");
        assert_eq!(
            init.as_deref(),
            Some("https://cf-hls-media.sndcdn.com/init.mp4")
        );
        assert_eq!(urls[1], "https://cf-hls-media.sndcdn.com/seg1.m4s");
    }

    #[test]
    fn extract_ogg_header_pages_isolates_zero_granule_headers() {
        // Minimal 2-page synthetic Ogg stream: page 0 (gp=0, 4 bytes body), page 1 (gp=960, 4 bytes body)
        let mut ogg = Vec::new();
        // Page 0 (header)
        ogg.extend_from_slice(b"OggS");
        ogg.extend_from_slice(&[0u8; 2]); // ver + type
        ogg.extend_from_slice(&0u64.to_le_bytes()); // gp = 0
        ogg.extend_from_slice(&[0u8; 12]); // serial, seq, crc
        ogg.push(1); // 1 segment
        ogg.push(4); // seg len 4
        ogg.extend_from_slice(b"HEAD");
        let header_end = ogg.len();
        // Page 1 (audio)
        ogg.extend_from_slice(b"OggS");
        ogg.extend_from_slice(&[0u8; 2]);
        ogg.extend_from_slice(&960u64.to_le_bytes());
        ogg.extend_from_slice(&[0u8; 12]);
        ogg.push(1);
        ogg.push(4);
        ogg.extend_from_slice(b"DATA");

        let extracted = extract_ogg_header_pages(&ogg).expect("header present");
        assert_eq!(extracted.len(), header_end);
        assert!(extracted.ends_with(b"HEAD"));
    }

    #[test]
    fn build_transcoding_target_formats_query_params() {
        assert_eq!(
            build_transcoding_target("https://api-v2.soundcloud.com/media/1", "cid", Some("ta")),
            "https://api-v2.soundcloud.com/media/1?client_id=cid&track_authorization=ta"
        );
        assert_eq!(
            build_transcoding_target("https://api-v2.soundcloud.com/media/1?foo=1", "cid", None),
            "https://api-v2.soundcloud.com/media/1?foo=1&client_id=cid"
        );
    }
}
