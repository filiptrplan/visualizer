//! Decides song sections (intro/calm, build-up, pre-drop gap, drop, switch-up) and spectral novelty
//! using only causal audio heard so far, without hardcoded single-master dB assumptions.

use crate::levels::Levels;
use crate::rhythm::{Drum, Hit};
use crate::spectrum::{BandFrame, AIR, HIGH, LOW, MID, NOVELTY_BANDS, SUB};
use std::collections::VecDeque;

/// History length for 8-band profile (800 frames = 8.0 seconds at 100 Hz).
const PROFILE_HISTORY: usize = 800;

pub struct Sections {
    /// True during drops / peak-energy sections.
    pub full: bool,
    /// True during build-ups (risers, snare rolls, high-pass sweeps, pre-drop tension).
    pub building: bool,
    /// Continuous build-up tension, 0 to 1.
    pub build_tension: f32,
    /// Pre-drop silence / tension gap right after a build-up, 0 to 1.
    pub pre_drop: f32,
    /// Decaying impact envelope (0 to 1) triggered when a drop or switch-up lands.
    pub drop_impact: f32,
    /// Single-frame impulse when a drop starts.
    pub drop_now: bool,
    /// Estimated confirmation delay (seconds) of the drop/switch-up that just fired.
    pub event_delay: f32,
    /// Single-frame impulse when a mid-drop switch-up / new drop phrase lands.
    pub switch_up: bool,
    /// Spectral/timbral novelty (0 to 1): peaks at section boundaries, drops, switch-ups, breakdowns.
    pub novelty: f32,
    /// Overall energy relative to the song so far (0 to 1).
    pub energy: f32,

    // Internal tracking state
    loud_for: f32,
    lasting: f32,
    full_for: f32,
    calm_for: f32,
    fakeout_for: f32,
    sub_low_for: f32,
    since_switch: f32,
    build_memory: f32,
    pre_drop_timer: f32,
    /// How long the current gap has lasted, and whether it lasted too long to be one before a drop.
    gap_for: f32,
    gap_spent: bool,
    turnaround_armed: f32,
    /// How long the bass has been back after a build-up, whatever the treble does.
    bass_back_for: f32,
    /// Seconds left in which a drop that was cancelled by a short silence may simply resume.
    may_resume: f32,
    /// How long the bass has been far below the loudest bass of the song.
    bassless_for: f32,

    // Adaptive song-relative loudness & drop baselines
    song_top_full: f32,
    song_top_sub: f32,
    song_top_top: f32,
    drop_full: f32,
    drop_sub: f32,
    drop_top: f32,
    drop_baseline_locked: bool,

    // Smoothed feature trackers for risers, snare rolls, and novelty
    centroid_fast: f32,
    drum_hits_1s: VecDeque<f32>,
    snare_hits_1s: VecDeque<f32>,
    drum_rate_slow: f32,
    profiles: VecDeque<[f32; NOVELTY_BANDS]>,
    centroid_hist: VecDeque<f32>,
    full_hist: VecDeque<f32>,
    novelty_peak_cool: f32,
    time: f32,
}

impl Default for Sections {
    fn default() -> Self {
        Self::new()
    }
}

impl Sections {
    pub fn new() -> Self {
        Self {
            full: false,
            building: false,
            build_tension: 0.0,
            pre_drop: 0.0,
            drop_impact: 0.0,
            drop_now: false,
            event_delay: 0.0,
            switch_up: false,
            novelty: 0.0,
            energy: 0.0,
            loud_for: 0.0,
            lasting: 0.0,
            full_for: 0.0,
            calm_for: 0.0,
            fakeout_for: 0.0,
            sub_low_for: 0.0,
            since_switch: 0.0,
            build_memory: 0.0,
            pre_drop_timer: 0.0,
            gap_for: 0.0,
            gap_spent: false,
            turnaround_armed: 0.0,
            bass_back_for: 0.0,
            may_resume: 0.0,
            bassless_for: 0.0,
            song_top_full: 28.0,
            song_top_sub: 35.0,
            song_top_top: 10.5,
            drop_full: 34.0,
            drop_sub: 42.0,
            drop_top: 14.0,
            drop_baseline_locked: false,
            centroid_fast: 0.35,
            drum_hits_1s: VecDeque::with_capacity(64),
            snare_hits_1s: VecDeque::with_capacity(64),
            drum_rate_slow: 0.0,
            profiles: VecDeque::with_capacity(PROFILE_HISTORY + 2),
            centroid_hist: VecDeque::with_capacity(PROFILE_HISTORY + 2),
            full_hist: VecDeque::with_capacity(PROFILE_HISTORY + 2),
            novelty_peak_cool: 0.0,
            time: 0.0,
        }
    }

    /// Blended top-end loudness (HIGH + AIR) so dark mixes work while vocal-only verses without air stay calm.
    fn top_level(levels: &Levels, from_s: f32, to_s: f32) -> f32 {
        let hi = levels.level(HIGH, from_s, to_s);
        let air = levels.level(AIR, from_s, to_s);
        0.55 * (hi - 3.5) + 0.45 * (air + 4.5)
    }

    /// Combined full-spectrum loudness (dB).
    fn full_level(levels: &Levels, from_s: f32, to_s: f32) -> f32 {
        let sub = levels.level(SUB, from_s, to_s);
        let low = levels.level(LOW, from_s, to_s);
        let mid = levels.level(MID, from_s, to_s);
        let hi = levels.level(HIGH, from_s, to_s);
        let air = levels.level(AIR, from_s, to_s);
        0.30 * sub + 0.25 * low + 0.20 * mid + 0.15 * (hi + 10.0) + 0.10 * (air + 16.0)
    }

    pub fn update(
        &mut self,
        levels: &Levels,
        frame: &BandFrame,
        hits: &[Hit],
        beat: f32,
        heard: f32,
        dt: f32,
    ) {
        self.time += dt;
        self.drop_now = false;
        self.switch_up = false;
        self.drop_impact = (self.drop_impact * (-dt * 2.2).exp()).max(0.0);
        if self.novelty_peak_cool > 0.0 {
            self.novelty_peak_cool = (self.novelty_peak_cool - dt).max(0.0);
        }

        let bar = (beat * 4.0).clamp(1.1, 3.2);

        // Track recent drum and snare hit rates (over 1.2s window).
        for h in hits {
            if matches!(h.drum, Drum::Kick | Drum::Snare | Drum::Hat) {
                self.drum_hits_1s.push_back(self.time);
            }
            if h.drum == Drum::Snare {
                self.snare_hits_1s.push_back(self.time);
            }
        }
        while self.drum_hits_1s.front().is_some_and(|&t| self.time - t > 1.2) {
            self.drum_hits_1s.pop_front();
        }
        while self.snare_hits_1s.front().is_some_and(|&t| self.time - t > 1.2) {
            self.snare_hits_1s.pop_front();
        }
        let drum_rate = self.drum_hits_1s.len() as f32 / 1.2;
        let snare_rate = self.snare_hits_1s.len() as f32 / 1.2;
        let snare_per_beat = snare_rate * beat;
        self.drum_rate_slow += (drum_rate - self.drum_rate_slow) * 0.004;

        // Multi-scale band levels.
        let fast_sub = levels.level(SUB, 0.14, 0.0);
        let fast_top = Self::top_level(levels, 0.14, 0.0);
        let fast_full = Self::full_level(levels, 0.14, 0.0);

        let sub_1bar = levels.level(SUB, bar, 0.0);
        let top_1bar = Self::top_level(levels, bar, 0.0);
        let full_1bar = Self::full_level(levels, bar, 0.0);

        // Update song-relative top references (fast attack, very slow decay).
        if heard > 1.5 {
            if full_1bar > self.song_top_full {
                self.song_top_full += (full_1bar - self.song_top_full) * 0.04;
            } else {
                self.song_top_full += (full_1bar - self.song_top_full) * 0.00012;
            }
            if sub_1bar > self.song_top_sub {
                self.song_top_sub += (sub_1bar - self.song_top_sub) * 0.04;
            } else {
                self.song_top_sub += (sub_1bar - self.song_top_sub) * 0.00012;
            }
            if top_1bar > self.song_top_top {
                self.song_top_top += (top_1bar - self.song_top_top) * 0.04;
            } else {
                self.song_top_top += (top_1bar - self.song_top_top) * 0.00012;
            }
        }
        let target_energy = ((full_1bar - (self.song_top_full - 18.0)) / 18.0).clamp(0.0, 1.0);
        self.energy += (target_energy - self.energy) * 0.05;

        // Track smoothed centroid & history for risers and spectral novelty.
        self.centroid_fast += (frame.centroid - self.centroid_fast) * 0.03;
        self.profiles.push_back(frame.profile);
        if self.profiles.len() > PROFILE_HISTORY {
            self.profiles.pop_front();
        }
        self.centroid_hist.push_back(self.centroid_fast);
        if self.centroid_hist.len() > PROFILE_HISTORY {
            self.centroid_hist.pop_front();
        }
        self.full_hist.push_back(fast_full);
        if self.full_hist.len() > PROFILE_HISTORY {
            self.full_hist.pop_front();
        }

        // Spectral novelty: L2 distance between recent 0.8-bar profile and preceding 3-bar profile.
        let win_new = ((bar * 80.0) as usize).clamp(40, 200);
        let win_old = ((bar * 300.0) as usize).clamp(150, 550);
        let raw_novelty = if self.profiles.len() >= win_new + win_old {
            let n = self.profiles.len();
            let mut mean_new = [0.0f32; NOVELTY_BANDS];
            let mut mean_old = [0.0f32; NOVELTY_BANDS];
            for i in (n - win_new)..n {
                let p = &self.profiles[i];
                for k in 0..NOVELTY_BANDS {
                    mean_new[k] += p[k];
                }
            }
            for i in (n - win_new - win_old)..(n - win_new) {
                let p = &self.profiles[i];
                for k in 0..NOVELTY_BANDS {
                    mean_old[k] += p[k];
                }
            }
            let mut dist2 = 0.0f32;
            for k in 0..NOVELTY_BANDS {
                let d = mean_new[k] / win_new as f32 - mean_old[k] / win_old as f32;
                dist2 += d * d;
            }
            ((dist2.sqrt() - 0.20) / 2.6).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.novelty += (raw_novelty - self.novelty) * 0.08;

        // ---- Build-up & Pre-drop Silence Detection ----
        let c_ago_idx = self.centroid_hist.len().saturating_sub(((bar * 300.0) as usize).clamp(100, 600));
        let centroid_rise = (self.centroid_fast - self.centroid_hist[c_ago_idx]).max(0.0);
        let top_rise = (Self::top_level(levels, bar * 2.0, 0.0)
            - Self::top_level(levels, (bar * 8.0).min(heard), (bar * 2.5).min(heard)))
        .max(0.0);
        let sub_dip = (levels.level(SUB, (bar * 8.0).min(heard), (bar * 2.0).min(heard)) - sub_1bar).max(0.0);

        let snare_cue = ((snare_per_beat - 0.78) / 1.35).clamp(0.0, 1.0);
        let riser_cue = ((centroid_rise - 0.04) / 0.18).clamp(0.0, 1.0) * 0.65
            + ((top_rise - 1.8) / 6.0).clamp(0.0, 1.0) * 0.55;
        let sub_cut_cue = if sub_dip > 1.2 && top_rise > 0.8 && top_1bar > 4.0 {
            ((sub_dip / 5.0).min(1.0) * 0.5 + (top_rise / 4.0).min(1.0) * 0.5).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dry_build_cue = if heard > bar * 4.0
            && sub_1bar < 33.0
            && (snare_per_beat > 0.85 || (centroid_rise > 0.055 && top_rise > 2.2))
        {
            (0.45 + 0.55 * snare_cue.max(riser_cue)).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let raw_build = if !self.full && heard > bar * 2.5 {
            (snare_cue * 0.85 + riser_cue * 0.70 + sub_cut_cue * 0.65)
                .max(dry_build_cue)
                .clamp(0.0, 1.0)
        } else {
            0.0
        };

        // Pre-drop silence / tension gap: sudden energy drop right after a build-up.
        let recent_full_peak = self
            .full_hist
            .iter()
            .rev()
            .skip(15)
            .take(((bar * 250.0) as usize).clamp(80, 400))
            .copied()
            .fold(-30.0f32, f32::max);
        let energy_dropped = recent_full_peak - fast_full > 6.5 && fast_sub < 28.0;
        // A silence that outlasts two bars is the music thinning out, not a breath before a drop.
        self.gap_for = if self.full || (!energy_dropped && self.pre_drop <= 0.0) { 0.0 } else { self.gap_for + dt };
        if self.full || raw_build > 0.35 && !energy_dropped {
            self.gap_spent = false;
        }
        if self.gap_for > bar * 2.0 && !self.gap_spent {
            self.gap_spent = true;
            self.build_memory = 0.0;
            self.pre_drop_timer = 0.0;
        }
        if !self.full && !self.gap_spent && (self.build_memory > 0.25 || self.pre_drop_timer > 0.0) && energy_dropped {
            self.pre_drop_timer = (self.pre_drop_timer + dt).min(4.0);
            self.pre_drop = (self.pre_drop + dt * 3.5).min(1.0);
        } else {
            self.pre_drop_timer = (self.pre_drop_timer - dt * 1.5).max(0.0);
            self.pre_drop = (self.pre_drop - dt * 2.5).max(0.0);
        }

        let target_tension = if self.full {
            0.0
        } else if self.gap_spent {
            0.0
        } else if self.pre_drop > 0.25 {
            self.build_tension.max(0.75)
        } else {
            raw_build
        };
        let b_alpha = if target_tension > self.build_tension || self.gap_spent { 0.06 } else { 0.015 };
        self.build_tension += (target_tension - self.build_tension) * b_alpha;
        if self.build_tension > self.build_memory {
            self.build_memory = self.build_tension;
        } else {
            self.build_memory = (self.build_memory - dt * 0.12).max(0.0);
        }
        self.building = !self.full && (self.build_tension > 0.28 || self.pre_drop > 0.25);

        // ---- Fast Drop Detection ----
        let pre_sub = levels.level(SUB, (bar * 2.5).min(heard), 0.25);
        let pre_top = Self::top_level(levels, (bar * 2.5).min(heard), 0.25);
        let pre_full = Self::full_level(levels, (bar * 2.5).min(heard), 0.25);
        let sub_jump = fast_sub - pre_sub;
        let top_jump = fast_top - pre_top;
        let full_jump = fast_full - pre_full;

        let armed = self.build_memory > 0.25 || self.pre_drop > 0.15;
        let has_kick_or_crash = hits.iter().any(|h| matches!(h.drum, Drum::Kick | Drum::Hat | Drum::Accent));
        let fast_air = levels.level(AIR, 0.16, 0.0);
        let loud_enough = fast_sub > (self.song_top_sub - 10.5).max(31.0)
            && fast_top > (self.song_top_top - 8.5).max(8.5)
            && fast_full > (self.song_top_full - 7.5).max(27.0);

        let armed_impact = armed
            && loud_enough
            && fast_air > 4.5
            && (fast_top > self.song_top_top - 4.5 || self.pre_drop > 0.2)
            && (sub_jump > 4.2 || full_jump > 3.2 || (self.pre_drop > 0.2 && fast_sub > 31.0));
        // Unannounced drop (no build-up beforehand): require strong sub + genuine air/cymbals + big jump
        // so soft verses and vocal swells without full drop percussion do not false-trigger.
        let unannounced_impact = !armed
            && heard > bar * 6.0
            && loud_enough
            && fast_air > 3.5
            && fast_top > 8.8
            && fast_sub > 36.5
            && (drum_rate > 2.2 || has_kick_or_crash)
            && ((full_jump > 5.8 && sub_jump > 5.5) || (full_jump > 1.5 && top_jump > 9.0));

        // Ultra-fast (100 ms) right out of a pre-drop silence gap; slightly longer (360 ms) otherwise
        // to reject brief 1-beat pre-drop fills before the actual drop.
        let confirm_time = if self.pre_drop > 0.20 {
            0.10
        } else if armed {
            0.36
        } else {
            0.22
        };
        self.loud_for = if !self.full && (armed_impact || unannounced_impact || (self.loud_for > 0.0 && loud_enough && fast_air > 4.5)) {
            self.loud_for + dt
        } else {
            0.0
        };

        // Joining in the middle of a very loud, intense drop with dense drums (no jump heard).
        let sustained_drop = !self.full
            && heard > bar * 12.0
            && levels.level(SUB, bar * 2.0, 0.0) > 43.0
            && Self::top_level(levels, bar * 2.0, 0.0) > 16.5
            && drum_rate > 5.5;
        self.lasting = if sustained_drop { self.lasting + dt } else { 0.0 };

        // A dark master has little above 7 kHz even in its drops. After a build-up, bass that comes back
        // from almost nothing and stays for most of a bar with drums is a drop too. In the first 20 bars it
        // is more often the verse coming in, and there is nothing louder yet to compare it with.
        let before = levels.level(SUB, (bar * 5.0).min(heard), (bar * 1.2).min(heard));
        let bass_back = !self.full
            && heard > bar * 20.0
            && self.energy > 0.88
            && (armed || self.bass_back_for > 0.0)
            && levels.level(SUB, 0.35, 0.0) > (self.song_top_sub - 5.0).max(37.0)
            && (before < self.song_top_sub - 9.0 || self.may_resume > 0.0)
            && drum_rate > 1.5;
        self.bass_back_for = if bass_back { self.bass_back_for + dt } else { (self.bass_back_for - dt * 2.0).max(0.0) };
        self.may_resume = (self.may_resume - dt).max(0.0);
        let bass_landed = self.bass_back_for > if self.may_resume > 0.0 { bar * 0.3 } else { bar * 0.6 };

        if !self.full && (self.loud_for >= confirm_time || self.lasting > bar * 8.0 || bass_landed) {
            self.full = true;
            self.drop_now = true;
            self.event_delay = if self.loud_for >= confirm_time { confirm_time + 0.05 } else if bass_landed { bar * 0.6 } else { 0.0 };
            self.bass_back_for = 0.0;
            self.drop_impact = 1.0;
            self.full_for = 0.0;
            self.calm_for = 0.0;
            self.fakeout_for = 0.0;
            self.sub_low_for = 0.0;
            self.bassless_for = 0.0;
            self.since_switch = 0.0;
            self.turnaround_armed = 0.0;
            self.build_tension = 0.0;
            self.build_memory = 0.0;
            self.pre_drop = 0.0;
            self.pre_drop_timer = 0.0;
            self.building = false;
            self.drop_baseline_locked = false;
            // Start with conservative baseline; actual steady drop baseline is learned after crash decays (1.5..3.5s).
            self.drop_full = full_1bar;
            self.drop_sub = sub_1bar;
            self.drop_top = top_1bar;
            self.novelty_peak_cool = bar * 6.0;
        }

        // ---- Inside Drop: Baseline Learning, Switch-Up Detection & Breakdown Exit ----
        if self.full {
            self.full_for += dt;
            self.since_switch += dt;

            // Fakeout / pre-drop fill guard: if sustained silence (>200 ms) hits within 2.3s of entering `full`,
            // it was a pre-drop fill before a silence gap — cancel and re-arm for the real drop!
            if self.full_for < 2.3 && fast_full < self.drop_full - 11.0 && fast_sub < 22.0 {
                self.fakeout_for += dt;
                if self.fakeout_for >= 0.20 {
                    self.full = false;
                    self.loud_for = 0.0;
                    self.fakeout_for = 0.0;
                    self.pre_drop = 0.9;
                    self.may_resume = bar * 4.0;
                    self.build_memory = 0.85;
                    return;
                }
            } else {
                self.fakeout_for = 0.0;
            }

            // A crash or a loud chord without bass under it was no drop. Leaving now also keeps its level from being learned as normal.
            if self.full_for >= 1.6 && self.full_for < 1.6 + 2.0 * dt && levels.level(SUB, 1.3, 0.0) < 33.0 {
                self.full = false;
                self.loud_for = 0.0;
                self.lasting = 0.0;
                return;
            }

            // Learn this drop's true steady-state energy during 1.6s..4.0s (after initial crash cymbal decays!).
            if self.full_for >= 1.6 && self.full_for <= 4.0 {
                if !self.drop_baseline_locked {
                    self.drop_full = full_1bar;
                    self.drop_sub = sub_1bar;
                    self.drop_top = top_1bar;
                    self.drop_baseline_locked = true;
                } else {
                    self.drop_full += (full_1bar - self.drop_full) * 0.04;
                    self.drop_sub += (sub_1bar - self.drop_sub) * 0.04;
                    self.drop_top += (top_1bar - self.drop_top) * 0.04;
                }
            } else if self.full_for > 4.0 && full_1bar >= self.drop_full - 1.8 && top_1bar >= self.drop_top - 2.0 {
                // Only adapt baseline upward or gently while firmly inside the drop (never chase a breakdown down!).
                self.drop_full += (full_1bar - self.drop_full) * 0.002;
                self.drop_sub += (sub_1bar - self.drop_sub) * 0.002;
                self.drop_top += (top_1bar - self.drop_top) * 0.002;
            }

            // Detect brief 1-bar turnaround sub dip inside a drop (classic DnB phrase turnaround before switch-up!).
            let sub_dipped = fast_sub < self.drop_sub - 5.5;
            if sub_dipped && self.since_switch > bar * 5.0 {
                self.turnaround_armed = (self.turnaround_armed + dt).min(4.0);
            } else if self.turnaround_armed > 0.0 {
                self.turnaround_armed = (self.turnaround_armed - dt * 0.22).max(0.0);
            }
            let turnaround_sub_prev = levels.level(SUB, bar * 1.4, 0.18);
            let turnaround_jump = fast_sub - turnaround_sub_prev;
            let turnaround_slam = self.turnaround_armed > 0.18 && turnaround_jump > 4.0 && fast_sub > self.drop_sub - 4.5;

            // Switch-up detection: only fire while sub and full energy are actually slamming (never on a turnaround dip!).
            let drum_surge = drum_rate > self.drum_rate_slow * 1.28 && drum_rate > 2.8;
            let spectral_shift = (raw_novelty > 0.24 && (top_jump > 1.8 || drum_surge))
                || raw_novelty > 0.38;
            if self.since_switch > bar * 7.5
                && self.novelty_peak_cool <= 0.0
                && (turnaround_slam || spectral_shift)
                && fast_full > self.drop_full - 2.8
                && fast_sub > self.drop_sub - 3.5
            {
                self.switch_up = true;
                self.event_delay = 0.14;
                self.drop_impact = 0.85;
                self.since_switch = 0.0;
                self.turnaround_armed = 0.0;
                self.novelty_peak_cool = bar * 7.5;
            }

            // Exit drop when energy genuinely drops into a breakdown/outro (after steady baseline is learned).
            if self.full_for > bar * 3.0 {
                let short_sub = levels.level(SUB, (bar * 1.5).min(self.full_for), 0.0);
                let short_top = Self::top_level(levels, (bar * 1.2).min(self.full_for), 0.0);
                let short_full = Self::full_level(levels, (bar * 1.2).min(self.full_for), 0.0);

                // A 1-bar sub turnaround keeps top-end/drums alive; require sub-only loss to last > 2.5 bars!
                let sub_gone = short_sub < self.drop_sub - 7.5;
                let bassless = levels.level(SUB, bar.min(self.full_for), 0.0) < self.song_top_sub - 13.0;
                self.bassless_for = if bassless { self.bassless_for + dt } else { 0.0 };
                self.sub_low_for = if sub_gone { self.sub_low_for + dt } else { 0.0 };

                let top_dropped = short_top < self.drop_top - 4.2;
                let dropped_overall = short_full < self.drop_full - 4.5 && (short_top < self.drop_top - 2.6 || drum_rate < 1.5);
                let drums_stopped = drum_rate < 0.45 && short_full < self.drop_full - 2.5;
                let pre_drop_cut = fast_full < self.drop_full - 12.0 && fast_sub < 20.0;

                let calm = dropped_overall || top_dropped || drums_stopped || self.sub_low_for > bar * 2.5 || self.bassless_for > bar * 1.5;
                self.calm_for = if calm { self.calm_for + dt } else { 0.0 };
                if self.calm_for > (bar * 0.85).max(0.9) || (pre_drop_cut && self.calm_for > 0.35) {
                    self.full = false;
                    self.lasting = 0.0;
                    self.loud_for = 0.0;
                    self.sub_low_for = 0.0;
                    if pre_drop_cut {
                        self.pre_drop = 0.8;
                        self.build_memory = 0.6;
                    }
                }
            }
        }
    }
}

/// 0 to 1: how much the hills should rise.
pub fn relief(levels: &Levels, bar: f32) -> f32 {
    ((levels.level(LOW, bar * 2., 0.) - 24.) / 14.).clamp(0., 1.)
}
