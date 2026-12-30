// Inline layout in the DEFAULT mode (no `standards` option), judged by Chrome: display:inline on any tag, inline-block / inline-flex /
// inline-grid / form controls / padded spans that flow inside text, vertical-align, wrapping, white space, ellipsis.
// Block layout differs from Chrome on purpose in this mode, so nothing here depends on it: plain <div>s carry the structure, margins are 0,
// line heights are explicit and only the bundled Inter 400/700 is used. A difference in one of these snippets is an INLINE difference.
// Boxes have strong colours because chrome-diff's layout% does not see pale fills on white, canvases are tight so that one misplaced word is
// more than 1%, and the dark bar (.r) after some lines shows the height of the lines above it. No line break is closer than 3px to flipping,
// except the exact fit in wrap-thumbs.
// dinl-form-* needs the `forms` feature and dinl-table-* the `table` feature: leave both groups out when judging the slim build.
import { PNG } from 'pngjs';

const BASE = 'p,h1,h2,ul,ol,li{margin:0;padding:0}ul,ol{list-style:none}a{color:#1d4ed8;text-decoration:none}'
  + '.w{padding:12px;font-size:16px;line-height:24px;color:#1f2937}.r{height:6px;background:#111827}';
const S = (name, html, css = '', height = 72, width = 400) => ({ name: 'dinl-' + name, width, height, html: `<div class="w">${html}</div>`, css: BASE + css });
const R = '<div class="r"></div>';
const each = (list, f) => list.map(f).join(' ');

const pic = (w, h) => { // two-tone picture, so that a crop or a shift shows
  const p = new PNG({ width: w, height: h });
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) p.data.set(x / w + y / h < 1 ? [124, 58, 237, 255] : [234, 88, 12, 255], (y * w + x) * 4);
  return 'data:image/png;base64,' + PNG.sync.write(p).toString('base64');
};
const PIC = pic(40, 40), PIC24 = pic(24, 24);
const icon = (c) => `<svg class="${c}" viewBox="0 0 16 16"><path d="M6 1h4v6h4l-6 6-6-6h4zM1 14h14v2H1z"/></svg>`;

// The reported case: a 4chan-style post header, then green quote lines.
const POST = '.w{padding:0;line-height:20px}.post{background:#f0e0d6;color:#800000;padding:6px}.name{color:#117743;font-weight:700}.quote{color:#789922}'
  + '.box{width:14px;height:14px;margin:4px 0 0 4px;background-color:#fff;border-radius:3px}';
const head = (box, name = 'Anonymous', no = '12/29/26 (Tue) 11:00:45 No.2259635') => `<div class="row"><div class="col">${box} <span class="name">${name}</span> <span>${no}</span></div></div>`;
const QUOTE = '<div class="quote">&gt; testing 1 2 3</div><div class="quote">&gt; it stays on one line</div>';

const TAG = '.tag{display:inline-block;background:#2563eb;color:#fff;font-size:14px;line-height:20px;padding:2px 10px;border-radius:12px}';
const tag = (t) => `<span class="tag">${t}</span>`;
const PILL = '.pill{background:#16a34a;color:#fff;padding:2px 8px;border-radius:6px}'; // display stays inline
const BTN = '.btn{display:inline-block;background:#2563eb;color:#fff;padding:6px 14px;border-radius:6px}';

const FORM = 'input,button,select{font-family:Inter}';
const F = (name, html, css = '', height = 48, width = 400) => S('form-' + name, html, FORM + css, height, width);

export default [
  // ---- controls: 0.2.2 already draws these like Chrome, and they have to stay that way
  S('control-text', 'Plain <b>bold</b>, <i>italic</i> and <a href="#">linked</a> words, <span class="c">coloured</span> or <span class="m">marked</span> ones, keep <b>the <i>same <span class="c">text</span> run</i></b> as before.', '.c{color:#dc2626}.m{background:#f59e0b}'),
  S('control-flex-items', `<div class="f">${tag('one')}<b>two</b><a class="btn">three</a><span class="pill">four</span></div>${R}`, TAG + BTN + PILL + '.f{display:flex;align-items:center;justify-content:space-between}', 66, 320),

  // ---- display:inline on any tag
  S('tag-p', 'Your basket holds <p class="n">12 items</p> and ships on <p class="n">Friday</p> before noon, free of charge.', '.n{display:inline;color:#dc2626;font-weight:700}'),
  S('tag-div', '<div class="flag">[Sticky]</div> <div class="ttl">Board rules</div> Read these before you post, it only takes a minute.', '.flag{display:inline;background:#dc2626;color:#fff}.ttl{display:inline;font-weight:700}'),
  S('tag-li-menu', `<ul class="nav">${each(['Home', 'Docs', 'Pricing', 'Blog'], (t) => `<li><a href="#">${t}</a></li>`)}</ul>${R}`, '.nav{text-align:center}.nav li{display:inline}.nav li+li::before{content:"|";color:#dc2626;margin:0 8px}', 54),
  S('tag-h1-p', '<h1>Release notes.</h1> <p>Text now flows around every inline element, whatever its tag is, and wraps like one sentence.</p>', 'h1,p{display:inline}h1{font-size:20px}', 97),
  S('tag-section-label', '<header class="i">Ada Lovelace</header> wrote the <section class="i">Engineering</section> notes for <label class="i">issue 42</label> and <article class="i">the changelog</article>.', '.i{display:inline;background:#0f766e;color:#fff}'),
  S('tag-custom', 'Thanks <user-mention>@ada</user-mention> and <user-mention>@linus</user-mention>, see <issue-ref>#1842</issue-ref> for the details of this fix.',
    'user-mention{display:inline;background:#2563eb;color:#fff;padding:2px 6px;border-radius:4px}issue-ref{display:inline-block;border:2px solid #16a34a;border-radius:4px;padding:0 6px;line-height:20px}'),

  // ---- the reported post header: his three display:inline attempts, then the inline-block box he wants, on a <span> and on a <p>
  S('post-inline', `<div class="post">${head('<p class="box"></p>')}${head('<span class="box"></span>', 'Moderator', '12/29/26 (Tue) 11:02:10 No.2259640')}${head('<span class="box">&nbsp;</span>', 'Anonymous', '12/29/26 (Tue) 11:04:12 No.2259641')}<div class="quote">&gt; testing 1 2 3</div></div>`, POST + '.box{display:inline}', 92, 440),
  S('post-box', `<div class="post">${head('<span class="box"></span>')}${QUOTE}${head('<p class="box"></p>', 'Moderator', '12/29/26 (Tue) 11:02:10 No.2259640')}${QUOTE}</div>`, POST + '.box{display:inline-block}', 136, 440),
  S('post-thread', '<div class="post"><div><span class="box"></span> <span class="subj">Inline rendering</span> <span class="name">Anonymous</span> <span>12/29/26(Tue)11:00:45</span> <a href="#">No.2259635</a> [<a href="#">Reply</a>]</div>'
    + '<div class="msg"><span class="quote">&gt;be me</span><br><span class="quote">&gt;post header breaks the line</span><br>it should not</div>'
    + '<div>&gt;&gt; <div class="reply"><div><span class="box"></span> <span class="name">Anonymous</span> 11:04:12 <a href="#">No.2259641</a></div><div><a href="#">&gt;&gt;2259635</a> (OP)</div><div class="quote">&gt;works now</div></div></div></div>',
    POST + '.box{display:inline-block}.subj{color:#0f0c5d;font-weight:700}.msg{padding:6px 24px}.reply{display:inline-block;vertical-align:top;background:#d6daf0;border:1px solid #800000;padding:4px 10px}', 198, 440),

  // ---- inline-block boxes beside text (the first one directly in <body>, without a wrapper)
  { name: 'dinl-ib-legend', width: 380, height: 28, css: BASE + '.k{display:inline-block;width:14px;height:14px;border-radius:3px;margin-left:10px}.t{line-height:24px;color:#1f2937}',
    html: each([['#16a34a', 'Paid'], ['#f59e0b', 'Pending'], ['#dc2626', 'Overdue'], ['#7c3aed', 'Refunded']], ([c, t]) => `<span class="k" style="background:${c}"></span> <span class="t">${t}</span>`) },
  S('ib-tall', `<span class="cover"></span> Volume one of the collected letters, first edition, signed${R}`, '.cover{display:inline-block;width:44px;height:56px;background:#7c3aed;border-radius:4px;margin-right:8px}', 116),
  S('ib-button-margin', `Changes saved. <a class="btn">Undo</a> or <a class="btn alt">View</a> now${R}`, BTN + '.btn{margin:8px 10px}.alt{background:#dc2626}', 82),
  S('ib-multiline', `Shipping: <span class="note">Leaves the warehouse in two to three days</span> from now${R}`, '.note{display:inline-block;width:150px;background:#0f766e;color:#fff;padding:4px 10px}', 110),
  S('ib-overflow-hidden', `Shown <span class="v">Text</span> hidden <span class="v h">Text</span> end${R}`, '.v{display:inline-block;width:64px;height:36px;background:#7c3aed;color:#fff;text-align:center}.h{overflow:hidden;background:#dc2626}', 84),
  S('ib-avatars', '<span class="av" style="background:#2563eb">AL</span><span class="av" style="background:#dc2626">GH</span><span class="av" style="background:#16a34a">KJ</span><span class="av" style="background:#7c3aed">MH</span> and 12 others liked this',
    '.av{display:inline-block;box-sizing:border-box;width:36px;height:36px;line-height:32px;margin-left:-10px;border:2px solid #fff;border-radius:50%;color:#fff;font-size:14px;text-align:center}.av:first-child{margin-left:0}', 60, 340),
  S('ib-bars', `<div class="ch">${each([22, 38, 30, 50, 26, 44, 16, 34, 48, 20], (h) => `<i class="bar" style="height:${h}px"></i>`)}</div>${R}<div>Weekly visits</div>`, '.bar{display:inline-block;width:20px;background:#2563eb}', 110, 300),

  // ---- vertical-align
  S('va-middle', `<span class="av"></span> <b>Ada Lovelace</b> joined <span class="sq"></span> the channel${R}`, '.av{display:inline-block;width:40px;height:40px;border-radius:50%;background:#7c3aed;vertical-align:middle}.sq{display:inline-block;width:16px;height:16px;background:#dc2626;vertical-align:middle}', 70),
  S('va-top-bottom', `<span class="t">top</span> <span class="tall"></span> <span class="b">bottom</span> baseline <span class="b c"></span> <span class="t c"></span>${R}`,
    '.tall{display:inline-block;width:30px;height:60px;background:#7c3aed}.t,.b{display:inline-block;width:64px;text-align:center;background:#16a34a;color:#fff}.t{vertical-align:top}.b{vertical-align:bottom;background:#dc2626}.c{width:22px;height:14px}', 96, 340),
  S('va-edges', `Top<i class="m" style="vertical-align:text-top"></i> Bottom<i class="m" style="vertical-align:text-bottom"></i> Sub<i class="m" style="vertical-align:sub"></i> Super<i class="m" style="vertical-align:super"></i> Base<i class="m"></i>${R}`,
    '.w{font-size:20px;line-height:32px}.m{display:inline-block;width:12px;height:12px;background:#dc2626;margin-left:4px}', 62),
  S('va-lengths', `Down<i class="m" style="vertical-align:-6px"></i> Up<i class="m" style="vertical-align:8px"></i> Half<i class="m" style="vertical-align:50%"></i> Em<i class="m" style="vertical-align:-.2em"></i> text${R}`,
    '.w{font-size:20px;line-height:32px}.m{display:inline-block;width:14px;height:14px;background:#2563eb;margin-left:4px}', 69),
  S('va-text-raise', `Water is H<span class="s" style="vertical-align:sub">2</span>O, area is m<span class="s" style="vertical-align:super">2</span>, a note<span class="s" style="vertical-align:super">[1]</span> and <span class="s" style="vertical-align:8px">lifted</span> or <span class="s" style="vertical-align:-6px">lowered</span> text in a line${R}`,
    '.s{font-size:14px;line-height:16px;color:#dc2626}', 85),
  S('va-text-keywords', `Base <span class="s" style="vertical-align:middle">middle</span> <span class="s" style="vertical-align:text-top">text-top</span> <span class="s" style="vertical-align:text-bottom">text-bottom</span> <span class="s" style="vertical-align:top">top</span> <span class="s" style="vertical-align:bottom">bottom</span>${R}`,
    '.w{font-size:20px;line-height:44px}.s{font-size:14px;line-height:16px;background:#dc2626;color:#fff}', 74),
  S('va-price', `<span class="cur">USD</span> <span class="num">49</span><span class="per">/month</span> <span class="was">was 79</span>${R}`,
    '.cur{vertical-align:top;font-size:14px;line-height:20px;background:#2563eb;color:#fff}.num{font-size:40px;line-height:48px;font-weight:700}.per{font-size:14px}.was{display:inline-block;vertical-align:middle;width:64px;text-align:center;background:#dc2626;color:#fff;font-size:14px;line-height:24px}', 78, 280),
  S('va-inner-text', `Plan <span class="bd" style="vertical-align:middle">Team <b>Pro</b></span> with <span class="bd" style="vertical-align:8px">12 seats</span> left <span class="bd" style="vertical-align:super">new</span>${R}`,
    '.bd{display:inline-block;width:80px;text-align:center;background:#7c3aed;color:#fff;font-size:14px;line-height:24px;border-radius:4px}', 63, 380),

  // ---- ::before and ::after
  S('pseudo-bullets', `<ul class="l"><li>Flexbox and grid</li><li>Gradients and filters</li><li>Inline boxes in text</li></ul>${R}`, '.l li::before{content:"";display:inline-block;width:8px;height:8px;border-radius:50%;background:#dc2626;margin:0 10px 2px 4px}', 102, 260),
  S('pseudo-counter', `<ol class="l"><li>Install the package</li><li>Render some markup</li></ol>${R}`,
    '.l{counter-reset:s}.l li{counter-increment:s;padding:3px 0}.l li::before{content:counter(s);display:inline-block;width:24px;height:24px;border-radius:50%;background:#2563eb;color:#fff;font-size:14px;font-weight:700;text-align:center;margin-right:10px}', 92, 260),
  S('pseudo-arrows', '<a class="go">Projects</a> <a class="go">Sumi</a> <span class="menu">Options</span> or <span class="menu">Export</span> it',
    '.go::after{content:"";display:inline-block;width:7px;height:7px;border:solid #dc2626;border-width:2px 2px 0 0;transform:rotate(45deg);margin:0 6px 1px 4px}.menu::after{content:"";display:inline-block;border:6px solid transparent;border-top-color:#dc2626;border-bottom:0;margin-left:6px;vertical-align:middle}', 48),
  S('pseudo-or', `<div class="or">or continue with</div>${R}`, '.or{text-align:center}.or::before,.or::after{content:"";display:inline-block;width:90px;height:4px;background:#2563eb;vertical-align:middle;margin:0 10px}', 54),

  // ---- rows that wrap
  S('wrap-tags', `Topics: ${each(['rust', 'layout engine', 'png', 'css', 'inline-block', 'node', 'open graph', 'text', 'fonts'], tag)}${R}`, TAG + '.tag{margin:0 4px 6px 0}', 123, 300),
  S('wrap-buttons', `<div class="bs">${each(['New file', 'Open', 'Save as', 'Export', 'Share', 'Delete'], (t) => `<a class="btn">${t}</a>`)}</div>${R}`, BTN + '.btn{margin:4px 2px;border:2px solid #111827}', 126, 320),
  S('wrap-chips', `${each([['#dc2626', 'Bug', 12], ['#16a34a', 'Feature', 7], ['#7c3aed', 'Question', 31], ['#f59e0b', 'Docs', 4], ['#2563eb', 'Performance', 9]], ([c, t, n]) => `<span class="chip"><i style="background:${c}"></i>${t}<b>${n}</b></span>`)}${R}`,
    '.chip{display:inline-flex;align-items:center;gap:6px;border:2px solid #1f2937;border-radius:14px;padding:0 10px;margin-bottom:6px;font-size:14px;line-height:24px}.chip i{width:10px;height:10px;border-radius:50%}', 132, 300),
  S('wrap-thumbs', `<div>${['#7c3aed', '#2563eb', '#16a34a', '#dc2626', '#0f766e', '#ea580c', '#111827'].map((c) => `<span class="th" style="background:${c}"></span>`).join('')}</div>${R}`, '.th{display:inline-block;width:88px;height:36px;margin:0 6px 6px 0;vertical-align:top}', 114), // 4 x 94 = exactly the line
  S('wrap-scroller', `<div class="sc">${each(['Morning run by the river', 'Read two chapters', 'Call the bank about the card', 'Water the plants'], (t) => `<div class="cd">${t}</div>`)}</div>${R}`,
    '.sc{white-space:nowrap;overflow:hidden}.cd{display:inline-block;white-space:normal;vertical-align:top;box-sizing:border-box;width:104px;height:86px;padding:7px 8px;background:#0f766e;color:#fff;border-radius:6px}', 116),

  // ---- badges and pills in headings and paragraphs
  S('badge-heading', '<h2>Inbox <span class="n">12</span> <span class="new">New</span></h2><p>Three unread messages</p>',
    'h2{font-size:20px;line-height:32px}.n,.new{display:inline-block;color:#fff;font-size:14px;line-height:20px;text-align:center}.n{min-width:20px;box-sizing:border-box;padding:0 6px;border-radius:10px;background:#dc2626}.new{vertical-align:middle;padding:2px 8px;border-radius:4px;background:#16a34a}', 80, 240),
  S('badge-inline-flex', `<h1>Sumi 0.3 <span class="pill"><i></i>Stable</span> is out</h1>${R}`, 'h1{font-size:20px;line-height:32px}.pill{display:inline-flex;align-items:center;gap:6px;vertical-align:middle;background:#111827;color:#fff;font-size:14px;line-height:24px;padding:0 12px;border-radius:12px}.pill i{width:8px;height:8px;border-radius:50%;background:#f59e0b}', 62, 300),
  S('badge-padded-span', 'Upgrade to <span class="pill">v0.3.0</span> to get inline layout, or keep <span class="pill old">v0.2.2</span> for a while.', PILL + '.old{background:#dc2626}'),
  S('badge-inline-grid', `Status <span class="sh"><span>build</span><span class="ok">passing</span></span> and <span class="sh au"><span>tests</span><span class="ko">3 failed</span></span>${R}`,
    '.sh{display:inline-grid;grid-template-columns:52px 72px;background:#111827;color:#fff;font-size:14px;line-height:22px;text-align:center}.au{grid-template-columns:auto auto}.sh span{padding:0 8px}.sh .ok{background:#16a34a}.sh .ko{background:#dc2626}', 54, 380),

  // ---- padded, bordered, rounded inline spans that break across lines
  S('span-wrap-pill', 'Before <span class="pl">this padded and rounded inline box is long enough to break over four lines</span> after', '.w{line-height:32px}.pl{background:#16a34a;color:#fff;padding:4px 12px;border-radius:14px}', 152, 240),
  S('span-wrap-border', 'Before <span class="bx">this bordered inline box is long enough to break over four lines</span> after', '.w{line-height:36px}.bx{border:3px solid #111827;border-radius:15px;padding:2px 12px;background:#f59e0b;color:#111827}', 168, 205),
  S('span-margin', `One <span class="sp">spaced out</span> word, and <span class="sp">another one</span> here<div class="gap"></div>${R}`, '.sp{margin:40px 24px;padding:2px 6px;background:#2563eb;color:#fff}.gap{height:6px}', 84, 340),
  S('span-marker', 'Write it <span class="mk">once in HTML and render it everywhere without a browser</span> in ten lines.', '.mk{background:linear-gradient(transparent 50%,#f59e0b 50%);padding:0 6px}', 96, 284),
  S('span-divider', 'Edit<span class="d"></span>Share<span class="d"></span>Delete<span class="d e"></span>Report', '.d{border-left:3px solid #dc2626;margin:0 12px}.e{border:0;background:#16a34a;padding:0 8px}', 48, 320),

  // ---- nested inline boxes
  S('nest-boxes', 'Text <span class="o">outer <span class="i">inner <b>bold</b></span> tail</span> text', '.o{background:#1d4ed8;color:#fff;padding:4px 10px;border-radius:6px}.i{background:#f59e0b;color:#111827;padding:1px 8px;border-radius:4px}', 48, 320),
  S('nest-wrap', 'Text <span class="o">an outer box with <span class="i">an inner box that also</span> crosses the end of a line</span> text', '.w{line-height:32px}.o{background:#1d4ed8;color:#fff;padding:4px 10px;border-radius:6px}.i{border:2px solid #f59e0b;padding:0 8px}', 120, 300),
  S('nest-dot', 'She is <span class="pill"><i class="dot"></i> online</span> and he is <span class="pill"><i class="dot"></i> away until Monday</span> again', PILL + '.dot{display:inline-block;width:10px;height:10px;border-radius:50%;background:#fff}', 72, 340),

  // ---- inline-block inside inline-block
  S('ibib-toggle', 'Wi-Fi <span class="tr on"><span class="kn"></span></span> Bluetooth <span class="tr"><span class="kn"></span></span> off',
    '.tr{display:inline-block;width:40px;height:22px;border-radius:11px;background:#6b7280;vertical-align:middle;font-size:0;line-height:0}.on{background:#16a34a;text-align:right}.kn{display:inline-block;width:18px;height:18px;margin:2px;border-radius:50%;background:#fff}', 49, 320),
  S('ibib-stats', `<div>${each([['1,204', 'Visits'], ['38%', 'Bounce'], ['2m 10s', 'Average']], ([v, k]) => `<div class="cd"><div class="v">${v}</div><div>${k} <span class="up"></span></div></div>`)}</div>${R}`,
    '.cd{display:inline-block;padding:8px 12px;margin-right:4px;background:#111827;color:#fff;font-size:14px;line-height:20px}.v{font-size:20px;line-height:28px;font-weight:700}.up{display:inline-block;width:10px;height:10px;background:#f59e0b}', 94, 340),
  S('ibib-levels', 'One <span class="b1">two <span class="b2">three <span class="b3">four</span></span> five</span> six', '.b1,.b2,.b3{display:inline-block;color:#fff;padding:6px 10px}.b1{background:#111827}.b2{background:#dc2626}.b3{background:#2563eb}', 84, 320),

  // ---- percentage and maximum widths
  S('size-halves', `<div><div class="h">Left half</div><div class="h x">Right half with a second line of text</div></div><div><div class="h">Fifty percent</div> <div class="h x">after a space</div></div>${R}`, // the space makes the second row wrap
    '.h{display:inline-block;box-sizing:border-box;width:50%;padding:4px 10px;background:#0f766e;color:#fff}.x{background:#7c3aed}', 150),
  S('size-bubbles', '<div><span class="bub">Did the inline fix land?</span></div><div class="me"><span class="bub">Yes, line boxes work in the default mode too, since today</span></div><div><span class="bub">Nice</span></div>',
    '.bub{display:inline-block;max-width:75%;box-sizing:border-box;padding:6px 14px;margin-bottom:6px;border-radius:14px;background:#111827;color:#fff;text-align:left}.me{text-align:right}.me .bub{background:#2563eb}', 174),
  S('size-progress', 'Upload <span class="tk"><span class="fl"></span></span> 75%', '.tk{display:inline-block;width:60%;height:12px;background:#1f2937;vertical-align:middle}.fl{display:inline-block;width:75%;height:100%;background:#f59e0b;vertical-align:top}', 48),

  // ---- text-align
  S('align-center-buttons', `<div class="c">Delete this file?</div><div class="c"><a class="btn">Cancel</a> <a class="btn alt">Delete</a></div>${R}`, BTN + '.c{text-align:center}.btn{min-width:80px}.alt{background:#dc2626}', 90, 320),
  S('align-right-tags', `<div class="c">Tagged ${each(['css', 'layout'], tag)}</div>${R}`, TAG + '.c{text-align:right}', 55, 320),
  S('align-center-wrap', `<div class="c">${each(['Design', 'Engineering', 'Marketing', 'Legal', 'People'], tag)} <span class="pl">and three more teams that wrap too</span></div>${R}`, TAG + '.tag{margin-bottom:4px}.c{text-align:center}.pl{border:2px solid #dc2626;padding:0 8px}', 112, 300),

  // ---- line-height, letter-spacing, white-space, text-transform, text-decoration
  S('text-line-height', `<div class="tall">Tall lines keep a <span class="pill">padded</span> span and an ${tag('inline block')} centred on the text</div><div>Only <span class="t">this span</span> is tall, so its line grows and the next line does not</div>${R}`,
    PILL + TAG + '.tall{line-height:40px}.t{line-height:56px;background:#7c3aed;color:#fff}', 190, 360),
  S('text-tracking', '<span class="k">Case study</span> <span class="cap">ada lovelace</span> <span class="k low">DONE</span>', '.k{display:inline-block;background:#111827;color:#fff;font-size:14px;line-height:24px;padding:0 8px;letter-spacing:2px;text-transform:uppercase}.cap{text-transform:capitalize;border-bottom:2px solid #dc2626}.low{text-transform:lowercase;letter-spacing:0;background:#16a34a}', 49, 320),
  S('text-nowrap', 'The next release lands on <span class="pill">Tuesday 5 January</span> at noon, <span class="pill">Central European Time</span> as usual', PILL + '.pill{white-space:nowrap}', 96, 292),
  S('text-pre', '<div class="a">id    colour\n01    <i class="c"></i>  teal\n02    <i class="c d"></i>  plum</div><div class="b">Ship to:\n   Ada   <span class="t">Home</span>\n   12 St James Square</div>',
    '.a{white-space:pre}.b{white-space:pre-line}.c{display:inline-block;width:14px;height:14px;background:#0f766e}.d{background:#7c3aed}.t{background:#dc2626;color:#fff;padding:0 6px}', 168, 220),
  S('text-underline', 'Read <a class="u">the guide <span class="nw">brand new</span> to boxes</a> and <a class="u">the <span class="em">API</span> notes</a>', '.w{padding:6px 12px}.u{text-decoration:underline;text-decoration-thickness:3px;text-underline-offset:3px}.nw{display:inline-block;background:#dc2626;color:#fff;padding:0 6px}.em{padding:0 6px;background:#f59e0b;color:#111827}', 36, 460),

  // ---- text-overflow and line-clamp with a box in the line
  S('ell-badge-first', `<div class="el">${tag('Open')} Inline boxes force a line break in the default mode</div><div class="el"><span class="pill">Closed</span> Rounded borders get a square hole in the middle</div>`, TAG + PILL + '.el{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}', 73, 320),
  S('ell-badge-cut', `<div class="el">Rounded borders get a hole ${tag('Regression')}</div><div class="el">Short title ${tag('Bug')}</div>`, TAG + '.el{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}', 74, 280),
  S('ell-inside', 'Assigned to <span class="nm">Alexandra Montgomery-Smith</span> since Monday', '.nm{display:inline-block;max-width:120px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;vertical-align:bottom;background:#111827;color:#fff;padding:0 6px}', 48, 380),
  S('ell-clamp', `<div class="cl">${tag('Guide')} How to lay out a line of text with boxes in it, and what happens when it does not fit in <span class="pill">two lines</span></div>${R}`, TAG + PILL + '.cl{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;overflow:hidden}', 79, 324),

  // ---- long words
  S('word-anywhere', `<div class="n">Token ${tag('secret')} 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08 expires</div>`, TAG + '.n{overflow-wrap:anywhere}', 121, 296),
  S('word-break-span', '<div class="n">Commit <span class="h">bcace89f5783c662f9e944bf4dad574d796d88d4b9db3b04f</span> is live</div>', '.n{overflow-wrap:break-word}.h{background:#111827;color:#fff;padding:2px 6px;border-radius:4px}', 96, 312),

  // ---- white space around boxes
  S('ws-between', '<div><i class="b"></i><i class="b x"></i><i class="b"></i> none</div><div><i class="b"></i> <i class="b x"></i> <i class="b"></i> spaces</div><div><i class="b"></i>\n      <i class="b x"></i>\n      <i class="b"></i>\n      newlines</div><div><i class="b"></i><!-- --><i class="b x"></i>&nbsp;&nbsp;<i class="b"></i> comment and nbsp</div>',
    '.b{display:inline-block;width:24px;height:16px;background:#2563eb}.x{background:#dc2626}', 120, 280),
  S('ws-edges', '<div>  <span class="b">  trimmed  </span>  <span class="b"> <i class="q"></i> </span>  <span class="b"><i class="q"></i> x </span>  </div><div class="b">   one <b> two </b> three   </div>', '.b{display:inline-block;background:#111827;color:#fff}.q{display:inline-block;width:14px;height:14px;background:#f59e0b}', 72, 240),
  S('ws-in-spans', '<span class="a">one </span><span class="b"> two</span> <span class="a"> three</span><span class="b">four </span> five', '.a,.b{background:#111827;color:#fff;padding:0 4px}.b{background:#dc2626}', 48, 260),

  // ---- <br>
  S('br-boxes', `${tag('Draft')}<br>Second line ${tag('v2')}<br><br>${tag('Final')} after a blank line<br>${R}`, TAG, 129, 260),
  S('br-in-span', 'Ship to <span class="ad">Ada Lovelace<br>12 St James Square<br>London<br>England</span> today', '.ad{background:#0f766e;color:#fff;padding:2px 12px;border-radius:12px}', 120, 230),

  // ---- images and svg that are inline, on their own and inside a link
  S('img-inline', `Uploaded <a href="#"><img class="p" src="${PIC}" width="40" height="40"> holiday.png</a> and <img class="q" src="${PIC24}" width="24" height="24"> more pictures of the same beach${R}`, '.p{display:inline}.q{display:inline-block;margin:0 6px}', 100, 360),
  S('img-avatar', `<img class="av" src="${PIC}" width="40" height="40"> <b>Ada</b> replied to <img class="av" src="${PIC24}" width="24" height="24"> <b>Grace</b>${R}`, '.av{display:inline-block;border-radius:50%;vertical-align:middle;margin-right:4px}', 70, 320),
  S('svg-icon', `${icon('ic')} Download the <a href="#">archive ${icon('ic in')}</a> or <span class="btn">${icon('ic')} Get it</span>`, BTN + '.ic{display:inline-block;width:1em;height:1em;fill:currentColor;vertical-align:-.125em}.in{display:inline;width:20px;height:20px;vertical-align:text-bottom}', 60, 370),

  // ---- absolutely positioned children beside inline text
  S('abs-corner', '<div class="cd">Storage on the <span class="tag">Pro</span> plan is nearly <span class="x">3</span> full, please upgrade it soon</div>', TAG + '.cd{position:relative;border:2px solid #1f2937;padding:8px 12px}.x{position:absolute;top:-10px;right:-10px;width:24px;height:24px;border-radius:50%;background:#dc2626;color:#fff;font-size:14px;text-align:center}', 93, 330),
  S('abs-dot', 'You have <span class="bell"><span class="dot"></span></span> alerts and <span class="bell"></span> messages', '.bell{display:inline-block;position:relative;width:24px;height:24px;border-radius:6px;background:#1f2937;vertical-align:middle}.dot{position:absolute;top:-5px;right:-5px;width:10px;height:10px;border-radius:50%;background:#dc2626;border:2px solid #fff}', 50, 340),
  S('abs-tooltip', 'Hover the <span class="tip">chart<span class="bub">42 visits</span></span> to see a value', '.w{padding-top:48px}.tip{position:relative;color:#1d4ed8;font-weight:700}.bub{position:absolute;left:0;bottom:100%;margin-bottom:6px;background:#111827;color:#fff;font-size:14px;line-height:20px;padding:4px 8px;border-radius:4px;white-space:nowrap}', 84, 300),

  // ---- inline elements that contain blocks, and an inline tag that is display:block
  S('mix-link-card', '<a href="#"><div class="t">Inline layout in Sumi</div><div class="d">Read the design notes</div></a><div>by Ada Lovelace</div>', '.t{background:#1d4ed8;color:#fff;padding:6px 12px;font-weight:700}.d{border:2px solid #1d4ed8;padding:6px 10px}', 124, 280),
  S('mix-span-block', 'Before <span class="s">inside the span <div class="b">a block in it</div> still inside</span> after it', '.s{color:#dc2626}.b{background:#7c3aed;color:#fff;padding:4px 10px}', 104, 280),
  S('mix-block-span', `Total ${tag('paid')} <span class="s">incl. 21% VAT</span> due <b>on Friday</b>`, TAG + '.s{display:block;background:#dc2626;color:#fff;padding:0 10px}', 97, 260),

  // ---- inline content inside other containers
  S('in-flex-item', `<div class="row"><div class="g"><b>deploy.yml</b> ${tag('passed')} in 42 seconds on <span class="pill">main</span></div><span class="tm">2 min</span></div>${R}`, TAG + PILL + '.row{display:flex;gap:16px}.g{flex:1}.tm{display:inline-block;background:#dc2626;color:#fff;padding:0 8px}', 79, 340),
  S('in-grid-cells', `<div class="g"><div>CPU ${tag('81%')}</div><div>Memory <span class="pill">6 GB</span></div><div><i class="dot"></i> Online</div><div>Disk ${tag('full')} soon</div></div>${R}`, TAG + PILL + '.g{display:grid;grid-template-columns:1fr 1fr;gap:8px 12px}.dot{display:inline-block;width:12px;height:12px;border-radius:50%;background:#16a34a}', 88, 340),
  S('in-abs-menu', '<div class="bx"><div class="mn"><i class="dot"></i> Signed in as <b>ada</b> <span class="tag">Pro</span></div></div>', TAG + '.bx{position:relative;height:50px}.mn{position:absolute;right:0;top:0;border:2px solid #111827;padding:8px 12px}.dot{display:inline-block;width:12px;height:12px;border-radius:50%;background:#16a34a}', 74, 300),
  S('in-inline-flex', 'Latest: <span class="c"><i></i><span>Build <span class="pill">42</span> is <b>green</b></span></span> on main', PILL + '.c{display:inline-flex;align-items:center;gap:8px;border:2px solid #111827;padding:4px 10px;border-radius:8px}.c i{width:12px;height:12px;background:#dc2626}', 60, 360),
  S('table-status', '<table class="t"><tr><td>Invoice 1042</td><td><span class="tag">Paid</span> on 3 Dec</td></tr><tr><td><i class="dot"></i> Invoice 1043</td><td>Due in <span class="pill">5 days</span></td></tr></table>', TAG + PILL + '.t{border-spacing:0;width:100%}.t td{padding:4px 8px}.dot{display:inline-block;width:12px;height:12px;border-radius:50%;background:#dc2626}', 89, 360),
  S('table-shrink', `<table class="t"><tr><td>Size ${tag('S')}</td><td><span class="b">-</span> 2 <span class="b">+</span></td></tr><tr><td>Extra large ${tag('XL')}</td><td><span class="b">-</span> 14 <span class="b">+</span></td></tr></table>${R}`, // columns sized by their inline content
    TAG + '.t{border-spacing:0}.t td{padding:4px 8px;border:2px solid #111827}.b{display:inline-block;width:24px;height:24px;background:#dc2626;color:#fff;text-align:center}', 104, 320),

  // ---- opacity, position:relative, visibility, transform
  S('fx-opacity', 'Full <b class="o">half faded words</b>, a <span class="o pl">faded pill</span> and <span class="o b"></span> box', '.o{opacity:.5}.pl{background:#f59e0b;color:#111827;padding:2px 8px;border-radius:6px}.b{display:inline-block;width:20px;height:20px;background:#111827}', 50, 410),
  S('fx-relative-sup', 'E = mc<sup>2</sup>, H<sub>2</sub>O, note<sup>[3]</sup> and <span class="up">lifted</span> text', '.w{font-size:20px;line-height:28px}sup,sub{font-size:75%;line-height:0;position:relative;vertical-align:baseline;color:#dc2626}sup{top:-.5em}sub{top:.25em}.up{position:relative;top:-6px;left:4px;color:#dc2626}', 52, 370),
  S('fx-relative-boxes', `Nudged <i class="ic"></i> icon, <span class="pill up">pill</span> and ${tag('tag')} here`, PILL + TAG + '.ic{display:inline-block;width:16px;height:16px;background:#7c3aed;position:relative;top:3px}.up{position:relative;top:-5px;left:6px}.tag{position:relative;left:-4px;top:4px}', 49, 340),
  S('fx-hidden', 'Step <span class="n">1</span> <span class="n h">2</span> <span class="n rot">3</span> done <span class="x">never shown</span> now', '.n{display:inline-block;width:26px;border-radius:6px;background:#2563eb;color:#fff;text-align:center}.h{visibility:hidden}.x{display:none}.rot{transform:rotate(-20deg)}', 48, 260),

  // ---- form controls in text (needs the forms feature)
  S('form-post', `<div class="post">${head('<input type="checkbox">')}${head('<input type="checkbox" checked>', 'Moderator', '12/29/26 (Tue) 11:02:10 No.2259640')}${QUOTE}</div>`, FORM + POST, 92, 440),
  F('checks', '<div>Size: <label><input type="radio" name="s"> Small</label> <label><input type="radio" name="s" checked> Medium</label> <label><input type="radio" name="s"> Large</label></div><div><label><input type="checkbox" checked> Remember me</label> <label><input type="checkbox"> Send news</label> <a href="#">Help</a></div>', '', 72, 340),
  F('text-input', 'Remind me in <input class="q" value="5"> days and again in <input class="q" value="12"> days, or on <input class="q d" value="Monday"> morning.', '.q{width:36px;font-size:16px}.d{width:80px}', 76),
  F('select', 'Sort by <select><option>Newest first</option></select> and show <select class="n"><option>25</option></select> per page', 'select{font-size:14px;width:116px}.n{width:52px}', 48, 420), // explicit widths: how wide a select wants to be is not the point
  F('button', 'You have unsaved changes. <button>Save</button> or <button>Discard</button>'),
  F('search', '<input class="s" value="inline layout"><button class="go">Search</button> <a href="#">Advanced</a>', '.s,.go{font-size:16px;line-height:24px;padding:4px 10px;border:2px solid #111827;margin:0}.s{width:170px}.go{background:#111827;color:#fff}', 60),
  F('buttons-wrap', each(['Bold', 'Italic', 'Underline', 'Strike', 'Link', 'Quote', 'Code'], (t) => `<button>${t}</button>`), 'button{font-size:14px;line-height:20px;padding:4px 12px;margin:2px;border:0;border-radius:4px;background:#2563eb;color:#fff}', 88, 320),
  F('custom-checkbox', '<label><input type="checkbox" checked> I agree to the <a href="#">terms</a></label> and to the <a href="#">privacy policy</a> of this site', 'input{appearance:none;width:18px;height:18px;margin:0 4px 0 0;border:3px solid #111827;border-radius:4px;background:#16a34a;vertical-align:middle}', 72, 320),
  F('in-flex-row', `<div class="row"><div class="g"><input type="checkbox" checked> Weekly digest <span class="pill">on</span></div><button>Edit</button></div>${R}`, PILL + '.row{display:flex;gap:12px}.g{flex:1}', 54, 320),
];
