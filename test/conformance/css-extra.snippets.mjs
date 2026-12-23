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
];
export default list.map((x) => ({ ...x, css: LIGHT + (x.css ?? '') }));
