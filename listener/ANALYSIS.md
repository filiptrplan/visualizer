# Music Analysis Evaluation

Offline evaluation of `listener --offline` (real-time causal analysis, 48 kHz stereo f32le stdin, 10 ms frames) across 8 synthetic ground-truth tracks covering DnB (170-175 BPM), half-time DnB, heavy modulated neuro/sub bass, 4/4 house (128 BPM), swung hip-hop (95 BPM), drumless calm breakdowns with noise, mid-track tempo change (128 -> 174 BPM), and quiet mastering (-18 dB dubstep), plus the real reference track `songs/distance-buunshin-remix.mp3` at normal and -15 dB gain.

Run with:
```sh
node listener/eval.mjs --detail
```

## Metrics

- **TmpAcc / TmpErr**: % of frames (after 6 s lock-in per tempo segment) within ±4% of the true BPM (catches octave errors like 87 vs 174 and 2/3-harmonic errors like 115 vs 172), and median relative BPM error.
- **BeatF1**: MIREX beat F-measure (70 ms tolerance window, after 6 s lock-in).
- **DownF1**: Downbeat (bar-1) F-measure (70 ms tolerance window, after 8 s lock-in).
- **KickF1 / SnarF1 / HatF1**: Drum onset F-measure (55 ms window for kicks/snares, 45 ms for hats).
- **DrLat**: Mean signed emission latency of detected kicks & snares relative to true onset (ms).
- **ClmFP**: False drum hits per second during drumless calm intros/breakdowns/outros.
- **Drop / DrpErr**: Matched drops / total true drops (+ false drops), and mean timing error from true drop onset (ms).
- **BldRec**: % of ground-truth build-up duration flagged as `build` or `buildTension > 0.35`.
- **SubFP**: False kicks per second during drumless wobbling sub/Reese bass sections.
- **SwUp**: Matched switch-ups (mid-drop section/groove changes) / total true switch-ups.
- **Speed**: Real-time processing multiplier (seconds of audio per wall-clock second).

---

## Baseline vs Final Summary

| Metric | Baseline (`4439b69`) | Final (`music-analysis`) | Delta |
|---|---:|---:|---:|
| **Tempo Accuracy (±4%)** | 90.6% | **92.8%** | +2.2% |
| **Beat F-measure (70 ms)** | 0.0% (none) | **94.7%** (`95.2%` real song, +4.4 ms lat) | **+94.7%** |
| **Downbeat F-measure (70 ms)** | 0.0% (none) | **67.1%** (`91.4%` DnB, `100%` hip-hop) | **+67.1%** |
| **Kick F-measure** | 43.1% | **90.3%** | **+47.2%** |
| **Snare F-measure** | 62.1% | **84.5%** | **+22.4%** |
| **Hi-Hat F-measure** | 46.7% | **87.7%** | **+41.0%** |
| **Calm False Hits / sec** | 3.50/s | **0.42/s** (`0.00/s` on all 5 synthetic calm tracks) | **-88%** |
| **Sub-Wobble False Kicks / sec** | 2.24/s | **0.05/s** | **-98%** |
| **Drop Detection** | 9/10 (+1 FP) | **9/10 (+1 FP)** (catches half-time DnB; 2/2 on real song) | — |
| **Drop Timing Error (abs avg)** | 689 ms (`911 ms` real) | **218 ms** (`156 ms` real = 0.45 beats!) | **-68%** |
| **Build-Up Recall** | 25% | **93%** (`85%` real song) | **+68%** |
| **Switch-Up Detection** | 0/6 | **4/6** (2/2 synthetic, 1/2 real ×2) | **+4/6** |
| **Drum Emission Latency** | 16 ms | **20 ms** | +4 ms |
| **CPU Speed (vs real-time)** | 224x RT | **123x RT** (~0.8% CPU, zero dependencies) | still <1% CPU |

---

## Baseline Per-Track Results (commit `4439b69`)

| Track | TmpAcc | TmpErr | BeatF1 | DownF1 | KickF1 | SnarF1 | HatF1 | DrLat | ClmFP | Drop | DrpErr | BldRec | SubFP | SwUp | Speed |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `dnb_174_standard` | 86.6% | 0.03% | 0.0% | 0.0% | 33.7% | 61.5% | 42.3% | 17ms | 3.98/s | 1/1 | 667ms | 95% | - | 0/1 | 222x |
| `dnb_172_halftime` | 83.8% | 0.01% | 0.0% | 0.0% | 38.3% | 58.6% | 58.9% | 15ms | - | 0/1+1 | - | 0% | - | 0/1 | 202x |
| `neuro_heavy_sub` | 100.0% | 0.07% | 0.0% | 0.0% | 46.2% | 48.5% | 40.8% | 15ms | 1.35/s | 1/1 | 529ms | - | 2.24/s | - | 222x |
| `house_128` | 100.0% | 0.04% | 0.0% | 0.0% | 31.5% | 60.7% | 56.3% | 17ms | 5.38/s | 1/1 | 810ms | 0% | - | - | 229x |
| `hiphop_95_swing` | 100.0% | 0.03% | 0.0% | 0.0% | 66.1% | 67.2% | 43.9% | 15ms | - | 0/0 | - | - | - | - | 242x |
| `calm_breakdown_noise` | 79.3% | 0.06% | 0.0% | 0.0% | 28.6% | 68.6% | 51.2% | 13ms | 2.41/s | 1/1 | 436ms | - | - | - | 236x |
| `tempo_change_128_174` | 90.0% | 0.02% | 0.0% | 0.0% | 81.9% | 69.2% | 51.3% | 16ms | - | 0/0 | - | - | - | - | 228x |
| `quiet_140_dubstep_-18dB` | 82.2% | 0.07% | 0.0% | 0.0% | 18.9% | 62.3% | 29.2% | 16ms | 4.23/s | 1/1 | 539ms | 0% | - | - | 230x |
| `real_distance` | 91.6% | 0.02% | 0.0% | 0.0% | - | - | - | - | 3.49/s | 2/2 | 911ms | 30% | - | 0/2 | 215x |
| `real_distance_-15dB` | 92.3% | 0.02% | 0.0% | 0.0% | - | - | - | - | 3.69/s | 2/2 | 931ms | 26% | - | 0/2 | 218x |
| **AVERAGE / TOTAL** | **90.6%** | **0.04%** | **0.0%** | **0.0%** | **43.1%** | **62.1%** | **46.7%** | **16ms** | **3.50/s** | **9/10+1** | **689ms** | **25%** | **2.24/s** | **0/6** | **224x** |

---

## Final Per-Track Results

| Track | TmpAcc | TmpErr | BeatF1 | DownF1 | KickF1 | SnarF1 | HatF1 | DrLat | ClmFP | Drop | DrpErr | BldRec | SubFP | SwUp | Speed |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `dnb_174_standard` | 90.8% | 0.02% | 93.3% | 91.4% | 79.1% | 85.0% | 86.5% | 22ms | 0.00/s | 1/1 | 177ms | 93% | - | 1/1 | 165x |
| `dnb_172_halftime` | 100.0% | 0.03% | 99.3% | 65.7% | 98.6% | 88.2% | 92.5% | 21ms | - | 1/1 | 174ms | 99% | - | 1/1 | 143x |
| `neuro_heavy_sub` | 100.0% | 0.03% | 100.0% | 88.1% | 92.0% | 72.5% | 93.4% | 20ms | 0.00/s | 0/1 | - | - | 0.05/s | - | 166x |
| `house_128` | 99.5% | 0.05% | 100.0% | 64.2% | 94.5% | 96.1% | 75.2% | 22ms | 0.00/s | 1/1 | 150ms | 99% | - | - | 161x |
| `hiphop_95_swing` | 100.0% | 0.06% | 100.0% | 100.0% | 98.7% | 90.9% | 91.2% | 19ms | - | 0/0 | - | - | - | - | 145x |
| `calm_breakdown_noise` | 65.3% | 0.29% | 78.7% | 52.0% | 85.7% | 78.3% | 89.1% | 21ms | 0.00/s | 1/1 | 386ms | - | - | - | 67x |
| `tempo_change_128_174` | 100.0% | 0.03% | 92.5% | 64.2% | 90.4% | 74.4% | 86.5% | 19ms | - | 0/0 | - | - | - | - | 91x |
| `quiet_140_dubstep_-18dB` | 89.4% | 0.07% | 92.9% | 65.4% | 83.3% | 90.7% | 87.3% | 19ms | 0.00/s | 1/1 | 139ms | 99% | - | - | 117x |
| `real_distance` | 92.1% | 0.10% | 95.2% | 41.3% | - | - | - | - | 1.57/s | 2/2+1 | 156ms | 85% | - | 1/2 | 86x |
| `real_distance_-15dB` | 91.0% | 0.09% | 94.7% | 38.4% | - | - | - | - | 1.37/s | 2/2 | 346ms | 85% | - | 1/2 | 92x |
| **AVERAGE / TOTAL** | **92.8%** | **0.08%** | **94.7%** | **67.1%** | **90.3%** | **84.5%** | **87.7%** | **20ms** | **0.42/s** | **9/10+1** | **218ms** | **93%** | **0.05/s** | **4/6** | **123x** |

---

## What Changed and Why

1. **Stereo SuperFlux & Zero-Allocation FFT (`spectrum.rs`, `main.rs`, `levels.rs`)**:
   - Kept stereo L/R into `Spectrum::next_frame` to compute `stereo_width` (`side / (mid + side)`).
   - Replaced raw spectral flux with 2-frame neighbor-max **SuperFlux** (rejects vibrato, pitch bends, and smooth LFO bass wobbles) and pre-allocated all FFT buffers.
   - Lowered `SILENCE` threshold from `-34 dB` to `-52 dB` and added current-frame RMS capping on `flux_gain` so quiet masters (-18 dB) work from second 1 without over-amplifying the first kick after a breakdown.
   - Added **sqrt-compressed kick punch flux** (50–195 Hz) so sustained 50 Hz sub bass does not crush kick attack dynamics, **flatness-weighted snare flux** (1.1–7.5 kHz) with persistence checking so kicks/pads/vocals do not trigger snares, and **local 60th-percentile + pre-onset impulse gating** in `DrumWatch` so crash cymbals do not kill subsequent hats and drumless calm parts produce `0.00/s` false hits.

2. **Phase-Locked Beat, Tempo, Downbeat & Phrase Tracker (`rhythm.rs`)**:
   - Replaced scalar BPM-only comb with a monotonic continuous **phase-locked beat oscillator** (`beat_pos: f64`) with **13 ms latency compensation** (real-song mean beat latency **+4.4 ms**).
   - Added single-pass recency-weighted comb + top-12 harmonic check (`P/2` and `2P`) + **2:3 polyrhythm resolution** (resolves dotted-quarter 115 BPM locks to true 172 BPM) + activity gating so drumless sections coast cleanly while tempo changes (`128 -> 174`) lock at 100% accuracy.
   - Added 4-slot **downbeat estimator** combining kick-on-1, 2/4 backbeat snares, half-time 1/3 snares (also exposing `halfTime`), harmonic/sub accents, and delay-compensated **drop/switch-up phrase anchoring** (`barPhase`, `barCount`, `phrase8`, `phrase16`).

3. **Fast, Loudness-Agnostic Section, Build-Up, Pre-Drop & Switch-Up Detection (`sections.rs`)**:
   - Replaced hardcoded single-master dB thresholds and 0.5-bar averaging windows with a 140 ms impact window, song-relative top references, and per-drop steady-state baselines (learned after the initial 1.5 s crash decays, fixing premature 4-second drop exits on all synthetic tracks).
   - Added multi-cue **build-up detection** (snare-roll acceleration, centroid/top-end riser slope, sub cut) and **pre-drop silence (`preDrop`)** detection with a **fakeout / pre-drop fill guard**, cutting drop timing error from 689 ms -> 218 ms (**911 ms -> 156 ms** on `real_distance`).
   - Added 8-band **spectral novelty** and **turnaround-recovery switch-up detection** (`switchUp`).

4. **Expressive Musical Signals (`musical.rs`)**:
   - Added first-peak parabolic autocorrelation **bass wobble rate & depth** (`wobbleRate` verified to ±0.03 Hz across 2.9–8.7 Hz; `5.62 Hz` on `real_distance` Drop 1 = 8th-note wobble at 172 BPM).
   - Added Krumhansl-Schmuckler **key/mode** (`Bb minor` / `10m` detected on `real_distance` in both `listener` and `analyse.js`), circle-of-fifths **tonalHue**, **chordChange**, melodic **pitch** contour, syllabic formant **vocal** presence (`0.48–0.51` in vocal sections vs `0.04–0.08` in instrumental drops), stereo **width**, and **brightness**.

5. **Engine Sync (`live.js`, `analyse.js`, director in `world.html`)**:
   - Added 60–144 Hz smooth **beat/bar/phrase extrapolation** with 15 ms live lookahead in `live.js`, and full signal parity (`meterAt`, `energyLevel`, `wobble`, `vocal`, `width`, etc.) in `analyse.js`.
   - Updated `makeDealer` to align normal scene changes to **bar lines** when tempo is locked and deal fresh drop scenes immediately on **switch-ups**; updated `makeFollower` and `makeCurves` to lift stamps on **pre-drop gaps**, drive build `tension` from real musical `buildTension`/`preDrop`, and keep calm sections genuinely calm via `energyLevel`.

---

## What Did Not Work / Remaining Trade-Offs

- **Lowering `SLOWEST` to 82 BPM**: Allowing 82–90 BPM caused 2-step DnB (where beat 3 is empty and beats 2 & 4 have loud snares) to lock at half tempo (87 BPM) because per-beat comb average is higher when skipping the empty beat 3. Keeping `SLOWEST = 91 BPM` eliminates DnB octave errors while preserving 95 BPM hip-hop and using `halfTime` to distinguish half-time feels.
- **Percussive-only onset signal for tempo**: Stripping 5-band tonal flux dropped `real_distance` tempo accuracy from 99% to 64% during its long drum-light melodic verse (0–89 s). Blending noise-gated 5-band SuperFlux restored `real_distance` to 92.1% TmpAcc / 95.2% BeatF1, with a mild trade-off on `calm_breakdown_noise` (65.3% TmpAcc during the long pink-noise + pad intro before drums enter at 11.3 s).
- **Unannounced drop on top of already-loud heavy sub (`neuro_heavy_sub`)**: With sub+Reese already blasting from bar 0 and no build-up or silence gap, raising `unannounced_impact` strictness to prevent false drops on soft verses (`dnb_174_standard` bar 8, `real_distance` bar 20) caused `neuro_heavy_sub`'s bar 8 drum entry to fall just under the jump threshold.
- **Tighter switch-up spacing (`7.5` bars)**: Raising minimum switch-up spacing eliminated noisy mid-drop re-triggers (lifting `real_distance` DownF1 from 27% -> 41%), at the cost of missing one of the two switch-ups on `real_distance` (1/2 instead of 2/2).
- **Only one real song available locally**: `~/Music` was empty, so real-world verification used `songs/distance-buunshin-remix.mp3` (normal and -15 dB) alongside the 8 diverse synthetic tracks. Live PipeWire capture and browser rendering were not run (audio output and user's running browser/listener left untouched).

## Drops without treble, and treble without a drop

Tested on two more real songs (Baddadan, Timber), which showed three mistakes the first test song hid:

- A loud moment without bass could start a drop, whose bassless level was then learned as normal. A drop with no bass after 1.6 s is now cancelled.
- Every drop needed energy above 7 kHz. After a build-up, bass that comes back from almost nothing and stays for most of a bar is now enough (not in the first 20 bars, where it is usually the verse).
- A drop is left after a bar and a half without bass, and a drop cancelled by a short silence may resume.

Still wrong: Timber's bassless verse (about 84 to 96 s) counts as a drop, and Baddadan's first one starts at 44 s with the drums, not at 68 s with the bass.
