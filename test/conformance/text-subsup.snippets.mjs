const H = (b) => `<div style="padding:10px;font-size:18px;line-height:1.4">${b}</div>`;
export default [
  { name: 'sup-default', width: 300, height: 60, css: '', html: H('E = mc<sup>2</sup> and x<sup>n+1</sup> end') },
  { name: 'sub-default', width: 300, height: 60, css: '', html: H('H<sub>2</sub>O and CO<sub>2</sub> done') },
  { name: 'sup-std', width: 300, height: 60, opts: { standards: true }, css: 'body{margin:0}', html: H('E = mc<sup>2</sup> and x<sub>i</sub> end') },
  { name: 'va-px-default', width: 300, height: 60, css: '', html: H('lift <span style="vertical-align:6px;font-size:12px">up</span> down <span style="vertical-align:-4px;font-size:12px">low</span>') },
];
