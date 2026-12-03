use regex::Regex;
use reqwest::{Client, Method};
use serde::Deserialize;

use crate::api::catalog::normalize_nfc;
use crate::api::{SoundCloudClient, SCNATIVE_API_HOSTS, SC_API_V2, SC_BASE_URL};
use crate::models::User;

#[derive(Debug, Deserialize)]
struct MeProductDto {
    id: Option<String>,
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MeSubscriptionDto {
    product: Option<MeProductDto>,
}

#[derive(Debug, Deserialize)]
struct MeDto {
    id: u64,
    username: String,
    avatar_url: Option<String>,
    permalink_url: Option<String>,
    #[serde(default)]
    subscriptions: Vec<MeSubscriptionDto>,
}

/// Pulls SoundCloud's public web `client_id` from `window.__sc_hydration` HTML.
pub fn extract_client_id_from_hydration(html: &str) -> Option<String> {
    static PATTERN: &str =
        r#""hydratable"[ \t\r\n]*:[ \t\r\n]*"apiClient"[ \t\r\n]*,[ \t\r\n]*"data"[ \t\r\n]*:[ \t\r\n]*\{[ \t\r\n]*"id"[ \t\r\n]*:[ \t\r\n]*"([^"]+)""#;
    let re = Regex::new(PATTERN).ok()?;
    let caps = re.captures(html)?;
    caps.get(1).map(|m| m.as_str().to_string())
}

/// Fallback: extracts SoundCloud asset script URLs from the homepage HTML.
fn extract_asset_script_urls(html: &str) -> Vec<String> {
    let Ok(re) = Regex::new(r#"src="(https://a-v2\.sndcdn\.com/assets/[^"]+\.js)""#) else {
        return Vec::new();
    };
    re.captures_iter(html)
        .filter_map(|cap| cap.get(1).map(|m| m.as_str().to_string()))
        .collect()
}

/// Fallback: extracts `client_id:"..."` from a SoundCloud JS asset bundle.
pub fn extract_client_id_from_js(js: &str) -> Option<String> {
    let re = Regex::new(r#"client_id[ \t\r\n]*:[ \t\r\n]*["']([a-zA-Z0-9]{24,40})["']"#).ok()?;
    re.captures(js)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

pub async fn scrape_client_id(client: &Client) -> Result<String, String> {
    let html = client
        .get(SC_BASE_URL)
        .send()
        .await
        .map_err(|e| format!("Failed to reach soundcloud.com: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Failed to read soundcloud.com body: {e}"))?;

    if let Some(cid) = extract_client_id_from_hydration(&html) {
        return Ok(cid);
    }

    // Fallback to scanning the last few JS asset bundles (where SoundCloud keeps config).
    let scripts = extract_asset_script_urls(&html);
    for script_url in scripts.into_iter().rev().take(6) {
        let Ok(resp) = client.get(&script_url).send().await else {
            continue;
        };
        let Ok(js) = resp.text().await else {
            continue;
        };
        if let Some(cid) = extract_client_id_from_js(&js) {
            return Ok(cid);
        }
    }

    Err("Could not extract SoundCloud client_id from homepage".to_string())
}

/// Maps an OAuth `/me` JSON payload (from `scnative`) into our `User` model.
pub(crate) fn map_scnative_me(val: &serde_json::Value) -> Result<User, String> {
    let id = val
        .get("id")
        .and_then(|v| v.as_u64())
        .or_else(|| {
            val.get("urn")
                .and_then(|v| v.as_str())
                .and_then(|u| u.rsplit(':').next())
                .and_then(|s| s.parse::<u64>().ok())
        })
        .ok_or_else(|| "OAuth /me response missing user ID".to_string())?;
    let username = val
        .get("username")
        .and_then(|v| v.as_str())
        .map(normalize_nfc)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("User {id}"));
    let plan_raw = val
        .get("plan")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("Free"))
        .map(str::to_string);
    let mut is_go_plus = plan_raw
        .as_deref()
        .is_some_and(|p| {
            let l = p.to_lowercase();
            l.contains("go+") || l.contains("pro") || l.contains("high") || l.contains("next")
        });
    let mut subscription_plan = plan_raw;
    if let Some(subs) = val.get("subscriptions").and_then(|v| v.as_array()) {
        for sub in subs {
            if let Some(prod) = sub.get("product") {
                let id_l = prod
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_lowercase();
                let name = prod
                    .get("name")
                    .and_then(|v| v.as_str())
                    .or_else(|| prod.get("id").and_then(|v| v.as_str()))
                    .unwrap_or("");
                if id_l.contains("high")
                    || id_l.contains("go")
                    || id_l.contains("pro")
                    || name.to_lowercase().contains("go+")
                {
                    is_go_plus = true;
                }
                if subscription_plan.is_none() && !name.is_empty() {
                    subscription_plan = Some(name.to_string());
                }
            }
        }
    }

    Ok(User {
        id,
        urn: val
            .get("urn")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| Some(format!("soundcloud:users:{id}"))),
        username,
        avatar_url: val
            .get("avatar_url")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        permalink_url: val
            .get("permalink_url")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        subscription_plan,
        is_go_plus,
    })
}

impl SoundCloudClient {
    /// Verifies either the direct `oauth_token` (`api-v2`) or the OAuth `session_id`
    /// and returns the authenticated user profile.
    pub async fn verify_token_and_fetch_me(&self) -> Result<User, String> {
        if self.has_direct_token().await {
            let url = format!("{SC_API_V2}/me");
            let me: MeDto = self.api_request_json(Method::GET, &url).await?;

            self.set_user_id(Some(me.id)).await;

            let mut plan_name: Option<String> = None;
            let mut is_go_plus = false;
            for sub in &me.subscriptions {
                if let Some(prod) = &sub.product {
                    let id_lower = prod.id.as_deref().unwrap_or("").to_lowercase();
                    let name_str = prod
                        .name
                        .as_deref()
                        .or(prod.id.as_deref())
                        .unwrap_or("")
                        .to_string();
                    if id_lower.contains("high")
                        || id_lower.contains("go")
                        || id_lower.contains("pro")
                        || name_str.to_lowercase().contains("go+")
                    {
                        is_go_plus = true;
                    }
                    if plan_name.is_none() && !name_str.is_empty() {
                        plan_name = Some(name_str);
                    }
                }
            }

            return Ok(User {
                id: me.id,
                urn: Some(format!("soundcloud:users:{}", me.id)),
                username: normalize_nfc(&me.username),
                avatar_url: me.avatar_url,
                permalink_url: me.permalink_url,
                subscription_plan: plan_name,
                is_go_plus,
            });
        }

        if let Some(sid) = self.current_session_id().await {
            let mut last_err = "OAuth session expired".to_string();
            for &host in SCNATIVE_API_HOSTS {
                match crate::api::oauth_login::fetch_scnative_me(&self.http, host, &sid).await {
                    Ok(user) => {
                        self.set_user_id(Some(user.id)).await;
                        return Ok(user);
                    }
                    Err(e) => {
                        last_err = e;
                        if last_err.contains("401") {
                            break;
                        }
                    }
                }
            }
            return Err(last_err);
        }

        Err("Missing oauth_token or OAuth session".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_client_id_from_sc_hydration() {
        let html = r#"<script>window.__sc_hydration = [{"hydratable":"apiClient","data":{"id":"A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6","isConsumer":true}}];</script>"#;
        assert_eq!(
            extract_client_id_from_hydration(html).as_deref(),
            Some("A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6")
        );
    }

    #[test]
    fn extracts_client_id_from_js_fallback() {
        let js = r#"var e={client_id:"Z9y8X7w6V5u4T3s2R1q0P9o8N7m6L5k4",env:"prod"};"#;
        assert_eq!(
            extract_client_id_from_js(js).as_deref(),
            Some("Z9y8X7w6V5u4T3s2R1q0P9o8N7m6L5k4")
        );
    }
}
