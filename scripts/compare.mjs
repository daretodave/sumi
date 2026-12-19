// Fidelity comparison: Sumi vs the existing Satori + resvg pipeline (htmlcsstoimage-free/lib/render.js).
//   node scripts/compare.mjs [--ref Z:/htmlcsstoimage-free] [caseName ...]
// Writes out/compare/<case>.png (sumi | reference | diff) and out/compare/report.md.
import { createRequire } from 'node:module';
import { mkdirSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { PNG } from 'pngjs';
import pixelmatch from 'pixelmatch';
import { ALL_CASES } from '../test/fixtures.mjs';

const require = createRequire(import.meta.url);
const sumi = require('../index.js');

const args = process.argv.slice(2);
const refIdx = args.indexOf('--ref');
const REF_DIR = refIdx >= 0 ? args.splice(refIdx, 2)[1] : 'Z:/htmlcsstoimage-free';
const only = args.filter((a) => !a.startsWith('--'));

process.chdir(REF_DIR); // render.js loads fonts relative to cwd
const { renderImage } = await import(pathToFileURL(`${REF_DIR}/lib/render.js`).href);

const OUT = new URL('../out/compare/', import.meta.url);
mkdirSync(OUT, { recursive: true });

// Flatten onto an opaque background so transparent-pixel RGB noise does not count.
function flatten(png, bg = [255, 255, 255]) {
  const d = Buffer.from(png.data);
  for (let i = 0; i < d.length; i += 4) {
    const a = d[i + 3] / 255;
    for (let c = 0; c < 3; c++) d[i + c] = Math.round(d[i + c] * a + bg[c] * (1 - a));
    d[i + 3] = 255;
  }
  return { width: png.width, height: png.height, data: d };
}

function crop(img, w, h) {
  if (img.width === w && img.height === h) return img;
  const data = Buffer.alloc(w * h * 4, 255);
  for (let y = 0; y < Math.min(h, img.height); y++) img.data.copy(data, y * w * 4, y * img.width * 4, (y * img.width + Math.min(w, img.width)) * 4);
  return { width: w, height: h, data };
}

const rows = [];
for (const c of ALL_CASES) {
  if (only.length && !only.includes(c.name)) continue;
  if (c.noCompare) { rows.push({ name: c.name, note: `skipped: ${c.noCompare}` }); continue; }
  const opts = { html: c.html, css: c.css ?? '', width: c.width, height: c.height, scale: c.scale ?? 1, background: c.background };
  let mine, ref, refErr;
  mine = PNG.sync.read(sumi.renderSync(c.html, { width: c.width, height: c.height, scale: c.scale, css: c.css, background: c.background }));
  try {
    ref = PNG.sync.read((await renderImage(opts)).body);
  } catch (e) {
    refErr = String(e.message ?? e).split('\n')[0].slice(0, 80);
  }
  if (!ref) { rows.push({ name: c.name, note: `reference failed: ${refErr}` }); continue; }
  const w = Math.max(mine.width, ref.width), h = Math.max(mine.height, ref.height);
  const a = crop(flatten(mine), w, h), b = crop(flatten(ref), w, h);
  const diff = new PNG({ width: w, height: h });
  const bad = pixelmatch(a.data, b.data, diff.data, w, h, { threshold: 0.1 });
  const badStrict = pixelmatch(a.data, b.data, null, w, h, { threshold: 0.1, includeAA: true });
  const pct = (bad / (w * h)) * 100;
  const sheet = new PNG({ width: w * 3 + 20, height: h });
  sheet.data.fill(200);
  const blit = (img, ox) => { for (let y = 0; y < h; y++) Buffer.from(img.data.buffer, img.data.byteOffset + y * w * 4, w * 4).copy(sheet.data, (y * sheet.width + ox) * 4); };
  blit(a, 0); blit(b, w + 10); blit(diff, 2 * w + 20);
  writeFileSync(new URL(`${c.name}.png`, OUT), PNG.sync.write(sheet));
  rows.push({ name: c.name, refNote: c.refNote, pct, pctAA: (badStrict / (w * h)) * 100, size: `${mine.width}x${mine.height}`, refSize: `${ref.width}x${ref.height}` });
}

const fmt = (r) => r.note ? `| ${r.name} | - | - | - | ${r.note} |` : `| ${r.name} | ${r.pct.toFixed(2)}% | ${r.pctAA.toFixed(2)}% | ${r.size}${r.size !== r.refSize ? ` (ref ${r.refSize})` : ''} | ${r.refNote ?? ''} |`;
const md = ['| case | mismatch (AA ignored) | mismatch (AA counted) | size | note |', '|---|---|---|---|---|', ...rows.map(fmt)].join('\n');
writeFileSync(new URL('report.md', OUT), md + '\n');
console.log(md);
