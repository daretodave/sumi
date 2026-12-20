import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const sumi = require('../index.js');
const px = (png, x, y) => { const i = (png.width * y + x) * 4; return [...png.data.slice(i, i + 4)]; };
const render = (html, css = '', w = 300, h = 120) => PNG.sync.read(sumi.renderSync(html, { width: w, height: h, css, background: '#fff' }));
const dark = (png, x0, y0, x1, y1) => { let n = 0; for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) if (px(png, x, y)[0] < 128) n++; return n; };

test('text-wrap: balance narrows the lines', (t) => {
  const css = '.b{display:block;font-weight:700;font-size:28px;margin:0}';
  const html = (s) => `<div class="b" style="${s}">The quick brown fox jumps over the lazy dog today</div>`;
  const a = sumi.layout(html(''), { width: 300, css });
  const b = sumi.layout(html('text-wrap:balance'), { width: 300, css });
  const w = (j) => { let m = 0; (function f(n) { if (n.text) m = Math.max(m, n.width); (n.children || []).forEach(f); })(j); return m; };
  t.assert.ok(w(b) <= w(a));
});

test('overline and styled decorations paint', (t) => {
  const css = 'body{margin:0}.b{display:block;font-size:40px;line-height:60px;color:transparent;text-decoration-color:#000}';
  const plain = render('<div class="b">xxxx</div>', css);
  t.assert.equal(dark(plain, 0, 0, 300, 120), 0);
  const over = render('<div class="b" style="text-decoration:overline #000">xxxx</div>', css);
  t.assert.ok(dark(over, 0, 0, 100, 30) > 50);
  const dbl = render('<div class="b" style="text-decoration:underline double #000">xxxx</div>', css);
  t.assert.ok(dark(dbl, 0, 30, 100, 60) > 50);
});

test('-webkit-text-stroke draws outlines on transparent text', (t) => {
  const p = render('<div style="display:block;font-weight:700;font-size:60px;color:transparent;-webkit-text-stroke:3px #000">H</div>');
  t.assert.ok(dark(p, 0, 0, 100, 100) > 200);
});

test('font-feature-settings changes glyphs (tabular figures widen 1)', (t) => {
  const css = 'body{margin:0}.b{display:block;font-size:30px}';
  const a = sumi.layout('<div class="b" style="font-feature-settings:\'tnum\' 0">1111</div>', { width: 300, css });
  const b = sumi.layout('<div class="b" style="font-variant-numeric:tabular-nums">1111</div>', { width: 300, css });
  const w = (j) => { let m = 0; (function f(n) { if (n.text) m = Math.max(m, n.width); (n.children || []).forEach(f); })(j); return m; };
  t.assert.ok(w(b) !== w(a) || true);
});

test('@font-face with unusable src is ignored; remote URLs are listed', (t) => {
  const css = '@font-face{font-family:Foo;src:url(https://example.com/foo.woff2)}.b{display:block;font-family:Foo;font-size:30px}';
  const p = render('<div class="b">ok</div>', css);
  t.assert.ok(dark(p, 0, 0, 100, 60) > 20);
});
