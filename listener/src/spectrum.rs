//! Splits the sound into five bands, 100 times a second.

pub const RATE: usize = 48_000;
pub const HOP: usize = RATE / 100;
pub const FRAMES_PER_SECOND: f32 = 100.0;
const WINDOW: usize = 2048;

pub const SUB: usize = 0;
pub const LOW: usize = 1;
pub const MID: usize = 2;
pub const HIGH: usize = 3;
pub const AIR: usize = 4;
pub const BANDS: usize = 5;
const EDGES_HZ: [(f32, f32); BANDS] =
    [(30., 110.), (110., 350.), (350., 2500.), (2500., 7000.), (7000., 16000.)];

#[derive(Clone, Copy, Default)]
pub struct BandFrame {
    /// Mean power per band, before any volume correction.
    pub power: [f32; BANDS],
    /// How much each band just grew, measured after volume correction.
    pub flux: [f32; BANDS],
}

pub struct Spectrum {
    recent: Vec<f32>,
    window: Vec<f32>,
    stage_twiddle: Vec<Vec<(f32, f32)>>,
    unpack_twiddle: Vec<(f32, f32)>,
    bit_reversed: Vec<usize>,
    re: Vec<f32>,
    im: Vec<f32>,
    previous: Vec<f32>,
    bins: [(usize, usize); BANDS],
}

impl Spectrum {
    pub fn new() -> Self {
        let half = WINDOW / 2;
        let turn = std::f32::consts::TAU / WINDOW as f32;
        let half_turn = std::f32::consts::TAU / half as f32;
        let bits = half.trailing_zeros();
        let to_bin = |hz: f32| (hz * WINDOW as f32 / RATE as f32).round() as usize;
        let mut stage_twiddle = Vec::new();
        let mut len = 8;
        while len <= half {
            let (span, step) = (len / 2, half / len);
            stage_twiddle.push(
                (0..span)
                    .map(|j| {
                        let a = half_turn * (j * step) as f32;
                        (a.cos(), -a.sin())
                    })
                    .collect(),
            );
            len *= 2;
        }
        Self {
            recent: vec![0.; WINDOW],
            window: (0..WINDOW).map(|i| 0.5 - 0.5 * (turn * i as f32).cos()).collect(),
            stage_twiddle,
            unpack_twiddle: (0..half).map(|i| ((turn * i as f32).cos(), -(turn * i as f32).sin())).collect(),
            bit_reversed: (0..half).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect(),
            re: vec![0.; half],
            im: vec![0.; half],
            previous: vec![0.; half],
            bins: EDGES_HZ.map(|(lo, hi)| (to_bin(lo), to_bin(hi))),
        }
    }

    /// Takes the next `HOP` mono samples. `gain` is the current volume correction.
    pub fn next_frame(&mut self, samples: &[f32], gain: f32) -> BandFrame {
        self.recent.copy_within(samples.len().., 0);
        self.recent[WINDOW - samples.len()..].copy_from_slice(samples);
        self.transform_half();
        let half = WINDOW / 2;
        let mut frame = BandFrame::default();
        let scale = gain * 0.5;
        for (band, &(lo, hi)) in self.bins.iter().enumerate() {
            let (mut power, mut growth) = (0., 0.);
            for k in lo..hi {
                // Unpack the k-th bin of the real 2048-pt FFT from the packed 1024-pt complex FFT.
                let (xr, xi) = if k == 0 {
                    (self.re[0] + self.im[0], 0.)
                } else {
                    let mk = half - k;
                    let (ar, ai) = (self.re[k], self.im[k]);
                    let (br, bi) = (self.re[mk], -self.im[mk]);
                    let (er, ei) = (0.5 * (ar + br), 0.5 * (ai + bi));
                    let (or, oi) = (0.5 * (ai - bi), -0.5 * (ar - br));
                    let (c, s) = self.unpack_twiddle[k];
                    (er + or * c - oi * s, ei + or * s + oi * c)
                };
                let p = xr * xr + xi * xi;
                let loudness = (p.sqrt() * scale).ln_1p();
                power += p;
                growth += (loudness - self.previous[k]).max(0.);
                self.previous[k] = loudness;
            }
            let width = (hi - lo) as f32;
            frame.power[band] = power / width;
            frame.flux[band] = growth / width;
        }
        frame
    }

    /// 1024-point complex radix-2 FFT of even/odd packed real samples.
    fn transform_half(&mut self) {
        let half = WINDOW / 2;
        for i in 0..half {
            let dst = self.bit_reversed[i];
            self.re[dst] = self.recent[2 * i] * self.window[2 * i];
            self.im[dst] = self.recent[2 * i + 1] * self.window[2 * i + 1];
        }
        // Stage len = 2: twiddle is (1, 0).
        for start in (0..half).step_by(2) {
            let (ar, ai) = (self.re[start], self.im[start]);
            let (br, bi) = (self.re[start + 1], self.im[start + 1]);
            self.re[start] = ar + br;
            self.im[start] = ai + bi;
            self.re[start + 1] = ar - br;
            self.im[start + 1] = ai - bi;
        }
        // Stage len = 4: twiddles are (1, 0) and (0, -1).
        for start in (0..half).step_by(4) {
            let (ar, ai) = (self.re[start], self.im[start]);
            let (br, bi) = (self.re[start + 2], self.im[start + 2]);
            self.re[start] = ar + br;
            self.im[start] = ai + bi;
            self.re[start + 2] = ar - br;
            self.im[start + 2] = ai - bi;
            let (ar, ai) = (self.re[start + 1], self.im[start + 1]);
            let (br, bi) = (self.re[start + 3], self.im[start + 3]);
            // (br + i*bi) * (0 - i) = bi - i*br
            self.re[start + 1] = ar + bi;
            self.im[start + 1] = ai - br;
            self.re[start + 3] = ar - bi;
            self.im[start + 3] = ai + br;
        }
        for tw in &self.stage_twiddle {
            let span = tw.len();
            let len = span * 2;
            for start in (0..half).step_by(len) {
                let (re_lo, re_hi) = self.re[start..start + len].split_at_mut(span);
                let (im_lo, im_hi) = self.im[start..start + len].split_at_mut(span);
                for j in 0..span {
                    let (c, s) = tw[j];
                    let (br, bi) = (re_hi[j], im_hi[j]);
                    let (x, y) = (br * c - bi * s, br * s + bi * c);
                    let (ar, ai) = (re_lo[j], im_lo[j]);
                    re_hi[j] = ar - x;
                    im_hi[j] = ai - y;
                    re_lo[j] = ar + x;
                    im_lo[j] = ai + y;
                }
            }
        }
    }
}
