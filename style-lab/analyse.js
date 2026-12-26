// Finds the beat grid, drum hits, sections and expressive musical signals of a song. Runs in the page and in Node.
function analyseSong(samples, rate, leftSamples = null, rightSamples = null) {
  const N = 2048, hop = Math.round(rate / 100), frames = Math.floor((samples.length - N) / hop), fps = rate / hop;
  const bandEdges = { sub: [30, 110], low: [110, 350], mid: [350, 2500], high: [2500, 7000], air: [7000, 16000] }, names = Object.keys(bandEdges);
  const energy = {}, flux = {}; for (const n of names) { energy[n] = new Float32Array(frames); flux[n] = new Float32Array(frames); }
  const brightness = new Float32Array(frames), width = new Float32Array(frames), vocal = new Float32Array(frames), pitch = new Float32Array(frames), tonalHue = new Float32Array(frames), chordChange = new Float32Array(frames), flatnessHigh = new Float32Array(frames);
  const noveltyArr = new Float32Array(frames), energyCurve = new Float32Array(frames), wobble = new Float32Array(frames), wobbleRate = new Float32Array(frames);
  const window_ = Float32Array.from({ length: N }, (_, i) => .5 - .5 * Math.cos(2 * Math.PI * i / N)), re = new Float32Array(N), im = new Float32Array(N), prev = new Float32Array(N / 2), prev2 = new Float32Array(N / 2), curLog = new Float32Array(N / 2);
  const reversed = new Uint16Array(N); for (let i = 0; i < N; i++) reversed[i] = (reversed[i >> 1] >> 1) | ((i & 1) * (N >> 1));
  const cosT = Float32Array.from({ length: N / 2 }, (_, i) => Math.cos(2 * Math.PI * i / N)), sinT = Float32Array.from({ length: N / 2 }, (_, i) => -Math.sin(2 * Math.PI * i / N));
  const bins = names.map(n => bandEdges[n].map(f => Math.round(f * N / rate)));
  const binLogF = Float32Array.from({ length: N / 2 }, (_, k) => { const f = Math.max(20, k * rate / N); return Math.max(0, Math.min(1, (Math.log(f) - Math.log(100)) / (Math.log(10000) - Math.log(100)))); });
  const binPc = new Int8Array(N / 2).fill(-1), binPcW = new Float32Array(N / 2);
  for (let k = 1; k < N / 2; k++) { const f = k * rate / N; if (f >= 105 && f <= 2600) { const m = 69 + 12 * Math.log2(f / 440), r = Math.round(m); binPc[k] = ((r % 12) + 12) % 12; binPcW[k] = Math.max(.15, 1 - Math.abs(m - r) * 1.6); } }
  const cFast = new Float32Array(12).fill(1 / 12), cMed = new Float32Array(12).fill(1 / 12), cSlow = new Float32Array(12).fill(1 / 12);
  let hueX = 1, hueY = 0, smPitch = .5, smVocal = 0, smBright = .35, smWidth = 0;
  const profBands = [40, 100, 220, 480, 1050, 2300, 5000, 10000, 16500].map(f => Math.max(1, Math.min(N / 2 - 1, Math.round(f * N / rate))));
  const profiles = Array.from({ length: 8 }, () => new Float32Array(frames));
  const hasStereo = leftSamples && rightSamples && leftSamples.length === samples.length;
  for (let f = 0; f < frames; f++) {
    const base = f * hop;
    for (let i = 0; i < N; i++) { re[reversed[i]] = samples[base + i] * window_[i]; im[i] = 0; }
    for (let len = 2; len <= N; len <<= 1) { const half = len >> 1, step = N / len;
      for (let i = 0; i < N; i += len) for (let j = 0, k = 0; j < half; j++, k += step) { const a = i + j, b = a + half, x = re[b] * cosT[k] - im[b] * sinT[k], y = re[b] * sinT[k] + im[b] * cosT[k]; re[b] = re[a] - x; im[b] = im[a] - y; re[a] += x; im[a] += y; } }
    for (let k = 1; k < N / 2; k++) curLog[k] = Math.log1p(Math.hypot(re[k], im[k]) * .5);
    names.forEach((n, bi) => { const [lo, hi] = bins[bi]; let e = 0, d = 0;
      for (let k = lo; k < hi; k++) { const p = re[k] * re[k] + im[k] * im[k], ref = Math.max(prev[k], prev[Math.max(1, k - 1)], prev[Math.min(N / 2 - 1, k + 1)], prev2[k]); e += p; d += Math.max(0, curLog[k] - ref); }
      energy[n][f] = Math.sqrt(e / Math.max(1, hi - lo)); flux[n][f] = d / Math.max(1, hi - lo); });
    for (let b = 0; b < 8; b++) { let s = 0, lo = profBands[b], hi = Math.max(lo + 1, profBands[b + 1]); for (let k = lo; k < hi; k++) s += re[k] * re[k] + im[k] * im[k]; profiles[b][f] = Math.log1p(Math.sqrt(s / (hi - lo)) * .5); }
    let cn = 0, cd = 0, hl = 0, ha = 0; const hiLo = Math.round(1200 * N / rate), hiHi = Math.min(N / 2, Math.round(7500 * N / rate));
    for (let k = 4; k < Math.min(N / 2, Math.round(10500 * N / rate)); k++) { const m = Math.hypot(re[k], im[k]); cn += m * binLogF[k]; cd += m; }
    for (let k = hiLo; k < hiHi; k++) { const p = re[k] * re[k] + im[k] * im[k] + 1e-12; hl += Math.log(p); ha += p; }
    const flHi = ha > 1e-10 ? Math.min(1, Math.exp(hl / Math.max(1, hiHi - hiLo)) / (ha / Math.max(1, hiHi - hiLo))) : 0;
    flatnessHigh[f] = flHi; smBright += ((cd > 1e-6 ? cn / cd : 0) - smBright) * .08; brightness[f] = smBright;
    if (hasStereo) { let me = 0, se = 0; for (let i = 0; i < hop; i++) { const m = .5 * (leftSamples[base + i] + rightSamples[base + i]), s = .5 * (leftSamples[base + i] - rightSamples[base + i]); me += m * m; se += s * s; } const rw = me + se > 1e-8 ? Math.min(1, Math.sqrt(se / (me + se)) * 1.85) : 0; smWidth += (rw - smWidth) * .08; width[f] = smWidth; }
    const chr = new Float32Array(12); let pn = 0, pd = 0, pp = 0, vt = 0, va = 0;
    for (let k = 4; k < Math.min(N / 2 - 1, Math.round(3300 * N / rate)); k++) { const m = Math.hypot(re[k], im[k]), nb = .5 * (Math.hypot(re[k - 1], im[k - 1]) + Math.hypot(re[k + 1], im[k + 1])), ton = Math.max(0, m - nb * .85);
      const pc = binPc[k]; if (pc >= 0) chr[pc] += ton * binPcW[k];
      const hz = k * rate / N; if (hz >= 230 && hz <= 2460) { const np = (Math.log(hz) - Math.log(230)) / (Math.log(2460) - Math.log(230)); pn += ton * ton * np; pd += ton * ton; if (ton > pp) pp = ton; }
      if (hz >= 350 && hz <= 3200) { vt += ton; va += m; } }
    const cs = chr.reduce((a, b) => a + b, 0), tGate = Math.max(0, Math.min(1, 1 - flHi * 1.2));
    if (cs > 1e-5 && tGate > .1) { for (let i = 0; i < 12; i++) { const v = chr[i] / cs; cFast[i] += (v - cFast[i]) * .09 * tGate; cMed[i] += (v - cMed[i]) * .012 * tGate; cSlow[i] += (v - cSlow[i]) * .0025 * tGate; }
      let vx = 0, vy = 0; for (let pc = 0; pc < 12; pc++) { const a = ((pc * 7) % 12) * Math.PI / 6; vx += cFast[pc] * Math.cos(a); vy += cFast[pc] * Math.sin(a); }
      hueX += (vx - hueX) * .05; hueY += (vy - hueY) * .05; tonalHue[f] = ((Math.atan2(hueY, hueX) % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI) / (2 * Math.PI);
      let cc = 0; for (let i = 0; i < 12; i++) cc += Math.abs(cFast[i] - cMed[i]); chordChange[f] = Math.max(0, Math.min(1, (cc - .14) / .55)) * tGate; }
    else tonalHue[f] = f ? tonalHue[f - 1] : 0;
    const pConf = Math.min(1, pp * .08) * Math.max(0, 1 - flHi); if (pd > 1e-8 && pConf > .12) smPitch += ((pn / pd) - smPitch) * Math.min(.18, .14 * pConf); pitch[f] = smPitch;
    const midP = energy.mid[f] ** 2, subP = energy.sub[f] ** 2, airP = energy.air[f] ** 2, midProm = midP / (subP * .06 + midP + airP * 2.5 + 1e-8);
    const vRaw = va > 1e-6 ? Math.min(1, (vt / va) * 2.2 * midProm * Math.max(0, 1 - flHi * 1.1)) : 0; smVocal += (vRaw - smVocal) * .04; vocal[f] = smVocal;
    prev2.set(prev); prev.set(curLog);
  }
  const centre = N / 2 / rate, timeOf = f => f / fps + centre, frameOf = t => Math.max(0, Math.min(frames - 1, Math.round((t - centre) * fps)));
  // Key estimation from whole-song slow chroma (Krumhansl-Schmuckler profiles).
  const MAJ = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88], MIN = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
  const cMean = cSlow.reduce((a, b) => a + b, 0) / 12; let key = 0, minor = false, bestK = -1e9;
  for (let sh = 0; sh < 12; sh++) { let mj = 0, mn = 0; for (let i = 0; i < 12; i++) { const v = cSlow[(i + sh) % 12] - cMean; mj += v * MAJ[i]; mn += v * MIN[i]; } if (mj > bestK) { bestK = mj; key = sh; minor = false; } if (mn > bestK) { bestK = mn; key = sh; minor = true; } }
  // Tempo: harmonic comb over the whole song (91..186 BPM) with 2:3 polyrhythm resolution.
  const onset = new Float32Array(frames); for (const n of names) { const mean = flux[n].reduce((a, b) => a + b) / Math.max(1, frames); for (let f = 0; f < frames; f++) onset[f] += Math.min(flux[n][f] / Math.max(mean, 1e-4), 6); }
  const sampleAt = (a, x) => { const i = Math.floor(x); return i < 0 || i + 1 >= a.length ? 0 : a[i] + (a[i + 1] - a[i]) * (x - i); };
  const comb = bpm => { const period = 60 / bpm * fps; let best = [-1, 0]; for (let p = 0; p < period; p += 1) { let s = 0, c = 0; for (let x = p; x < frames; x += period) { s += Math.max(sampleAt(onset, x), sampleAt(onset, x + 1)); c++; } if (s / c > best[0]) best = [s / c, p]; } return best; };
  const scores = []; for (let b = 91; b <= 185; b += .25) { const [s, p] = comb(b); scores.push({ b, s: s * (b > 110 ? 1.06 : 1), p }); }
  let bestT = scores.reduce((a, b) => b.s > a.s ? b : a, scores[0]);
  const th = scores.find(x => Math.abs(x.b - bestT.b * 1.5) < .3); if (th && th.s > bestT.s * .86) bestT = th;
  let bpm = bestT.b, score = -1, phase = bestT.p;
  for (let b = bpm - .3; b <= bpm + .3; b += .01) { const [s, p] = comb(b); if (s > score) { score = s; bpm = b; phase = p; } }
  const beat = 60 / bpm, bar = beat * 4, firstBeat = ((timeOf(phase) % beat) + beat) % beat, duration = samples.length / rate;
  const prefix = {}; for (const n of names) { const p = prefix[n] = new Float64Array(frames + 1); for (let f = 0; f < frames; f++) p[f + 1] = p[f] + energy[n][f] ** 2; }
  const level = (n, from, to) => { const a = frameOf(from), b = Math.max(a + 1, frameOf(to)); return 10 * Math.log10((prefix[n][b] - prefix[n][a]) / (b - a) + 1e-3); };
  // Downbeat: combine bar-to-bar mix sharpness with kick-on-1 / snare-on-2,4 metric accent.
  let start = firstBeat, sharpest = -1;
  for (let p = 0; p < 4; p++) { let s = 0; for (let t = firstBeat + p * beat + bar; t + bar < duration; t += bar) { for (const n of ['sub', 'air']) s += Math.min(12, Math.abs(level(n, t, t + beat) - level(n, t - beat, t)));
      const f1 = frameOf(t), f2 = frameOf(t + beat), f3 = frameOf(t + 2 * beat), f4 = frameOf(t + 3 * beat);
      s += 2.5 * (flux.sub[f1] + flux.low[f1] - flux.sub[f3] * .5) + 1.5 * ((flux.high[f2] + flux.high[f4]) - (flux.high[f1] + flux.high[f3])); }
    if (s > sharpest) { sharpest = s; start = firstBeat + p * beat; } }
  if (start >= bar - .05) start -= bar;
  const barCount = Math.floor((duration - start) / bar), barTime = b => start + b * bar, bars = Array.from({ length: barCount }, (_, b) => Object.fromEntries(names.map(n => [n, level(n, barTime(b), barTime(b + 1))])));
  // Drum hits: strongest onset near each 16th, with broadband flatness gating and simultaneous kick+snare support.
  const step = beat / 4, steps = Math.floor((duration - start) / step), strengthOf = (weights, flatGate = 0) => Float32Array.from({ length: steps }, (_, i) => { const c = frameOf(start + i * step); let m = 0; for (let f = Math.max(0, c - 3); f <= Math.min(frames - 1, c + 4); f++) { let v = 0; for (const n in weights) v += weights[n] * flux[n][f]; if (flatGate) v *= .25 + .75 * Math.max(0, Math.min(1, (flatnessHigh[f] - .08) / .28)); m = Math.max(m, v); } return m; });
  const pick = (weights, minRatio, dense = false, flatGate = 0) => { const s = strengthOf(weights, flatGate), out = [], sorted = Float32Array.from(s).sort(), loud = sorted[Math.floor(steps * .97)] || 1;
    for (let i = 0; i < steps; i++) { let sum = 0, c = 0, peak = 0; for (let j = Math.max(0, i - 24); j < Math.min(steps, i + 25); j++) { sum += s[j]; c++; peak = Math.max(peak, s[j]); }
      const near = Math.min(...[-2, -1, 1, 2].map(k => s[i + k] ?? 0)); if ((s[i] > sum / c * minRatio || (dense && s[i] > .55 * loud && s[i] > near * 1.35 && s[i] > sum / c * 1.12)) && s[i] > .38 * peak && s[i] > .20 * loud && s[i] >= (s[i - 1] || 0) && s[i] > (s[i + 1] || 0)) out.push({ time: start + i * step, step: i % 16, bar: Math.floor(i / 16), strength: Math.min(1, s[i] / loud) }); } return out; };
  const snares = pick({ mid: 1, high: .9, low: .25 }, 1.5, true, 1), kicks = pick({ sub: 1, low: .85 }, 1.5, true), hats = pick({ air: 1 }, 1.25, true), accents = pick({ mid: 1, high: 1, air: .5 }, 2.9);
  for (let i = snares.length - 1; i >= 0; i--) if (snares[i].step === 0 && flatnessHigh[frameOf(snares[i].time)] < .18) { const [h] = snares.splice(i, 1); if (!kicks.some(k => k.time === h.time)) kicks.push(h); } kicks.sort((a, b) => a.time - b.time);
  const snareHalf = snares.filter(h => h.step === 8).length, snareTwoFour = snares.filter(h => h.step === 4 || h.step === 12).length, halfTime = snareHalf > snareTwoFour * 1.4;
  // Sections with the whole song in view.
  const quantile = (n, q) => [...bars.map(b => b[n])].sort((x, y) => x - y)[Math.floor(q * Math.max(0, barCount - 1))] ?? -20, topAir = quantile('air', .92), topSub = quantile('sub', .85);
  const mean = (n, a, b) => { let s = 0, c = 0; for (let i = Math.max(0, a); i < Math.min(barCount, b); i++) { s += bars[i][n]; c++; } return c ? s / c : -20; };
  const isFull = bars.map((_, b) => mean('air', b, b + 2) > topAir - 5.5 && Math.max(bars[b].sub, bars[Math.min(b + 1, barCount - 1)].sub, bars[Math.max(b - 1, 0)].sub) > topSub - 9);
  const drops = []; for (let b = 0; b < barCount; b++) if (isFull[b]) { const last = drops.at(-1); if (last && b - last.end <= 3) last.end = b + 1; else drops.push({ start: b, end: b + 1 }); }
  const kept = drops.filter(d => d.end - d.start >= 8);
  for (const d of kept) { let s = d.start; while (s < d.end && !(bars[s].air > topAir - 5.5 && bars[s].sub > topSub - 9)) s++; d.start = s; d.gap = 0; while (d.gap < 4 && s - d.gap - 1 > 0 && bars[s - d.gap - 1].sub < bars[s].sub - 14) d.gap++; }
  const entry = bars.findIndex((_, b) => mean('sub', b, b + 4) > topSub - 9 && bars[b].sub > topSub - 9);
  // Offline spectral novelty, relative energy, wobble, build tension, pre-drop, drop impact & switch-ups.
  const winN = Math.max(40, Math.min(180, Math.round(bar * fps * .8))), winO = Math.max(120, Math.min(450, Math.round(bar * fps * 3)));
  const profPrefix = profiles.map(a => { const p = new Float64Array(frames + 1); for (let i = 0; i < frames; i++) p[i + 1] = p[i] + a[i]; return p; });
  let smNov = 0, topFull = -20;
  for (let f = 0; f < frames; f++) {
    const t = timeOf(f), fullDb = .3 * level('sub', Math.max(0, t - bar), t) + .25 * level('low', Math.max(0, t - bar), t) + .2 * level('mid', Math.max(0, t - bar), t) + .15 * (level('high', Math.max(0, t - bar), t) + 10) + .1 * (level('air', Math.max(0, t - bar), t) + 16);
    if (fullDb > topFull) topFull = fullDb;
    energyCurve[f] = Math.max(0, Math.min(1, (fullDb - (topFull - 18)) / 18));
    if (f >= winN + winO) { let d2 = 0; for (let b = 0; b < 8; b++) { const mn = (profPrefix[b][f] - profPrefix[b][f - winN]) / winN, mo = (profPrefix[b][f - winN] - profPrefix[b][f - winN - winO]) / winO; d2 += (mn - mo) ** 2; } smNov += (Math.max(0, Math.min(1, (Math.sqrt(d2) - .20) / 2.6)) - smNov) * .08; noveltyArr[f] = smNov; }
  }
  // Wobble rate & depth from low+sub dB envelope autocorrelation (sampled every 10 frames).
  const bassDb = Float32Array.from({ length: frames }, (_, f) => Math.max(0, .35 * (20 * Math.log10(energy.sub[f] + 1e-3)) + .65 * (20 * Math.log10(energy.low[f] + 1e-3))));
  for (let f = 96; f < frames; f += 10) {
    const len = Math.min(128, f); let m = 0; for (let i = f - len; i < f; i++) m += bassDb[i]; m /= len;
    const act = Math.max(0, Math.min(1, (m - 24) / 14)); let e0 = 0; const x = new Float32Array(len); for (let i = 0; i < len; i++) { x[i] = bassDb[f - len + i] - m; e0 += x[i] * x[i]; }
    const rms = Math.sqrt(e0 / len); let rHz = 0, dep = 0;
    if (act > .15 && rms > .6 && e0 > 1e-4) {
      const acf = new Float32Array(66); let mx = 0, v = e0 / len;
      for (let lag = 5; lag <= 65 && lag < len; lag++) { let num = 0; for (let i = 0; i < len - lag; i++) num += x[i] * x[i + lag]; acf[lag] = (num / (len - lag)) / v; if (lag >= 6 && lag <= 64 && acf[lag] > mx) mx = acf[lag]; }
      if (mx >= .25) { for (let lag = 6; lag <= 64; lag++) if (acf[lag] >= mx * .85 && acf[lag] >= acf[lag - 1] && acf[lag] >= acf[lag + 1]) { rHz = fps / lag; dep = Math.min(1, Math.max(0, (acf[lag] - .22) / .62) * Math.min(1, (rms - .6) / 3.8)) * act; break; } }
    }
    for (let j = f; j < Math.min(frames, f + 10); j++) { wobble[j] = dep; wobbleRate[j] = rHz; }
  }
  const buildTension = new Float32Array(frames), preDrop = new Float32Array(frames), dropImpact = new Float32Array(frames), switchUps = [];
  for (const d of kept) {
    const bStart = Math.max(0, d.start - 10), dT = barTime(d.start);
    for (let f = frameOf(barTime(bStart)); f < frameOf(dT); f++) { const u = (timeOf(f) - barTime(bStart)) / Math.max(.1, dT - barTime(bStart)); buildTension[f] = Math.max(buildTension[f], Math.max(0, Math.min(1, u))); if (d.gap && timeOf(f) >= barTime(d.start - d.gap)) preDrop[f] = 1; }
    for (let f = frameOf(dT); f < Math.min(frames, frameOf(dT + 3)); f++) dropImpact[f] = Math.max(dropImpact[f], Math.exp(-(timeOf(f) - dT) * 2.2));
    // Detect mid-drop switch-ups at 8/16-bar phrase boundaries with strong spectral novelty.
    for (let b = d.start + 8; b < d.end - 4; b += 8) { const t = barTime(b), f = frameOf(t); if (noveltyArr[f] > .22 || (bars[b - 1]?.sub < bars[b]?.sub - 5)) { switchUps.push({ time: t, strength: .85 }); for (let k = f; k < Math.min(frames, frameOf(t + 2.5)); k++) dropImpact[k] = Math.max(dropImpact[k], .85 * Math.exp(-(timeOf(k) - t) * 2.2)); } }
  }
  const meterAt = t => {
    const pos = Math.max(0, (t - start) / beat), bi = Math.floor(pos), bp = pos - bi, barIdx = Math.floor(bi / 4), bib = bi % 4, barP = (bib + bp) / 4;
    const d0 = kept.findLast(d => barTime(d.start) <= t)?.start ?? 0, since = Math.max(0, barIdx - d0);
    return { beatPhase: bp, barPhase: barP, phrase8: ((since % 8) + barP) / 8, phrase16: ((since % 16) + barP) / 16, beatInBar: bib, barCount: barIdx, beatPulse: Math.exp(-bp * 6), downbeatPulse: Math.exp(-barP * 12), halfTime, key, minor, sure: true };
  };
  return { bpm, beat, bar, start, duration, fps, frames, energy, flux, level, bars, barCount, barTime, kicks, snares, hats, accents, drops: kept, entry, topAir, topSub, live: liveState(),
    energyCurve, novelty: noveltyArr, buildTension, preDrop, dropImpact, wobble, wobbleRate, tonalHue, key, minor, chordChange, pitch, vocal, width, brightness, halfTime, switchUps, meterAt };

  // What a listener without the future can know: everything here only looks backwards from time t.
  function liveState() {
    const rateHz = 20, n = Math.floor(duration * rateHz), out = { rate: rateHz, full: new Float32Array(n), build: new Float32Array(n), relief: new Float32Array(n), sub: new Float32Array(n), buildTension: new Float32Array(n), preDrop: new Float32Array(n), energy: new Float32Array(n), drops: [] }; let on = false, candidate = 0, quiet = 0, onTime = 0, bMem = 0;
    for (let i = 0; i < n; i++) { const t = i / rateHz, air = level('air', Math.max(0, t - .18), t), sub = level('sub', Math.max(0, t - .18), t), airBefore = level('air', Math.max(0, t - bar * 4), Math.max(0, t - .4)), subLong = level('sub', Math.max(0, t - bar * 10), Math.max(0, t - bar * 2)), airLong = level('air', Math.max(0, t - bar * 12), Math.max(0, t - bar * 4));
      const f = frameOf(t), cRise = Math.max(0, brightness[f] - brightness[frameOf(Math.max(0, t - bar * 3))]), bRaw = !on && t > bar * 3 && ((sub < subLong - 1.2 && airBefore > airLong + .6 && air > 4) || cRise > .06) ? Math.min(1, cRise * 5 + Math.max(0, airBefore - airLong) * .12) : 0;
      bMem = Math.max(bRaw, bMem * .97); const pre = !on && bMem > .25 && sub < 26 && air < 5 ? 1 : 0;
      const loud = air > 9.5 && sub > 39, jump = air - airBefore > 2.5 || sub - level('sub', Math.max(0, t - bar * 2), Math.max(0, t - .3)) > 5;
      candidate = !on && loud && (jump || pre > 0 || candidate) ? candidate + 1 : 0; if (candidate >= rateHz * (pre > 0 || bMem > .25 ? .14 : .25)) { on = true; onTime = t; quiet = 0; bMem = 0; out.drops.push(t); }
      if (on) { const calm = level('air', Math.max(0, t - bar * 1.4), t) < 7.5 || level('sub', Math.max(onTime, t - bar * 3), t) < 35; quiet = calm ? quiet + 1 : 0; if (quiet > rateHz * bar && t - onTime > bar * 3) on = false; }
      out.full[i] = on ? 1 : 0; out.build[i] = !on && (bRaw > .25 || pre > 0) ? 1 : 0; out.buildTension[i] = on ? 0 : Math.max(bRaw, pre * .8); out.preDrop[i] = pre; out.energy[i] = energyCurve[f]; out.sub[i] = Math.max(0, Math.min(1, (level('sub', Math.max(0, t - beat * 2), t) - 20) / 28)); out.relief[i] = Math.max(0, Math.min(1, (level('low', Math.max(0, t - bar * 2), t) - 24) / 14)); }
    return out;
  }
}
if (typeof module !== 'undefined') module.exports = { analyseSong };
