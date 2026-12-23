const W = (inner) => `<div style="display:flex;gap:24px;padding:24px;background:#fff;height:100%;box-sizing:border-box;align-items:center">${inner}</div>`;
export default [
  { name: 'ring-spinner', width: 420, height: 140, html: W('<div style="width:64px;height:64px;border-radius:50%;border:8px solid #f5f0e6;border-top-color:#e8452c"></div><div style="box-sizing:border-box;width:80px;height:80px;border-radius:50%;border:8px solid #ddd;border-left-color:#14151a;border-right-color:#14151a"></div><div style="width:64px;height:64px;border-radius:16px;border:8px solid #f5f0e6;border-top-color:#e8452c"></div>') },
  { name: 'ring-uniform', width: 420, height: 140, html: W('<div style="width:64px;height:64px;border-radius:50%;border:8px solid #e8452c"></div><div style="width:64px;height:64px;border-radius:50%;border:8px solid #e8452c;border-top-width:2px"></div>') },
];
