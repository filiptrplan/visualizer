// Live mode: builds the world while the listener program hears the music. Nothing here knows what comes next.

// A value sampled at a steady rate that keeps growing; only the last few minutes are remembered.
class Curve {
  constructor(rate = CUE_RATE, size = 8192) { this.rate = rate; this.values = new Float64Array(size); this.count = 0; }
  push(v) { this.values[this.count++ % this.values.length] = v; }
  get(i) { i = Math.max(0, this.count - this.values.length, Math.min(this.count - 1, i)); return this.count ? this.values[i % this.values.length] : 0; }
  get last() { return this.get(this.count - 1); }
  valueAt(t) { const x = Math.max(0, t * this.rate), i = Math.floor(x), a = this.get(i); return a + (this.get(i + 1) - a) * (x - i); }
}

// How far the camera has flown, plus where it will be if the music carries on like this.
class Flight {
  constructor() { this.distance = new Curve(); this.distance.push(0); this.speed = SPEEDS.calm; this.goal = SPEEDS.calm; }
  step(state) { this.goal = state === 3 ? SPEEDS.drop : SPEEDS.calm; this.speed += (this.goal - this.speed) * this.ease; this.distance.push(this.distance.last + this.speed / CUE_RATE); }
  get ease() { return this.goal > this.speed ? .10 : .022; }
  // The path as expected right now. It stays valid for objects placed by it, even after the music changes.
  expect() {
    const { distance, speed, goal, ease } = this, tick = distance.count - 1, z = distance.last;
    const ahead = n => z + (n * goal + (speed - goal) * (1 - ease) * (1 - (1 - ease) ** n) / ease) / CUE_RATE;
    return t => { const n = t * CUE_RATE - tick; if (n <= 0) return distance.valueAt(t); const i = Math.floor(n), a = ahead(i); return a + (ahead(i + 1) - a) * (n - i); };
  }
  timeAt(z) {
    const zAt = this.zAt, now = (this.distance.count - 1) / CUE_RATE; let a = z <= this.distance.last ? Math.max(0, now - 400) : now, b = z <= this.distance.last ? now : now + 60;
    for (let i = 0; i < 22; i++) { const m = (a + b) / 2; if (zAt(m) <= z) a = m; else b = m; } return a;
  }
}

// The live counterpart of a plan made by direct(): same fields, but it grows as time passes.
class Journey {
  constructor(song, seed) {
    const flight = new Flight(), names = ['waves', 'sea', 'relief', 'density', 'storm', 'tension', 'night', 'curl', 'drain', 'drive', 'roll'];
    Object.assign(this, { name: 'Live', ahead: false, song, flight, zAt: flight.expect(), gates: [], barrels: [], drops: [], waves: [], waveSpots: [], steps: 0, state: 0, nextGate: null, lastSwitchAt: -99 });
    flight.zAt = this.zAt; this.tAt = z => flight.timeAt(z);
    this.cues = Object.fromEntries(names.map(n => [n, new Curve()])); this.cues.stamps = Array.from({ length: 6 }, () => new Curve()); this.cues.presses = [];
    this.pressed = Array(6).fill(null); this.lifted = Array(6).fill(null);
    this.follower = makeFollower(song, (b, t) => { if (this.pressed[b] === null) { this.pressed[b] = t; this.cues.presses.push(t); this.cues.presses.splice(0, this.cues.presses.length - 12); } },
      (b, t, fade) => { if (this.pressed[b] !== null) { this.lifted[b] = { on: this.pressed[b], off: t, fade }; this.pressed[b] = null; } }, { landBy: 20, redBy: 180, longestGap: 2, allOnDrop: true });
    this.curves = makeCurves(song); this.deal(seed);
  }
  // Starts dealing from a fresh deck, for a shuffle or another world.
  deal(seed) { this.dealer = makeDealer(this.song, seed); this.scenes = this.dealer.scenes; this.barrels = []; this.known = 0; if (this.steps) { this.dealer.step(Math.max(1, this.now), this.state); const first = this.scenes[0]; if (first?.from > this.now) { first.to -= first.from - this.now; first.from = this.now; } } this.settle(); }
  get now() { return this.steps / CUE_RATE; }
  sceneAt(t) { return this.scenes.findLast(s => s.from <= t && t < s.to) ?? null; }
  force(name) { this.dealer.force(name, this.now); this.settle(); }
  // Fixes the tempo and the path of events that just began, so they don't slide around when either changes.
  settle() {
    for (; this.known < this.scenes.length; this.known++) { const s = this.scenes[this.known]; Object.assign(s, { beat: this.song.beat, bar: this.song.bar, zAt: this.zAt });
      if (SCENES[s.name].waves) { const b = { from: s.from + 2 * s.bar, to: s.from + 6.5 * s.bar, scene: s }; this.barrels.push(b); this.growWaves(true); } }
  }
  growWaves(rebuild) {
    const here = this.flight.distance.last; let last = this.waveSpots.at(-1);
    while (!last || last.z < here + 500) { const i = last ? last.i + 1 : 0; last = { z: last ? last.z + waveStep(last.i) : 60, i }; this.waveSpots.push(last); rebuild = true; }
    if (!rebuild) return; this.waveSpots = this.waveSpots.filter(w => w.z > here - 150); this.waves = [];
    const spans = this.barrels.map(b => [this.zAt(b.from - 3.2), this.zAt(b.to + 3.2)]);
    for (const { z, i } of this.waveSpots) placeWave(this.waves, z, i, spans.some(([a, b]) => z > a && z < b));
    for (const b of this.barrels) placeBarrel(this.waves, b, b.scene.zAt);
  }
  step(heard) {
    const t = this.now, before = this.state, flight = this.flight; this.state = this.follower.step(t, heard);
    const switched = this.state === 3 && ears.pendingSwitch && t - this.lastSwitchAt > this.song.bar * 6;
    if (switched) { ears.pendingSwitch = false; this.lastSwitchAt = t; }
    if ((this.state === 3 && before !== 3) || switched) this.drops.push(t);
    const tension = this.cues.tension.last; flight.step(this.state); this.zAt = flight.zAt = flight.expect(); this.steps++;
    const meta = { sure: !!heard.sure, barPhase: this.song.barPhase ?? heard.barPhase ?? 0, downbeat: ears.pendingDownbeat, switchUp: switched };
    ears.pendingDownbeat = false;
    this.dealer.step(t, this.state, meta); this.settle();
    // An event that ended early keeps its giant wave only for a moment.
    for (const b of this.barrels) if (t >= b.scene.to) b.to = Math.min(b.to, b.scene.to + .6);
    if (this.scenes.length > 40 || this.scenes[0]?.to < t - 60) { const old = this.scenes.filter(s => s.to < t - 20).length; this.scenes.splice(0, old); this.known -= old; this.barrels = this.barrels.filter(b => b.to > t - 20); }
    const s = this.sceneAt(t), v = this.curves(t, this.state, s, s, heard.relief, heard.density, heard); for (const k in v) this.cues[k].push(v[k]);
    if (s) s.tension = tension;
    for (let b = 0; b < 6; b++) { const up = this.lifted[b], on = this.pressed[b]; let a = on === null ? 0 : clamp01((t - on) / .55); if (up) a = Math.max(a, clamp01((t - up.on) / .55) * (1 - clamp01((t - up.off) / up.fade))); this.cues.stamps[b].push(a); }
    const bar = this.song.bar;
    if (this.follower.landAt !== null) {
      this.nextGate ??= t;
      const onBar = !heard.sure || (this.song.barPhase ?? 0) < .12;
      if (t >= this.nextGate && (onBar || t >= this.nextGate + bar)) {
        if (this.state === 1) this.gates.push({ z: this.zAt(t) + 90, size: 1, born: t });
        this.nextGate = t + 16 * bar; this.gates = this.gates.slice(-12);
      }
    }
    this.growWaves(false);
  }
}

const BANDS = ['sub', 'low', 'mid', 'high', 'air'];
const LIVE_SIGNALS = [
  ['bass', 'bass'], ['swellBass', 'swell'], ['melody', 'melody'],
  ['energyLevel', 'energy'], ['novelty', 'novelty'], ['buildTension', 'buildTension'],
  ['preDrop', 'preDrop'], ['dropImpact', 'dropImpact'], ['wobble', 'wobble'],
  ['wobbleRate', 'wobbleRate'], ['tonalHue', 'tonalHue'], ['chordChange', 'chordChange'],
  ['pitch', 'pitch'], ['vocal', 'vocal'], ['width', 'width'], ['brightness', 'brightness'],
];
// Compensates PipeWire capture + SSE transport latency (~15 ms) when predicting beat phase.
const LIVE_LOOKAHEAD = 0.015;
// Everything the world needs to know about the music, filled in as it is heard.
const ears = { heard: null, arrived: -1e9, connected: null, time: 0, pace: 0, song: null, pendingDownbeat: false, pendingSwitch: false };
function hearsMusic() { return !!ears.heard?.music && performance.now() - ears.arrived < 400; }
function startLiveSong() {
  const follow = (v = 0) => ({ value: v });
  ears.time = 0; ears.pace = 0; ears.pendingDownbeat = false; ears.pendingSwitch = false;
  const song = {
    live: true, title: 'Live', duration: 1e9, beat: .5, bar: 2, sure: false,
    beats: 0, count: 0, lean: 0, leanTo: 0, barOff: 0, barOffSince: 0, beatPhase: 0, barPhase: 0, phrase8: 0, phrase16: 0, beatInBar: 0, barCount: 0,
    beatPulse: 0, downbeatPulse: 0, halfTime: false, key: 0, minor: false,
    kicks: [], snares: [], hats: [], surprises: [], switchUps: [],
    signal: a => a ? a.value : 0,
    meterAt: () => ({
      beatPhase: song.beatPhase, barPhase: song.barPhase, phrase8: song.phrase8, phrase16: song.phrase16,
      beatInBar: song.beatInBar, barCount: song.barCount, beatPulse: song.beatPulse, downbeatPulse: song.downbeatPulse,
      halfTime: song.halfTime, key: song.key, minor: song.minor, sure: song.sure,
    }),
    levels: Object.fromEntries(BANDS.map(b => [b, new Curve(60, 1024)])),
  };
  for (const [mine] of LIVE_SIGNALS) song[mine] = follow(mine === 'pitch' ? .5 : 0);
  return ears.song = song;
}
function takeHeard(heard) {
  ears.heard = heard; ears.arrived = performance.now(); const song = ears.song; if (!song || !heard.music || document.hidden) return;
  const beat = 60 / heard.bpm;
  song.sure = !!heard.sure;
  // Small tempo corrections are left out, since many things sway in time with the beat.
  if (heard.sure && Math.abs(beat / song.beat - 1) > .012) { song.beat = beat; song.bar = 4 * beat; }
  if (heard.downbeat) ears.pendingDownbeat = true;
  if (heard.switchUp) {
    ears.pendingSwitch = true;
    song.switchUps.push({ time: ears.time, strength: 1 });
    if (song.switchUps.length > 64) song.switchUps.shift();
  }
  song.halfTime = !!heard.halfTime;
  song.key = heard.key ?? 0;
  song.minor = !!heard.minor;
  song.barCount = heard.barCount ?? 0;
  for (const [kind, ago, strength] of heard.hits) {
    const time = Math.max(0, ears.time - ago);
    if (kind !== 'accents') { const list = song[kind]; list.push({ time, strength }); if (list.length > 512) list.splice(0, list.length - 256); }
    else if (time - (song.surprises.at(-1)?.time ?? -9) > PACE.surpriseGap) { song.surprises.push({ time, strength }); if (song.surprises.length > 128) song.surprises.splice(0, song.surprises.length - 64); }
  }
}
// Moves the world on. Without music it glides to a halt, and picks up again when the music does.
function advanceLive(plan, seconds) {
  const playing = hearsMusic(), song = ears.song, heard = ears.heard;
  ears.pace += ((playing ? 1 : 0) - ears.pace) * (1 - Math.exp(-seconds * (playing ? 5 : 2)));
  if (!playing && ears.pace < .003) ears.pace = 0;
  ears.time += Math.min(seconds, .25) * ears.pace;
  if (!heard) return ears.time;
  const ease = 1 - Math.exp(-seconds * 60);
  for (const [mine, theirs] of LIVE_SIGNALS) {
    const raw = heard[theirs] ?? (mine === 'pitch' ? .5 : 0);
    const target = playing ? raw : (mine === 'pitch' || mine === 'tonalHue' ? song[mine].value : 0);
    song[mine].value += (target - song[mine].value) * ease;
  }
  // Predict beat & bar phase smoothly between 100 Hz listener updates with latency compensation.
  if (playing && typeof heard.beatPhase === 'number') {
    const age = Math.min(0.15, Math.max(0, (performance.now() - ears.arrived) / 1000));
    const look = heard.sure ? LIVE_LOOKAHEAD : 0;
    const rawBeat = heard.beatPhase + (age + look) / song.beat;
    const extraBeats = Math.floor(rawBeat);
    song.beatPhase = rawBeat - extraBeats;
    song.beatInBar = ((heard.beatInBar ?? 0) + extraBeats) % 4;
    song.barPhase = (song.beatInBar + song.beatPhase) / 4;
    song.phrase8 = ((heard.phrase8 ?? 0) + (age + look) / (song.bar * 8)) % 1;
    song.phrase16 = ((heard.phrase16 ?? 0) + (age + look) / (song.bar * 16)) % 1;
    // The running beat count glides onto the heard beat, so everything that sways lands on it without jumping.
    song.count += seconds * ears.pace / song.beat;
    if (heard.sure) {
      const off = song.beatInBar + song.beatPhase - song.count; song.count += (off - Math.round(off)) * (1 - Math.exp(-seconds * 3));
      // Which beat is the first of the bar is less certain, so that only counts once the answer has stayed the same for four bars.
      const whole = (((Math.round(off) - song.leanTo) % 4) + 4) % 4;
      if (whole !== song.barOff) { song.barOff = whole; song.barOffSince = ears.time; }
      if (whole && ears.time - song.barOffSince > 4 * song.bar) { song.leanTo += whole === 3 ? -1 : whole; song.barOff = 0; }
    }
    song.lean += (song.leanTo - song.lean) * (1 - Math.exp(-seconds / song.bar)); song.beats = song.count + song.lean;
    song.beatPulse = heard.sure ? Math.exp(-song.beatPhase * 6) : 0;
    song.downbeatPulse = heard.sure ? Math.exp(-song.barPhase * 12) : 0;
  } else {
    song.count += seconds * ears.pace / song.beat; song.beats = song.count + song.lean;
    song.beatPulse *= Math.exp(-seconds * 8);
    song.downbeatPulse *= Math.exp(-seconds * 8);
  }
  for (const [i, b] of BANDS.entries()) { const c = song.levels[b]; while (c.count / 60 < ears.time) c.push(heard.bands[i]); }
  while (plan.steps / CUE_RATE <= ears.time) plan.step(heard);
  return ears.time;
}
// Notices when another song starts. Players say so themselves; if none does, a silence between songs has to do.
const songWatch = { titles: new Map(), title: null, changedAt: null, wasPlaying: false };
// Players send their details in bursts, so a change counts once it has settled.
const SONG_SETTLE = 1000;
function takePlayerNews(message) {
  const [about, changed] = message.payload?.data ?? [], title = changed?.Metadata?.data?.['xesam:title']?.data;
  if (about !== 'org.mpris.MediaPlayer2.Player' || !title || songWatch.titles.get(message.sender) === title) return;
  songWatch.titles.set(message.sender, title);
  // Spotify announces itself twice, under two names.
  if (title !== songWatch.title) { songWatch.title = title; songWatch.changedAt = performance.now(); }
}
// True once for each new song, as soon as it can be heard.
function newSongStarted() {
  const playing = hearsMusic(), resumed = playing && !songWatch.wasPlaying; songWatch.wasPlaying = playing;
  if (resumed && !songWatch.titles.size && ears.time > 5 && ears.heard) songWatch.changedAt ??= performance.now();
  if (!playing || songWatch.changedAt === null || performance.now() - songWatch.changedAt < SONG_SETTLE) return false;
  songWatch.changedAt = null; return true;
}
function connectToListener(onChange) {
  const stream = new EventSource('/listen'); stream.onopen = () => { ears.connected = true; onChange(); }; stream.onerror = () => { ears.connected = false; onChange(); };
  stream.addEventListener('player', e => takePlayerNews(JSON.parse(e.data)));
  let had = false; stream.onmessage = e => { takeHeard(JSON.parse(e.data)); if (ears.heard.music !== had) { had = ears.heard.music; onChange(); } };
}
