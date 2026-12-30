import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const sumi = require('../index.js');

const px = (html, css, x, y, w = 100, h = 100, background = '#fff') => {
  const p = PNG.sync.read(sumi.renderSync(html, { width: w, height: h, css, ...(background ? { background } : {}) }));
  const i = (y * p.width + x) * 4;
  return [p.data[i], p.data[i + 1], p.data[i + 2]];
};
const is = (t, got, want) => t.assert.deepEqual(got, want);
const RED = [255, 0, 0], WHITE = [255, 255, 255], BLUE = [0, 0, 255];
const box = 'display:block;width:40px;height:40px;';

test('::before decorative box renders', (t) => {
  const css = `.a{display:block}.a::before{content:"";${box}background:red}`;
  is(t, px('<div class="a"></div>', css, 10, 10), RED);
  is(t, px('<div class="a"></div>', css, 60, 10), WHITE);
});

test('::after comes after the content; content:none generates nothing', (t) => {
  const css = `.a{display:flex}.a::after{content:"";${box}background:red}.a::before{content:none;${box}background:blue}`;
  is(t, px('<div class="a"></div>', css, 10, 10), RED);
});

test('legacy single-colon pseudo-elements', (t) => {
  is(t, px('<div class="a"></div>', `.a{display:block}.a:before{content:"";${box}background:red}`, 10, 10), RED);
});

test('counters drive content width', (t) => {
  const L = sumi.layout('<div class="a"><p>x</p><p>y</p></div>', { width: 200, height: 100, css: '.a{display:block;counter-reset:c}p{display:block;margin:0;counter-increment:c}p::before{content:counter(c) "."}' });
  const texts = JSON.stringify(L);
  t.assert.ok(texts.includes('1.x') && texts.includes('2.y'), texts);
});

test('attribute operators', (t) => {
  const mk = (sel) => px('<div class="a" data-k="Hello World" lang="en-US"></div>', `.a{display:block;${box}background:blue}${sel}{background:red}`, 10, 10);
  for (const [sel, hit] of [
    ['[data-k^=Hello]', true], ['[data-k$=World]', true], ['[data-k*="o W"]', true], ['[data-k~=World]', true],
    ['[data-k~=Wor]', false], ['[lang|=en]', true], ['[data-k="hello world" i]', true], ['[data-k="hello world"]', false], ['[data-k="hello world" s]', false],
  ]) is(t, mk(sel), hit ? RED : BLUE);
});

test('structural and logical pseudo-classes', (t) => {
  const html = '<div class="r"><b>1</b><b>2</b><b>3</b><b>4</b></div>';
  const base = '.r{display:flex}b{display:block;width:20px;height:20px;background:blue}';
  const at = (sel, n) => px(html, `${base}${sel}{background:red}`, n * 20 + 5, 17, 100, 30);
  is(t, at('b:nth-child(2n)', 1), RED);
  is(t, at('b:nth-child(2n)', 0), BLUE);
  is(t, at('b:nth-last-child(1)', 3), RED);
  is(t, at('b:not(:first-child):not(:last-child)', 0), BLUE);
  is(t, at('b:not(:first-child):not(:last-child)', 2), RED);
  is(t, at(':is(b:first-of-type, b:last-of-type)', 3), RED);
  is(t, at('b:nth-child(-n+2)', 2), BLUE);
  is(t, at('b:nth-child(even of b)', 3), RED);
  is(t, at('.r:has(> b)', 0), BLUE); // .r itself is red but b backgrounds cover it
  is(t, px('<div class="r"></div>', '.r{display:block;width:40px;height:40px;background:blue}.r:empty{background:red}', 10, 10), RED);
});

test('user-state pseudo-classes never match, :not() of them always does', (t) => {
  const css = (s) => `.a{display:block;${box}background:blue}${s}{background:red}`;
  is(t, px('<div class="a"></div>', css('.a:hover'), 10, 10), BLUE);
  is(t, px('<div class="a"></div>', css('.a:not(:hover)'), 10, 10), RED);
});

test('specificity of :is/:where/:not', (t) => {
  const css = `.a{display:block;${box}background:blue}`;
  is(t, px('<div class="a" id="i"></div>', `${css}:where(#i){background:red}.a{background:blue}`, 10, 10), BLUE);
  is(t, px('<div class="a" id="i"></div>', `${css}:is(#i,.z){background:red}.a{background:blue}`, 10, 10), RED);
});

test('form pseudo-classes', (t) => {
  const css = 'input{appearance:none;display:block;width:40px;height:40px;border:0;padding:0;background:blue}input:checked{background:red}';
  is(t, px('<input type="checkbox" checked>', css, 10, 10), RED);
  is(t, px('<input type="checkbox">', css, 10, 10), BLUE);
});

test('html background paints the canvas', (t) => {
  is(t, px('<html><body><div>hi</div></body></html>', 'html{background:#ff0000}', 90, 90, 100, 100, null), RED);
});
