import { test } from 'node:test';
import { PNG } from 'pngjs';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const sumi = require('../index.js');

// Probe: does this build include the `script` feature?
const probe = sumi.layout('<div id=a>x</div><script>document.getElementById("a").textContent="yes"</script>', { width: 100, scripts: true });
const HAS = probe.children?.[0]?.text === 'yes';

const px = (png, x, y) => { const i = (y * png.width + x) * 4; return [png.data[i], png.data[i + 1], png.data[i + 2]]; };
const render = (html, o = {}) => PNG.sync.read(sumi.renderSync(html, { width: 200, height: 100, background: '#ffffff', scripts: true, ...o }));
const near = (a, b, t = 12) => a.every((v, i) => Math.abs(v - b[i]) <= t);
const BOX = (style) => `<div id="b" style="display:block;width:100px;height:50px"></div><script>const b=document.getElementById('b');${style}</script>`;

test('scripts option off: scripts are ignored', (t) => {
  const png = render(BOX("b.style.background='#ff0000'"), { scripts: false });
  t.assert.deepEqual(px(png, 10, 10), [255, 255, 255]);
});

test('scripts run when enabled', (t) => {
  if (!HAS) return t.skip('built without the script feature');
  const png = render(BOX("b.style.background='#ff0000'"));
  t.assert.ok(near(px(png, 10, 10), [255, 0, 0]));
  t.assert.ok(near(px(png, 150, 10), [255, 255, 255]));
});

test('loop builds bars from an array', (t) => {
  if (!HAS) return t.skip('no script feature');
  const png = render(`<div id="c" style="display:flex;gap:10px"></div><script>
    [20,40,60].forEach(h=>{const d=document.createElement('div');d.style.cssText='width:30px;background:#0000ff;height:'+h+'px';document.getElementById('c').appendChild(d);});</script>`);
  t.assert.ok(near(px(png, 10, 15), [0, 0, 255]));
  t.assert.ok(near(px(png, 50, 15), [0, 0, 255]));
  t.assert.ok(near(px(png, 90, 55), [0, 0, 255]));
  t.assert.ok(near(px(png, 10, 50), [255, 255, 255]), 'first bar is only 20px tall');
});

test('classList and querySelector use the stylesheet', (t) => {
  if (!HAS) return t.skip('no script feature');
  const png = render(`<style>.x{background:#00ff00}.on .x{background:#ff00ff}</style>
    <div id="r" style="display:block"><div class="x" style="width:80px;height:40px"></div></div>
    <script>document.querySelector('#r').classList.toggle('on');</script>`);
  t.assert.ok(near(px(png, 10, 10), [255, 0, 255]));
});

test('innerHTML, textContent and DOM navigation', (t) => {
  if (!HAS) return t.skip('no script feature');
  const l = sumi.layout(`<div id="a"></div><script>
    const a=document.getElementById('a');
    a.innerHTML='<b>x</b><i>y</i>';
    a.lastElementChild.textContent='z';
    a.insertAdjacentHTML('beforeend','<u>w</u>');
    console.log(a.outerHTML, a.children.length, a.firstChild.nextSibling.tagName);
  </script>`, { width: 200, scripts: true });
  t.assert.equal(l.scriptLog.console[0].text, '<div id="a"><b>x</b><i>z</i><u>w</u></div> 3 I');
});

test('timers, promises and events run in order on a virtual clock', (t) => {
  if (!HAS) return t.skip('no script feature');
  const l = sumi.layout(`<script>
    const o=[];
    setTimeout(()=>o.push('t100'),100);
    setTimeout(()=>o.push('t0'),0);
    Promise.resolve().then(()=>o.push('p'));
    document.addEventListener('DOMContentLoaded',()=>o.push('dcl'));
    window.addEventListener('load',()=>{o.push('load');console.log(o.join(','));});
    o.push('sync');
  </script>`, { width: 100, scripts: true });
  t.assert.equal(l.scriptLog.console[0].text, 'sync,p,dcl,t0,t100,load');
});

test('a script error is recorded and later scripts still run', (t) => {
  if (!HAS) return t.skip('no script feature');
  const html = `<div id="b" style="display:block;height:40px"></div><script>boom();</script><script>document.getElementById('b').style.background='#ff0000'</script>`;
  const l = sumi.layout(html, { width: 100, scripts: true });
  t.assert.equal(l.scriptLog.errors.length, 1);
  t.assert.match(l.scriptLog.errors[0], /boom/);
  t.assert.ok(near(px(render(html), 5, 5), [255, 0, 0]));
});

test('data scripts, remote scripts and non-JS types are not executed', (t) => {
  if (!HAS) return t.skip('no script feature');
  const l = sumi.layout(`<script type="application/json" id="d">{"a":1}</script><script src="x.js"></script><script type="text/plain">console.log('no')</script>
    <script type="module">console.log(JSON.parse(document.getElementById('d').textContent).a)</script>`, { width: 100, scripts: true });
  t.assert.deepEqual(l.scriptLog.console.map((c) => c.text), ['1']);
});

test('window size and devicePixelRatio come from the render options', (t) => {
  if (!HAS) return t.skip('no script feature');
  const l = sumi.layout('<script>console.log(innerWidth,innerHeight,devicePixelRatio)</script>', { width: 320, height: 200, scale: 2, scripts: true });
  t.assert.equal(l.scriptLog.console[0].text, '320 200 2');
});

test('no network: fetch and XMLHttpRequest are undefined', (t) => {
  if (!HAS) return t.skip('no script feature');
  const l = sumi.layout('<script>console.log(typeof fetch, typeof XMLHttpRequest, typeof require, typeof process)</script>', { width: 100, scripts: true });
  t.assert.equal(l.scriptLog.console[0].text, 'undefined undefined undefined undefined');
});

test('limits: infinite loop, runaway recursion, node bomb, timer storm', (t) => {
  if (!HAS) return t.skip('no script feature');
  const t0 = Date.now();
  const l = sumi.layout(`<div id="ok" style="display:block;height:10px"></div>
    <script>while(true){}</script>
    <script>function f(){return f()+1} f();</script>
    <script>console.log('alive')</script>
    <script>for(let i=0;i<1e6;i++)document.body.appendChild(document.createElement('i'));</script>
    <script>let n=0;setInterval(()=>{n++},1);setTimeout(function r(){setTimeout(r,0)},0);</script>`, { width: 100, scripts: true });
  t.assert.ok(Date.now() - t0 < 15000, 'finishes promptly');
  t.assert.ok(l.scriptLog.errors.length >= 3 && !l.scriptLog.errors.some((e) => e.includes('\n')), 'errors recorded: ' + l.scriptLog.errors.length);
  t.assert.ok(l.scriptLog.console.some((c) => c.text === 'alive'), 'later scripts still run');
});

test('animation options accept scripts', (t) => {
  if (!HAS) return t.skip('no script feature');
  const gif = sumi.renderGifSync(`<div id="b" style="display:block;height:40px"></div><script>document.getElementById('b').style.background='red'</script>`, { width: 40, height: 40, frameCount: 2, scripts: true });
  t.assert.equal(gif.subarray(0, 3).toString(), 'GIF');
});
