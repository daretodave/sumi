import { test } from 'node:test';
import { PNG } from 'pngjs';
import fs from 'node:fs';
import zlib from 'node:zlib';
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const sumi = require('../index.js');
const px = (png, x, y) => { const i = (png.width * y + x) * 4; return [...png.data.slice(i, i + 4)]; };
const draw = (html, opts = {}) => sumi.renderSync(html, { width: 400, height: 100, background: '#fff', ...opts });
const colorful = (buf) => { const p = PNG.sync.read(buf); let n = 0; for (let i = 0; i < p.data.length; i += 4) if (Math.abs(p.data[i] - p.data[i + 2]) > 60) n++; return n; };
const FONTS = 'C:/Windows/Fonts/';
const have = (f) => fs.existsSync(FONTS + f);

// Minimal WOFF2 encoder: every table stored untransformed (glyf/loca use transform version 3), one Brotli stream.
const KNOWN = ['cmap', 'head', 'hhea', 'hmtx', 'maxp', 'name', 'OS/2', 'post', 'cvt ', 'fpgm', 'glyf', 'loca', 'prep', 'CFF ', 'VORG', 'EBDT', 'EBLC', 'gasp', 'hdmx', 'kern', 'LTSH', 'PCLT', 'VDMX', 'vhea', 'vmtx', 'BASE', 'GDEF', 'GPOS', 'GSUB', 'EBSC', 'JSTF', 'MATH', 'CBDT', 'CBLC', 'COLR', 'CPAL', 'SVG ', 'sbix', 'acnt', 'avar', 'bdat', 'bloc', 'bsln', 'cvar', 'fdsc', 'feat', 'fmtx', 'fvar', 'gvar', 'hsty', 'just', 'lcar', 'mort', 'morx', 'opbd', 'prop', 'trak', 'Zapf', 'Silf', 'Glat', 'Gloc', 'Feat', 'Sill'];
const b128 = (n) => { const o = [n & 0x7f]; n = Math.floor(n / 128); while (n) { o.unshift((n & 0x7f) | 0x80); n = Math.floor(n / 128); } return Buffer.from(o); };
function toWoff2(ttf) {
  const n = ttf.readUInt16BE(4);
  const tables = [];
  for (let i = 0; i < n; i++) {
    const e = 12 + i * 16;
    const tag = ttf.toString('latin1', e, e + 4), off = ttf.readUInt32BE(e + 8), len = ttf.readUInt32BE(e + 12);
    tables.push({ tag, data: ttf.subarray(off, off + len) });
  }
  tables.sort((a, b) => a.tag < b.tag ? -1 : 1);
  const dir = [];
  for (const t of tables) {
    const idx = KNOWN.indexOf(t.tag);
    const ver = t.tag === 'glyf' || t.tag === 'loca' ? 3 : 0;
    dir.push(Buffer.from([(ver << 6) | (idx < 0 ? 63 : idx)]));
    if (idx < 0) dir.push(Buffer.from(t.tag, 'latin1'));
    dir.push(b128(t.data.length));
  }
  const dirBuf = Buffer.concat(dir);
  const comp = zlib.brotliCompressSync(Buffer.concat(tables.map((t) => t.data)));
  const h = Buffer.alloc(48);
  h.write('wOF2', 0, 'latin1');
  h.writeUInt32BE(ttf.readUInt32BE(0), 4);
  h.writeUInt16BE(tables.length, 12);
  h.writeUInt32BE(comp.length, 20);
  const out = Buffer.concat([h, dirBuf, comp]);
  out.writeUInt32BE(out.length, 8);
  return out;
}

test('WOFF2 fonts render identically to the TTF they were made from', (t) => {
  const ttf = fs.readFileSync(new URL('../fonts/Inter_700Bold.ttf', import.meta.url));
  const html = '<div style="font:400 40px P;padding:10px">Quartz fjord 123</div>';
  const none = draw(html);
  const viaTtf = draw(html, { fonts: [{ name: 'P', data: ttf, weight: 400 }] });
  const viaWoff2 = draw(html, { fonts: [{ name: 'P', data: toWoff2(ttf), weight: 400 }] });
  t.assert.ok(Buffer.compare(viaTtf, viaWoff2) === 0 || Buffer.compare(none, viaWoff2) === 0);
  if (Buffer.compare(none, viaWoff2) === 0) return t.skip('built without woff2');
  t.assert.equal(Buffer.compare(viaTtf, viaWoff2), 0);
});

test('@font-face data: WOFF2 sources load', (t) => {
  const ttf = fs.readFileSync(new URL('../fonts/Inter_700Bold.ttf', import.meta.url));
  const b64 = toWoff2(ttf).toString('base64');
  const css = `@font-face{font-family:P;font-weight:400;src:url(data:font/woff2;base64,${b64}) format('woff2')}`;
  const html = '<div style="font:400 40px P;padding:10px">Quartz fjord 123</div>';
  const plain = draw(html); // first: @font-face faces stay registered in the cached engine
  const a = draw(html, { css });
  const b = draw(html, { fonts: [{ name: 'P', data: ttf, weight: 400 }] });
  if (Buffer.compare(a, plain) === 0) return t.skip('built without woff2');
  t.assert.equal(Buffer.compare(a, b), 0);
});

test('fontFaceUrls lists remote sources', (t) => {
  if (typeof sumi.fontFaceUrls !== 'function') return t.skip('binding missing');
  const urls = sumi.fontFaceUrls('<style>@font-face{font-family:A;src:url(https://x.test/a.woff2) format("woff2")}</style>', '@font-face{font-family:B;src:url(//y.test/b.ttf)}');
  t.assert.deepEqual(urls, ['https://x.test/a.woff2', '//y.test/b.ttf']);
});

test('color emoji paints COLR layers and shapes ZWJ sequences as one glyph', (t) => {
  if (!have('seguiemj.ttf')) return t.skip('no Segoe UI Emoji');
  const data = fs.readFileSync(FONTS + 'seguiemj.ttf');
  const html = (s) => `<div style="font:40px Inter,E;padding:10px">${s}</div>`;
  const a = draw(html('\u{1F600}'), { fonts: [{ name: 'E', data }] });
  if (colorful(a) < 200) return t.skip('built without emoji');
  const fam = draw(html('\u{1F468}\u200D\u{1F469}\u200D\u{1F467}'), { fonts: [{ name: 'E', data }] });
  const sep = draw(html('\u{1F468}\u{1F469}\u{1F467}'), { fonts: [{ name: 'E', data }] });
  const w = (png) => { const p = PNG.sync.read(png); let m = 0; for (let y = 0; y < p.height; y++) for (let x = 0; x < p.width; x++) { const q = px(p, x, y); if (q[0] !== 255 || q[1] !== 255 || q[2] !== 255) m = Math.max(m, x); } return m; };
  t.assert.ok(w(fam) < w(sep) - 20, 'ZWJ family is a single glyph');
  const heart = draw(html('\u2764\uFE0F'), { fonts: [{ name: 'E', data }] });
  t.assert.ok(colorful(heart) > 200, 'VS16 selects the color glyph');
});

test('system fonts resolve named and generic families', (t) => {
  if (!have('arial.ttf') || !have('consola.ttf')) return t.skip('no Arial / Consolas');
  const html = (f) => `<div style="font:40px ${f};padding:10px">Quartz fjord WM</div>`;
  const base = draw(html('Inter'));
  const arial = draw(html('Arial'));
  if (Buffer.compare(base, arial) === 0) return t.skip('built without system-fonts');
  t.assert.notEqual(Buffer.compare(arial, draw(html('Consolas'))), 0);
  t.assert.equal(Buffer.compare(draw(html('monospace')), draw(html('Consolas'))), 0);
  t.assert.equal(Buffer.compare(draw(html('sans-serif')), arial), 0);
});
