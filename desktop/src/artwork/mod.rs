use std::collections::{HashMap, HashSet};
use std::num::NonZeroUsize;
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender};
use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use image::imageops::FilterType;
use tokio::sync::Semaphore;

use crate::api::catalog::compact_artwork_url;

pub const ARTWORK_LRU_CAPACITY: usize = 48;
const THUMB_SIZE_PX: u32 = 128;
const HERO_SIZE_PX: u32 = 320;
const MAX_CONCURRENT_DOWNLOADS: usize = 4;
const MAX_FAILED_CACHE: usize = 128;

struct LoadedArtwork {
    url: String,
    is_hero: bool,
    image: Option<ColorImage>,
    accent: Option<Color32>,
}

/// Asynchronous cover-art loader backed by a strict 48-entry LRU GPU/RAM texture cache
/// (`128×128` RGBA ≈ 3.0 MB total) plus at most 1 active `320×320` hero texture (≈ 0.4 MB)
/// for the Now Playing focus view. Also extracts a vibrant dominant accent color per cover.
pub struct ArtworkCache {
    textures: lru::LruCache<String, TextureHandle>,
    accents: HashMap<String, Color32>,
    hero: Option<(String, TextureHandle)>,
    hero_inflight: Option<String>,
    inflight: HashSet<String>,
    failed: HashSet<String>,
    tx: Sender<LoadedArtwork>,
    rx: Receiver<LoadedArtwork>,
    http: reqwest::Client,
    sem: Arc<Semaphore>,
    rt: tokio::runtime::Handle,
}

impl ArtworkCache {
    pub fn new(rt: tokio::runtime::Handle) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        let http = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(5))
            .read_timeout(std::time::Duration::from_secs(12))
            .pool_max_idle_per_host(4)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Self {
            textures: lru::LruCache::new(NonZeroUsize::new(ARTWORK_LRU_CAPACITY).unwrap()),
            accents: HashMap::new(),
            hero: None,
            hero_inflight: None,
            inflight: HashSet::new(),
            failed: HashSet::new(),
            tx,
            rx,
            http,
            sem: Arc::new(Semaphore::new(MAX_CONCURRENT_DOWNLOADS)),
            rt,
        }
    }

    /// Uploads newly decoded images onto GPU textures; evicted LRU entries drop immediately.
    pub fn drain_ready(&mut self, ctx: &Context) {
        while let Ok(item) = self.rx.try_recv() {
            if item.is_hero {
                if self.hero_inflight.as_deref() == Some(item.url.as_str()) {
                    self.hero_inflight = None;
                }
                if let Some(color_img) = item.image {
                    let handle = ctx.load_texture(
                        format!("hero:{}", item.url),
                        color_img,
                        TextureOptions::LINEAR,
                    );
                    self.hero = Some((item.url.clone(), handle));
                }
                if let Some(accent) = item.accent {
                    self.accents.insert(item.url, accent);
                }
                continue;
            }

            self.inflight.remove(&item.url);
            if let Some(color_img) = item.image {
                let handle = ctx.load_texture(&item.url, color_img, TextureOptions::LINEAR);
                if let Some((evicted_url, _)) = self.textures.push(item.url.clone(), handle) {
                    if evicted_url != item.url {
                        self.accents.remove(&evicted_url);
                    }
                }
                if let Some(accent) = item.accent {
                    self.accents.insert(item.url, accent);
                }
            } else {
                if self.failed.len() >= MAX_FAILED_CACHE {
                    self.failed.clear();
                }
                self.failed.insert(item.url);
            }
        }
    }

    /// Returns a cached `128×128` texture handle (promoting it in the LRU) or schedules async download.
    pub fn get_or_request(&mut self, ctx: &Context, raw_url: &str) -> Option<&TextureHandle> {
        let url = compact_artwork_url(Some(raw_url))?;
        if self.textures.contains(&url) {
            return self.textures.get(&url);
        }
        if self.failed.contains(&url) || self.inflight.contains(&url) {
            return None;
        }

        self.inflight.insert(url.clone());
        self.spawn_fetch(ctx.clone(), url, THUMB_SIZE_PX, false);
        None
    }

    /// Returns a crisp `320×320` texture for the single active Now Playing track (replacing any previous hero).
    /// Falls back to the cached `128×128` thumbnail while the larger image downloads.
    pub fn get_or_request_hero(&mut self, ctx: &Context, raw_url: &str) -> Option<&TextureHandle> {
        let hero_url = hero_artwork_url(raw_url);
        if self.hero.as_ref().is_some_and(|(u, _)| u == &hero_url) {
            return self.hero.as_ref().map(|(_, h)| h);
        }
        if self.hero_inflight.as_deref() != Some(hero_url.as_str())
            && !self.failed.contains(&hero_url)
        {
            self.hero_inflight = Some(hero_url.clone());
            self.spawn_fetch(ctx.clone(), hero_url, HERO_SIZE_PX, true);
        }
        // Fallback immediately to the already-cached thumbnail so there is zero blank flash.
        self.get_or_request(ctx, raw_url)
    }

    /// Returns the extracted dominant accent color for a track's artwork if decoded.
    pub fn accent_for(&self, raw_url: Option<&str>) -> Option<Color32> {
        let raw = raw_url?;
        if let Some(compact) = compact_artwork_url(Some(raw)) {
            if let Some(&c) = self.accents.get(&compact) {
                return Some(c);
            }
        }
        let hero = hero_artwork_url(raw);
        self.accents.get(&hero).copied()
    }

    fn spawn_fetch(&self, ctx: Context, url: String, size_px: u32, is_hero: bool) {
        let tx = self.tx.clone();
        let http = self.http.clone();
        let sem = self.sem.clone();

        self.rt.spawn(async move {
            let Ok(_permit) = sem.acquire().await else {
                let _ = tx.send(LoadedArtwork {
                    url,
                    is_hero,
                    image: None,
                    accent: None,
                });
                return;
            };
            let decoded = match http.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                    Ok(bytes) => tokio::task::spawn_blocking(move || {
                        let img = decode_and_resize_rgba_px(&bytes, size_px)?;
                        let accent = extract_accent_color(&img);
                        Some((img, accent))
                    })
                    .await
                    .ok()
                    .flatten(),
                    Err(_) => None,
                },
                _ => None,
            };
            let (image, accent) = match decoded {
                Some((img, acc)) => (Some(img), acc),
                None => (None, None),
            };
            let _ = tx.send(LoadedArtwork {
                url,
                is_hero,
                image,
                accent,
            });
            ctx.request_repaint();
        });
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.textures.len()
    }
}

fn hero_artwork_url(raw: &str) -> String {
    let trimmed = raw.trim();
    for pat in ["-large.", "-t200x200.", "-t300x300.", "-badge.", "-small.", "-tiny."] {
        if trimmed.contains(pat) {
            return trimmed.replace(pat, "-t500x500.");
        }
    }
    trimmed.to_string()
}

#[cfg(test)]
pub fn decode_and_resize_rgba(bytes: &[u8]) -> Option<ColorImage> {
    decode_and_resize_rgba_px(bytes, THUMB_SIZE_PX)
}

pub fn decode_and_resize_rgba_px(bytes: &[u8], target_px: u32) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let resized = if img.width() == target_px && img.height() == target_px {
        img.to_rgba8()
    } else {
        img.resize_to_fill(target_px, target_px, FilterType::Triangle)
            .to_rgba8()
    };
    let size = [resized.width() as usize, resized.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, resized.as_raw()))
}

/// Extracts a vibrant, dark-mode-readable ambient accent color from a decoded cover image.
/// Samples a strided grid (~1K pixels) with zero extra heap allocations.
pub fn extract_accent_color(img: &ColorImage) -> Option<Color32> {
    if img.pixels.is_empty() {
        return None;
    }
    let step = (img.pixels.len() / 1024).max(1);
    let mut sum_r = 0.0f32;
    let mut sum_g = 0.0f32;
    let mut sum_b = 0.0f32;
    let mut weight_total = 0.0f32;

    for px in img.pixels.iter().step_by(step) {
        if px.a() < 128 {
            continue;
        }
        let r = px.r() as f32 / 255.0;
        let g = px.g() as f32 / 255.0;
        let b = px.b() as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let chroma = max - min;
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;

        // Ignore near-black, near-white, and dull grey pixels so ambient glows stay vivid.
        if luma < 0.08 || luma > 0.92 || chroma < 0.14 {
            continue;
        }
        let sat = chroma / max.max(0.001);
        let mid_luma = 1.0 - (luma - 0.52).abs() * 1.6;
        let w = sat * sat * mid_luma.max(0.15);
        sum_r += r * w;
        sum_g += g * w;
        sum_b += b * w;
        weight_total += w;
    }

    if weight_total < 0.5 {
        return None;
    }

    let mut r = sum_r / weight_total;
    let mut g = sum_g / weight_total;
    let mut b = sum_b / weight_total;

    // Lift brightness gently if the average ended up too dark for an ambient glow.
    let max_c = r.max(g).max(b);
    if max_c > 0.01 && max_c < 0.72 {
        let boost = 0.78 / max_c;
        r = (r * boost).min(1.0);
        g = (g * boost).min(1.0);
        b = (b * boost).min(1.0);
    }

    Some(Color32::from_rgb(
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    #[test]
    fn decode_and_resize_produces_128x128_rgba_image() {
        let src: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(300, 300, Rgba([255, 85, 0, 255]));
        let mut encoded = std::io::Cursor::new(Vec::new());
        src.write_to(&mut encoded, image::ImageFormat::Png).unwrap();

        let color = decode_and_resize_rgba(encoded.get_ref()).expect("must decode PNG");
        assert_eq!(color.size, [128, 128]);
        assert_eq!(color.pixels.len(), 128 * 128);
    }

    #[test]
    fn extract_accent_picks_vibrant_color() {
        let img = ColorImage::new([32, 32], vec![Color32::from_rgb(48, 130, 246); 32 * 32]);
        let accent = extract_accent_color(&img).expect("vibrant blue cover yields accent");
        assert!(accent.b() > accent.r() && accent.b() >= 180);

        let gray = ColorImage::new([32, 32], vec![Color32::from_rgb(40, 40, 40); 32 * 32]);
        assert!(
            extract_accent_color(&gray).is_none(),
            "flat monochrome cover should fall back to default accent"
        );
    }

    #[test]
    fn lru_eviction_caps_entries_strictly() {
        let mut cache: lru::LruCache<String, usize> =
            lru::LruCache::new(NonZeroUsize::new(ARTWORK_LRU_CAPACITY).unwrap());
        for i in 0..64 {
            cache.put(format!("url-{i}"), i);
        }
        assert_eq!(cache.len(), ARTWORK_LRU_CAPACITY);
        assert!(cache.get("url-0").is_none());
        assert!(cache.get("url-63").is_some());
    }
}
