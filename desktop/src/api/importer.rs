//! Third-party playlist importer for Spotify, Apple Music, Deezer, Tidal, Amazon Music,
//! Resso, and plain-text / CSV track lists.
//!
//! Extracts `(title, artist)` entries from public playlist links or pasted track lists,
//! matches them against SoundCloud search, and persists imported playlists locally.

use std::path::{Path, PathBuf};

use regex::Regex;
use reqwest::Client;
use serde::Deserialize;

use crate::api::SoundCloudClient;
use crate::models::{Playlist, Track};

#[derive(Debug, Clone)]
pub struct ImportedSeed {
    pub title: String,
    pub artist: String,
}

#[derive(Debug, Clone)]
pub struct ExtractedPlaylist {
    pub title: String,
    pub source_name: String,
    pub seeds: Vec<ImportedSeed>,
}

pub fn imported_playlists_path(cfg_path: &Path) -> PathBuf {
    cfg_path
        .parent()
        .map(|p| p.join("imported_playlists.json"))
        .unwrap_or_else(|| PathBuf::from("imported_playlists.json"))
}

pub fn load_imported_playlists(cfg_path: &Path) -> Vec<Playlist> {
    let path = imported_playlists_path(cfg_path);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_imported_playlists(cfg_path: &Path, playlists: &[Playlist]) {
    let path = imported_playlists_path(cfg_path);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(playlists) {
        let _ = std::fs::write(&path, json);
    }
}

fn detect_platform(url: &str) -> &'static str {
    let lower = url.to_ascii_lowercase();
    if lower.contains("spotify.com") {
        "Spotify"
    } else if lower.contains("music.apple.com") {
        "Apple Music"
    } else if lower.contains("deezer.com") {
        "Deezer"
    } else if lower.contains("tidal.com") {
        "Tidal"
    } else if lower.contains("music.amazon.") {
        "Amazon Music"
    } else if lower.contains("resso.com") || lower.contains("resso.app") {
        "Resso"
    } else {
        "Custom List"
    }
}

#[derive(Debug, Deserialize)]
struct DeezerArtist {
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeezerTrack {
    title: Option<String>,
    artist: Option<DeezerArtist>,
}

#[derive(Debug, Deserialize)]
struct DeezerTrackList {
    #[serde(default)]
    data: Vec<DeezerTrack>,
}

#[derive(Debug, Deserialize)]
struct DeezerPlaylistDto {
    title: Option<String>,
    tracks: Option<DeezerTrackList>,
}

/// Extracts tracks from either a public URL (Spotify, Apple Music, Deezer, Tidal, Amazon Music, Resso)
/// or a pasted plain-text / CSV track list (`Artist - Title`, one per line).
pub async fn extract_playlist_seeds(
    http: &Client,
    raw_input: &str,
    custom_name: Option<&str>,
) -> Result<ExtractedPlaylist, String> {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return Err("Please enter a playlist URL or paste a track list.".to_string());
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let platform = detect_platform(trimmed);
        let mut extracted = match platform {
            "Deezer" => extract_deezer(http, trimmed).await,
            "Spotify" => extract_spotify_embed(http, trimmed).await,
            _ => extract_generic_music_page(http, trimmed, platform).await,
        }?;
        if let Some(name) = custom_name.map(str::trim).filter(|s| !s.is_empty()) {
            extracted.title = name.to_string();
        }
        if extracted.seeds.is_empty() {
            return Err(format!(
                "Could not extract public tracks from {platform} URL. Try exporting to CSV/text and pasting the track list directly."
            ));
        }
        return Ok(extracted);
    }

    // Plain text / CSV lines: "Artist - Title" or "Title,Artist"
    let seeds = parse_text_or_csv_lines(trimmed);
    if seeds.is_empty() {
        return Err("No tracks recognized. Use one track per line (e.g. 'Artist - Title').".to_string());
    }
    let title = custom_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Imported Playlist")
        .to_string();
    Ok(ExtractedPlaylist {
        title,
        source_name: "Text / CSV".to_string(),
        seeds,
    })
}

async fn extract_deezer(http: &Client, url: &str) -> Result<ExtractedPlaylist, String> {
    let re = Regex::new(r"playlist/(\d+)").map_err(|e| e.to_string())?;
    let id = re
        .captures(url)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
        .ok_or_else(|| "Could not find Deezer playlist ID in URL.".to_string())?;
    let api_url = format!("https://api.deezer.com/playlist/{id}");
    let dto: DeezerPlaylistDto = http
        .get(&api_url)
        .send()
        .await
        .map_err(|e| format!("Deezer request failed: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Deezer JSON error: {e}"))?;
    let seeds = dto
        .tracks
        .map(|t| t.data)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|t| {
            let title = t.title?.trim().to_string();
            let artist = t.artist.and_then(|a| a.name).unwrap_or_default().trim().to_string();
            if title.is_empty() {
                None
            } else {
                Some(ImportedSeed { title, artist })
            }
        })
        .collect();
    Ok(ExtractedPlaylist {
        title: dto.title.unwrap_or_else(|| "Deezer Playlist".to_string()),
        source_name: "Deezer".to_string(),
        seeds,
    })
}

async fn extract_spotify_embed(http: &Client, url: &str) -> Result<ExtractedPlaylist, String> {
    let re = Regex::new(r"playlist/([A-Za-z0-9]+)").map_err(|e| e.to_string())?;
    let id = re
        .captures(url)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
        .ok_or_else(|| "Could not find Spotify playlist ID in URL.".to_string())?;
    let embed_url = format!("https://open.spotify.com/embed/playlist/{id}");
    let html = http
        .get(&embed_url)
        .send()
        .await
        .map_err(|e| format!("Spotify request failed: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Spotify read error: {e}"))?;

    // Extract __NEXT_DATA__ JSON containing props.pageProps.state.data.entity.trackList
    let marker = r#"id="__NEXT_DATA__""#;
    if let Some(pos) = html.find(marker) {
        if let Some(gt) = html[pos..].find('>') {
            let start = pos + gt + 1;
            if let Some(end) = html[start..].find("</script>") {
                let json_str = &html[start..start + end];
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) {
                    let entity = &val["props"]["pageProps"]["state"]["data"]["entity"];
                    let title = entity["name"]
                        .as_str()
                        .unwrap_or("Spotify Playlist")
                        .to_string();
                    let mut seeds = Vec::new();
                    if let Some(arr) = entity["trackList"].as_array() {
                        for item in arr {
                            let t = item["title"].as_str().unwrap_or("").trim();
                            let a = item["subtitle"].as_str().unwrap_or("").trim();
                            if !t.is_empty() {
                                seeds.push(ImportedSeed {
                                    title: t.to_string(),
                                    artist: a.to_string(),
                                });
                            }
                        }
                    }
                    if !seeds.is_empty() {
                        return Ok(ExtractedPlaylist {
                            title,
                            source_name: "Spotify".to_string(),
                            seeds,
                        });
                    }
                }
            }
        }
    }

    extract_generic_music_page(http, url, "Spotify").await
}

async fn extract_generic_music_page(
    http: &Client,
    url: &str,
    platform: &str,
) -> Result<ExtractedPlaylist, String> {
    let html = http
        .get(url)
        .send()
        .await
        .map_err(|e| format!("{platform} request failed: {e}"))?
        .text()
        .await
        .map_err(|e| format!("{platform} read error: {e}"))?;

    let mut title = format!("{platform} Playlist");
    if let Ok(re_title) = Regex::new(r#"<meta[^>]+property=["']og:title["'][^>]+content=["']([^"']+)["']"#) {
        if let Some(cap) = re_title.captures(&html).and_then(|c| c.get(1)) {
            let decoded = html_unescape(cap.as_str());
            if !decoded.trim().is_empty() {
                title = decoded;
            }
        }
    }

    let mut seeds = Vec::new();

    // Parse JSON-LD MusicPlaylist / MusicRecording blocks (used by Apple Music, Tidal, Amazon, Resso)
    let mut scan = html.as_str();
    while let Some(idx) = scan.find("application/ld+json") {
        let after = &scan[idx..];
        let Some(gt) = after.find('>') else { break };
        let body = &after[gt + 1..];
        let Some(end) = body.find("</script>") else { break };
        let json_str = body[..end].trim();
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) {
            collect_jsonld_tracks(&val, &mut seeds, &mut title);
        }
        scan = &body[end + 9..];
    }

    // Fallback: meta music:song or og:description track listing
    if seeds.is_empty() {
        if let Ok(re_song) = Regex::new(r#""name"\s*:\s*"([^"]{2,120})"\s*,\s*"byArtist"\s*:\s*\[\s*\{\s*"[^"]*"\s*:\s*"[^"]*"\s*,\s*"name"\s*:\s*"([^"]{1,80})""#) {
            for cap in re_song.captures_iter(&html).take(100) {
                let t = html_unescape(&cap[1]);
                let a = html_unescape(&cap[2]);
                if !t.is_empty() {
                    seeds.push(ImportedSeed { title: t, artist: a });
                }
            }
        }
    }

    Ok(ExtractedPlaylist {
        title,
        source_name: platform.to_string(),
        seeds,
    })
}

fn collect_jsonld_tracks(
    val: &serde_json::Value,
    out: &mut Vec<ImportedSeed>,
    playlist_title: &mut String,
) {
    match val {
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_jsonld_tracks(item, out, playlist_title);
            }
        }
        serde_json::Value::Object(map) => {
            if let Some(ty) = map.get("@type").and_then(|v| v.as_str()) {
                if ty.eq_ignore_ascii_case("MusicPlaylist") || ty.eq_ignore_ascii_case("MusicAlbum") {
                    if let Some(n) = map.get("name").and_then(|v| v.as_str()) {
                        let cleaned = html_unescape(n);
                        if !cleaned.trim().is_empty() {
                            *playlist_title = cleaned;
                        }
                    }
                }
                if ty.eq_ignore_ascii_case("MusicRecording") {
                    if let Some(name) = map.get("name").and_then(|v| v.as_str()) {
                        let artist = extract_artist_from_val(map.get("byArtist"));
                        out.push(ImportedSeed {
                            title: html_unescape(name),
                            artist,
                        });
                    }
                }
            }
            for v in map.values() {
                if v.is_array() || v.is_object() {
                    collect_jsonld_tracks(v, out, playlist_title);
                }
            }
        }
        _ => {}
    }
}

fn extract_artist_from_val(v: Option<&serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(s)) => html_unescape(s),
        Some(serde_json::Value::Object(m)) => m
            .get("name")
            .and_then(|n| n.as_str())
            .map(html_unescape)
            .unwrap_or_default(),
        Some(serde_json::Value::Array(arr)) => arr
            .iter()
            .filter_map(|item| {
                let s = extract_artist_from_val(Some(item));
                (!s.is_empty()).then_some(s)
            })
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .trim()
        .to_string()
}

pub fn parse_text_or_csv_lines(raw: &str) -> Vec<ImportedSeed> {
    let mut out = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Skip common CSV headers
        let lower = trimmed.to_ascii_lowercase();
        if idx == 0 && (lower.contains("track name") || lower.contains("artist name")) {
            continue;
        }
        if let Some((a, b)) = trimmed.split_once(" - ") {
            out.push(ImportedSeed {
                artist: a.trim().to_string(),
                title: b.trim().to_string(),
            });
        } else if trimmed.contains(',') {
            let parts: Vec<&str> = trimmed.split(',').map(|p| p.trim().trim_matches('"')).collect();
            if parts.len() >= 2 && !parts[0].is_empty() {
                out.push(ImportedSeed {
                    title: parts[0].to_string(),
                    artist: parts[1].to_string(),
                });
            }
        } else {
            out.push(ImportedSeed {
                title: trimmed.to_string(),
                artist: String::new(),
            });
        }
    }
    out
}

/// Matches extracted track seeds against SoundCloud search (up to 60 tracks per import).
pub async fn match_seeds_on_soundcloud(
    client: &SoundCloudClient,
    extracted: ExtractedPlaylist,
    mut on_progress: impl FnMut(usize, usize),
) -> Playlist {
    let max_tracks = extracted.seeds.len().min(60);
    let mut matched: Vec<Track> = Vec::with_capacity(max_tracks);
    for (idx, seed) in extracted.seeds.into_iter().take(max_tracks).enumerate() {
        on_progress(idx + 1, max_tracks);
        let query = if seed.artist.is_empty() {
            seed.title.clone()
        } else {
            format!("{} {}", seed.artist, seed.title)
        };
        if let Ok((results, _)) = client.search_tracks(&query, 3, 0).await {
            if let Some(best) = results.into_iter().next() {
                matched.push(best);
            }
        }
    }

    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(999_000_001);
    let artwork_url = matched.first().and_then(|t| t.artwork_url.clone());
    Playlist {
        id,
        title: extracted.title,
        creator: format!("Imported from {}", extracted.source_name),
        creator_id: None,
        is_album: false,
        artwork_url,
        track_count: matched.len(),
        tracks: matched,
    }
}
