// Benchmark Sumi vs a JS SVG pipeline (the reference). Each engine/case runs in its own child process
// (so RSS is isolated). Cold = import + first render; warm = 50 further renders.
//   node scripts/bench.mjs [--iters 50] [--ref Z:/htmlcsstoimage-free]
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { pathToFileURL, fileURLToPath } from 'node:url';
import { ALL_CASES } from '../test/fixtures.mjs';

const args = process.argv.slice(2);
const opt = (n, d) => { const i = args.indexOf(n); return i >= 0 ? args[i + 1] : d; };
const REF_DIR = opt('--ref', 'Z:/htmlcsstoimage-free');
const ITERS = Number(opt('--iters', 50));
const CASES = ['tpl-og-card', 'text-heavy'];

if (args[0] === '--child') {
  const [, engine, name] = args;
  const c = ALL_CASES.find((x) => x.name === name);
  const mb = () => process.memoryUsage().rss / 1048576;
  const t0 = performance.now();
  let render;
  if (engine === 'sumi') {
    const sumi = createRequire(import.meta.url)('../index.js');
    render = async () => sumi.renderSync(c.html, { width: c.width, height: c.height, css: c.css });
  } else {
    process.chdir(REF_DIR);
    const { renderImage } = await import(pathToFileURL(`${REF_DIR}/lib/render.js`).href);
    render = async () => (await renderImage({ html: c.html, css: c.css ?? '', width: c.width, height: c.height })).body;
  }
  await render();
  const cold = performance.now() - t0;
  const times = [];
  for (let i = 0; i < ITERS; i++) { const t = performance.now(); await render(); times.push(performance.now() - t); }
  console.log(JSON.stringify({ cold, times, rss: mb() }));
  process.exit(0);
}

const pct = (a, p) => [...a].sort((x, y) => x - y)[Math.min(a.length - 1, Math.floor((p / 100) * a.length))];
const rows = [];
for (const name of CASES) {
  for (const engine of ['ref', 'sumi']) {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), '--child', engine, name, '--iters', ITERS, '--ref', REF_DIR], { encoding: 'utf8', maxBuffer: 1 << 26 });
    const line = r.stdout.trim().split('\n').filter((l) => l.startsWith('{')).pop();
    if (!line) { console.error(r.stderr); throw new Error('child failed'); }
    const d = JSON.parse(line);
    rows.push({ name, engine: engine === 'ref' ? 'JS SVG pipeline' : 'sumi', cold: d.cold, med: pct(d.times, 50), p95: pct(d.times, 95), rss: d.rss });
  }
}
const md = ['| case | engine | cold (ms) | warm median (ms) | warm p95 (ms) | RSS after (MB) |', '|---|---|---|---|---|---|',
  ...rows.map((r) => `| ${r.name} | ${r.engine} | ${r.cold.toFixed(0)} | ${r.med.toFixed(2)} | ${r.p95.toFixed(2)} | ${r.rss.toFixed(0)} |`)].join('\n');
console.log(`iterations: ${ITERS}, node ${process.version}\n`); console.log(md);
