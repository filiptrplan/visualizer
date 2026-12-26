# Performance Log

Hardware: Intel Core i7-1165G7, NVIDIA GeForce GTX 1650 Ti with Max-Q Design (driver 620.73.04), Chromium headless (`--use-angle=gl --ozone-platform=x11` via `nvidia-offload`), viewport 1920x1200 (DPR 1).

Benchmark: `node style-lab/bench-world.mjs scale=S frames=5 passes=1`
- Forces every event in all 4 worlds (83 events total: 30 Japan, 18 Greek, 18 City, 17 Space).
- Measures pure GPU time with `EXT_disjoint_timer_query_webgl2` (`TIME_ELAPSED_EXT`), CPU JS+GL-call time with `performance.now()` around `render(t)`, and full GPU-synced Wall time via 1x1 `gl.readPixels` drain.
- Measures both the first frame when an event starts (`from + 0.08s`, no event warmup) and steady-state frames (`from + 4.6s..5.2s`, or `5.5s..6.1s` for build-ups).
- Pass breakdown (`shadow`, `gbuffer`, `shade`, `mipmap`, `print`) timed via per-pass `TIME_ELAPSED_EXT` queries.
- Note: the GPU is shared with the user's open session / another agent's short screenshot runs; uncontended runs (0% idle GPU at start) and multi-run medians are recorded below.

## Baseline (commit `4439b69`)

### Scale 1.0 (1920x1200 internal) — uncontended

| Theme (events) | Med GPU | P95 GPU | Worst GPU | Med CPU | Worst CPU | Worst Start Wall | Shadow | GBuffer | Shade | Mipmap | Print |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Japan (30) | 6.66 ms | 8.12 ms | 9.04 ms (`worldRoll`) | 1.00 ms | 2.40 ms (`eruption`) | 12.80 ms (`lanternRiver`) | 0.78 | 4.11 | 0.80 | 0.00 | 1.88 |
| Greek (18) | 6.14 ms | 8.27 ms | 8.49 ms (`underworld`) | 1.00 ms | 2.20 ms (`kraken`) | 9.90 ms (`medusa`) | 0.56 | 3.86 | 0.82 | 0.00 | 1.88 |
| City (18) | 7.81 ms | 8.82 ms | 8.96 ms (`neonDragon`) | 1.10 ms | 2.60 ms (`speakerCanyon`) | **39.10 ms** (`mechs`, **31.4 ms CPU**) | 1.53 | 2.14 | 2.96 | 0.09 | 2.09 |
| Space (17) | 2.92 ms | 4.94 ms | 5.04 ms (`ringWorld`) | 0.80 ms | 2.00 ms (`supernova`) | 6.50 ms (`battle`) | 0.58 | 0.64 | 0.67 | 0.09 | 2.02 |

### Scale 1.25 (2400x1500 internal) — median of 3 uncontended runs

| Theme (events) | Med GPU | P95 GPU | Worst GPU | Med CPU | Worst Start Wall | Shadow | GBuffer | Shade | Mipmap | Print |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Japan (30) | 9.04 ms | 10.67 ms | 12.80 ms (`worldRoll`) | 1.10 ms | 16.40 ms (`lanternRiver`) | 0.85 | 6.10 | 1.29 | 0.00 | 2.18 |
| Greek (18) | 8.70 ms | 11.87 ms | 12.27 ms (`underworld`) | 1.00 ms | 14.30 ms (`fleet`) | 0.63 | 5.96 | 1.33 | 0.00 | 2.09 |
| City (18) | 10.72 ms | 12.14 ms | 12.27 ms (`lasers`) | 1.10 ms | **49.40 ms** (`mechs`, **39.5 ms CPU**) | 1.71 | 3.23 | 4.83 | 0.12 | 2.14 |
| Space (17) | 3.53 ms | 6.40 ms | 7.00 ms (`ringWorld`) | 0.90 ms | 8.60 ms (`spaceWhales`) | 0.71 | 0.73 | 1.04 | 0.12 | 2.11 |

### Scale 1.5 (2880x1800 internal) — uncontended

| Theme (events) | Med GPU | P95 GPU | Worst GPU | Med CPU | Worst Start Wall | Shadow | GBuffer | Shade | Mipmap | Print |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Japan (30) | 12.03 ms | 13.82 ms | **17.15 ms** (`worldRoll`) | 0.90 ms | 16.70 ms (`worldRoll`) | 0.83 | 8.19 | 1.86 | 0.00 | 1.94 |
| Greek (18) | 11.45 ms | 15.71 ms | **16.24 ms** (`underworld`) | 1.00 ms | 16.00 ms (`medusa`) | 0.79 | 7.87 | 1.98 | 0.00 | 1.89 |
| City (18) | 14.05 ms | 16.26 ms | **16.36 ms** (`neonDragon`) | 1.00 ms | **41.50 ms** (`mechs`, **28.8 ms CPU**) | 1.42 | 4.46 | 7.24 | 0.14 | 2.08 |
| Space (17) | 4.14 ms | 8.60 ms | 9.10 ms (`ringWorld`) | 0.90 ms | 9.30 ms (`spaceWhales`) | 0.69 | 0.94 | 1.48 | 0.14 | 1.97 |

### Rust listener (`listener --offline`, 226.05s / 22,604 frames of test song, 48 kHz stereo f32)

- Median of 5 runs: **1464.4 ms** (0.0648 ms/frame, 0.65% of 1 CPU core realtime).

### Primary bottlenecks identified

1. **GBuffer terrain fragment shader (`fsGeo` with `#define GROUND`)**: 4.1 ms @ 1.0x, 8.2 ms @ 1.5x (up to 12.7 ms in `worldRoll`). Evaluates `height(p, 7)` 4 times per ground pixel via central differences (44 `noise()` fetches/pixel for Japan/Greek, plus both `land` and `isle` evaluated even when `sea` is 0 or 1).
2. **City shading (`shadeCity`)**: 3.0 ms @ 1.0x, 7.2 ms @ 1.5x (up to 8.7 ms in `lasers`). Calls `skyAt(reflect(rd, n))` on every building pixel even when concrete wall / lit room / far; calls `skyAt(r)` on every wet pixel before SSR even when SSR hits; recomputes `(p + r*s - uCam) * uView` matrix multiply every SSR step; redundant `path(z)` in `lightAt`.
3. **Unused shadow pass in City (`shadeCity` never samples `uShadow`)**: 1.4–2.7 ms wasted every frame rendering 2048x2048 depth for 728+ towers and all city actors.
4. **Post-process (`print`)**: 1.9–2.1 ms @ 1.0x–1.5x (fixed at output 1920x1200). Calls `sheet()` 9–11 times per pixel (2 texture reads each, even when `uSheet.a == 0` in City/Space, and without FXAA contrast early-out); evaluates 16-tap `bloom()` at full 1920x1200 output resolution in City/Space.
5. **Event-start CPU hitch (`mechs` / `equaliser` ~31–47 ms)**: `bandLevel()` in `city.js` lazily sorts all 5 song band arrays with JS `Array.prototype.sort` on first call; precomputing `song.peaks` in `addSignals()` eliminates it.
6. **Per-frame CPU & WebGL overhead**: `updateStrip()` binary-searches 2,048 times/frame; `use(prog)` re-uploads all 32+ uniforms and allocates arrays (`pal.flat()`, `list.flatMap()`, spread matrices) on every actor chunk and every pass.
7. **Rust listener CPU & latency**: per-frame `Vec` allocations in `hear()` and `Spectrum::transform()`; `Levels::correct_volume()` allocates & sorts 5 `Vec`s 100×/s even though `seconds` only updates 1×/s; `Tempo::comb_score` runs O(TEMPOS × period × beats) brute-force with non-contiguous `VecDeque` copy; `DrumWatch` rescans 150-element `VecDeque` for sum/max every frame; `stream_to_window` allocates per-frame `String`s and `pw-record` latency / buffering.

---

## Optimization Log
