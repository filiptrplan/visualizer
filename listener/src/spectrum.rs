//! Splits the stereo sound into bands, percussive onset features, chroma, and timbre, 100 times a second.

pub const RATE: usize = 48_000;
pub const HOP: usize = RATE / 100;
pub const FRAMES_PER_SECOND: f32 = 100.0;
const WINDOW: usize = 2048;
const HALF: usize = WINDOW / 2;

pub const SUB: usize = 0;
pub const LOW: usize = 1;
pub const MID: usize = 2;
pub const HIGH: usize = 3;
pub const AIR: usize = 4;
pub const BANDS: usize = 5;
const EDGES_HZ: [(f32, f32); BANDS] =
    [(30., 110.), (110., 350.), (350., 2500.), (2500., 7000.), (7000., 16000.)];

/// 8 log-spaced sub-band edges (Hz) used for spectral novelty / switch-up detection.
pub const NOVELTY_BANDS: usize = 8;
const NOVELTY_EDGES_HZ: [f32; NOVELTY_BANDS + 1] =
    [40., 100., 220., 480., 1050., 2300., 5000., 10000., 16500.];

#[derive(Clone, Copy, Default)]
pub struct BandFrame {
    /// Mean power per band, before any volume correction.
    pub power: [f32; BANDS],
    /// How much each band just grew (SuperFlux), measured after volume correction.
    pub flux: [f32; BANDS],
    /// Specialized percussive SuperFlux channels (volume-normalized).
    pub sub_punch_flux: f32,
    pub kick_flux: f32,
    pub snare_flux: f32,
    pub hat_flux: f32,
    /// Instantaneous stereo width, 0 (mono) to 1 (wide stereo).
    pub stereo_width: f32,
    /// Normalized log-frequency spectral centroid (0..1, ~100 Hz to 10 kHz).
    pub centroid: f32,
    /// Spectral flatness in the snare/wire band (1.2-7.5 kHz), 0 (tonal) to 1 (noisy).
    pub flatness_high: f32,
    /// Overall spectral flatness (200 Hz - 10 kHz), 0 to 1.
    pub flatness: f32,
    /// 12 pitch-class energies (C..B, normalized per frame when tonal energy exists).
    pub chroma: [f32; 12],
    /// Melodic pitch contour in 220-2400 Hz (0..1), plus confidence (0..1).
    pub pitch: f32,
    pub pitch_conf: f32,
    /// Tonal energy in vocal formant band (350-3200 Hz), normalized 0..1.
    pub vocal_raw: f32,
    /// Log-energy profile across 8 sub-bands for section novelty / switch-ups.
    pub profile: [f32; NOVELTY_BANDS],
    /// Short-term RMS of the current hop (mono).
    pub rms: f32,
}

pub struct Spectrum {
    recent: Vec<f32>,
    window: Vec<f32>,
    twiddle: Vec<(f32, f32)>,
    bit_reversed: Vec<usize>,
    re: Vec<f32>,
    im: Vec<f32>,
    log_mag: Vec<f32>,
    prev_log: Vec<f32>,
    prev2_log: Vec<f32>,
    bins: [(usize, usize); BANDS],
    novelty_bins: [(usize, usize); NOVELTY_BANDS],
    bin_log_freq: Vec<f32>,
    bin_chroma: Vec<Option<(usize, f32)>>,
    running_rms: f32,
}

impl Spectrum {
    pub fn new() -> Self {
        let turn = std::f32::consts::TAU / WINDOW as f32;
        let bits = WINDOW.trailing_zeros();
        let to_bin = |hz: f32| (hz * WINDOW as f32 / RATE as f32).round().clamp(1., (HALF - 1) as f32) as usize;
        let hz_of = |k: usize| k as f32 * RATE as f32 / WINDOW as f32;
        let novelty_bins = std::array::from_fn(|i| (to_bin(NOVELTY_EDGES_HZ[i]), to_bin(NOVELTY_EDGES_HZ[i + 1]).max(to_bin(NOVELTY_EDGES_HZ[i]) + 1)));
        let bin_log_freq: Vec<f32> = (0..HALF)
            .map(|k| {
                let f = hz_of(k).max(20.);
                ((f.ln() - 100f32.ln()) / (10000f32.ln() - 100f32.ln())).clamp(0., 1.)
            })
            .collect();
        let bin_chroma: Vec<Option<(usize, f32)>> = (0..HALF)
            .map(|k| {
                let f = hz_of(k);
                if (105.0..=2600.0).contains(&f) {
                    let midi = 69.0 + 12.0 * (f / 440.0).log2();
                    let pc = (midi.round() as i32).rem_euclid(12) as usize;
                    // Down-weight bins far from a semitone center so noise doesn't smear chroma.
                    let frac = (midi - midi.round()).abs();
                    let weight = (1.0 - frac * 1.6).max(0.15);
                    Some((pc, weight))
                } else {
                    None
                }
            })
            .collect();

        Self {
            recent: vec![0.; WINDOW],
            window: (0..WINDOW).map(|i| 0.5 - 0.5 * (turn * i as f32).cos()).collect(),
            twiddle: (0..HALF).map(|i| ((turn * i as f32).cos(), -(turn * i as f32).sin())).collect(),
            bit_reversed: (0..WINDOW).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect(),
            re: vec![0.; WINDOW],
            im: vec![0.; WINDOW],
            log_mag: vec![0.; HALF],
            prev_log: vec![0.; HALF],
            prev2_log: vec![0.; HALF],
            bins: EDGES_HZ.map(|(lo, hi)| (to_bin(lo), to_bin(hi))),
            novelty_bins,
            bin_log_freq,
            bin_chroma,
            running_rms: 0.05,
        }
    }

    /// Takes the next `HOP` stereo samples. `gain` is the slow volume correction from `Levels`.
    pub fn next_frame(&mut self, left: &[f32], right: &[f32], gain: f32) -> BandFrame {
        let n = left.len().min(right.len());
        self.recent.copy_within(n.., 0);
        let dst = &mut self.recent[WINDOW - n..];
        let (mut mid_e, mut side_e) = (0.0f32, 0.0f32);
        for i in 0..n {
            let m = 0.5 * (left[i] + right[i]);
            let s = 0.5 * (left[i] - right[i]);
            dst[i] = m;
            mid_e += m * m;
            side_e += s * s;
        }
        let inv_n = 1.0 / n.max(1) as f32;
        mid_e *= inv_n;
        side_e *= inv_n;
        let rms = mid_e.sqrt();
        // Fast attack, slow decay RMS envelope for volume-invariant transient flux.
        let rms_alpha = if rms > self.running_rms { 0.12 } else { 0.0015 };
        self.running_rms += (rms.max(1e-4) - self.running_rms) * rms_alpha;
        // Take max with current frame RMS so the first kick after silence/breakdown is never over-gained.
        let eff_rms = self.running_rms.max(rms).max(0.002);
        let fast_gain = (0.20 / eff_rms).clamp(0.5, 45.0);
        let flux_gain = gain.max(fast_gain * 0.85).min(fast_gain * 2.2);

        let stereo_width = if mid_e + side_e > 1e-8 {
            ((side_e / (mid_e + side_e)).sqrt() * 1.85).clamp(0.0, 1.0)
        } else {
            0.0
        };

        self.transform();

        // Compute log-compressed magnitudes once.
        let mut power_bins = [0.0f32; HALF];
        for k in 1..HALF {
            let p = self.re[k] * self.re[k] + self.im[k] * self.im[k];
            power_bins[k] = p;
            self.log_mag[k] = (p.sqrt() * flux_gain * 0.5).ln_1p();
        }

        // SuperFlux: subtract max of neighboring bins from previous 2 frames to reject vibrato/wobble.
        let mut sflux = [0.0f32; HALF];
        for k in 1..HALF - 1 {
            let prev_max = self.prev_log[k]
                .max(self.prev_log[k - 1])
                .max(self.prev_log[k + 1])
                .max(self.prev2_log[k]);
            sflux[k] = (self.log_mag[k] - prev_max).max(0.0);
        }

        let mut frame = BandFrame {
            stereo_width,
            rms,
            ..BandFrame::default()
        };

        for (band, &(lo, hi)) in self.bins.iter().enumerate() {
            let (mut power, mut growth) = (0.0f32, 0.0f32);
            for k in lo..hi {
                power += power_bins[k];
                growth += sflux[k];
            }
            let width = (hi - lo).max(1) as f32;
            frame.power[band] = power / width;
            frame.flux[band] = growth / width;
        }

        // 8-band log energy profile for spectral novelty.
        for (i, &(lo, hi)) in self.novelty_bins.iter().enumerate() {
            let mut sum = 0.0f32;
            for k in lo..hi {
                sum += power_bins[k];
            }
            let mean = sum / (hi - lo).max(1) as f32;
            frame.profile[i] = (mean.sqrt() * flux_gain * 0.5).ln_1p();
        }

        // Spectral centroid & overall flatness (bins 4..450, ~94 Hz - 10.5 kHz).
        let (mut cent_num, mut cent_den) = (0.0f32, 0.0f32);
        let (mut log_sum_all, mut lin_sum_all, mut cnt_all) = (0.0f32, 0.0f32, 0usize);
        for k in 4..450 {
            let m = power_bins[k].sqrt();
            cent_num += m * self.bin_log_freq[k];
            cent_den += m;
            let p = power_bins[k] + 1e-12;
            log_sum_all += p.ln();
            lin_sum_all += p;
            cnt_all += 1;
        }
        frame.centroid = if cent_den > 1e-6 { cent_num / cent_den } else { 0.0 };
        frame.flatness = if lin_sum_all > 1e-10 {
            ((log_sum_all / cnt_all as f32).exp() / (lin_sum_all / cnt_all as f32)).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // High-mid flatness (1.2 - 7.5 kHz, bins 51..320): discriminates broadband snare wires from tonal synths/vocals.
        let (mut log_sum_hi, mut lin_sum_hi) = (0.0f32, 0.0f32);
        let (hi_lo, hi_hi) = (51usize, 320usize);
        for k in hi_lo..hi_hi {
            let p = power_bins[k] + 1e-12;
            log_sum_hi += p.ln();
            lin_sum_hi += p;
        }
        let hi_n = (hi_hi - hi_lo) as f32;
        frame.flatness_high = if lin_sum_hi > 1e-10 {
            ((log_sum_hi / hi_n).exp() / (lin_sum_hi / hi_n)).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // Specialized drum onset channels:
        // Use sqrt-compressed SuperFlux for kick so sustained 50 Hz sub bass doesn't crush kick punch,
        // and focus on 50-195 Hz (bins 2..9) weighted toward the 70-190 Hz kick attack sweep.
        let mut kick_sub = 0.0f32;
        for k in 2..6 {
            let cur = (power_bins[k].sqrt() * flux_gain * 0.5).sqrt();
            let prev = ((self.prev_log[k].exp() - 1.0).max(0.0))
                .max((self.prev_log[k - 1].exp() - 1.0).max(0.0))
                .max((self.prev_log[k + 1].exp() - 1.0).max(0.0))
                .max((self.prev2_log[k].exp() - 1.0).max(0.0))
                .sqrt();
            kick_sub += (cur - prev).max(0.0);
        }
        kick_sub /= 4.0;
        let mut kick_punch = 0.0f32;
        for k in 3..9 {
            let cur = (power_bins[k].sqrt() * flux_gain * 0.5).sqrt();
            let prev = ((self.prev_log[k].exp() - 1.0).max(0.0))
                .max((self.prev_log[k - 1].exp() - 1.0).max(0.0))
                .max((self.prev_log[k + 1].exp() - 1.0).max(0.0))
                .max((self.prev2_log[k].exp() - 1.0).max(0.0))
                .sqrt();
            kick_punch += (cur - prev).max(0.0);
        }
        kick_punch /= 6.0;
        frame.sub_punch_flux = kick_sub;
        frame.kick_flux = 0.45 * kick_sub + 0.55 * kick_punch;

        // Snare: broadband transient across 1.1-7.5 kHz (bins 47..320) + 165-350 Hz body (bins 7..15),
        // weighted by spectral flatness so tonal synths/vocals/pads do not trigger false snares.
        let snare_wires: f32 = (47..320).map(|k| sflux[k]).sum::<f32>() / 273.0;
        let snare_body: f32 = (7..15).map(|k| sflux[k]).sum::<f32>() / 8.0;
        let flat_weight = ((frame.flatness_high - 0.10) / 0.30).clamp(0.0, 1.0);
        frame.snare_flux = (snare_wires * 1.45 + 0.20 * snare_body) * (0.20 + 0.80 * flat_weight);

        // Hi-hat: crisp high-frequency SuperFlux in 7.0-16 kHz (bins 298..683).
        frame.hat_flux = (298..683).map(|k| sflux[k]).sum::<f32>() / 385.0;

        // Chroma (105 - 2600 Hz) + melodic pitch contour (220 - 2400 Hz) + vocal formant energy (350 - 3200 Hz).
        let mut chroma = [0.0f32; 12];
        let (mut pitch_num, mut pitch_den, mut pitch_peak) = (0.0f32, 0.0f32, 0.0f32);
        let (mut vocal_tonal, mut vocal_total) = (0.0f32, 0.0f32);
        for k in 4..140 {
            let m = power_bins[k].sqrt();
            if let Some((pc, w)) = self.bin_chroma[k] {
                // Local peak emphasis suppresses broadband noise in chroma & melody contour.
                let neighbor = 0.5 * (power_bins[k - 1].sqrt() + power_bins[k + 1].sqrt());
                let tonal = (m - neighbor * 0.85).max(0.0);
                chroma[pc] += tonal * w;
                if (10..105).contains(&k) {
                    // 234 Hz .. 2460 Hz
                    let norm_p = ((k as f32).ln() - 10f32.ln()) / (105f32.ln() - 10f32.ln());
                    pitch_num += tonal * tonal * norm_p;
                    pitch_den += tonal * tonal;
                    pitch_peak = pitch_peak.max(tonal);
                }
                if (15..137).contains(&k) {
                    // 350 Hz .. 3200 Hz vocal formant zone
                    vocal_tonal += tonal;
                    vocal_total += m;
                }
            }
        }
        let chroma_sum: f32 = chroma.iter().sum();
        if chroma_sum > 1e-5 {
            for v in &mut chroma {
                *v /= chroma_sum;
            }
        }
        frame.chroma = chroma;
        if pitch_den > 1e-8 {
            frame.pitch = (pitch_num / pitch_den).clamp(0.0, 1.0);
            frame.pitch_conf = (pitch_peak * flux_gain * 0.08).clamp(0.0, 1.0) * (1.0 - frame.flatness_high).clamp(0.0, 1.0);
        }
        // Vocal raw presence: tonal concentration in 350-3200 Hz, gated by low noise flatness and mid prominence.
        let mid_prom = frame.power[MID] / (frame.power[SUB] * 0.06 + frame.power[MID] + frame.power[AIR] * 2.5 + 1e-8);
        let tonality = if vocal_total > 1e-6 { (vocal_tonal / vocal_total).clamp(0.0, 1.0) } else { 0.0 };
        frame.vocal_raw = (tonality * 2.2 * mid_prom * (1.0 - frame.flatness_high * 1.1).max(0.0)).clamp(0.0, 1.0);

        // Shift log magnitude history.
        self.prev2_log.copy_from_slice(&self.prev_log);
        self.prev_log.copy_from_slice(&self.log_mag);

        frame
    }

    /// In-place radix-2 FFT of the windowed recent samples.
    fn transform(&mut self) {
        self.im.fill(0.0);
        for i in 0..WINDOW {
            self.re[self.bit_reversed[i]] = self.recent[i] * self.window[i];
        }
        let mut len = 2;
        while len <= WINDOW {
            let (half, step) = (len / 2, WINDOW / len);
            for start in (0..WINDOW).step_by(len) {
                for j in 0..half {
                    let (c, s) = self.twiddle[j * step];
                    let (a, b) = (start + j, start + j + half);
                    let (rb, ib) = (self.re[b], self.im[b]);
                    let (x, y) = (rb * c - ib * s, rb * s + ib * c);
                    self.re[b] = self.re[a] - x;
                    self.im[b] = self.im[a] - y;
                    self.re[a] += x;
                    self.im[a] += y;
                }
            }
            len *= 2;
        }
    }
}
