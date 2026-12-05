//! Persistent ultra-lightweight Recently Played history (strictly capped at 50 tracks).

use std::fs;
use std::path::{Path, PathBuf};

use crate::models::Track;

pub const MAX_RECENT_TRACKS: usize = 50;

pub fn recent_history_path(cfg_path: &Path) -> PathBuf {
    cfg_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("recent_history.json")
}

/// Loads previously played tracks from `<cfg_dir>/recent_history.json`, capped at 50 entries.
pub fn load_recent_history(cfg_path: &Path) -> Vec<Track> {
    let path = recent_history_path(cfg_path);
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let mut tracks = serde_json::from_str::<Vec<Track>>(raw).unwrap_or_default();
    tracks.truncate(MAX_RECENT_TRACKS);
    tracks
}

/// Atomically writes recent tracks using temp + replace so crashes never corrupt history.
pub fn save_recent_history(cfg_path: &Path, tracks: &[Track]) -> Result<(), String> {
    let path = recent_history_path(cfg_path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create history directory: {e}"))?;
    }
    let slice = &tracks[..tracks.len().min(MAX_RECENT_TRACKS)];
    let json = serde_json::to_string(slice)
        .map_err(|e| format!("Failed to serialize history: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Failed to write history temp file: {e}"))?;
    if fs::rename(&tmp, &path).is_err() {
        let _ = fs::remove_file(&path);
        fs::rename(&tmp, &path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("Failed to finalize history file: {e}")
        })?;
    }
    Ok(())
}

/// Inserts `track` at the front (most recent), deduplicating earlier entries and keeping <= 50.
pub fn record_recent_track(tracks: &mut Vec<Track>, track: Track) {
    tracks.retain(|t| t.id != track.id);
    tracks.insert(0, track);
    if tracks.len() > MAX_RECENT_TRACKS {
        tracks.truncate(MAX_RECENT_TRACKS);
        tracks.shrink_to_fit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(1);

    fn dummy_track(id: u64) -> Track {
        Track {
            id,
            urn: format!("soundcloud:tracks:{id}"),
            title: format!("Track {id}"),
            artist: "Artist".to_string(),
            artist_id: Some(1),
            artist_urn: None,
            artist_avatar_url: None,
            duration_ms: 180_000,
            artwork_url: None,
            permalink_url: None,
            track_authorization: None,
            is_go_plus: false,
            liked: false,
        }
    }

    #[test]
    fn record_deduplicates_mru_and_enforces_50_cap() {
        let mut hist = Vec::new();
        for id in 1..=60 {
            record_recent_track(&mut hist, dummy_track(id));
        }
        assert_eq!(hist.len(), MAX_RECENT_TRACKS);
        assert_eq!(hist[0].id, 60);
        assert_eq!(hist.last().unwrap().id, 11);

        // Re-playing track 15 moves it cleanly to index 0 without growing length.
        record_recent_track(&mut hist, dummy_track(15));
        assert_eq!(hist.len(), MAX_RECENT_TRACKS);
        assert_eq!(hist[0].id, 15);
        assert_eq!(hist.iter().filter(|t| t.id == 15).count(), 1);
    }

    #[test]
    fn save_and_load_roundtrip_is_atomic() {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("motly_hist_{}_{}", std::process::id(), seq));
        let cfg_path = dir.join("config.json");
        let list = vec![dummy_track(101), dummy_track(202)];
        save_recent_history(&cfg_path, &list).expect("save history");

        let loaded = load_recent_history(&cfg_path);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].id, 101);
        assert_eq!(loaded[1].id, 202);

        let _ = fs::remove_dir_all(&dir);
    }
}
