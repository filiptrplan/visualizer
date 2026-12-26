//! Loudness over time, corrected for how loud the player happens to be set.

use crate::spectrum::{BandFrame, AIR, BANDS, FRAMES_PER_SECOND, LOW, MID, SUB};
use std::collections::VecDeque;

/// Loud parts of a typical loud master, in dB per band. Everything is corrected towards this.
const REFERENCE: [f32; BANDS] = [44.5, 36., 25.5, 17.5, 12.];
const HISTORY: usize = 8000;
/// How far back the correction looks for the loudest moments.
const LOUDEST_WINDOW: usize = 90;
/// Below this (dB, all bands) there is no music. Low enough to hear -20 dB quiet intros.
const SILENCE: f32 = -52.;

pub fn db(power: f32) -> f32 {
    10. * (power + 1e-6).log10()
}

pub struct Levels {
    /// Running sums of band power; the difference of two entries is the energy between them.
    sums: VecDeque<[f64; BANDS]>,
    /// Loudest second-long level per band, one entry for each second with music.
    seconds: VecDeque<[f32; BANDS]>,
    loudest: [f32; BANDS],
    seconds_heard: usize,
    frames_in_second: usize,
    quiet_frames: usize,
    gain_db: f32,
    offset: [f32; BANDS],
}

impl Levels {
    pub fn new() -> Self {
        Self {
            sums: VecDeque::from([[0.; BANDS]]),
            seconds: VecDeque::new(),
            loudest: [0.; BANDS],
            seconds_heard: 0,
            frames_in_second: 0,
            quiet_frames: 0,
            gain_db: 0.,
            offset: [0.; BANDS],
        }
    }

    pub fn push(&mut self, frame: &BandFrame) {
        let mut sum = *self.sums.back().unwrap();
        for band in 0..BANDS {
            sum[band] += frame.power[band] as f64;
        }
        self.sums.push_back(sum);
        if self.sums.len() > HISTORY {
            self.sums.pop_front();
        }
        let silent = frame.power.iter().all(|&p| db(p) < SILENCE);
        self.quiet_frames = if silent { self.quiet_frames + 1 } else { 0 };
        if silent {
            self.frames_in_second = 0;
            return;
        }
        self.frames_in_second += 1;
        if self.frames_in_second == FRAMES_PER_SECOND as usize {
            self.frames_in_second = 0;
            self.seconds_heard += 1;
            self.seconds.push_back(std::array::from_fn(|b| self.raw_level(b, 0., 1.)));
            if self.seconds.len() > LOUDEST_WINDOW {
                self.seconds.pop_front();
            }
            self.update_loudest();
        }
        self.correct_volume();
    }

    /// Finds the third loudest second per band without allocating or sorting.
    fn update_loudest(&mut self) {
        let n = self.seconds.len();
        if n == 0 {
            return;
        }
        let target_idx = 2.min(n - 1);
        for b in 0..BANDS {
            let mut top = [f32::NEG_INFINITY; 3];
            for s in &self.seconds {
                let x = s[b];
                if x > top[0] {
                    top[2] = top[1];
                    top[1] = top[0];
                    top[0] = x;
                } else if x > top[1] {
                    top[2] = top[1];
                    top[1] = x;
                } else if x > top[2] {
                    top[2] = x;
                }
            }
            self.loudest[b] = top[target_idx];
        }
    }

    /// Moves the volume correction. A loud moment lowers it at once; it only creeps up, because
    /// a quiet start may just be an intro.
    fn correct_volume(&mut self) {
        if self.seconds.is_empty() {
            return;
        }
        let loudest = self.loudest;
        let certainty = (self.seconds_heard as f32 / 45.).min(1.);
        let shortfall = (REFERENCE[LOW] - loudest[LOW]).min(REFERENCE[MID] - loudest[MID]);
        let margin = 11. - 8. * certainty;
        let target = if shortfall > 0. { (shortfall - margin).max(0.) } else { shortfall };
        let speed = if target < self.gain_db { 0.03 } else { 0.004 };
        self.gain_db += (target.min(45.) - self.gain_db) * speed;
        for band in [SUB, AIR] {
            let shortfall = REFERENCE[band] - (loudest[band] + self.gain_db);
            let margin = if shortfall > 0. { 6. - 4. * certainty } else { 0. };
            let target = if shortfall > 0. { (shortfall - margin).clamp(0., 3.5) } else { shortfall.max(-7.) };
            self.offset[band] += (target - self.offset[band]) * 0.01;
        }
    }

    pub fn gain(&self) -> f32 {
        10f32.powf(self.gain_db / 20.)
    }

    pub fn gain_db(&self) -> f32 {
        self.gain_db
    }

    pub fn seconds_quiet(&self) -> f32 {
        self.quiet_frames as f32 / FRAMES_PER_SECOND
    }

    fn raw_level(&self, band: usize, from_ago: f32, to_ago: f32) -> f32 {
        let last = self.sums.len() - 1;
        let at = |ago: f32| last.saturating_sub((ago * FRAMES_PER_SECOND).round() as usize);
        let newer = at(from_ago.min(to_ago)).max(1.min(last));
        let older = at(from_ago.max(to_ago)).min(newer.saturating_sub(1));
        let energy = self.sums[newer][band] - self.sums[older][band];
        db((energy / (newer - older).max(1) as f64) as f32)
    }

    /// Corrected loudness of a band between two moments, both given in seconds ago.
    pub fn level(&self, band: usize, from_ago: f32, to_ago: f32) -> f32 {
        (self.raw_level(band, from_ago, to_ago) + self.gain_db + self.offset[band]).max(-30.)
    }

    /// Loudness of a single frame, corrected the same way.
    pub fn of_frame(&self, frame: &BandFrame, band: usize) -> f32 {
        db(frame.power[band]) + self.gain_db + self.offset[band]
    }

    /// 0 to 1: how close a band is to its own loudest moments.
    pub fn against_loudest(&self, frame: &BandFrame, band: usize) -> f32 {
        ((self.of_frame(frame, band) - REFERENCE[band] + 17.) / 20.).clamp(0., 1.)
    }
}
