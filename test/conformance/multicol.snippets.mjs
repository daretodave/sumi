// Multi-column layout (feature `multicol`). Standards mode unless noted.
const o = { standards: true };
const B = 'html{background:#fff;color:#111}body{margin:0;font-size:14px;line-height:20px}p{margin:0 0 10px}h2,h3{margin:0 0 8px;line-height:24px}';
const L1 = 'The quick brown fox jumps over the lazy dog while the afternoon light fades across the quiet valley and the river keeps its slow pace toward the sea.';
const L2 = 'Morning markets fill with the smell of bread and coffee, and vendors call out prices in several languages as shoppers weave between the crowded stalls.';
const L3 = 'A short note about layout engines: they measure, break, and place boxes so that text can flow naturally from one column to the next without overlap.';
const L4 = 'Gentle rain tapped on the windows all night, and by dawn the streets were bright, the gutters were singing, and the whole city smelled of wet stone.';
const paras = [L1, L2, L3, L4, L2, L1].map((t) => `<p>${t}</p>`).join('');
const S = (name, html, css = '', extra = {}) => ({ name: 'mc-' + name, width: 480, height: 300, html, css: B + css, opts: o, ...extra });
const cards = Array.from({ length: 7 }, (_, i) => `<div class="card"><h3>Card ${i + 1}</h3><p>${[L3, 'Short card text.', L1, L4, 'Two lines of text sit in this card for variety.', L2, 'Tiny.'][i]}</p></div>`).join('');
const p3 = [L1, L2, L3].map((t) => `<p>${t}</p>`).join("");
const links = Array.from({ length: 12 }, (_, i) => `<li><a href="#">Link number ${i + 1}</a></li>`).join('');
export default [
  S('count3', `<div style="columns:3;padding:10px">${paras}</div>`),
  S('count2-gap', `<div style="column-count:2;column-gap:40px;padding:10px">${paras}</div>`),
  S('rule', `<div style="columns:3;column-gap:30px;column-rule:2px solid #c33;padding:10px">${paras}</div>`),
  S('rule-dashed', `<div style="columns:2;column-gap:36px;column-rule:3px dashed #36c;padding:10px">${paras}</div>`),
  S('width-driven-480', `<div style="column-width:140px;padding:10px">${paras}</div>`),
  S('width-driven-300', `<div style="column-width:140px;padding:10px;width:300px">${paras}</div>`, '', { height: 360 }),
  S('width-driven-200', `<div style="column-width:140px;padding:10px;width:200px">${paras}</div>`, '', { height: 480 }),
  S('count-and-width', `<div style="columns:4 120px;padding:10px;column-gap:20px">${paras}</div>`),
  S('fill-auto', `<div style="columns:3;column-fill:auto;height:140px;padding:10px;background:#f4f4f4">${paras}</div>`),
  S('fill-balance-fixed', `<div style="columns:3;height:200px;padding:10px;background:#f4f4f4">${paras}</div>`),
  S('article-span', `<div style="columns:3;column-gap:24px;padding:10px"><h2 style="column-span:all;font-size:22px;border-bottom:2px solid #333;padding-bottom:6px">Valley Times Report</h2>${paras}</div>`, '', { height: 340 }),
  S('span-middle', `<div style="columns:2;column-gap:24px;padding:10px">${p3}<h2 style="column-span:all;background:#ffe9a8;padding:4px">Interlude</h2>${p3}</div>`, '', { height: 400 }),
  S('masonry-cards', `<div style="columns:3;column-gap:12px;padding:10px">${cards}</div>`, '.card{break-inside:avoid;background:#eef3ff;border:1px solid #99b;border-radius:6px;padding:8px;margin:0 0 12px}.card h3{margin:0 0 4px;font-size:15px}.card p{margin:0}', { height: 340 }),
  S('masonry-shadow', `<div style="columns:2;column-gap:16px;padding:12px">${cards}</div>`, '.card{break-inside:avoid;background:#fff;border:1px solid #ccd;padding:8px;margin:0 0 14px;box-shadow:0 2px 6px rgba(0,0,0,.2)}.card h3{margin:0 0 4px;font-size:15px}.card p{margin:0}', { height: 380 }),
  S('link-list', `<ul style="columns:2;margin:0;padding:10px 10px 10px 30px">${links}</ul>`),
  S('link-list-3-rule', `<div style="columns:3;column-rule:1px solid #999;column-gap:20px;padding:10px"><ul style="margin:0;padding-left:20px">${links}</ul></div>`),
  S('break-before', `<div style="columns:3;padding:10px"><p>${L1}</p><h3 style="break-before:column">Second column</h3><p>${L2}</p><h3 style="break-before:column">Third</h3><p>${L3}</p></div>`),
  S('break-after', `<div style="columns:2;column-gap:20px;padding:10px"><p style="break-after:column">${L1}</p><p>${L2}</p></div>`),
  S('bg-sliced', `<div style="columns:2;column-gap:20px;padding:10px"><div style="background:#d8f0d8;border:2px solid #383;padding:8px">${paras}</div></div>`, '', { height: 340 }),
  S('headings-flow', `<div style="columns:2;column-gap:24px;padding:10px"><h3>Intro</h3><p>${L1}</p><h3>Details</h3><p>${L2}</p><p>${L3}</p><h3>Closing</h3><p>${L4}</p></div>`),
  S('orphans-widows', `<div style="columns:2;column-gap:24px;padding:10px;height:100px;column-fill:auto"><p>${L1} ${L2}</p><p>${L3}</p></div>`, '', { height: 160 }),
  S('padding-border', `<div style="columns:3;column-gap:16px;padding:14px;border:3px solid #555;background:#fafafa;margin:10px">${paras}</div>`),
  S('narrow-container', `<div style="columns:3;column-gap:12px;width:300px;margin:10px;padding:8px;background:#eee">${paras}</div>`, '', { height: 340 }),
  S('single-para', `<div style="columns:3;column-gap:20px;padding:10px"><p>${L1} ${L2} ${L3} ${L4} ${L1} ${L2}</p></div>`),
  S('text-only', `<div style="columns:2;column-gap:20px;padding:10px">${L1} ${L2} ${L3} ${L4}</div>`),
  S('image-block', `<div style="columns:2;column-gap:20px;padding:10px"><p>${L1}</p><div style="height:60px;background:#c9d;break-inside:avoid;margin-bottom:10px"></div><p>${L2}</p><p>${L3}</p></div>`),
  // default (flex column) mode: blocks and text containers
  S('def-count3', `<div style="columns:3;column-gap:20px;padding:10px;font-size:14px;line-height:20px"><div>${L1} ${L2}</div><div>${L3} ${L4}</div></div>`, '', { opts: {} }),
  S('def-rule', `<div style="columns:2;column-gap:30px;column-rule:2px solid #c33;padding:10px;font-size:14px;line-height:20px">${L1} ${L2} ${L3} ${L4}</div>`, '', { opts: {} }),
];
