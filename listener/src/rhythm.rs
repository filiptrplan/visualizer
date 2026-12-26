//! Finds the tempo and the drum hits while the music plays.

use crate::spectrum::{BandFrame, AIR, BANDS, FRAMES_PER_SECOND, HIGH, LOW, MID, SUB};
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
    pair_max: Vec<f32>,
    band_mean: [f32; BANDS],
    scores: Vec<f32>,
    frame: usize,
    pub bpm: f32,
    pub sure: bool,
}

impl Tempo {
    pub fn new() -> Self {
        Self {
            onsets: VecDeque::with_capacity(TEMPO_WINDOW + 1),
            pair_max: Vec::with_capacity(TEMPO_WINDOW),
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
        let n = self.onsets.len();
        let mean = self.onsets.iter().sum::<f32>() / n as f32;
        if mean < 0.5 {
            return;
        }
        self.pair_max.clear();
        let mut iter = self.onsets.iter().copied();
        if let Some(mut prev) = iter.next() {
            for cur in iter {
                self.pair_max.push(prev.max(cur));
                prev = cur;
            }
        }
        let inv_mean = 1. / mean;
        let tempo_of = |i: usize| SLOWEST + i as f32 * TEMPO_STEP;
        let mut sums = [0f32; 80];
        for i in 0..TEMPOS {
            let bpm = tempo_of(i);
            let favour_fast = if bpm > 110. { 1.08 } else { 1. };
            let score = comb_score(&self.pair_max, bpm, &mut sums) * inv_mean * favour_fast;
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
                .map(|bpm| (comb_score(&self.pair_max, bpm, &mut sums), bpm))
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap()
                .1;
            self.bpm = if near { self.bpm + (fine - self.bpm) * 0.15 } else { fine };
        }
        self.sure = self.frame > 800 && self.scores[best] > average * 1.18;
    }
}

fn comb_score(pair_max: &[f32], bpm: f32, sums: &mut [f32; 80]) -> f32 {
    let period = 60. / bpm * FRAMES_PER_SECOND;
    let p = period as usize;
    let len = pair_max.len();
    let dst = &mut sums[..p];
    dst.fill(0.);
    let mut x = 0f32;
    let mut full = 0u32;
    let mut tail = 0usize;
    while (x as usize) < len {
        let base = x as usize;
        let avail = p.min(len - base);
        let src = &pair_max[base..base + avail];
        for i in 0..avail {
            dst[i] += src[i];
        }
        if avail == p {
            full += 1;
        } else {
            tail = avail;
        }
        x += period;
    }
    let mut best = 0f32;
    let inv_hi = 1. / (full + 1) as f32;
    for i in 0..tail {
        best = best.max(dst[i] * inv_hi);
    }
    if full > 0 {
        let inv_lo = 1. / full as f32;
        for i in tail..p {
            best = best.max(dst[i] * inv_lo);
        }
    }
    best
}

/// Watches one kind of drum: a hit is a local peak that stands out from the last second and a half.
struct DrumWatch {
    recent: [f32; 150],
    len: usize,
    pos: usize,
    sum: f64,
    loud: f32,
    since_last: usize,
    ratio: f32,
    gap: usize,
}

impl DrumWatch {
    fn new(ratio: f32, gap: usize) -> Self {
        Self { recent: [0.; 150], len: 0, pos: 0, sum: 0., loud: 0.05, since_last: 999, ratio, gap }
    }

    #[inline]
    fn back(&self, ago: usize) -> f32 {
        self.recent[(self.pos + 150 - ago) % 150]
    }

    /// Returns how strong the hit one frame ago was, if there was one.
    fn push(&mut self, value: f32) -> Option<f32> {
        if self.len == 150 {
            self.sum -= self.recent[self.pos] as f64;
        } else {
            self.len += 1;
        }
        self.recent[self.pos] = value;
        self.pos = (self.pos + 1) % 150;
        self.sum += value as f64;
        self.since_last += 1;
        self.loud = if value > self.loud { self.loud + (value - self.loud) * 0.25 } else { self.loud * 0.9997 };
        let n = self.len;
        if n < 20 || self.since_last < self.gap {
            return None;
        }
        let peak = self.back(2);
        if peak < value || peak <= 0.4 * self.loud || peak <= 0.02 {
            return None;
        }
        let before = self.back(3).max(self.back(4)).max(self.back(5));
        if peak <= before {
            return None;
        }
        let mean = (self.sum / n as f64) as f32;
        if peak <= mean * self.ratio {
            return None;
        }
        let top = self.recent[..n].iter().copied().fold(0f32, f32::max);
        if peak > 0.5 * top {
            self.since_last = 1;
            return Some((peak / self.loud).min(1.));
        }
        None
    }
}

pub struct Drums {
    kick: DrumWatch,
    snare: DrumWatch,
    hat: DrumWatch,
    accent: DrumWatch,
}

impl Drums {
    pub fn new() -> Self {
        Self {
            kick: DrumWatch::new(2.3, 12),
            snare: DrumWatch::new(2.0, 12),
            hat: DrumWatch::new(2.1, 8),
            accent: DrumWatch::new(5., 40),
        }
    }

    pub fn push(&mut self, frame: &BandFrame) -> Vec<Hit> {
        let f = &frame.flux;
        let mut kick = self.kick.push(f[SUB] + 0.8 * f[LOW]);
        let mut snare = self.snare.push(f[MID] + 0.8 * f[HIGH] + 0.3 * f[LOW]);
        // Most hits have some body in both ranges, so the clearly stronger one wins.
        if let Some((k, s)) = kick.zip(snare) {
            if k < 0.6 * s {
                kick = None;
            } else if s < 0.6 * k {
                snare = None;
            }
        }
        let hat = self.hat.push(f[AIR]);
        let accent = self.accent.push(f[MID] + f[HIGH] + 0.5 * f[AIR]);
        let mut hits = Vec::new();
        if let Some(strength) = kick { hits.push(Hit { drum: Drum::Kick, strength, frames_ago: 1 }); }
        if let Some(strength) = snare { hits.push(Hit { drum: Drum::Snare, strength, frames_ago: 1 }); }
        if let Some(strength) = hat { hits.push(Hit { drum: Drum::Hat, strength, frames_ago: 1 }); }
        if let Some(strength) = accent { hits.push(Hit { drum: Drum::Accent, strength, frames_ago: 1 }); }
        hits
    }
}
