import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';

const sumi = createRequire(import.meta.url)('../index.js');
const px = (png, x, y) => [...png.data.subarray((png.width * y + x) * 4, (png.width * y + x) * 4 + 4)];
const render = (html, o = {}) => PNG.sync.read(sumi.renderSync(html, { width: 300, height: 200, background: '#ffffff', ...o }));
const RED = [255, 0, 0, 255], BLUE = [0, 0, 255, 255], GREEN = [0, 128, 0, 255], WHITE = [255, 255, 255, 255];
const blk = (w, h, c, extra = '') => `<div style="width:${w}px;height:${h}px;background:${c};${extra}"></div>`;

// Probe: with the `table` feature two cells of a row sit side by side.
const probe = PNG.sync.read(sumi.renderSync(
  '<table style="border-spacing:0"><tr><td style="padding:0">' + blk(10, 10, '#f00') + '</td><td style="padding:0">' + blk(10, 10, '#00f') + '</td></tr></table>',
  { width: 40, height: 20, background: '#ffffff' }));
const HAS = px(probe, 15, 5).join() === BLUE.join();

for (const std of [false, true]) {
  const m = std ? 'standards' : 'default';
  const O = std ? { standards: true } : {};
  const R = (html, o = {}) => render(`<style>body{margin:0}</style>` + html, { ...O, ...o });

  test(`table (${m}): cells in a row, border-spacing and padding`, (t) => {
    if (!HAS) return t.skip('table feature not compiled in');
    const p = R(`<table style="border-spacing:4px"><tr><td style="padding:2px;background:#f00">${blk(20, 10, 'transparent')}</td><td style="padding:2px;background:#00f">${blk(20, 10, 'transparent')}</td></tr></table>`);
    t.assert.deepEqual(px(p, 3, 5), WHITE); // spacing
    t.assert.deepEqual(px(p, 5, 5), RED); // cell 1: x 4..28
    t.assert.deepEqual(px(p, 27, 5), RED);
    t.assert.deepEqual(px(p, 29, 5), WHITE);
    t.assert.deepEqual(px(p, 33, 5), BLUE); // cell 2 starts at 32
    t.assert.deepEqual(px(p, 55, 5), BLUE);
    t.assert.deepEqual(px(p, 57, 5), WHITE);
  });

  test(`table (${m}): row height follows the tallest cell`, (t) => {
    if (!HAS) return t.skip('table feature not compiled in');
    const p = R(`<table style="border-spacing:0"><tr><td style="padding:0;background:#f00;vertical-align:top">${blk(10, 10, 'transparent')}</td><td style="padding:0">${blk(10, 30, 'transparent')}</td></tr><tr><td style="padding:0;background:#00f">${blk(10, 10, 'transparent')}</td></tr></table>`);
    t.assert.deepEqual(px(p, 5, 29), RED); // first row is 30px tall
    t.assert.deepEqual(px(p, 5, 31), BLUE);
    t.assert.deepEqual(px(p, 5, 41), WHITE);
  });

  test(`table (${m}): colspan and rowspan`, (t) => {
    if (!HAS) return t.skip('table feature not compiled in');
    const p = R(`<table style="border-spacing:0"><tr><td colspan="2" style="padding:0;background:#f00;height:10px"></td><td rowspan="2" style="padding:0;background:#00f;width:10px"></td></tr><tr><td style="padding:0;width:10px;height:10px"></td><td style="padding:0;background:#008000;width:10px"></td></tr></table>`);
    t.assert.deepEqual(px(p, 15, 5), RED); // spans the first two columns (20px)
    t.assert.deepEqual(px(p, 25, 5), BLUE);
    t.assert.deepEqual(px(p, 25, 15), BLUE); // rowspan covers both rows
    t.assert.deepEqual(px(p, 5, 15), WHITE);
    t.assert.deepEqual(px(p, 15, 15), GREEN);
  });

  test(`table (${m}): vertical-align bottom and middle`, (t) => {
    if (!HAS) return t.skip('table feature not compiled in');
    const p = R(`<table style="border-spacing:0"><tr><td style="padding:0;vertical-align:bottom">${blk(10, 10, '#f00')}</td><td style="padding:0;vertical-align:middle">${blk(10, 10, '#00f')}</td><td style="padding:0">${blk(10, 50, 'transparent')}</td></tr></table>`);
    t.assert.deepEqual(px(p, 5, 45), RED);
    t.assert.deepEqual(px(p, 5, 35), WHITE);
    t.assert.deepEqual(px(p, 15, 25), BLUE);
    t.assert.deepEqual(px(p, 15, 5), WHITE);
  });

  test(`table (${m}): collapsed borders are shared`, (t) => {
    if (!HAS) return t.skip('table feature not compiled in');
    const p = R(`<table style="border-collapse:collapse"><tr><td style="padding:0;border:2px solid #f00">${blk(10, 10, 'transparent')}</td><td style="padding:0;border:2px solid #f00">${blk(10, 10, 'transparent')}</td></tr></table>`);
    // outer border 2px, one shared 2px line between the cells: x 0..2, 12..14 (shared), 24..26
    t.assert.deepEqual(px(p, 0, 8), RED);
    t.assert.deepEqual(px(p, 1, 8), RED);
    t.assert.deepEqual(px(p, 5, 8), WHITE);
    t.assert.deepEqual(px(p, 12, 8), RED);
    t.assert.deepEqual(px(p, 13, 8), RED);
    t.assert.deepEqual(px(p, 20, 8), WHITE);
    t.assert.deepEqual(px(p, 24, 8), RED);
    t.assert.deepEqual(px(p, 25, 8), RED);
    t.assert.deepEqual(px(p, 26, 8), WHITE);
  });

  test(`table (${m}): row, row group and column backgrounds show through cells`, (t) => {
    if (!HAS) return t.skip('table feature not compiled in');
    const p = R(`<table style="border-spacing:0"><colgroup><col style="background:#00f"><col></colgroup><tbody style="background:#008000"><tr style="background:#f00"><td style="padding:0">${blk(10, 10, 'transparent')}</td><td style="padding:0;width:10px"></td></tr><tr><td style="padding:0">${blk(10, 10, 'transparent')}</td><td style="padding:0"></td></tr></tbody></table>`);
    t.assert.deepEqual(px(p, 5, 5), RED); // row over column
    t.assert.deepEqual(px(p, 15, 5), RED);
    t.assert.deepEqual(px(p, 5, 15), GREEN); // row group over column
    t.assert.deepEqual(px(p, 15, 15), GREEN);
  });

  test(`table (${m}): width 100% and percentage columns`, (t) => {
    if (!HAS) return t.skip('table feature not compiled in');
    const p = R(`<table style="border-spacing:0;width:100%"><tr><td style="padding:0;width:25%;background:#f00;height:10px"></td><td style="padding:0;background:#00f"></td></tr></table>`);
    t.assert.deepEqual(px(p, 74, 5), RED);
    t.assert.deepEqual(px(p, 76, 5), BLUE);
    t.assert.deepEqual(px(p, 299, 5), BLUE);
  });

  test(`table (${m}): table-layout fixed shares unspecified columns equally`, (t) => {
    if (!HAS) return t.skip('table feature not compiled in');
    const p = R(`<table style="border-spacing:0;table-layout:fixed;width:200px"><tr><td style="padding:0;width:100px;background:#f00;height:10px"></td><td style="padding:0;background:#00f">${blk(150, 5, 'transparent')}</td><td style="padding:0;background:#008000"></td></tr></table>`);
    t.assert.deepEqual(px(p, 99, 5), RED);
    t.assert.deepEqual(px(p, 101, 5), BLUE);
    t.assert.deepEqual(px(p, 149, 5), BLUE);
    t.assert.deepEqual(px(p, 151, 5), GREEN);
    t.assert.deepEqual(px(p, 199, 5), GREEN);
  });

  test(`table (${m}): display:table-cell on divs and anonymous rows`, (t) => {
    if (!HAS) return t.skip('table feature not compiled in');
    const p = R(`<div style="display:table"><div style="display:table-cell;background:#f00">${blk(20, 10, 'transparent')}</div><div style="display:table-cell;background:#00f">${blk(20, 10, 'transparent')}</div></div>`);
    t.assert.deepEqual(px(p, 10, 5), RED);
    t.assert.deepEqual(px(p, 30, 5), BLUE);
    t.assert.deepEqual(px(p, 50, 5), WHITE);
  });

  test(`table (${m}): legacy attributes (bgcolor, cellpadding, cellspacing, width)`, (t) => {
    if (!HAS) return t.skip('table feature not compiled in');
    const p = R(`<table cellspacing="0" cellpadding="3" width="100"><tr><td bgcolor="#ff0000">${blk(4, 4, 'transparent')}</td></tr></table>`);
    t.assert.deepEqual(px(p, 2, 2), RED); // padding is painted by the cell background
    t.assert.deepEqual(px(p, 90, 5), RED);
    t.assert.deepEqual(px(p, 101, 5), WHITE);
  });

  test(`table (${m}): caption sits above the table`, (t) => {
    if (!HAS) return t.skip('table feature not compiled in');
    const p = R(`<table style="border-spacing:0"><caption style="padding:0;height:20px;background:#f00"></caption><tr><td style="padding:0;background:#00f">${blk(40, 10, 'transparent')}</td></tr></table>`);
    t.assert.deepEqual(px(p, 20, 10), RED);
    t.assert.deepEqual(px(p, 20, 25), BLUE);
  });

  test(`table (${m}): tables nest and sit in flex containers`, (t) => {
    if (!HAS) return t.skip('table feature not compiled in');
    const p = R(`<div style="display:flex"><table style="border-spacing:0"><tr><td style="padding:0"><table style="border-spacing:0"><tr><td style="padding:0;background:#f00">${blk(10, 10, 'transparent')}</td></tr></table></td></tr></table><table style="border-spacing:0"><tr><td style="padding:0;background:#00f">${blk(10, 10, 'transparent')}</td></tr></table></div>`);
    t.assert.deepEqual(px(p, 5, 5), RED);
    t.assert.deepEqual(px(p, 15, 5), BLUE);
  });
}

test('table: unclosed td/tr tags are closed implicitly', (t) => {
  if (!HAS) return t.skip('table feature not compiled in');
  const p = render('<style>body{margin:0}table{border-spacing:0}td{padding:0;height:10px;width:10px}</style><table><tr><td style="background:#f00"><td style="background:#00f"><tr><td style="background:#008000"></table>');
  t.assert.deepEqual(px(p, 5, 5), RED);
  t.assert.deepEqual(px(p, 15, 5), BLUE);
  t.assert.deepEqual(px(p, 5, 15), GREEN);
});
