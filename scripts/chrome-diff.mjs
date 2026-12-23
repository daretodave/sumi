// Differential test: render snippets in real Chrome and in Sumi, compare the pixels, write side-by-side images.
//   node scripts/chrome-diff.mjs test/conformance/*.snippets.mjs [--out DIR] [--only NAME] [--threshold 0.1]
// A snippets file is an ES module whose default export is an array of
//   { name, html, css?, width?=400, height?=300, opts? }      (opts is merged into the Sumi render options)
// Both engines use the Inter font Sumi bundles, so text should match closely; use diff% as a guide and LOOK at the images
// (out/NAME.png is  chrome | sumi | diff).  Write snippets as ordinary standards HTML/CSS, and set `display` explicitly on
// containers (flex/grid/block) so the result does not depend on Sumi's default display mode.
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { pathToFileURL, fileURLToPath } from 'node:url';
import { PNG } from 'pngjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(import.meta.url);
const args = process.argv.slice(2);
const flag = (n, d) => { const i = args.indexOf(n); if (i < 0) return d; const v = args[i + 1]; args.splice(i, 2); return v; };
const OUT = path.resolve(flag('--out', path.join(root, 'chrome-diff-out')));
const ONLY = flag('--only', null);
const THRESH = Number(flag('--threshold', 0.1));
const LOOSE = Number(flag('--loose', 0.35));
const files = args.filter((a) => !a.startsWith('--'));
if (!files.length) { console.error('usage: node scripts/chrome-diff.mjs <snippets.mjs...> [--out DIR] [--only NAME]'); process.exit(2); }

const pptr = (() => {
  for (const p of ['puppeteer-core', process.env.PUPPETEER_CORE_PATH, 'C:/Users/me/AppData/Local/Temp/claude/s/209628974284/scratchpad/mob/node_modules/puppeteer-core'].filter(Boolean)) {
    try { return require(p); } catch {}
  }
  throw new Error('puppeteer-core not found; set PUPPETEER_CORE_PATH');
})();
const pixelmatch = (await import('pixelmatch')).default;
const sumi = require(path.join(root, 'index.js'));
const CHROME = process.env.CHROME || 'C:/Program Files/Google/Chrome/Application/chrome.exe';

const font = (f) => fs.readFileSync(path.join(root, 'fonts', f)).toString('base64');
const FONTCSS = [['Inter_400Regular.ttf', 400, 'normal'], ['Inter_400Regular_Italic.ttf', 400, 'italic'], ['Inter_700Bold.ttf', 700, 'normal'], ['Inter_700Bold_Italic.ttf', 700, 'italic']]
  .map(([f, w, s]) => `@font-face{font-family:Inter;font-weight:${w};font-style:${s};src:url(data:font/ttf;base64,${font(f)})}`).join('');

const flatten = (png) => { // straight RGBA over white
  const d = Buffer.from(png.data);
  for (let i = 0; i < d.length; i += 4) { const a = d[i + 3] / 255; for (let k = 0; k < 3; k++) d[i + k] = Math.round(d[i + k] * a + 255 * (1 - a)); d[i + 3] = 255; }
  return { width: png.width, height: png.height, data: d };
};

fs.mkdirSync(OUT, { recursive: true });
const browser = await pptr.launch({ executablePath: CHROME, headless: 'new', args: ['--no-sandbox', '--force-color-profile=srgb'] });
const rows = [];
for (const f of files) {
  const snippets = (await import(pathToFileURL(path.resolve(f)).href)).default;
  for (const s of snippets) {
    if (ONLY && s.name !== ONLY) continue;
    const w = s.width ?? 400, h = s.height ?? 300;
    const row = { name: s.name, file: path.basename(f), diffPct: null, error: null };
    try {
      const page = await browser.newPage();
      await page.setViewport({ width: w, height: h, deviceScaleFactor: 1 });
      await page.emulateMediaFeatures([{ name: 'prefers-color-scheme', value: 'light' }]);
      await page.setContent(`<!doctype html><html><head><meta charset="utf-8"><meta name="color-scheme" content="light"><style>${FONTCSS}html{background:#fff;color-scheme:light}html,body{margin:0;padding:0}body{width:${w}px;height:${h}px;overflow:hidden;font-family:Inter,sans-serif;font-size:16px}${s.css ?? ''}</style></head><body>${s.html}</body></html>`);
      await new Promise((r) => setTimeout(r, 60));
      const chrome = flatten(PNG.sync.read(await page.screenshot({ clip: { x: 0, y: 0, width: w, height: h } })));
      await page.close();
      let mine;
      try { mine = flatten(PNG.sync.read(sumi.renderSync(s.html, { width: w, height: h, css: s.css ?? '', ...(s.opts ?? {}) }))); }
      catch (e) { row.error = 'sumi: ' + String(e.message ?? e).slice(0, 120); }
      if (mine && (mine.width !== w || mine.height !== h)) { row.error = `sumi size ${mine.width}x${mine.height} != ${w}x${h}`; mine = null; }
      const sheet = new PNG({ width: w * 3 + 20, height: h }); sheet.data.fill(200);
      const put = (img, ox) => { for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const i = (y * w + x) * 4, j = (y * sheet.width + x + ox) * 4; for (let k = 0; k < 4; k++) sheet.data[j + k] = img.data[i + k]; } };
      put(chrome, 0);
      if (mine) {
        put(mine, w + 10);
        const diff = new PNG({ width: w, height: h });
        const n = pixelmatch(chrome.data, mine.data, diff.data, w, h, { threshold: THRESH });
        row.diffPct = +(100 * n / (w * h)).toFixed(2);
        // Layout measure: a loose colour threshold ignores glyph stroke-weight differences (Chrome on Windows draws small text
        // heavier than tiny-skia) but still counts misplaced boxes, different line breaks and wrong colours.
        row.layoutPct = +(100 * pixelmatch(chrome.data, mine.data, null, w, h, { threshold: LOOSE }) / (w * h)).toFixed(2);
        put(diff, 2 * (w + 10));
      }
      fs.writeFileSync(path.join(OUT, s.name + '.png'), PNG.sync.write(sheet));
    } catch (e) { row.error = String(e.message ?? e).slice(0, 140); }
    rows.push(row);
  }
}
await browser.close();
rows.sort((a, b) => (b.diffPct ?? 101) - (a.diffPct ?? 101));
const pad = (s, n) => String(s).padEnd(n);
console.log(pad('snippet', 34), pad('file', 24), 'diff%   layout%  notes');
for (const r of rows) console.log(pad(r.name, 34), pad(r.file, 24), pad(r.diffPct ?? '-', 7), pad(r.layoutPct ?? '-', 8), r.error ?? '');
const ok = rows.filter((r) => r.diffPct !== null);
const pass = ok.filter((r) => r.diffPct <= 1).length;
const lay = ok.filter((r) => r.layoutPct <= 1).length;
console.log(`\n${rows.length} snippets | ${pass} within 1% of Chrome (strict) | ${lay} within 1% on the layout measure | ${rows.length - ok.length} errors | median diff ${ok.length ? ok.map((r) => r.diffPct).sort((a, b) => a - b)[Math.floor(ok.length / 2)] : '-'}%`);
fs.writeFileSync(path.join(OUT, 'results.json'), JSON.stringify(rows, null, 2));
