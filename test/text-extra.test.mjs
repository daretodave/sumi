import test from 'node:test';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import { PNG } from 'pngjs';

const sumi = createRequire(import.meta.url)('../index.js');
const b64 = (f) => fs.readFileSync(new URL('../fonts/' + f, import.meta.url)).toString('base64');
const FACE = `@font-face{font-family:Plain;font-weight:400;src:url(data:font/ttf;base64,${b64('Inter_400Regular.ttf')})}`;
const render = (html, css, extra = {}) => PNG.sync.read(sumi.renderSync(html, { width: 300, height: 120, css: 'body{margin:0}' + css, standards: true, background: '#fff', ...extra }));
const ink = (png, x0, x1, y0, y1) => {
  let n = 0;
  for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) if (png.data[(y * png.width + x) * 4] < 128) n++;
  return n;
};
const probe = () => {
  const a = sumi.renderSync('<i>l</i>', { width: 40, height: 40, css: FACE + 'body{margin:0;font:30px Plain}', standards: true });
  const b = sumi.renderSync('<i>l</i>', { width: 40, height: 40, css: FACE + 'body{margin:0;font:30px Plain;font-synthesis:none}', standards: true });
  return !a.equals(b);
};

test('synthetic italic skews the glyph, font-synthesis:none disables it', (t) => {
  if (!probe()) return t.skip('text-extra not compiled in');
  const html = '<i>llll</i>';
  const css = FACE + 'body{font:40px/50px Plain}';
  const on = render(html, css);
  const off = render(html, css + 'body{font-synthesis:none}');
  // Upright bars: ink columns equal in the top and bottom halves; slanted: the top is shifted right.
  const centroid = (p, y0, y1) => {
    let sx = 0, n = 0;
    for (let y = y0; y < y1; y++) for (let x = 0; x < 150; x++) if (p.data[(y * p.width + x) * 4] < 128) { sx += x; n++; }
    return sx / n;
  };
  const dOn = centroid(on, 8, 20) - centroid(on, 30, 42);
  const dOff = centroid(off, 8, 20) - centroid(off, 30, 42);
  t.assert.ok(Math.abs(dOff) < 0.5, `upright ${dOff}`);
  t.assert.ok(dOn > 2, `slanted ${dOn}`);
});

test('synthetic bold adds ink, font-synthesis:weight/style are independent', (t) => {
  if (!probe()) return t.skip('text-extra not compiled in');
  const css = FACE + 'body{font:30px/40px Plain}';
  const bold = render('<b>Hello</b>', css);
  const none = render('<b>Hello</b>', css + 'body{font-synthesis:style}');
  t.assert.ok(ink(bold, 0, 200, 0, 50) > ink(none, 0, 200, 0, 50) * 1.15);
  const it = render('<i>Hello</i>', css + 'body{font-synthesis:weight}');
  const up = render('<i>Hello</i>', css + 'body{font-synthesis:none}');
  t.assert.ok(it.data.equals(up.data), 'style synthesis off when only weight is allowed');
});

test('standards text-align:justify reaches the right edge on all but the last line', (t) => {
  if (!probe()) return t.skip('text-extra not compiled in');
  const html = '<p class="p">Sumi renders markup into pictures quickly and without a browser, which makes it handy for cards.</p>';
  const css = '.p{margin:0 10px;width:260px;font:16px/20px Inter;text-align:justify}';
  const j = render(html, css);
  const l = render(html, css + '.p{text-align:left}');
  // first line: ink within the last 8px of the 260px box only when justified
  t.assert.ok(ink(j, 262, 270, 0, 20) > 0, 'justified first line touches right edge');
  t.assert.ok(ink(l, 266, 270, 0, 20) === 0 || ink(j, 262, 270, 0, 20) >= ink(l, 262, 270, 0, 20));
  // last line stays start-aligned
  t.assert.equal(ink(j, 200, 300, 60, 80), 0, 'last line short');
});
