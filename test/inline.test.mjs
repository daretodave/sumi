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

both('font-size:0 takes away the space between inline-blocks', (t, m) => {
  const cell = (w) => `<p style="display:inline-block;margin:0;width:${w};height:10px;font-size:14px"></p>`;
  for (const [n, w] of [[2, '50%'], [3, '33.333%'], [4, '25%']]) {
    const tops = find(box(`<div style="font-size:0">${Array(n).fill(cell(w)).join('\n')}</div>`, m), (b) => b.tag === 'p').map((b) => b.y);
    t.assert.deepEqual([tops.length, new Set(tops).size], [n, 1], `${n} x ${w} in one row`);
  }
});

both('opacity, filters and blend modes apply to an inline element as a whole', (t, m, render) => {
  const dot = '<i style="display:inline-block;width:20px;height:10px;background:#fff"></i>';
  const at = (style) => { const html = `<div>a <span style="background:#000;padding:4px 8px;${style}">${dot}</span> b</div>`; const [d] = find(box(html, { ...m, width: 200, height: 80 }), (n) => n.tag === 'i'); const png = render(html); return [px(png, Math.round(d.x) + 10, Math.round(d.y) + 5), px(png, Math.round(d.x) - 4, Math.round(d.y) + 5)]; };
  t.assert.deepEqual(at('opacity:.5')[0], WHITE, 'white on a translucent badge stays white');
  t.assert.ok(Math.abs(at('opacity:.5')[1][0] - 128) <= 1);
  t.assert.deepEqual(at('filter:invert(1)'), [[0, 0, 0], WHITE], 'a filter reaches what is inside');
  const clipped = at('clip-path:inset(0 100% 0 0)');
  t.assert.deepEqual(clipped, [WHITE, WHITE], 'so does a clip path');
});

both('z-index puts an inline element in front of what follows, or behind its own text', (t, m, render) => {
  const box10 = (c) => `<i style="display:inline-block;width:40px;height:20px;background:${c}"></i>`;
  const front = render(`<div><span style="position:relative;z-index:2">${box10('#ff0000')}</span><span style="margin-left:-20px">${box10('#0000ff')}</span></div>`);
  t.assert.deepEqual([px(front, 30, 10), px(front, 50, 10)], [RED, BLUE]);
  const mark = (z) => render(`<div style="font-size:26px"><span style="position:relative;z-index:0"><u style="position:absolute;left:0;right:0;top:0;bottom:0;background:#ff0000;z-index:${z}"></u>words</span></div>`);
  const dark = (png) => count(png, (r2, g, b) => r2 < 90 && g < 60 && b < 60);
  t.assert.ok(dark(mark(-1)) > 60, 'the text shows on top of the highlight');
  t.assert.equal(dark(mark(1)), 0, 'and is covered by one in front');
});

both('visibility:hidden keeps the room and hides the text', (t, m, render) => {
  const html = (style) => `<div>a <span style="${style}">hidden words</span> <i style="display:inline-block;width:5px;height:5px"></i></div>`;
  const end = (style) => byTag(box(html(style), m), 'i').x;
  for (const more of ['', 'padding:0 4px;']) {
    t.assert.equal(end(more + 'visibility:hidden'), end(more + 'visibility:visible;color:red'));
    t.assert.ok(count(render(html(more + 'visibility:hidden')), (r2) => r2 < 128) < count(render(html(more)), (r2) => r2 < 128) / 3);
  }
});

both('<wbr> is only a place to break', (t, m) => {
  const lines = (html, w) => Math.round(byTag(box(`<section style="width:${w}px">${html}</section>`, m), 'section').height / 19.6);
  for (const lead of ['', '<b style="padding:0 2px">x</b> ']) {
    t.assert.equal(lines(`${lead}foo<wbr>bar`, 300), 1);
    t.assert.equal(lines(`${lead}unbreakable<wbr>unbreakable`, 120), 2);
  }
});

both('percentages of padding and margin refer to the block around the line', (t, m) => {
  const tree = box('<div style="width:300px">a <span style="padding:0 5%;margin-left:10%;background:red">b</span><i>c</i></div>', m);
  const plain = box('<div style="width:300px">a <span style="padding:0 .001px;background:red">b</span><i>c</i></div>', m);
  t.assert.ok(Math.abs(word(tree, 'c').x - word(plain, 'c').x - 60) < 0.1);
});

both('height:100% in a line works where the layout settles the height', (t, m) => {
  const fill = '<a style="display:inline-block;width:100%;height:100%;box-sizing:border-box"></a>';
  const h = (html) => byTag(box(html, m), 'a').height;
  t.assert.equal(h(`<div style="display:flex;height:80px"><div style="width:50px">${fill}</div></div>`), 80, 'stretched flex item');
  t.assert.equal(h(`<div style="display:grid;grid-template-rows:60px 60px"><div>${fill}</div></div>`), 60, 'grid cell');
  t.assert.equal(h(`<div style="position:relative;height:90px"><div style="position:absolute;inset:10px">${fill}</div></div>`), 70, 'box held on all sides');
  t.assert.equal(h(`<div style="width:120px;aspect-ratio:2">${fill}</div>`), 60, 'aspect ratio');
  t.assert.equal(h(`<div style="display:flex;flex-direction:column;height:100px"><div style="flex:1">${fill}</div></div>`), 100, 'growing item of a column');
  t.assert.equal(h(`<div style="display:flex;height:80px;align-items:center"><div style="width:50px">${fill}</div></div>`), 0, 'but not in an item as high as its content');
  t.assert.equal(h(`<div><div>${fill}</div></div>`), 0);
});

both('a full-width button does not let its cell become narrower than its label', (t, m) => {
  const long = 'Get unlimited projects, custom domains and priority support for the whole team, billed once a year.';
  const cell = (style) => find(box(`<div style="display:flex;width:300px"><p style="margin:0">${long}</p><div><a style="display:inline-block;padding:0 10px;${style}">Upgrade</a></div></div>`, m), (n) => n.tag === 'a')[0].width;
  t.assert.ok(cell('width:100%') >= cell('') - 0.5 && cell('') > 70);
  t.assert.ok(cell('max-width:100%') >= cell('') - 0.5);
});

both('text in columns of a fractional width does not wrap once more than measured', (t, m, render) => {
  const col = 'flex:1;min-width:0';
  for (const text of ['quick fox evening', 'quick <b style="padding:0 1px;font-weight:400;margin:0 -1px">fox</b> evening']) {
    // The box below is transparent, so that nothing hides a line that runs into it.
    const png = render(`<div style="display:flex">${`<div style="${col}">${text}<div style="height:20px"></div></div>`.repeat(3)}</div>`, { width: 400 });
    let over = 0;
    for (let y = 23; y < 37; y++) for (let x = 0; x < 399; x++) if (px(png, x, y)[0] < 200) over++;
    t.assert.equal(over, 0, 'no text over the box below');
  }
});

both('a corner badge in an inline-block heading is placed on the card', (t, m) => {
  const tree = box('<div style="position:relative;width:300px"><h3 style="display:inline-block;margin:0">Team plan <u style="position:absolute;top:0;right:0;width:30px;height:10px"></u></h3></div>', m);
  t.assert.deepEqual([byTag(tree, 'u').x, byTag(tree, 'u').y], [270, 0]);
  const held = box('<div style="position:relative;width:300px"><h3 style="display:inline-block;position:relative;width:100px;margin:0">Team <u style="position:absolute;top:0;right:0;width:30px;height:10px"></u></h3></div>', m);
  t.assert.equal(byTag(held, 'u').x, 70, 'unless the heading is positioned itself');
});

both('an icon stands beside its label, an image between blocks stays a block', (t, m) => {
  const svg = '<svg width="20" height="20" viewBox="0 0 1 1"></svg>';
  const tree = box(`<div>${svg} Label</div>`, m);
  const [icon, label] = [byTag(tree, 'svg'), word(tree, 'Label')];
  t.assert.ok(label.x >= 20 && label.y < icon.y + icon.height && icon.y < label.y + label.height);
  const card = box(`<div>${svg}<p style="margin:0">Text</p></div>`, m);
  t.assert.ok(word(card, 'Text')?.y >= 20 || byTag(card, 'p').y >= 20);
});

both('a link around a block picture holds the badge on it', (t, m) => {
  const tree = box('<div style="padding:20px"><a style="position:relative"><img style="display:block;width:100px;height:50px"><u style="position:absolute;top:8px;left:8px;width:30px;height:10px"></u><b>Poster</b></a></div>', m);
  t.assert.deepEqual([byTag(tree, 'u').x, byTag(tree, 'u').y], [28, 28]);
});

both('soft hyphens show where a word is cut', (t, m) => {
  const hyphens = (w) => find(box(`<div style="width:${w}px">Donau&shy;dampf&shy;schiff</div>`, m), (n) => n.text === '-').length;
  t.assert.deepEqual([hyphens(300), hyphens(60)], [0, 2]);
});

both('inline-table takes a percentage of the line', (t, m) => {
  if (!tables()) return t.skip('table feature not compiled in');
  const cells = find(box('<div style="width:300px"><table style="display:inline-table;width:50%;border-spacing:0"><tr><td style="padding:0">a</td><td style="padding:0">b</td></tr></table></div>', m), (n) => n.tag === 'td');
  t.assert.ok(Math.abs(cells[0].width + cells[1].width - 150) < 1);
});

both('very deep nesting neither crashes nor hangs', (t, m) => {
  for (const open of ['<b>', '<b style="display:inline-block">a ', '<b style="display:inline-flex">a ', '<b style="display:inline-table">a ', '<table><tr><td>a ', '<div>']) {
    const t0 = performance.now();
    t.assert.ok(sumi.renderSync(open.repeat(400) + 'x', { width: 300, height: 60, ...m }).length > 100, open);
    t.assert.ok(performance.now() - t0 < 20000, `${open} took ${performance.now() - t0} ms`);
  }
});

both('align-items:baseline aligns the text, not the bottom edges', (t, m, render) => {
  // The letter H stands on the baseline: its lowest dark row is the same in both items.
  const foot = (png, x0, x1) => { for (let y = png.height - 1; y >= 0; y--) for (let x = x0; x < x1; x++) if (px(png, x, y)[0] < 110) return y; return -1; };
  for (const box2 of ['display:flex', 'display:grid;grid-template-columns:80px 80px']) {
    for (const small of ['H', 'H<br>H', '<b style="display:inline-block;padding:3px">H</b>']) {
      const png = render(`<div style="${box2};align-items:baseline"><span style="font-size:48px;width:80px">H</span><span style="font-size:14px;width:80px">${small.replace('<br>H', '<br><i style="color:#fff">H</i>')}</span></div>`, { height: 90 });
      const [big, little] = [foot(png, 0, 60), foot(png, 80, 120)];
      t.assert.ok(Math.abs(big - little) <= 1, `${box2}, ${small}: ${big} and ${little}`);
    }
  }
});

both('what comes later in a line is painted on top', (t, m, render) => {
  const png = render('<div><b style="display:inline-block;width:40px;height:20px;background:#ff0000"></b><span style="margin-left:-40px;background:#0000ff;padding:0 10px">x</span></div>');
  t.assert.deepEqual([px(png, 4, 4), px(png, 36, 10)], [BLUE, RED]);
  const text = render('<div style="font-size:30px"><b style="display:inline-block;width:60px;height:30px;background:#ffff00"></b><span style="margin-left:-60px">HHH</span></div>');
  t.assert.ok(count(text, (r2, g, b) => r2 < 60 && g < 60 && b < 60) > 100, 'text over a box before it');
});

both('layout() lists the parts of a line in reading order', (t, m) => {
  const order = find(box('<p>one <b style="display:inline-block">two</b> three <u style="padding:2px">four</u></p>', m), (n) => n.tag === '#text').map((n) => n.text.trim());
  t.assert.deepEqual(order, ['one', 'two', 'three', 'four']);
});

both('a picture of percentage width keeps its proportions in a box that shrinks to fit', (t, m) => {
  const src = `data:image/png;base64,${PNG.sync.write(Object.assign(new PNG({ width: 30, height: 20 }), { data: Buffer.alloc(2400, 255) })).toString('base64')}`;
  const img = byTag(box(`<div><div style="display:inline-block"><img src="${src}" style="display:block;width:100%;height:150px"></div></div>`, m), 'img');
  t.assert.deepEqual([img.width, img.height], [225, 150]);
});

test('standards mode: lists inside an inline-block or a table cell have their markers', (t) => {
  const markers = (html) => find(box(html, { standards: true }), (n) => n.tag === '#marker').length;
  t.assert.equal(markers('<div style="display:inline-block"><ul><li>a<li>b</ul></div> after'), 2);
  if (tables()) t.assert.equal(markers('<table><tr><td><ol><li>a<li>b<li>c</ol></td><td>x</td></tr></table>'), 3);
});

both('table cells of a fractional width do not wrap once more than measured', (t, m, render) => {
  if (!tables()) return t.skip('table feature not compiled in');
  for (const text of ['quick fox evening', '<span style="display:inline-block">quick</span> fox evening']) {
    const png = render(`<table cellpadding="0" style="border-spacing:0;width:400px;table-layout:fixed"><tr>${`<td style="padding:0">${text}</td>`.repeat(3)}</tr></table>`, { width: 400 });
    let over = 0;
    for (let y = 24; y < 40; y++) for (let x = 0; x < 399; x++) if (px(png, x, y)[0] < 200) over++;
    t.assert.equal(over, 0);
  }
});

both('absurd lengths do not take the process down', (t, m) => {
  for (const v of ['1e6px', '1e9px', '1e30px', '-1e30px']) {
    for (const css of [`filter:blur(1px);margin-top:${v}`, `width:${v};height:${v}`, `font-size:${v}`, `border:${v} solid red`, `box-shadow:0 0 ${v} ${v} red`]) {
      try { sumi.renderSync(`<div style="filter:blur(1px)">a<div style="${css}">b</div></div>`, { width: 90, height: 60, ...m }); } catch (e) { t.assert.match(e.message, /sumi/); }
    }
  }
});
