use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

const DEFAULT_VOLUME: f32 = 0.75;
const DEFAULT_CACHE_LIMIT_MB: u64 = 250;

/// Persistent application settings stored in `config.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub oauth_token: Option<String>,
    pub client_id: Option<String>,
    pub volume: f32,
    pub prefer_hq: bool,
    pub audio_cache_limit_mb: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            oauth_token: None,
            client_id: None,
            volume: DEFAULT_VOLUME,
            prefer_hq: true,
            audio_cache_limit_mb: DEFAULT_CACHE_LIMIT_MB,
        }
    }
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
        cfg.volume = cfg.volume.clamp(0.0, 1.0);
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
            // Windows rename cannot overwrite an existing target if a handle is open; remove and retry.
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
        };
        cfg.save_to(&path).expect("save_to must succeed");

        let loaded = AppConfig::load_from(&path);
        assert_eq!(loaded.oauth_token.as_deref(), Some("2-test-token"));
        assert_eq!(loaded.client_id.as_deref(), Some("cid123"));
        assert!((loaded.volume - 0.42).abs() < 1e-5);
        assert!(loaded.prefer_hq);
        assert_eq!(loaded.audio_cache_limit_mb, 300);

        let _ = fs::remove_dir_all(&dir);
    }
}
