//! Decides which part of a song is playing, using only what has been heard so far.

use crate::levels::Levels;
use crate::spectrum::{AIR, LOW, SUB};

#[derive(Default)]
pub struct Sections {
    /// The drop, or the loudest part of the song.
    pub full: bool,
    /// The bass has left and the top end is climbing.
    pub building: bool,
    loud_for: f32,
    lasting: f32,
    full_for: f32,
    calm_for: f32,
}

impl Sections {
    /// `beat` is the length of a beat in seconds, `heard` how long music has been playing.
    pub fn update(&mut self, levels: &Levels, beat: f32, heard: f32, dt: f32) {
        let bar = beat * 4.;
        let ago = |band, from: f32, to: f32| levels.level(band, from * bar, to * bar);
        let (air, sub) = (ago(AIR, 0.5, 0.), ago(SUB, 0.5, 0.));
        let jumped = air - ago(AIR, 6., 1.) > 2.5 || sub - ago(SUB, 6., 1.) > 5.;
        let loud = air > 8.6 && sub > 40.5;
        self.loud_for = if !self.full && loud && (jumped || self.loud_for > 0.) { self.loud_for + dt } else { 0. };
        // Joining in the middle of a drop there is no jump to hear, only loudness that lasts.
        self.lasting = if ago(AIR, 2., 0.) > 10. && ago(SUB, 2., 0.) > 41.5 { self.lasting + dt } else { 0. };
        if !self.full && (self.loud_for >= 0.3 || self.lasting > bar * 8.) {
            self.full = true;
            self.full_for = 0.;
            self.calm_for = 0.;
        }
        if self.full {
            self.full_for += dt;
            let calm = ago(AIR, 1.5, 0.) < 6.5 || levels.level(SUB, (bar * 4.).min(self.full_for), 0.) < 36.;
            self.calm_for = if calm { self.calm_for + dt } else { 0. };
            if self.calm_for > bar && self.full_for > bar * 3. {
                self.full = false;
                self.lasting = 0.;
            }
        }
        let sub_dropped = sub < ago(SUB, 12., 2.) - 1.2;
        let climbing = ago(AIR, 6., 1.) > ago(AIR, 16., 8.) + 0.6;
        self.building = !self.full && heard > bar * 16. && sub_dropped && climbing && air > 3.5;
    }
}

/// 0 to 1: how much the hills should rise.
pub fn relief(levels: &Levels, bar: f32) -> f32 {
    ((levels.level(LOW, bar * 2., 0.) - 24.) / 14.).clamp(0., 1.)
}
