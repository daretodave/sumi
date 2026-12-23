import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const sumi = require('../index.js');

const px = (html, css, x, y, w = 100, h = 100) => {
  const p = PNG.sync.read(sumi.renderSync(html, { width: w, height: h, css, background: '#fff' }));
  const i = (y * p.width + x) * 4;
  return [p.data[i], p.data[i + 1], p.data[i + 2]];
};
const RED = [255, 0, 0], WHITE = [255, 255, 255], BLUE = [0, 0, 255], MAGENTA = [255, 0, 255];
const near = (t, got, want, tol = 3) => t.assert.ok(got.every((v, k) => Math.abs(v - want[k]) <= tol), `got ${got} want ${want}`);

// feature probe: CSS nesting only parses with css-extra compiled in
const has = px('<div class="a"></div>', '.a{display:block;width:20px;height:20px;background:blue;&{background:red}}', 5, 5)[0] === 255;

test('nesting: implicit descendant, &, lists, declarations after', (t) => {
  if (!has) return t.skip('css-extra not compiled in');
  const box = 'display:block;width:40px;height:40px;';
  near(t, px('<div class="a"><i class="b"></i></div>', `.a{display:block;.b{${box}background:red}}`, 5, 5), RED);
  near(t, px('<div class="a b"></div>', `.a{display:block;&.b{${box}background:red}}`, 5, 5), RED);
  near(t, px('<div class="p"><i class="z"></i></div>', `.p{display:block;.x,.z{${box}background:red}}`, 5, 5), RED);
  near(t, px('<div class="p"><i class="z"></i></div>', `.p{display:block;.z{${box}background:blue}background:#fff;.z{background:red}}`, 5, 5), RED);
  near(t, px('<div class="p"><i class="n"></i></div>', `.p{display:block;.n{${box}background:red}}`, 60, 5), WHITE);
});

test('nesting: at-rules inside rules; specificity of nested selectors', (t) => {
  if (!has) return t.skip('css-extra not compiled in');
  const base = '.t{display:block;width:40px;height:40px;background:blue;';
  near(t, px('<div class="t"></div>', `${base}@media (min-width:50px){background:red}}`, 5, 5), RED);
  near(t, px('<div class="t"></div>', `${base}@media (min-width:5000px){background:red}}`, 5, 5), BLUE);
  near(t, px('<div><div class="t"></div></div>', `.t{display:block;width:40px;height:40px;background:blue}div{.t{background:red}}`, 5, 5), RED);
  // `&` counts like :is(): a nested #id parent beats a later class rule
  near(t, px('<div id="i" class="t"></div>', `#i{display:block;width:40px;height:40px;&{background:red}}.t{background:blue}`, 5, 5), RED);
});

test('relative colors', (t) => {
  if (!has) return t.skip('css-extra not compiled in');
  const f = (c) => px('<div class="a"></div>', `.a{display:block;width:40px;height:40px;background:${c}}`, 5, 5);
  near(t, f('rgb(from blue r g b)'), BLUE);
  near(t, f('rgb(from blue 255 g b)'), MAGENTA);
  near(t, f('rgb(from blue calc(r + 255) g b)'), MAGENTA);
  near(t, f('hsl(from red calc(h + 240) s l)'), BLUE);
  near(t, f('rgb(from red r g b / 50%)'), [255, 128, 128]);
  near(t, f('oklch(from red l c h)'), RED, 4);
});

test('gradient interpolation color spaces', (t) => {
  if (!has) return t.skip('css-extra not compiled in');
  const g = (d) => px('<div class="a"></div>', `.a{display:block;width:100px;height:100px;background:${d}}`, 50, 50);
  const srgb = g('linear-gradient(to right,#f00,#00f)');
  const ok = g('linear-gradient(in oklch to right,#f00,#00f)');
  t.assert.ok(Math.abs(srgb[0] - ok[0]) > 20 || Math.abs(srgb[2] - ok[2]) > 20, `${srgb} vs ${ok}`);
  near(t, g('linear-gradient(in srgb to right,#f00,#00f)'), srgb, 2);
});

test('@layer: !important reverses layer order', (t) => {
  if (!has) return t.skip('css-extra not compiled in');
  const css = '@layer a,b;@layer a{.x{background:red !important}}@layer b{.x{background:blue !important}}.x{display:block;width:40px;height:40px;background:#0f0 !important}';
  near(t, px('<div class="x"></div>', css, 5, 5), RED);
});

test('revert-layer falls back to the previous layer', (t) => {
  if (!has) return t.skip('css-extra not compiled in');
  const css = '@layer a,b;@layer a{.x{display:block;width:40px;height:40px;background:red}}@layer b{.x{background:revert-layer}}';
  near(t, px('<div class="x"></div>', css, 5, 5), RED);
});

test('@property initial value, syntax fallback, attr() with type', (t) => {
  if (!has) return t.skip('css-extra not compiled in');
  const dec = 'display:block;height:40px;background:red;';
  near(t, px('<div class="x"></div>', `@property --w{syntax:"<length>";inherits:false;initial-value:30px}.x{${dec}width:var(--w)}`, 20, 5), RED);
  near(t, px('<div class="x"></div>', `@property --w{syntax:"<length>";inherits:false;initial-value:30px}.x{${dec}--w:banana;width:var(--w)}`, 20, 5), RED);
  near(t, px('<div class="x"></div>', `@property --w{syntax:"<length>";inherits:false;initial-value:30px}.x{${dec}--w:banana;width:var(--w)}`, 40, 5), WHITE);
  near(t, px('<div class="x" data-w="50"></div>', `.x{${dec}width:attr(data-w px, 10px)}`, 45, 5), RED);
  near(t, px('<div class="x"></div>', `.x{${dec}width:attr(data-w px, 10px)}`, 45, 5), WHITE);
});

test('@scope with a lower limit; :lang(); data: @import', (t) => {
  if (!has) return t.skip('css-extra not compiled in');
  const p = 'p{display:block;margin:0;height:30px;background:#ddd}';
  const css = `${p}@scope (.c) to (.l){p{background:red}}`;
  const html = '<div class="c"><p></p><div class="l"><p></p></div></div>';
  near(t, px(html, css, 5, 5), RED);
  near(t, px(html, css, 5, 35), [221, 221, 221]);
  near(t, px('<div lang="en-GB"><p></p></div>', `${p}:lang(en) p{background:red}`, 5, 5), RED);
  near(t, px('<div lang="fr"><p></p></div>', `${p}:lang(en) p{background:red}`, 5, 5), [221, 221, 221]);
  near(t, px('<div class="a"></div>', '@import url("data:text/css,.a%7Bdisplay:block;width:40px;height:40px;background:red%7D");', 5, 5), RED);
});

test('container query units and style() queries', (t) => {
  if (!has) return t.skip('css-extra not compiled in');
  const css = '.c{container-type:inline-size;display:block;width:80px}.k{display:block;width:50cqi;height:30px;background:red}';
  near(t, px('<div class="c"><div class="k"></div></div>', css, 35, 5), RED);
  near(t, px('<div class="c"><div class="k"></div></div>', css, 45, 5), WHITE);
  const q = '.k{display:block;height:30px;width:30px;background:blue}@container style(--m: on){.k{background:red}}';
  near(t, px('<div style="--m:on"><div class="k"></div></div>', q, 5, 5), RED);
  near(t, px('<div style="--m:off"><div class="k"></div></div>', q, 5, 5), BLUE);
});

test('zoom, overflow-clip-margin', (t) => {
  if (!has) return t.skip('css-extra not compiled in');
  const k = '.z{display:block;zoom:2}.k{display:block;width:20px;height:20px;background:red}';
  near(t, px('<div class="z"><div class="k"></div></div>', k, 35, 35), RED);
  near(t, px('<div class="z"><div class="k"></div></div>', k, 45, 35), WHITE);
  const c = '.z{display:block;margin:20px;width:30px;height:30px;overflow:clip;overflow-clip-margin:10px}.k{display:block;width:80px;height:80px;flex-shrink:0;background:red}';
  near(t, px('<div class="z"><div class="k"></div></div>', c, 55, 55), RED);
  near(t, px('<div class="z"><div class="k"></div></div>', c, 65, 65), WHITE);
});
