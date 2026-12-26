# Music Signals Reference (`style-lab`)

Every signal exposed by the real-time listener (`/listen` SSE stream -> `style-lab/live.js`) and the offline song analyser (`style-lab/analyse.js`). Existing fields keep their exact original name, meaning, and range; new signals work identically in both live and offline modes.

## How Scenes Read Signals

Inside a scene's `draw(c)` callback, `c.song` is the active song object:

- **Continuous signals**: `c.song.signal(c.song.<name>, c.t)` (works in both live and offline modes; safely returns `0` if missing).
- **Per-band levels**: `bandLevel(c.song, 'sub' | 'low' | 'mid' | 'high' | 'air', c.t)`.
- **Hit envelopes**: `hitEnvelope(c.song.kicks, c.t, decay)` (also `snares`, `hats`, `surprises`, `switchUps`).
- **Beat / bar / phrase meter**: `c.song.meterAt(c.t)` returns `{ beatPhase, barPhase, phrase8, phrase16, beatInBar, barCount, beatPulse, downbeatPulse, halfTime, key, minor, sure }`.

Latency numbers below are for **live mode** (48 kHz capture, 2048-sample FFT / 10 ms hop, plus ~10 ms PipeWire buffer and ~5 ms SSE transport). Offline mode is zero-latency (centered).

---

## 1. Beat, Tempo, Bar & Phrase Signals

| Signal (`song` / `meterAt(t)`) | JSON field (`/listen`) | Range / Type | Meaning | Live Latency |
|---|---|---|---|---|
| `song.beat` | derived (`60 / bpm`) | seconds (`0.32..0.66`) | Length of one beat. Updated only when `sure` is true and change > 1.2%. | ~2.5 s initial lock; 1–1.5 s tempo switch |
| `song.bar` | derived (`4 * beat`) | seconds (`1.29..2.64`) | Length of one 4/4 bar. | Same as `beat` |
| `bpm` | `bpm` | `91..186` (float) | Estimated tempo in BPM. Half-time DnB (87) resolves to full DnB tempo (174); 2:3 polyrhythms resolve to duple beat. | ~2.5 s initial lock |
| `sure` | `sure` | `bool` | True once tempo comb confidence has locked onto a steady rhythm. | ~2.2 s of active rhythm |
| `beatPhase` | `beatPhase` | `0..1` (sawtooth) | Position within the current beat (`0` = on beat). Phase-locked and extrapolated smoothly at render FPS with 15 ms lookahead. | **~0–5 ms** (latency-compensated) |
| `beatPulse` | derived in JS | `0..1` (`exp(-6*beatPhase)`) | Crisp predicted beat pulse peaking at `1` right on each beat when `sure` is true. | **~0–5 ms** (predicted) |
| `beat` | `beat` | `bool` (1-frame impulse) | True on the 10 ms frame the beat oscillator wraps. | **~0–5 ms** |
| `downbeat` | `downbeat` | `bool` (1-frame impulse) | True on the 10 ms frame bar beat 1 wraps. Anchored on drops & switch-ups. | **~0–5 ms** |
| `downbeatPulse` | derived in JS | `0..1` (`exp(-12*barPhase)`) | Crisp pulse peaking at `1` on bar beat 1. | **~0–5 ms** (predicted) |
| `beatInBar` | `beatInBar` | `0 \| 1 \| 2 \| 3` | Current beat index within the 4/4 bar (`0` = downbeat). | ~0–5 ms (phase), 2–4 bars to lock bar-1 |
| `barPhase` | `barPhase` | `0..1` | Position within the 4-beat bar (`0` = bar line). Used by `makeDealer` to align non-drop scene changes to bar lines. | **~0–5 ms** (predicted) |
| `barCount` | `barCount` | integer `>= 0` | Cumulative 4/4 bars elapsed since start/lock. | ~0–5 ms |
| `phrase8` | `phrase8` | `0..1` | Position within an 8-bar phrase (origin anchored on drops and switch-ups). | ~0–5 ms |
| `phrase16` | `phrase16` | `0..1` | Position within a 16-bar phrase (origin anchored on drops and switch-ups). | ~0–5 ms |
| `halfTime` | `halfTime` | `bool` | True when groove has a half-time feel (kick on beat 1, snare on beat 3, e.g. half-time DnB / dubstep). | ~2–4 bars |

---

## 2. Drum & Accent Events

Stored as arrays of `{ time, strength }` (`strength` in `0..1`) on `song`. In `/listen`, emitted in `hits: [[kind, agoSec, strength], ...]`.

| Array (`song.<name>`) | JSON `hits` kind | Range / Fields | Meaning | Live Latency |
|---|---|---|---|---|
| `song.kicks` | `"kicks"` | `{ time, strength }` (`0..1`) | Punchy 50–195 Hz kick transients (sqrt-SuperFlux + impulse gating resists heavy LFO sub wobbles and survives simultaneous kick+snare). | ~20–25 ms (emission), `time` backdated by `ago` |
| `song.snares` | `"snares"` | `{ time, strength }` (`0..1`) | Broadband high-mid (1.1–7.5 kHz) snare hits gated by spectral flatness and persistence (rejects tonal pads, vocals, and kick clicks). | ~20–25 ms |
| `song.hats` | `"hats"` | `{ time, strength }` (`0..1`) | Crisp 7–16 kHz hi-hat and cymbal transients (median-referenced so crash cymbals do not deafen subsequent hats). | ~20–25 ms |
| `song.surprises` | `"accents"` | `{ time, strength }` (`0..1`) | Rare standout mid/high/air transients spaced by at least `PACE.surpriseGap` (14 s). | ~20–25 ms |
| `song.switchUps` | `switchUp: true` | `{ time, strength }` (`0..1`) | Mid-drop phrase switch-ups / groove or timbre shifts (after >= 7.5 bars of drop). Triggers fresh drop scenes in `makeDealer`. | ~150–250 ms |

---

## 3. Section & Energy Signals

| Signal (`song` / `heard`) | JSON field (`/listen`) | Range / Type | Meaning | Live Latency |
|---|---|---|---|---|
| `heard.music` | `music` | `bool` | True when audio above `-52 dB` is playing (or silent < 1.5 s). | ~10 ms |
| `heard.full` | `full` | `bool` | True during drops / peak-energy sections. Triggers state `3` (drop). | **~120–220 ms** (100 ms after pre-drop silence) |
| `heard.build` | `build` | `bool` | True during build-ups (risers, snare rolls, HPF sweeps, pre-drop gaps). Triggers state `2` (build). | ~0.5–1.5 s |
| `heard.drop` | `drop` | `bool` (1-frame impulse) | True on the exact frame a drop starts. | ~120–220 ms |
| `heard.switchUp` | `switchUp` | `bool` (1-frame impulse) | True on the exact frame a mid-drop switch-up lands. | ~150–250 ms |
| `song.buildTension` | `buildTension` | `0..1` | Continuous build-up intensity combining snare-roll acceleration, rising brightness/riser slope, sub cut, and pre-drop tension. Drives `tension` curve in `makeCurves`. | ~200–600 ms |
| `song.preDrop` | `preDrop` | `0..1` | Tension during the silence / drop-out right after a build-up and before a drop. Lifts stamps in `makeFollower` and arms fast drop detection. | ~150–250 ms |
| `song.dropImpact` | `dropImpact` | `0..1` (decaying) | Peaks at `1.0` on drop and `0.85` on switch-up, decaying exponentially (`~0.45 s` time constant). Boosts `drive` on drop landing. | ~120–220 ms |
| `song.energyLevel` | `energy` | `0..1` | Overall full-spectrum loudness relative to the song's loudest moments so far (keeps calm parts calm and quiet masters consistent). *(Named `energyLevel` on `song` to avoid colliding with offline `song.energy[band]` arrays.)* | ~300–500 ms |
| `song.novelty` | `novelty` | `0..1` | Spectral novelty: L2 distance between recent 0.8-bar and preceding 3-bar 8-band profiles. Peaks at section boundaries, breakdowns, drops, and switch-ups. | ~300–600 ms |
| `heard.sub` | `sub` | `0..1` | Slow sub-bass level over half a bar (used by `makeFollower` for intro landing and gaps). | ~300–500 ms |
| `heard.relief` | `relief` | `0..1` | Slow low-band level over 2 bars (drives terrain height relief). | ~1–2 s |
| `heard.density` | `density` | `0..1` | Slow air-band level over 1 bar (drives particle density). | ~0.5–1 s |
| `heard.gain` | `gain` | dB (`-10..45`) | Automatic volume correction applied by `Levels`. | Slow AGC |

---

## 4. Fast & Expressive Musical Signals

All continuous signals below are read with `song.signal(song.<name>, t)` in both live and offline modes.

| Signal (`song.<name>`) | JSON field (`/listen`) | Range / Type | Meaning | Live Latency |
|---|---|---|---|---|
| `song.bass` | `bass` | `0..1` | Fast sub + low bass rumble envelope (fast attack, medium decay). | ~25–40 ms |
| `song.swellBass` | `swell` | `0..1` | Slow smoothed bass swell (used in calm sections). | ~300–500 ms |
| `song.melody` | `melody` | `0..1` | How much mid-band energy stands out above its running average. | ~150–300 ms |
| `song.levels[band]` | `bands[0..4]` | `0..1` each | Per-band level (`sub` 30–110 Hz, `low` 110–350 Hz, `mid` 350–2500 Hz, `high` 2500–7000 Hz, `air` 7000–16000 Hz) relative to each band's loud reference. Read via `bandLevel(song, band, t)`. | ~25–40 ms |
| `song.wobble` | `wobble` | `0..1` | Bass LFO wobble / neuro growl modulation depth (0 on flat sub or calm pads; 0.3–0.9 on wobbling Reese/dubstep/neuro bass). | ~350–600 ms |
| `song.wobbleRate` | `wobbleRate` | Hz (`0..16.7`) | Dominant bass LFO / growl frequency in Hz (first-peak autocorrelation with parabolic interpolation; e.g. `5.73 Hz` for 8th-note wobble at 172 BPM). `0` when not wobbling. | ~350–600 ms |
| `song.tonalHue` | `tonalHue` | `0..1` (cyclic) | Continuous harmonic colour along the circle of fifths (`C -> G -> D -> ...`), smoothed so related chords glide smoothly and modulations shift hue. | ~150–300 ms |
| `key` / `minor` | `key` / `minor` | `0..11` (C..B) / `bool` | Estimated musical key and major/minor mode (Krumhansl-Schmuckler templates over slow chroma). | ~3–6 s |
| `song.chordChange` | `chordChange` | `0..1` | Harmonic change novelty (L1 distance between fast ~120 ms and medium ~1.5 s chroma, gated against broadband percussion). | ~120–200 ms |
| `song.pitch` | `pitch` | `0..1` | Melodic pitch contour in 220–2460 Hz (tonal-peak weighted log frequency centroid; glides up/down with lead synths and vocals, rests near `0.5` when silent). | ~100–200 ms |
| `song.vocal` | `vocal` | `0..1` | Vocal presence (tonal prominence in 350–3200 Hz formant band modulated by 2–8 Hz syllabic variation, suppressed during noise/drums). | ~200–400 ms |
| `song.width` | `width` | `0..1` | Stereo width (`side / (mid + side)` RMS ratio; `0` = mono, `1` = wide stereo). Works live from stereo PipeWire capture and offline when stereo channels are passed. | ~100–150 ms |
| `song.brightness` | `brightness` | `0..1` | Normalized log-frequency spectral centroid (~100 Hz = `0`, ~10 kHz = `1`). Tracks filter sweeps, risers, and dark vs bright sections. | ~100–150 ms |
