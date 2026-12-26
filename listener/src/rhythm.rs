//! Finds tempo, beat phase, downbeats, bar/phrase position, and drum hits in real time.

use crate::spectrum::{BandFrame, AIR, FRAMES_PER_SECOND, HIGH, MID, SUB};
use std::collections::VecDeque;

/// 7.5 seconds of onset history at 100 Hz: stable across syncopation, fast enough for tempo changes.
const TEMPO_WINDOW: usize = 750;
/// Tempo range: 91..186 BPM in 0.5 BPM steps. Half-time DnB (87) resolves to 174; hip-hop (95) stays 95.
const SLOWEST: f32 = 91.0;
const TEMPO_STEP: f32 = 0.5;
const TEMPOS: usize = 191; // 91.0 .. 186.0
/// Compensates FFT half-window + onset peak lag (~13 ms) so beat phase=0 lands on the physical beat.
const LATENCY_COMP_FRAMES: f32 = 1.3;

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

#[derive(Clone, Copy, Default)]
pub struct BeatState {
    /// 0..1 phase within current beat (0 = on beat).
    pub beat_phase: f32,
    /// True on the exact 10 ms frame a beat wraps.
    pub beat: bool,
    /// True on the exact 10 ms frame a bar-1 downbeat wraps.
    pub downbeat: bool,
    /// 0..3 index of current beat within the 4/4 bar.
    pub beat_in_bar: u8,
    /// 0..1 phase within the 4-beat bar.
    pub bar_phase: f32,
    /// Cumulative bar counter since lock/start.
    pub bar_count: u32,
    /// 0..1 phase within an 8-bar phrase (reset on drops/switch-ups).
    pub phrase8: f32,
    /// 0..1 phase within a 16-bar phrase (reset on drops/switch-ups).
    pub phrase16: f32,
    /// True when groove has strong half-time feel (kick on 1, snare on 3).
    pub half_time: bool,
}

pub struct Tempo {
    /// Combined percussive + melodic onset strength (100 Hz).
    onsets: VecDeque<f32>,
    /// Dedicated kick+snare pulse (stronger metric accent than hi-hats).
    pulse: VecDeque<f32>,
    band_mean: [f32; 5],
    scores: Vec<f32>,
    frame: usize,
    active_frames: usize,
    pub bpm: f32,
    pub sure: bool,
    /// Monotonic continuous beat position (integer part = beat index, fract = phase in 0..1).
    beat_pos: f64,
    last_beat_idx: u64,
    /// Which `beat_idx % 4` slot is currently estimated as beat 1 (downbeat).
    downbeat_slot: usize,
    /// Running per-slot evidence for downbeat estimation.
    slot_kick: [f32; 4],
    slot_snare: [f32; 4],
    slot_accent: [f32; 4],
    slot_anchor: [f32; 4],
    prev_chroma: [f32; 12],
    prev_sub_e: f32,
    bar_count: u32,
    phrase_origin_bar: u32,
    challenger_bpm: f32,
    challenger_streak: usize,
    activity: f32,
    pub half_time: bool,
    pub state: BeatState,
}

impl Tempo {
    pub fn new() -> Self {
        Self {
            onsets: VecDeque::with_capacity(TEMPO_WINDOW + 2),
            pulse: VecDeque::with_capacity(TEMPO_WINDOW + 2),
            band_mean: [0.02; 5],
            scores: vec![0.0; TEMPOS],
            frame: 0,
            active_frames: 0,
            bpm: 128.0,
            sure: false,
            beat_pos: 0.0,
            last_beat_idx: 0,
            downbeat_slot: 0,
            slot_kick: [0.0; 4],
            slot_snare: [0.0; 4],
            slot_accent: [0.0; 4],
            slot_anchor: [0.0; 4],
            prev_chroma: [0.0; 12],
            prev_sub_e: 0.0,
            bar_count: 0,
            phrase_origin_bar: 0,
            challenger_bpm: 128.0,
            challenger_streak: 0,
            activity: 0.0,
            half_time: false,
            state: BeatState::default(),
        }
    }

    pub fn beat_seconds(&self) -> f32 {
        60.0 / self.bpm
    }

    /// Anchors downbeat & phrase origin when a drop or major section entry lands,
    /// compensating for confirmation delay so beat 1 aligns to the physical drop onset.
    pub fn anchor_phrase(&mut self, delay_seconds: f32) {
        let delay_beats = (delay_seconds / self.beat_seconds()) as f64;
        let onset_beat = (self.beat_pos - delay_beats).max(0.0).round() as u64;
        let nearest = (onset_beat % 4) as usize;
        // Clear stale build-up snare-roll history and lock a strong downbeat anchor for the new phrase.
        for s in 0..4 {
            self.slot_kick[s] *= 0.25;
            self.slot_snare[s] *= 0.25;
            self.slot_anchor[s] = 0.0;
        }
        self.slot_anchor[nearest] = 4.0;
        self.downbeat_slot = nearest;
        self.phrase_origin_bar = self.bar_count;
    }

    pub fn push(&mut self, frame: &BandFrame, hits: &[Hit]) -> BeatState {
        // Blend percussive drum channels with tonal 5-band SuperFlux so melodic/drum-light verses
        // still track tempo while flat pink noise / ambient pads coast without drifting.
        let mut band_onset = 0.0f32;
        if frame.flatness < 0.30 {
            for b in 0..5 {
                self.band_mean[b] += (frame.flux[b] - self.band_mean[b]) * 0.004;
                if frame.flux[b] > 0.025 {
                    band_onset += (frame.flux[b] / self.band_mean[b].max(0.018)).min(5.0);
                }
            }
        }
        let kick_part = (frame.kick_flux * 0.9).min(6.0);
        let snare_part = (frame.snare_flux * 5.0).min(6.0);
        let hat_part = (frame.hat_flux * 5.0).min(4.0);
        let perc_onset = kick_part + snare_part + 0.50 * hat_part;
        let onset = perc_onset + 0.32 * band_onset;
        let main_pulse = kick_part * 1.15 + snare_part * 1.1 + 0.12 * band_onset;

        // Track rhythmic activity; flat pads & pink noise stay below threshold and coast steadily.
        let melodic_pulse = if perc_onset > 0.08 || band_onset > 3.2 {
            0.22 * (band_onset - 2.0).max(0.0)
        } else {
            0.0
        };
        let inst_act = (perc_onset + melodic_pulse).min(6.0);
        let act_alpha = if inst_act > self.activity { 0.06 } else { 0.008 };
        self.activity += (inst_act - self.activity) * act_alpha;
        let has_rhythm = self.activity > 0.24;

        self.onsets.push_back(onset);
        if self.onsets.len() > TEMPO_WINDOW {
            self.onsets.pop_front();
        }
        self.pulse.push_back(main_pulse);
        if self.pulse.len() > TEMPO_WINDOW {
            self.pulse.pop_front();
        }
        self.frame += 1;
        if has_rhythm {
            self.active_frames += 1;
        }

        // Advance monotonic beat position.
        let period_frames = 60.0 * FRAMES_PER_SECOND as f64 / self.bpm as f64;
        self.beat_pos += 1.0 / period_frames;

        let mut kick_str = 0.0f32;
        let mut snare_str = 0.0f32;
        for h in hits {
            match h.drum {
                Drum::Kick => kick_str = kick_str.max(h.strength),
                Drum::Snare => snare_str = snare_str.max(h.strength),
                _ => {}
            }
        }

        // Gentle per-hit phase-lock nudge on kicks/snares near the beat (never moves backward past last_beat_idx).
        if self.sure && (kick_str > 0.2 || snare_str > 0.2) {
            let hit_pos = self.beat_pos - (LATENCY_COMP_FRAMES as f64 + 0.7) / period_frames;
            let err = hit_pos - hit_pos.round();
            if err.abs() < 0.16 {
                let w = if kick_str > 0.2 { 0.06 } else { 0.035 };
                self.beat_pos = (self.beat_pos - err * w).max(self.last_beat_idx as f64);
            }
        }

        // Attribute on-beat hits (within +-0.24 beats) to their exact 4/4 beat slot.
        if kick_str > 0.0 || snare_str > 0.0 {
            let hit_pos = (self.beat_pos - (LATENCY_COMP_FRAMES as f64 + 0.7) / period_frames).max(0.0);
            let nearest = hit_pos.round();
            let dist = (hit_pos - nearest).abs();
            if dist < 0.24 {
                let slot = (nearest as u64 % 4) as usize;
                let decay = 0.985;
                for s in 0..4 {
                    self.slot_kick[s] *= decay;
                    self.slot_snare[s] *= decay;
                }
                self.slot_kick[slot] += kick_str;
                self.slot_snare[slot] += snare_str;
            }
        }

        // Track harmonic (chroma) and sub-bass changes near beats for 4/4 house downbeat disambiguation.
        let chroma_diff: f32 = (0..12).map(|i| (frame.chroma[i] - self.prev_chroma[i]).abs()).sum();
        for i in 0..12 {
            self.prev_chroma[i] += (frame.chroma[i] - self.prev_chroma[i]) * 0.06;
        }
        let sub_e = (frame.power[SUB] + 1e-8).ln();
        let sub_jump = (sub_e - self.prev_sub_e).max(0.0);
        self.prev_sub_e += (sub_e - self.prev_sub_e) * 0.04;
        let phase_now = self.beat_pos.fract() as f32;
        if phase_now < 0.15 || phase_now > 0.85 {
            let slot = (self.beat_pos.round() as u64 % 4) as usize;
            self.slot_accent[slot] = self.slot_accent[slot] * 0.992 + 0.025 * (chroma_diff + 0.15 * sub_jump);
        }

        // Periodic tempo & phase re-estimation (every 25 frames = 0.25s) when rhythm is active.
        if has_rhythm && self.frame % 25 == 0 && self.onsets.len() >= 200 {
            self.estimate();
        }

        // Emit beat / downbeat when integer beat index advances (monotonic, never double-fires!).
        let cur_idx = self.beat_pos.floor() as u64;
        let mut beat = false;
        let mut downbeat = false;
        if cur_idx > self.last_beat_idx {
            self.last_beat_idx = cur_idx;
            beat = true;
            self.update_downbeat();
            let beat_in_bar = ((cur_idx as usize + 4 - self.downbeat_slot) % 4) as u8;
            if beat_in_bar == 0 {
                downbeat = true;
                self.bar_count += 1;
            }
        }

        let beat_phase = self.beat_pos.fract().clamp(0.0, 0.9999) as f32;
        let beat_in_bar = ((self.last_beat_idx as usize + 4 - self.downbeat_slot) % 4) as u8;
        let bar_phase = ((beat_in_bar as f32 + beat_phase) / 4.0).clamp(0.0, 0.9999);
        let bars_since = self.bar_count.saturating_sub(self.phrase_origin_bar);
        let phrase8 = (((bars_since % 8) as f32 + bar_phase) / 8.0).clamp(0.0, 0.9999);
        let phrase16 = (((bars_since % 16) as f32 + bar_phase) / 16.0).clamp(0.0, 0.9999);

        self.state = BeatState {
            beat_phase,
            beat,
            downbeat,
            beat_in_bar,
            bar_phase,
            bar_count: self.bar_count,
            phrase8,
            phrase16,
            half_time: self.half_time,
        };
        self.state
    }

    fn update_downbeat(&mut self) {
        let mut best_slot = self.downbeat_slot;
        let mut best_score = f32::NEG_INFINITY;
        let mut cur_score = f32::NEG_INFINITY;
        let mut best_ht = false;
        for d in 0..4 {
            let b1 = d;
            let b2 = (d + 1) % 4;
            let b3 = (d + 2) % 4;
            let b4 = (d + 3) % 4;
            let backbeat_24 = (self.slot_snare[b2] + self.slot_snare[b4]) - (self.slot_snare[b1] + self.slot_snare[b3]);
            let halftime_13 = (self.slot_kick[b1] - self.slot_kick[b3]) + (self.slot_snare[b3] - self.slot_snare[b1]);
            let kick_on_1 = self.slot_kick[b1] - 0.55 * self.slot_snare[b1];
            let anchor_on_1 = self.slot_accent[b1] + self.slot_anchor[b1];
            let score = 1.7 * kick_on_1
                + 1.3 * backbeat_24.max(0.0)
                + 1.2 * halftime_13.max(0.0)
                + 1.6 * anchor_on_1;
            if d == self.downbeat_slot {
                cur_score = score;
            }
            if score > best_score {
                best_score = score;
                best_slot = d;
                best_ht = halftime_13 > backbeat_24 + 0.35 && self.slot_snare[b3] > self.slot_snare[b2] * 1.6;
            }
        }
        if best_slot != self.downbeat_slot && best_score > cur_score + 0.20 {
            self.downbeat_slot = best_slot;
        }
        self.half_time = best_ht;
        for s in 0..4 {
            self.slot_anchor[s] *= 0.995;
        }
    }

    /// Fast single-pass comb + top-candidate harmonic verification for tempo & phase lock.
    fn estimate(&mut self) {
        let n = self.onsets.len();
        let onsets: Vec<f32> = self.onsets.iter().copied().collect();
        let pulse: Vec<f32> = self.pulse.iter().copied().collect();
        let mean = onsets.iter().sum::<f32>() / n as f32;
        if mean < 0.10 {
            return;
        }
        let pulse_mean = (pulse.iter().sum::<f32>() / n as f32).max(0.05);
        // Combined normalized onset signal for single-pass coarse scan (4x faster than 4 separate combs).
        let combined: Vec<f32> = (0..n).map(|i| 0.62 * (onsets[i] / mean) + 0.38 * (pulse[i] / pulse_mean)).collect();

        let tempo_of = |i: usize| SLOWEST + i as f32 * TEMPO_STEP;
        let mut coarse_raw = [0.0f32; TEMPOS];
        for i in 0..TEMPOS {
            let bpm = tempo_of(i);
            let period = 60.0 * FRAMES_PER_SECOND / bpm;
            let (c1, _) = comb_best(&combined, period);
            let prior = if bpm <= 108.0 {
                1.00
            } else if bpm <= 180.0 {
                1.05
            } else {
                0.95
            };
            coarse_raw[i] = c1 * prior;
        }

        // Harmonic check on top 12 local peaks to eliminate 2/3 & 3/4 sub-harmonics (e.g. 115 vs 172).
        let mut peaks: Vec<usize> = (1..TEMPOS - 1)
            .filter(|&i| coarse_raw[i] >= coarse_raw[i - 1] && coarse_raw[i] >= coarse_raw[i + 1])
            .collect();
        peaks.sort_by(|&a, &b| coarse_raw[b].total_cmp(&coarse_raw[a]));
        peaks.truncate(12);
        let mut harmonic_boost = [1.0f32; TEMPOS];
        for &idx in &peaks {
            let bpm = tempo_of(idx);
            let period = 60.0 * FRAMES_PER_SECOND / bpm;
            let (c_half, _) = comb_best(&onsets, period * 0.5);
            let (c_dbl, _) = comb_best(&pulse, period * 2.0);
            let h_score = 0.18 * (c_half / mean) + 0.12 * (c_dbl / pulse_mean);
            harmonic_boost[idx] = 0.85 + h_score.clamp(0.0, 0.55);
        }

        let alpha = if self.sure { 0.25 } else { 0.48 };
        for i in 0..TEMPOS {
            let s = coarse_raw[i] * harmonic_boost[i];
            self.scores[i] += (s - self.scores[i]) * alpha;
        }

        let mut best = (0..TEMPOS).max_by(|&a, &b| self.scores[a].total_cmp(&self.scores[b])).unwrap();
        let mut best_bpm = tempo_of(best);
        // Resolve dotted-quarter 2:3 polyrhythm (e.g. 114.7 BPM vs true 172 BPM):
        // if 1.5x candidate is in range and strongly supported, prefer the true duple beat.
        let three_halves = best_bpm * 1.5;
        if three_halves <= SLOWEST + (TEMPOS - 2) as f32 * TEMPO_STEP {
            let th_idx = ((three_halves - SLOWEST) / TEMPO_STEP).round().clamp(1.0, (TEMPOS - 2) as f32) as usize;
            let th_score = self.scores[th_idx - 1..=th_idx + 1].iter().copied().fold(0.0f32, f32::max);
            if th_score > self.scores[best] * 0.84 {
                best = (th_idx - 1..=th_idx + 1).max_by(|&a, &b| self.scores[a].total_cmp(&self.scores[b])).unwrap();
                best_bpm = tempo_of(best);
            }
        }
        let average = self.scores.iter().sum::<f32>() / TEMPOS as f32;
        let current_idx = ((self.bpm - SLOWEST) / TEMPO_STEP).round().clamp(1.0, (TEMPOS - 2) as f32) as usize;
        let current_score = self.scores[current_idx - 1..=current_idx + 1].iter().copied().fold(0.0f32, f32::max);

        let near = (best_bpm - self.bpm).abs() < 2.2;
        let mut switched = false;
        if near {
            self.challenger_streak = 0;
        } else if self.scores[best] > current_score * if self.sure { 1.12 } else { 1.01 } {
            if (best_bpm - self.challenger_bpm).abs() < 2.5 {
                self.challenger_streak += 1;
            } else {
                self.challenger_bpm = best_bpm;
                self.challenger_streak = 1;
            }
            // Require strong percussive confidence before abandoning a locked tempo.
            if !self.sure || (self.challenger_streak >= 5 && self.activity > 0.35) {
                switched = true;
                self.challenger_streak = 0;
            }
        } else {
            self.challenger_streak = 0;
        }

        if near || switched || !self.sure {
            let base = if near { self.bpm } else { best_bpm };
            let mut best_fine = (f32::NEG_INFINITY, base, 0.0f32);
            for k in -10..=10 {
                let b = (base + k as f32 * 0.08).clamp(SLOWEST, SLOWEST + (TEMPOS - 1) as f32 * TEMPO_STEP);
                let period = 60.0 * FRAMES_PER_SECOND / b;
                let (sc, ph) = comb_best_fine(&onsets, &pulse, period);
                if sc > best_fine.0 {
                    best_fine = (sc, b, ph);
                }
            }
            let (_, fine_bpm, peak_phase_idx) = best_fine;
            let was_sure = self.sure;
            self.bpm = if near && was_sure {
                self.bpm + (fine_bpm - self.bpm) * 0.25
            } else {
                fine_bpm
            };

            // Target beat phase at `now = n - 1`, shifted forward by LATENCY_COMP_FRAMES.
            let period = 60.0 * FRAMES_PER_SECOND / self.bpm;
            let target_phase = (((n - 1) as f32 - peak_phase_idx + LATENCY_COMP_FRAMES) / period).rem_euclid(1.0) as f64;
            let cur_phase = self.beat_pos.fract();
            let mut err = target_phase - cur_phase;
            if err > 0.5 {
                err -= 1.0;
            } else if err < -0.5 {
                err += 1.0;
            }
            // Adjust monotonic `beat_pos` smoothly without ever stepping back across last_beat_idx!
            if !was_sure || switched || err.abs() > 0.28 {
                let next_pos = (self.beat_pos + err).max(self.last_beat_idx as f64);
                self.beat_pos = next_pos;
                if switched {
                    self.slot_kick = [0.0; 4];
                    self.slot_snare = [0.0; 4];
                    self.slot_accent = [0.0; 4];
                }
            } else {
                self.beat_pos = (self.beat_pos + err * 0.35).max(self.last_beat_idx as f64);
            }
        }

        self.sure = self.active_frames >= 220 && self.scores[best] > average * 1.12;
    }
}

/// Fast recency-weighted comb score over onset envelope at period `period` (in 10ms frames).
fn comb_best(onsets: &[f32], period: f32) -> (f32, f32) {
    let n = onsets.len();
    let steps = (period.ceil() as usize).max(1);
    let mut best = (0.0f32, 0.0f32);
    for p in 0..steps {
        let (mut sum, mut wsum, mut x) = (0.0f32, 0.0f32, p as f32);
        while (x as usize) + 1 < n {
            let i = x as usize;
            let w = 0.6 + 0.8 * (x / n as f32);
            let v = onsets[i].max(onsets[i + 1]);
            sum += v * w;
            wsum += w;
            x += period;
        }
        let score = if wsum > 0.0 { sum / wsum } else { 0.0 };
        if score > best.0 {
            best = (score, p as f32);
        }
    }
    best
}

/// Fine comb score with triangular 3-tap kernel and parabolic sub-frame phase peak interpolation.
fn comb_best_fine(onsets: &[f32], pulse: &[f32], period: f32) -> (f32, f32) {
    let n = onsets.len();
    let steps = (period.ceil() as usize).max(1);
    let mut phase_scores = vec![0.0f32; steps];
    let mut best_i = 0usize;
    let mut best_s = f32::NEG_INFINITY;
    for p in 0..steps {
        let (mut sum, mut wsum, mut x) = (0.0f32, 0.0f32, p as f32);
        while (x as usize) + 1 < n {
            let i = x as usize;
            let frac = x - i as f32;
            let o = onsets[i] * (1.0 - frac) + onsets[i + 1] * frac;
            let pu = pulse[i] * (1.0 - frac) + pulse[i + 1] * frac;
            let prev = if i > 0 { 0.35 * (onsets[i - 1] + 0.8 * pulse[i - 1]) } else { 0.0 };
            let next = if i + 2 < n { 0.35 * (onsets[i + 2] + 0.8 * pulse[i + 2]) } else { 0.0 };
            let w = 0.55 + 0.9 * (x / n as f32);
            sum += (o + 0.8 * pu + prev + next) * w;
            wsum += w;
            x += period;
        }
        let s = if wsum > 0.0 { sum / wsum } else { 0.0 };
        phase_scores[p] = s;
        if s > best_s {
            best_s = s;
            best_i = p;
        }
    }
    let y0 = phase_scores[(best_i + steps - 1) % steps];
    let y1 = phase_scores[best_i];
    let y2 = phase_scores[(best_i + 1) % steps];
    let denom = y0 - 2.0 * y1 + y2;
    let offset = if denom.abs() > 1e-6 {
        (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    (best_s, (best_i as f32 + offset).rem_euclid(period))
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
        let pre_start = n.saturating_sub(7);
        let pre_end = n - 2;
        let pre_mean = (pre_start..pre_end).map(|i| self.recent[i]).sum::<f32>() / (pre_end - pre_start).max(1) as f32;
        if peak <= pre_mean * self.impulse_ratio + self.abs_floor * 0.35 {
            return None;
        }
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
            kick: DrumWatch::new(1.95, 1.80, 0.16, 0.42, 11),
            snare: DrumWatch::new(2.0, 1.65, 0.16, 0.095, 7),
            hat: DrumWatch::new(1.85, 1.45, 0.14, 0.038, 7),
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
        let tot_sub = frame.power[SUB] * 3.0;
        let tot_hi = frame.power[HIGH] * 192.0;
        let tot_air = frame.power[AIR] * 384.0;
        let cur_hi_to_sub = tot_hi / (tot_sub + 1e-9);

        let kick_allowed = self.prev_sub_punch > 0.25
            && self.prev_sub_punch >= 0.24 * self.prev_kick_flux
            && self.prev_sub_to_hi > 0.30;
        let snare_sustains = frame.flatness_high > 0.12 && cur_hi_to_sub > 0.010;
        let not_pure_hat = self.prev_air_to_hi < 1.35;
        let snare_allowed = self.prev_flat_hi > 0.14 && self.prev_hi_to_sub > 0.012 && snare_sustains && not_pure_hat;

        let kick = self.kick.push(frame.kick_flux, kick_allowed);
        let mut snare = self.snare.push(frame.snare_flux, snare_allowed);
        if kick.is_some() && snare.is_some() && (self.prev_hi_to_sub < 0.022 || self.prev_snare_flux < 0.12) {
            snare = None;
        }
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
