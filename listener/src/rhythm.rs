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

/// Watches one kind of drum: a hit is a local peak that stands out from the last second and a half.
struct DrumWatch {
    recent: VecDeque<f32>,
    loud: f32,
    since_last: usize,
    ratio: f32,
    gap: usize,
}

impl DrumWatch {
    fn new(ratio: f32, gap: usize) -> Self {
        Self { recent: VecDeque::new(), loud: 0.05, since_last: 999, ratio, gap }
    }

    /// Returns how strong the hit one frame ago was, if there was one.
    fn push(&mut self, value: f32) -> Option<f32> {
        self.recent.push_back(value);
        if self.recent.len() > 150 {
            self.recent.pop_front();
        }
        self.since_last += 1;
        self.loud = if value > self.loud { self.loud + (value - self.loud) * 0.25 } else { self.loud * 0.9997 };
        let n = self.recent.len();
        if n < 20 || self.since_last < self.gap {
            return None;
        }
        let peak = self.recent[n - 2];
        let before = (3..=5).map(|k| self.recent[n - k]).fold(0., f32::max);
        let mean = self.recent.iter().sum::<f32>() / n as f32;
        let top = self.recent.iter().cloned().fold(0., f32::max);
        let stands_out = peak >= value && peak > before;
        if stands_out && peak > mean * self.ratio && peak > 0.5 * top && peak > 0.4 * self.loud && peak > 0.02 {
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
        let found = [
            (Drum::Kick, kick),
            (Drum::Snare, snare),
            (Drum::Hat, self.hat.push(f[AIR])),
            (Drum::Accent, self.accent.push(f[MID] + f[HIGH] + 0.5 * f[AIR])),
        ];
        found.into_iter().filter_map(|(drum, s)| s.map(|strength| Hit { drum, strength, frames_ago: 1 })).collect()
    }
}
