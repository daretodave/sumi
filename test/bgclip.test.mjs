import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const sumi = require('../index.js');

const render = (html, css = '', w = 200, h = 100) => PNG.sync.read(sumi.renderSync(`<div style="display:block;width:100%;height:100%;background:#fff">${html}</div>`, { width: w, height: h, css }));
const px = (png, x, y) => { const i = (y * png.width + x) * 4; return [png.data[i], png.data[i + 1], png.data[i + 2]]; };
const near = (t, a, b, tol = 6) => t.assert.ok(a.every((v, i) => Math.abs(v - b[i]) <= tol), `${a} ~ ${b}`);

test('background-clip: text paints gradient only inside glyphs', (t) => {
  const p = render('<div class="t">HI</div>', '.t{display:block;font-size:80px;font-weight:700;color:transparent;background:#f00;-webkit-background-clip:text;background-clip:text}');
  near(t, px(p, 190, 90), [255, 255, 255]); // empty corner stays white
  let red = 0;
  for (let y = 0; y < 100; y++) for (let x = 0; x < 200; x++) { const c = px(p, x, y); if (c[0] > 200 && c[1] < 60) red++; }
  t.assert.ok(red > 500, 'glyph pixels are red: ' + red);
});

test('background-clip: padding-box / content-box', (t) => {
  const p = render('<div class="b"></div>', '.b{display:block;width:100px;height:100px;box-sizing:border-box;border:10px solid #00f;padding:10px;background:#f00;background-clip:padding-box}');
  near(t, px(p, 5, 50), [0, 0, 255]);
  near(t, px(p, 15, 50), [255, 0, 0]);
  const q = render('<div class="b"></div>', '.b{display:block;width:100px;height:100px;box-sizing:border-box;padding:20px;background:#f00;background-clip:content-box}');
  near(t, px(q, 10, 50), [255, 255, 255]);
  near(t, px(q, 50, 50), [255, 0, 0]);
});

test('conic-gradient hard stops', (t) => {
  const p = render('<div class="b"></div>', '.b{display:block;width:100px;height:100px;background:conic-gradient(#f00 0 25%,#0f0 0 50%,#00f 0 75%,#ff0 0)}');
  near(t, px(p, 75, 25), [255, 0, 0]);
  near(t, px(p, 75, 75), [0, 255, 0]);
  near(t, px(p, 25, 75), [0, 0, 255]);
  near(t, px(p, 25, 25), [255, 255, 0]);
});

test('gradient color hint moves the midpoint', (t) => {
  const p = render('<div class="b"></div>', '.b{display:block;width:100px;height:100px;background:linear-gradient(90deg,#000,10%,#fff)}');
  const c = px(p, 10, 50);
  t.assert.ok(c[0] > 100 && c[0] < 155, 'midpoint at hint: ' + c[0]);
  near(t, px(p, 60, 50), [200, 200, 200], 60);
});

test('mix-blend-mode multiply and difference', (t) => {
  const css = '.s{display:block;position:relative;width:100%;height:100%;background:#ff8000}.c{position:absolute;left:0;top:0;width:50px;height:50px;background:#00ffff;mix-blend-mode:multiply}';
  near(t, px(render('<div class="s"><div class="c"></div></div>', css), 10, 10), [0, 128, 0]);
  const d = render('<div class="s"><div class="c"></div></div>', css.replace('multiply', 'difference'));
  near(t, px(d, 10, 10), [255, 127, 255]);
});

test('isolation: isolate stops blending with outer backdrop', (t) => {
  const css = '.s{display:block;position:relative;width:100%;height:100%;background:#ff0}.g{position:absolute;left:0;top:0;width:100px;height:100px;isolation:isolate}.c{position:absolute;left:0;top:0;width:50px;height:50px;background:#f0f;mix-blend-mode:multiply}';
  near(t, px(render('<div class="s"><div class="g"><div class="c"></div></div></div>', css), 10, 10), [255, 0, 255]);
});

test('background-blend-mode multiply', (t) => {
  const p = render('<div class="b"></div>', '.b{display:block;width:100px;height:100px;background-color:#ff8000;background-image:linear-gradient(#00ffff,#00ffff);background-blend-mode:multiply}');
  near(t, px(p, 50, 50), [0, 128, 0]);
});

test('background-position edge offsets and space/round', (t) => {
  const p = render('<div class="b"></div>', '.b{display:block;width:200px;height:100px;background:linear-gradient(#f00,#f00) no-repeat right 20px bottom 10px/40px 30px}');
  near(t, px(p, 150, 70), [255, 0, 0]);
  near(t, px(p, 190, 70), [255, 255, 255]);
  near(t, px(p, 150, 95), [255, 255, 255]);
  const s = render('<div class="b"></div>', '.b{display:block;width:200px;height:20px;background:linear-gradient(#f00,#f00) 0 0/60px 20px space}');
  near(t, px(s, 5, 10), [255, 0, 0]);
  near(t, px(s, 65, 10), [255, 255, 255]); // gap between tiles (3 tiles, 10px gaps)
  near(t, px(s, 195, 10), [255, 0, 0]);
});
