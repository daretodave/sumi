const S = { standards: true };
const C = 'body{margin:0}ul,ol{margin:8px 0;padding-left:40px}li{line-height:1.4}';
const L = (name, html, css = '', h = 150) => ({ name, width: 300, height: h, opts: S, css: C + css, html });
const items = (n = 3) => Array.from({ length: n }, (_, i) => `<li>Item ${i + 1} text</li>`).join('');
export default [
  L('ls-disc', `<ul>${items()}</ul><ul style="list-style-type:circle">${items(2)}</ul><ul style="list-style-type:square">${items(2)}</ul>`, '', 200),
  L('ls-decimal', `<ol>${items(4)}</ol>`),
  L('ls-leading-zero', `<ol style="list-style-type:decimal-leading-zero">${items(11)}</ol>`, '', 260),
  L('ls-lower-alpha', `<ol style="list-style-type:lower-alpha">${items(4)}</ol>`),
  L('ls-upper-alpha', `<ol style="list-style-type:upper-alpha">${items(4)}</ol>`),
  L('ls-lower-roman', `<ol style="list-style-type:lower-roman">${items(9)}</ol>`, '', 260),
  L('ls-upper-roman', `<ol style="list-style-type:upper-roman">${items(5)}</ol>`),
  L('ls-greek', `<ol style="list-style-type:lower-greek">${items(4)}</ol>`),
  L('ls-none', `<ul style="list-style:none;padding-left:0">${items(3)}</ul>`),
  L('ls-string', `<ul style="list-style-type:'→ '">${items(3)}</ul>`),
  L('ls-start', `<ol start="5">${items(3)}</ol>`),
  L('ls-reversed', `<ol reversed>${items(3)}</ol><ol reversed start="10">${items(3)}</ol>`, '', 220),
  L('ls-value', `<ol><li>one</li><li value="7">seven</li><li>eight</li></ol>`),
  L('ls-inside', `<ul style="list-style-position:inside">${items(3)}</ul><ol style="list-style-position:inside">${items(3)}</ol>`, '', 220),
  L('ls-inside-wrap', `<ol style="list-style-position:inside;width:160px">${'<li>A long item that wraps onto several lines</li>'.repeat(2)}</ol>`, '', 200),
  L('ls-nested', `<ul><li>One<ul><li>Two<ul><li>Three</li></ul></li></ul></li></ul>`),
  L('ls-bold-li', `<ol>${'<li style="font-weight:700;color:#c0392b">Red bold</li>'.repeat(2)}</ol>`),
];
