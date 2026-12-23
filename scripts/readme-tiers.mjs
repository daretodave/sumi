// Draws the README's tier pictures WITH Sumi: the same HTML is rendered by the slim, full and max builds, and the max
// build then lays the results out side by side.
//   node scripts/readme-tiers.mjs --from <dir>      (<dir> has @davidkit/sumi, @davidkit/sumi-full and @davidkit/sumi-max installed)
// Writes assets/readme/tiers.png, tier-compare.png and tier-animation.gif.
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const fi = process.argv.indexOf('--from');
if (fi < 0) { console.error('usage: node scripts/readme-tiers.mjs --from <dir with the three packages installed>'); process.exit(2); }
const req = createRequire(path.join(path.resolve(process.argv[fi + 1]), 'package.json'));
const T = { slim: req('@davidkit/sumi'), full: req('@davidkit/sumi-full'), max: req('@davidkit/sumi-max') };
const OUT = path.join(root, 'assets', 'readme');
const uri = (buf, type = 'image/png') => `data:${type};base64,${Buffer.from(buf).toString('base64')}`;

const INK = '#14151a', CREAM = '#f5f0e6', RED = '#e8452c', MUTE = '#8a8f9c';

// ---------------------------------------------------------------------------------------------------------------
// 1. The demos: one piece of ordinary HTML + CSS each, rendered unchanged by all three builds.
// ---------------------------------------------------------------------------------------------------------------
const BASE = `html{background:#fff}body{margin:0;padding:16px;font-size:14px;color:${INK}}`;
const LOREM = 'Ink is ground on a stone, a little water at a time, until it is as dark as the page needs. The brush takes only what it can hold. ';
const DEMOS = [
  { key: 'table', title: 'Tables', css: '<table>, colspan, border-collapse', from: 'full',
    html: '<table><thead><tr><th>Item</th><th>Qty</th><th>Price</th></tr></thead><tbody><tr><td>Ink stone</td><td>1</td><td>$48</td></tr><tr><td>Brush, wolf hair</td><td>2</td><td>$30</td></tr><tr><td>Rice paper</td><td>50</td><td>$15</td></tr></tbody><tfoot><tr><td colspan="2">Total</td><td>$93</td></tr></tfoot></table>',
    style: `table{border-collapse:collapse;width:100%}th,td{border:1px solid #d6d0c4;padding:7px 12px;text-align:left}th{background:${INK};color:#fff}tfoot td{font-weight:700;background:${CREAM}}` },
  { key: 'float', title: 'Floats', css: 'float: left, text wraps around it', from: 'full',
    html: `<div class="pic"></div><p>${LOREM}${LOREM}${LOREM}</p>`,
    style: `.pic{float:left;width:108px;height:108px;margin:2px 14px 6px 0;border-radius:14px;background:linear-gradient(135deg,${RED},#ff9a5a)}p{margin:0;line-height:1.45}` },
  { key: 'multicol', title: 'Multi-column', css: 'columns: 3, column-rule', from: 'full',
    html: `<div class="cols">${LOREM}${LOREM}${LOREM}${LOREM}</div>`,
    style: `.cols{columns:3;column-gap:20px;column-rule:1px solid #d6d0c4;line-height:1.45;font-size:13px}` },
  { key: 'forms', title: 'Form controls', css: '<input>, <select>, checkbox, range', from: 'full',
    html: '<div class="f"><label>Name <input type="text" value="Sumi"></label><label>Tier <select><option>slim</option><option selected>full</option><option>max</option></select></label><label class="row"><input type="checkbox" checked> Send me release notes</label><label>Ink <input type="range" min="0" max="100" value="70"></label><button>Save</button></div>',
    style: `.f{display:grid;gap:9px;justify-items:start}label{display:flex;gap:8px;align-items:center}` },
  { key: 'script', title: 'JavaScript', css: 'inline <script> builds the chart', from: 'max', opts: { scripts: true },
    html: `<div id="c" class="chart"></div><script>const data=[18,34,26,52,41,66,58,80];const c=document.getElementById('c');const top=Math.max(...data);for(const v of data){const b=document.createElement('div');b.className='bar';b.style.height=Math.round(v/top*150)+'px';b.textContent=v;c.appendChild(b)}</script>`,
    style: `.chart{display:flex;align-items:flex-end;gap:10px;height:170px;padding-top:8px;border-bottom:2px solid ${INK}}.bar{flex:1;display:flex;justify-content:center;background:linear-gradient(180deg,${RED},#ff9a5a);color:#fff;font-size:12px;font-weight:700;border-radius:6px 6px 0 0;padding-top:4px}` },
  { key: 'emoji', title: 'Emoji and system fonts', css: 'color glyphs, font-family: Georgia', from: 'max',
    html: '<p class="e">Ship it 🚀 🎉 ❤️ 👋 🌍</p><p class="g">Set in Georgia, a font this machine has.</p>',
    style: `.e{font-size:30px;margin:6px 0 14px}.g{font-family:Georgia,serif;font-size:22px;font-style:italic;margin:0}` },
];
const CW = 420, CH = 232; // each demo render, in CSS px (drawn at 2x)
const shot = (tier, d) => T[tier].renderSync(d.html, { width: CW, height: CH, scale: 2, css: BASE + d.style, standards: true, ...(d.opts ?? {}) });
const has = (tier, d) => tier === 'max' || (tier === 'full' && d.from === 'full') || (tier === d.from);

// ---------------------------------------------------------------------------------------------------------------
// 2. tier-compare.png: rows of demos, one column per build.
// ---------------------------------------------------------------------------------------------------------------
{
  const cell = (tier, d) => {
    const ok = has(tier, d);
    return `<div class="cell ${ok ? 'ok' : 'no'}"><img src="${uri(shot(tier, d))}" width="${CW}" height="${CH}"><div class="chip">${ok ? 'supported' : 'not in ' + tier}</div></div>`;
  };
  const rows = DEMOS.map((d) => `<div class="lab"><div class="lt">${d.title}</div><div class="lc">${d.css.replace(/</g, '&lt;')}</div><div class="lf">from ${d.from}</div></div>${cell('slim', d)}${cell('full', d)}${cell('max', d)}`).join('');
  const html = `<div class="page"><div class="hd"><div class="t">Same HTML, three builds</div><div class="s">Every picture in a row is the same markup, rendered by a different Sumi build. Nothing was edited between them.</div></div>
  <div class="grid"><div></div><div class="col">slim<small>@davidkit/sumi</small></div><div class="col">full<small>@davidkit/sumi-full</small></div><div class="col">max<small>@davidkit/sumi-max</small></div>${rows}</div></div>`;
  const css = `.page{background:${INK};padding:44px 44px 48px;color:#fff}
  .hd{margin-bottom:26px}.t{font-size:44px;font-weight:700;letter-spacing:-1.5px}.s{font-size:19px;color:${MUTE};margin-top:8px}
  .grid{display:grid;grid-template-columns:230px ${CW}px ${CW}px ${CW}px;gap:18px;align-items:center}
  .col{font-size:26px;font-weight:700;text-align:center;align-items:center}.col small{font-size:14px;font-weight:400;color:${MUTE};margin-top:2px}
  .lt{font-size:23px;font-weight:700;line-height:1.15}.lc{font-size:14.5px;color:${MUTE};margin-top:7px;line-height:1.35}.lf{font-size:12px;font-weight:700;letter-spacing:.14em;text-transform:uppercase;color:${RED};margin-top:10px}
  .cell{position:relative;border-radius:14px;overflow:hidden;background:#fff}
  .cell.no{opacity:.7}
  .chip{position:absolute;right:10px;bottom:10px;font-size:12px;font-weight:700;padding:4px 10px;border-radius:999px;color:#fff;background:#1f9d63}
  .cell.no .chip{background:#6b7184}`;
  const png = T.max.renderSync(html, { width: 44 * 2 + 230 + CW * 3 + 18 * 3, css, scale: 1 });
  fs.writeFileSync(path.join(OUT, 'tier-compare.png'), png);
  console.log('tier-compare.png', (png.length / 1024).toFixed(0) + ' KB');
}

// ---------------------------------------------------------------------------------------------------------------
// 3. tiers.png: the three sizes at a glance.
// ---------------------------------------------------------------------------------------------------------------
{
  const card = (name, pkg, size, lead, items, accent) => `<div class="card" style="border-top:6px solid ${accent}"><div class="n">${name}</div><div class="p">${pkg}</div><div class="z"><b>${size}</b> download per platform</div><div class="l">${lead}</div>${items.map((x) => `<div class="i"><div class="d" style="background:${accent}"></div><div>${x}</div></div>`).join('')}</div>`;
  const html = `<div class="page"><div class="t">One API, three sizes</div><div class="s">Pick the smallest build that draws your page. Switching is a one-word change to the import.</div><div class="row">
  ${card('slim', '@davidkit/sumi', '3.1 MB', 'The default. Cards, social images, most static pages.', ['Flexbox and CSS grid', 'Gradients, filters, masks, clip-path', '2D and 3D transforms', 'Inline SVG', 'calc(), media and container queries', 'Browser-style flow with standards: true'], '#34d399')}
  ${card('full', '@davidkit/sumi-full', '3.7 MB', 'Everything in slim, plus document layout.', ['Floats with text wrapping', 'Tables', 'Multi-column layout', 'CSS animations, sampled per frame', 'Form controls', 'WOFF2 fonts, justified text, CSS nesting'], '#ff9a5a')}
  ${card('max', '@davidkit/sumi-max', '6.5 MB', 'Everything in full, plus the heavy parts.', ['Inline &lt;script&gt; with a small DOM', 'Color emoji', 'System fonts', 'No network, hard limits on scripts'], RED)}
  </div></div>`;
  const css = `.page{background:${INK};padding:48px;color:#fff}.t{font-size:48px;font-weight:700;letter-spacing:-1.5px}.s{font-size:20px;color:${MUTE};margin:8px 0 30px}
  .row{display:grid;grid-template-columns:1fr 1fr 1fr;gap:22px;align-items:stretch}
  .card{background:#1d1f27;border-radius:18px;padding:26px 26px 28px}
  .n{font-size:40px;font-weight:700;letter-spacing:-1px}.p{font-size:16px;color:${MUTE};margin-top:2px}
  .z{font-size:15px;color:${MUTE};margin:16px 0 4px}.z b{color:#fff;font-size:24px}
  .l{font-size:17px;line-height:1.35;margin:12px 0 16px;color:#e8e6df}
  .i{display:flex;flex-direction:row;gap:11px;align-items:center;font-size:16px;margin-top:9px;color:#d9d7d0}.d{width:8px;height:8px;border-radius:4px;flex:none}`;
  const png = T.max.renderSync(html, { width: 1400, css });
  fs.writeFileSync(path.join(OUT, 'tiers.png'), png);
  console.log('tiers.png', (png.length / 1024).toFixed(0) + ' KB');
}

// ---------------------------------------------------------------------------------------------------------------
// 4. tier-animation.gif: one stylesheet with @keyframes. slim draws the base styles; full samples the animation.
// ---------------------------------------------------------------------------------------------------------------
{
  const html = `<div class="stage"><div class="ring"></div><div class="dots"><i></i><i></i><i></i></div><div class="bar"><b></b></div></div>`;
  const css = `html{background:#fff}body{margin:0}
  .stage{display:flex;align-items:center;justify-content:center;gap:34px;height:200px}
  .ring{width:64px;height:64px;border-radius:50%;border:8px solid ${CREAM};border-top-color:${RED};animation:spin 2s linear infinite}
  @keyframes spin{to{transform:rotate(360deg)}}
  .dots{display:flex;gap:10px}.dots i{width:16px;height:16px;border-radius:50%;background:${INK};animation:hop 1s ease-in-out infinite}
  .dots i:nth-child(2){animation-delay:-.33s}.dots i:nth-child(3){animation-delay:-.66s}
  @keyframes hop{0%,100%{transform:translateY(0);opacity:.35}50%{transform:translateY(-22px);opacity:1}}
  .bar{width:130px;height:14px;border-radius:7px;background:${CREAM};overflow:hidden}
  .bar b{display:block;width:100%;height:100%;border-radius:7px;background:linear-gradient(90deg,${RED},#ff9a5a);transform-origin:left;animation:fill 2s ease-in-out infinite}
  @keyframes fill{0%{transform:scaleX(.05)}60%,100%{transform:scaleX(1)}}`;
  const W = 360, H = 200, FPS = 15, N = 30; // 2 s loop
  const slim = uri(T.slim.renderSync(html, { width: W, height: H, css, standards: true }));
  const frames = [];
  for (let i = 0; i < N; i++) {
    const full = uri(T.full.renderSync(html, { width: W, height: H, css, standards: true, time: i / FPS }));
    frames.push(`<div class="page"><div class="col"><div class="h">slim<small>ignores @keyframes</small></div><img src="${slim}" width="${W}" height="${H}"></div><div class="col"><div class="h">full<small>samples it every frame</small></div><img src="${full}" width="${W}" height="${H}"></div><style>
    .page{display:flex;flex-direction:row;gap:20px;padding:20px;background:${INK};height:100%;box-sizing:border-box}.col{gap:10px}
    .h{color:#fff;font-size:22px;font-weight:700;flex-direction:row;align-items:baseline;gap:10px}.h small{font-size:14px;font-weight:400;color:${MUTE}}
    img{border-radius:12px}</style></div>`);
  }
  const gif = T.max.renderGifSync('', { width: W * 2 + 60, height: H + 82, frames, fps: FPS, background: INK });
  fs.writeFileSync(path.join(OUT, 'tier-animation.gif'), gif);
  console.log('tier-animation.gif', (gif.length / 1024).toFixed(0) + ' KB', N + ' frames');
}
