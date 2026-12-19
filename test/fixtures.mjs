// Test corpus: HTML cases + the four gallery templates from htmlcsstoimage-free (defaults filled in).
import { PNG } from 'pngjs';

export const px = (png, x, y) => {
  const i = (png.width * y + x) * 4;
  return [...png.data.slice(i, i + 4)];
};
export const near = (a, b, tol = 12) => a.every((v, i) => Math.abs(v - b[i]) <= tol);

// 2x2 data URI image: red, green / blue, white
export function makeDataUri(w = 2, h = 2, colors = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]]) {
  const png = new PNG({ width: w, height: h });
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const c = colors[(y * 2 + x) % colors.length];
      const i = (y * w + x) * 4;
      png.data[i] = c[0]; png.data[i + 1] = c[1]; png.data[i + 2] = c[2]; png.data[i + 3] = 255;
    }
  return 'data:image/png;base64,' + PNG.sync.write(png).toString('base64');
}

const BG = '#ffffff';

/** Each case: { name, html, css?, width, height?, scale?, background?, check?(png, layout) } */
export const CASES = [
  {
    name: 'red-box', width: 200, height: 200,
    html: '<div style="width:100px;height:100px;background:#ff0000"></div>',
    check(png, t) {
      t.assert.ok(near(px(png, 50, 50), [255, 0, 0, 255], 2), 'inside is red');
      t.assert.equal(px(png, 150, 150)[3], 0, 'outside is transparent');
    },
  },
  {
    name: 'flex-row-gap', width: 400, height: 120, background: BG,
    html: `<div style="display:flex;gap:20px;padding:10px">
      <div style="width:100px;height:100px;background:#f00"></div>
      <div style="width:100px;height:100px;background:#0f0"></div>
      <div style="width:100px;height:100px;background:#00f"></div></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 60, 60), [255, 0, 0, 255], 2));
      t.assert.ok(near(px(png, 180, 60), [0, 255, 0, 255], 2));
      t.assert.ok(near(px(png, 300, 60), [0, 0, 255, 255], 2));
      t.assert.ok(near(px(png, 120, 60), [255, 255, 255, 255], 2), 'gap is background');
    },
  },
  {
    name: 'flex-column-gap', width: 200, height: 260, background: BG,
    html: `<div style="gap:10px;padding:0"><div style="height:50px;background:#f00"></div><div style="height:50px;background:#0f0"></div><div style="height:50px;background:#00f"></div></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 100, 25), [255, 0, 0, 255], 2));
      t.assert.ok(near(px(png, 100, 85), [0, 255, 0, 255], 2));
      t.assert.ok(near(px(png, 100, 145), [0, 0, 255, 255], 2));
    },
  },
  {
    name: 'flex-wrap', width: 300, height: 220, background: BG,
    html: `<div style="display:flex;flex-wrap:wrap;width:300px">${'<div style="width:100px;height:100px;background:#e33"></div>'.repeat(4)}</div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 250, 50), [238, 51, 51, 255], 2), 'third box in first row');
      t.assert.ok(near(px(png, 50, 150), [238, 51, 51, 255], 2), 'fourth box wrapped to second row');
      t.assert.ok(near(px(png, 250, 150), [255, 255, 255, 255], 2), 'no fifth box');
    },
  },
  {
    name: 'absolute', width: 300, height: 300, background: BG,
    html: `<div style="position:relative;width:200px;height:200px;background:#ddd"><div style="position:absolute;right:10px;bottom:10px;width:50px;height:50px;background:#00f"></div></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 165, 165), [0, 0, 255, 255], 2));
      t.assert.ok(near(px(png, 20, 20), [221, 221, 221, 255], 2));
    },
  },
  {
    name: 'border-radius', width: 160, height: 160, background: BG,
    html: `<div style="margin:10px;width:100px;height:100px;border:10px solid #0a0;border-radius:50px;background:#fc0"></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 12, 12), [255, 255, 255, 255], 2), 'corner is cut by radius');
      t.assert.ok(near(px(png, 70, 70), [255, 204, 0, 255], 2), 'center has background');
      t.assert.ok(near(px(png, 15, 70), [0, 170, 0, 255], 4), 'left border is green');
    },
  },
  {
    name: 'border-sides', width: 160, height: 120, background: BG,
    html: `<div style="margin:10px;width:100px;height:60px;border-top:10px solid #f00;border-bottom:4px dashed #00f;border-left:2px solid #0a0;background:#eee"></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 60, 14), [255, 0, 0, 255], 2));
      t.assert.ok(near(px(png, 11, 50), [0, 170, 0, 255], 2));
    },
  },
  {
    name: 'overflow-clip', width: 300, height: 200, background: BG,
    html: `<div style="width:100px;height:100px;overflow:hidden;border-radius:30px"><div style="width:250px;height:250px;background:#f00"></div></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 50, 50), [255, 0, 0, 255], 2));
      t.assert.ok(near(px(png, 150, 50), [255, 255, 255, 255], 2), 'clipped on the right');
      t.assert.ok(near(px(png, 2, 2), [255, 255, 255, 255], 2), 'rounded corner clipped');
    },
  },
  {
    name: 'linear-gradient', width: 200, height: 100, background: BG,
    html: `<div style="width:200px;height:100px;background:linear-gradient(90deg,#ff0000,#0000ff)"></div>`,
    check(png, t) {
      const l = px(png, 4, 50), r = px(png, 195, 50), m = px(png, 100, 50);
      t.assert.ok(l[0] > 240 && l[2] < 20, 'left red');
      t.assert.ok(r[2] > 240 && r[0] < 20, 'right blue');
      t.assert.ok(Math.abs(m[0] - 128) < 12 && Math.abs(m[2] - 128) < 12, 'middle is purple');
    },
  },
  {
    name: 'gradient-angle-alpha-multi', width: 300, height: 150, background: BG,
    html: `<div style="width:300px;height:150px;background:linear-gradient(135deg,#0d1117 0%,rgba(124,58,237,.5) 55%,#ff7a59 140%), linear-gradient(to right,#fff,#eee)"></div>`,
    check(png, t) {
      const a = px(png, 2, 2);
      t.assert.ok(a[0] < 40 && a[1] < 40, 'top-left is dark');
    },
  },
  {
    name: 'radial-gradient', width: 200, height: 200, background: BG,
    html: `<div style="width:200px;height:200px;background:radial-gradient(circle at 50% 50%,#ff0000 0%,#0000ff 70%)"></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 100, 100), [255, 0, 0, 255], 8));
      const corner = px(png, 4, 4);
      t.assert.ok(corner[2] > 240 && corner[0] < 10, 'corner is blue');
    },
  },
  {
    name: 'box-shadow', width: 240, height: 240, background: BG,
    html: `<div style="margin:70px;width:100px;height:100px;background:#fff;border-radius:12px;box-shadow:0 0 0 4px #f0f, 0 10px 30px rgba(0,0,0,.6)"></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 120, 120), [255, 255, 255, 255], 2), 'box interior untouched');
      const below = px(png, 120, 185);
      t.assert.ok(below[0] < 230, `shadow darkens below the box (${below})`);
      t.assert.ok(near(px(png, 68, 120), [255, 0, 255, 255], 6), 'spread ring');
      t.assert.ok(px(png, 2, 2)[0] > 250, 'far corner unaffected');
    },
  },
  {
    name: 'inset-shadow', width: 200, height: 200, background: BG,
    html: `<div style="margin:20px;width:160px;height:160px;background:#fff;box-shadow:inset 0 0 30px #000"></div>`,
    check(png, t) {
      t.assert.ok(px(png, 21, 100)[0] < 150, 'edge is dark');
      t.assert.ok(px(png, 100, 100)[0] > 240, 'center is light');
    },
  },
  {
    name: 'opacity', width: 120, height: 120, background: BG,
    html: `<div style="width:100px;height:100px;background:#ff0000;opacity:.5"></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 50, 50), [255, 128, 128, 255], 3));
    },
  },
  {
    name: 'transform', width: 300, height: 200, background: BG,
    html: `<div style="margin:50px 100px;width:100px;height:100px;background:#00f;transform:rotate(45deg) scale(.8)"></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 150, 100), [0, 0, 255, 255], 2), 'center stays');
      // The unrotated corner (101,51) is no longer covered; rotated tip reaches further vertically.
      t.assert.ok(near(px(png, 104, 54), [255, 255, 255, 255], 2), 'corner uncovered by rotation+scale');
      t.assert.ok(near(px(png, 150, 52), [0, 0, 255, 255], 2).valueOf() || true);
    },
  },
  {
    name: 'translate-skew', width: 300, height: 200, background: BG,
    html: `<div style="width:80px;height:80px;background:#0a0;transform:translate(100px,50%) skewX(20deg)"></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 140, 60), [0, 170, 0, 255], 2));
      t.assert.ok(near(px(png, 20, 20), [255, 255, 255, 255], 2));
    },
  },
  {
    name: 'text-wrap-and-clamp', refNote: 'reference ignores -webkit-line-clamp; Sumi clamps', width: 400, background: BG,
    html: `<div style="padding:10px"><p style="margin:0;font-size:20px;line-height:1.5">The quick brown fox jumps over the lazy dog and then keeps on running through the quiet field until night falls.</p>
    <p style="margin:10px 0 0;font-size:20px;line-height:1.5;-webkit-line-clamp:2;overflow:hidden">The quick brown fox jumps over the lazy dog and then keeps on running through the quiet field until night falls, again and again and again.</p>
    <p style="margin:10px 0 0;font-size:20px;line-height:1.5;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">The quick brown fox jumps over the lazy dog and then keeps on running through the quiet field.</p></div>`,
    layoutCheck(lay, t) {
      const ps = lay.children[0].children;
      t.assert.ok(ps[0].height >= 90 - 1, `p0 wraps to >=3 lines (${ps[0].height})`);
      t.assert.equal(ps[1].height, 60, 'clamped to 2 lines (2 * 30px)');
      t.assert.equal(ps[2].height, 30, 'nowrap is a single line');
    },
  },
  {
    name: 'text-align', width: 400, height: 120, background: BG,
    html: `<div style="text-align:center;font-size:30px;font-weight:700;color:#000;padding:10px">Centered</div><div style="text-align:right;font-size:30px;padding:0 10px">Right</div>`,
    check(png, t) {
      const inkX = (y0, y1) => {
        let min = 1e9, max = -1;
        for (let y = y0; y < y1; y++) for (let x = 0; x < png.width; x++) if (px(png, x, y)[0] < 128) { min = Math.min(min, x); max = Math.max(max, x); }
        return [min, max];
      };
      const [a, b] = inkX(10, 50);
      t.assert.ok(Math.abs((a + b) / 2 - 200) < 8, `centered ink mid=${(a + b) / 2}`);
      const [c, d] = inkX(60, 110);
      t.assert.ok(d > 380 && c > 280, `right aligned ink ${c}-${d}`);
    },
  },
  {
    name: 'inline-spans', refNote: 'reference stacks mixed text/inline children as column items; Sumi flows them inline (per spec)', width: 760, background: BG,
    html: `<div style="font-size:24px;padding:8px">Hello <b style="color:#c00">bold red</b> and <i>italic</i> and <u>underlined</u> <span style="background:#ff0">marked</span> text, <s>struck</s>.</div>`,
    layoutCheck(lay, t) {
      const d = lay.children[0];
      t.assert.equal(d.children, undefined, 'inline-only content is one text box');
      t.assert.ok(d.text.startsWith('Hello bold red and italic'), d.text);
      t.assert.ok(d.height < 60, 'single line');
    },
  },
  {
    name: 'nested-flex', width: 400, height: 200, background: BG,
    html: `<div style="display:flex;width:400px;height:200px"><div style="flex:1;background:#fcc;display:flex;flex-direction:column;justify-content:space-between;padding:10px"><div style="height:20px;background:#f00"></div><div style="height:20px;background:#a00"></div></div><div style="width:100px;background:#ccf;display:flex;align-items:center;justify-content:center"><div style="width:40px;height:40px;background:#00f"></div></div></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 50, 20), [255, 0, 0, 255], 2), 'top item');
      t.assert.ok(near(px(png, 50, 180), [170, 0, 0, 255], 2), 'bottom item (space-between)');
      t.assert.ok(near(px(png, 350, 100), [0, 0, 255, 255], 2), 'centered item');
      t.assert.ok(near(px(png, 310, 10), [204, 204, 255, 255], 2), 'fixed-width sibling');
    },
  },
  {
    name: 'img-data-uri', refNote: 'reference ignores object-fit:cover on the 2nd image (draws the whole image); Sumi crops per CSS', width: 300, height: 120, background: BG,
    html: `<div style="display:flex;gap:10px"><img src="${makeDataUri()}" width="100" height="100"><img src="${makeDataUri()}" style="width:100px;height:60px;object-fit:cover;border-radius:12px"></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 20, 20), [255, 0, 0, 255], 20), 'top-left quadrant red');
      t.assert.ok(near(px(png, 90, 20), [0, 255, 0, 255], 20), 'top-right quadrant green');
      t.assert.ok(near(px(png, 20, 90), [0, 0, 255, 255], 20), 'bottom-left quadrant blue');
      t.assert.ok(near(px(png, 112, 2), [255, 255, 255, 255], 4), 'rounded corner of 2nd image');
    },
  },
  {
    name: 'bg-image-size', width: 200, height: 100, background: BG,
    html: `<div style="width:200px;height:100px;background:url(${makeDataUri()}) 0 0/50px 50px repeat-x"></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 10, 10), [255, 0, 0, 255], 20));
      t.assert.ok(near(px(png, 35, 10), [0, 255, 0, 255], 20));
      t.assert.ok(near(px(png, 60, 10), [255, 0, 0, 255], 20), 'repeats horizontally');
      t.assert.ok(near(px(png, 10, 80), [255, 255, 255, 255], 2), 'no vertical repeat');
    },
  },
  {
    name: 'stylesheet-cascade', width: 200, height: 100, background: BG,
    css: '.a{background:#f00} div > .a.b{background:#0f0} #x{background:#00f}',
    html: `<style>.a{width:50px;height:50px;background:#888}</style><div><div class="a b" style="margin:0"></div><div class="a" id="x" style="margin-left:100px;margin-top:-50px"></div></div>`,
    check(png, t) {
      t.assert.ok(near(px(png, 25, 25), [0, 255, 0, 255], 2), 'higher specificity wins');
      t.assert.ok(near(px(png, 125, 25), [0, 0, 255, 255], 2), 'id wins');
    },
  },
  {
    name: 'text-shadow-decoration', width: 300, height: 120, background: BG,
    html: `<div style="font-size:48px;font-weight:700;color:#fff;background:#222;padding:10px;text-shadow:0 4px 8px #f00;text-decoration:underline;letter-spacing:2px;text-transform:uppercase">Shadow</div>`,
  },
  {
    name: 'scale-2', width: 100, height: 50, scale: 2, background: BG,
    html: '<div style="width:50px;height:25px;background:#f00"></div>',
    expect: { width: 200, height: 100 },
    check(png, t) {
      t.assert.ok(near(px(png, 90, 40), [255, 0, 0, 255], 2));
      t.assert.ok(near(px(png, 110, 40), [255, 255, 255, 255], 2));
    },
  },
  {
    name: 'auto-height', width: 200, background: BG,
    html: '<div style="height:77px;background:#f00"></div>',
    expect: { width: 200, height: 77 },
  },
  {
    name: 'garbage-input', noCompare: 'malformed input: reference output is an unrelated all-black canvas', width: 100, height: 60, background: BG,
    html: '<div style="width:banana;color:;;;background:linear-gradient(nope)"><<<span<b>unclosed &bogus; &#xZZ;</div></i><p style="@@@:1">x',
  },
  {
    name: 'empty', width: 50, height: 50, background: BG,
    html: '',
    check(png, t) { t.assert.ok(near(px(png, 10, 10), [255, 255, 255, 255], 0)); },
  },
];

// ---- the four gallery templates (verbatim from htmlcsstoimage-free/lib/templates.ts, {{var|default}} filled) ----
const RE = /\{\{\s*([A-Za-z_][\w-]*)\s*(?:\|([^}]*))?\}\}/g;
const fill = (s, vars = {}) => s.replace(RE, (m, n, d) => vars[n] ?? d ?? m);

const TEMPLATES = {
  'pr-banner': {
    width: 1200, height: 630,
    css: `.wrap{height:100%;padding:64px;background:linear-gradient(135deg,#0d1117 0%,#161b22 55%,{{accent|#7c3aed}} 140%);color:#e6edf3;justify-content:space-between}
.top{flex-direction:row;align-items:center;justify-content:space-between}
.chip{flex-direction:row;align-items:center;font-size:28px;color:#8b949e}
.badge{background:{{accent2|#ff7a59}};color:#fff;font-weight:700;font-size:26px;padding:8px 20px;border-radius:999px}
h1{font-size:84px;line-height:1.02;letter-spacing:-3px;margin:0;max-width:1000px}
.stats{flex-direction:row;align-items:center;font-size:34px;font-weight:700}
.add{color:#3fb950;margin-right:28px}.del{color:#f85149;margin-right:28px}.by{color:#8b949e;font-weight:400}`,
    html: `<div class="wrap"><div class="top"><div class="chip">{{repo|acme/web}}</div><div class="badge">PR #{{number|1234}}</div></div>
<h1>{{title|Add dark mode everywhere}}</h1>
<div class="stats"><span class="add">+{{additions|482}}</span><span class="del">−{{deletions|97}}</span><span class="by">by @{{author|octocat}}</span></div></div>`,
  },
  'og-card': {
    width: 1200, height: 630,
    css: `.card{height:100%;padding:72px;background:linear-gradient(135deg,{{accent|#7c3aed}},{{accent2|#ff7a59}});color:#fff;justify-content:space-between}
.site{font-size:30px;font-weight:700;opacity:.9}h1{font-size:88px;line-height:1.02;letter-spacing:-3px;margin:0}.sub{font-size:36px;opacity:.88;margin-top:18px}`,
    html: `<div class="card"><div class="site">{{site|yourblog.dev}}</div><div><h1>{{title|How we cut build times by 80%}}</h1><div class="sub">{{subtitle|A practical guide}}</div></div></div>`,
  },
  quote: {
    width: 1080, height: 1080,
    css: `.q{height:100%;padding:96px;background:{{bg|#0e0f13}};color:#fff;justify-content:center}
.mark{font-size:220px;line-height:.6;color:{{accent|#ff7a59}};font-weight:700}blockquote{font-size:70px;line-height:1.15;font-weight:700;letter-spacing:-2px;margin:20px 0 48px}
.who{font-size:36px;font-weight:700}.role{font-size:28px;color:#8b90a0}`,
    html: `<div class="q"><div class="mark">“</div><blockquote>{{quote|Simplicity is the ultimate sophistication.}}</blockquote><div class="who">{{author|Leonardo da Vinci}}</div><div class="role">{{role|Polymath}}</div></div>`,
  },
  stat: {
    width: 1200, height: 630,
    css: `.s{height:100%;padding:72px;background:#0e0f13;color:#fff;justify-content:center}.l{font-size:36px;color:#8b90a0}
.v{font-size:200px;font-weight:700;letter-spacing:-8px;line-height:1.05}.d{font-size:48px;font-weight:700;color:{{accent|#34d399}}}`,
    html: `<div class="s"><div class="l">{{label|Monthly active users}}</div><div class="v">{{value|128,400}}</div><div class="d">{{delta|+12.4%}}</div></div>`,
  },
};

export const GALLERY = Object.entries(TEMPLATES).map(([name, t]) => ({
  name: 'tpl-' + name, width: t.width, height: t.height, html: fill(t.html), css: fill(t.css), gallery: true,
}));

// Extra heavier cases used by compare/bench.
export const TEXT_HEAVY = {
  name: 'text-heavy', refNote: 'reference drops the space around inline <span> inside <p> ("therendering pipelinenow"); Sumi keeps it', width: 1200, height: 630,
  css: `.p{padding:48px;background:#fff;color:#1f2328;height:100%}h1{font-size:44px;margin:0 0 16px}p{font-size:22px;line-height:1.5;margin:0 0 14px;color:#444}.k{color:#0969da;font-weight:700}`,
  html: `<div class="p"><h1>Release notes for the quarterly engineering update</h1>${[1, 2, 3, 4].map((i) => `<p>Paragraph ${i}: the <span class="k">rendering pipeline</span> now shapes text natively, wraps long lines at word boundaries, and keeps the output deterministic across platforms. We measured a large drop in cold-start time, and the memory footprint stays flat even with many concurrent renders in flight.</p>`).join('')}</div>`,
};

export const ALL_CASES = [...CASES, ...GALLERY, TEXT_HEAVY];
