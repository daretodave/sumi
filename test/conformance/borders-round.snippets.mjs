// Dashed / dotted / fancy borders on strongly rounded boxes (circles, pills). These regressed once: a per-side clip that
// only covered the straight band dropped everything on the curve. Found by the hcf template snapshot (sticker, certificate seal).
const W = (inner) => `<div style="display:flex;gap:24px;padding:24px;background:#fff;height:100%;box-sizing:border-box;align-items:center">${inner}</div>`;
export default [
  { name: 'round-dashed-circle', width: 360, height: 200, html: W('<div style="width:140px;height:140px;border-radius:50%;border:3px dashed #56051b;background:#ff7285"></div><div style="width:120px;height:120px;border-radius:50%;border:6px dashed #1d4ed8"></div>') },
  { name: 'round-dotted-circle', width: 360, height: 200, html: W('<div style="width:140px;height:140px;border-radius:50%;border:5px dotted #0f766e;background:#ccfbf1"></div><div style="width:120px;height:120px;border-radius:9999px;border:2px dotted #111"></div>') },
  { name: 'round-dashed-pill', width: 360, height: 160, html: W('<div style="width:300px;height:70px;border-radius:999px;border:4px dashed #7c3aed;background:#f5f3ff"></div>') },
  { name: 'round-dashed-big-radius', width: 360, height: 200, html: W('<div style="width:300px;height:140px;border-radius:60px;border:4px dashed #b45309;background:#fffbeb"></div>') },
  { name: 'round-double-circle', width: 360, height: 200, html: W('<div style="width:140px;height:140px;border-radius:50%;border:9px double #111;background:#fde68a"></div><div style="width:120px;height:120px;border-radius:50%;border:8px ridge #94a3b8"></div>') },
  { name: 'round-mixed-sides-circle', width: 360, height: 200, html: W('<div style="width:140px;height:140px;border-radius:50%;border:6px solid #dc2626;border-top-style:dashed;border-bottom-color:#2563eb"></div>') },
  { name: 'round-ellipse-dashed', width: 360, height: 200, html: W('<div style="width:300px;height:120px;border-radius:50%;border:4px dashed #be123c"></div>') },
];
