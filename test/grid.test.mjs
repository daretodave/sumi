import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';
const sumi = createRequire(import.meta.url)('../index.js');

const px = (png, x, y) => [...png.data.slice((png.width * y + x) * 4, (png.width * y + x) * 4 + 4)];
const render = (html, css, w = 300, h = 200) => PNG.sync.read(sumi.renderSync(html, { width: w, height: h, css }));
const A = '<div style="background:#f00"></div>', B = '<div style="background:#00f"></div>';

test('grid: fr columns with gap', (t) => {
  const p = render(`<div class="g">${A}${B}</div>`, '.g{display:grid;grid-template-columns:100px 1fr;gap:20px;height:50px}');
  t.assert.deepEqual(px(p, 50, 25), [255, 0, 0, 255]);
  t.assert.deepEqual(px(p, 110, 25), [0, 0, 0, 0]);
  t.assert.deepEqual(px(p, 200, 25), [0, 0, 255, 255]);
});

test('grid: areas and spans', (t) => {
  const p = render('<div class="g"><div style="grid-area:h;background:#f00"></div><div style="grid-area:m;background:#00f"></div></div>',
    '.g{display:grid;grid-template-areas:"h h" "s m";grid-template-columns:100px 1fr;grid-template-rows:40px 60px}');
  t.assert.deepEqual(px(p, 280, 20), [255, 0, 0, 255]);
  t.assert.deepEqual(px(p, 50, 70), [0, 0, 0, 0]);
  t.assert.deepEqual(px(p, 200, 70), [0, 0, 255, 255]);
});

test('grid: repeat auto-fill and justify-items center', (t) => {
  const p = render('<div class="g"><div style="width:20px;height:20px;background:#f00"></div></div>',
    '.g{display:grid;grid-template-columns:repeat(auto-fill,100px);grid-template-rows:100px;justify-items:center;align-items:center}');
  t.assert.deepEqual(px(p, 50, 50), [255, 0, 0, 255]);
  t.assert.deepEqual(px(p, 5, 5), [0, 0, 0, 0]);
});

test('grid: grid-column span and auto-flow column', (t) => {
  const p = render(`<div class="g"><div style="grid-column:span 2;background:#f00"></div>${B}</div>`,
    '.g{display:grid;grid-template-columns:repeat(3,100px);grid-auto-rows:30px}');
  t.assert.deepEqual(px(p, 150, 10), [255, 0, 0, 255]);
  t.assert.deepEqual(px(p, 250, 10), [0, 0, 255, 255]);
});
