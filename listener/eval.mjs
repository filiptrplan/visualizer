#!/usr/bin/env node
// Offline evaluation harness for listener (--offline) and style-lab/analyse.js.
// Synthesizes stereo 48 kHz f32le test tracks with exact ground truth, plus evaluates
// songs/distance-buunshin-remix.mp3 (and a quiet-volume copy). Zero audio output.

import { spawnSync } from 'child_process';
import path from 'path';
import fs from 'fs';
import { fileURLToPath } from 'url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, '..');
const LISTENER = path.join(__dirname, 'target', 'release', 'listener');
const REAL_SONG = path.join(ROOT, 'songs', 'distance-buunshin-remix.mp3');
const RATE = 48000;
const TAU = Math.PI * 2;

// Deterministic PRNG (Mulberry32) so synthetic tracks are 100% reproducible.
function makeRng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6D2B79F5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// ---- Stereo 48 kHz synthesizer primitives ----
class Synth {
  constructor(seconds, seed = 42) {
    this.seconds = seconds;
    this.n = Math.floor(seconds * RATE);
    this.l = new Float32Array(this.n);
    this.r = new Float32Array(this.n);
    this.rng = makeRng(seed);
  }

  addSample(i, vl, vr) {
    if (i >= 0 && i < this.n) {
      this.l[i] += vl;
      this.r[i] += vr;
    }
  }

  // Punchy electronic kick: fast pitch sweep 170->50 Hz + short click transient.
  kick(t, amp = 0.85, f0 = 165, f1 = 50, dur = 0.16) {
    const start = Math.round(t * RATE);
    const len = Math.round(dur * RATE);
    let phase = 0;
    for (let i = 0; i < len; i++) {
      const dt = i / RATE;
      const env = Math.exp(-dt * 24) * (1 - Math.exp(-dt * 900));
      const f = f1 + (f0 - f1) * Math.exp(-dt * 55);
      phase += (TAU * f) / RATE;
      const click = dt < 0.008 ? Math.sin(TAU * 2800 * dt) * Math.exp(-dt * 400) * 0.28 : 0;
      const v = (Math.sin(phase) * env + click) * amp;
      this.addSample(start + i, v, v);
    }
  }

  // Electronic snare: ~200 Hz body + high-passed broadband wire noise burst.
  snare(t, amp = 0.75, dur = 0.17) {
    const start = Math.round(t * RATE);
    const len = Math.round(dur * RATE);
    let lp = 0, hpPrev = 0, prevIn = 0;
    for (let i = 0; i < len; i++) {
      const dt = i / RATE;
      const bodyEnv = Math.exp(-dt * 32) * (1 - Math.exp(-dt * 1200));
      const body = Math.sin(TAU * (195 + 65 * Math.exp(-dt * 90)) * dt) * bodyEnv * 0.55;
      const raw = this.rng() * 2 - 1;
      // 1st-order high-pass ~1.2 kHz for crisp snare wires
      hpPrev = 0.85 * (hpPrev + raw - prevIn);
      prevIn = raw;
      lp += (hpPrev - lp) * 0.45;
      const noiseEnv = Math.exp(-dt * 22) * (1 - Math.exp(-dt * 1400));
      const stereo = (this.rng() * 2 - 1) * 0.12 * noiseEnv;
      const v = (body + lp * noiseEnv * 0.95) * amp;
      this.addSample(start + i, v + stereo * amp, v - stereo * amp);
    }
  }

  // Crisp hi-hat: high-pass filtered noise >7 kHz + metallic partials.
  hat(t, amp = 0.32, dur = 0.055, pan = 0) {
    const start = Math.round(t * RATE);
    const len = Math.round(dur * RATE);
    let hp1 = 0, p1 = 0, hp2 = 0, p2 = 0;
    const gl = Math.cos((pan + 1) * Math.PI * 0.25);
    const gr = Math.sin((pan + 1) * Math.PI * 0.25);
    for (let i = 0; i < len; i++) {
      const dt = i / RATE;
      const raw = this.rng() * 2 - 1;
      hp1 = 0.55 * (hp1 + raw - p1); p1 = raw;
      hp2 = 0.55 * (hp2 + hp1 - p2); p2 = hp1;
      const metal = (Math.sin(TAU * 8430 * dt) + Math.sin(TAU * 10710 * dt) + Math.sin(TAU * 12950 * dt)) * 0.15;
      const env = Math.exp(-dt / (dur * 0.35)) * (1 - Math.exp(-dt * 2000));
      const v = (hp2 * 1.1 + metal) * env * amp;
      this.addSample(start + i, v * gl, v * gr);
    }
  }

  // Sustained sub bass or LFO-wobbled Reese bass over [t0, t1].
  bass(t0, t1, { freq = 55, amp = 0.42, wobbleHz = 0, wobbleDepth = 0, reese = 0, stereo = 0, sidechainTimes = [] } = {}) {
    const i0 = Math.max(0, Math.round(t0 * RATE));
    const i1 = Math.min(this.n, Math.round(t1 * RATE));
    let scIdx = 0;
    let ph1 = 0, ph2 = 0, ph3 = 0;
    for (let i = i0; i < i1; i++) {
      const t = i / RATE;
      const edge = Math.min(1, (t - t0) / 0.03, (t1 - t) / 0.04);
      while (scIdx + 1 < sidechainTimes.length && sidechainTimes[scIdx + 1] <= t) scIdx++;
      let duck = 1;
      if (scIdx < sidechainTimes.length && t >= sidechainTimes[scIdx]) {
        const since = t - sidechainTimes[scIdx];
        if (since < 0.16) duck = 0.18 + 0.82 * (since / 0.16);
      }
      const lfo = wobbleHz > 0 ? 0.5 + 0.5 * Math.sin(TAU * wobbleHz * (t - t0)) : 1;
      const mod = 1 - wobbleDepth + wobbleDepth * lfo;
      ph1 += (TAU * freq) / RATE;
      ph2 += (TAU * (freq * 2.008)) / RATE;
      ph3 += (TAU * (freq * 1.992)) / RATE;
      const sub = Math.sin(ph1);
      // Reese / neuro harmonics modulated by LFO
      const h2 = Math.sin(ph2) + Math.sin(ph3);
      const h3 = Math.sin(ph1 * 3 + 1.2 * lfo) * 0.55 + Math.sin(ph1 * 5) * 0.25 * lfo;
      const hAir = Math.sin(ph1 * 11) * 0.04 * lfo;
      const mid = (sub + reese * (0.45 * h2 * mod + 0.35 * h3 * mod + hAir)) * amp * edge * duck * (0.55 + 0.45 * mod);
      const side = reese * stereo * 0.45 * (Math.sin(ph2) - Math.sin(ph3)) * mod * amp * edge * duck;
      this.addSample(i, mid + side, mid - side);
    }
  }

  // Smooth atmospheric pad (chord of sines/triangles, gentle envelope).
  pad(t0, t1, freqs, amp = 0.14, stereo = 0.35) {
    const i0 = Math.max(0, Math.round(t0 * RATE));
    const i1 = Math.min(this.n, Math.round(t1 * RATE));
    for (let i = i0; i < i1; i++) {
      const t = i / RATE;
      const edge = Math.min(1, (t - t0) / 0.35, (t1 - t) / 0.35);
      let vl = 0, vr = 0;
      for (let k = 0; k < freqs.length; k++) {
        const f = freqs[k];
        const s1 = Math.sin(TAU * f * t + k);
        const s2 = Math.sin(TAU * (f * 1.003) * t + k * 2.1);
        vl += s1 * (1 - stereo * 0.3) + s2 * stereo * 0.3;
        vr += s2 * (1 - stereo * 0.3) + s1 * stereo * 0.3;
      }
      const scale = (amp * edge) / freqs.length;
      this.addSample(i, vl * scale, vr * scale);
    }
  }

  // Build-up riser: upward pitch/noise sweep over [t0, t1].
  riser(t0, t1, amp = 0.28) {
    const i0 = Math.max(0, Math.round(t0 * RATE));
    const i1 = Math.min(this.n, Math.round(t1 * RATE));
    let phase = 0, hp = 0, prev = 0;
    for (let i = i0; i < i1; i++) {
      const u = (i - i0) / Math.max(1, i1 - i0);
      const f = 220 * Math.pow(24, u); // 220 Hz -> ~5.3 kHz
      phase += (TAU * f) / RATE;
      const raw = this.rng() * 2 - 1;
      const alpha = 0.96 - 0.55 * u;
      hp = alpha * (hp + raw - prev); prev = raw;
      const env = Math.pow(u, 1.5) * Math.min(1, (1 - u) * 35);
      const v = (Math.sin(phase) * 0.45 + Math.sin(phase * 2) * 0.2 + hp * 0.8) * env * amp;
      const w = Math.sin(u * 25) * 0.2 * v;
      this.addSample(i, v + w, v - w);
    }
  }

  // Drop impact crash cymbal / high-energy shimmer.
  crash(t, amp = 0.35, dur = 1.4) {
    const start = Math.round(t * RATE);
    const len = Math.round(dur * RATE);
    let hp = 0, p = 0;
    for (let i = 0; i < len; i++) {
      const dt = i / RATE;
      const raw = this.rng() * 2 - 1;
      hp = 0.7 * (hp + raw - p); p = raw;
      const env = Math.exp(-dt * 2.5) * (1 - Math.exp(-dt * 600));
      const v = hp * env * amp;
      const side = (this.rng() * 2 - 1) * env * amp * 0.25;
      this.addSample(start + i, v + side, v - side);
    }
  }

  // Formant-filtered melodic lead / vocal-like synth.
  vocalNote(t0, t1, f0, amp = 0.20) {
    const i0 = Math.max(0, Math.round(t0 * RATE));
    const i1 = Math.min(this.n, Math.round(t1 * RATE));
    let ph = 0;
    for (let i = i0; i < i1; i++) {
      const t = i / RATE;
      const edge = Math.min(1, (t - t0) / 0.04, (t1 - t) / 0.06);
      const vib = 1 + 0.008 * Math.sin(TAU * 5.5 * t);
      const syll = 0.65 + 0.35 * Math.sin(TAU * 4.2 * (t - t0));
      ph += (TAU * f0 * vib) / RATE;
      // Approximate vowel formants around ~650 Hz and ~1600 Hz via harmonic weighting
      let v = 0;
      for (let h = 1; h <= 8; h++) {
        const fh = f0 * h;
        const w1 = Math.exp(-Math.pow((fh - 700) / 260, 2));
        const w2 = 0.7 * Math.exp(-Math.pow((fh - 1800) / 420, 2));
        v += Math.sin(ph * h) * (0.25 / h + w1 + w2);
      }
      const s = v * 0.25 * amp * edge * syll;
      this.addSample(i, s, s);
    }
  }

  // Pink-ish ambient background noise.
  noise(t0, t1, amp = 0.025) {
    const i0 = Math.max(0, Math.round(t0 * RATE));
    const i1 = Math.min(this.n, Math.round(t1 * RATE));
    let b0 = 0, b1 = 0, b2 = 0;
    for (let i = i0; i < i1; i++) {
      const w = this.rng() * 2 - 1;
      b0 = 0.997 * b0 + w * 0.03;
      b1 = 0.985 * b1 + w * 0.05;
      b2 = 0.950 * b2 + w * 0.12;
      const v = (b0 + b1 + b2) * amp;
      this.addSample(i, v, v);
    }
  }

  // Soft limiter + optional global gain scaling, returns stereo interleaved f32le Buffer.
  toBuffer(gain = 1.0) {
    const out = new Float32Array(this.n * 2);
    for (let i = 0; i < this.n; i++) {
      out[i * 2] = Math.tanh(this.l[i] * 0.9) * gain;
      out[i * 2 + 1] = Math.tanh(this.r[i] * 0.9) * gain;
    }
    return Buffer.from(out.buffer);
  }

  toMono(gain = 1.0) {
    const out = new Float32Array(this.n);
    for (let i = 0; i < this.n; i++) {
      out[i] = (Math.tanh(this.l[i] * 0.9) + Math.tanh(this.r[i] * 0.9)) * 0.5 * gain;
    }
    return out;
  }
}

function makeBeatGrid(bpm, start, end) {
  const beat = 60 / bpm;
  const beats = [], downbeats = [];
  for (let i = 0; ; i++) {
    const t = start + i * beat;
    if (t >= end) break;
    beats.push(t);
    if (i % 4 === 0) downbeats.push(t);
  }
  return { beat, bar: beat * 4, beats, downbeats };
}

// ---- Test Track Generators ----
function genDnbStandard() {
  const bpm = 174, beat = 60 / bpm, bar = beat * 4;
  const totalBars = 48; // ~66.2s
  const dur = totalBars * bar;
  const s = new Synth(dur, 101);
  const grid = makeBeatGrid(bpm, 0, dur);
  const kicks = [], snares = [], hats = [];
  const barT = b => b * bar;

  // Bars 0-8: calm intro pad (no drums)
  s.pad(barT(0), barT(8), [110, 165, 220, 261.6], 0.16, 0.4);
  // Bars 8-16: verse (soft drums + steady sub + vocal melody)
  s.pad(barT(8), barT(16), [110, 165, 220, 329.6], 0.14, 0.35);
  s.bass(barT(8), barT(16), { freq: 55, amp: 0.34 });
  for (let b = 8; b < 16; b++) {
    const t0 = barT(b);
    s.kick(t0, 0.55); kicks.push(t0);
    s.snare(t0 + beat, 0.48); snares.push(t0 + beat);
    s.kick(t0 + 2.5 * beat, 0.50); kicks.push(t0 + 2.5 * beat);
    s.snare(t0 + 3 * beat, 0.48); snares.push(t0 + 3 * beat);
    for (let h = 0; h < 8; h++) { const th = t0 + h * 0.5 * beat; s.hat(th, 0.14); hats.push(th); }
    s.vocalNote(t0 + 0.5 * beat, t0 + 3.2 * beat, b % 2 === 0 ? 440 : 523.25, 0.18);
  }
  // Bars 16-24: build-up (riser + accelerating snare roll + 2-beat pre-drop silence at bar 23.5..24)
  s.pad(barT(16), barT(23.5), [146.8, 220, 293.7, 349.2], 0.18, 0.25);
  s.riser(barT(16), barT(23.5), 0.34);
  for (let b = 16; b < 23; b++) {
    const stepBeats = b < 18 ? 1 : b < 20 ? 0.5 : b < 22 ? 0.25 : 0.125;
    for (let x = 0; x < 4; x += stepBeats) {
      const ts = barT(b) + x * beat;
      s.snare(ts, 0.42 + 0.35 * ((b - 16) / 7));
      if (stepBeats >= 0.25) snares.push(ts);
    }
  }
  // Bar 23 beats 0..2: fast roll, beats 2..4: SILENCE before drop!
  for (let x = 0; x < 2; x += 0.25) { s.snare(barT(23) + x * beat, 0.72); snares.push(barT(23) + x * beat); }

  // Bars 24-40: DROP (24-32 phrase 1, 32-40 switch-up with different bass wobble + groove)
  s.crash(barT(24), 0.42, 1.5);
  s.crash(barT(32), 0.36, 1.2);
  const dropKicks = [];
  for (let b = 24; b < 40; b++) {
    const t0 = barT(b);
    const k1 = t0, k2 = t0 + (b < 32 ? 2.5 : 2.25) * beat;
    s.kick(k1, 0.92); kicks.push(k1); dropKicks.push(k1);
    s.kick(k2, 0.85); kicks.push(k2); dropKicks.push(k2);
    s.snare(t0 + beat, 0.85); snares.push(t0 + beat);
    s.snare(t0 + 3 * beat, 0.85); snares.push(t0 + 3 * beat);
    for (let h = 0; h < 8; h++) {
      const th = t0 + h * 0.5 * beat;
      s.hat(th, h % 2 === 0 ? 0.36 : 0.24, 0.05, h % 2 === 0 ? -0.25 : 0.25);
      hats.push(th);
    }
  }
  s.bass(barT(24), barT(32), { freq: 55, amp: 0.65, wobbleHz: bpm / 60 * 0.5, wobbleDepth: 0.55, reese: 0.85, stereo: 0.9, sidechainTimes: dropKicks });
  s.bass(barT(32), barT(40), { freq: 65.4, amp: 0.68, wobbleHz: bpm / 60 * 2.0, wobbleDepth: 0.80, reese: 1.15, stereo: 1.0, sidechainTimes: dropKicks });
  s.pad(barT(32), barT(40), [261.6, 329.6, 392.0, 523.3], 0.16, 0.8);

  // Bars 40-48: calm breakdown (pad only, no drums!)
  s.pad(barT(40), barT(48), [110, 165, 220, 261.6], 0.15, 0.5);

  return {
    name: 'dnb_174_standard',
    synth: s,
    gain: 1.0,
    bpmTimeline: [[0, dur, bpm]],
    beats: grid.beats,
    downbeats: grid.downbeats,
    kicks, snares, hats,
    drops: [{ start: barT(24), end: barT(40) }],
    builds: [{ start: barT(16), end: barT(24) }],
    switchUps: [barT(32)],
    calmRegions: [[barT(0), barT(8)], [barT(40.5), barT(48)]],
    drumlessSubRegions: [],
  };
}

function genDnbHalftime() {
  const bpm = 172, beat = 60 / bpm, bar = beat * 4;
  const totalBars = 40; // ~55.8s
  const dur = totalBars * bar;
  const s = new Synth(dur, 102);
  const grid = makeBeatGrid(bpm, 0, dur);
  const kicks = [], snares = [], hats = [];
  const barT = b => b * bar;

  // Bars 0-8: intro with 172 BPM hats + pad
  s.pad(barT(0), barT(8), [130.8, 196, 261.6], 0.15, 0.3);
  for (let b = 0; b < 8; b++) for (let h = 0; h < 8; h++) { const th = barT(b) + h * 0.5 * beat; s.hat(th, 0.18); hats.push(th); }
  // Bars 8-16: build-up
  s.riser(barT(8), barT(15.5), 0.32);
  for (let b = 8; b < 15; b++) {
    const step = b < 11 ? 1 : b < 13 ? 0.5 : 0.25;
    for (let x = 0; x < 4; x += step) { const ts = barT(b) + x * beat; s.snare(ts, 0.45 + 0.3 * (b - 8) / 7); snares.push(ts); }
  }
  // Bars 16-28: HALF-TIME DROP (kick on 1, snare on 3, 172 BPM 8th hats + heavy sub)
  s.crash(barT(16), 0.40, 1.4);
  const dk = [];
  for (let b = 16; b < 28; b++) {
    const t0 = barT(b);
    s.kick(t0, 0.92); kicks.push(t0); dk.push(t0);
    s.snare(t0 + 2 * beat, 0.88); snares.push(t0 + 2 * beat);
    for (let h = 0; h < 8; h++) { const th = t0 + h * 0.5 * beat; s.hat(th, h % 2 === 0 ? 0.34 : 0.20); hats.push(th); }
  }
  s.bass(barT(16), barT(28), { freq: 49, amp: 0.68, wobbleHz: bpm / 60, wobbleDepth: 0.6, reese: 0.9, stereo: 0.85, sidechainTimes: dk });

  // Bars 28-40: FULL-TIME 2-step DnB drop
  s.crash(barT(28), 0.38, 1.3);
  const dk2 = [];
  for (let b = 28; b < 40; b++) {
    const t0 = barT(b);
    s.kick(t0, 0.92); kicks.push(t0); dk2.push(t0);
    s.kick(t0 + 2.5 * beat, 0.84); kicks.push(t0 + 2.5 * beat); dk2.push(t0 + 2.5 * beat);
    s.snare(t0 + beat, 0.86); snares.push(t0 + beat);
    s.snare(t0 + 3 * beat, 0.86); snares.push(t0 + 3 * beat);
    for (let h = 0; h < 8; h++) { const th = t0 + h * 0.5 * beat; s.hat(th, 0.32); hats.push(th); }
  }
  s.bass(barT(28), barT(40), { freq: 55, amp: 0.65, wobbleHz: bpm / 60 * 2, wobbleDepth: 0.7, reese: 1.0, stereo: 0.9, sidechainTimes: dk2 });

  return {
    name: 'dnb_172_halftime',
    synth: s,
    gain: 1.0,
    bpmTimeline: [[0, dur, bpm]],
    beats: grid.beats,
    downbeats: grid.downbeats,
    kicks, snares, hats,
    drops: [{ start: barT(16), end: barT(40) }],
    builds: [{ start: barT(8), end: barT(16) }],
    switchUps: [barT(28)],
    calmRegions: [],
    drumlessSubRegions: [],
  };
}

function genNeuroHeavySub() {
  const bpm = 175, beat = 60 / bpm, bar = beat * 4;
  const totalBars = 36; // ~49.4s
  const dur = totalBars * bar;
  const s = new Synth(dur, 103);
  const grid = makeBeatGrid(bpm, 0, dur);
  const kicks = [], snares = [], hats = [];
  const barT = b => b * bar;

  // Bars 0-8: DRUMLESS heavy wobbling sub & Reese bass (tests false kicks/snares!)
  s.bass(barT(0), barT(4), { freq: 48, amp: 0.65, wobbleHz: 2.9, wobbleDepth: 0.85, reese: 0.9, stereo: 0.7 });
  s.bass(barT(4), barT(8), { freq: 55, amp: 0.65, wobbleHz: 5.8, wobbleDepth: 0.90, reese: 1.1, stereo: 0.8 });

  // Bars 8-28: Heavy DnB drop with massive modulated neuro bass + crisp drums
  s.crash(barT(8), 0.40, 1.3);
  const dk = [];
  for (let b = 8; b < 28; b++) {
    const t0 = barT(b);
    s.kick(t0, 0.95); kicks.push(t0); dk.push(t0);
    s.kick(t0 + 2.5 * beat, 0.86); kicks.push(t0 + 2.5 * beat); dk.push(t0 + 2.5 * beat);
    s.snare(t0 + beat, 0.88); snares.push(t0 + beat);
    s.snare(t0 + 3 * beat, 0.88); snares.push(t0 + 3 * beat);
    for (let h = 0; h < 8; h++) { const th = t0 + h * 0.5 * beat; s.hat(th, 0.30); hats.push(th); }
  }
  s.bass(barT(8), barT(28), { freq: 48, amp: 0.72, wobbleHz: 5.83, wobbleDepth: 0.85, reese: 1.2, stereo: 0.95, sidechainTimes: dk });

  // Bars 28-36: Calm sub drone only (no drums)
  s.bass(barT(28), barT(36), { freq: 52, amp: 0.42, wobbleHz: 0.5, wobbleDepth: 0.3, reese: 0.1 });

  return {
    name: 'neuro_heavy_sub',
    synth: s,
    gain: 1.0,
    bpmTimeline: [[0, dur, bpm]],
    beats: grid.beats,
    downbeats: grid.downbeats,
    kicks, snares, hats,
    drops: [{ start: barT(8), end: barT(28) }],
    builds: [],
    switchUps: [],
    calmRegions: [[barT(29), barT(36)]],
    drumlessSubRegions: [[barT(0.5), barT(7.8)], [barT(29), barT(36)]],
  };
}

function genHouse128() {
  const bpm = 128, beat = 60 / bpm, bar = beat * 4;
  const totalBars = 30; // ~56.25s
  const dur = totalBars * bar;
  const s = new Synth(dur, 104);
  const grid = makeBeatGrid(bpm, 0, dur);
  const kicks = [], snares = [], hats = [];
  const barT = b => b * bar;

  // Bars 0-6: calm intro chords
  s.pad(barT(0), barT(6), [220, 261.6, 329.6, 392], 0.15, 0.4);
  // Bars 6-12: build-up (snare roll + riser)
  s.pad(barT(6), barT(11.5), [220, 261.6, 329.6, 440], 0.18, 0.3);
  s.riser(barT(6), barT(11.75), 0.30);
  for (let b = 6; b < 11; b++) {
    const step = b < 8 ? 1 : b < 10 ? 0.5 : 0.25;
    for (let x = 0; x < 4; x += step) { const ts = barT(b) + x * beat; s.snare(ts, 0.45 + 0.3 * (b - 6) / 5); snares.push(ts); }
  }
  // Bars 12-24: 4/4 House Drop
  s.crash(barT(12), 0.38, 1.3);
  const dk = [];
  for (let b = 12; b < 24; b++) {
    const t0 = barT(b);
    for (let k = 0; k < 4; k++) { const tk = t0 + k * beat; s.kick(tk, 0.90); kicks.push(tk); dk.push(tk); }
    s.snare(t0 + beat, 0.78); snares.push(t0 + beat);
    s.snare(t0 + 3 * beat, 0.78); snares.push(t0 + 3 * beat);
    for (let k = 0; k < 4; k++) { const th = t0 + (k + 0.5) * beat; s.hat(th, 0.35, 0.08); hats.push(th); }
  }
  s.bass(barT(12), barT(24), { freq: 55, amp: 0.60, reese: 0.5, stereo: 0.6, sidechainTimes: dk });
  s.pad(barT(12), barT(24), [220, 261.6, 329.6, 440], 0.18, 0.75);
  // Bars 24-30: calm outro
  s.pad(barT(24), barT(30), [220, 261.6, 329.6], 0.14, 0.4);

  return {
    name: 'house_128',
    synth: s,
    gain: 1.0,
    bpmTimeline: [[0, dur, bpm]],
    beats: grid.beats,
    downbeats: grid.downbeats,
    kicks, snares, hats,
    drops: [{ start: barT(12), end: barT(24) }],
    builds: [{ start: barT(6), end: barT(12) }],
    switchUps: [],
    calmRegions: [[barT(0), barT(6)], [barT(24.5), barT(30)]],
    drumlessSubRegions: [],
  };
}

function genHipHopSwing() {
  const bpm = 95, beat = 60 / bpm, bar = beat * 4;
  const totalBars = 20; // ~50.5s
  const dur = totalBars * bar;
  const s = new Synth(dur, 105);
  const grid = makeBeatGrid(bpm, 0, dur);
  const kicks = [], snares = [], hats = [];
  const barT = b => b * bar;

  // 60% swing on offbeat 8ths (0.60 * beat instead of 0.50 * beat)
  const dk = [];
  for (let b = 0; b < 20; b++) {
    const t0 = barT(b);
    s.kick(t0, 0.88); kicks.push(t0); dk.push(t0);
    s.kick(t0 + 2.6 * beat, 0.75); kicks.push(t0 + 2.6 * beat); dk.push(t0 + 2.6 * beat);
    s.snare(t0 + beat, 0.82); snares.push(t0 + beat);
    s.snare(t0 + 3 * beat, 0.82); snares.push(t0 + 3 * beat);
    for (let k = 0; k < 4; k++) {
      const h1 = t0 + k * beat, h2 = t0 + (k + 0.60) * beat;
      s.hat(h1, 0.25); hats.push(h1);
      s.hat(h2, 0.20); hats.push(h2);
    }
    // Vocal melody
    const notes = [330, 392, 440, 392];
    s.vocalNote(t0 + 0.2 * beat, t0 + 1.8 * beat, notes[b % 4], 0.24);
    s.vocalNote(t0 + 2.1 * beat, t0 + 3.6 * beat, notes[(b + 1) % 4], 0.22);
  }
  s.bass(barT(0), barT(20), { freq: 55, amp: 0.48, sidechainTimes: dk });

  return {
    name: 'hiphop_95_swing',
    synth: s,
    gain: 1.0,
    bpmTimeline: [[0, dur, bpm]],
    beats: grid.beats,
    downbeats: grid.downbeats,
    kicks, snares, hats,
    drops: [],
    builds: [],
    switchUps: [],
    calmRegions: [],
    drumlessSubRegions: [],
  };
}

function genCalmBreakdownNoise() {
  const bpm = 170, beat = 60 / bpm, bar = beat * 4;
  const totalBars = 32; // ~45.2s
  const dur = totalBars * bar;
  const s = new Synth(dur, 106);
  const grid = makeBeatGrid(bpm, 0, dur);
  const kicks = [], snares = [], hats = [];
  const barT = b => b * bar;

  // Ambient noise throughout
  s.noise(0, dur, 0.025);
  // Bars 0-8: calm pad + noise only (no drums)
  s.pad(barT(0), barT(8), [146.8, 220, 293.7], 0.14, 0.5);
  // Bars 8-20: full DnB section
  const dk = [];
  s.crash(barT(8), 0.35, 1.2);
  for (let b = 8; b < 20; b++) {
    const t0 = barT(b);
    s.kick(t0, 0.90); kicks.push(t0); dk.push(t0);
    s.kick(t0 + 2.5 * beat, 0.82); kicks.push(t0 + 2.5 * beat); dk.push(t0 + 2.5 * beat);
    s.snare(t0 + beat, 0.82); snares.push(t0 + beat);
    s.snare(t0 + 3 * beat, 0.82); snares.push(t0 + 3 * beat);
    for (let h = 0; h < 8; h++) { const th = t0 + h * 0.5 * beat; s.hat(th, 0.30); hats.push(th); }
  }
  s.bass(barT(8), barT(20), { freq: 55, amp: 0.62, reese: 0.7, stereo: 0.75, sidechainTimes: dk });
  // Bars 20-32: drumless ambient breakdown with gentle pad swells
  s.pad(barT(20), barT(32), [146.8, 174.6, 220, 293.7], 0.16, 0.6);

  return {
    name: 'calm_breakdown_noise',
    synth: s,
    gain: 1.0,
    bpmTimeline: [[0, dur, bpm]],
    beats: grid.beats,
    downbeats: grid.downbeats,
    kicks, snares, hats,
    drops: [{ start: barT(8), end: barT(20) }],
    builds: [],
    switchUps: [],
    calmRegions: [[barT(0), barT(7.8)], [barT(21), barT(32)]],
    drumlessSubRegions: [],
  };
}

function genTempoChange() {
  // 28s at 128 BPM -> 2s pad transition -> 30s at 174 BPM
  const dur = 60;
  const s = new Synth(dur, 107);
  const kicks = [], snares = [], hats = [];
  const g1 = makeBeatGrid(128, 0, 28);
  const g2 = makeBeatGrid(174, 30, 60);

  for (let i = 0; i < g1.beats.length; i++) {
    const t = g1.beats[i];
    s.kick(t, 0.85); kicks.push(t);
    if (i % 2 === 1) { s.snare(t, 0.76); snares.push(t); }
    s.hat(t + g1.beat * 0.5, 0.30); hats.push(t + g1.beat * 0.5);
  }
  s.bass(0, 28, { freq: 55, amp: 0.50, sidechainTimes: g1.beats });
  s.pad(27.5, 30.2, [146.8, 220, 293.7], 0.16, 0.4);
  s.riser(28, 29.9, 0.25);

  const dk2 = [];
  for (let b = 0; b < Math.floor(g2.beats.length / 4); b++) {
    const t0 = 30 + b * g2.bar;
    s.kick(t0, 0.90); kicks.push(t0); dk2.push(t0);
    s.kick(t0 + 2.5 * g2.beat, 0.84); kicks.push(t0 + 2.5 * g2.beat); dk2.push(t0 + 2.5 * g2.beat);
    s.snare(t0 + g2.beat, 0.85); snares.push(t0 + g2.beat);
    s.snare(t0 + 3 * g2.beat, 0.85); snares.push(t0 + 3 * g2.beat);
    for (let h = 0; h < 8; h++) { const th = t0 + h * 0.5 * g2.beat; s.hat(th, 0.30); hats.push(th); }
  }
  s.bass(30, 60, { freq: 55, amp: 0.62, reese: 0.8, stereo: 0.8, sidechainTimes: dk2 });

  return {
    name: 'tempo_change_128_174',
    synth: s,
    gain: 1.0,
    bpmTimeline: [[0, 28, 128], [30, 60, 174]],
    beats: [...g1.beats, ...g2.beats],
    downbeats: [...g1.downbeats, ...g2.downbeats],
    kicks, snares, hats,
    drops: [],
    builds: [],
    switchUps: [],
    calmRegions: [],
    drumlessSubRegions: [],
  };
}

function genQuietDubstep140() {
  const bpm = 140, beat = 60 / bpm, bar = beat * 4;
  const totalBars = 30; // ~51.4s
  const dur = totalBars * bar;
  const s = new Synth(dur, 108);
  const grid = makeBeatGrid(bpm, 0, dur);
  const kicks = [], snares = [], hats = [];
  const barT = b => b * bar;

  // Played at -18 dB (gain = 0.125) to test volume-independence!
  s.pad(barT(0), barT(6), [110, 165, 220], 0.16, 0.35);
  s.riser(barT(6), barT(11.5), 0.32);
  for (let b = 6; b < 11; b++) {
    const step = b < 8 ? 1 : b < 10 ? 0.5 : 0.25;
    for (let x = 0; x < 4; x += step) { const ts = barT(b) + x * beat; s.snare(ts, 0.45 + 0.3 * (b - 6) / 5); snares.push(ts); }
  }
  s.crash(barT(12), 0.40, 1.4);
  const dk = [];
  for (let b = 12; b < 24; b++) {
    const t0 = barT(b);
    s.kick(t0, 0.92); kicks.push(t0); dk.push(t0);
    s.snare(t0 + 2 * beat, 0.88); snares.push(t0 + 2 * beat);
    for (let h = 0; h < 8; h++) { const th = t0 + h * 0.5 * beat; s.hat(th, 0.28); hats.push(th); }
  }
  s.bass(barT(12), barT(24), { freq: 55, amp: 0.68, wobbleHz: bpm / 60 * 1.5, wobbleDepth: 0.9, reese: 1.15, stereo: 0.85, sidechainTimes: dk });
  s.pad(barT(24), barT(30), [110, 165, 220], 0.14, 0.4);

  return {
    name: 'quiet_140_dubstep_-18dB',
    synth: s,
    gain: 0.125, // -18 dB!
    bpmTimeline: [[0, dur, bpm]],
    beats: grid.beats,
    downbeats: grid.downbeats,
    kicks, snares, hats,
    drops: [{ start: barT(12), end: barT(24) }],
    builds: [{ start: barT(6), end: barT(12) }],
    switchUps: [],
    calmRegions: [[barT(0), barT(5.8)], [barT(24.5), barT(30)]],
    drumlessSubRegions: [],
  };
}

// ---- Running listener --offline ----
function runListener(pcmBuffer) {
  const t0 = performance.now();
  const res = spawnSync(LISTENER, ['--offline'], { input: pcmBuffer, maxBuffer: 400e6, timeout: 60000 });
  const elapsed = (performance.now() - t0) / 1000;
  if (res.status !== 0) {
    throw new Error(`listener failed (${res.status}): ${res.stderr?.toString()}`);
  }
  const raw = res.stdout.toString().trim();
  const frames = raw ? raw.split('\n').map(l => JSON.parse(l)) : [];
  return { frames, elapsed };
}

// ---- Matching & Metrics ----
// One-to-one greedy nearest-neighbor matching within tolerance tolSec.
function matchEvents(truth, detected, tolSec = 0.070) {
  let ti = 0, di = 0, tp = 0;
  const errors = [];
  const used = new Uint8Array(detected.length);
  for (let i = 0; i < truth.length; i++) {
    const tt = truth[i];
    let bestJ = -1, bestAbs = tolSec + 1;
    for (let j = 0; j < detected.length; j++) {
      if (used[j]) continue;
      const err = detected[j] - tt;
      if (err > tolSec) break;
      if (Math.abs(err) < bestAbs) { bestAbs = Math.abs(err); bestJ = j; }
    }
    if (bestJ >= 0 && bestAbs <= tolSec) {
      used[bestJ] = 1;
      tp++;
      errors.push(detected[bestJ] - tt);
    }
  }
  const prec = detected.length ? tp / detected.length : 0;
  const rec = truth.length ? tp / truth.length : 0;
  const f1 = prec + rec > 0 ? (2 * prec * rec) / (prec + rec) : 0;
  const meanErrMs = errors.length ? (errors.reduce((a, b) => a + b, 0) / errors.length) * 1000 : NaN;
  const absErrMs = errors.length ? (errors.reduce((a, b) => a + Math.abs(b), 0) / errors.length) * 1000 : NaN;
  return { tp, fp: detected.length - tp, fn: truth.length - tp, prec, rec, f1, meanErrMs, absErrMs };
}

function evaluateFrames(track, frames, elapsed) {
  const dur = frames.length / 100;
  const rtFactor = dur / Math.max(elapsed, 1e-4);

  // 1. Tempo accuracy & lock time
  const tempoErrs = [];
  let octaveCorrect = 0, tempoTotal = 0, firstSureT = null;
  for (let i = 0; i < frames.length; i++) {
    const t = i / 100, f = frames[i];
    if (f.sure && firstSureT === null) firstSureT = t;
    // Find expected BPM at t (skip first 4s of each tempo segment for adaptation)
    const seg = track.bpmTimeline.find(([a, b]) => t >= a + 6 && t <= b - 0.5);
    if (!seg) continue;
    const trueBpm = seg[2];
    tempoTotal++;
    const relErr = Math.abs(f.bpm - trueBpm) / trueBpm;
    tempoErrs.push(relErr * 100);
    if (relErr <= 0.04) octaveCorrect++;
  }
  tempoErrs.sort((a, b) => a - b);
  const medTempoErrPct = tempoErrs.length ? tempoErrs[Math.floor(tempoErrs.length / 2)] : NaN;
  const tempoAccPct = tempoTotal ? (octaveCorrect / tempoTotal) * 100 : NaN;

  // 2. Beat & downbeat events from emitted beatPhase / beat / downbeat fields (if present!)
  const detBeats = [], detDownbeats = [];
  const hasBeatTracker = frames.some(f => typeof f.beatPhase === 'number' || typeof f.beat === 'boolean');
  if (hasBeatTracker) {
    let prevPhase = 0;
    for (let i = 1; i < frames.length; i++) {
      const f = frames[i], t = i / 100;
      if (!f.music) continue;
      if (f.beat === true || (typeof f.beatPhase === 'number' && f.beatPhase < prevPhase - 0.5)) {
        // Interpolate wrap instant for sub-10ms precision
        const frac = typeof f.beatPhase === 'number' && f.beatPhase < prevPhase - 0.5
          ? (1 - prevPhase) / Math.max(1e-4, 1 - prevPhase + f.beatPhase)
          : 0;
        const bt = (i - 1 + frac) / 100;
        if (!detBeats.length || bt - detBeats.at(-1) > 0.15) detBeats.push(bt);
        if (f.downbeat === true || f.beatInBar === 0) {
          if (!detDownbeats.length || bt - detDownbeats.at(-1) > 0.5) detDownbeats.push(bt);
        }
      }
      if (typeof f.beatPhase === 'number') prevPhase = f.beatPhase;
    }
  }
  // Ignore first 6 seconds for beat/downbeat lock-in (standard evaluation)
  const truthBeats = track.beats.filter(t => t >= 6);
  const evalDetBeats = detBeats.filter(t => t >= 6);
  const truthDownbeats = track.downbeats.filter(t => t >= 8);
  const evalDetDownbeats = detDownbeats.filter(t => t >= 8);
  const beatRes = hasBeatTracker ? matchEvents(truthBeats, evalDetBeats, 0.070) : { f1: 0, prec: 0, rec: 0, meanErrMs: NaN, absErrMs: NaN };
  const downRes = hasBeatTracker ? matchEvents(truthDownbeats, evalDetDownbeats, 0.070) : { f1: 0, prec: 0, rec: 0, meanErrMs: NaN, absErrMs: NaN };

  // 3. Drum hits (kicks, snares, hats)
  const detHits = { kicks: [], snares: [], hats: [], accents: [] };
  for (let i = 0; i < frames.length; i++) {
    const t = i / 100;
    for (const [kind, ago] of frames[i].hits || []) {
      if (detHits[kind]) detHits[kind].push(Math.max(0, t - ago));
    }
  }
  const kickRes = track.kicks ? matchEvents(track.kicks, detHits.kicks, 0.055) : null;
  const snareRes = track.snares ? matchEvents(track.snares, detHits.snares, 0.055) : null;
  const hatRes = track.hats ? matchEvents(track.hats, detHits.hats, 0.045) : null;

  // False hits in calm / drumless regions
  const inRanges = (t, ranges) => ranges.some(([a, b]) => t >= a && t <= b);
  const rangeDur = ranges => ranges.reduce((acc, [a, b]) => acc + Math.max(0, b - a), 0);
  const calmSec = rangeDur(track.calmRegions || []);
  const calmHits = calmSec > 0
    ? ['kicks', 'snares', 'hats'].reduce((acc, k) => acc + detHits[k].filter(t => inRanges(t, track.calmRegions)).length, 0)
    : 0;
  const calmFalsePerSec = calmSec > 0 ? calmHits / calmSec : NaN;
  const subSec = rangeDur(track.drumlessSubRegions || []);
  const subFalseKicks = subSec > 0
    ? detHits.kicks.filter(t => inRanges(t, track.drumlessSubRegions)).length / subSec
    : NaN;

  // 4. Drops & Builds
  const detDrops = [];
  let prevFull = false;
  for (let i = 0; i < frames.length; i++) {
    const f = frames[i], t = i / 100;
    if (f.full && !prevFull) detDrops.push({ start: t, end: dur });
    else if (!f.full && prevFull && detDrops.length) detDrops.at(-1).end = t;
    prevFull = !!f.full;
  }
  // Match detected drop starts to true drop starts (within -1.5s .. +3.5s)
  let dropMatched = 0, dropFalse = 0;
  const dropErrsMs = [];
  const usedDrop = new Uint8Array(detDrops.length);
  for (const td of track.drops || []) {
    let bestJ = -1, bestAbs = Infinity;
    for (let j = 0; j < detDrops.length; j++) {
      if (usedDrop[j]) continue;
      const err = detDrops[j].start - td.start;
      if (err >= -1.5 && err <= 3.5 && Math.abs(err) < bestAbs) { bestAbs = Math.abs(err); bestJ = j; }
    }
    if (bestJ >= 0) {
      usedDrop[bestJ] = 1;
      dropMatched++;
      dropErrsMs.push((detDrops[bestJ].start - td.start) * 1000);
    }
  }
  for (let j = 0; j < detDrops.length; j++) if (!usedDrop[j]) dropFalse++;
  // Check calm full-false rate (% of calm region falsely marked full)
  let calmFrames = 0, calmFullFrames = 0;
  for (let i = 0; i < frames.length; i++) {
    if (inRanges(i / 100, track.calmRegions || [])) {
      calmFrames++;
      if (frames[i].full) calmFullFrames++;
    }
  }
  const calmFullPct = calmFrames ? (calmFullFrames / calmFrames) * 100 : NaN;

  // Build-up coverage before drops
  let buildFrames = 0, buildHitFrames = 0, buildTransitions = 0, prevBuild = false;
  for (let i = 0; i < frames.length; i++) {
    const t = i / 100, b = !!frames[i].build;
    if (b && !prevBuild) buildTransitions++;
    prevBuild = b;
    if (inRanges(t, (track.builds || []).map(x => [x.start, x.end]))) {
      buildFrames++;
      if (b || (frames[i].buildTension ?? 0) > 0.35) buildHitFrames++;
    }
  }
  const buildRecallPct = buildFrames ? (buildHitFrames / buildFrames) * 100 : NaN;

  // Switch-up detection (novelty > 0.55 or switchUp===true within -0.5s..+1.5s of true switch-up)
  const detSwitchUps = [];
  for (let i = 0; i < frames.length; i++) {
    const f = frames[i], t = i / 100;
    if (f.switchUp === true) {
      if (!detSwitchUps.length || t - detSwitchUps.at(-1) > 2.0) detSwitchUps.push(t);
    }
  }
  let swMatched = 0;
  for (const ts of track.switchUps || []) {
    if (detSwitchUps.some(d => d >= ts - 0.5 && d <= ts + 1.5)) swMatched++;
  }

  // Mean latency across matched drums (accounting for frames_ago already subtracted in detHits)
  // Note: to measure real-time emission latency (when listener actually emits the hit vs true onset),
  // we also record `emitted_t - true_t`!
  const emitHits = { kicks: [], snares: [], hats: [] };
  for (let i = 0; i < frames.length; i++) {
    const t = i / 100;
    for (const [kind] of frames[i].hits || []) {
      if (emitHits[kind]) emitHits[kind].push(t);
    }
  }
  const emitKick = track.kicks ? matchEvents(track.kicks, emitHits.kicks, 0.080) : null;
  const emitSnare = track.snares ? matchEvents(track.snares, emitHits.snares, 0.080) : null;
  const drumLatencyMs = [emitKick?.meanErrMs, emitSnare?.meanErrMs].filter(Number.isFinite);
  const meanEmitLatMs = drumLatencyMs.length ? drumLatencyMs.reduce((a, b) => a + b, 0) / drumLatencyMs.length : NaN;

  return {
    name: track.name,
    rtFactor,
    tempoAccPct,
    medTempoErrPct,
    firstSureT,
    beatF1: beatRes.f1,
    beatLatMs: beatRes.meanErrMs,
    downF1: downRes.f1,
    kickF1: kickRes?.f1 ?? NaN,
    kickPR: kickRes ? `${kickRes.tp}/${kickRes.tp + kickRes.fp}p ${kickRes.tp}/${kickRes.tp + kickRes.fn}r` : '-',
    snareF1: snareRes?.f1 ?? NaN,
    snarePR: snareRes ? `${snareRes.tp}/${snareRes.tp + snareRes.fp}p ${snareRes.tp}/${snareRes.tp + snareRes.fn}r` : '-',
    hatF1: hatRes?.f1 ?? NaN,
    hatPR: hatRes ? `${hatRes.tp}/${hatRes.tp + hatRes.fp}p ${hatRes.tp}/${hatRes.tp + hatRes.fn}r` : '-',
    drumLatMs: meanEmitLatMs,
    calmFalsePerSec,
    subFalseKicks,
    dropMatched,
    dropTotal: (track.drops || []).length,
    dropFalse,
    dropErrMs: dropErrsMs.length ? dropErrsMs.reduce((a, b) => a + b, 0) / dropErrsMs.length : NaN,
    detDrops,
    calmFullPct,
    buildRecallPct,
    buildTransitions,
    swMatched,
    swTotal: (track.switchUps || []).length,
  };
}

function fmt(v, d = 1, suffix = '') {
  return Number.isFinite(v) ? v.toFixed(d) + suffix : '  -  ';
}

function loadRealSongPcm(scale = 1.0) {
  const ff = spawnSync('ffmpeg', ['-v', 'error', '-i', REAL_SONG, '-f', 'f32le', '-ac', '2', '-ar', String(RATE), '-'], { maxBuffer: 400e6, timeout: 30000 });
  if (ff.status !== 0) throw new Error('ffmpeg failed on real song');
  if (scale === 1.0) return ff.stdout;
  const src = new Float32Array(ff.stdout.buffer, ff.stdout.byteOffset, ff.stdout.byteLength / 4);
  const dst = new Float32Array(src.length);
  for (let i = 0; i < src.length; i++) dst[i] = src[i] * scale;
  return Buffer.from(dst.buffer);
}

function realSongGroundTruth(name, scale = 1.0) {
  const bpm = 172.0, beat = 60 / bpm, bar = beat * 4, dur = 226.04;
  // Verified from waveform & onset inspection: bar 0 starts at ~0.00s, bar 80 = 111.62s, bar 114 = 159.06s
  const grid = makeBeatGrid(bpm, 0.0, dur);
  return {
    name,
    pcm: loadRealSongPcm(scale),
    bpmTimeline: [[0, dur, bpm]],
    beats: grid.beats,
    downbeats: grid.downbeats,
    kicks: null, snares: null, hats: null,
    drops: [
      { start: 80 * bar, end: 108 * bar }, // 111.62s .. 150.70s
      { start: 114 * bar, end: 138 * bar }, // 159.07s .. 192.56s
    ],
    builds: [
      { start: 64 * bar, end: 80 * bar }, // 89.30s .. 111.62s
      { start: 109 * bar, end: 114 * bar }, // 152.09s .. 159.07s
    ],
    switchUps: [96 * bar, 128 * bar],
    calmRegions: [[0, 22.0], [196.0, 225.0]],
    drumlessSubRegions: [],
  };
}

function main() {
  const onlyArg = process.argv.slice(2).find(a => !a.startsWith('--'));
  const tracks = [
    genDnbStandard(),
    genDnbHalftime(),
    genNeuroHeavySub(),
    genHouse128(),
    genHipHopSwing(),
    genCalmBreakdownNoise(),
    genTempoChange(),
    genQuietDubstep140(),
  ];
  if (fs.existsSync(REAL_SONG)) {
    tracks.push(realSongGroundTruth('real_distance', 1.0));
    tracks.push(realSongGroundTruth('real_distance_-15dB', 0.1778));
  }

  const results = [];
  console.log(
    'Track'.padEnd(25),
    'TmpAcc'.padStart(7),
    'TmpErr'.padStart(7),
    'BeatF1'.padStart(7),
    'DownF1'.padStart(7),
    'KickF1'.padStart(7),
    'SnarF1'.padStart(7),
    'HatF1'.padStart(7),
    'DrLat'.padStart(7),
    'ClmFP'.padStart(7),
    'Drop'.padStart(6),
    'DrpErr'.padStart(8),
    'BldRec'.padStart(7),
    'SubFP'.padStart(7),
    'SwUp'.padStart(5),
    'Speed'.padStart(7)
  );
  console.log('-'.repeat(136));

  for (const t of tracks) {
    if (onlyArg && !t.name.includes(onlyArg)) continue;
    const pcm = t.pcm ?? t.synth.toBuffer(t.gain);
    const { frames, elapsed } = runListener(pcm);
    const r = evaluateFrames(t, frames, elapsed);
    results.push(r);
    const dropStr = `${r.dropMatched}/${r.dropTotal}${r.dropFalse ? '+' + r.dropFalse : ''}`;
    const swStr = r.swTotal ? `${r.swMatched}/${r.swTotal}` : '  -  ';
    console.log(
      r.name.padEnd(25),
      fmt(r.tempoAccPct, 1, '%').padStart(7),
      fmt(r.medTempoErrPct, 2, '%').padStart(7),
      fmt(r.beatF1 * 100, 1, '%').padStart(7),
      fmt(r.downF1 * 100, 1, '%').padStart(7),
      fmt(r.kickF1 * 100, 1, '%').padStart(7),
      fmt(r.snareF1 * 100, 1, '%').padStart(7),
      fmt(r.hatF1 * 100, 1, '%').padStart(7),
      fmt(r.drumLatMs, 0, 'ms').padStart(7),
      fmt(r.calmFalsePerSec, 2, '/s').padStart(7),
      dropStr.padStart(6),
      fmt(r.dropErrMs, 0, 'ms').padStart(8),
      fmt(r.buildRecallPct, 0, '%').padStart(7),
      fmt(r.subFalseKicks, 2, '/s').padStart(7),
      swStr.padStart(5),
      fmt(r.rtFactor, 0, 'x').padStart(7)
    );
  }

  // Aggregate summary
  const avg = fn => {
    const vals = results.map(fn).filter(Number.isFinite);
    return vals.length ? vals.reduce((a, b) => a + b, 0) / vals.length : NaN;
  };
  console.log('-'.repeat(136));
  const totalDrops = results.reduce((a, r) => a + r.dropTotal, 0);
  const matchedDrops = results.reduce((a, r) => a + r.dropMatched, 0);
  const falseDrops = results.reduce((a, r) => a + r.dropFalse, 0);
  const totalSw = results.reduce((a, r) => a + r.swTotal, 0);
  const matchedSw = results.reduce((a, r) => a + r.swMatched, 0);
  console.log(
    'AVERAGE / TOTAL'.padEnd(25),
    fmt(avg(r => r.tempoAccPct), 1, '%').padStart(7),
    fmt(avg(r => r.medTempoErrPct), 2, '%').padStart(7),
    fmt(avg(r => r.beatF1 * 100), 1, '%').padStart(7),
    fmt(avg(r => r.downF1 * 100), 1, '%').padStart(7),
    fmt(avg(r => r.kickF1 * 100), 1, '%').padStart(7),
    fmt(avg(r => r.snareF1 * 100), 1, '%').padStart(7),
    fmt(avg(r => r.hatF1 * 100), 1, '%').padStart(7),
    fmt(avg(r => r.drumLatMs), 0, 'ms').padStart(7),
    fmt(avg(r => r.calmFalsePerSec), 2, '/s').padStart(7),
    `${matchedDrops}/${totalDrops}+${falseDrops}`.padStart(6),
    fmt(avg(r => Math.abs(r.dropErrMs)), 0, 'ms').padStart(8),
    fmt(avg(r => r.buildRecallPct), 0, '%').padStart(7),
    fmt(avg(r => r.subFalseKicks), 2, '/s').padStart(7),
    `${matchedSw}/${totalSw}`.padStart(5),
    fmt(avg(r => r.rtFactor), 0, 'x').padStart(7)
  );
  if (process.argv.includes('--detail')) {
    console.log('\nDetail (TP/Det prec, TP/Truth rec):');
    for (const r of results) {
      console.log(r.name.padEnd(25), 'K:', r.kickPR.padEnd(18), 'S:', r.snarePR.padEnd(18), 'H:', r.hatPR.padEnd(18), 'Drops:', JSON.stringify(r.detDrops.map(d => [+d.start.toFixed(2), +d.end.toFixed(2)])));
    }
  }
  if (process.argv.includes('--json')) {
    console.log('\nJSON:', JSON.stringify(results, null, 2));
  }
}

main();
