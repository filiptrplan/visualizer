//! Everything heard, put together: samples go in, one `Heard` comes out for each 10 ms.

use crate::levels::Levels;
use crate::musical::{Musical, MusicalState};
use crate::rhythm::{BeatState, Drum, Drums, Hit, Tempo};
use crate::sections::{relief, Sections};
use crate::spectrum::{Spectrum, AIR, BANDS, FRAMES_PER_SECOND, LOW, MID, SUB};
use std::fmt::Write;

pub struct Heard {
    pub music: bool,
    pub bpm: f32,
    pub sure_of_tempo: bool,
    pub beat_state: BeatState,
    pub musical: MusicalState,
    pub full: bool,
    pub building: bool,
    pub build_tension: f32,
    pub pre_drop: f32,
    pub drop_impact: f32,
    pub drop_now: bool,
    pub switch_up: bool,
    pub novelty: f32,
    pub energy: f32,
    pub gain_db: f32,
    /// Slow levels, 0 to 1.
    pub sub: f32,
    pub relief: f32,
    pub density: f32,
    /// Fast signals, 0 to 1.
    pub bass: f32,
    pub swell: f32,
    pub melody: f32,
    pub bands: [f32; BANDS],
    pub hits: Vec<Hit>,
}

pub struct Hearing {
    spectrum: Spectrum,
    levels: Levels,
    tempo: Tempo,
    drums: Drums,
    sections: Sections,
    musical: Musical,
    heard_seconds: f32,
    bass: f32,
    swell: f32,
    melody: f32,
    usual_mid: f32,
}

impl Hearing {
    pub fn new() -> Self {
        Self {
            spectrum: Spectrum::new(),
            levels: Levels::new(),
            tempo: Tempo::new(),
            drums: Drums::new(),
            sections: Sections::default(),
            musical: Musical::new(),
            heard_seconds: 0.,
            bass: 0.,
            swell: 0.,
            melody: 0.,
            usual_mid: 20.,
        }
    }

    pub fn next_frame(&mut self, left: &[f32], right: &[f32]) -> Heard {
        let frame = self.spectrum.next_frame(left, right, self.levels.gain());
        self.levels.push(&frame);
        let dt = 1. / FRAMES_PER_SECOND;
        let quiet = self.levels.seconds_quiet();
        let music = self.heard_seconds > 0. && quiet < 1.5 || quiet == 0.;
        // Silence teaches nothing, so everything holds still until the music returns.
        let mut hits = Vec::new();
        let mut beat_state = self.tempo.state;
        beat_state.beat = false;
        beat_state.downbeat = false;
        if music {
            self.heard_seconds += dt;
            hits = self.drums.push(&frame);
            beat_state = self.tempo.push(&frame, &hits);
            self.sections.update(&self.levels, &frame, &hits, self.tempo.beat_seconds(), self.heard_seconds, dt);
            if self.sections.drop_now || self.sections.switch_up {
                self.tempo.anchor_phrase(self.sections.event_delay);
            }
        }
        let musical = self.musical.push(&frame, &self.levels, music);
        self.follow_bass_and_melody(&frame);
        let bar = self.tempo.beat_seconds() * 4.;
        Heard {
            music,
            bpm: self.tempo.bpm,
            sure_of_tempo: self.tempo.sure,
            beat_state,
            musical,
            full: self.sections.full,
            building: self.sections.building,
            build_tension: self.sections.build_tension,
            pre_drop: self.sections.pre_drop,
            drop_impact: self.sections.drop_impact,
            drop_now: self.sections.drop_now,
            switch_up: self.sections.switch_up,
            novelty: self.sections.novelty,
            energy: self.sections.energy,
            gain_db: self.levels.gain_db(),
            sub: ((self.levels.level(SUB, bar / 2., 0.) - 20.) / 28.).clamp(0., 1.),
            relief: relief(&self.levels, bar),
            density: ((self.levels.level(AIR, bar, 0.) + 14.) / 28.).clamp(0., 1.),
            bass: self.bass,
            swell: self.swell,
            melody: self.melody,
            bands: std::array::from_fn(|b| self.levels.against_loudest(&frame, b)),
            hits,
        }
    }

    fn follow_bass_and_melody(&mut self, frame: &crate::spectrum::BandFrame) {
        let rumble = ((self.levels.of_frame(frame, SUB) - 32.) / 17.).clamp(0., 1.).powf(1.6);
        let wobble = ((self.levels.of_frame(frame, LOW) - 26.) / 16.).clamp(0., 1.);
        let bass = rumble * (0.45 + 0.55 * wobble);
        self.bass += (bass - self.bass) * if bass > self.bass { 0.45 } else { 0.10 };
        self.swell += (self.bass - self.swell) * 0.012;
        let mid = self.levels.of_frame(frame, MID).max(-30.);
        self.usual_mid += (mid - self.usual_mid) * 0.003;
        self.melody += (((mid - self.usual_mid - 1.) / 9.).clamp(0., 1.) - self.melody) * 0.02;
    }
}

impl Heard {
    pub fn to_json(&self) -> String {
        let bs = &self.beat_state;
        let ms = &self.musical;
        let mut out = format!(
            "{{\"music\":{},\"bpm\":{:.2},\"sure\":{},\"beatPhase\":{:.3},\"beat\":{},\"downbeat\":{},\"beatInBar\":{},\"barPhase\":{:.3},\"barCount\":{},\"phrase8\":{:.3},\"phrase16\":{:.3},\"halfTime\":{},\"full\":{},\"build\":{},\"buildTension\":{:.3},\"preDrop\":{:.3},\"dropImpact\":{:.3},\"drop\":{},\"switchUp\":{},\"novelty\":{:.3},\"energy\":{:.3},\"wobble\":{:.3},\"wobbleRate\":{:.2},\"tonalHue\":{:.3},\"key\":{},\"minor\":{},\"chordChange\":{:.3},\"pitch\":{:.3},\"vocal\":{:.3},\"width\":{:.3},\"brightness\":{:.3},\"gain\":{:.1},\"sub\":{:.3},\"relief\":{:.3},\"density\":{:.3},\"bass\":{:.3},\"swell\":{:.3},\"melody\":{:.3},\"bands\":[",
            self.music, self.bpm, self.sure_of_tempo, bs.beat_phase, bs.beat, bs.downbeat, bs.beat_in_bar, bs.bar_phase,
            bs.bar_count, bs.phrase8, bs.phrase16, bs.half_time, self.full, self.building, self.build_tension, self.pre_drop,
            self.drop_impact, self.drop_now, self.switch_up, self.novelty, self.energy, ms.wobble, ms.wobble_rate,
            ms.tonal_hue, ms.key, ms.minor, ms.chord_change, ms.pitch, ms.vocal, ms.width, ms.brightness,
            self.gain_db, self.sub, self.relief, self.density, self.bass, self.swell, self.melody
        );
        for (i, level) in self.bands.iter().enumerate() {
            let _ = write!(out, "{}{level:.3}", if i > 0 { "," } else { "" });
        }
        out.push_str("],\"hits\":[");
        for (i, hit) in self.hits.iter().enumerate() {
            let name = match hit.drum {
                Drum::Kick => "kicks",
                Drum::Snare => "snares",
                Drum::Hat => "hats",
                Drum::Accent => "accents",
            };
            let ago = hit.frames_ago as f32 / FRAMES_PER_SECOND;
            let _ = write!(out, "{}[\"{name}\",{ago:.2},{:.2}]", if i > 0 { "," } else { "" }, hit.strength);
        }
        out.push_str("]}");
        out
    }
}
