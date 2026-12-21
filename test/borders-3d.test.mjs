import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const sumi = require('../index.js');
const render = (html, css = '', w = 200, h = 120) => PNG.sync.read(sumi.renderSync(html, { width: w, height: h, css: 'body{margin:0}' + css, background: '#ffffff' }));
const px = (p, x, y) => [...p.data.subarray((y * p.width + x) * 4, (y * p.width + x) * 4 + 4)];
const is = (t, c, r, g, b, tol = 3) => t.assert.ok(Math.abs(c[0] - r) <= tol && Math.abs(c[1] - g) <= tol && Math.abs(c[2] - b) <= tol, `got ${c} want ${[r, g, b]}`);

test('double border has a gap', (t) => {
  const p = render('<div style="display:block;width:60px;height:60px;box-sizing:border-box;border:9px double #000"></div>');
  is(t, px(p, 1, 30), 0, 0, 0); is(t, px(p, 4, 30), 255, 255, 255); is(t, px(p, 7, 30), 0, 0, 0);
});
test('outset black uses chrome shades', (t) => {
  const p = render('<div style="display:block;width:60px;height:60px;box-sizing:border-box;border:8px outset #000"></div>');
  is(t, px(p, 3, 30), 168, 168, 168); is(t, px(p, 56, 30), 84, 84, 84);
});
test('outline sits outside the box', (t) => {
  const p = render('<div style="display:block;margin:20px;width:40px;height:40px;outline:4px solid #f00"></div>');
  is(t, px(p, 17, 40), 255, 0, 0); is(t, px(p, 30, 30), 255, 255, 255);
});
test('currentcolor border binds late', (t) => {
  const p = render('<div style="display:block;width:40px;height:40px;box-sizing:border-box;border:5px solid;color:#00f"></div>');
  is(t, px(p, 2, 20), 0, 0, 255);
});
test('rotateX with perspective is non-affine (top edge shorter than bottom)', (t) => {
  const p = render('<div style="display:block;margin:30px 50px;width:100px;height:60px;background:#f00;transform:perspective(200px) rotateX(45deg)"></div>', '', 200, 120);
  let width = (y) => { let n = 0; for (let x = 0; x < 200; x++) if (px(p, x, y)[0] > 200 && px(p, x, y)[1] < 80) n++; return n; };
  let top = 0, bot = 0;
  for (let y = 0; y < 120; y++) if (width(y)) { top = top || y; bot = y; }
  t.assert.ok(width(top + 2) < width(bot - 2));
});
test('backface hidden culls', (t) => {
  const p = render('<div style="display:block;width:50px;height:50px;background:#f00;backface-visibility:hidden;transform:rotateY(180deg)"></div>');
  is(t, px(p, 25, 25), 255, 255, 255);
});
test('negative z-index goes behind non-context parent', (t) => {
  const p = render('<div style="display:block;position:relative;margin:20px;width:60px;height:60px;background:#00f"><div style="position:absolute;z-index:-1;left:-10px;top:-10px;width:40px;height:40px;background:#f00"></div></div>');
  is(t, px(p, 15, 15), 255, 0, 0); is(t, px(p, 30, 30), 0, 0, 255);
});
test('position fixed anchors to canvas', (t) => {
  const p = render('<div style="display:block;position:relative;margin:50px;width:20px;height:20px"><div style="position:fixed;right:0;bottom:0;width:10px;height:10px;background:#f00"></div></div>');
  is(t, px(p, 195, 115), 255, 0, 0);
});
