import { test } from 'node:test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';
import { CASES, GALLERY, TEXT_HEAVY } from './fixtures.mjs';

const require = createRequire(import.meta.url);
const sumi = require('../index.js');
mkdirSync(new URL('../out/', import.meta.url), { recursive: true });
const out = (n) => new URL(`../out/${n}.png`, import.meta.url);

const optsOf = (c) => ({ width: c.width, height: c.height, scale: c.scale, css: c.css, background: c.background });
const SIG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

for (const c of [...CASES, ...GALLERY, TEXT_HEAVY]) {
  test(`render: ${c.name}`, async (t) => {
    const buf = sumi.renderSync(c.html, optsOf(c));
    t.assert.ok(Buffer.isBuffer(buf), 'returns a Buffer');
    t.assert.ok(buf.subarray(0, 8).equals(SIG), 'PNG signature');
    writeFileSync(out(c.name), buf);
    const png = PNG.sync.read(buf);
    const exp = c.expect ?? { width: Math.ceil(c.width * (c.scale ?? 1)), height: c.height ? Math.ceil(c.height * (c.scale ?? 1)) : undefined };
    t.assert.equal(png.width, exp.width, 'width');
    if (exp.height) t.assert.equal(png.height, exp.height, 'height');

    if (c.check) c.check(png, t);
    if (c.layoutCheck) c.layoutCheck(sumi.layout(c.html, optsOf(c)), t);

    if (c.gallery || c.name === 'text-heavy' || c.name.startsWith('text-') || c.name === 'inline-spans' || c.name === 'text-shadow-decoration') {
      // Non-blank: must contain more than one distinct colour.
      const seen = new Set();
      for (let i = 0; i < png.data.length; i += 4 * 97) seen.add(png.data.readUInt32LE(i));
      t.assert.ok(seen.size > 3, `non-blank (${seen.size} colours)`);
    }
  });
}

test('async render matches sync render byte for byte', async (t) => {
  const html = '<div style="padding:20px;background:linear-gradient(90deg,#f00,#00f);color:#fff;font-size:30px">Async</div>';
  const a = await sumi.render(html, { width: 300 });
  const b = sumi.renderSync(html, { width: 300 });
  t.assert.ok(a.equals(b));
});

test('many concurrent async renders', async (t) => {
  const html = '<div style="padding:10px;font-size:20px">Hello <b>world</b> concurrently</div>';
  const bufs = await Promise.all(Array.from({ length: 24 }, () => sumi.render(html, { width: 300 })));
  t.assert.ok(bufs.every((b) => b.equals(bufs[0])));
});

test('layout() returns a box tree with absolute coordinates', (t) => {
  const lay = sumi.layout('<div style="padding:10px"><div style="width:30px;height:20px;margin-left:5px"></div></div>', { width: 100 });
  t.assert.equal(lay.tag, 'root');
  t.assert.equal(lay.width, 100);
  const inner = lay.children[0].children[0];
  t.assert.deepEqual([inner.x, inner.y, inner.width, inner.height], [15, 10, 30, 20]);
});

test('custom font option is accepted and does not throw on junk data', (t) => {
  const buf = sumi.renderSync('<div style="font-family:Foo">hi</div>', { width: 100, fonts: [{ name: 'Foo', data: Buffer.from('not a font'), weight: 400, style: 'normal' }] });
  t.assert.ok(buf.length > 50);
});

test('options are clamped and defaults applied', (t) => {
  const png = PNG.sync.read(sumi.renderSync('<div style="height:20px;background:#000"></div>'));
  t.assert.equal(png.width, 1200);
  const huge = PNG.sync.read(sumi.renderSync('<div style="height:20px"></div>', { width: 99999, scale: 0.01 }));
  t.assert.equal(huge.width, 1000, '4000px width at 0.25 scale');
});

test('background option fills the canvas', (t) => {
  const png = PNG.sync.read(sumi.renderSync('<div style="height:10px"></div>', { width: 20, height: 20, background: '#336699' }));
  t.assert.deepEqual([...png.data.slice(0, 4)], [0x33, 0x66, 0x99, 255]);
});

test('gradient on a box that is not at the canvas origin spans the whole box (also scaled)', (t) => {
  const html = '<div style="display:flex;width:300px;height:200px;background:#000;align-items:center;justify-content:center"><div style="width:100px;height:100px;background:linear-gradient(90deg,#ff0000,#0000ff)"></div></div>';
  for (const scale of [1, 2]) {
    const png = PNG.sync.read(sumi.renderSync(html, { width: 300, height: 200, scale }));
    const at = (x) => { const o = ((100 * scale) * png.width + x * scale) * 4; return [png.data[o], png.data[o + 2]]; };
    const [rl, bl] = at(101), [rr, br] = at(198), [rm, bm] = at(150);
    t.assert.ok(rl > 240 && bl < 15, `left edge is red (scale ${scale}): ${rl},${bl}`);
    t.assert.ok(rr < 15 && br > 240, `right edge is blue (scale ${scale}): ${rr},${br}`);
    t.assert.ok(Math.abs(rm - 127) < 12 && Math.abs(bm - 127) < 12, `middle is mixed (scale ${scale}): ${rm},${bm}`);
  }
});
