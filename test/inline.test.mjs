import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';

// Inline layout in both modes: what stands in a line of text, and where. Every test runs in the default mode and in standards mode.
const require = createRequire(import.meta.url);
const sumi = require('../index.js');
const px = (png, x, y) => { const i = (y * png.width + x) * 4; return [...png.data.subarray(i, i + 3)]; };
const count = (png, f) => { let n = 0; for (let i = 0; i < png.data.length; i += 4) if (f(png.data[i], png.data[i + 1], png.data[i + 2])) n++; return n; };
const isRed = (r, g, b) => r > 200 && g < 60 && b < 60;
const RED = [255, 0, 0], BLUE = [0, 0, 255], WHITE = [255, 255, 255];
const box = (html, o = {}) => sumi.layout(html, { width: 400, height: 200, css: 'body{margin:0}', ...o });
const find = (tree, f) => { const out = []; (function walk(n) { if (f(n)) out.push(n); (n.children || []).forEach(walk); })(tree); return out; };
const byTag = (tree, tag) => find(tree, (n) => n.tag === tag)[0];
const word = (tree, w) => find(tree, (n) => n.tag === '#text' && n.text.includes(w))[0];
const both = (name, f) => { for (const standards of [false, true]) test(`${name} (${standards ? 'standards' : 'default'})`, (t) => f(t, { standards }, (html, o = {}) => PNG.sync.read(sumi.renderSync(html, { width: 200, height: 80, background: '#ffffff', css: 'body{margin:0}', standards, ...o })))); };
// Optional features are probed by what they draw.
const forms = () => px(PNG.sync.read(sumi.renderSync('<input type=checkbox checked style="display:block;margin:0">', { width: 20, height: 20, background: '#fff' })), 2, 2).join() === '0,117,255';
const tables = () => { const [a, b] = find(box('<table><tr><td>a</td><td>b</td></tr></table>'), (n) => n.tag === 'td'); return b.x > a.x; };

// The markup from the bug report: a 14px box before the name in a post header.
const post = (check) => `<div class="row"><div class="col">${check} <span class="name">Anonymous</span> <span>12/29/26 (Tue)</span></div></div>`;
const BOX = 'body{margin:0}.checkbox{width:14px;height:14px;margin:4px 0 0 4px;background-color:#ff0000;border-radius:3px}';

both('an inline-block box stands in the line, at its CSS size', (t, m, render) => {
  for (const tag of ['p', 'span', 'div']) {
    const html = post(`<${tag} class="checkbox"></${tag}>`), css = BOX + '.checkbox{display:inline-block}';
    const tree = box(html, { ...m, css });
    const b = find(tree, (n) => n.tag === tag && n.width === 14)[0];
    t.assert.ok(b, `${tag} is 14px wide`);
    t.assert.equal(b.height, 14);
    t.assert.equal(b.x, 4, 'its left margin counts');
    const name = word(tree, 'Anonymous');
    t.assert.ok(name.x > 18 && name.x < 26, `the name follows the box (x ${name.x})`);
    t.assert.ok(name.y < b.y + b.height && b.y < name.y + name.height, 'both are on one line');
    t.assert.deepEqual(px(render(html, { css }), 11, 11), RED);
  }
});

both('display:inline works on any tag and never breaks the line', (t, m) => {
  const one = byTag(box('<section>one line</section>', m), 'section').height;
  for (const tag of ['p', 'div', 'h1', 'li', 'section', 'x-tag']) {
    const tree = box(`<main>Hello <${tag} style="display:inline;margin:0;font-size:16px">there</${tag}> world</main>`, m);
    t.assert.ok(Math.abs(byTag(tree, 'main').height - one) < 1.1, `${tag}: ${byTag(tree, 'main').height} vs ${one}`);
  }
});

both('width and height do not apply to display:inline, as in browsers', (t, m, render) => {
  const png = render(post('<p class="checkbox" />'), { css: BOX + '.checkbox{display:inline}' });
  t.assert.equal(count(png, isRed), 0);
});

both('form controls stand in the line', (t, m) => {
  if (!forms()) return t.skip('forms feature not compiled in');
  const tree = box(post('<input type="checkbox" />') + '<div><input type="radio" id="r"><label for="r">Label</label></div>', m);
  const check = byTag(tree, 'input'), name = word(tree, 'Anonymous');
  t.assert.ok(check.y < name.y + name.height && name.y < check.y + check.height, 'check box and name share a line');
  t.assert.ok(name.x > check.x + 13);
  const [radio, label] = [find(tree, (n) => n.tag === 'input')[1], word(tree, 'Label')];
  t.assert.ok(radio.y < label.y + label.height && label.y < radio.y + radio.height, 'radio button and label share a line');
});

both('padding, border and margin of an inline element make room', (t, m, render) => {
  const png = render('<div>a<span style="background:#ff0000;padding:2px 10px;margin-left:5px">&nbsp;</span></div>');
  const row = Array.from({ length: 60 }, (_, x) => px(png, x, 10).join() === RED.join());
  const n = row.filter(Boolean).length;
  t.assert.ok(n >= 23 && n <= 26, `${n}px wide: two paddings and a space`);
  t.assert.deepEqual(px(png, 11, 10), WHITE, 'the margin stays clear');
});

both('images inside a link are drawn', (t, m, render) => {
  const img = 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><rect width="20" height="20" fill="#f00"/></svg>');
  for (const style of ['', 'display:block']) t.assert.ok(count(render(`<div><a href="#"><img src="${img}" style="${style}"></a></div>`), isRed) >= 396, style || 'no display');
});

both('a block inside a span cuts the text around it', (t, m) => {
  const tree = box('<main>Before <span>inside <div>a block</div> after</span> it</main>', m);
  const y = (w) => word(tree, w)?.y ?? find(tree, (n) => n.text?.includes(w)).at(-1).y;
  t.assert.ok(Math.abs(y('Before') - y('inside')) < 1, 'the first half stays on the line');
  t.assert.ok(y('a block') > y('Before') + 15 && y('after') > y('a block') + 15);
});

both('an out-of-flow child does not split the line around it', (t, m) => {
  const tree = box('<main style="position:relative">Hello <i style="position:absolute;right:0;top:0">x</i>world</main>', m);
  t.assert.ok(byTag(tree, 'main').height < 25);
});

both('a positioned badge is painted above an earlier overlay', (t, m, render) => {
  const png = render('<div style="position:relative;height:60px"><div style="position:absolute;top:0;left:0;right:0;bottom:0;background:#0000ff"></div><span style="display:inline-block;position:relative;background:#ff0000;width:30px;height:20px"></span></div>');
  t.assert.deepEqual(px(png, 10, 10), RED);
  t.assert.deepEqual(px(png, 100, 40), BLUE);
});

both('sizes of an inline-block: percentages, box-sizing, shrink-to-fit', (t, m) => {
  const w = (style, text = '') => find(box(`<main style="width:200px;height:80px">x <span style="display:inline-block;${style}">${text}</span></main>`, m), (n) => n.tag === 'span')[0];
  t.assert.equal(w('width:50%;height:100%').width, 100);
  t.assert.equal(w('width:50%;height:100%').height, 80);
  t.assert.equal(w('height:20px;padding:6px 12px;border:1px solid', 'Go').height, 34, 'padding and border come on top of the height');
  t.assert.ok(w('max-width:70%', 'quite a lot of text that has to wrap at some point').width <= 140);
  t.assert.ok(w('padding:0 .35em;font-size:13px', 'New in').height < 20, 'a short badge stays on one line');
});

both('ellipsis and line-clamp work with boxes in the line', (t, m) => {
  const badge = '<b style="padding:0 6px">New</b> ';
  const cut = box(`<main style="width:120px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${badge}a title that is far too long</main>`, m);
  const dots = word(cut, '\u2026');
  t.assert.ok(dots && dots.x + dots.width <= 124, 'the ellipsis is inside the box');
  const clamp = box(`<main style="width:120px;-webkit-line-clamp:2;overflow:hidden">${badge}a title that is far too long for two lines of text</main>`, m);
  t.assert.ok(byTag(clamp, 'main').height <= 41, `${byTag(clamp, 'main').height}`);
  t.assert.ok(word(clamp, '\u2026'));
});

both('lines break where Chrome breaks them', (t, m) => {
  const lines = (text, width) => new Set(find(box(`<main style="width:${width}px">${text}<b style="padding:0 1px"></b></main>`, m), (n) => n.tag === '#text').map((n) => Math.round(n.y))).size;
  t.assert.equal(lines('and/or and/or', 60), 2, 'not after a slash');
  t.assert.equal(lines('alpha-beta', 45), 2, 'after a hyphen');
  t.assert.equal(lines('alpha\u2014beta', 45), 3, 'around an em dash');
  t.assert.equal(lines('alpha\u00a0beta', 45), 1, 'not at a no-break space');
  t.assert.equal(lines('\u6f22\u5b57\u6f22\u5b57', 40), 2, 'between ideographs');
});

both('right-to-left text keeps its words and its order', (t, m) => {
  const tree = box('<main><b style="padding:0 2px">\u05e9\u05dc\u05d5\u05dd</b> \u05e2\u05d5\u05dc\u05dd</main>', m);
  const [first, second] = [word(tree, '\u05e9'), word(tree, '\u05e2')];
  t.assert.ok(first && second, 'both words are drawn');
  t.assert.ok(first.x > second.x, 'the first word stands to the right of the second');
});

both('sub and sup leave the baseline, vertical-align moves boxes', (t, m) => {
  const tree = box('<main>H<sub>2</sub>O m<sup>3</sup> <span style="display:inline-block;width:10px;height:10px;vertical-align:top"></span></main>', m);
  t.assert.ok(word(tree, '3').y < word(tree, '2').y - 5);
  t.assert.ok(Math.abs(find(tree, (n) => n.tag === 'span')[0].y - byTag(tree, 'main').y) < 0.01);
});

both('a filter is applied once, not again to every descendant', (t, m, render) => {
  const mid = (html) => px(render(html), 10, 10)[1];
  const red = '<div style="background:#ff0000;height:40px"></div>';
  t.assert.equal(mid(`<div style="filter:opacity(.5)"><div><div>${red}</div></div></div>`), mid(`<div style="filter:opacity(.5)">${red}</div>`));
});

both('layout() reports the text of an element however it is set', (t, m) => {
  t.assert.equal(byTag(box('<section>Hello <b style="padding:0 4px">World</b></section>', m), 'section').text, 'Hello World');
});

both('nesting costs no more than its depth', (t, m) => {
  const nest = (tag, style, n) => `<div>${`<${tag} style="${style}">some text `.repeat(n)}x${`</${tag}>`.repeat(n)}</div>`;
  for (const html of [nest('b', '', 60), nest('span', 'display:inline-block;max-width:95%', 14)]) {
    const t0 = performance.now();
    sumi.renderSync(html, { width: 300, height: 60, ...m });
    t.assert.ok(performance.now() - t0 < 2000, `${Math.round(performance.now() - t0)} ms`);
  }
  sumi.renderSync('<div>'.repeat(20000) + 'x', { width: 100, height: 40, ...m }); // used to exhaust the stack
});

both('tables and columns inside lines, floats beside tables', (t, m) => {
  if (!tables()) return t.skip('table feature not compiled in');
  for (const html of [
    '<table><tr><td><div style="columns:2">one two three</div></td></tr></table>',
    '<div style="float:left">x</div><table><tr><td>a</td><td>b</td></tr></table>',
    '<div>a <span style="display:inline-block;columns:2">one two three</span> b</div>',
    '<div>a <div style="display:inline-table"><div style="display:table-cell">cell</div></div> b</div>',
  ]) t.assert.doesNotThrow(() => sumi.renderSync(html, { width: 200, height: 80, ...m }), html);
  const cell = box('<main>a <div style="display:inline-table"><div style="display:table-cell">cell</div></div> b</main>', m);
  t.assert.ok(byTag(cell, 'main').height < 30 && find(cell, (n) => n.text === 'cell').length, 'an inline-table stands in the line');
});

test('indentation in <pre> survives', (t) => {
  const left = (html) => { const png = PNG.sync.read(sumi.renderSync(html, { width: 200, height: 40, background: '#ffffff', css: 'pre{margin:0;font-family:Inter}' })); for (let x = 0; x < 200; x++) for (let y = 0; y < 40; y++) if (px(png, x, y)[0] < 128) return x; };
  t.assert.ok(left('<pre>        x</pre>') > left('<pre>x</pre>') + 25);
});

test('standards mode: inline-block items of a flex row keep the width of their text', (t) => {
  const items = (display) => find(box(`<div style="display:flex;width:60px"><span style="display:${display}">Unbreakable</span><span style="display:${display}">Alsolong</span></div>`, { standards: true }), (n) => n.tag === 'span').map((n) => n.width);
  t.assert.deepEqual(items('inline-block'), items('block'));
  t.assert.ok(items('inline-block')[0] > 60, 'wider than its share of the row');
});

test('in the default mode a child that asks to be placed as a flex item still is one', (t) => {
  const tree = sumi.layout('<main><span style="display:inline-block;width:40px;height:10px;align-self:center"></span><b style="display:inline-flex;width:40px;margin-left:auto">x</b></main>', { width: 200, height: 80 });
  t.assert.equal(byTag(tree, 'span').x, 80);
  t.assert.equal(byTag(tree, 'b').x, 160);
});
