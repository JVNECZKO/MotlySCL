use std::time::Duration;

use futures_util::StreamExt;
use reqwest::header::AUTHORIZATION;
use reqwest::{Client, Method};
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

fn transcoding_priority(t: &Transcoding, prefer_hq: bool) -> (u8, u8) {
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

    // Prefer progressive over HLS at the same quality tier (single HTTP stream, fewer requests).
    let protocol_rank = if is_progressive { 0 } else { 1 };
    (quality_rank, protocol_rank)
}

/// Drops encrypted/snipped/preview streams and sorts playable transcodings by quality.
pub fn rank_transcodings(transcodings: &[Transcoding], prefer_hq: bool) -> Vec<&Transcoding> {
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

    candidates.sort_by_key(|t| transcoding_priority(t, prefer_hq));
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

pub fn parse_m3u8(content: &str, base_url: &str) -> (Option<String>, Vec<String>) {
    let base = Url::parse(base_url).unwrap_or_else(|_| Url::parse("https://localhost").unwrap());
    let mut init_url = None;
    let mut segments = Vec::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if let Some(start) = line.find("#EXT-X-MAP:URI=\"") {
            let rest = &line[start + 16..];
            if let Some(end) = rest.find('"') {
                init_url = Some(resolve_url(&rest[..end], &base));
            }
            continue;
        }
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        segments.push(resolve_url(line, &base));
    }

    (init_url, segments)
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

async fn stream_progressive(
    client: &Client,
    url: &str,
    sink: &dyn StreamSink,
) -> Result<(), String> {
    let resp = send_media_ok(client, url).await?;
    let total = resp.content_length().unwrap_or(0);
    sink.on_reset();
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
    Ok(())
}

async fn stream_hls(client: &Client, m3u8_url: &str, sink: &dyn StreamSink) -> Result<(), String> {
    let m3u8_bytes = fetch_segment_with_retry(client, m3u8_url).await?;
    let m3u8_text = String::from_utf8_lossy(&m3u8_bytes);
    let (init_url, segment_urls) = parse_m3u8(&m3u8_text, m3u8_url);
    if segment_urls.is_empty() {
        return Err("No HLS segments found in playlist".to_string());
    }

    sink.on_reset();
    sink.on_start(0);

    if let Some(ref init) = init_url {
        let init_data = fetch_segment_with_retry(client, init).await?;
        if init_data.windows(4).any(|w| w == b"enca") {
            return Err("HLS init segment is CENC encrypted".to_string());
        }
        sink.on_chunk(&init_data)?;
    }

    let mut inflight: Vec<tokio::task::JoinHandle<Result<Vec<u8>, String>>> = Vec::new();
    let mut next_idx = 0usize;

    let fill_window = |inflight: &mut Vec<tokio::task::JoinHandle<Result<Vec<u8>, String>>>,
                       next_idx: &mut usize| {
        while *next_idx < segment_urls.len() && inflight.len() < HLS_PREFETCH_SEGMENTS {
            let c = client.clone();
            let u = segment_urls[*next_idx].clone();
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
                sink.on_chunk(&segment)?;
                // `segment` drops here immediately so RAM holds only <= 2 segments at a time.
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

    Ok(())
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

    /// Resolves a track's highest-quality available stream (prioritizing Go+ HQ `aac_256k`)
    /// and streams the audio bytes directly into `sink`.
    pub async fn stream_track_to_sink(
        &self,
        track_id: u64,
        prefer_hq: bool,
        sink: &dyn StreamSink,
    ) -> Result<StreamQuality, String> {
        let track_url = format!("{SC_API_V2}/tracks/{track_id}");
        let track: ResolvedTrackDto = self.api_request_json(Method::GET, &track_url).await?;
        let transcodings = track
            .media
            .and_then(|m| m.transcodings)
            .unwrap_or_default();

        let ranked = rank_transcodings(&transcodings, prefer_hq);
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
                stream_progressive(&self.http, &media_url, sink).await
            } else {
                stream_hls(&self.http, &media_url, sink).await
            };
            match res {
                Ok(()) => return Ok(quality_for_transcoding(t)),
                Err(e) => last_err = e,
            }
        }

        Err(last_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_transcoding(preset: &str, protocol: &str, quality: Option<&str>, snipped: bool) -> Transcoding {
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
    fn parse_m3u8_extracts_init_map_and_resolves_relative_segments() {
        let m3u8 = "\
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-MAP:URI=\"https://cf-hls-media.sndcdn.com/init.mp4\"
#EXTINF:5.0,
https://cf-hls-media.sndcdn.com/seg1.m4s
#EXTINF:5.0,
seg2.m4s
";
        let (init, segs) = parse_m3u8(m3u8, "https://cf-hls-media.sndcdn.com/playlist.m3u8");
        assert_eq!(
            init.as_deref(),
            Some("https://cf-hls-media.sndcdn.com/init.mp4")
        );
        assert_eq!(
            segs,
            vec![
                "https://cf-hls-media.sndcdn.com/seg1.m4s",
                "https://cf-hls-media.sndcdn.com/seg2.m4s"
            ]
        );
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
