import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const sumi = require('../index.js');

const png = (b) => PNG.sync.read(b);
const px = (p, x, y) => Array.from(p.data.subarray((y * p.width + x) * 4, (y * p.width + x) * 4 + 4));
const near = (t, a, b, tol, msg) => t.assert.ok(a.every((v, i) => Math.abs(v - b[i]) <= tol), `${msg}: ${a} vs ${b}`);

// Probe: a keyframes rule at time 0 changes the pixel only when the feature is compiled in.
const PROBE = '<div style="width:10px;height:10px;background:#000;animation:k 1s linear paused"></div><style>@keyframes k{from{opacity:0}to{opacity:0}}</style>';
const has = png(sumi.renderSync(PROBE, { width: 16, height: 16, time: 0 })).data[3] === 0;

const box = (css, kf, extra = '') => `<div style="width:100px;height:100px;background:#f00;${css}"></div><style>${kf}</style>${extra}`;
const at = (html, time, w = 100, h = 100) => png(sumi.renderSync(html, { width: w, height: h, time, background: '#fff' }));

test('still render without time ignores animations', (t) => {
  if (!has) return t.skip('css-animation feature not compiled in');
  const p = png(sumi.renderSync(box('animation:k 1s linear forwards', '@keyframes k{to{opacity:0}}'), { width: 100, height: 100, background: '#fff' }));
  near(t, px(p, 50, 50), [255, 0, 0, 255], 0, 'base style shown');
});

test('linear opacity at 25/50/100 percent', (t) => {
  if (!has) return t.skip('css-animation feature not compiled in');
  const h = box('animation:k 1s linear forwards', '@keyframes k{from{opacity:1}to{opacity:0}}');
  near(t, px(at(h, 0.25), 50, 50), [255, 64, 64, 255], 2, '25%');
  near(t, px(at(h, 0.5), 50, 50), [255, 128, 128, 255], 2, '50%');
  near(t, px(at(h, 5), 50, 50), [255, 255, 255, 255], 0, 'forwards fill after end');
});

test('negative delay, fill-mode none after end, backwards fill before start', (t) => {
  if (!has) return t.skip('css-animation feature not compiled in');
  const kf = '@keyframes k{from{opacity:0}to{opacity:0.5}}';
  near(t, px(at(box('animation:k 1s linear', kf), 3), 50, 50), [255, 0, 0, 255], 0, 'no fill after end shows base');
  near(t, px(at(box('animation:k 1s linear;animation-delay:-0.5s', kf), 0), 50, 50), [255, 191, 191, 255], 3, 'negative delay starts mid-way');
  near(t, px(at(box('animation:k 1s linear 2s backwards', kf), 0), 50, 50), [255, 255, 255, 255], 0, 'backwards fill holds from keyframe');
});

test('infinite, alternate and fractional iteration counts', (t) => {
  if (!has) return t.skip('css-animation feature not compiled in');
  const kf = '@keyframes k{from{opacity:0}to{opacity:1}}';
  // alternate: at 1.25s the second (reversed) iteration is at 25% -> progress 0.75
  near(t, px(at(box('animation:k 1s linear infinite alternate', kf), 1.25), 50, 50), [255, 64, 64, 255], 3, 'alternate');
  near(t, px(at(box('animation:k 1s linear infinite', kf), 7.25), 50, 50), [255, 191, 191, 255], 3, 'infinite loops');
  near(t, px(at(box('animation:k 1s linear 1.5 forwards', kf), 9), 50, 50), [255, 128, 128, 255], 3, '1.5 iterations ends at 50%');
});

test('steps, cubic-bezier and linear() easing', (t) => {
  if (!has) return t.skip('css-animation feature not compiled in');
  const kf = '@keyframes k{from{width:0}to{width:100px}}';
  const w = (timing, time) => {
    const p = at(`<div style="height:100px;background:#00f;animation:k 1s ${timing} forwards"></div><style>${kf}</style>`, time);
    let x = 0;
    while (x < 100 && px(p, x, 50)[2] === 255 && px(p, x, 50)[0] === 0) x++;
    return x;
  };
  t.assert.equal(w('steps(4)', 0.3), 25);
  t.assert.equal(w('steps(4, jump-start)', 0.3), 50);
  t.assert.equal(w('step-end', 0.9), 0);
  t.assert.equal(w('linear', 0.4), 40);
  t.assert.ok(Math.abs(w('cubic-bezier(0,0,1,1)', 0.7) - 70) <= 1);
  t.assert.ok(w('ease-in', 0.5) < 40, 'ease-in is slow at the start');
  t.assert.ok(Math.abs(w('linear(0, 0.5 50%, 1)', 0.25) - 25) <= 1);
});

test('color, transform and individual properties interpolate', (t) => {
  if (!has) return t.skip('css-animation feature not compiled in');
  const c = at('<div style="width:100px;height:100px;animation:k 1s linear forwards"></div><style>@keyframes k{from{background:#000}to{background:#fff}}</style>', 0.5);
  near(t, px(c, 50, 50), [128, 128, 128, 255], 2, 'color');
  // rotate(0) -> rotate(90deg) at 50%: a wide bar becomes a diagonal; centre stays covered, a far corner is clear
  const r = at('<div style="position:absolute;left:10px;top:40px;width:80px;height:20px;background:#000;animation:k 1s linear forwards"></div><style>@keyframes k{to{transform:rotate(90deg)}}</style>', 0.5);
  near(t, px(r, 50, 50), [0, 0, 0, 255], 0, 'centre');
  near(t, px(r, 12, 42), [255, 255, 255, 255], 0, 'corner rotated away');
  // individual `scale` property
  const s = at('<div style="position:absolute;left:25px;top:25px;width:50px;height:50px;background:#000;animation:k 1s linear forwards"></div><style>@keyframes k{from{scale:1}to{scale:2}}</style>', 1);
  near(t, px(s, 5, 5), [0, 0, 0, 255], 0, 'scaled to 100px');
});

test('multiple animations, per-property override and !important ignored in keyframes', (t) => {
  if (!has) return t.skip('css-animation feature not compiled in');
  const h = '<div style="width:100px;height:100px;background:#00f;animation:a 1s linear forwards,b 1s linear forwards"></div><style>@keyframes a{to{opacity:.5}}@keyframes b{to{background:#f00 !important;width:50px}}</style>';
  const p = at(h, 1);
  near(t, px(p, 20, 50), [128, 128, 255, 255], 3, 'a applies, important decl ignored');
  near(t, px(p, 75, 50), [255, 255, 255, 255], 0, 'width shrank');
});

test('svg stroke-dashoffset animates', (t) => {
  if (!has) return t.skip('css-animation feature not compiled in');
  const h = '<svg width="100" height="20"><line x1="0" y1="10" x2="100" y2="10" stroke="#000" stroke-width="20" stroke-dasharray="100" stroke-dashoffset="100" style="animation:k 1s linear forwards"/></svg><style>@keyframes k{to{stroke-dashoffset:0}}</style>';
  near(t, px(at(h, 0.5, 100, 20), 20, 10), [0, 0, 0, 255], 0, 'first half drawn at offset 50');
  near(t, px(at(h, 0.5, 100, 20), 80, 10), [255, 255, 255, 255], 0, 'second half not yet');
  near(t, px(at(h, 1, 100, 20), 80, 10), [0, 0, 0, 255], 0, 'fully drawn at the end');
});

test('GIF frames sample animations automatically and compose with templates', (t) => {
  if (!has) return t.skip('css-animation feature not compiled in');
  const html = '<div style="width:60px;height:60px;background:#000;animation:k 1s linear forwards"></div><style>@keyframes k{from{opacity:1}to{opacity:0}}</style><div style="width:20px;height:20px;background:rgb({{ t*255 }},0,0)"></div>';
  const f = sumi.renderFramesSync(html, { width: 60, height: 90, frameCount: 5, fps: 4, background: '#fff' });
  const px0 = (i, x, y) => f.frames[i][(y * f.width + x) * 4];
  t.assert.equal(f.frames.length, 5);
  t.assert.ok(px0(0, 30, 30) < 5, 'frame 0 is opaque black');
  t.assert.ok(Math.abs(px0(2, 30, 30) - 128) <= 3, 'frame 2 at 0.5s');
  t.assert.ok(px0(4, 30, 30) > 250, 'frame 4 at 1s fully faded');
  t.assert.ok(f.frames[4][(80 * f.width + 10) * 4] > 240, 'template still evaluated');
});
