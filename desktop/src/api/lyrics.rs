//! Synced & plain lyrics fetcher powered by the open, zero-key LRCLib API (`https://lrclib.net`).

use reqwest::Client;
use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub time_secs: f64,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct TrackLyrics {
    pub track_id: u64,
    pub synced: Vec<LyricLine>,
    pub plain: Option<String>,
    pub instrumental: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibItem {
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
    #[serde(default)]
    instrumental: bool,
}

/// Cleans SoundCloud-style noise from track titles (brackets, "(Official Audio)", "prod. ...", etc.).
fn clean_title(raw: &str) -> String {
    let mut s = raw.to_string();
    // Strip (...) and [...] suffixes that often confuse lyrics lookup
    for (open, close) in [('(', ')'), ('[', ']'), ('【', '】')] {
        while let Some(i) = s.find(open) {
            if let Some(j) = s[i..].find(close) {
                s.replace_range(i..=(i + j), " ");
            } else {
                break;
            }
        }
    }
    // If title is "Artist - Song", take the song part
    if let Some((_, right)) = s.split_once(" - ") {
        if !right.trim().is_empty() {
            s = right.to_string();
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parses `[mm:ss.xx]` LRC timestamped lyrics into sorted `LyricLine`s.
pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    for line in lrc.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let Some(end) = trimmed.find(']') else {
            continue;
        };
        let tag = &trimmed[1..end];
        let text = trimmed[end + 1..].trim();
        let Some((m_str, s_str)) = tag.split_once(':') else {
            continue;
        };
        let Ok(mins) = m_str.trim().parse::<f64>() else {
            continue;
        };
        let Ok(secs) = s_str.trim().parse::<f64>() else {
            continue;
        };
        if !text.is_empty() {
            out.push(LyricLine {
                time_secs: mins * 60.0 + secs,
                text: text.to_string(),
            });
        }
    }
    out.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
    out
}

fn item_to_lyrics(track_id: u64, item: LrcLibItem) -> Option<TrackLyrics> {
    let synced = item
        .synced_lyrics
        .as_deref()
        .map(parse_lrc)
        .unwrap_or_default();
    let plain = item
        .plain_lyrics
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if synced.is_empty() && plain.is_none() && !item.instrumental {
        return None;
    }
    Some(TrackLyrics {
        track_id,
        synced,
        plain,
        instrumental: item.instrumental,
    })
}

/// Fetches synced or plain lyrics from LRCLib for a SoundCloud track.
pub async fn fetch_lyrics_for_track(
    http: &Client,
    track_id: u64,
    title: &str,
    artist: &str,
    duration_secs: f64,
) -> Result<TrackLyrics, String> {
    let cleaned_title = clean_title(title);
    let q_title = if cleaned_title.is_empty() {
        title.trim().to_string()
    } else {
        cleaned_title
    };
    let q_artist = artist.trim();

    // 1. Try exact match first
    let get_url = format!(
        "https://lrclib.net/api/get?artist_name={}&track_name={}&duration={}",
        urlencoding::encode(q_artist),
        urlencoding::encode(&q_title),
        duration_secs.round().max(1.0) as u64
    );
    if let Ok(resp) = http.get(&get_url).send().await {
        if resp.status().is_success() {
            if let Ok(item) = resp.json::<LrcLibItem>().await {
                if let Some(lyrics) = item_to_lyrics(track_id, item) {
                    return Ok(lyrics);
                }
            }
        }
    }

    // 2. Fallback to fuzzy search with "artist title", then "title" alone
    let queries = [
        format!("{q_artist} {q_title}"),
        q_title.clone(),
        title.trim().to_string(),
    ];
    for q in queries {
        if q.trim().is_empty() {
            continue;
        }
        let search_url = format!(
            "https://lrclib.net/api/search?q={}",
            urlencoding::encode(q.trim())
        );
        if let Ok(resp) = http.get(&search_url).send().await {
            if resp.status().is_success() {
                if let Ok(items) = resp.json::<Vec<LrcLibItem>>().await {
                    // Prefer synced lyrics first
                    if let Some(found) = items
                        .iter()
                        .find(|it| it.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty()))
                    {
                        if let Some(lyrics) = item_to_lyrics(
                            track_id,
                            LrcLibItem {
                                synced_lyrics: found.synced_lyrics.clone(),
                                plain_lyrics: found.plain_lyrics.clone(),
                                instrumental: found.instrumental,
                            },
                        ) {
                            return Ok(lyrics);
                        }
                    }
                    for item in items {
                        if let Some(lyrics) = item_to_lyrics(track_id, item) {
                            return Ok(lyrics);
                        }
                    }
                }
            }
        }
    }

    Err("No lyrics found for this track".to_string())
}
