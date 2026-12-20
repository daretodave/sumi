// Format example. Real snippets live in test/conformance/<area>.snippets.mjs
export default [
  { name: 'sample-flex-gradient', width: 300, height: 160,
    html: '<div class="c"><div class="a">A</div><div class="b">B</div></div>',
    css: '.c{display:flex;gap:12px;padding:16px;height:100%;box-sizing:border-box;background:linear-gradient(135deg,#7c3aed,#ff7a59)}.a,.b{flex:1;border-radius:12px;background:#fff;display:flex;align-items:center;justify-content:center;font-weight:700;font-size:32px}.b{background:#111;color:#fff}' },
];
