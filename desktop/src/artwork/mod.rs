use std::collections::HashSet;
use std::num::NonZeroUsize;
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::imageops::FilterType;
use tokio::sync::Semaphore;

use crate::api::catalog::compact_artwork_url;

pub const ARTWORK_LRU_CAPACITY: usize = 48;
const THUMB_SIZE_PX: u32 = 128;
const MAX_CONCURRENT_DOWNLOADS: usize = 4;
const MAX_FAILED_CACHE: usize = 128;

struct LoadedArtwork {
    url: String,
    image: Option<ColorImage>,
}

/// Asynchronous cover-art loader backed by a strict 48-entry LRU GPU/RAM texture cache.
/// 48 textures at 128x128 RGBA take ~3.0 MB total, keeping memory strictly bounded.
pub struct ArtworkCache {
    textures: lru::LruCache<String, TextureHandle>,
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
            self.inflight.remove(&item.url);
            if let Some(color_img) = item.image {
                let handle = ctx.load_texture(&item.url, color_img, TextureOptions::LINEAR);
                self.textures.put(item.url, handle);
            } else {
                if self.failed.len() >= MAX_FAILED_CACHE {
                    self.failed.clear();
                }
                self.failed.insert(item.url);
            }
        }
    }

    /// Returns a cached texture handle (promoting it in the LRU) or schedules async download.
    pub fn get_or_request(&mut self, ctx: &Context, raw_url: &str) -> Option<&TextureHandle> {
        let url = compact_artwork_url(Some(raw_url))?;
        if self.textures.contains(&url) {
            return self.textures.get(&url);
        }
        if self.failed.contains(&url) || self.inflight.contains(&url) {
            return None;
        }

        self.inflight.insert(url.clone());
        let tx = self.tx.clone();
        let http = self.http.clone();
        let sem = self.sem.clone();
        let ctx_clone = ctx.clone();

        self.rt.spawn(async move {
            let Ok(_permit) = sem.acquire().await else {
                let _ = tx.send(LoadedArtwork { url, image: None });
                return;
            };
            let decoded = match http.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                    Ok(bytes) => tokio::task::spawn_blocking(move || decode_and_resize_rgba(&bytes))
                        .await
                        .ok()
                        .flatten(),
                    Err(_) => None,
                },
                _ => None,
            };
            let _ = tx.send(LoadedArtwork {
                url,
                image: decoded,
            });
            ctx_clone.request_repaint();
        });

        None
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.textures.len()
    }
}

pub fn decode_and_resize_rgba(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let resized = if img.width() == THUMB_SIZE_PX && img.height() == THUMB_SIZE_PX {
        img.to_rgba8()
    } else {
        img.resize_to_fill(THUMB_SIZE_PX, THUMB_SIZE_PX, FilterType::Triangle)
            .to_rgba8()
    };
    let size = [resized.width() as usize, resized.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, resized.as_raw()))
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
