const LIGHT = 'html{color-scheme:light;background:#fff}';
const F = 'font-family:Inter;font-size:16px;';
const list = [
  { name: 'cx-nest-card', width: 420, height: 220,
    html: '<div class="card"><h3>Title</h3><p class="body">Some body text <b>bold</b></p><div class="btn">Go</div></div>',
    css: `.card{display:block;${F}width:300px;margin:12px;padding:16px;background:#f1f5f9;border-radius:8px;
      h3{display:block;margin:0;padding-bottom:6px;font-size:20px;color:#0f172a}
      .body{display:block;margin:0;color:#475569;b{color:#dc2626}}
      .btn{display:block;width:60px;padding:6px 0;position:relative;top:10px;text-align:center;background:#2563eb;color:#fff;border-radius:4px}
      & .body{padding-bottom:4px}
      color:#111;}` },
  { name: 'cx-nest-amp-positions', width: 400, height: 160,
    html: '<div class="a"><span class="b">x</span></div><div class="a c">y</div>',
    css: `.a{display:block;${F}padding:8px;background:#eee;
      .b{display:inline-block;width:30px;background:#fca5a5}
      &.c{background:#86efac}
      .a + &{padding-top:20px}}` },
  { name: 'cx-nest-list', width: 400, height: 160,
    html: '<div class="p"><i class="x">1</i><i class="y">2</i></div>',
    css: `.p{display:flex;gap:10px;padding:10px;${F}
      .x,.y{display:block;width:50px;height:50px;background:#60a5fa}
      > .y{background:#f59e0b}
      }` },
  { name: 'cx-nest-media', width: 400, height: 140,
    html: '<div class="t">resp</div>',
    css: `.t{display:block;${F}padding:10px;background:#ddd;
      @media (min-width:300px){background:#bbf7d0;width:200px}
      @media (min-width:900px){background:#fecaca}
      }` },
  { name: 'cx-nest-after-decl', width: 300, height: 120,
    html: '<div class="t"><span>q</span></div>',
    css: `.t{display:block;${F}padding:10px;background:#ddd;
      span{display:block;height:30px;background:red}
      background:#bfdbfe;
      span{background:#1e40af}}` },
  { name: 'cx-nest-specificity', width: 300, height: 100,
    html: '<div id="i" class="k"><p class="m">t</p></div>',
    css: `p{display:block;${F}color:green}
      .k{ .m{color:red} }
      #i .m{color:blue}` },
  { name: 'cx-rel-rgb', width: 400, height: 100,
    html: '<div class="r"><i class="a"></i><i class="b"></i><i class="c"></i><i class="d"></i></div>',
    css: `.r{display:flex;--c:#3b82f6;padding:10px;gap:10px} i{display:block;width:70px;height:70px}
      .a{background:rgb(from var(--c) r g b)}
      .b{background:rgb(from var(--c) r g b / 40%)}
      .c{background:rgb(from var(--c) calc(r + 100) g b)}
      .d{background:rgb(from var(--c) 255 g 0 / calc(alpha * 0.7))}` },
  { name: 'cx-rel-hsl-oklch', width: 440, height: 100,
    html: '<div class="r"><i class="a"></i><i class="b"></i><i class="c"></i><i class="d"></i><i class="e"></i></div>',
    css: `.r{display:flex;--c:#e11d48;padding:10px;gap:10px} i{display:block;width:70px;height:70px}
      .a{background:hsl(from var(--c) h s l)}
      .b{background:hsl(from var(--c) calc(h + 120) s l)}
      .c{background:hsl(from var(--c) h s calc(l + 30))}
      .d{background:oklch(from var(--c) calc(l + 0.2) c h)}
      .e{background:oklch(from var(--c) l c calc(h + 180))}` },
  { name: 'cx-theme-mix', width: 440, height: 120,
    html: '<div class="r"><i style="background:var(--b)"></i><i style="background:var(--b1)"></i><i style="background:var(--b2)"></i><i style="background:var(--b3)"></i><i style="background:var(--b4)"></i></div>',
    css: `.r{display:flex;--b:#0ea5e9;--b1:color-mix(in oklab,var(--b) 80%,white);--b2:color-mix(in oklab,var(--b) 50%,white);--b3:color-mix(in srgb,var(--b),black 30%);--b4:color-mix(in oklch,var(--b),#e11d48);padding:10px;gap:10px} i{display:block;width:70px;height:80px}` },
  { name: 'cx-grad-oklch', width: 400, height: 140,
    html: '<div style="padding:10px;display:flex;flex-direction:column;gap:20px"><div class="g"></div><div class="h"></div></div>',
    css: `div{display:block;width:380px;height:50px;margin:0 10px}
      .g{background:linear-gradient(in oklch to right,#ef4444,#3b82f6)}
      .h{background:linear-gradient(to right,#ef4444,#3b82f6)}` },
  { name: 'cx-grad-oklab-3', width: 400, height: 100,
    html: '<div class="g"></div>',
    css: `.g{display:block;width:380px;height:80px;margin:10px;background:linear-gradient(in oklab 90deg,#facc15,#16a34a 60%,#1d4ed8)}` },
  { name: 'cx-grad-hsl-longer', width: 400, height: 100,
    html: '<div class="g"></div>',
    css: `.g{display:block;width:380px;height:80px;margin:10px;background:linear-gradient(in hsl longer hue to right,red,blue)}` },
  { name: 'cx-grad-radial-oklch', width: 240, height: 200,
    html: '<div class="g"></div>',
    css: `.g{display:block;width:200px;height:160px;margin:10px;background:radial-gradient(in oklch circle at 50% 50%,#fde047,#7c3aed)}` },
  { name: 'cx-grad-conic-oklch', width: 240, height: 200,
    html: '<div class="g"></div>',
    css: `.g{display:block;width:160px;height:160px;margin:10px;border-radius:50%;background:conic-gradient(in oklch longer hue,#ef4444,#3b82f6)}` },

  { name: 'cx-layer-order', width: 300, height: 120,
    html: '<div class="a">x</div><div class="a b">y</div>',
    css: '@layer base, theme;@layer theme{.a{background:#fca5a5}}@layer base{.a.b{background:#93c5fd}.a{height:40px;display:block;background:#bbf7d0}}' },
  { name: 'cx-layer-important', width: 300, height: 120,
    html: '<div class="a">x</div><div class="a b">y</div>',
    css: '@layer base, theme;@layer base{.a{background:#ef4444 !important;height:40px;display:block}}@layer theme{.a{background:#3b82f6 !important}.b{height:60px}}.b{background:#22c55e !important;height:30px}' },
  { name: 'cx-revert-layer', width: 300, height: 100,
    html: '<div class="a">x</div>',
    css: '@layer one,two;@layer one{.a{display:block;height:50px;background:#f59e0b}}@layer two{.a{background:revert-layer;width:120px}}' },
  { name: 'cx-revert', width: 300, height: 140,
    html: '<div class="w"><p class="r">revert me</p><p>plain</p></div>',
    css: '.w{display:block;font:16px Inter;padding:8px}p{display:block;color:red;font-size:28px;margin:0}p.r{color:revert;font-size:revert}' },
  { name: 'cx-property-typed', width: 360, height: 100,
    html: '<div class="r"><i></i><i class="b"></i></div>',
    css: '@property --w{syntax:"<length>";inherits:false;initial-value:40px}.r{display:flex;gap:10px;padding:10px}i{display:block;height:50px;background:#8b5cf6;width:var(--w)}.b{--w:calc(2 * 50px)}.r i:nth-child(1){--w:banana}' },
  { name: 'cx-property-fallback', width: 360, height: 100,
    html: '<div class="r"><i></i><i class="b"></i></div>',
    css: '@property --c{syntax:"<color>";inherits:true;initial-value:#14b8a6}.r{display:flex;gap:10px;padding:10px}i{display:block;height:50px;width:60px;background:var(--c)}.b{--c:notacolor}' },
  { name: 'cx-attr-typed', width: 360, height: 100,
    html: '<div class="r"><i data-w="120"></i><i></i></div>',
    css: '.r{display:flex;gap:10px;padding:10px}i{display:block;height:50px;background:#0ea5e9;width:attr(data-w px, 60px)}' },
  { name: 'cx-scope-basic', width: 360, height: 130,
    html: '<div class="card"><p>in scope</p></div><p class="o">outside</p>',
    css: 'p{display:block;font:16px Inter;margin:0;padding:6px;color:#111}@scope (.card){p{color:#dc2626;background:#fee2e2}:scope{display:block;padding:8px;background:#e2e8f0}}' },
  { name: 'cx-scope-limit', width: 360, height: 160,
    html: '<div class="card"><p>in</p><div class="lim"><p>inside limit</p></div></div>',
    css: 'p{display:block;font:16px Inter;margin:0;padding:6px;color:#111}.card{display:block}.lim{display:block;background:#eee}@scope (.card) to (.lim){p{color:#fff;background:#2563eb}}' },
  { name: 'cx-container-cqi', width: 440, height: 200,
    html: '<div class="c"><div class="k">box</div></div>',
    css: '.c{container-type:inline-size;width:400px;display:block;background:#f1f5f9}.k{display:block;width:50cqi;height:20cqi;background:#6366f1;color:#fff;font:16px Inter}' },
  { name: 'cx-container-switch', width: 440, height: 220,
    html: '<div class="c" style="width:400px"><div class="card"><i></i><p>text</p></div></div><div class="c" style="width:200px"><div class="card"><i></i><p>text</p></div></div>',
    css: '.c{container-type:inline-size;display:block;padding:4px;background:#f1f5f9}.card{display:flex;flex-direction:column;gap:6px;font:16px Inter}.card i{display:block;height:30px;background:#10b981}p{margin:0}@container (min-width:300px){.card{flex-direction:row}.card i{width:10cqi;height:20px}}' },
  { name: 'cx-container-style', width: 300, height: 120,
    html: '<div class="c" style="--theme:dark"><div class="k">dark?</div></div><div class="c"><div class="k">light</div></div>',
    css: '.c{display:block}.k{display:block;height:40px;background:#e5e7eb;font:16px Inter}@container style(--theme: dark){.k{background:#111827;color:#fff}}' },
  { name: 'cx-import-data', width: 300, height: 80,
    // @import is only valid before other rules, so it sits first in its own <style> (the harness prepends rules to `css`).
    html: '<style>@import url("data:text/css,.a%7Bdisplay:block;height:40px;background:%23ec4899%7D");</style><div class="a">x</div>' },

  { name: 'cx-grid-calc', width: 400, height: 120,
    html: '<div class="g"><i></i><i></i><i></i></div>',
    css: '.g{display:grid;grid-template-columns:calc(100px + 20%) minmax(calc(50px*2),1fr) calc(100% / 5);gap:8px;width:380px;padding:10px}i{display:block;height:60px;background:#6366f1}' },
  { name: 'cx-lang-dir', width: 300, height: 120,
    html: '<div lang="en-US" class="w"><p class="a">a</p></div><div lang="fr" class="w"><p class="a">b</p></div><div dir="rtl" class="w"><p class="a">c</p></div>',
    css: '.w,.a{display:block;margin:0}.a{height:30px;background:#ddd;font:16px Inter}:lang(en) .a{background:#93c5fd}.a:lang(fr){background:#fca5a5}.a:dir(rtl){background:#86efac}' },
  { name: 'cx-zoom', width: 300, height: 140,
    html: '<div class="z"><div class="k">zoomed</div></div>',
    css: '.z{display:block;zoom:2}.k{display:block;width:60px;height:30px;background:#f97316;font:12px Inter}' },
  { name: 'cx-overflow-clip', width: 300, height: 140,
    html: '<div class="z"><div class="k"></div></div>',
    css: '.z{display:block;margin:30px;width:100px;height:60px;background:#e5e7eb;overflow:clip;overflow-clip-margin:10px}.k{display:block;width:140px;height:90px;background:#ef4444;flex-shrink:0;position:relative;left:-10px;top:-10px}' },
  { name: 'cx-fixed-in-transform', width: 300, height: 200,
    html: '<div class="t"><div class="f"></div></div>',
    css: '.t{display:block;position:relative;margin:40px;width:200px;height:100px;background:#e5e7eb;transform:translateX(0)}.f{position:fixed;right:0;bottom:0;width:40px;height:40px;background:#a855f7}' },
  { name: 'cx-inline-flex', width: 300, height: 120,
    html: '<div class="w"><span class="i"><b>one</b><b>two</b></span></div>',
    css: '.w{display:block;font:16px Inter;padding:8px}.i{display:inline-flex;gap:6px;background:#ddd;padding:4px;margin-right:8px}b{display:block;background:#bfdbfe;padding:2px 4px}' },
];
export default list.map((x) => ({ ...x, css: LIGHT + (x.css ?? '') }));
