use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

const DEFAULT_VOLUME: f32 = 0.75;
const DEFAULT_CACHE_LIMIT_MB: u64 = 250;

/// Window backdrop rendering mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackdropStyle {
    /// Animated GPU Kawarp blurred album-art shader (matches ytm-rs).
    #[default]
    Kawarp,
    /// Static blurred album-art shader (near-zero idle GPU/CPU cost).
    StaticCover,
    /// Soft multi-point radial ambient color glow.
    AmbientGlow,
    /// Minimal solid deep charcoal background.
    SolidDark,
}

impl BackdropStyle {
    pub const ALL: [Self; 4] = [
        Self::Kawarp,
        Self::StaticCover,
        Self::AmbientGlow,
        Self::SolidDark,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Kawarp => "Animated Cover Blur",
            Self::StaticCover => "Static Cover Blur",
            Self::AmbientGlow => "Ambient Color Glow",
            Self::SolidDark => "Solid Dark",
        }
    }
}

/// Accent color preference for controls, progress bar, and highlights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AccentMode {
    /// Automatically extracts a vivid accent hue from the active track's cover art.
    #[default]
    Dynamic,
    SoundCloudOrange,
    Crimson,
    Violet,
    Emerald,
    Sky,
}

impl AccentMode {
    pub const ALL: [Self; 6] = [
        Self::Dynamic,
        Self::SoundCloudOrange,
        Self::Crimson,
        Self::Violet,
        Self::Emerald,
        Self::Sky,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dynamic => "Dynamic (Cover)",
            Self::SoundCloudOrange => "SoundCloud Orange",
            Self::Crimson => "Crimson",
            Self::Violet => "Violet",
            Self::Emerald => "Emerald",
            Self::Sky => "Sky Blue",
        }
    }

    pub fn fixed_rgb(self) -> Option<[u8; 3]> {
        match self {
            Self::Dynamic => None,
            Self::SoundCloudOrange => Some([255, 85, 0]),
            Self::Crimson => Some([239, 68, 92]),
            Self::Violet => Some([168, 85, 247]),
            Self::Emerald => Some([52, 211, 153]),
            Self::Sky => Some([56, 189, 248]),
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_frameless() -> bool {
    cfg!(target_os = "windows")
}

/// Persistent application settings stored in `config.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub oauth_token: Option<String>,
    #[serde(default)]
    pub oauth_session_id: Option<String>,
    pub client_id: Option<String>,
    pub volume: f32,
    pub prefer_hq: bool,
    #[serde(default = "default_true")]
    pub enable_drm_fallback: bool,
    pub audio_cache_limit_mb: u64,

    // Audio & Equalizer
    pub output_device: Option<String>,
    #[serde(default = "default_one")]
    pub playback_speed: f32,
    pub eq_enabled: bool,
    pub eq_gains: [f32; 10],
    #[serde(default = "default_true")]
    pub eq_no_clip: bool,

    // Appearance
    pub backdrop_style: BackdropStyle,
    #[serde(default = "default_one")]
    pub bg_brightness: f32,
    pub accent_mode: AccentMode,
    pub compact_rows: bool,
    #[serde(default = "default_frameless")]
    pub frameless_titlebar: bool,

    // Window & System
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    pub sidebar_collapsed: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            oauth_token: None,
            oauth_session_id: None,
            client_id: None,
            volume: DEFAULT_VOLUME,
            prefer_hq: true,
            enable_drm_fallback: true,
            audio_cache_limit_mb: DEFAULT_CACHE_LIMIT_MB,
            output_device: None,
            playback_speed: 1.0,
            eq_enabled: false,
            eq_gains: [0.0; 10],
            eq_no_clip: true,
            backdrop_style: BackdropStyle::Kawarp,
            bg_brightness: 1.0,
            accent_mode: AccentMode::Dynamic,
            compact_rows: false,
            frameless_titlebar: default_frameless(),
            close_to_tray: true,
            sidebar_collapsed: false,
        }
    }
}

/// Smart extractor that pulls a SoundCloud `oauth_token` out of raw tokens,
/// `OAuth ...` / `Bearer ...` headers, `document.cookie`, JSON payloads, or DevTools cURL text.
pub fn extract_smart_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // 1. Scan for canonical SoundCloud oauth_token pattern (`2-<uid>-<aid>-<secret>`) anywhere in text.
    let bytes = trimmed.as_bytes();
    for (idx, _) in trimmed.match_indices("2-") {
        if idx > 0 {
            let prev = bytes[idx - 1];
            if prev.is_ascii_alphanumeric() || prev == b'-' || prev == b'_' {
                continue;
            }
        }
        let cand: String = trimmed[idx..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            .collect();
        let parts: Vec<&str> = cand.split('-').collect();
        if parts.len() >= 4
            && parts[0] == "2"
            && parts[1].chars().all(|c| c.is_ascii_digit())
            && parts[2].chars().all(|c| c.is_ascii_digit())
            && parts[3].len() >= 6
        {
            return Some(cand);
        }
    }

    // 2. Key-value cookie/JSON extraction (`oauth_token=...` or `"oauth_token":"..."`).
    for key in ["oauth_token=", "oauth_token\":", "access_token\":"] {
        if let Some(pos) = trimmed.find(key) {
            let rest = trimmed[pos + key.len()..]
                .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ':' | '='));
            let val: String = rest
                .chars()
                .take_while(|c| !c.is_whitespace() && !matches!(c, ';' | '"' | '\'' | ',' | '}'))
                .collect();
            if let Some(tok) = normalize_oauth_token(&val) {
                return Some(tok);
            }
        }
    }

    normalize_oauth_token(trimmed)
}

/// Normalizes a pasted SoundCloud `oauth_token` by trimming whitespace and
/// stripping an optional `OAuth` or `Bearer` scheme prefix.
pub fn normalize_oauth_token(raw: &str) -> Option<String> {
    let mut cleaned = raw.trim().trim_matches('"').trim_matches('\'').trim();
    for prefix in ["OAuth", "oauth", "Bearer", "bearer"] {
        if let Some(rest) = cleaned.strip_prefix(prefix) {
            if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                cleaned = rest.trim();
                break;
            }
        }
    }
    let cleaned = cleaned.trim_matches('"').trim_matches('\'').trim();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_string())
    }
}

/// Resolves the config file path and audio cache directory.
/// Supports portable mode when `config.json` already exists beside the executable.
pub fn resolve_app_paths() -> (PathBuf, PathBuf) {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let portable_cfg = exe_dir.join("config.json");
            if portable_cfg.exists() {
                let cache_dir = exe_dir.join("cache").join("audio");
                return (portable_cfg, cache_dir);
            }
        }
    }

    if let Some(proj) = ProjectDirs::from("com", "MotlySCL", "MotlySCL") {
        let cfg = proj.config_dir().join("config.json");
        let cache = proj.cache_dir().join("audio");
        return (cfg, cache);
    }

    (
        PathBuf::from("config.json"),
        std::env::temp_dir().join("MotlySCL").join("audio"),
    )
}

impl AppConfig {
    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut cfg: Self = serde_json::from_str(&raw).unwrap_or_default();
        cfg.oauth_token = cfg
            .oauth_token
            .as_deref()
            .and_then(normalize_oauth_token);
        cfg.oauth_session_id = cfg
            .oauth_session_id
            .take()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != "undefined" && s != "null");
        cfg.volume = cfg.volume.clamp(0.0, 1.0);
        cfg.playback_speed = cfg.playback_speed.clamp(0.5, 2.0);
        cfg.bg_brightness = cfg.bg_brightness.clamp(0.4, 1.6);
        for g in &mut cfg.eq_gains {
            *g = if g.is_finite() { g.clamp(-12.0, 12.0) } else { 0.0 };
        }
        cfg
    }

    /// Writes configuration atomically via `.tmp` + rename so crashes never corrupt state.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create config directory: {e}"))?;
            }
        }
        let json = serde_json::to_vec_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {e}"))?;

        let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
        fs::write(&tmp, json).map_err(|e| format!("Failed to write temp config: {e}"))?;
        if let Err(err) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(path);
            if let Err(retry_err) = fs::rename(&tmp, path) {
                let _ = fs::remove_file(&tmp);
                return Err(format!("Failed to commit config: {err}; {retry_err}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn normalize_oauth_token_handles_prefixes_quotes_and_whitespace() {
        assert_eq!(normalize_oauth_token("   "), None);
        assert_eq!(normalize_oauth_token("OAuth  "), None);
        assert_eq!(
            normalize_oauth_token("  OAuth 2-12345-67890-abcdef  "),
            Some("2-12345-67890-abcdef".to_string())
        );
        assert_eq!(
            normalize_oauth_token("Bearer \"2-999-abc\""),
            Some("2-999-abc".to_string())
        );
        assert_eq!(
            normalize_oauth_token("2-raw-token"),
            Some("2-raw-token".to_string())
        );
    }

    #[test]
    fn extract_smart_token_parses_cookies_curl_and_json() {
        assert_eq!(
            extract_smart_token("sc_session=abc; oauth_token=2-298612-123456-AbCdEfGh; theme=dark")
                .as_deref(),
            Some("2-298612-123456-AbCdEfGh")
        );
        assert_eq!(
            extract_smart_token(r#"curl -H "Authorization: OAuth 2-111-222-Xyz12345" https://api-v2.soundcloud.com"#)
                .as_deref(),
            Some("2-111-222-Xyz12345")
        );
        assert_eq!(
            extract_smart_token(r#"{"oauth_token": "2-999-888-TokEn999"}"#).as_deref(),
            Some("2-999-888-TokEn999")
        );
    }

    #[test]
    fn config_roundtrip_save_and_load_atomic() {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("motly_cfg_{}_{}", std::process::id(), seq));
        let path = dir.join("config.json");

        let cfg = AppConfig {
            oauth_token: Some("2-test-token".to_string()),
            client_id: Some("cid123".to_string()),
            volume: 0.42,
            prefer_hq: true,
            audio_cache_limit_mb: 300,
            playback_speed: 1.25,
            eq_enabled: true,
            eq_gains: [4.0, 3.0, 1.0, 0.0, -1.0, 0.0, 1.0, 2.0, 3.0, 4.0],
            backdrop_style: BackdropStyle::StaticCover,
            accent_mode: AccentMode::Violet,
            close_to_tray: false,
            ..AppConfig::default()
        };
        cfg.save_to(&path).expect("save_to must succeed");

        let loaded = AppConfig::load_from(&path);
        assert_eq!(loaded.oauth_token.as_deref(), Some("2-test-token"));
        assert_eq!(loaded.client_id.as_deref(), Some("cid123"));
        assert!((loaded.volume - 0.42).abs() < 1e-5);
        assert!((loaded.playback_speed - 1.25).abs() < 1e-5);
        assert!(loaded.eq_enabled);
        assert_eq!(loaded.eq_gains[0], 4.0);
        assert_eq!(loaded.backdrop_style, BackdropStyle::StaticCover);
        assert_eq!(loaded.accent_mode, AccentMode::Violet);
        assert!(!loaded.close_to_tray);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_v1_config_deserializes_with_safe_defaults() {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("motly_cfg_old_{}_{}", std::process::id(), seq));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(
            &path,
            r#"{"oauth_token":"2-legacy","volume":0.8,"prefer_hq":true,"audio_cache_limit_mb":250}"#,
        )
        .unwrap();

        let loaded = AppConfig::load_from(&path);
        assert_eq!(loaded.oauth_token.as_deref(), Some("2-legacy"));
        assert_eq!(loaded.playback_speed, 1.0);
        assert!(loaded.close_to_tray);
        assert!(loaded.eq_no_clip);
        assert_eq!(loaded.backdrop_style, BackdropStyle::Kawarp);

        let _ = fs::remove_dir_all(&dir);
    }
}
