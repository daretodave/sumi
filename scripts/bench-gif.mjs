// Benchmark animated GIF rendering: Sumi (renderGifSync / renderFramesSync) vs the JS pipeline
// (Satori + resvg + gifenc via htmlcsstoimage-free/lib/render.js `format: 'gif'`).
// Each engine/size/frame-count runs in its own child process: cold = import + first GIF, then N warm GIFs.
//   node scripts/bench-gif.mjs [--iters 5] [--ref Z:/htmlcsstoimage-free]
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { pathToFileURL, fileURLToPath } from 'node:url';

const args = process.argv.slice(2);
const opt = (n, d) => { const i = args.indexOf(n); return i >= 0 ? args[i + 1] : d; };
const REF_DIR = opt('--ref', 'Z:/htmlcsstoimage-free');
const ITERS = Number(opt('--iters', 5));

// Same scene for both engines: a rotating, growing gradient card with text, on a dark gradient stage.
const scene = (w, h) => `<div style="display:flex;width:${w}px;height:${h}px;background:linear-gradient(160deg,#0f172a,#1e1b4b);align-items:center;justify-content:center;font-family:Inter">
  <div style="display:flex;flex-direction:column;align-items:center;justify-content:center;width:{{ ${h * 0.2} + t*${h * 0.4} }}px;height:{{ ${h * 0.2} + t*${h * 0.4} }}px;background:linear-gradient(135deg,#f97316,#ec4899);border-radius:{{ t*${h * 0.12} }}px;transform:rotate({{ t*360 }}deg);box-shadow:0 12px 40px rgba(0,0,0,.45);color:#fff">
    <div style="font-size:${Math.round(h / 11)}px;font-weight:700">Sumi</div>
    <div style="font-size:${Math.round(h / 20)}px">frame {{ i }} / {{ n-1 }}</div>
  </div>
</div>`;

if (args[0] === '--child') {
  const [, engine, w, h, n, mode] = args;
  const [W, H, N] = [Number(w), Number(h), Number(n)];
  const html = scene(W, H);
  let run, bytes = 0;
  const t0 = performance.now();
  if (engine === 'sumi') {
    const sumi = createRequire(import.meta.url)('../index.js');
    run = mode === 'raw'
      ? () => { const r = sumi.renderFramesSync(html, { width: W, height: H, frameCount: N }); return r.frames.length * r.frames[0].length; }
      : () => sumi.renderGifSync(html, { width: W, height: H, frameCount: N, fps: 12 }).length;
  } else {
    process.chdir(REF_DIR);
    const { renderImage } = await import(pathToFileURL(`${REF_DIR}/lib/render.js`).href);
    run = async () => (await renderImage({ format: 'gif', html, width: W, height: H, frameCount: N, fps: 12 })).body.length;
  }
  bytes = await run();
  const cold = performance.now() - t0;
  const times = [];
  for (let i = 0; i < ITERS; i++) { const t = performance.now(); bytes = await run(); times.push(performance.now() - t); }
  console.log(JSON.stringify({ cold, times, bytes, rss: process.memoryUsage().rss / 1048576 }));
  process.exit(0);
}

const median = (a) => [...a].sort((x, y) => x - y)[Math.floor(a.length / 2)];
const rows = [];
for (const [W, H] of [[600, 340], [1000, 560]]) {
  for (const N of [24, 60]) {
    for (const [engine, mode, label] of [['ref', 'gif', 'satori+resvg+gifenc (JS)'], ['sumi', 'gif', 'sumi renderGifSync'], ['sumi', 'raw', 'sumi renderFramesSync (raw RGBA)']]) {
      const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), '--child', engine, W, H, N, mode, '--iters', ITERS, '--ref', REF_DIR], { encoding: 'utf8', maxBuffer: 1 << 26 });
      const line = r.stdout.trim().split('\n').filter((l) => l.startsWith('{')).pop();
      if (!line) { console.error(r.stderr); throw new Error('child failed'); }
      const d = JSON.parse(line);
      rows.push({ size: `${W}x${H}`, N, label, med: median(d.times), cold: d.cold, bytes: d.bytes, rss: d.rss, mode });
    }
  }
}
const ref = (r) => rows.find((x) => x.size === r.size && x.N === r.N && x.mode === 'gif' && x.label.startsWith('satori'));
const md = ['| size | frames | engine | total (ms) | ms / frame | output | vs JS | cold (ms) | RSS (MB) |', '|---|---|---|---|---|---|---|---|---|',
  ...rows.map((r) => `| ${r.size} | ${r.N} | ${r.label} | ${r.med.toFixed(0)} | ${(r.med / r.N).toFixed(1)} | ${r.mode === 'raw' ? (r.bytes / 1048576).toFixed(0) + ' MB raw' : (r.bytes / 1024).toFixed(0) + ' KB'} | ${r.label.startsWith('satori') ? '1x' : (ref(r).med / r.med).toFixed(1) + 'x faster'} | ${r.cold.toFixed(0)} | ${r.rss.toFixed(0)} |`)].join('\n');
console.log(`warm iterations: ${ITERS}, node ${process.version}, median of warm runs\n`);
console.log(md);
