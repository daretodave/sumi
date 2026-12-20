import { PNG } from 'pngjs';
const png = new PNG({ width: 40, height: 30 });
for (let i = 0; i < 40 * 30; i++) png.data.set([255, 0, 0, 255], i * 4);
const RED = 'data:image/png;base64,' + PNG.sync.write(png).toString('base64');
const o = { standards: true };
const B = 'html{background:#fff;color:#000}body{margin:0}';
const S = (name, html, css = '', extra = {}) => ({ name: 'std-' + name, width: 400, height: 220, html, css: B + css, opts: o, ...extra });
export default [
  S('default-body', '<h1>Title</h1><p>Paragraph one with some text that wraps across several lines in the box.</p><p>Second paragraph.</p>', 'body{margin:8px}'),
  S('headings', '<h1>H1</h1><h2>H2</h2><h3>H3</h3><h4>H4</h4><h5>H5</h5><h6>H6</h6>'),
  S('margin-collapse-siblings', '<div style="margin-bottom:30px;background:#fdd;height:30px"></div><div style="margin-top:20px;background:#dfd;height:30px"></div>'),
  S('margin-collapse-parent', '<div style="background:#ccf"><div style="margin-top:25px;background:#fcf;height:30px"></div></div>'),
  S('margin-collapse-pad', '<div style="background:#ccf;padding:1px"><div style="margin:25px 0;background:#fcf;height:30px"></div></div>'),
  S('margin-auto', '<div style="width:200px;margin:10px auto;background:#9cf;height:40px"></div>'),
  S('width-auto-fill', '<div style="margin:0 30px;padding:10px;border:3px solid #333;background:#eee">fill</div>'),
  S('box-sizing', '<div style="width:200px;padding:20px;border:5px solid #333;background:#eee;box-sizing:border-box">bb</div><div style="width:200px;padding:20px;border:5px solid #333;background:#eee;margin-top:10px">cb</div>'),
  S('min-max', '<div style="max-width:150px;min-height:60px;background:#fc9">max/min</div>'),
  S('overflow-bfc', '<div style="overflow:hidden;background:#ccc"><div style="margin-top:20px;height:30px;background:#c9f"></div></div>'),
  S('text-wrap', '<div style="width:180px;background:#eee">The quick brown fox jumps over the lazy dog and keeps running far away.</div>'),
  S('text-align', '<div style="text-align:center;background:#eee">center</div><div style="text-align:right;background:#ddd">right</div><div style="background:#eee">left</div>'),
  S('inline-span-padding', '<p style="margin:10px">Hello <span style="padding:4px 10px;background:#fc0;border:2px solid #333">padded span</span> world</p>'),
  S('inline-wrap-box', '<div style="width:150px;margin:10px"><span style="background:#9f9;padding:3px 6px;border-radius:4px">this inline box wraps over several lines</span></div>'),
  S('inline-bold-mix', '<p style="margin:10px">Normal <b>bold</b> <i>italic</i> <code>code</code> <a href="#">link</a> <small>small</small></p>'),
  S('br', '<div style="margin:10px">line one<br>line two<br><br>line four</div>'),
  S('inline-block', '<div style="margin:10px"><span style="display:inline-block;width:60px;height:40px;background:#f99"></span> text <span style="display:inline-block;padding:5px;background:#9f9">inline block</span> after</div>'),
  S('inline-block-wrap', '<div style="width:200px;margin:10px"><span style="display:inline-block;width:90px;height:30px;background:#f99"></span><span style="display:inline-block;width:90px;height:30px;background:#9f9"></span><span style="display:inline-block;width:90px;height:30px;background:#99f"></span></div>'),
  S('valign', '<div style="margin:10px;font-size:20px">base <span style="vertical-align:sub;font-size:12px">sub</span> <span style="vertical-align:super;font-size:12px">sup</span> <span style="vertical-align:top;font-size:10px">top</span> <span style="vertical-align:middle;font-size:10px">mid</span> <span style="vertical-align:text-bottom;font-size:10px">tb</span> <span style="vertical-align:8px;font-size:10px">8px</span></div>'),
  S('sub-sup', '<p style="margin:10px">H<sub>2</sub>O and x<sup>2</sup></p>'),
  S('line-height', '<div style="margin:10px;line-height:30px;background:#eee">Line height thirty<br>second line</div><div style="line-height:2;background:#ddd;font-size:12px">double spaced</div>'),
  S('big-inline-in-line', '<div style="margin:10px;background:#eee">small <span style="font-size:40px">BIG</span> small</div>'),
  S('white-space', '<pre style="margin:10px">a  b\n  c</pre><div style="white-space:nowrap;width:100px;margin:10px;background:#eee">no wrap long text here</div><div style="white-space:pre-wrap;width:150px;margin:10px">a   b   c d e f g h</div>'),
  S('ul-ol', '<ul><li>One</li><li>Two</li></ul><ol><li>First</li><li>Second</li></ol>', 'body{margin:8px}'),
  S('blockquote-hr', '<p style="margin:5px">before</p><hr><blockquote>quote</blockquote>', 'body{margin:8px}'),
  S('flex-inside', '<div style="display:flex;gap:10px;margin:10px"><div style="background:#fc9;padding:10px">A</div><div style="background:#9cf;padding:10px;flex:1">B</div></div><p style="margin:10px">after flex</p>'),
  S('inline-flex', '<div style="margin:10px">x <span style="display:inline-flex;gap:4px;background:#eee;padding:4px"><b>a</b><b>b</b></span> y</div>'),
  S('display-contents', '<div style="margin:10px"><div style="display:contents"><span>in contents</span></div> tail</div>'),
  S('flow-root', '<div style="display:flow-root;background:#ccc"><div style="margin-top:20px;height:30px;background:#c9f"></div></div>'),
  S('canvas-bg', '<p style="margin:10px">canvas</p>', 'html{background:#fed}body{margin:20px}'),
  S('img-inline', `<div style="margin:10px">text <img width="40" height="30" src="${RED}"> more</div>`),
  S('nested-blocks', '<div style="padding:10px;background:#eee"><div style="padding:10px;background:#ddd"><p style="margin:0">nested</p></div></div>'),
  S('em-margins', '<div style="font-size:20px"><div style="margin:1em;background:#eee">em margin</div></div>'),
  S('empty-block-collapse', '<div style="height:20px;background:#eee"></div><div style="margin:30px 0"></div><div style="height:20px;background:#ddd"></div>'),
];
