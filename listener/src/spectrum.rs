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
    twiddle: Vec<(f32, f32)>,
    bit_reversed: Vec<usize>,
    previous: Vec<f32>,
    bins: [(usize, usize); BANDS],
}

impl Spectrum {
    pub fn new() -> Self {
        let turn = std::f32::consts::TAU / WINDOW as f32;
        let bits = WINDOW.trailing_zeros();
        let to_bin = |hz: f32| (hz * WINDOW as f32 / RATE as f32).round() as usize;
        Self {
            recent: vec![0.; WINDOW],
            window: (0..WINDOW).map(|i| 0.5 - 0.5 * (turn * i as f32).cos()).collect(),
            twiddle: (0..WINDOW / 2).map(|i| ((turn * i as f32).cos(), -(turn * i as f32).sin())).collect(),
            bit_reversed: (0..WINDOW).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect(),
            previous: vec![0.; WINDOW / 2],
            bins: EDGES_HZ.map(|(lo, hi)| (to_bin(lo), to_bin(hi))),
        }
    }

    /// Takes the next `HOP` mono samples. `gain` is the current volume correction.
    pub fn next_frame(&mut self, samples: &[f32], gain: f32) -> BandFrame {
        self.recent.copy_within(samples.len().., 0);
        self.recent[WINDOW - samples.len()..].copy_from_slice(samples);
        let (re, im) = self.transform();
        let mut frame = BandFrame::default();
        for (band, &(lo, hi)) in self.bins.iter().enumerate() {
            let (mut power, mut growth) = (0., 0.);
            for k in lo..hi {
                let p = re[k] * re[k] + im[k] * im[k];
                let loudness = (p.sqrt() * gain * 0.5).ln_1p();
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

    /// Radix-2 FFT of the windowed recent samples.
    fn transform(&self) -> (Vec<f32>, Vec<f32>) {
        let (mut re, mut im) = (vec![0.; WINDOW], vec![0.; WINDOW]);
        for i in 0..WINDOW {
            re[self.bit_reversed[i]] = self.recent[i] * self.window[i];
        }
        let mut len = 2;
        while len <= WINDOW {
            let (half, step) = (len / 2, WINDOW / len);
            for start in (0..WINDOW).step_by(len) {
                for j in 0..half {
                    let (c, s) = self.twiddle[j * step];
                    let (a, b) = (start + j, start + j + half);
                    let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    (re[b], im[b]) = (re[a] - x, im[a] - y);
                    re[a] += x;
                    im[a] += y;
                }
            }
            len *= 2;
        }
        (re, im)
    }
}
