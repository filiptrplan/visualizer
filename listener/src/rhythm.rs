//! Finds the tempo and the drum hits while the music plays.

use crate::spectrum::{BandFrame, AIR, BANDS, FRAMES_PER_SECOND, HIGH, MID, SUB};
use std::collections::VecDeque;

const TEMPO_WINDOW: usize = 1200;
/// Anything slower counts double, so drum and bass reads as 174 and not 87.
const SLOWEST: f32 = 91.;
const TEMPO_STEP: f32 = 0.5;
const TEMPOS: usize = 180;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drum {
    Kick,
    Snare,
    Hat,
    /// Something that stands far out of the mix.
    Accent,
}

#[derive(Clone, Copy)]
pub struct Hit {
    pub drum: Drum,
    pub strength: f32,
    /// How many frames ago it happened.
    pub frames_ago: usize,
}

pub struct Tempo {
    onsets: VecDeque<f32>,
    band_mean: [f32; BANDS],
    scores: Vec<f32>,
    frame: usize,
    pub bpm: f32,
    pub sure: bool,
}

impl Tempo {
    pub fn new() -> Self {
        Self {
            onsets: VecDeque::new(),
            band_mean: [0.02; BANDS],
            scores: vec![0.; TEMPOS],
            frame: 0,
            bpm: 120.,
            sure: false,
        }
    }

    pub fn beat_seconds(&self) -> f32 {
        60. / self.bpm
    }

    pub fn push(&mut self, frame: &BandFrame) {
        let mut onset = 0.;
        for band in 0..BANDS {
            self.band_mean[band] += (frame.flux[band] - self.band_mean[band]) * 0.002;
            onset += (frame.flux[band] / self.band_mean[band].max(0.002)).min(6.);
        }
        self.onsets.push_back(onset);
        if self.onsets.len() > TEMPO_WINDOW {
            self.onsets.pop_front();
        }
        self.frame += 1;
        if self.frame % 50 == 0 && self.onsets.len() >= 400 {
            self.estimate();
        }
    }

    /// Lays a comb of evenly spaced beats over the recent onsets, for every tempo.
    /// Scores fade slowly, so one odd bar can't change the tempo.
    fn estimate(&mut self) {
        let onsets: Vec<f32> = self.onsets.iter().copied().collect();
        let mean = onsets.iter().sum::<f32>() / onsets.len() as f32;
        if mean < 0.5 {
            return;
        }
        let tempo_of = |i: usize| SLOWEST + i as f32 * TEMPO_STEP;
        for i in 0..TEMPOS {
            let bpm = tempo_of(i);
            let favour_fast = if bpm > 110. { 1.08 } else { 1. };
            let score = comb_score(&onsets, bpm) / mean * favour_fast;
            self.scores[i] += (score - self.scores[i]) * 0.12;
        }
        let best = (0..TEMPOS).max_by(|&a, &b| self.scores[a].total_cmp(&self.scores[b])).unwrap();
        let current = ((self.bpm - SLOWEST) / TEMPO_STEP).round().clamp(1., TEMPOS as f32 - 2.) as usize;
        let current_score = self.scores[current - 1..=current + 1].iter().cloned().fold(0., f32::max);
        let average = self.scores.iter().sum::<f32>() / TEMPOS as f32;
        let near = (tempo_of(best) - self.bpm).abs() < 1.6;
        if near || self.scores[best] > current_score * if self.sure { 1.06 } else { 1. } {
            let coarse = tempo_of(best);
            let fine = (-8..=8)
                .map(|k| coarse + k as f32 * 0.1)
                .map(|bpm| (comb_score(&onsets, bpm), bpm))
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap()
                .1;
            self.bpm = if near { self.bpm + (fine - self.bpm) * 0.15 } else { fine };
        }
        self.sure = self.frame > 800 && self.scores[best] > average * 1.18;
    }
}

fn comb_score(onsets: &[f32], bpm: f32) -> f32 {
    let period = 60. / bpm * FRAMES_PER_SECOND;
    let mut best = 0f32;
    for phase in 0..period as usize {
        let (mut sum, mut count, mut x) = (0., 0, phase as f32);
        while (x as usize) + 1 < onsets.len() {
            let i = x as usize;
            sum += onsets[i].max(onsets[i + 1]);
            count += 1;
            x += period;
        }
        best = best.max(sum / count as f32);
    }
    best
}

/// Watches one percussive channel: a hit is a sharp local peak standing out from
/// the local median, the immediate pre-onset baseline (rejects slow LFO wobbles),
/// and the song's running drum loudness (keeps calm parts calm).
struct DrumWatch {
    recent: VecDeque<f32>,
    loud: f32,
    since_last: usize,
    median_ratio: f32,
    impulse_ratio: f32,
    loud_frac: f32,
    abs_floor: f32,
    gap: usize,
}

impl DrumWatch {
    fn new(median_ratio: f32, impulse_ratio: f32, loud_frac: f32, abs_floor: f32, gap: usize) -> Self {
        Self {
            recent: VecDeque::with_capacity(66),
            loud: abs_floor * 2.5,
            since_last: 999,
            median_ratio,
            impulse_ratio,
            loud_frac,
            abs_floor,
            gap,
        }
    }

    /// Returns how strong the hit one frame ago was, if there was one.
    fn push(&mut self, value: f32, allowed: bool) -> Option<f32> {
        self.recent.push_back(value);
        if self.recent.len() > 64 {
            self.recent.pop_front();
        }
        self.since_last += 1;
        // Very slow decay (~90s half-life) so drumless breakdowns don't drop thresholds down to noise,
        // while clamping single-frame spikes so one impact doesn't deafen subsequent hits.
        if value > self.loud && allowed {
            let capped = value.min(self.loud * 2.4);
            self.loud += (capped - self.loud) * 0.15;
        } else {
            self.loud = (self.loud * 0.99992).max(self.abs_floor * 2.2);
        }
        let n = self.recent.len();
        if n < 12 || self.since_last < self.gap || !allowed {
            return None;
        }
        let peak = self.recent[n - 2];
        let prev1 = self.recent[n - 3];
        if peak < value || peak <= prev1 || peak < self.abs_floor {
            return None;
        }
        // Immediate pre-onset level (20..60 ms before peak) rejects smooth LFO swells/wobbles.
        let pre_start = n.saturating_sub(7);
        let pre_end = n - 2;
        let pre_mean = (pre_start..pre_end).map(|i| self.recent[i]).sum::<f32>() / (pre_end - pre_start).max(1) as f32;
        if peak <= pre_mean * self.impulse_ratio + self.abs_floor * 0.35 {
            return None;
        }
        // Local 60th percentile over the last ~0.64s (robust to loud crash cymbals and dense hats).
        let mut buf = [0.0f32; 64];
        for (i, &v) in self.recent.iter().enumerate() {
            buf[i] = v;
        }
        let slice = &mut buf[..n];
        slice.sort_unstable_by(|a, b| a.total_cmp(b));
        let local_ref = slice[(n * 60) / 100];
        let thresh = (local_ref * self.median_ratio).max(self.loud * self.loud_frac).max(self.abs_floor);
        if peak > thresh {
            self.since_last = 1;
            return Some((peak / self.loud.max(self.abs_floor)).clamp(0.15, 1.0));
        }
        None
    }
}

pub struct Drums {
    kick: DrumWatch,
    snare: DrumWatch,
    hat: DrumWatch,
    accent: DrumWatch,
    prev_sub_punch: f32,
    prev_flat_hi: f32,
    prev_sub_to_hi: f32,
    prev_hi_to_sub: f32,
    prev_air_to_hi: f32,
    prev_kick_flux: f32,
    prev_snare_flux: f32,
    prev_hat_flux: f32,
}

impl Drums {
    pub fn new() -> Self {
        Self {
            // Kick: sqrt-compressed punch in 50-195 Hz, impulse requirement rejects LFO sub wobbles.
            kick: DrumWatch::new(1.95, 1.80, 0.16, 0.42, 11),
            // Snare: broadband high-mid transient, gap 7 (70ms) catches 16th snare rolls at 175 BPM.
            snare: DrumWatch::new(2.0, 1.65, 0.16, 0.095, 7),
            // Hat: 7-16 kHz crisp spike, gap 7 catches 8th/16th hats.
            hat: DrumWatch::new(1.85, 1.45, 0.14, 0.038, 7),
            // Accent: rare big mid/high surprises.
            accent: DrumWatch::new(4.5, 2.5, 0.45, 0.25, 40),
            prev_sub_punch: 0.0,
            prev_flat_hi: 0.0,
            prev_sub_to_hi: 0.0,
            prev_hi_to_sub: 0.0,
            prev_air_to_hi: 0.0,
            prev_kick_flux: 0.0,
            prev_snare_flux: 0.0,
            prev_hat_flux: 0.0,
        }
    }

    pub fn push(&mut self, frame: &BandFrame) -> Vec<Hit> {
        let f = &frame.flux;
        // Total band energies (mean power * bin count): SUB=3 bins, HIGH=192 bins, AIR=384 bins.
        let tot_sub = frame.power[SUB] * 3.0;
        let tot_hi = frame.power[HIGH] * 192.0;
        let tot_air = frame.power[AIR] * 384.0;
        let cur_hi_to_sub = tot_hi / (tot_sub + 1e-9);

        // DrumWatch inspects peak at frame t-1, so gate with t-1 spectral qualities.
        // Real kicks have substantial SUB energy (not a dry build-up snare) and sharp 50-120 Hz punch.
        let kick_allowed = self.prev_sub_punch > 0.25
            && self.prev_sub_punch >= 0.24 * self.prev_kick_flux
            && self.prev_sub_to_hi > 0.30;
        // Real snares have broadband high-mid noise (flatness_high > 0.14) that persists into frame t,
        // and are not pure top-end hi-hats (air_to_hi < 1.35).
        let snare_sustains = frame.flatness_high > 0.12 && cur_hi_to_sub > 0.010;
        let not_pure_hat = self.prev_air_to_hi < 1.35;
        let snare_allowed = self.prev_flat_hi > 0.14 && self.prev_hi_to_sub > 0.012 && snare_sustains && not_pure_hat;

        let kick = self.kick.push(frame.kick_flux, kick_allowed);
        let mut snare = self.snare.push(frame.snare_flux, snare_allowed);
        // When a kick fires on the exact same frame, require real snare wire energy (not kick click).
        if kick.is_some() && snare.is_some() && (self.prev_hi_to_sub < 0.022 || self.prev_snare_flux < 0.12) {
            snare = None;
        }
        // When a snare hits on the same frame, only also fire hat if 7-16 kHz AIR clearly exceeds snare bleed.
        let hat_allowed = snare.is_none() || self.prev_air_to_hi > 0.95 || self.prev_hat_flux > self.prev_snare_flux * 0.85;
        let hat = self.hat.push(frame.hat_flux, hat_allowed);
        let accent = self.accent.push(f[MID] + f[HIGH] + 0.5 * f[AIR], true);

        self.prev_sub_punch = frame.sub_punch_flux;
        self.prev_flat_hi = frame.flatness_high;
        self.prev_sub_to_hi = tot_sub / (tot_hi + 1e-9);
        self.prev_hi_to_sub = cur_hi_to_sub;
        self.prev_air_to_hi = tot_air / (tot_hi + 1e-9);
        self.prev_kick_flux = frame.kick_flux;
        self.prev_snare_flux = frame.snare_flux;
        self.prev_hat_flux = frame.hat_flux;

        let found = [
            (Drum::Kick, kick),
            (Drum::Snare, snare),
            (Drum::Hat, hat),
            (Drum::Accent, accent),
        ];
        found.into_iter().filter_map(|(drum, s)| s.map(|strength| Hit { drum, strength, frames_ago: 1 })).collect()
    }
}
