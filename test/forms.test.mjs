import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const sumi = require('../index.js');
const O = { standards: true, width: 240, height: 120, background: '#ffffff', css: 'body{margin:0}input,button,select,textarea{font-family:Inter;margin:0}' };
const px = (png, x, y) => { const i = (y * png.width + x) * 4; return [...png.data.subarray(i, i + 3)]; };
const render = (html, o = {}) => PNG.sync.read(sumi.renderSync(html, { ...O, ...o }));
const ACCENT = [0, 117, 255];
const near = (t, got, want, what) => t.assert.ok(got.every((v, i) => Math.abs(v - want[i]) <= 20), `${what}: ${got} is not close to ${want}`); // for anti-aliased edges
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

// Browsers paint check boxes and radio buttons as one picture: only `appearance:none` makes a plain box out of them.
test('forms: CSS for every input leaves check boxes and radio buttons in their native look', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const every = 'input{display:block;margin:0;padding:8px;border:3px solid #0a0;background:#ff0;border-radius:6px}';
  const bare = 'input{display:block;margin:0}';
  for (const html of ['<input type=checkbox>', '<input type=checkbox checked>', '<input type=radio>', '<input type=radio checked>', '<input type=checkbox checked disabled>']) {
    for (const standards of [true, false]) {
      const [a, b] = [every, bare].map((css) => sumi.renderSync(html, { ...O, standards, css: 'body{margin:0}' + css }));
      t.assert.ok(a.equals(b), `${html} standards:${standards}`);
    }
  }
  const important = render('<input type=checkbox checked style="display:block;margin:0;background:#ff0 !important;border:3px solid #0a0 !important">');
  t.assert.deepEqual(px(important, 1, 6), ACCENT);
});

test('forms: a class made for a drawn box can stay on a real checkbox', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const css = 'body{margin:0}.checkbox{display:inline;width:14px;height:14px;margin:4px 0 0 4px;background-color:#fff;border-radius:3px}';
  for (const standards of [true, false]) {
    const o = { css, standards, background: '#f0e0d6' };
    const { x, y, width, height } = find('<div><input type="checkbox" class="checkbox" checked /> <span>Anonymous</span></div>', 'input', o);
    t.assert.deepEqual([width, height], [14, 14]);
    const png = render('<div><input type="checkbox" class="checkbox" checked /> <span>Anonymous</span></div>', o);
    t.assert.deepEqual(px(png, Math.round(x) + 2, Math.round(y) + 2), ACCENT, 'filled');
    near(t, px(png, Math.round(x) + 6, Math.round(y) + 7), [255, 255, 255], 'check mark');
    const off = render('<div><input type="checkbox" class="checkbox" /> <span>Anonymous</span></div>', o);
    t.assert.deepEqual(px(off, Math.round(x), Math.round(y) + 7), [118, 118, 118], 'outline');
  }
});

test('forms: native size, width:auto and mark that grows with the box', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const size = (css, o) => { const b = find('<input type=checkbox checked>', 'input', { css: `body{margin:0}${css}`, ...o }); return [b.width, b.height]; };
  for (const standards of [true, false]) {
    t.assert.deepEqual(size('', { standards }), [13, 13]);
    t.assert.deepEqual(size('input{width:100%;padding:8px}input[type=checkbox]{width:auto}', { standards }), [13, 13]);
    t.assert.deepEqual(size('input{display:block}', { standards }), [13, 13]);
    t.assert.deepEqual(size('input{width:20px}', { standards }), [20, 13]);
    t.assert.deepEqual(size('input{appearance:none;border:1px solid red}', { standards }), [2, 2]);
    // beside a label that is too long for the line
    const row = '<label style="display:flex;width:120px"><input type=checkbox> <span>A label that is much longer than the row is wide</span></label>';
    t.assert.equal(find(row, 'input', { standards }).width, 13);
  }
  const big = render('<input type=checkbox checked style="display:block;margin:0;width:40px;height:40px">');
  t.assert.deepEqual([px(big, 16, 27), px(big, 24, 18), px(big, 6, 6), px(big, 34, 34)], [[255, 255, 255], [255, 255, 255], ACCENT, ACCENT]);
  const radio = render('<input type=radio checked style="display:block;margin:0;width:40px;height:40px">');
  t.assert.deepEqual([px(radio, 20, 10), px(radio, 20, 4)], [ACCENT, [255, 255, 255]]);
  near(t, px(radio, 20, 0), ACCENT, 'outline of the radio button');
});

test('forms: the largest square that fits is drawn in the middle of the box', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const wide = render('<input type=checkbox checked style="display:block;margin:0;width:60px;height:20px">');
  t.assert.deepEqual([px(wide, 10, 10), px(wide, 22, 3), px(wide, 45, 10)], [[255, 255, 255], ACCENT, [255, 255, 255]]);
  // A flex column stretches it to its own width, as in browsers.
  const column = render('<div style="display:flex;flex-direction:column;width:113px"><input type=checkbox checked style="margin:0"></div>');
  t.assert.deepEqual([px(column, 2, 2), px(column, 52, 2)], [[255, 255, 255], ACCENT]);
});

test('forms: a light accent color gets a dark mark', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const at = (accent, type) => px(render(`<input type=${type} checked style="display:block;margin:0;width:40px;height:40px;accent-color:${accent}">`), ...(type === 'radio' ? [20, 4] : [16, 27]));
  t.assert.deepEqual([at('#ffff00', 'checkbox'), at('#ffff00', 'radio')], [[59, 59, 59], [59, 59, 59]]);
  t.assert.deepEqual([at('#16a34a', 'checkbox'), at('#16a34a', 'radio')], [[255, 255, 255], [255, 255, 255]]);
  // the accent color may come from a variable, or be the text color
  const fill = (style) => px(render(`<div style="${style}"><input type=checkbox checked style="display:block;margin:0"></div>`), 2, 2);
  t.assert.deepEqual([fill('--brand:#cc0000;accent-color:var(--brand)'), fill('accent-color:auto')], [[204, 0, 0], ACCENT]);
});

test('forms: pseudo-elements draw over a native checkbox', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const css = 'body{margin:0}input{display:block;margin:0;position:relative}input::before{content:"";position:absolute;left:0;top:0;width:13px;height:13px;background:#00aa00}';
  const png = render('<input type=checkbox checked>', { css });
  t.assert.deepEqual([px(png, 0, 0), px(png, 6, 6), px(png, 12, 12), px(png, 14, 6)], [[0, 170, 0], [0, 170, 0], [0, 170, 0], [255, 255, 255]]);
});

test('forms: a styled progress bar fills its box and takes the colors of its parts', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const css = 'body{margin:0}progress{display:block;appearance:none;width:100px;height:20px}progress::-webkit-progress-bar{background:#eeeeee}progress::-webkit-progress-value{background:#22c55e}';
  for (const standards of [true, false]) {
    const png = render('<progress value=60 max=100></progress>', { css, standards });
    t.assert.deepEqual([px(png, 1, 1), px(png, 58, 18), px(png, 62, 1), px(png, 98, 18)], [[34, 197, 94], [34, 197, 94], [238, 238, 238], [238, 238, 238]]);
  }
  const native = render('<progress value=.5 style="display:block;width:100px;height:40px"></progress>');
  t.assert.deepEqual([px(native, 30, 5), px(native, 30, 20), px(native, 30, 35)], [[255, 255, 255], ACCENT, [255, 255, 255]], 'the native bar is in the middle');
  const meter = (value) => px(render(`<meter value=${value} low=.3 high=.8 optimum=.9></meter>`, { css: 'body{margin:0}meter{display:block;appearance:none;width:100px;height:20px}meter::-webkit-meter-optimum-value{background:#00ff00}meter::-webkit-meter-suboptimum-value{background:#0000ff}meter::-webkit-meter-even-less-good-value{background:#ff0000}' }), 5, 10);
  t.assert.deepEqual([meter(0.9), meter(0.5), meter(0.2)], [[0, 255, 0], [0, 0, 255], [255, 0, 0]]);
});

test('forms: a styled slider has only the parts the author gives it', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const css = 'body{margin:0}input{display:block;margin:10px 0;appearance:none;width:200px;height:8px;background:#dddddd}input::-webkit-slider-thumb{width:20px;height:20px;background:#6366f1}';
  const at = (value, x, y) => px(render(`<input type=range value=${value}>`, { css }), x, y);
  t.assert.deepEqual([at(40, 5, 14), at(40, 82, 14), at(40, 82, 5), at(40, 82, 23), at(40, 5, 11)], [[221, 221, 221], [99, 102, 241], [99, 102, 241], [99, 102, 241], [221, 221, 221]]);
  t.assert.deepEqual([at(100, 190, 14), at(100, 203, 14), at(0, 10, 14)], [[99, 102, 241], [255, 255, 255], [99, 102, 241]], 'the thumb stays on the track');
});

test('forms: pseudo-elements of controls match with and without an element in front', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const red = (selector) => {
    const png = render('<div class=f><input placeholder="Hello there"></div>', { css: `body{margin:0}${selector}{color:#ff0000}` });
    let n = 0;
    for (let i = 0; i < png.data.length; i += 4) if (png.data[i] > 200 && png.data[i + 1] < 90 && png.data[i + 2] < 90) n++;
    return n;
  };
  const want = red('input::placeholder');
  t.assert.ok(want > 50);
  for (const s of ['::placeholder', '.f ::placeholder', '.f input::placeholder', 'a,::placeholder', '.f>::placeholder']) t.assert.equal(red(s), want, s);
  t.assert.equal(red('.g ::placeholder'), 0);
});

test('forms: display:block keeps the parts of a control in a row', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  const css = 'body{margin:0}input,button,select{display:block;width:200px;border:0;padding:0;margin:0;font-family:Inter;font-size:20px;color:#000;background:#fff}';
  const dark = (html, x0, x1, standards) => { const png = render(html, { css, standards }); let n = 0; for (let y = 0; y < 30; y++) for (let x = x0; x < x1; x++) if (px(png, x, y)[0] < 100) n++; return n; };
  for (const standards of [true, false]) {
    t.assert.ok(dark('<input value="HHH">', 0, 60, standards) > 50 && dark('<input value="HHH">', 70, 200, standards) === 0, 'a value starts at the left');
    t.assert.ok(dark('<button>HHH</button>', 70, 130, standards) > 50 && dark('<button>HHH</button>', 0, 60, standards) === 0, 'a label is centered');
    t.assert.ok(dark('<select><option>HHH</option></select>', 0, 60, standards) > 50 && dark('<select><option>HHH</option></select>', 180, 200, standards) > 5, 'the arrow stands at the right');
    const auto = (tag, html) => find(html, tag, { standards, css: `body{margin:0}${tag}{display:block}` });
    for (const [tag, html] of [['button', '<button>Save</button>'], ['select', '<select><option>One</option></select>'], ['input', '<input type=submit value=Send>']]) t.assert.ok(auto(tag, html).width < 80, `${tag} is as wide as its content`);
    t.assert.ok(Math.abs(auto('input', '<input>').height - 22) < 1.5, 'an empty field keeps its height');
    t.assert.ok(auto('textarea', '<textarea rows=3></textarea>').height > 45);
  }
});

test('forms: the frame of a fieldset starts at the middle of its legend and is closed', (t) => {
  if (!has()) return t.skip('forms feature not compiled in');
  for (const standards of [true, false]) {
    const o = { standards, css: 'body{margin:0}fieldset{margin:0;border:2px solid #ff0000;height:40px}legend{padding:0;font-size:20px;color:#fff}' };
    const html = '<fieldset><legend>Title</legend></fieldset>';
    const png = render(html, o), l = find(html, 'legend', o), mid = Math.round(l.y + l.height / 2);
    t.assert.deepEqual([px(png, 0, 2), px(png, 0, mid), px(png, 0, mid + 10), px(png, 239, mid + 10)], [[255, 255, 255], [255, 0, 0], [255, 0, 0], [255, 0, 0]]);
    t.assert.deepEqual([px(png, 5, mid), px(png, 230, mid), px(png, Math.round(l.x + l.width / 2), mid)], [[255, 0, 0], [255, 0, 0], [255, 255, 255]]);
  }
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
