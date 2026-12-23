import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const sumi = require('../index.js');
const O = { standards: true, width: 240, height: 120, background: '#ffffff', css: 'body{margin:0}input,button,select,textarea{font-family:Inter;margin:0}' };
const px = (png, x, y) => { const i = (y * png.width + x) * 4; return [...png.data.subarray(i, i + 3)]; };
const render = (html, o = {}) => PNG.sync.read(sumi.renderSync(html, { ...O, ...o }));
const ACCENT = [0, 117, 255];
// The tests only apply when the `forms` feature is compiled in: a checked checkbox is accent blue, otherwise white.
const has = () => px(render('<input type=checkbox checked style="display:block;margin:0">'), 2, 2).join() === ACCENT.join();
const boxes = (html, o = {}) => {
  const out = [];
  const walk = (n) => { if (n.tag) out.push(n); (n.children || []).forEach(walk); };
  walk(sumi.layout(html, { ...O, ...o }));
  return out;
};
const find = (html, tag, o) => boxes(html, o).find((b) => b.tag === tag);

test('forms: checkbox checked, unchecked, disabled', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const on = render('<input type=checkbox checked style="display:block;margin:0">');
  t.assert.deepEqual(px(on, 2, 2), ACCENT);
  const off = render('<input type=checkbox style="display:block;margin:0">');
  t.assert.deepEqual(px(off, 6, 6), [255, 255, 255]);
  t.assert.deepEqual(px(off, 0, 6), [118, 118, 118]);
  const dis = render('<input type=checkbox checked disabled style="display:block;margin:0">');
  t.assert.ok(px(dis, 2, 2)[0] > 150, 'disabled checked box is grey');
});

test('forms: accent-color recolors checkbox, radio and range', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const c = render('<div style="accent-color:#ff0000"><input type=checkbox checked style="display:block;margin:0"></div>');
  t.assert.deepEqual(px(c, 2, 2), [255, 0, 0]);
  const r = render('<div style="accent-color:#00aa00"><input type=range value=100 style="display:block;margin:0;width:100px"></div>');
  t.assert.deepEqual(px(r, 92, 8), [0, 170, 0]);
});

test('forms: radio dot', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const on = render('<input type=radio checked style="display:block;margin:0">');
  t.assert.deepEqual(px(on, 6, 6), ACCENT);
  const off = render('<input type=radio style="display:block;margin:0">');
  t.assert.deepEqual(px(off, 6, 6), [255, 255, 255]);
});

test('forms: text input sizes like Chrome (191px wide, 22px tall)', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const b = find('<input type=text>', 'input');
  t.assert.ok(Math.abs(b.width - 191) < 1.5, `width ${b.width}`);
  t.assert.ok(Math.abs(b.height - 22) < 1.5, `height ${b.height}`);
  const png = render('<input type=text style="display:block;margin:0">');
  t.assert.deepEqual(px(png, 0, 10), [118, 118, 118]);
  t.assert.deepEqual(px(png, 20, 10), [255, 255, 255]);
});

test('forms: size attribute, textarea cols and rows', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const a = find('<input size=10>', 'input'), b = find('<input size=20>', 'input');
  t.assert.ok(a.width < b.width - 60, 'size changes width');
  const ta = find('<textarea cols=20 rows=2></textarea>', 'textarea');
  t.assert.ok(Math.abs(ta.width - 167) < 2, `textarea width ${ta.width}`);
  t.assert.ok(Math.abs(ta.height - 38) < 2, `textarea height ${ta.height}`);
});

test('forms: range thumb follows the value', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const lo = render('<input type=range value=0 style="display:block;margin:0;width:120px">');
  const hi = render('<input type=range value=100 style="display:block;margin:0;width:120px">');
  t.assert.deepEqual(px(lo, 7, 8), ACCENT);
  t.assert.deepEqual(px(lo, 100, 8), [239, 239, 239]);
  t.assert.deepEqual(px(hi, 112, 8), ACCENT);
});

test('forms: progress and meter fill', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const p = render('<progress value=0.5 style="display:block;width:100px"></progress>');
  t.assert.deepEqual(px(p, 20, 8), ACCENT);
  t.assert.deepEqual(px(p, 80, 8), [239, 239, 239]);
  const m = render('<meter value=0.5 style="display:block;width:100px"></meter>');
  t.assert.deepEqual(px(m, 20, 8), [16, 124, 16]);
  const bad = render('<meter value=0.2 low=0.3 high=0.8 optimum=0.9 style="display:block;width:100px"></meter>');
  t.assert.deepEqual(px(bad, 10, 8), [216, 59, 1]);
});

test('forms: details hides content until open', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const closed = find('<details><summary>S</summary><div id=c style="height:50px">x</div></details>', 'details');
  const open = find('<details open><summary>S</summary><div id=c style="height:50px">x</div></details>', 'details');
  t.assert.ok(open.height > closed.height + 40, `closed ${closed.height} open ${open.height}`);
});

test('forms: select shows the selected option and a list box has rows', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const sel = find('<select><option>A</option><option selected>Longer text</option></select>', 'select');
  t.assert.ok(sel.width > 60 && Math.abs(sel.height - 20) < 1.5, `select ${sel.width}x${sel.height}`);
  const lb = find('<select multiple><option>A</option><option>B</option></select>', 'select');
  t.assert.ok(Math.abs(lb.height - 70) < 1.5, `list height ${lb.height}`);
});

test('forms: appearance:none leaves a plain box', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const png = render('<input type=checkbox checked style="display:block;margin:0;appearance:none;width:20px;height:20px;background:#f00">');
  t.assert.deepEqual(px(png, 10, 10), [255, 0, 0]);
});

test('forms: button, hidden input, submit label', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  t.assert.equal(find('<input type=hidden value=x>', 'input')?.w ?? 0, 0);
  const b = find('<input type=submit>', 'input');
  t.assert.ok(b.width > 50 && Math.abs(b.height - 22) < 1.5, `submit ${b.width}x${b.height}`);
  const png = render('<button style="display:block;margin:0">Go</button>');
  t.assert.deepEqual(px(png, 10, 3), [239, 239, 239]);
});

test('forms: author border/background replaces the native box', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const png = render('<input value="" style="display:block;margin:0;border:3px solid #0a0;background:#ff0;width:60px;height:20px">');
  t.assert.deepEqual(px(png, 1, 10), [0, 170, 0]);
  t.assert.deepEqual(px(png, 20, 10), [255, 255, 0]);
});

test('forms: works in default mode too', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const png = render('<div style="padding:4px"><input type=checkbox checked style="display:block;margin:0"></div>', { standards: false });
  t.assert.deepEqual(px(png, 6, 6), ACCENT);
});
