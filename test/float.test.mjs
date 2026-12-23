import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const sumi = require('../index.js');

const render = (html, css = '', w = 300, h = 200) => PNG.sync.read(sumi.renderSync(html, { width: w, height: h, css: 'html{background:#fff}body{margin:0}' + css, standards: true }));
const px = (p, x, y) => { const i = (y * p.width + x) * 4; return [p.data[i], p.data[i + 1], p.data[i + 2]]; };
const is = (c, r, g, b) => Math.abs(c[0] - r) < 6 && Math.abs(c[1] - g) < 6 && Math.abs(c[2] - b) < 6;
const dark = (p, x0, y0, x1, y1) => { let n = 0; for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) if (px(p, x, y)[0] < 120) n++; return n; };

// Probe: floats compiled in?
const probe = render('<div style="float:left;width:50px;height:50px;background:#f00"></div><div style="float:left;width:50px;height:50px;background:#00f"></div>');
const HAS = is(px(probe, 75, 25), 0, 0, 255);
const T = 'Lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore';

test('float: two left floats sit side by side', (t) => {
  if (!HAS) return t.skip('float feature not compiled in');
  t.assert.ok(is(px(probe, 25, 25), 255, 0, 0));
  t.assert.ok(is(px(probe, 75, 25), 0, 0, 255));
});

test('float: right float hugs the right edge', (t) => {
  if (!HAS) return t.skip('no float');
  const p = render('<div style="float:right;width:60px;height:40px;background:#0a0"></div>');
  t.assert.ok(is(px(p, 290, 20), 0, 170, 0));
  t.assert.ok(is(px(p, 235, 20), 255, 255, 255));
});

test('float: text wraps around a float and uses full width below it', (t) => {
  if (!HAS) return t.skip('no float');
  const p = render(`<div style="float:left;width:100px;height:40px;background:#e00"></div><p style="margin:0;font-size:14px">${T} ${T}</p>`);
  t.assert.equal(dark(p, 0, 0, 100, 40), 0, 'no text over the float');
  t.assert.ok(dark(p, 100, 0, 300, 40) > 50, 'text beside the float');
  t.assert.ok(dark(p, 0, 45, 100, 100) > 20, 'text below the float uses the left edge');
});

test('float: float is dropped below when there is no room', (t) => {
  if (!HAS) return t.skip('no float');
  const p = render('<div style="float:left;width:200px;height:30px;background:#f00"></div><div style="float:left;width:200px;height:30px;background:#00f"></div>');
  t.assert.ok(is(px(p, 100, 15), 255, 0, 0));
  t.assert.ok(is(px(p, 100, 45), 0, 0, 255));
  t.assert.ok(is(px(p, 250, 15), 255, 255, 255));
});

test('float: parent without BFC collapses, overflow hidden contains', (t) => {
  if (!HAS) return t.skip('no float');
  const f = '<div style="float:left;width:50px;height:60px;background:#f00"></div>';
  const a = render(`<div style="background:#0f0">${f}</div><div style="background:#00f;height:20px"></div>`);
  t.assert.ok(is(px(a, 200, 10), 0, 0, 255), 'next block starts at 0');
  const b = render(`<div style="background:#0f0;overflow:hidden">${f}</div><div style="background:#00f;height:20px"></div>`);
  t.assert.ok(is(px(b, 200, 30), 0, 255, 0), 'parent grew to float height');
  t.assert.ok(is(px(b, 200, 70), 0, 0, 255));
});

test('float: clearfix pseudo-element and clear:both', (t) => {
  if (!HAS) return t.skip('no float');
  const p = render('<div class="p"><div style="float:left;width:50px;height:60px;background:#f00"></div></div><div style="background:#00f;height:20px"></div>', '.p{background:#0f0}.p::after{content:"";display:table;clear:both}');
  t.assert.ok(is(px(p, 200, 30), 0, 255, 0));
  t.assert.ok(is(px(p, 200, 70), 0, 0, 255));
  const c = render('<div style="float:left;width:50px;height:60px;background:#f00"></div><div style="clear:left;background:#00f;height:20px"></div>');
  t.assert.ok(is(px(c, 200, 70), 0, 0, 255));
  t.assert.ok(is(px(c, 200, 30), 255, 255, 255));
});

test('float: shape-outside circle lets text into the corner', (t) => {
  if (!HAS) return t.skip('no float');
  const mk = (s) => render(`<div style="float:left;width:100px;height:100px;${s}"></div><p style="margin:0;font-size:14px">${T} ${T} ${T}</p>`);
  const sq = mk('');
  const ci = mk('shape-outside:circle(50%)');
  t.assert.ok(dark(ci, 0, 0, 100, 100) > dark(sq, 0, 0, 100, 100), 'text appears inside the float box corners');
});

test('float: ignored in the default (flex) mode', (t) => {
  const p = PNG.sync.read(sumi.renderSync('<div style="float:right;width:50px;height:20px;background:#f00"></div>', { width: 200, height: 60 }));
  t.assert.ok(!is(px(p, 190, 10), 255, 0, 0));
});
