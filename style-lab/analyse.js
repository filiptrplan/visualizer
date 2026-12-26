// Finds the beat grid, drum hits and sections of a song. Runs in the page and in Node.
function analyseSong(samples, rate) {
  const N = 2048, hop = Math.round(rate / 100), frames = Math.floor((samples.length - N) / hop), fps = rate / hop;
  const bandEdges = { sub: [30, 110], low: [110, 350], mid: [350, 2500], high: [2500, 7000], air: [7000, 16000] }, names = Object.keys(bandEdges);
  const energy = {}, flux = {}; for (const n of names) { energy[n] = new Float32Array(frames); flux[n] = new Float32Array(frames); }
  const window_ = Float32Array.from({ length: N }, (_, i) => .5 - .5 * Math.cos(2 * Math.PI * i / N)), re = new Float32Array(N), im = new Float32Array(N), prev = new Float32Array(N / 2);
  const reversed = new Uint16Array(N); for (let i = 0; i < N; i++) reversed[i] = (reversed[i >> 1] >> 1) | ((i & 1) * (N >> 1));
  const cosT = Float32Array.from({ length: N / 2 }, (_, i) => Math.cos(2 * Math.PI * i / N)), sinT = Float32Array.from({ length: N / 2 }, (_, i) => -Math.sin(2 * Math.PI * i / N));
  const bins = names.map(n => bandEdges[n].map(f => Math.round(f * N / rate)));
  for (let f = 0; f < frames; f++) {
    for (let i = 0; i < N; i++) { re[reversed[i]] = samples[f * hop + i] * window_[i]; im[i] = 0; }
    for (let len = 2; len <= N; len <<= 1) { const half = len >> 1, step = N / len;
      for (let i = 0; i < N; i += len) for (let j = 0, k = 0; j < half; j++, k += step) { const a = i + j, b = a + half, x = re[b] * cosT[k] - im[b] * sinT[k], y = re[b] * sinT[k] + im[b] * cosT[k]; re[b] = re[a] - x; im[b] = im[a] - y; re[a] += x; im[a] += y; } }
    names.forEach((n, bi) => { const [lo, hi] = bins[bi]; let e = 0, d = 0;
      for (let k = lo; k < hi; k++) { const p = re[k] * re[k] + im[k] * im[k], m = Math.log1p(Math.sqrt(p) * .5); e += p; d += Math.max(0, m - prev[k]); prev[k] = m; }
      energy[n][f] = Math.sqrt(e / (hi - lo)); flux[n][f] = d / (hi - lo); });
  }
  const centre = N / 2 / rate, timeOf = f => f / fps + centre, frameOf = t => Math.max(0, Math.min(frames - 1, Math.round((t - centre) * fps)));
  // Tempo: strongest comb over the whole song, coarse then fine, assuming a steady tempo.
  const onset = new Float32Array(frames); for (const n of names) { const mean = flux[n].reduce((a, b) => a + b) / frames; for (let f = 0; f < frames; f++) onset[f] += Math.min(flux[n][f] / mean, 6); }
  const sampleAt = (a, x) => { const i = Math.floor(x); return i < 0 || i + 1 >= a.length ? 0 : a[i] + (a[i + 1] - a[i]) * (x - i); };
  const comb = bpm => { const period = 60 / bpm * fps; let best = [-1, 0]; for (let p = 0; p < period; p += 1) { let s = 0, c = 0; for (let x = p; x < frames; x += period) { s += Math.max(sampleAt(onset, x), sampleAt(onset, x + 1)); c++; } if (s / c > best[0]) best = [s / c, p]; } return best; };
  let bpm = 0, score = -1, phase = 0; const tryBpm = b => { const [s, p] = comb(b); if (s > score) { score = s; bpm = b; phase = p; } };
  for (let b = 86; b < 180; b += .25) { const [s, p] = comb(b); const weighted = s * (b > 110 ? 1.08 : 1); if (weighted > score) { score = weighted; bpm = b; phase = p; } }
  score = -1; const coarse = bpm; for (let b = coarse - .3; b <= coarse + .3; b += .01) tryBpm(b);
  const beat = 60 / bpm, bar = beat * 4, firstBeat = timeOf(phase) % beat, duration = samples.length / rate;
  const prefix = {}; for (const n of names) { const p = prefix[n] = new Float64Array(frames + 1); for (let f = 0; f < frames; f++) p[f + 1] = p[f] + energy[n][f] ** 2; }
  const level = (n, from, to) => { const a = frameOf(from), b = Math.max(a + 1, frameOf(to)); return 10 * Math.log10((prefix[n][b] - prefix[n][a]) / (b - a) + 1e-3); };
  // Downbeat: the beat where bar-to-bar changes in the mix are sharpest.
  let start = firstBeat, sharpest = -1;
  for (let p = 0; p < 4; p++) { let s = 0; for (let t = firstBeat + p * beat + bar; t + bar < duration; t += bar) for (const n of ['sub', 'air']) s += Math.min(12, Math.abs(level(n, t, t + beat) - level(n, t - beat, t))); if (s > sharpest) { sharpest = s; start = firstBeat + p * beat; } }
  if (start >= bar - .05) start -= bar;
  const barCount = Math.floor((duration - start) / bar), barTime = b => start + b * bar, bars = Array.from({ length: barCount }, (_, b) => Object.fromEntries(names.map(n => [n, level(n, barTime(b), barTime(b + 1))])));
  // Drum hits: strongest onset near each 16th, kept when it stands out from its surroundings.
  const step = beat / 4, steps = Math.floor((duration - start) / step), strengthOf = weights => Float32Array.from({ length: steps }, (_, i) => { const c = frameOf(start + i * step); let m = 0; for (let f = Math.max(0, c - 3); f <= Math.min(frames - 1, c + 4); f++) { let v = 0; for (const n in weights) v += weights[n] * flux[n][f]; m = Math.max(m, v); } return m; });
  const pick = (weights, minRatio, dense = false) => { const s = strengthOf(weights), out = [], sorted = Float32Array.from(s).sort(), loud = sorted[Math.floor(steps * .97)];
    for (let i = 0; i < steps; i++) { let sum = 0, c = 0, peak = 0; for (let j = Math.max(0, i - 24); j < Math.min(steps, i + 25); j++) { sum += s[j]; c++; peak = Math.max(peak, s[j]); }
      const near = Math.min(...[-2, -1, 1, 2].map(k => s[i + k] ?? 0)); if ((s[i] > sum / c * minRatio || (dense && s[i] > .55 * loud && s[i] > near * 1.35 && s[i] > sum / c * 1.12)) && s[i] > .40 * peak && s[i] > .22 * loud && s[i] >= (s[i - 1] || 0) && s[i] > (s[i + 1] || 0)) out.push({ time: start + i * step, step: i % 16, bar: Math.floor(i / 16), strength: Math.min(1, s[i] / loud) }); } return out; };
  const snares = pick({ mid: 1, high: .8, low: .3 }, 1.5, true), onSnare = new Set(snares.filter(h => h.step === 4 || h.step === 12).map(h => h.time)), kicks = pick({ sub: 1, low: .8 }, 1.5, true).filter(h => !onSnare.has(h.time)), hats = pick({ air: 1 }, 1.25, true), accents = pick({ mid: 1, high: 1, air: .5 }, 2.9);
  // A loud click on the first step of the bar is the kick's attack, not a snare.
  for (let i = snares.length - 1; i >= 0; i--) if (snares[i].step === 0) { const [h] = snares.splice(i, 1); if (!kicks.some(k => k.time === h.time)) kicks.push(h); } kicks.sort((a, b) => a.time - b.time);
  // Sections with the whole song in view.
  const quantile = (n, q) => [...bars.map(b => b[n])].sort((x, y) => x - y)[Math.floor(q * (barCount - 1))], topAir = quantile('air', .92), topSub = quantile('sub', .85);
  const mean = (n, a, b) => { let s = 0, c = 0; for (let i = Math.max(0, a); i < Math.min(barCount, b); i++) { s += bars[i][n]; c++; } return c ? s / c : -20; };
  const isFull = bars.map((_, b) => mean('air', b, b + 2) > topAir - 5.5 && Math.max(bars[b].sub, bars[Math.min(b + 1, barCount - 1)].sub, bars[Math.max(b - 1, 0)].sub) > topSub - 9);
  const drops = []; for (let b = 0; b < barCount; b++) if (isFull[b]) { const last = drops.at(-1); if (last && b - last.end <= 3) last.end = b + 1; else drops.push({ start: b, end: b + 1 }); }
  const kept = drops.filter(d => d.end - d.start >= 8);
  for (const d of kept) { let s = d.start; while (s < d.end && !(bars[s].air > topAir - 5.5 && bars[s].sub > topSub - 9)) s++; d.start = s; d.gap = 0; while (d.gap < 4 && s - d.gap - 1 > 0 && bars[s - d.gap - 1].sub < bars[s].sub - 14) d.gap++; }
  const entry = bars.findIndex((_, b) => mean('sub', b, b + 4) > topSub - 9 && bars[b].sub > topSub - 9);
  return { bpm, beat, bar, start, duration, fps, frames, energy, flux, level, bars, barCount, barTime, kicks, snares, hats, accents, drops: kept, entry, topAir, topSub, live: liveState() };

  // What a listener without the future can know: everything here only looks backwards from time t.
  function liveState() {
    const rateHz = 20, n = Math.floor(duration * rateHz), out = { rate: rateHz, full: new Float32Array(n), build: new Float32Array(n), relief: new Float32Array(n), sub: new Float32Array(n), drops: [] }; let on = false, candidate = 0, quiet = 0, onTime = 0;
    for (let i = 0; i < n; i++) { const t = i / rateHz, air = level('air', t - beat * 2, t), sub = level('sub', t - beat * 2, t), airBefore = level('air', Math.max(0, t - bar * 6), t - bar), subLong = level('sub', Math.max(0, t - bar * 12), t - bar * 2), airLong = level('air', Math.max(0, t - bar * 16), t - bar * 8);
      const loud = air > 11 && sub > 41, jump = air - airBefore > 2.5; candidate = !on && loud && (jump || candidate) ? candidate + 1 : 0; if (candidate >= rateHz * .3) { on = true; onTime = t; quiet = 0; out.drops.push(t); }
      if (on) { const calm = level('air', t - bar * 1.5, t) < 8.5 || level('sub', Math.max(onTime, t - bar * 4), t) < 36; quiet = calm ? quiet + 1 : 0; if (quiet > rateHz * bar && t - onTime > bar * 3) on = false; }
      out.full[i] = on ? 1 : 0; out.build[i] = !on && t > bar * 16 && sub < subLong - 1.2 && airBefore > airLong + .6 && air > 5 ? 1 : 0; out.sub[i] = Math.max(0, Math.min(1, (sub - 20) / 28)); out.relief[i] = Math.max(0, Math.min(1, (level('low', t - bar * 2, t) - 24) / 14)); }
    return out;
  }
}
if (typeof module !== 'undefined') module.exports = { analyseSong };
