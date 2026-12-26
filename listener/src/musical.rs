//! Extracts expressive musical signals: bass wobble rate & depth, harmonic colour / key,
//! chord change, melody pitch contour, vocal presence, stereo width, and spectral brightness.

use crate::levels::Levels;
use crate::spectrum::{BandFrame, FRAMES_PER_SECOND, LOW, SUB};
use std::collections::VecDeque;

const WOBBLE_WINDOW: usize = 128;

/// Krumhansl-Schmuckler major & minor key profiles (zero-mean normalized).
const MAJOR_PROFILE: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR_PROFILE: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

#[derive(Clone, Copy, Default)]
pub struct MusicalState {
    /// Bass modulation / wobble intensity, 0 to 1.
    pub wobble: f32,
    /// Dominant bass wobble / growl LFO frequency in Hz (0 when not wobbling).
    pub wobble_rate: f32,
    /// Circle-of-fifths harmonic colour, 0 to 1.
    pub tonal_hue: f32,
    /// Estimated key pitch class (0=C .. 11=B).
    pub key: u8,
    /// True if minor key fits better than major.
    pub minor: bool,
    /// Harmonic / chord change novelty, 0 to 1.
    pub chord_change: f32,
    /// Melodic pitch contour (220-2460 Hz normalized), 0 to 1.
    pub pitch: f32,
    /// Vocal presence estimate, 0 to 1.
    pub vocal: f32,
    /// Stereo width (side vs mid energy), 0 (mono) to 1 (wide).
    pub width: f32,
    /// Spectral brightness (normalized log centroid), 0 to 1.
    pub brightness: f32,
}

pub struct Musical {
    bass_env: VecDeque<f32>,
    bass_mean: f32,
    chroma_fast: [f32; 12],
    chroma_med: [f32; 12],
    chroma_slow: [f32; 12],
    hue_x: f32,
    hue_y: f32,
    vocal_hist: VecDeque<f32>,
    frame: usize,
    pub state: MusicalState,
}

impl Musical {
    pub fn new() -> Self {
        Self {
            bass_env: VecDeque::with_capacity(WOBBLE_WINDOW + 2),
            bass_mean: 20.0,
            chroma_fast: [1.0 / 12.0; 12],
            chroma_med: [1.0 / 12.0; 12],
            chroma_slow: [1.0 / 12.0; 12],
            hue_x: 1.0,
            hue_y: 0.0,
            vocal_hist: VecDeque::with_capacity(64),
            frame: 0,
            state: MusicalState { pitch: 0.5, ..MusicalState::default() },
        }
    }

    pub fn push(&mut self, frame: &BandFrame, levels: &Levels, music: bool) -> MusicalState {
        self.frame += 1;
        if !music {
            self.state.wobble *= 0.94;
            self.state.vocal *= 0.94;
            self.state.chord_change *= 0.90;
            self.state.width *= 0.95;
            return self.state;
        }

        // 1. Stereo width & brightness (fast smoothers, ~120 ms).
        self.state.width += (frame.stereo_width - self.state.width) * 0.08;
        self.state.brightness += (frame.centroid - self.state.brightness) * 0.08;

        // 2. Bass wobble / growl tracker (autocorrelation of low+sub dB modulation envelope).
        let bass_db = (0.35 * levels.of_frame(frame, SUB) + 0.65 * levels.of_frame(frame, LOW)).max(0.0);
        self.bass_mean += (bass_db - self.bass_mean) * 0.02;
        let mod_val = bass_db - self.bass_mean;
        self.bass_env.push_back(mod_val);
        if self.bass_env.len() > WOBBLE_WINDOW {
            self.bass_env.pop_front();
        }
        if self.frame % 10 == 0 && self.bass_env.len() >= 96 {
            let bass_active = ((self.bass_mean - 24.0) / 14.0).clamp(0.0, 1.0);
            if bass_active > 0.15 {
                let (rate, depth) = estimate_wobble(&self.bass_env);
                let target_wob = (depth * bass_active).clamp(0.0, 1.0);
                self.state.wobble += (target_wob - self.state.wobble) * 0.25;
                if target_wob > 0.18 {
                    self.state.wobble_rate = if self.state.wobble_rate < 0.5 {
                        rate
                    } else {
                        self.state.wobble_rate + (rate - self.state.wobble_rate) * 0.30
                    };
                } else {
                    self.state.wobble_rate *= 0.88;
                }
            } else {
                self.state.wobble *= 0.85;
                self.state.wobble_rate *= 0.85;
            }
        }

        // 3. Chroma, key, circle-of-fifths tonal hue, and chord-change novelty.
        let chroma_sum: f32 = frame.chroma.iter().sum();
        let tonal_gate = (1.0 - frame.flatness_high * 1.2).clamp(0.0, 1.0);
        if chroma_sum > 0.5 && tonal_gate > 0.1 {
            let af = 0.09 * tonal_gate;
            let am = 0.012 * tonal_gate;
            let as_ = 0.0025 * tonal_gate;
            for i in 0..12 {
                self.chroma_fast[i] += (frame.chroma[i] - self.chroma_fast[i]) * af;
                self.chroma_med[i] += (frame.chroma[i] - self.chroma_med[i]) * am;
                self.chroma_slow[i] += (frame.chroma[i] - self.chroma_slow[i]) * as_;
            }
            // Circle-of-fifths vector average for smooth, musically coherent colour wheel.
            let (mut vx, mut vy) = (0.0f32, 0.0f32);
            for pc in 0..12 {
                let fifth_pos = ((pc * 7) % 12) as f32;
                let angle = fifth_pos * (std::f32::consts::TAU / 12.0);
                let w = self.chroma_fast[pc];
                vx += w * angle.cos();
                vy += w * angle.sin();
            }
            self.hue_x += (vx - self.hue_x) * 0.05;
            self.hue_y += (vy - self.hue_y) * 0.05;
            if self.hue_x * self.hue_x + self.hue_y * self.hue_y > 1e-6 {
                let angle = self.hue_y.atan2(self.hue_x).rem_euclid(std::f32::consts::TAU);
                self.state.tonal_hue = angle / std::f32::consts::TAU;
            }
            // Chord-change novelty: L1 distance between fast (~120 ms) and medium (~1.5 s) chroma.
            let diff: f32 = (0..12).map(|i| (self.chroma_fast[i] - self.chroma_med[i]).abs()).sum();
            let raw_cc = ((diff - 0.14) / 0.55).clamp(0.0, 1.0) * tonal_gate;
            self.state.chord_change += (raw_cc - self.state.chord_change) * 0.15;

            if self.frame % 25 == 0 {
                let (key, minor) = estimate_key(&self.chroma_slow);
                self.state.key = key;
                self.state.minor = minor;
            }
        } else {
            self.state.chord_change *= 0.92;
        }

        // 4. Melody pitch contour (confidence-weighted smoothing).
        if frame.pitch_conf > 0.12 {
            let alpha = (0.14 * frame.pitch_conf).clamp(0.02, 0.18);
            self.state.pitch += (frame.pitch - self.state.pitch) * alpha;
        } else {
            self.state.pitch += (0.5 - self.state.pitch) * 0.002;
        }

        // 5. Vocal presence: tonal formant energy + syllabic modulation (distinguishes vocals from static pads).
        self.vocal_hist.push_back(frame.vocal_raw);
        if self.vocal_hist.len() > 60 {
            self.vocal_hist.pop_front();
        }
        let v_mean = self.vocal_hist.iter().sum::<f32>() / self.vocal_hist.len().max(1) as f32;
        let v_var = self.vocal_hist.iter().map(|&x| (x - v_mean) * (x - v_mean)).sum::<f32>()
            / self.vocal_hist.len().max(1) as f32;
        let syllabic = (v_var.sqrt() * 4.5).clamp(0.0, 1.0);
        // Strong sustained formant tonality OR syllabic formant modulation indicates vocal/lead presence.
        let target_vocal = (frame.vocal_raw * (0.55 + 0.65 * syllabic)).clamp(0.0, 1.0);
        let v_alpha = if target_vocal > self.state.vocal { 0.05 } else { 0.025 };
        self.state.vocal += (target_vocal - self.state.vocal) * v_alpha;

        self.state
    }
}

/// Estimates dominant bass LFO/wobble rate (Hz) and modulation depth (0..1) via autocorrelation.
fn estimate_wobble(env: &VecDeque<f32>) -> (f32, f32) {
    let n = env.len();
    let mean = env.iter().sum::<f32>() / n as f32;
    let mut x = [0.0f32; WOBBLE_WINDOW];
    let mut e0 = 0.0f32;
    for (i, &v) in env.iter().enumerate() {
        let d = v - mean;
        x[i] = d;
        e0 += d * d;
    }
    let rms_db = (e0 / n as f32).sqrt();
    if rms_db < 0.8 || e0 < 1e-4 {
        return (0.0, 0.0);
    }
    // Search lags 6..64 frames (1.56 Hz .. 16.6 Hz at 100 Hz frame rate).
    let max_lag = 64.min(n / 2);
    let mut acf = [0.0f32; 66];
    let mut max_r = 0.0f32;
    let var = e0 / n as f32;
    for lag in 5..=max_lag + 1 {
        if lag >= n {
            break;
        }
        let mut num = 0.0f32;
        let len = n - lag;
        for i in 0..len {
            num += x[i] * x[i + lag];
        }
        let r = (num / len as f32) / var;
        acf[lag] = r;
        if lag >= 6 && lag <= max_lag && r > max_r {
            max_r = r;
        }
    }
    if max_r < 0.25 {
        return (0.0, 0.0);
    }
    // Pick the FIRST local maximum >= 85% of global max so periodic LFOs return their fundamental rate
    // (e.g. 8.7 Hz instead of 2.9 Hz = 1/3 sub-harmonic).
    let mut best_lag = 0usize;
    for lag in 6..=max_lag {
        if acf[lag] >= max_r * 0.85 && acf[lag] >= acf[lag - 1] && acf[lag] >= acf[lag + 1] {
            best_lag = lag;
            break;
        }
    }
    if best_lag == 0 {
        return (0.0, 0.0);
    }
    // Parabolic interpolation for fractional lag accuracy.
    let y0 = acf[best_lag - 1];
    let y1 = acf[best_lag];
    let y2 = acf[best_lag + 1];
    let denom = y0 - 2.0 * y1 + y2;
    let frac = if denom.abs() > 1e-6 {
        (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    let rate_hz = FRAMES_PER_SECOND / (best_lag as f32 + frac);
    let amp_norm = ((rms_db - 0.6) / 3.8).clamp(0.0, 1.0);
    let depth = (((acf[best_lag] - 0.22) / 0.62).clamp(0.0, 1.0) * amp_norm).clamp(0.0, 1.0);
    (rate_hz, depth)
}

fn estimate_key(chroma: &[f32; 12]) -> (u8, bool) {
    let mean = chroma.iter().sum::<f32>() / 12.0;
    let c: [f32; 12] = std::array::from_fn(|i| chroma[i] - mean);
    let mut best_score = f32::NEG_INFINITY;
    let mut best_key = 0u8;
    let mut best_minor = false;
    for shift in 0..12 {
        let (mut maj, mut min) = (0.0f32, 0.0f32);
        for i in 0..12 {
            let v = c[(i + shift) % 12];
            maj += v * MAJOR_PROFILE[i];
            min += v * MINOR_PROFILE[i];
        }
        if maj > best_score {
            best_score = maj;
            best_key = shift as u8;
            best_minor = false;
        }
        if min > best_score {
            best_score = min;
            best_key = shift as u8;
            best_minor = true;
        }
    }
    (best_key, best_minor)
}
