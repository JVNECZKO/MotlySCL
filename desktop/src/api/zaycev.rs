//! Fast pure-HTTP MP3 fallback via Zaycev.net with strict artist/title/duration validation.

use std::time::Duration;

use reqwest::header::{ACCEPT, REFERER};
use reqwest::Client;
use serde_json::Value;

const ZAYCEV_API: &str = "https://zaycev.net/api/external";
const ZAYCEV_REFERER: &str = "https://zaycev.net/";
const MAX_DURATION_DIFF_SECS: f64 = 10.0;

/// Normalizes text to lowercase alphanumeric words (`ё` -> `е`) for fuzzy fallback matching.
pub fn normalize_search_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = true;
    for ch in s.to_lowercase().chars() {
        let ch = if ch == 'ё' { 'е' } else { ch };
        if ch.is_alphanumeric() {
            out.push(ch);
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    out.trim_end().to_string()
}

/// Strips parenthesized/bracketed decorations and trailing `feat.` segments before matching.
pub fn core_track_title(title: &str) -> String {
    let mut stripped = String::new();
    let mut depth = 0usize;
    for ch in title.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => stripped.push(ch),
            _ => {}
        }
    }
    let normalized = normalize_search_text(&stripped);
    normalized
        .split(" feat ")
        .next()
        .unwrap_or(&normalized)
        .trim()
        .to_string()
}

fn parse_zaycev_duration(v: &Value) -> Option<f64> {
    if let Some(n) = v.as_f64() {
        return Some(n);
    }
    let raw = v.as_str()?.trim();
    if raw.is_empty() {
        return None;
    }
    let mut secs = 0.0;
    for part in raw.split(':') {
        secs = secs * 60.0 + part.trim().parse::<f64>().ok()?;
    }
    Some(secs)
}

/// Validates that a Zaycev candidate matches the expected track title, artist, and duration.
pub fn is_zaycev_match(
    want_artist: &str,
    want_title: &str,
    want_secs: Option<f64>,
    got_artist: &str,
    got_title: &str,
    got_secs: Option<f64>,
) -> bool {
    let wt = core_track_title(want_title);
    let gt = core_track_title(got_title);
    if wt.is_empty() || gt.is_empty() || !(wt == gt || wt.contains(&gt) || gt.contains(&wt)) {
        return false;
    }

    let wa = normalize_search_text(want_artist);
    let ga = normalize_search_text(got_artist);
    if wa.is_empty() || ga.is_empty() {
        return false;
    }
    let long_tokens: Vec<&str> = wa
        .split(' ')
        .filter(|w| w.chars().count() >= 3)
        .collect();
    let artist_ok = if !long_tokens.is_empty() {
        long_tokens
            .iter()
            .any(|w| ga.split(' ').any(|g| g == *w))
    } else {
        ga.split(' ').any(|g| g == wa) || ga.contains(&wa)
    };
    if !artist_ok {
        return false;
    }

    match (want_secs.filter(|&d| d > 35.0), got_secs) {
        (Some(want), Some(got)) => (want - got).abs() <= MAX_DURATION_DIFF_SECS,
        _ => true,
    }
}

async fn zaycev_get_json(req: reqwest::RequestBuilder) -> Result<Value, String> {
    let resp = req
        .header(ACCEPT, "application/json")
        .header(REFERER, ZAYCEV_REFERER)
        .timeout(Duration::from_secs(7))
        .send()
        .await
        .map_err(|e| format!("zaycev request: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("zaycev HTTP {}", resp.status()));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("zaycev json: {e}"))
}

/// Resolves a direct MP3 URL for `(artist, title)` from Zaycev.net, rejecting chart noise.
pub async fn find_zaycev_audio_url(
    client: &Client,
    artist: &str,
    title: &str,
    duration_secs: Option<f64>,
) -> Result<String, String> {
    let query = format!("{} {}", artist.trim(), core_track_title(title));
    let search_url = format!(
        "{ZAYCEV_API}/pages/search/tracks?q={}&page=1&limit=10",
        urlencoding::encode(query.trim())
    );
    let found = zaycev_get_json(client.get(&search_url)).await?;

    let info = found.get("tracksInfo").cloned().unwrap_or(Value::Null);
    let ids = found
        .get("trackIds")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let id = ids
        .iter()
        .filter_map(|id| {
            let key = id
                .as_u64()
                .map(|n| n.to_string())
                .or_else(|| id.as_str().map(str::to_string))?;
            let entry = info.get(&key)?;
            if entry.get("playbackEnabled") == Some(&Value::Bool(false)) {
                return None;
            }
            let got_artist = entry
                .get("artistName")
                .and_then(Value::as_str)
                .unwrap_or("");
            let got_title = entry.get("track").and_then(Value::as_str).unwrap_or("");
            let got_secs = entry.get("duration").and_then(parse_zaycev_duration);
            is_zaycev_match(
                artist,
                title,
                duration_secs,
                got_artist,
                got_title,
                got_secs,
            )
            .then_some(key)
        })
        .next()
        .ok_or_else(|| "No matching Zaycev track".to_string())?;

    let id_num = id
        .parse::<u64>()
        .map_err(|_| "Invalid Zaycev track ID".to_string())?;
    let meta = zaycev_get_json(
        client
            .post(format!("{ZAYCEV_API}/track/filezmeta"))
            .json(&serde_json::json!({ "trackIds": [id_num], "subscription": false })),
    )
    .await?;

    let hash = meta
        .pointer("/tracks/0/streaming")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Zaycev track not streamable".to_string())?;

    let play = zaycev_get_json(client.get(format!("{ZAYCEV_API}/track/play/{hash}"))).await?;
    play.get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .map(str::to_string)
        .ok_or_else(|| "Zaycev missing play URL".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zaycev_matching_accepts_clean_matches_and_rejects_chart_or_duration_mismatch() {
        assert!(is_zaycev_match(
            "The Weeknd",
            "Blinding Lights (Preview)",
            Some(201.0),
            "The Weeknd",
            "Blinding Lights",
            Some(200.0),
        ));
        assert!(is_zaycev_match(
            "IU",
            "eight (feat. SUGA)",
            None,
            "IU",
            "eight",
            Some(168.0),
        ));
        // Zaycev global chart fallback when nothing matched
        assert!(!is_zaycev_match(
            "Billie Eilish",
            "BIRDS OF A FEATHER",
            Some(210.0),
            "By Индия, Xcho",
            "Шадэ",
            Some(168.0),
        ));
        // Extended mix far longer than expected duration
        assert!(!is_zaycev_match(
            "Artist",
            "Track Name",
            Some(180.0),
            "Artist",
            "Track Name",
            Some(360.0),
        ));
        // 30s unhydrated preview duration must not reject full song
        assert!(is_zaycev_match(
            "Artist",
            "Track Name",
            Some(30.0),
            "Artist",
            "Track Name",
            Some(205.0),
        ));
        assert_eq!(normalize_search_text("Ёлка — Новый Год!"), "елка новый год");
    }
}
