import fs from 'node:fs';
const b64 = (f) => fs.readFileSync(new URL('../../fonts/' + f, import.meta.url)).toString('base64');
// A family with only upright 400 and 700, like the hosted API: italic and (for 400-only) bold must be synthesized.
const PLAIN = `@font-face{font-family:Plain;font-weight:400;src:url(data:font/ttf;base64,${b64('Inter_400Regular.ttf')})}@font-face{font-family:Plain;font-weight:700;src:url(data:font/ttf;base64,${b64('Inter_700Bold.ttf')})}`;
const ONLY400 = `@font-face{font-family:Thin;font-weight:400;src:url(data:font/ttf;base64,${b64('Inter_400Regular.ttf')})}`;
const S = { standards: true };
const LOREM = 'Sumi renders markup into pictures quickly and without a browser, which makes it handy for social cards and invoices alike.';
const base = [
  { name: 'tx-italic', opts: S, width: 400, height: 90, css: PLAIN + 'body{margin:0;font-family:Plain;font-size:22px;padding:12px}',
    html: '<p style="margin:0">Plain <i>italic words</i> and <em>emphasis</em> end</p><p style="margin:8px 0 0"><b>Bold <i>bold italic</i></b></p>' },
  { name: 'tx-italic-big', opts: S, width: 400, height: 110, css: PLAIN + 'body{margin:0;font-family:Plain;padding:10px}',
    html: '<div style="font-size:44px;font-style:italic;line-height:1.2">Slanted Qgy</div><div style="font-size:30px;font-style:oblique">Oblique text</div>' },
  { name: 'tx-bold-synth', opts: S, width: 400, height: 110, css: ONLY400 + 'body{margin:0;font-family:Thin;padding:10px}',
    html: '<div style="font-size:30px;font-weight:700">Synthetic bold</div><div style="font-size:20px"><b>Bold</b> and <strong>strong</strong> text</div>' },
  { name: 'tx-bold-italic-synth', opts: S, width: 400, height: 80, css: ONLY400 + 'body{margin:0;font-family:Thin;padding:10px;font-size:28px}',
    html: '<b><i>Bold italic both</i></b>' },
  { name: 'tx-synth-none', opts: S, width: 400, height: 80, css: PLAIN + 'body{margin:0;font-family:Plain;padding:10px;font-size:24px;font-synthesis:none}',
    html: '<i>Italic stays upright</i><br><b>bold stays</b>' },
  { name: 'tx-synth-weight-only', opts: S, width: 400, height: 80, css: ONLY400 + 'body{margin:0;font-family:Thin;padding:10px;font-size:24px;font-synthesis:weight}',
    html: '<i>Italic upright</i><br><b>bold synthesized</b>' },
  { name: 'tx-synth-style-only', opts: S, width: 400, height: 80, css: ONLY400 + 'body{margin:0;font-family:Thin;padding:10px;font-size:24px;font-synthesis:style}',
    html: '<i>Italic slanted</i><br><b>bold stays regular</b>' },
  { name: 'tx-italic-deco', opts: S, width: 400, height: 60, css: PLAIN + 'body{margin:0;font-family:Plain;padding:10px;font-size:24px}',
    html: '<i style="text-decoration:underline;color:#c0392b">Underlined italic</i> <span style="background:#ffe08a"><i>marked</i></span>' },
  { name: 'tx-justify-default', width: 360, height: 170, css: 'body{margin:0}',
    html: `<div style="padding:10px;text-align:justify;line-height:1.4">${LOREM}</div>` },
  { name: 'tx-justify-std', width: 360, height: 170, opts: S, css: 'body{margin:0}.p{margin:10px;text-align:justify;line-height:1.4}',
    html: `<div class="p">${LOREM}</div>` },
  { name: 'tx-justify-std-inline', width: 360, height: 170, opts: S, css: 'body{margin:0}.p{margin:10px;text-align:justify;line-height:1.5}',
    html: `<div class="p">${LOREM} <b>Bold words</b> mixed with <i>italic ones</i> and <code>code</code> continue for a few more lines of text here.</div>` },
  { name: 'tx-justify-br', width: 360, height: 130, opts: S, css: 'body{margin:0}.p{margin:10px;text-align:justify;line-height:1.4}',
    html: `<div class="p">${LOREM}<br>Next paragraph is short but ends the line. ${LOREM.slice(0, 60)}</div>` },
];

const P = (css, extra = '') => ({ opts: S, css: 'body{margin:0}.p{margin:10px;line-height:1.4;' + css + '}' + extra });
export const more = [
  { name: 'tx-indent-px', width: 360, height: 130, ...P('text-indent:30px'), html: `<div class="p">${LOREM} ${LOREM.slice(0, 50)}</div>` },
  { name: 'tx-indent-pct', width: 360, height: 130, ...P('text-indent:10%'), html: `<div class="p">${LOREM}</div>` },
  { name: 'tx-indent-neg', width: 360, height: 130, ...P('text-indent:-20px;padding-left:20px'), html: `<div class="p">${LOREM}</div>` },
  { name: 'tx-indent-hanging', width: 360, height: 130, ...P('text-indent:24px hanging'), html: `<div class="p">${LOREM}</div>` },
  { name: 'tx-indent-each', width: 360, height: 130, ...P('text-indent:24px each-line'), html: `<div class="p">${LOREM}<br>${LOREM.slice(0, 40)}</div>` },
  { name: 'tx-indent-justify', width: 360, height: 130, ...P('text-indent:2em;text-align:justify'), html: `<div class="p">${LOREM} ${LOREM}</div>` },
  { name: 'tx-indent-center', width: 360, height: 130, ...P('text-indent:40px;text-align:center'), html: `<div class="p">${LOREM}</div>` },
  { name: 'tx-wordspacing', width: 360, height: 100, ...P('word-spacing:8px'), html: `<div class="p">${LOREM}</div>` },
  { name: 'tx-wordspacing-neg', width: 360, height: 100, ...P('word-spacing:-2px'), html: `<div class="p">${LOREM}</div>` },
  { name: 'tx-wordspacing-em', width: 360, height: 100, ...P('word-spacing:0.5em;font-size:14px'), html: `<div class="p">${LOREM}</div>` },
  { name: 'tx-tab', width: 360, height: 100, ...P('white-space:pre;font-family:monospace;font-size:14px'), html: `<div class="p">a\tb\tc\n\tindent\nlonger\tx</div>` },
  { name: 'tx-tab4', width: 360, height: 100, ...P('white-space:pre;tab-size:4;font-family:monospace;font-size:14px'), html: `<div class="p">a\tb\tc\n\tindent\nlonger\tx</div>` },
  { name: 'tx-align-last-right', width: 360, height: 130, ...P('text-align:justify;text-align-last:right'), html: `<div class="p">${LOREM}</div>` },
  { name: 'tx-align-last-center', width: 360, height: 130, ...P('text-align-last:center'), html: `<div class="p">${LOREM}</div>` },
  { name: 'tx-align-last-justify', width: 360, height: 130, ...P('text-align:justify;text-align-last:justify'), html: `<div class="p">${LOREM}</div>` },
];
export const all = [];
export default [...base, ...more];
