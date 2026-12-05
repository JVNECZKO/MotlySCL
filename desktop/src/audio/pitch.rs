//! Pure-Rust lock-free Hann-windowed Overlap-Add (OLA) time-stretcher so playback
//! **Speed** (tempo) and **Pitch** (semitones) can be adjusted completely independently.
//!
//! Architecture:
//! - `rodio::Player::set_speed(pitch_ratio)` shifts pitch by `2^(semitones / 12)`.
//! - `TimePitchSource` applies OLA time-stretching by `stretch = speed / pitch_ratio`,
//!   so net tempo is `pitch_ratio * (speed / pitch_ratio) = speed` while pitch stays at
//!   `pitch_ratio`.
//! - When `|stretch - 1.0| < 0.005`, runs in zero-overhead direct passthrough mode.

use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::num::NonZero;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rodio::source::SeekError;
use rodio::Source;

/// Lock-free atomic speed & pitch parameters shared between UI and audio output threads.
pub struct TimePitchParams {
    speed_bits: AtomicU32,
    pitch_semitones_bits: AtomicU32,
}

impl Default for TimePitchParams {
    fn default() -> Self {
        Self {
            speed_bits: AtomicU32::new(1.0f32.to_bits()),
            pitch_semitones_bits: AtomicU32::new(0.0f32.to_bits()),
        }
    }
}

impl TimePitchParams {
    pub fn set_speed(&self, speed: f32) {
        let clamped = if speed.is_finite() {
            speed.clamp(0.5, 2.0)
        } else {
            1.0
        };
        self.speed_bits.store(clamped.to_bits(), Ordering::Relaxed);
    }

    pub fn set_pitch_semitones(&self, semitones: f32) {
        let clamped = if semitones.is_finite() {
            semitones.clamp(-12.0, 12.0)
        } else {
            0.0
        };
        self.pitch_semitones_bits
            .store(clamped.to_bits(), Ordering::Relaxed);
    }

    pub fn speed(&self) -> f32 {
        f32::from_bits(self.speed_bits.load(Ordering::Relaxed)).clamp(0.5, 2.0)
    }

    pub fn pitch_semitones(&self) -> f32 {
        f32::from_bits(self.pitch_semitones_bits.load(Ordering::Relaxed)).clamp(-12.0, 12.0)
    }

    /// Frequency multiplier `2^(semitones / 12)` applied to `rodio::Player::set_speed`.
    pub fn pitch_ratio(&self) -> f32 {
        2.0_f32.powf(self.pitch_semitones() / 12.0)
    }

    /// Time-stretch factor needed inside `TimePitchSource` so net tempo equals `speed()`.
    pub fn stretch_ratio(&self) -> f32 {
        (self.speed() / self.pitch_ratio()).clamp(0.25, 4.0)
    }
}

/// Real-time Hann-windowed OLA time-stretcher wrapping any `rodio::Source`.
pub struct TimePitchSource<S: Source> {
    inner: S,
    params: Arc<TimePitchParams>,
    channels: usize,
    sample_rate: u32,
    win_frames: usize,
    hop_out: usize,
    window: Vec<f32>,
    in_buf: VecDeque<f32>,
    overlap: Vec<f32>,
    has_overlap_tail: bool,
    out_buf: VecDeque<f32>,
    in_eof: bool,
    frac_accum: f32,
}

impl<S: Source> TimePitchSource<S> {
    pub fn new(inner: S, params: Arc<TimePitchParams>) -> Self {
        let channels = inner.channels().get() as usize;
        let sample_rate = inner.sample_rate().get();
        // ~40ms Hann window, even frame count so hop_out = win_frames / 2 sums to exact 1.0
        let win_frames = (((sample_rate as usize) * 40 / 1000).clamp(512, 4096)) & !1;
        let hop_out = win_frames / 2;
        let window: Vec<f32> = (0..win_frames)
            .map(|i| 0.5 * (1.0 - (TAU * i as f32 / win_frames as f32).cos()))
            .collect();
        let overlap = vec![0.0f32; hop_out * channels];

        Self {
            inner,
            params,
            channels,
            sample_rate,
            win_frames,
            hop_out,
            window,
            in_buf: VecDeque::with_capacity(win_frames * channels * 2),
            overlap,
            has_overlap_tail: false,
            out_buf: VecDeque::with_capacity(hop_out * channels * 2),
            in_eof: false,
            frac_accum: 0.0,
        }
    }

    fn fill_input(&mut self, needed_samples: usize) {
        while !self.in_eof && self.in_buf.len() < needed_samples {
            match self.inner.next() {
                Some(s) => self.in_buf.push_back(s),
                None => self.in_eof = true,
            }
        }
    }

    fn produce_grain(&mut self, stretch: f32) -> bool {
        let ch = self.channels;
        let win_samples = self.win_frames * ch;

        self.fill_input(win_samples);
        if self.in_buf.is_empty() {
            if self.has_overlap_tail {
                self.out_buf.extend(self.overlap.iter().copied());
                self.overlap.fill(0.0);
                self.has_overlap_tail = false;
                return !self.out_buf.is_empty();
            }
            return false;
        }

        let avail_frames = self.in_buf.len() / ch;
        if avail_frames < self.hop_out && self.in_eof {
            // Drain any overlap tail first, blended cleanly with remaining input samples,
            // then flush any excess tail samples beyond the overlap window.
            let mut i = 0;
            while let Some(s) = self.in_buf.pop_front() {
                let tail = if self.has_overlap_tail && i < self.overlap.len() {
                    self.overlap[i]
                } else {
                    0.0
                };
                self.out_buf.push_back((s + tail).clamp(-1.0, 1.0));
                i += 1;
            }
            if self.has_overlap_tail && i < self.overlap.len() {
                self.out_buf.extend(self.overlap[i..].iter().copied());
            }
            self.overlap.fill(0.0);
            self.has_overlap_tail = false;
            return !self.out_buf.is_empty();
        }

        // First half of grain overlaps with previous grain's second half -> emit immediately
        for f in 0..self.hop_out {
            let w = self.window[f];
            for c in 0..ch {
                let idx = f * ch + c;
                let sample = self.in_buf.get(idx).copied().unwrap_or(0.0);
                let out = (self.overlap[idx] + sample * w).clamp(-1.0, 1.0);
                self.out_buf.push_back(out);
            }
        }

        // Second half of grain saved into overlap buffer for next grain
        for f in 0..self.hop_out {
            let src_f = f + self.hop_out;
            let w = self.window[src_f];
            for c in 0..ch {
                let src_idx = src_f * ch + c;
                let dst_idx = f * ch + c;
                let sample = self.in_buf.get(src_idx).copied().unwrap_or(0.0);
                self.overlap[dst_idx] = sample * w;
            }
        }
        self.has_overlap_tail = true;

        // Advance input by `hop_in = hop_out * stretch` frames (with fractional accumulator)
        let exact_hop = self.hop_out as f32 * stretch + self.frac_accum;
        let hop_in_frames = exact_hop.floor().max(1.0) as usize;
        self.frac_accum = (exact_hop - hop_in_frames as f32).clamp(0.0, 1.0);

        let drop_samples = (hop_in_frames * ch).min(self.in_buf.len());
        self.in_buf.drain(..drop_samples);
        // When `stretch > 2.0` (e.g., 2.0x speed at -12 st), `hop_in_frames` exceeds `win_frames`;
        // discard the extra input samples directly so high stretch ratios stay tempo-accurate.
        let mut remaining_skip = hop_in_frames * ch - drop_samples;
        while remaining_skip > 0 && !self.in_eof {
            if self.inner.next().is_some() {
                remaining_skip -= 1;
            } else {
                self.in_eof = true;
            }
        }
        true
    }
}

impl<S: Source> Iterator for TimePitchSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if let Some(s) = self.out_buf.pop_front() {
            return Some(s);
        }

        let stretch = self.params.stretch_ratio();
        // Zero-overhead passthrough when stretch is ~1.0 (e.g. default 1.0x speed, 0 st pitch)
        if (stretch - 1.0).abs() < 0.005 {
            self.overlap.fill(0.0);
            self.has_overlap_tail = false;
            self.frac_accum = 0.0;
            if let Some(s) = self.in_buf.pop_front() {
                return Some(s);
            }
            if self.in_eof {
                return None;
            }
            let s = self.inner.next();
            if s.is_none() {
                self.in_eof = true;
            }
            return s;
        }

        if self.produce_grain(stretch) {
            self.out_buf.pop_front()
        } else {
            None
        }
    }
}

impl<S: Source> Source for TimePitchSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> NonZero<u16> {
        self.inner.channels()
    }

    fn sample_rate(&self) -> NonZero<u32> {
        NonZero::new(self.sample_rate).unwrap_or_else(|| self.inner.sample_rate())
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.in_buf.clear();
        self.out_buf.clear();
        self.overlap.fill(0.0);
        self.has_overlap_tail = false;
        self.in_eof = false;
        self.frac_accum = 0.0;
        self.inner.try_seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;
    use rodio::math::nz;

    #[test]
    fn stretch_ratio_above_2x_maintains_accurate_total_duration_scale() {
        let params = Arc::new(TimePitchParams::default());
        params.set_speed(2.0);
        params.set_pitch_semitones(-12.0); // pitch_ratio = 0.5 -> stretch_ratio = 4.0
        assert!((params.stretch_ratio() - 4.0).abs() < 0.001);

        let sr = 48_000u32;
        let samples = vec![0.25f32; sr as usize * 2 * 4]; // 4s stereo
        let src = TimePitchSource::new(SamplesBuffer::new(nz!(2), nz!(48000), samples), params);
        let out_samples = src.count();
        let out_secs = out_samples as f64 / (sr as f64 * 2.0);
        assert!(
            (out_secs - 1.0).abs() < 0.15,
            "4s input at 4x stretch must emit ~1.0s output, got {out_secs:.3}s"
        );
    }

    #[test]
    fn passthrough_preserves_exact_samples() {
        let params = Arc::new(TimePitchParams::default());
        let data: Vec<f32> = (0..256).map(|i| (i as f32 - 128.0) / 128.0).collect();
        let src = TimePitchSource::new(
            SamplesBuffer::new(nz!(2), nz!(44100), data.clone()),
            params,
        );
        let out: Vec<f32> = src.collect();
        assert_eq!(out, data);
    }

    #[test]
    fn eof_drains_remaining_overlap_tail_cleanly() {
        let params = Arc::new(TimePitchParams::default());
        params.set_speed(1.5);
        // Exact multiple of hop_out so EOF hits with `in_buf.is_empty()` and pending overlap tail
        let sr = 48_000u32;
        let data = vec![0.4f32; sr as usize * 2]; // 1s stereo
        let src = TimePitchSource::new(SamplesBuffer::new(nz!(2), nz!(48000), data), params);
        let win_tail_expected = src.hop_out * 2;
        let out: Vec<f32> = src.collect();
        assert!(out.len() > win_tail_expected);
        // Last emitted tail sample should decay smoothly near 0, not stay stuck at 0.4 cut off
        assert!(out.last().copied().unwrap().abs() < 0.1);
    }
}
