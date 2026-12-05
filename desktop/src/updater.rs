//! One-shot, zero-background-polling GitHub Release update checker.
//!
//! Sends at most a single 0-byte `HEAD` request to GitHub's canonical
//! `/releases/latest` redirect endpoint when explicitly requested by the user or
//! once on startup (when enabled), then immediately drops the HTTP response and
//! isolated `reqwest::Client` so no background threads, timers, or sockets remain.

use std::time::Duration;

const LATEST_RELEASE_URL: &str = "https://github.com/motly-suana/MotlySCL/releases/latest";
const TAG_URL_PREFIX: &str = "https://github.com/motly-suana/MotlySCL/releases/tag/";
const ALLOWED_PATH_PREFIX: &str = "/motly-suana/MotlySCL/releases/tag/";

/// Verified metadata for a newer GitHub Release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub tag: String,
    pub version: String,
    pub release_url: String,
}

/// Parses strict `v?MAJOR.MINOR.PATCH` version strings (rejects pre-release tags).
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let mut parts = stripped.split('.');
    let major_s = parts.next()?;
    let minor_s = parts.next()?;
    let patch_s = parts.next()?;
    if parts.next().is_some()
        || major_s.is_empty()
        || minor_s.is_empty()
        || patch_s.is_empty()
        || !major_s.bytes().all(|b| b.is_ascii_digit())
        || !minor_s.bytes().all(|b| b.is_ascii_digit())
        || !patch_s.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((
        major_s.parse().ok()?,
        minor_s.parse().ok()?,
        patch_s.parse().ok()?,
    ))
}

/// Returns `true` when `candidate` is strictly newer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    matches!(
        (parse_semver(current), parse_semver(candidate)),
        (Some(cur), Some(cand)) if cand > cur
    )
}

/// Extracts and validates a canonical `vX.Y.Z` release tag from a `Location` header
/// against `https://github.com/motly-suana/MotlySCL/releases/tag/<tag>`.
pub fn extract_release_tag_from_location(location: &str) -> Option<String> {
    let trimmed = location.trim();
    if trimmed.is_empty() || trimmed.starts_with("//") {
        return None;
    }
    let parsed = if trimmed.starts_with('/') {
        let base = url::Url::parse(LATEST_RELEASE_URL).ok()?;
        base.join(trimmed).ok()?
    } else {
        url::Url::parse(trimmed).ok()?
    };
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("github.com")
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return None;
    }
    let tag = parsed.path().strip_prefix(ALLOWED_PATH_PREFIX)?;
    if tag.is_empty() || tag.contains('/') || parse_semver(tag).is_none() {
        return None;
    }
    Some(tag.to_string())
}

/// Returns `Some(UpdateInfo)` if `location` resolves to a valid GitHub Release tag
/// strictly newer than `current_version`.
pub fn build_update_if_newer(current_version: &str, location: &str) -> Option<UpdateInfo> {
    let tag = extract_release_tag_from_location(location)?;
    if !is_newer_version(current_version, &tag) {
        return None;
    }
    let version = tag
        .strip_prefix('v')
        .or_else(|| tag.strip_prefix('V'))
        .unwrap_or(&tag)
        .to_string();
    Some(UpdateInfo {
        release_url: format!("{TAG_URL_PREFIX}{tag}"),
        tag,
        version,
    })
}

/// Performs a single 0-byte `HEAD` request to check for a newer GitHub Release and drops
/// the isolated HTTP client immediately on completion.
pub async fn check_latest_release_once() -> Result<Option<UpdateInfo>, String> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .pool_max_idle_per_host(0)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(8))
        .user_agent(concat!("MotlySCL/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("http client init failed: {e}"))?;

    let resp = client
        .head(LATEST_RELEASE_URL)
        .send()
        .await
        .map_err(|e| format!("release check failed: {e}"))?;

    let status = resp.status();
    let loc = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    // Drop network response and transient connection pool before returning.
    drop(resp);
    drop(client);

    let Some(loc_str) = loc.filter(|_| status.is_redirection()) else {
        return Err(format!("unexpected release redirect status {status}"));
    };

    Ok(build_update_if_newer(env!("CARGO_PKG_VERSION"), &loc_str))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parser_and_comparison_work_cleanly() {
        assert_eq!(parse_semver("1.7.6"), Some((1, 7, 6)));
        assert_eq!(parse_semver("v1.8.0"), Some((1, 8, 0)));
        assert_eq!(parse_semver(" V2.0.10 "), Some((2, 0, 10)));
        assert_eq!(parse_semver("v1.8.0-beta.1"), None);
        assert_eq!(parse_semver("1.8"), None);
        assert_eq!(parse_semver("v1.a.0"), None);

        assert!(is_newer_version("1.7.6", "v1.7.7"));
        assert!(is_newer_version("1.7.6", "v1.8.0"));
        assert!(is_newer_version("1.7.6", "v2.0.0"));
        assert!(!is_newer_version("1.7.6", "v1.7.6"));
        assert!(!is_newer_version("1.8.0", "v1.7.9"));
        assert!(!is_newer_version("1.7.6", "v1.8.0-rc.1"));
    }

    #[test]
    fn location_extractor_enforces_strict_github_origin_and_semver_tag() {
        assert_eq!(
            extract_release_tag_from_location(
                "https://github.com/motly-suana/MotlySCL/releases/tag/v1.8.0"
            )
            .as_deref(),
            Some("v1.8.0")
        );
        assert_eq!(
            extract_release_tag_from_location("/motly-suana/MotlySCL/releases/tag/v1.9.2")
                .as_deref(),
            Some("v1.9.2")
        );

        let upd = build_update_if_newer(
            "1.7.6",
            "https://github.com/motly-suana/MotlySCL/releases/tag/v1.8.0",
        )
        .expect("newer release should produce UpdateInfo");
        assert_eq!(upd.tag, "v1.8.0");
        assert_eq!(upd.version, "1.8.0");
        assert_eq!(
            upd.release_url,
            "https://github.com/motly-suana/MotlySCL/releases/tag/v1.8.0"
        );
        assert_eq!(
            build_update_if_newer(
                "1.8.0",
                "https://github.com/motly-suana/MotlySCL/releases/tag/v1.8.0"
            ),
            None
        );

        // Reject SSRF, protocol-relative, other repos, ports, queries, fragments, pre-releases
        for bad in [
            "http://github.com/motly-suana/MotlySCL/releases/tag/v1.8.0",
            "//github.com/motly-suana/MotlySCL/releases/tag/v1.8.0",
            "https://evil.com/motly-suana/MotlySCL/releases/tag/v1.8.0",
            "https://github.com/other/MotlySCL/releases/tag/v1.8.0",
            "https://github.com:8443/motly-suana/MotlySCL/releases/tag/v1.8.0",
            "https://github.com/motly-suana/MotlySCL/releases/tag/v1.8.0?x=1",
            "https://github.com/motly-suana/MotlySCL/releases/tag/v1.8.0#hash",
            "https://github.com/motly-suana/MotlySCL/releases/tag/v1.8.0/extra",
            "https://github.com/motly-suana/MotlySCL/releases/tag/v1.8.0-rc.1",
            "https://github.com/motly-suana/MotlySCL/releases",
        ] {
            assert_eq!(
                extract_release_tag_from_location(bad),
                None,
                "expected rejection for {bad}"
            );
        }
    }
}
