# Music Analysis Evaluation

Offline evaluation of `listener --offline` (real-time causal analysis, 48 kHz stereo f32le stdin, 10 ms frames) across 8 synthetic ground-truth tracks covering DnB (170-175 BPM), half-time DnB, heavy modulated neuro/sub bass, 4/4 house (128 BPM), swung hip-hop (95 BPM), drumless calm breakdowns with noise, mid-track tempo change (128 -> 174 BPM), and quiet mastering (-18 dB dubstep), plus the real reference track `songs/distance-buunshin-remix.mp3` at normal and -15 dB gain.

Run with:
```sh
node listener/eval.mjs
```

## Metrics

- **TmpAcc / TmpErr**: % of frames (after 6 s lock-in per tempo segment) within ±4% of the true BPM (catches octave errors like 87 vs 174 and 2/3-harmonic errors like 115 vs 172), and median relative BPM error.
- **BeatF1**: MIREX beat F-measure (70 ms tolerance window, after 6 s lock-in).
- **DownF1**: Downbeat (bar-1) F-measure (70 ms tolerance window, after 8 s lock-in).
- **KickF1 / SnarF1 / HatF1**: Drum onset F-measure (55 ms window for kicks/snares, 45 ms for hats).
- **DrLat**: Mean signed emission latency of detected kicks & snares relative to true onset (ms).
- **ClmFP**: False drum hits per second during drumless calm intros/breakdowns/outros.
- **Drop / DrpErr**: Matched drops / total true drops (+ false drops), and mean timing error from true drop onset (ms).
- **BldRec**: % of ground-truth build-up duration flagged as `build` or high `buildTension`.
- **SubFP**: False kicks per second during drumless wobbling sub/Reese bass sections.
- **SwUp**: Matched switch-ups (mid-drop section/groove changes) / total true switch-ups.
- **Speed**: Real-time processing multiplier (seconds of audio per wall-clock second).

## Baseline (commit `4439b69`)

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

### Key Baseline Bottlenecks

1. **No beat phase, downbeat, or phrase tracking** (BeatF1 0%, DownF1 0%).
2. **Tempo octave / harmonic errors and slow adaptation**: `real_distance` initially locks at 115.3 BPM (2/3 of 172 BPM) before recovering; `calm_breakdown_noise`, `dnb_172_halftime`, and `quiet_140_dubstep` suffer tempo drift/mis-locks.
3. **High false drum hits in calm parts (3.50/s) and heavy sub wobbles (2.24/s)**: `DrumWatch` adapts its threshold down to noise floor during silence/calm pads and confuses sub-bass LFO modulations with kicks; mutually suppressing simultaneous kick+snare breaks 4-on-the-floor (`house_128` KickF1 31.5%).
4. **Slow and brittle drop detection (689 ms avg error, 911 ms on real song)**: 0.5-bar averaging window + 300 ms confirmation + hardcoded dB thresholds make drops land ~2.5 beats late and miss the half-time DnB drop.
5. **Weak build-up detection (25% recall) and no switch-up detection (0/6)**: misses risers, snare-roll acceleration, pre-drop silence gaps, and mid-drop switch-ups.
