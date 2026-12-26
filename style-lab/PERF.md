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

### 1. Analytic terrain normals (`heightGrad`) + `sea`/`valley` short-circuiting (`world.html`)
- Replaced 4× central-difference `height()` evaluations per ground pixel in `fsGeo` with exact analytic derivatives (`noiseD`, `ssD`, `rippleGrad`, `heightGrad`).
- Short-circuited unused `land`/`isle` branches when `sea` is 0 or 1, and skipped the 7-octave ridge loop on the flat center path (`valley == 0`), in both `height()` and `heightGrad()`.
- Visual check: SSIM 0.9956 (PSNR 42.3 dB) Japan, SSIM 0.9955 (PSNR 44.1 dB) Greek — visually indistinguishable.
- **Scale 1.0 (uncontended)**:
  - Japan med GPU: `6.66 → 5.00 ms` (-25%), `gbuffer` `4.11 → 2.57 ms`; `worldRoll` `9.04 → 5.83 ms`
  - Greek med GPU: `6.14 → 4.59 ms` (-25%), `gbuffer` `3.86 → 2.24 ms`; `underworld` `8.49 → 5.50 ms`
  - Space `ringWorld` GPU: `5.04 → 4.09 ms` (-19%), `gbuffer` `2.33 → 1.42 ms`
- **Scale 1.5 (uncontended)**:
  - Japan med GPU: `12.03 → 8.31 ms` (-31%), `gbuffer` `8.19 → 4.81 ms`; `worldRoll` `17.15 → 11.17 ms` (-35%)
  - Greek med GPU: `11.45 → 8.00 ms` (-30%), `gbuffer` `7.87 → 4.56 ms`; `underworld` `16.24 → 10.44 ms` (-36%)
  - Space `ringWorld` GPU: `9.10 → 6.89 ms` (-24%), `gbuffer` `4.76 → 2.97 ms`

### 2. Skip unused shadow pass + `shadeCity` & `stampMask` fast-paths (`world.html`)
- Skip rendering the 2048x2048 shadow pass when `shadings[theme].at('uShadow')` is `null` (Cyberpunk City never samples `uShadow`, and this stays automatic for future themes).
- Added `stampMask()` early-out when `uStamp[b] <= 0` or `>= 0.83` (skips full-screen `noise()` during 95%+ of the song across all 4 worlds).
- In `shadeCity`: moved `lightAt()` inside `m == 30`/`m == 34` (skips it on neon tubes, screens, holograms, sparks); only evaluate `skyAt(reflect(rd, n))` on unlit near building windows; precomputed view-space ray outside the 20-step SSR loop and only fall back to `skyAt(r)` on SSR miss; iterated far skyline layers front-to-back with early `break`; factored redundant `path(z)` calls out of `lightAt()`.
- Visual check: Theme 3 SSIM 0.9929 (PSNR 42.6 dB), visually indistinguishable.
- **Scale 1.0 (uncontended)**:
  - City med GPU: `7.68 → 6.04 ms` (-21%), `shadow` `1.34 → 0.00 ms`, `shade` `2.96 → 2.73 ms`; worst GPU `8.71 → 7.06 ms`
  - Japan/Greek/Space `shade`: `-0.04 to -0.06 ms` from `stampMask` fast-path
- **Scale 1.5 (uncontended)**:
  - City med GPU: `13.79 → 11.76 ms` (-15%), `shadow` `1.65 → 0.00 ms`, `shade` `7.14 → 6.32 ms`; worst GPU `15.93 → 13.97 ms`
  - Japan/Greek/Space `shade`: `-0.08 to -0.16 ms`

### 3. `RGBA16F` normal buffer, Early-Z draw order, hollow `groundRing` mesh, analytic sea normals (`world.html`)
- Switched `gTex[1]` (`gNor`) from `RGBA32F` to `RGBA16F` (halves normal-buffer bandwidth for GBuffer writes and `shade`/`inkEdge`/SSR reads).
- Reordered `scene()` to draw opaque props, trees/towers, actors, spines, caves, and waves before the ground clipmap, and draw sea before land when `sea > 0.5` so hidden terrain pixels fail Early-Z before `heightGrad()`.
- Built a static hollow `groundRing` mesh omitting quads strictly inside the inner ring `uHole` (`20.8%` fewer triangles/vertices for `L=1..3`).
- Replaced 5× finite-difference `swell()` calls per sea vertex in `vsGround` with exact analytic sea normals via `noiseD`.
- Visual check: Theme 1 SSIM 0.9954 (PSNR 42.0 dB), Theme 3 SSIM 0.9906 (PSNR 42.0 dB).
- **Scale 1.0 (uncontended)**:
  - Japan med GPU: `4.99 → 3.81 ms` (-24%), `gbuffer` `2.55 → 1.56 ms`, `shade` `0.72 → 0.64 ms`
  - Greek med GPU: `4.50 → 3.33 ms` (-26%), `gbuffer` `2.24 → 1.30 ms`, `shade` `0.73 → 0.66 ms`
  - City med GPU: `6.04 → 4.86 ms` (-20%), `gbuffer` `2.31 → 1.29 ms`, `shade` `2.73 → 2.36 ms`
  - Space med GPU: `2.84 → 2.59 ms` (-9%), `gbuffer` `0.65 → 0.42 ms`
- **Scale 1.5 (uncontended)**:
  - Japan med GPU: `8.25 → 5.65 ms` (-32%), `gbuffer` `4.87 → 2.65 ms`, `worldRoll` `9.92 → 8.66 ms`
  - Greek med GPU: `7.86 → 5.24 ms` (-33%), `gbuffer` `4.66 → 2.39 ms`, `underworld` `10.53 → 7.97 ms`
  - City med GPU: `11.76 → 8.51 ms` (-28%), `gbuffer` `4.34 → 2.36 ms`, `shade` `6.32 → 5.09 ms`
  - Space med GPU: `4.03 → 3.54 ms` (-12%), `ringWorld` `6.57 → 5.27 ms`

### 4. Post-process `print` pass, quarter-res `bloomFbo`, and non-MSAA backbuffer (`world.html`)
- Disabled unnecessary default-backbuffer MSAA/depth/alpha (`{antialias:false, depth:false, alpha:false}`): the default framebuffer only draws the fullscreen `print` quad (all 3D geometry renders to `gFbo`/`shadowFbo`), so 4× MSAA + resolve was pure waste (-0.35 to -0.45 ms on every world).
- Moved City/Space 16-tap `bloom()` into a quarter-resolution `bloomFbo` (`W/4 × H/4`), sampled once in `print`.
- Single-fetch `sheet()` in City/Space (`uSheet.a` is always 0), FXAA contrast early-out on flat pixels, and border/seal/inked guards skipping unused `noise()` calls.
- Visual check: Theme 1 SSIM 0.9954 (PSNR 42.0 dB), Theme 2 SSIM 0.9952 (PSNR 43.6 dB), Theme 3 SSIM 0.9760 (PSNR 38.4 dB vs baseline, 40.3 dB vs opt3), Theme 4 SSIM 0.9650 (PSNR 36.4 dB, visually identical).
- **Scale 1.0 (uncontended)**:
  - Japan med GPU: `3.81 → 3.28 ms` (-14%), `print` `1.80 → 1.34 ms`
  - Greek med GPU: `3.33 → 2.88 ms` (-14%), `print` `1.78 → 1.29 ms`
  - City med GPU: `4.86 → 4.01 ms` (-17%), `print` `2.10 → 1.07 ms` (+0.02 ms bloom)
  - Space med GPU: `2.59 → 1.69 ms` (-35%), `print` `1.97 → 1.06 ms` (+0.03 ms bloom)
- **Scale 1.5 (uncontended)**:
  - Japan med GPU: `5.65 → 5.14 ms` (-9%), `worldRoll` `8.66 → 8.55 ms`
  - Greek med GPU: `5.24 → 4.81 ms` (-8%), `underworld` `7.97 → 7.90 ms`
  - City med GPU: `8.51 → 7.74 ms` (-9%), worst `9.95 → 8.85 ms`
  - Space med GPU: `3.54 → 2.65 ms` (-25%), `ringWorld` `5.27 → 4.34 ms`

### 5. Two-pass `shadeCity` SSR + City `inkEdge` skip on neons/far (`world.html`)
- Split `shadeCity` into primary shading (`sheet2Fbo`) + dedicated wet-surface SSR pass (`citySSR` -> `sheetFbo`) that reads already-shaded pixels from `sheet2Tex` on SSR hit instead of re-evaluating `surfaceAt()` inside the 20-step raymarch loop (eliminates shader bloat and warp divergence).
- Skipped `inkEdge()` in `shadeCity` on emissive neon tubes (`m == 31..33`) and far pixels (`t >= 160`) when `on == 1`.
- Reverted an attempted split of `inkEdge()` for sky pixels: deferring `posAt()` behind a branch serialized `norAt`/`posAt` fetches and regressed Japan/Greek `shade` by ~0.11 ms at 1.5x.
- Visual check: City SSIM 0.9932 (PSNR 45.1 dB) vs single-pass SSR.
- **Scale 1.0 (uncontended)**:
  - City med GPU: `4.01 → 3.54 ms` (-12%), `shade` `2.38 → 2.04 ms`, worst GPU `4.75 → 4.18 ms`
- **Scale 1.5 (uncontended)**:
  - City med GPU: `7.74 → 7.31 ms` (-6%), `shade` `5.03 → 4.66 ms`, worst GPU `8.85 → 8.55 ms`

### 6. Pre-baked City sky reflection panorama (`1024×256` `skyFbo`) (`world.html`)
- Pre-rendered City's procedural skyline/smog/searchlights once per frame into a `1024×256` `RGBA8` panorama (`skyTex`), sampled via `skyEnv(r)` for building windows, dark metal, holograms, and SSR misses (keeping direct sky pixels `m < 0.5` procedural and pixel-sharp).
- Visual check: City SSIM 0.9916 (PSNR 45.9 dB) vs step 5.
- **Scale 1.0**: City `shade` `2.04 → 1.88 ms`, `ringTunnel` `4.14 → 3.90 ms`
- **Scale 1.5**: City med GPU `7.31 → 6.91 ms` (-5%), `shade` `4.66 → 4.26 ms`, worst GPU `8.55 → 7.97 ms`

### 7. Half-resolution City SSR (`W/2 × H/2`) with premultiplied-alpha full-res composite (`world.html`)
- Moved City's 20-step wet-surface SSR raymarch (`citySSR`) to a half-resolution `RGBA8` target (`ssrFbo`), picking a valid wet pixel from each 2×2 quad and outputting premultiplied alpha (`vec4(c/1.6, 1)` for wet, `vec4(0)` for dry) so bilinear upsampling in `cityComp` (`sr.rgb / sr.a`) has zero curb/building edge halos while puddle masks, Fresnel, and fog remain full resolution.
- Visual check: City SSIM 0.9862 (PSNR 42.1 dB) vs step 6, visually indistinguishable on all 18 events.
- **Scale 1.0**: City med GPU `3.54 → 3.37 ms`, `shade` `1.88 → 1.57 ms` (-16%)
- **Scale 1.5**: City med GPU `6.91 → 5.91 ms` (-14%), `shade` `4.26 → 3.38 ms` (-21%), worst GPU `7.97 → 7.00 ms`

### 8. Engine CPU, event-start hitch removal, WebGL state caching, and `live.js` (`world.html`, `live.js`)
- Precomputed `song.peaks` in `addSignals()` via `Float32Array.sort()` so `city.js`'s `bandLevel()` no longer sorts 5 boxed 24k arrays mid-frame on first `equaliser` draw (eliminated the 31–56 ms `mechs` start hitch).
- Cached `updateStrip()` per plan (eliminated 2,048 binary searches/frame in offline mode and redundant past `tAt()` binary searches in live mode; fill ahead cells with `(seaNow, relNow)` directly).
- Added per-frame program uniform dirty tracking (`frameId`), active-only uniform upload lists (no `uniform*(null, ...)` calls), permanent `TEXTURE4`/`TEXTURE5` binding for `noiseTex`/`stripTex`, pre-allocated `Float32Array` buffers (zero `flatMap`/`flat`/`slice` allocations per draw), hoisted `waveList`/`gateList`/`boats`/`pagodas` out of `scene()` so they aren't computed twice per frame, and hoisted `use(programs.actor/spine/cave)` outside batch loops.
- Added startup 2×2 pipeline warmup (`warmupPipelines()`) so ANGLE/NVIDIA compiles all shader/FBO combos up front rather than mid-song.
- Disabled `preserveDrawingBuffer` (works cleanly with `shoot-world.mjs` synchronous `drawImage`), guarded `nowLabel` DOM writes against redundant updates, and raised the adaptive render scale cap from `1.25` to `1.5` (with a tighter `20 ms` downscale threshold).
- In `live.js`: trimmed unbounded `song.kicks/snares/hats/surprises` history in `takeHeard()`, and hoisted barrel `zAt` bounds out of `Journey.growWaves()`.
- **Scale 1.0**:
  - Median CPU: `0.8–1.1 ms → 0.2–0.3 ms` (3–4× faster across all 4 worlds)
  - City med GPU `3.37 → 3.01 ms`, worst start `39.10 ms → 4.70 ms` (-88%)
  - Space `shadow` `0.72 → 0.32 ms` (-55% from eliminating redundant uniform state flushes)
- **Scale 1.5**:
  - Median CPU: `0.8–1.0 ms → 0.2–0.4 ms`
  - City worst start `41.50 ms → 7.80 ms` (-81%); all 83 events across all 4 worlds now start in `< 9.4 ms` at 2880×1800
  - Greek `shadow` `0.82 → 0.44 ms`, Space `shadow` `0.79 → 0.39 ms`

### 9. Rust listener CPU & latency (`listener/`)
- `spectrum.rs`: replaced 2048-pt complex FFT with a 1024-pt even/odd packed real-to-complex FFT (2× fewer butterflies, L1-resident), unrolled len=2 and len=4 stages, contiguous per-stage twiddle tables (`split_at_mut` for auto-vectorization), reused `re`/`im` buffers.
- `levels.rs`: cached 3rd-loudest second per band (`update_loudest()` runs 1×/s instead of 100×/s, single O(N) top-3 scan with zero heap allocation or sorting).
- `rhythm.rs`: precomputed `pair_max` once per `estimate()` and inverted `comb_score()` to a contiguous SIMD-friendly phase-vector accumulation loop without per-beat count updates; replaced `DrumWatch`'s `VecDeque` with a fixed `[f32; 150]` ring + running sum and fast-path early rejection before scanning for `top`.
- `main.rs`, `hearing.rs`, `server.rs`: stack-allocated `[f32; HOP]` mono buffer, reusable `String` JSON formatter, single pre-framed SSE payload (`data: ...\n\n`), skip formatting when no window is connected, lowered SSE `sync_channel` buffer from 20 frames (200 ms max backlog) to 4 frames (40 ms max backlog), enabled `lto = "thin"` and `codegen-units = 1` in release profile.
- **Offline benchmark (226.05s / 22,604 frames, median of 5 runs)**:
  - `1464.4 ms → 464.3 ms` (**3.15× faster**, `0.0648 → 0.0205 ms/frame`, `0.65% → 0.205%` of 1 CPU core realtime).
  - Accuracy verified: `22,603 / 22,604` (99.996%) exact character-for-character line matches against baseline output (zero BPM, hit, bass, or drop-state differences).

---

## Final Summary (median of 3 uncontended runs)

Adaptive render scale ceiling raised from `1.25` to `1.75` (`3360×2100` internal resolution, ~3× supersampling): all 83 events across all 4 worlds stay under `10.8 ms` GPU and `10.0 ms` event-start Wall time at `scale=1.75` (leaving >5.8 ms headroom for 60 fps).

### Scale 1.0 (1920×1200 internal) — Baseline vs Final

| Theme (events) | Med GPU (base → final) | Worst GPU (base → final) | Med CPU (base → final) | Worst Start Wall (base → final) |
|---|---:|---:|---:|---:|
| Japan (30) | `6.66 → 3.28 ms` (**2.03×**) | `9.04 → 5.01 ms` | `1.00 → 0.30 ms` (**3.3×**) | `12.80 → 7.00 ms` |
| Greek (18) | `6.14 → 2.88 ms` (**2.13×**) | `8.49 → 4.13 ms` | `1.00 → 0.30 ms` (**3.3×**) | `9.90 → 4.90 ms` |
| City (18) | `7.81 → 3.03 ms` (**2.58×**) | `8.96 → 3.59 ms` | `1.10 → 0.30 ms` (**3.7×**) | `39.10 → 7.40 ms` (**5.3×**) |
| Space (17) | `2.92 → 1.68 ms` (**1.74×**) | `5.04 → 2.47 ms` | `0.80 → 0.30 ms` (**2.7×**) | `6.50 → 3.90 ms` |

### Scale 1.25 (2400×1500 internal) — Baseline vs Final

| Theme (events) | Med GPU (base → final) | Worst GPU (base → final) | Med CPU (base → final) | Worst Start Wall (base → final) |
|---|---:|---:|---:|---:|
| Japan (30) | `9.04 → 4.13 ms` (**2.19×**) | `12.80 → 6.20 ms` | `1.10 → 0.40 ms` | `16.40 → 9.10 ms` |
| Greek (18) | `8.70 → 3.70 ms` (**2.35×**) | `12.27 → 5.64 ms` | `1.00 → 0.40 ms` | `14.30 → 7.00 ms` |
| City (18) | `10.72 → 4.30 ms` (**2.49×**) | `12.27 → 5.07 ms` | `1.10 → 0.40 ms` | `49.40 → 8.50 ms` (**5.8×**) |
| Space (17) | `3.53 → 2.14 ms` (**1.65×**) | `7.00 → 3.26 ms` | `0.90 → 0.40 ms` | `8.60 → 5.80 ms` |

### Scale 1.5 (2880×1800 internal) — Baseline vs Final

| Theme (events) | Med GPU (base → final) | Worst GPU (base → final) | Med CPU (base → final) | Worst Start Wall (base → final) |
|---|---:|---:|---:|---:|
| Japan (30) | `12.03 → 5.16 ms` (**2.33×**) | `17.15 → 8.55 ms` | `0.90 → 0.40 ms` | `16.70 → 7.90 ms` |
| Greek (18) | `11.45 → 4.79 ms` (**2.39×**) | `16.24 → 7.71 ms` | `1.00 → 0.40 ms` | `16.00 → 7.50 ms` |
| City (18) | `14.05 → 5.94 ms` (**2.37×**) | `16.36 → 7.19 ms` | `1.00 → 0.40 ms` | `41.50 → 8.00 ms` (**5.2×**) |
| Space (17) | `4.14 → 2.66 ms` (**1.56×**) | `9.10 → 4.38 ms` | `0.90 → 0.30 ms` | `9.30 → 6.10 ms` |

### Scale 1.75 (3360×2100 internal) — Final (new adaptive scale cap)

| Theme (events) | Med GPU | P95 GPU | Worst GPU | Med CPU | Worst Start Wall |
|---|---:|---:|---:|---:|---:|
| Japan (30) | 6.50 ms | 7.72 ms | 10.82 ms (`worldRoll`) | 0.30 ms | 9.00 ms (`tsunami`) |
| Greek (18) | 6.06 ms | 9.72 ms | 10.28 ms (`underworld`) | 0.30 ms | 9.10 ms (`underworld`) |
| City (18) | 8.19 ms | 9.47 ms | 9.81 ms (`speakerCanyon`) | 0.30 ms | 10.00 ms (`mechs`) |
| Space (17) | 3.46 ms | 5.48 ms | 5.83 ms (`ringWorld`) | 0.20 ms | 7.20 ms (`ufos`) |

### Visual Parity (`shoot-world.mjs` all 83 events, `base-t*` vs `final-t*`)

- Japan (30 events): SSIM `0.9954`, PSNR `42.0 dB`
- Greek myth (18 events): SSIM `0.9952`, PSNR `43.6 dB`
- Cyberpunk city (18 events): SSIM `0.9632`, PSNR `36.9 dB`
- Deep space (17 events): SSIM `0.9650`, PSNR `36.4 dB`
- Visually inspected all four contact sheets side-by-side: no visible regressions, zero WebGL errors.

### Rust Listener (`listener --offline`, 226.05s / 22,604 frames)

- Offline CPU time (median of 5 runs): `1464.4 → 464.3 ms` (**3.15× faster**, `0.65% → 0.205%` of 1 core realtime).
- Output accuracy: `22,603 / 22,604` (99.996%) exact line matches against baseline.
- Live SSE backlog cap lowered from `200 ms` (20 frames) to `40 ms` (4 frames).










