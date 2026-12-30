import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';
const sumi = createRequire(import.meta.url)('../index.js');

const px = (png, x, y) => [...png.data.slice((png.width * y + x) * 4, (png.width * y + x) * 4 + 4)];
const render = (html, css = '', opts = {}, w = 300, h = 200) => PNG.sync.read(sumi.renderSync(html, { width: w, height: h, css: 'body{margin:0}' + css, ...opts }));
const blk = (c, h = 40, extra = '') => `<div style="height:${h}px;background:${c};${extra}"></div>`;
const R = [255, 0, 0, 255], G = [0, 128, 0, 255], Bl = [0, 0, 255, 255];
const isWhite = (p) => p[3] === 0 || (p[0] === 255 && p[1] === 255 && p[2] === 255);

const hasMulticol = (() => {
  const p = render(blk('#f00', 20) + blk('#f00', 20), '', {}, 100, 60);
  const q = PNG.sync.read(sumi.renderSync('<div style="columns:2;column-gap:0">' + blk('#f00', 20) + blk('#f00', 20) + '</div>', { width: 100, height: 60, css: 'body{margin:0}' }));
  return isWhite(px(q, 25, 30)) && !isWhite(px(p, 25, 30));
})();

for (const [mode, opts] of [['default', {}], ['standards', { standards: true }]]) {
  test(`multicol (${mode}): balanced columns`, (t) => {
    if (!hasMulticol) return t.skip('multicol feature not compiled in');
    const p = render(`<div style="columns:3;column-gap:0">${blk('#f00')}${blk('#008000')}${blk('#00f')}</div>`, '', opts);
    t.assert.deepEqual(px(p, 50, 20), R);
    t.assert.deepEqual(px(p, 150, 20), G);
    t.assert.deepEqual(px(p, 250, 20), Bl);
    t.assert.ok(isWhite(px(p, 50, 60)), 'balanced: nothing below the first row');
  });

  test(`multicol (${mode}): boxes hidden by an ellipsis survive the relayout`, (t) => {
    const ib = '<b style="display:inline-block">x <i style="padding:1px">y</i></b>';
    for (const words of [2, 6, 12]) {
      for (const line of ['white-space:nowrap;overflow:hidden;text-overflow:ellipsis', '-webkit-line-clamp:2;overflow:hidden']) {
        const p = `<div style="${line}">${'word '.repeat(words)}${ib} ${'more '.repeat(words)}${ib}</div>`;
        t.assert.ok(render(`<div style="columns:2">${p}<div style="columns:2">${p}</div></div>`, '', opts, 400).width === 400);
      }
    }
  });

  test(`multicol (${mode}): column-gap still separates flex and grid items`, (t) => {
    for (const box of ['display:flex;column-gap:20px', 'display:grid;grid-template-columns:40px 40px;column-gap:20px', 'display:flex;gap:4px;column-gap:20px']) {
      const p = render(`<div style="${box}"><div style="width:40px;height:20px;background:#f00"></div><div style="width:40px;height:20px;background:#00f"></div></div>`, '', opts);
      t.assert.deepEqual([px(p, 20, 10), px(p, 80, 10)], [R, Bl], box);
      t.assert.ok(isWhite(px(p, 50, 10)), box);
    }
  });

  test(`multicol (${mode}): gap is the space between columns`, (t) => {
    if (!hasMulticol) return t.skip('multicol feature not compiled in');
    const p = render(`<div style="columns:2;gap:20px">${blk('#f00')}${blk('#00f')}</div>`, '', opts);
    t.assert.deepEqual([px(p, 70, 20), px(p, 230, 20)], [R, Bl]);
    t.assert.ok(isWhite(px(p, 150, 20)));
  });

  test(`multicol (${mode}): column-gap and column-rule`, (t) => {
    if (!hasMulticol) return t.skip('multicol feature not compiled in');
    const p = render(`<div style="columns:2;column-gap:20px;column-rule:4px solid #00f">${blk('#f00')}${blk('#f00')}</div>`, '', opts);
    t.assert.deepEqual(px(p, 70, 20), R);
    t.assert.ok(isWhite(px(p, 145, 20)), 'gap');
    t.assert.deepEqual(px(p, 150, 20), Bl);
    t.assert.deepEqual(px(p, 230, 20), R);
  });

  test(`multicol (${mode}): column-fill auto fills to the height`, (t) => {
    if (!hasMulticol) return t.skip('multicol feature not compiled in');
    const p = render(`<div style="columns:2;column-gap:0;column-fill:auto;height:60px">${blk('#f00', 30)}${blk('#008000', 30)}${blk('#00f', 30)}</div>`, '', opts);
    t.assert.deepEqual(px(p, 20, 15), R);
    t.assert.deepEqual(px(p, 20, 45), G);
    t.assert.deepEqual(px(p, 200, 15), Bl);
  });

  test(`multicol (${mode}): column-span all and break-before`, (t) => {
    if (!hasMulticol) return t.skip('multicol feature not compiled in');
    const p = render(`<div style="columns:2;column-gap:0">${blk('#f00', 20, 'column-span:all')}${blk('#008000', 20)}${blk('#00f', 20, 'break-before:column')}</div>`, '', opts);
    t.assert.deepEqual(px(p, 290, 10), R, 'spanner covers both columns');
    t.assert.deepEqual(px(p, 50, 30), G);
    t.assert.ok(isWhite(px(p, 50, 50)));
    t.assert.deepEqual(px(p, 200, 30), Bl);
  });

  test(`multicol (${mode}): break-inside avoid moves a box to the next column`, (t) => {
    if (!hasMulticol) return t.skip('multicol feature not compiled in');
    const card = (c, h) => `<div style="break-inside:avoid;background:${c};height:${h}px;margin:0"><div style="height:${h}px"></div></div>`;
    const p = render(`<div style="columns:2;column-gap:0;column-fill:auto;height:100px">${card('#f00', 60)}${card('#008000', 60)}</div>`, '', opts);
    t.assert.deepEqual(px(p, 20, 30), R);
    t.assert.ok(isWhite(px(p, 20, 80)), 'second card did not split into column 1');
    t.assert.deepEqual(px(p, 200, 30), G);
  });

  test(`multicol (${mode}): column-width picks the count`, (t) => {
    if (!hasMulticol) return t.skip('multicol feature not compiled in');
    const p = render(`<div style="column-width:100px;column-gap:0">${blk('#f00', 30)}${blk('#008000', 30)}${blk('#00f', 30)}</div>`, '', opts);
    t.assert.deepEqual(px(p, 50, 15), R);
    t.assert.deepEqual(px(p, 150, 15), G);
    t.assert.deepEqual(px(p, 250, 15), Bl);
  });

  test(`multicol (${mode}): text flows from column to column`, (t) => {
    if (!hasMulticol) return t.skip('multicol feature not compiled in');
    const txt = 'Lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore. '.repeat(3);
    const json = sumi.layout(`<div style="columns:3;column-gap:10px;font-size:14px;line-height:20px">${txt}</div>`, { width: 300, css: 'body{margin:0}', ...opts });
    const cols = [];
    const walk = (n) => { if (n.tag === '#mc-col') cols.push(n); (n.children || []).forEach(walk); };
    walk(json);
    t.assert.equal(cols.length, 3);
    t.assert.ok(Math.abs(cols[0].height - cols[1].height) <= 20, 'balanced');
  });
}
