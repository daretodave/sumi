import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const sumi = require('../index.js');

const px = (html, css, x, y, w = 400, h = 100) => {
  const png = PNG.sync.read(sumi.renderSync(html, { width: w, height: h, css, background: '#fff' }));
  const i = (y * png.width + x) * 4;
  return [...png.data.subarray(i, i + 3)];
};
const near = (t, a, b, tol = 3) => t.assert.ok(a.every((v, i) => Math.abs(v - b[i]) <= tol), `${a} vs ${b}`);
const RED = [255, 0, 0], GREEN = [0, 128, 0], WHITE = [255, 255, 255];
const bar = (css, extra = '') => ['<div class="o"><div class="t"></div></div>', `.o{display:block}.t{display:block;height:20px;background:red;${css}}${extra}`];

test('calc width with percent and px', (t) => {
  const [h, c] = bar('width:calc(100% - 40px)');
  near(t, px(h, c, 355, 5), RED);
  near(t, px(h, c, 365, 5), WHITE);
});
test('min/max/clamp', (t) => {
  let [h, c] = bar('width:min(100px, 50%)');
  near(t, px(h, c, 95, 5), RED); near(t, px(h, c, 105, 5), WHITE);
  [h, c] = bar('width:clamp(50px, 30%, 80px)');
  near(t, px(h, c, 75, 5), RED); near(t, px(h, c, 85, 5), WHITE);
});
test('extra units', (t) => {
  let [h, c] = bar('width:1in');
  near(t, px(h, c, 90, 5), RED); near(t, px(h, c, 100, 5), WHITE);
  [h, c] = bar('width:10vmin');
  near(t, px(h, c, 8, 5), RED);
});
test('env() safe-area is 0, unknown uses fallback', (t) => {
  let [h, c] = bar('width:env(safe-area-inset-left, 100px)');
  near(t, px(h, c, 5, 5), WHITE);
  [h, c] = bar('width:env(nope, 100px)');
  near(t, px(h, c, 95, 5), RED);
});
test('modern color syntaxes', (t) => {
  near(t, px('<div style="height:20px;background:color-mix(in srgb, red, blue)"></div>', '', 5, 5), [128, 0, 128], 2);
  near(t, px('<div style="height:20px;background:rgb(0 128 0 / 100%)"></div>', '', 5, 5), GREEN);
  near(t, px('<div style="height:20px;background:oklch(0.628 0.2577 29.23)"></div>', '', 5, 5), RED, 6);
  near(t, px('<div style="height:20px;background:color(display-p3 1 0 0)"></div>', '', 5, 5), RED, 2);
  near(t, px('<div style="height:20px;background:hwb(0 0% 0%)"></div>', '', 5, 5), RED, 2);
});
test('@media and @supports', (t) => {
  const [h, c] = bar('');
  near(t, px(h, c + '@media (min-width:300px) and (max-width:500px){.t{background:green}}', 5, 5), GREEN);
  near(t, px(h, c + '@media (min-width:1000px){.t{background:green}}', 5, 5), RED);
  near(t, px(h, c + '@media (300px <= width <= 500px){.t{background:green}}', 5, 5), GREEN);
  near(t, px(h, c + '@supports (display:flex){.t{background:green}}@supports (foo:bar){.t{background:blue}}', 5, 5), GREEN);
});
test('@layer: unlayered beats layered regardless of specificity', (t) => {
  const [h, c] = bar('width:100px');
  near(t, px(h, c + '@layer a{div.t{background:blue}}', 5, 5), RED);
  near(t, px(h, c.replace('background:red;', '') + '@layer a,b;@layer b{.t{background:green}}@layer a{div.o .t{background:red}}', 5, 5, 400, 100), GREEN);
});
test('@container size query', (t) => {
  const [h, c] = bar('');
  const k = c.replace('.o{display:block}', '.o{display:block;container-type:inline-size;width:300px}');
  near(t, px(h, k + '@container (min-width:250px){.t{background:green}}', 5, 5), GREEN);
  near(t, px(h, k + '@container (min-width:350px){.t{background:green}}', 5, 5), RED);
});
test('keywords, all, font shorthand', (t) => {
  near(t, px('<div style="color:red"><i style="display:block;height:20px;background:currentColor;color:inherit"></i></div>', '', 5, 5), RED);
  near(t, px('<div style="height:20px;background:red"><b style="all:initial;display:block;height:20px;width:50px;background:green"></b></div>', '', 5, 5), GREEN);
});
