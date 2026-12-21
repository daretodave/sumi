import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const sumi = require('../index.js');

const render = (html, o = {}) => PNG.sync.read(sumi.renderSync(html, { width: 200, height: 100, background: '#fff', ...o }));
const px = (png, x, y) => Array.from(png.data.subarray((y * png.width + x) * 4, (y * png.width + x) * 4 + 4));
const wrap = (inner) => `<div style="display:flex">${inner}</div>`;

test('svg: rect, circle and viewBox scaling', (t) => {
  const p = render(wrap('<svg width="100" height="50" viewBox="0 0 10 5"><rect width="5" height="5" fill="#ff0000"/><circle cx="8" cy="2.5" r="2" fill="#0000ff"/></svg>'));
  t.assert.deepEqual(px(p, 20, 25), [255, 0, 0, 255]);
  t.assert.deepEqual(px(p, 80, 25), [0, 0, 255, 255]);
  t.assert.deepEqual(px(p, 55, 25), [255, 255, 255, 255]);
});

test('svg: currentColor inherits the CSS color and stroke icons draw', (t) => {
  const p = render(wrap('<svg width="40" height="40" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="4" style="color:#00ff00"><path d="M0 5H10"/></svg>'));
  t.assert.deepEqual(px(p, 20, 20), [0, 255, 0, 255]);
  t.assert.deepEqual(px(p, 20, 2), [255, 255, 255, 255]);
});

test('svg: <style> blocks and page CSS target svg elements', (t) => {
  const p = render('<style>.a{fill:#ff0000}.i rect{fill:#0000ff}</style><div style="display:flex"><svg width="20" height="20"><rect class="a" width="20" height="20"/></svg><svg class="i" width="20" height="20"><rect width="20" height="20" fill="#00ff00"/></svg></div>');
  t.assert.deepEqual(px(p, 10, 10), [255, 0, 0, 255]);
  t.assert.deepEqual(px(p, 30, 10), [0, 0, 255, 255]);
});

test('svg: gradients, opacity and transform', (t) => {
  const p = render(wrap('<svg width="100" height="20"><defs><linearGradient id="g"><stop offset="0" stop-color="#000"/><stop offset="1" stop-color="#fff"/></linearGradient></defs><rect width="100" height="20" fill="url(#g)"/></svg>'));
  const l = px(p, 5, 10)[0], r = px(p, 95, 10)[0];
  t.assert.ok(l < 40 && r > 215, `${l} ${r}`);
  const q = render(wrap('<svg width="40" height="40"><g opacity=".5" transform="translate(10 10)"><rect width="20" height="20" fill="#000"/></g></svg>'));
  const v = px(q, 20, 20)[0];
  t.assert.ok(Math.abs(v - 128) < 3, String(v));
  t.assert.deepEqual(px(q, 5, 5), [255, 255, 255, 255]);
});

test('svg: img and background data URIs, preserveAspectRatio=none', (t) => {
  const svg = encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#ff0000"/></svg>');
  const p = render(wrap(`<img src="data:image/svg+xml;utf8,${svg}" style="width:50px;height:50px">`));
  t.assert.deepEqual(px(p, 25, 25), [255, 0, 0, 255]);
  const b = render(`<div style="display:flex;width:60px;height:60px;background:url('data:image/svg+xml;utf8,${svg}') no-repeat 0 0/30px 30px"></div>`);
  t.assert.deepEqual(px(b, 10, 10), [255, 0, 0, 255]);
  t.assert.deepEqual(px(b, 45, 45), [255, 255, 255, 255]);
  const n = render(wrap('<svg viewBox="0 0 2 1" preserveAspectRatio="none" style="width:100px;height:40px"><rect width="2" height="1" fill="#00f"/></svg>'));
  t.assert.deepEqual(px(n, 98, 38), [0, 0, 255, 255]);
});
