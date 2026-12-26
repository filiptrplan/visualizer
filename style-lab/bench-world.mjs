// Repeatable GPU + CPU benchmark for world.html across all 4 worlds and all events.
// Usage: node style-lab/bench-world.mjs [scale=1] [themes=1,2,3,4] [frames=5] [w=1920] [h=1200] [passes=0] [json=0]
import {spawn} from 'node:child_process';
import {mkdtempSync, rmSync} from 'node:fs';
import {dirname} from 'node:path';
import {fileURLToPath} from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const o = Object.fromEntries(process.argv.slice(2).map(a => a.split('=')));
const scale = parseFloat(o.scale ?? '1');
const themeList = (o.themes ?? '1,2,3,4').split(',').map(x => parseInt(x, 10)).filter(Boolean);
const framesPerEvent = parseInt(o.frames ?? '5', 10);
const width = parseInt(o.w ?? '1920', 10);
const height = parseInt(o.h ?? '1200', 10);
const measurePasses = o.passes === '1';
const asJson = o.json === '1';

const userDataDir = mkdtempSync('/tmp/vizbench-');
const useNv = !!process.env.DISPLAY && o.cpu !== '1';
const cmd = useNv ? 'nvidia-offload' : 'chromium';
const args = (useNv ? ['chromium', '--ozone-platform=x11'] : []).concat([
  '--headless=new',
  '--user-data-dir=' + userDataDir,
  '--use-angle=gl',
  '--enable-gpu',
  '--ignore-gpu-blocklist',
  '--allow-file-access-from-files',
  `--window-size=${width},${height + 100}`,
  '--mute-audio',
  '--remote-debugging-port=0',
  `file://${here}/world.html`,
]);

const child = spawn(cmd, args);
let cleaned = false;
const cleanup = code => {
  if (cleaned) return;
  cleaned = true;
  try { child.kill('SIGTERM'); } catch {}
  setTimeout(() => { try { child.kill('SIGKILL'); } catch {} }, 1000).unref();
  try { rmSync(userDataDir, {recursive: true, force: true}); } catch {}
  process.exit(code);
};
const killTimer = setTimeout(() => { console.error('bench timed out'); cleanup(1); }, 180000);

let stderrBuf = '';
const port = await new Promise((resolve, reject) => {
  child.stderr.on('data', d => {
    stderrBuf += d;
    const m = stderrBuf.match(/ws:\/\/127\.0\.0\.1:(\d+)/);
    if (m) resolve(m[1]);
  });
  child.on('exit', code => reject(new Error(`chromium exited early (${code}): ${stderrBuf.slice(0, 400)}`)));
});

await new Promise(r => setTimeout(r, 500));
const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = pages.find(x => x.type === 'page');
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise(r => ws.onopen = r);

let msgId = 0;
const pending = new Map();
ws.onmessage = e => {
  const m = JSON.parse(e.data);
  if (m.id && pending.has(m.id)) {
    const {resolve, reject} = pending.get(m.id);
    pending.delete(m.id);
    if (m.error) reject(new Error(m.error.message));
    else resolve(m.result);
  }
};
const cdp = (method, params = {}) => new Promise((resolve, reject) => {
  const id = ++msgId;
  pending.set(id, {resolve, reject});
  ws.send(JSON.stringify({id, method, params}));
});
const ev = async expression => {
  const r = await cdp('Runtime.evaluate', {expression, awaitPromise: true, returnByValue: true});
  if (r.exceptionDetails) {
    throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  }
  return r.result?.value;
};

await cdp('Emulation.setDeviceMetricsOverride', {width, height, deviceScaleFactor: 1, mobile: false});

for (let i = 0; i < 150; i++) {
  const done = await ev("typeof ready==='object'||!!document.getElementById('err')?.textContent");
  if (done) break;
  await new Promise(r => setTimeout(r, 150));
}

const init = await ev(`(async () => {
  if ($('err').textContent) throw new Error($('err').textContent);
  await ready;
  if (!song) throw new Error('no song loaded');
  manual = true;
  scale = ${scale};
  const dbg = gl.getExtension('WEBGL_debug_renderer_info');
  const tq = gl.getExtension('EXT_disjoint_timer_query_webgl2');
  window.__tq = tq;
  window.__px = new Uint8Array(4);
  window.__syncGpu = () => {
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, window.__px);
  };
  resize();
  return {
    renderer: dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER),
    hasTimerQuery: !!tq,
    canvasW: canvas.width,
    canvasH: canvas.height,
    renderW: W,
    renderH: H,
    themeNames: THEMES.map(t => t.name),
  };
})()`);

if (!asJson) {
  console.log(`GPU: ${init.renderer}`);
  console.log(`Canvas: ${init.canvasW}x${init.canvasH}  Internal: ${init.renderW}x${init.renderH} (scale=${scale})  TimerQuery: ${init.hasTimerQuery}`);
}

const allResults = [];

for (const themeNum of themeList) {
  const themeIdx = themeNum - 1;
  const themeRes = await ev(`(async () => {
    const tq = window.__tq;
    setTheme(${themeIdx});
    palette = 0;
    const names = Object.keys(SCENES);
    const waitFrame = () => new Promise(r => setTimeout(r, 0));

    // Warm up context and base shaders for this theme (3 frames on default state)
    render(60); window.__syncGpu();
    render(60.1); window.__syncGpu();
    render(60.2); window.__syncGpu();

    const readQueryMs = async (q) => {
      let tries = 0;
      while (!gl.getQueryParameter(q, gl.QUERY_RESULT_AVAILABLE) && tries++ < 300) {
        await waitFrame();
      }
      const ok = gl.getQueryParameter(q, gl.QUERY_RESULT_AVAILABLE) && !gl.getParameter(tq.GPU_DISJOINT_EXT);
      const ms = ok ? gl.getQueryParameter(q, gl.QUERY_RESULT) / 1e6 : null;
      gl.deleteQuery(q);
      return ms;
    };

    const measureFrame = async (t) => {
      window.__syncGpu();
      let q = null;
      if (tq) {
        gl.getParameter(tq.GPU_DISJOINT_EXT);
        q = gl.createQuery();
        gl.beginQuery(tq.TIME_ELAPSED_EXT, q);
      }
      const t0 = performance.now();
      render(t);
      const t1 = performance.now();
      if (tq) gl.endQuery(tq.TIME_ELAPSED_EXT);
      window.__syncGpu();
      const t2 = performance.now();
      const wallMs = t2 - t0;
      const cpuMs = t1 - t0;
      const qMs = (tq && q) ? await readQueryMs(q) : null;
      const gpuMs = qMs ?? wallMs;
      const err = gl.getError();
      return {cpuMs, wallMs, gpuMs, err};
    };

    // Optional pass-level GPU profiling by intercepting bindFramebuffer + generateMipmap
    const measurePassBreakdown = async (t) => {
      if (!tq) return null;
      const origBind = gl.bindFramebuffer.bind(gl);
      const origMip = gl.generateMipmap.bind(gl);
      let activeQ = null, currentPass = null;
      const passQueries = [];
      const switchPass = (name) => {
        if (activeQ) { gl.endQuery(tq.TIME_ELAPSED_EXT); activeQ = null; }
        if (name) {
          activeQ = gl.createQuery();
          passQueries.push([name, activeQ]);
          gl.beginQuery(tq.TIME_ELAPSED_EXT, activeQ);
        }
        currentPass = name;
      };
      gl.bindFramebuffer = (target, fbo) => {
        origBind(target, fbo);
        if (target === gl.FRAMEBUFFER) {
          if (fbo === shadowFbo) switchPass('shadow');
          else if (fbo === gFbo) switchPass('gbuffer');
          else if (fbo === sheetFbo || (typeof sheet2Fbo !== 'undefined' && fbo === sheet2Fbo) || (typeof ssrFbo !== 'undefined' && fbo === ssrFbo) || (typeof skyFbo !== 'undefined' && fbo === skyFbo)) switchPass('shade');
          else if (typeof bloomFbo !== 'undefined' && fbo === bloomFbo) switchPass('mipmap');
          else if (fbo === null) switchPass('print');
        }
      };
      gl.generateMipmap = (target) => {
        switchPass('mipmap');
        origMip(target);
        switchPass(null);
      };
      window.__syncGpu();
      gl.getParameter(tq.GPU_DISJOINT_EXT);
      render(t);
      switchPass(null);
      gl.bindFramebuffer = origBind;
      gl.generateMipmap = origMip;
      window.__syncGpu();
      const out = {};
      for (const [name, q] of passQueries) {
        const ms = await readQueryMs(q);
        out[name] = (out[name] ?? 0) + (ms ?? 0);
      }
      return out;
    };

    const events = [];
    for (const name of names) {
      const kind = SCENES[name].kind;
      const from = kind === 'calm' ? 60 : kind === 'build' ? 96 : 113;
      const tReplan0 = performance.now();
      forced = [{name, from, to: from + 8 * song.bar, length: 8 * song.bar, forced: true}];
      replan();
      const replanMs = performance.now() - tReplan0;

      // Event-start frame (right as event becomes active, no warmup for this event)
      const startFrame = await measureFrame(from + 0.08);

      // Steady-state frames (for waves/barrels/build-ups, sample deep into the event so curves are active)
      const steady = [];
      const baseOff = kind === 'build' ? 5.5 : 4.6;
      for (let f = 0; f < ${framesPerEvent}; f++) {
        steady.push(await measureFrame(from + baseOff + f * 0.15));
      }
      let passes = null;
      if (${measurePasses ? 'true' : 'false'}) {
        passes = await measurePassBreakdown(from + baseOff + 0.3);
      }
      const med = arr => { const s = arr.slice().sort((a,b) => a - b); return s[s.length >> 1]; };
      events.push({
        name,
        kind,
        replanMs,
        startCpuMs: startFrame.cpuMs,
        startGpuMs: startFrame.gpuMs,
        startWallMs: startFrame.wallMs,
        medCpuMs: med(steady.map(x => x.cpuMs)),
        medGpuMs: med(steady.map(x => x.gpuMs)),
        medWallMs: med(steady.map(x => x.wallMs)),
        maxGpuMs: Math.max(...steady.map(x => x.gpuMs)),
        maxWallMs: Math.max(...steady.map(x => x.wallMs)),
        maxCpuMs: Math.max(...steady.map(x => x.cpuMs)),
        passes,
        err: startFrame.err || steady.find(x => x.err)?.err || 0,
      });
    }
    return {theme: THEMES[${themeIdx}].name, themeIdx: ${themeIdx}, events};
  })()`);
  allResults.push(themeRes);
}

const med = arr => { const s = arr.slice().sort((a,b) => a - b); return s[s.length >> 1]; };
const p95 = arr => { const s = arr.slice().sort((a,b) => a - b); return s[Math.min(s.length - 1, Math.floor(s.length * 0.95))]; };

if (asJson) {
  console.log(JSON.stringify({init, scale, width, height, framesPerEvent, results: allResults}, null, 2));
} else {
  for (const r of allResults) {
    const gpus = r.events.map(e => e.medGpuMs);
    const cpus = r.events.map(e => e.medCpuMs);
    const walls = r.events.map(e => e.medWallMs);
    const worstGpu = r.events.reduce((a, b) => b.maxGpuMs > a.maxGpuMs ? b : a);
    const worstCpu = r.events.reduce((a, b) => b.maxCpuMs > a.maxCpuMs ? b : a);
    const worstStart = r.events.reduce((a, b) => b.startWallMs > a.startWallMs ? b : a);
    const errs = r.events.filter(e => e.err);
    console.log(`\n=== Theme ${r.themeIdx + 1}: ${r.theme} (${r.events.length} events) ===`);
    console.log(
      `  Steady median: GPU ${med(gpus).toFixed(2)} ms | CPU ${med(cpus).toFixed(2)} ms | Wall ${med(walls).toFixed(2)} ms (${(1000/med(walls)).toFixed(1)} fps)`
    );
    console.log(
      `  Steady p95:    GPU ${p95(gpus).toFixed(2)} ms | Wall ${p95(walls).toFixed(2)} ms`
    );
    console.log(
      `  Worst GPU:     ${worstGpu.name} (${worstGpu.kind}) -> GPU ${worstGpu.maxGpuMs.toFixed(2)} ms | CPU ${worstGpu.medCpuMs.toFixed(2)} ms | Wall ${worstGpu.maxWallMs.toFixed(2)} ms`
    );
    console.log(
      `  Worst CPU:     ${worstCpu.name} (${worstCpu.kind}) -> CPU ${worstCpu.maxCpuMs.toFixed(2)} ms | GPU ${worstCpu.medGpuMs.toFixed(2)} ms`
    );
    console.log(
      `  Worst start:   ${worstStart.name} (${worstStart.kind}) -> Wall ${worstStart.startWallMs.toFixed(2)} ms (GPU ${worstStart.startGpuMs.toFixed(2)}, CPU ${worstStart.startCpuMs.toFixed(2)}, replan ${worstStart.replanMs.toFixed(1)})`
    );
    if (measurePasses) {
      const pKeys = ['shadow', 'gbuffer', 'shade', 'mipmap', 'print'];
      const pStr = pKeys.map(k => {
        const vals = r.events.map(e => e.passes?.[k] ?? 0);
        return `${k}=${med(vals).toFixed(2)}`;
      }).join(' | ');
      console.log(`  Pass median:   ${pStr} ms`);
    }
    const top5 = r.events.slice().sort((a, b) => b.medGpuMs - a.medGpuMs).slice(0, 5);
    console.log('  Top 5 events (med GPU / med CPU / med Wall / start Wall):');
    for (const e of top5) {
      const pInfo = e.passes
        ? ` [sh=${(e.passes.shadow??0).toFixed(2)} gb=${(e.passes.gbuffer??0).toFixed(2)} sd=${(e.passes.shade??0).toFixed(2)} mp=${(e.passes.mipmap??0).toFixed(2)} pr=${(e.passes.print??0).toFixed(2)}]`
        : '';
      console.log(`    ${e.name.padEnd(18)} [${e.kind.padEnd(5)}] GPU ${e.medGpuMs.toFixed(2)} | CPU ${e.medCpuMs.toFixed(2)} | Wall ${e.medWallMs.toFixed(2)} | Start ${e.startWallMs.toFixed(2)}${pInfo}`);
    }
    if (errs.length) console.log('  GL ERRORS:', errs.map(e => `${e.name}:${e.err}`).join(', '));
  }
}

clearTimeout(killTimer);
ws.close();
cleanup(0);
