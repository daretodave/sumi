import { PNG } from 'pngjs';
const mk = (w, h, c) => { const p = new PNG({ width: w, height: h }); for (let i = 0; i < w * h; i++) p.data.set(c, i * 4); return 'data:image/png;base64,' + PNG.sync.write(p).toString('base64'); };
const RED = mk(60, 40, [220, 60, 60, 255]);
const BLUE = mk(80, 80, [60, 90, 220, 255]);
const o = { standards: true };
const B = 'html{background:#fff;color:#000}body{margin:0}';
const S = (name, html, css = '', extra = {}) => ({ name: 'float-' + name, width: 400, height: 220, html, css: B + css, opts: o, ...extra });
const L = 'Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat.';
export default [
  S('img-left', `<p style="margin:8px"><img src="${BLUE}" style="float:left;margin:0 10px 6px 0">${L}</p>`),
  S('img-right', `<p style="margin:8px"><img src="${BLUE}" style="float:right;margin:0 0 6px 10px">${L}</p>`),
  S('box-left', `<div class="f"></div><p>${L}</p>`, '.f{float:left;width:100px;height:60px;background:#48f;margin:8px}p{margin:8px;font-size:14px}'),
  S('both-sides', `<div class="a"></div><div class="b"></div><p>${L} ${L}</p>`, '.a{float:left;width:70px;height:70px;background:#e55;margin:4px}.b{float:right;width:70px;height:50px;background:#5a5;margin:4px}p{margin:8px;font-size:14px}'),
  S('stack-left', '<div class="c"></div><div class="c"></div><div class="c"></div><div class="c"></div>', '.c{float:left;width:80px;height:60px;background:#4a8;margin:5px;border:2px solid #052}'),
  S('drop-below', '<div class="c"></div><div class="c"></div><div class="c"></div>', '.c{float:left;width:170px;height:50px;background:#a6e;margin:4px 0 0 0}'),
  S('cards', '<div class="g"><div class="k">One</div><div class="k">Two</div><div class="k">Three</div></div>', '.g{padding:10px}.k{float:left;width:30%;margin:0 1.5% 0 1.5%;height:80px;background:#fc8;font-weight:700;padding:6px;box-sizing:border-box}'),
  S('clear-both', '<div class="a"></div><div class="b"></div><div class="x">Cleared</div>', '.a{float:left;width:100px;height:60px;background:#e55}.b{float:right;width:100px;height:90px;background:#5a5}.x{clear:both;background:#ddd;padding:4px}'),
  S('clear-left', '<div class="a"></div><div class="b"></div><div class="x">Cleared left</div>', '.a{float:left;width:100px;height:60px;background:#e55}.b{float:right;width:100px;height:90px;background:#5a5}.x{clear:left;background:#ddd;padding:4px}'),
  S('no-clearfix', '<div class="p"><div class="a"></div></div><div class="n">after</div>', '.p{border:3px solid #333;background:#eef}.a{float:left;width:100px;height:60px;background:#e55}.n{background:#ffd;margin-top:6px}'),
  S('overflow-hidden', '<div class="p"><div class="a"></div></div><div class="n">after</div>', '.p{border:3px solid #333;background:#eef;overflow:hidden}.a{float:left;width:100px;height:60px;background:#e55}.n{background:#ffd;margin-top:6px}'),
  S('flow-root', '<div class="p"><div class="a"></div></div><div class="n">after</div>', '.p{border:3px solid #333;background:#eef;display:flow-root}.a{float:left;width:100px;height:60px;background:#e55}.n{background:#ffd;margin-top:6px}'),
  S('clearfix-after', '<div class="p"><div class="a"></div></div><div class="n">after</div>', '.p{border:3px solid #333;background:#eef}.p::after{content:"";display:table;clear:both}.a{float:left;width:100px;height:60px;background:#e55}.n{background:#ffd;margin-top:6px}'),
  S('bfc-beside', `<div class="a"></div><div class="m">${L}</div>`, '.a{float:left;width:100px;height:100px;background:#e55;margin:0 10px 0 0}.m{overflow:hidden;background:#dfd;font-size:14px}'),
  S('bfc-drop', `<div class="a"></div><div class="m">Wide block that cannot fit</div>`, '.a{float:left;width:300px;height:40px;background:#e55}.m{overflow:hidden;background:#dfd;width:200px}'),
  S('shrink-text', '<div class="f">Shrink to fit text</div><div class="f2">Second float with more content to wrap around here</div>', '.f{float:left;background:#9cf;padding:4px;margin:4px}.f2{float:left;background:#fc9;padding:4px;margin:4px;width:120px}'),
  S('span-float', `<p style="margin:8px;font-size:14px"><span style="float:left;font-size:48px;line-height:1;padding-right:6px;font-weight:700">L</span>${L}</p>`),
  S('dropcap', `<p style="margin:8px;font-size:14px"><span style="float:left;font-size:54px;line-height:44px;padding:4px 6px 0 0">T</span>his is a paragraph with a drop cap. ${L}</p>`),
  S('nav-row', '<ul><li>Home</li><li>About</li><li>Blog</li><li class="r">Login</li></ul>', 'ul{list-style:none;margin:0;padding:0;background:#222;overflow:hidden}li{float:left;padding:10px 14px;color:#fff}li.r{float:right;background:#c33}'),
  S('neg-margin', `<div class="a"></div><p>${L}</p>`, '.a{float:left;width:90px;height:60px;background:#e55;margin-right:-20px}p{margin:8px 8px 8px 0;font-size:14px}'),
  S('two-paras', `<div class="a"></div><p>Short one.</p><p>${L}</p>`, '.a{float:left;width:90px;height:100px;background:#e55;margin:0 8px 0 0}p{margin:6px 0;font-size:14px}'),
  S('tall-word', `<div class="a"></div><p>Supercalifragilisticexpialidocious word here and more text after it for wrapping.</p>`, '.a{float:left;width:260px;height:60px;background:#e55}p{margin:0;font-size:16px}'),
  S('center-text', `<div class="a"></div><p>${L}</p>`, '.a{float:left;width:90px;height:90px;background:#e55}p{margin:0;font-size:14px;text-align:center}'),
  S('shape-circle', `<div class="a"></div><p>${L} ${L}</p>`, '.a{float:left;width:120px;height:120px;background:#e55;border-radius:50%;shape-outside:circle(50%);margin:0 6px 6px 0}p{margin:0;font-size:14px}', { height: 240 }),
  S('shape-circle-right', `<div class="a"></div><p>${L} ${L}</p>`, '.a{float:right;width:120px;height:120px;background:#5a5;border-radius:50%;shape-outside:circle(50%);shape-margin:10px}p{margin:0;font-size:14px}', { height: 240 }),
  S('shape-polygon', `<div class="a"></div><p>${L} ${L}</p>`, '.a{float:left;width:120px;height:120px;background:#48f;clip-path:polygon(0 0,100% 0,0 100%);shape-outside:polygon(0 0,100% 0,0 100%);margin-right:8px}p{margin:0;font-size:14px}', { height: 240 }),
  S('shape-inset', `<div class="a"></div><p>${L} ${L}</p>`, '.a{float:left;width:120px;height:100px;background:#fa4;shape-outside:inset(20px 20px 0 0);margin-right:8px}p{margin:0;font-size:14px}'),
  S('inline-block-float', `<div class="p"><div class="a">A</div><div class="b">B</div></div>`, '.p{width:300px;background:#eef;overflow:auto}.a,.b{float:left;width:100px;height:50px;background:#fa4;display:inline-block}.b{background:#4af}'),
  S('float-in-flex-item', `<div class="fx"><div class="it"><div class="a"></div>${L}</div></div>`, '.fx{display:flex}.it{flex:1;font-size:13px;overflow:hidden}.a{float:left;width:60px;height:60px;background:#e55;margin-right:6px}'),
];
