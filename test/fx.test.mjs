import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const sumi = require('../index.js');

const render = (css, inner = '') => PNG.sync.read(sumi.renderSync(`<div class="w"><div class="c">${inner}</div></div>`, { width: 200, height: 120,
  css: `.w{display:flex;width:100%;height:100%;background:#fff;align-items:center;justify-content:center}.c{display:flex;width:100px;height:60px;background:#f00;${css}}` }));
const px = (p, x, y) => [...p.data.subarray((y * p.width + x) * 4, (y * p.width + x) * 4 + 4)];

test('filter: invert / grayscale / opacity', (t) => {
  t.assert.deepEqual(px(render('filter:invert(1)'), 100, 60), [0, 255, 255, 255]);
  const g = px(render('filter:grayscale(1)'), 100, 60);
  t.assert.ok(g[0] === g[1] && g[1] === g[2] && g[0] > 40 && g[0] < 80);
  t.assert.ok(Math.abs(px(render('filter:opacity(.5)'), 100, 60)[1] - 127) <= 2);
});

test('filter: blur spreads beyond the box; drop-shadow offsets', (t) => {
  const b = px(render('filter:blur(6px)'), 46, 60);
  t.assert.ok(b[0] === 255 && b[1] > 20 && b[1] < 235, 'soft edge outside the box');
  const d = px(render('filter:drop-shadow(10px 10px 0 #00f)'), 155, 85);
  t.assert.deepEqual(d, [0, 0, 255, 255]);
});

test('clip-path: circle and polygon clip box and children', (t) => {
  const c = render('clip-path:circle(20px)');
  t.assert.deepEqual(px(c, 100, 60), [255, 0, 0, 255]);
  t.assert.deepEqual(px(c, 60, 60), [255, 255, 255, 255]);
  const p = render('clip-path:polygon(0 0,100% 0,0 100%)');
  t.assert.deepEqual(px(p, 60, 40), [255, 0, 0, 255]);
  t.assert.deepEqual(px(p, 140, 80), [255, 255, 255, 255]);
});

test('clip-path: inset with round, path()', (t) => {
  const r = render('clip-path:inset(0 round 20px)');
  t.assert.deepEqual(px(r, 51, 31), [255, 255, 255, 255]);
  t.assert.deepEqual(px(r, 100, 60), [255, 0, 0, 255]);
  const q = render("clip-path:path('M0 0 L50 0 L50 60 L0 60 Z')");
  t.assert.deepEqual(px(q, 70, 60), [255, 0, 0, 255]);
  t.assert.deepEqual(px(q, 130, 60), [255, 255, 255, 255]);
});

test('mask: gradient alpha and composite', (t) => {
  const m = render('mask-image:linear-gradient(to right,#000,transparent)');
  t.assert.ok(px(m, 52, 60)[1] < 40);
  t.assert.ok(px(m, 148, 60)[1] > 215);
  const sub = render('mask-image:linear-gradient(#000,#000),linear-gradient(to right,#000 50%,transparent 50%);mask-composite:subtract');
  t.assert.deepEqual(px(sub, 70, 60), [255, 255, 255, 255]);
  t.assert.deepEqual(px(sub, 130, 60), [255, 0, 0, 255]);
});

test('backdrop-filter filters what is beneath', (t) => {
  const p = PNG.sync.read(sumi.renderSync('<div class="w"><div class="c"></div></div>', { width: 200, height: 120,
    css: '.w{display:flex;width:100%;height:100%;background:linear-gradient(90deg,#f00 50%,#00f 50%);align-items:center;justify-content:center}.c{width:100px;height:60px;backdrop-filter:invert(1)}' }));
  t.assert.deepEqual(px(p, 80, 60), [0, 255, 255, 255]);
  t.assert.deepEqual(px(p, 20, 60), [255, 0, 0, 255]);
});

test('legacy clip and overflow:scroll', (t) => {
  const s = PNG.sync.read(sumi.renderSync('<div class="w"><div class="c"><div class="i"></div></div></div>', { width: 200, height: 120,
    css: '.w{display:flex;width:100%;height:100%;background:#fff;align-items:center;justify-content:center}.c{display:block;width:50px;height:50px;overflow:scroll}.i{display:block;width:150px;height:150px;background:#00f}' }));
  t.assert.deepEqual(px(s, 100, 60), [0, 0, 255, 255]);
  t.assert.deepEqual(px(s, 150, 60), [255, 255, 255, 255]);
});
