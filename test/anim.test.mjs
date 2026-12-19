import { test } from 'node:test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';
import { decodeGif } from './gifdecode.mjs';

const require = createRequire(import.meta.url);
const sumi = require('../index.js');
mkdirSync(new URL('../out/', import.meta.url), { recursive: true });
const out = (n) => new URL(`../out/${n}`, import.meta.url);

// A shape that rotates a full turn, grows and rounds off as t goes 0 -> 1.
const SPIN = `<div style="display:flex;width:600px;height:340px;background:#0f172a;align-items:center;justify-content:center">
  <div style="display:flex;align-items:center;justify-content:center;width:{{ 60+t*140 }}px;height:{{ 60+t*140 }}px;background:linear-gradient(135deg,#f97316,#ec4899);border-radius:{{ t*60 }}px;transform:rotate({{ t*360 }}deg);color:#fff;font-size:28px;font-weight:700">{{ i }}/{{ n-1 }}</div>
</div>`;

const diffPixels = (a, b) => { let n = 0; for (let i = 0; i < a.length; i += 4) if (a[i] !== b[i] || a[i + 1] !== b[i + 1] || a[i + 2] !== b[i + 2]) n++; return n; };
const rgbaPng = (w, h, data) => { const p = new PNG({ width: w, height: h }); Buffer.from(data).copy(p.data); return PNG.sync.write(p); };
const px = (g, f, x, y) => Array.from(g.frames[f].subarray((y * g.width + x) * 4, (y * g.width + x) * 4 + 3));

test('renderGifSync: valid GIF89a, dimensions, frame count, looping, delay', (t) => {
  const buf = sumi.renderGifSync(SPIN, { width: 600, height: 340, frameCount: 12, fps: 10 });
  t.assert.ok(Buffer.isBuffer(buf));
  t.assert.equal(buf.subarray(0, 6).toString('latin1'), 'GIF89a');
  t.assert.equal(buf[buf.length - 1], 0x3b, 'trailer');
  const g = decodeGif(buf); // walks the block structure, so image descriptors are counted exactly
  t.assert.equal(g.width, 600);
  t.assert.equal(g.height, 340);
  t.assert.equal(g.frames.length, 12);
  t.assert.ok(g.loop, 'loops by default');
  t.assert.ok(g.delays.every((d) => d === 10), `delay 10 cs at 10 fps: ${g.delays}`);
  writeFileSync(out('anim-spin.gif'), buf);
});

test('loop:false omits the NETSCAPE extension; default frameCount is 24; fps maps to delay', (t) => {
  const buf = sumi.renderGifSync(SPIN, { width: 200, height: 120, loop: false, fps: 25 });
  const g = decodeGif(buf);
  t.assert.equal(g.loop, false);
  t.assert.equal(g.frames.length, 24);
  t.assert.equal(g.delays[0], 4);
});

test('{{t}} changes pixels between first, middle and last frame; animation visibly progresses', (t) => {
  const buf = sumi.renderGifSync(SPIN, { width: 600, height: 340, frameCount: 24 });
  const g = decodeGif(buf);
  const [a, m, z] = [0, 11, 23].map((k) => g.frames[k]);
  t.assert.ok(diffPixels(a, m) > 500, 'first vs middle differ');
  t.assert.ok(diffPixels(m, z) > 500, 'middle vs last differ');
  t.assert.ok(diffPixels(a, z) > 500, 'first vs last differ');
  // Centre pixel of the shape is shape-coloured at the end, background at the start only outside the small box.
  t.assert.deepEqual(px(g, 0, 5, 5), [0x0f, 0x17, 0x2a], 'background colour preserved exactly');
  for (const [k, name] of [[0, 'first'], [11, 'mid'], [23, 'last']]) writeFileSync(out(`anim-gif-${name}.png`), rgbaPng(g.width, g.height, g.frames[k]));
});

test('frame delta: later frames are cropped to the changed region', (t) => {
  const html = '<div style="display:flex;width:300px;height:200px;background:#fff"><div style="width:20px;height:20px;margin-left:{{ i*10 }}px;margin-top:50px;background:#e11"></div></div>';
  const g = decodeGif(sumi.renderGifSync(html, { width: 300, height: 200, frameCount: 5 }));
  t.assert.deepEqual(g.rects[0], { x: 0, y: 0, w: 300, h: 200 });
  for (const r of g.rects.slice(1)) t.assert.ok(r.w < 100 && r.h <= 20, `delta rect ${JSON.stringify(r)}`);
});

test('transparent background is composited onto white by default and onto `background` when given', (t) => {
  const html = '<div style="width:40px;height:40px;background:rgba(255,0,0,0.5)"></div>';
  const white = decodeGif(sumi.renderGifSync(html, { width: 80, height: 80, frameCount: 2 }));
  t.assert.deepEqual(px(white, 0, 70, 70), [255, 255, 255]);
  const [pr, pg, pb] = px(white, 0, 10, 10);
  t.assert.ok(pr === 255 && Math.abs(pg - 128) <= 2 && Math.abs(pb - 128) <= 2, `half-red over white: ${pr},${pg},${pb}`);
  const dark = decodeGif(sumi.renderGifSync(html, { width: 80, height: 80, frameCount: 2, background: '#000' }));
  t.assert.deepEqual(px(dark, 0, 70, 70), [0, 0, 0]);
});

test('identical frames collapse to tiny patches', (t) => {
  const still = sumi.renderGifSync('<div style="width:300px;height:200px;background:#123"></div>', { width: 300, height: 200, frameCount: 10 });
  const g = decodeGif(still);
  t.assert.equal(g.frames.length, 10);
  t.assert.ok(g.rects.slice(1).every((r) => r.w === 1 && r.h === 1));
  t.assert.ok(still.length < 2000, `size ${still.length}`);
});

test('gradients with many colours quantise (palette <= 256) and stay close', (t) => {
  const html = '<div style="width:300px;height:200px;background:linear-gradient(90deg,#ff0000,#0000ff)"></div>';
  const g = decodeGif(sumi.renderGifSync(html, { width: 300, height: 200, frameCount: 2 }));
  const [r, , b] = px(g, 0, 150, 100);
  t.assert.ok(Math.abs(r - 128) < 20 && Math.abs(b - 127) < 20, `mid colour ${r},${b}`);
});

test('frames option: explicit html per frame', (t) => {
  const mk = (c) => `<div style="width:100px;height:60px;background:${c}"></div>`;
  const g = decodeGif(sumi.renderGifSync('ignored', { width: 100, height: 60, frames: [mk('#ff0000'), mk('#00ff00'), mk('#0000ff')], frameCount: 99 }));
  t.assert.equal(g.frames.length, 3);
  t.assert.deepEqual(px(g, 0, 50, 30), [255, 0, 0]);
  t.assert.deepEqual(px(g, 1, 50, 30), [0, 255, 0]);
  t.assert.deepEqual(px(g, 2, 50, 30), [0, 0, 255]);
});

test('placeholders also work in the css option and in explicit frames', (t) => {
  const g = decodeGif(sumi.renderGifSync('<div class="a" style="width:50px;height:50px"></div>', { width: 50, height: 50, css: '.a{background:rgb({{ t*255 }},0,0)}', frameCount: 3 }));
  t.assert.deepEqual(px(g, 0, 25, 25), [0, 0, 0]);
  t.assert.deepEqual(px(g, 2, 25, 25), [255, 0, 0]);
  const g2 = decodeGif(sumi.renderGifSync('', { width: 50, height: 50, frames: ['<div style="width:50px;height:50px;background:rgb({{ i*100 }},0,0)"></div>', '<div style="width:50px;height:50px;background:rgb({{ i*100 }},0,0)"></div>'] }));
  t.assert.deepEqual(px(g2, 1, 25, 25), [100, 0, 0]);
});

test('bad expressions raise clear errors (sync and async)', async (t) => {
  t.assert.throws(() => sumi.renderGifSync('<div style="width:{{ bogus*2 }}px"></div>', { frameCount: 2 }), /Unknown variable 'bogus'/);
  t.assert.throws(() => sumi.renderGifSync('<div style="width:{{ evil(1) }}px"></div>'), /Unknown function 'evil'/);
  t.assert.throws(() => sumi.renderGifSync('<div style="width:{{ (1+2 }}px"></div>'), /Missing \)/);
  t.assert.throws(() => sumi.renderFramesSync('<div>{{ 1/0 }}</div>'), /not a finite/);
  await t.assert.rejects(sumi.renderGif('<div>{{ nope }}</div>'), /Unknown variable/);
  await t.assert.rejects(sumi.renderFrames('<div>{{ nope }}</div>'), /Unknown variable/);
  // Non-matching braces are left alone.
  t.assert.doesNotThrow(() => sumi.renderGifSync('<div>{{ "x" }} {{}} {{ a:b }}</div>', { width: 100, height: 40, frameCount: 2 }));
});

test('size limits and consistency errors', (t) => {
  t.assert.throws(() => sumi.renderGifSync('<div></div>', { width: 1200, height: 100 }), /limited to 1000px/);
  t.assert.throws(() => sumi.renderGifSync('<div></div>', { width: 600, height: 400, scale: 2 }), /limited to 1000px/);
  t.assert.throws(() => sumi.renderGifSync('', { width: 100, frames: Array(121).fill('<div></div>') }), /1\.\.=120/);
  // Auto height that changes between frames is rejected with advice.
  t.assert.throws(() => sumi.renderGifSync('<div style="height:{{ 20+i*10 }}px;background:#000"></div>', { width: 100, frameCount: 3 }), /set `height`/);
  // frameCount / fps are clamped, not rejected.
  t.assert.equal(decodeGif(sumi.renderGifSync('<div style="width:9px">{{i}}</div>', { width: 40, height: 20, frameCount: 1 })).frames.length, 2);
  t.assert.equal(decodeGif(sumi.renderGifSync('<div style="width:9px">{{i}}</div>', { width: 40, height: 20, frameCount: 5, fps: 999 })).delays[0], 2);
});

test('renderGif (async) matches renderGifSync byte for byte', async (t) => {
  const o = { width: 300, height: 170, frameCount: 6 };
  const a = await sumi.renderGif(SPIN, o);
  t.assert.ok(a.equals(sumi.renderGifSync(SPIN, o)));
});

test('renderFramesSync: raw RGBA length math and metadata', (t) => {
  const r = sumi.renderFramesSync(SPIN, { width: 600, height: 340, frameCount: 7, fps: 30 });
  t.assert.equal(r.width, 600);
  t.assert.equal(r.height, 340);
  t.assert.equal(r.fps, 30);
  t.assert.equal(r.frames.length, 7);
  for (const f of r.frames) { t.assert.ok(Buffer.isBuffer(f)); t.assert.equal(f.length, 600 * 340 * 4); }
  const s2 = sumi.renderFramesSync('<div style="width:{{ 10+i }}px;height:5px;background:#000"></div>', { width: 30, height: 20, scale: 2, frameCount: 3 });
  t.assert.deepEqual([s2.width, s2.height, s2.frames.length, s2.frames[2].length], [60, 40, 3, 60 * 40 * 4]);
  t.assert.ok(diffPixels(r.frames[0], r.frames[6]) > 500, 'first vs last differ');
  const d = sumi.renderFramesSync('<div></div>', { width: 64, height: 32 });
  t.assert.equal(d.frames.length, 24);
  t.assert.equal(d.fps, 12);
  t.assert.equal(d.frames[0][3], 0, 'transparent by default (straight alpha)');
  const e = sumi.renderFramesSync('', { width: 20, height: 10, frames: ['<div style="height:10px;background:#f00"></div>', '<div style="height:10px;background:#00f;opacity:.5"></div>'], background: '#fff' });
  t.assert.equal(e.frames.length, 2);
  t.assert.deepEqual([...e.frames[0].subarray(0, 4)], [255, 0, 0, 255]);
  for (const [k, name] of [[0, 'first'], [3, 'mid'], [6, 'last']]) writeFileSync(out(`anim-frames-${name}.png`), rgbaPng(r.width, r.height, r.frames[k]));
});

test('renderFrames (async) resolves with the same data', async (t) => {
  const o = { width: 100, height: 60, frameCount: 4 };
  const a = await sumi.renderFrames(SPIN, o);
  const b = sumi.renderFramesSync(SPIN, o);
  t.assert.equal(a.frames.length, 4);
  t.assert.ok(a.frames.every((f, i) => f.equals(b.frames[i])));
});

test('raw frame GIF/frames agree on the first frame colours (no quantisation for flat scenes)', (t) => {
  const html = '<div style="width:60px;height:60px;background:#336699"></div>';
  const g = decodeGif(sumi.renderGifSync(html, { width: 60, height: 60, frameCount: 2 }));
  const r = sumi.renderFramesSync(html, { width: 60, height: 60, frameCount: 2, background: '#fff' });
  t.assert.deepEqual(px(g, 0, 30, 30), [...r.frames[0].subarray((30 * 60 + 30) * 4, (30 * 60 + 30) * 4 + 3)]);
});
