import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const sumi = require('../index.js');
const S = { standards: true, width: 200, height: 160, background: '#ffffff' };
const px = (png, x, y) => { const i = (y * png.width + x) * 4; return [...png.data.subarray(i, i + 3)]; };
const render = (html, o = {}) => PNG.sync.read(sumi.renderSync(html, { ...S, ...o }));
const is = (t, c, rgb, msg) => t.assert.deepEqual(c, rgb, msg);
const RED = [255, 0, 0], GREEN = [0, 128, 0], WHITE = [255, 255, 255];

test('default mode ignores the option when absent (flex column, no body margin)', (t) => {
  const a = sumi.renderSync('<div style="background:red;height:10px"></div>', { width: 100, height: 40 });
  const b = sumi.renderSync('<div style="background:red;height:10px"></div>', { width: 100, height: 40, standards: false });
  t.assert.ok(a.equals(b));
  const png = PNG.sync.read(a);
  is(t, px(png, 0, 0), RED);
});

test('body has an 8px margin', (t) => {
  const png = render('<div style="background:red;height:20px"></div>');
  is(t, px(png, 4, 4), WHITE);
  is(t, px(png, 9, 9), RED);
  is(t, px(png, 190, 9), RED);
  is(t, px(png, 195, 9), WHITE);
});

test('sibling margins collapse', (t) => {
  const png = render('<body style="margin:0"><div style="margin-bottom:30px;background:red;height:10px"></div><div style="margin-top:20px;background:#008000;height:10px"></div></body>');
  is(t, px(png, 5, 5), RED);
  is(t, px(png, 5, 39), WHITE);
  is(t, px(png, 5, 41), GREEN);
});

test('parent and first child margins collapse', (t) => {
  const png = render('<body style="margin:0"><div style="background:red"><div style="margin-top:25px;height:10px;background:#008000"></div></div></body>');
  is(t, px(png, 5, 20), WHITE);
  is(t, px(png, 5, 30), GREEN);
});

test('margin auto centers a fixed-width block', (t) => {
  const png = render('<body style="margin:0"><div style="width:100px;margin:0 auto;height:10px;background:red"></div></body>');
  is(t, px(png, 49, 5), WHITE);
  is(t, px(png, 51, 5), RED);
  is(t, px(png, 149, 5), RED);
  is(t, px(png, 151, 5), WHITE);
});

test('canvas background propagates from html', (t) => {
  const png = render('<html style="background:#ff0000"><body><p>x</p></body></html>');
  is(t, px(png, 199, 159), RED);
});

test('inline element padding and background wrap around text', (t) => {
  const png = render('<body style="margin:0"><span style="background:red;padding:0 20px">&nbsp;</span></body>');
  is(t, px(png, 3, 8), RED);
  is(t, px(png, 30, 8), RED);
});

test('inline-block sits on the baseline next to text', (t) => {
  const png = render('<body style="margin:0"><span style="display:inline-block;width:30px;height:30px;background:red"></span> ab</body>');
  is(t, px(png, 10, 10), RED);
  is(t, px(png, 10, 29), RED);
  is(t, px(png, 10, 31), WHITE);
});

test('br breaks lines and text-align centers per line', (t) => {
  const a = render('<body style="margin:0;text-align:center">i<br>i</body>');
  // two lines: second line glyph appears below the first
  let rows = 0;
  for (let y = 0; y < 60; y++) { let dark = false; for (let x = 90; x < 110; x++) if (px(a, x, y)[0] < 128) dark = true; if (dark) rows++; }
  t.assert.ok(rows > 8);
});

test('flex containers still work inside standards mode', (t) => {
  const png = render('<body style="margin:0"><div style="display:flex"><div style="width:50px;height:20px;background:red"></div><div style="width:50px;height:20px;background:#008000"></div></div></body>');
  is(t, px(png, 25, 10), RED);
  is(t, px(png, 75, 10), GREEN);
});

test('display:none and head content do not render', (t) => {
  const png = render('<head><title>x</title><style>p{color:red}</style></head><body style="margin:0"><div style="display:none">hidden</div><div style="height:10px;background:red"></div></body>');
  is(t, px(png, 5, 5), RED);
});
