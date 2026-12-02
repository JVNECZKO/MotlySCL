use std::collections::{HashMap, HashSet};
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender};
use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use image::imageops::FilterType;
use tokio::sync::Semaphore;

use crate::api::catalog::compact_artwork_url;

pub const ARTWORK_LRU_CAPACITY: usize = 48;
pub const BG_ART_SIZE: usize = 64;
const THUMB_SIZE_PX: u32 = 128;
const HERO_SIZE_PX: u32 = 384;
const MAX_CONCURRENT_DOWNLOADS: usize = 4;
const MAX_FAILED_CACHE: usize = 128;

/// Tiny `64×64` Gaussian-blurred RGBA cover texture (16 KB) fed to the GPU Kawarp backdrop shader.
#[derive(Clone)]
pub struct BgArt {
    pub rgba: Vec<u8>,
}

impl BgArt {
    /// Moody deep obsidian-amber fallback backdrop used before any track cover loads.
    pub fn idle() -> Self {
        let n = BG_ART_SIZE;
        let mut rgba = vec![0u8; n * n * 4];
        for y in 0..n {
            for x in 0..n {
                let u = x as f32 / (n - 1) as f32;
                let v = y as f32 / (n - 1) as f32;
                let d1 = ((u - 0.25).powi(2) + (v - 0.22).powi(2)).sqrt();
                let d2 = ((u - 0.80).powi(2) + (v - 0.78).powi(2)).sqrt();
                let g1 = (1.0 - (d1 / 0.85).min(1.0)).powi(2);
                let g2 = (1.0 - (d2 / 0.90).min(1.0)).powi(2);
                let r = (18.0 + g1 * 125.0 + g2 * 42.0).clamp(0.0, 255.0) as u8;
                let g = (16.0 + g1 * 52.0 + g2 * 24.0).clamp(0.0, 255.0) as u8;
                let b = (24.0 + g1 * 26.0 + g2 * 64.0).clamp(0.0, 255.0) as u8;
                let i = (y * n + x) * 4;
                rgba[i] = r;
                rgba[i + 1] = g;
                rgba[i + 2] = b;
                rgba[i + 3] = 255;
            }
        }
        Self { rgba }
    }
}

struct LoadedArtwork {
    url: String,
    is_hero: bool,
    image: Option<ColorImage>,
    accent: Option<Color32>,
    bg_art: Option<BgArt>,
}

/// Asynchronous cover-art loader backed by a strict 48-entry LRU GPU/RAM texture cache
/// (`128×128` RGBA ≈ 3.0 MB total) plus at most 1 active `384×384` hero texture (≈ 0.56 MB)
/// and tiny `64×64` blurred covers (16 KB each) for the GPU Kawarp backdrop shader.
pub struct ArtworkCache {
    textures: lru::LruCache<String, TextureHandle>,
    accents: HashMap<String, Color32>,
    bg_arts: HashMap<String, BgArt>,
    hero: Option<(String, TextureHandle)>,
    hero_inflight: Option<String>,
    inflight: HashSet<String>,
    failed: HashSet<String>,
    tx: Sender<LoadedArtwork>,
    rx: Receiver<LoadedArtwork>,
    http: reqwest::Client,
    sem: Arc<Semaphore>,
    rt: tokio::runtime::Handle,
    window_hidden: Arc<AtomicBool>,
}

impl ArtworkCache {
    pub fn new(rt: tokio::runtime::Handle, window_hidden: Arc<AtomicBool>) -> Self {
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
            bg_arts: HashMap::new(),
            hero: None,
            hero_inflight: None,
            inflight: HashSet::new(),
            failed: HashSet::new(),
            tx,
            rx,
            http,
            sem: Arc::new(Semaphore::new(MAX_CONCURRENT_DOWNLOADS)),
            rt,
            window_hidden,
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
                    self.accents.insert(item.url.clone(), accent);
                }
                if let Some(bg) = item.bg_art {
                    self.bg_arts.insert(item.url, bg);
                }
                continue;
            }

            self.inflight.remove(&item.url);
            if let Some(color_img) = item.image {
                let handle = ctx.load_texture(&item.url, color_img, TextureOptions::LINEAR);
                if let Some((evicted_url, _)) = self.textures.push(item.url.clone(), handle) {
                    if evicted_url != item.url {
                        self.accents.remove(&evicted_url);
                        self.bg_arts.remove(&evicted_url);
                    }
                }
                if let Some(accent) = item.accent {
                    self.accents.insert(item.url.clone(), accent);
                }
                if let Some(bg) = item.bg_art {
                    self.bg_arts.insert(item.url, bg);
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

    /// Returns a crisp `384×384` texture for the active Now Playing track (replacing any previous hero).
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

    /// Returns the `64×64` blurred cover art for the Kawarp backdrop shader if decoded.
    pub fn bg_art_for(&self, raw_url: Option<&str>) -> Option<&BgArt> {
        let raw = raw_url?;
        if let Some(compact) = compact_artwork_url(Some(raw)) {
            if let Some(bg) = self.bg_arts.get(&compact) {
                return Some(bg);
            }
        }
        let hero = hero_artwork_url(raw);
        self.bg_arts.get(&hero)
    }

    fn spawn_fetch(&self, ctx: Context, url: String, size_px: u32, is_hero: bool) {
        let tx = self.tx.clone();
        let http = self.http.clone();
        let sem = self.sem.clone();
        let hidden = self.window_hidden.clone();

        self.rt.spawn(async move {
            let Ok(_permit) = sem.acquire().await else {
                let _ = tx.send(LoadedArtwork {
                    url,
                    is_hero,
                    image: None,
                    accent: None,
                    bg_art: None,
                });
                return;
            };
            let decoded = match http.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                    Ok(bytes) => tokio::task::spawn_blocking(move || {
                        let dyn_img = image::load_from_memory(&bytes).ok()?;
                        let resized = if dyn_img.width() == size_px && dyn_img.height() == size_px {
                            dyn_img.to_rgba8()
                        } else {
                            dyn_img
                                .resize_to_fill(size_px, size_px, FilterType::Triangle)
                                .to_rgba8()
                        };
                        let size = [resized.width() as usize, resized.height() as usize];
                        let color = ColorImage::from_rgba_unmultiplied(size, resized.as_raw());
                        let accent = extract_accent_color(&color);
                        let bg_art = build_blurred_bg_art(&dyn_img);
                        Some((color, accent, bg_art))
                    })
                    .await
                    .ok()
                    .flatten(),
                    Err(_) => None,
                },
                _ => None,
            };
            let (image, accent, bg_art) = match decoded {
                Some((img, acc, bg)) => (Some(img), acc, Some(bg)),
                None => (None, None, None),
            };
            let _ = tx.send(LoadedArtwork {
                url,
                is_hero,
                image,
                accent,
                bg_art,
            });
            if !hidden.load(Ordering::Acquire) {
                ctx.request_repaint();
            }
        });
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.textures.len()
    }

    /// Injects a synthetic high-resolution demo cover directly into the GPU cache for
    /// offline screenshot verification (`--features demo-capture` only; never in release `.exe`).
    #[cfg(feature = "demo-capture")]
    pub fn insert_demo_cover(
        &mut self,
        ctx: &Context,
        raw_url: &str,
        color_img: ColorImage,
        hero_img: Option<ColorImage>,
        bg_art: BgArt,
        accent: Color32,
    ) {
        if let Some(compact) = compact_artwork_url(Some(raw_url)) {
            let handle = ctx.load_texture(&compact, color_img, TextureOptions::LINEAR);
            self.textures.put(compact.clone(), handle);
            self.accents.insert(compact.clone(), accent);
            self.bg_arts.insert(compact, bg_art.clone());
        }
        if let Some(hero) = hero_img {
            let hero_url = hero_artwork_url(raw_url);
            let handle = ctx.load_texture(format!("hero:{hero_url}"), hero, TextureOptions::LINEAR);
            self.hero = Some((hero_url.clone(), handle));
            self.accents.insert(hero_url.clone(), accent);
            self.bg_arts.insert(hero_url, bg_art);
        }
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

/// Downsamples a cover to `64×64` and applies a 3-pass separable box blur (≈ Gaussian σ=7)
/// for ultra-smooth, banding-free Kawarp shader sampling at negligible memory cost (16 KB).
fn build_blurred_bg_art(img: &image::DynamicImage) -> BgArt {
    let n = BG_ART_SIZE;
    let small = img
        .resize_to_fill(n as u32, n as u32, FilterType::Triangle)
        .to_rgba8();
    let mut buf = small.into_raw();
    let mut tmp = vec![0u8; buf.len()];

    for _ in 0..3 {
        box_blur_h(&buf, &mut tmp, n, 4);
        box_blur_v(&tmp, &mut buf, n, 4);
    }

    BgArt { rgba: buf }
}

fn box_blur_h(src: &[u8], dst: &mut [u8], n: usize, r: usize) {
    let diam = (2 * r + 1) as u32;
    for y in 0..n {
        let row = y * n;
        for x in 0..n {
            let (mut sr, mut sg, mut sb) = (0u32, 0u32, 0u32);
            for dx in -(r as isize)..=(r as isize) {
                let sx = (x as isize + dx).clamp(0, (n - 1) as isize) as usize;
                let i = (row + sx) * 4;
                sr += src[i] as u32;
                sg += src[i + 1] as u32;
                sb += src[i + 2] as u32;
            }
            let o = (row + x) * 4;
            dst[o] = (sr / diam) as u8;
            dst[o + 1] = (sg / diam) as u8;
            dst[o + 2] = (sb / diam) as u8;
            dst[o + 3] = 255;
        }
    }
}

fn box_blur_v(src: &[u8], dst: &mut [u8], n: usize, r: usize) {
    let diam = (2 * r + 1) as u32;
    for x in 0..n {
        for y in 0..n {
            let (mut sr, mut sg, mut sb) = (0u32, 0u32, 0u32);
            for dy in -(r as isize)..=(r as isize) {
                let sy = (y as isize + dy).clamp(0, (n - 1) as isize) as usize;
                let i = (sy * n + x) * 4;
                sr += src[i] as u32;
                sg += src[i + 1] as u32;
                sb += src[i + 2] as u32;
            }
            let o = (y * n + x) * 4;
            dst[o] = (sr / diam) as u8;
            dst[o + 1] = (sg / diam) as u8;
            dst[o + 2] = (sb / diam) as u8;
            dst[o + 3] = 255;
        }
    }
}

#[cfg(test)]
pub fn decode_and_resize_rgba(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let resized = img
        .resize_to_fill(THUMB_SIZE_PX, THUMB_SIZE_PX, FilterType::Triangle)
        .to_rgba8();
    let size = [resized.width() as usize, resized.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, resized.as_raw()))
}

/// Extracts a vibrant, dark-mode-readable ambient accent color from a decoded cover image.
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
        assert!(extract_accent_color(&gray).is_none());
    }

    #[test]
    fn bg_art_idle_has_exact_rgba_dimensions() {
        let idle = BgArt::idle();
        assert_eq!(idle.rgba.len(), BG_ART_SIZE * BG_ART_SIZE * 4);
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
