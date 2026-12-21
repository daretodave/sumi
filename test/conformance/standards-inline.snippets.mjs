// Spaces around inline elements in standards mode ("<i>italic</i> and" must keep the space after the element).
const S = (name, html, css = '', h = 120) => ({ name, width: 480, height: h, html, css: 'html{background:#fff}body{margin:0}' + css, opts: { standards: true } });
export default [
  S('stdi-space-after-inline', '<p>One <i>two</i> three <b>four</b> five <em>six</em> seven.</p>'),
  S('stdi-space-around-padded', '<p>Before <span style="background:#fde68a;padding:2px 6px;border-radius:4px">padded span</span> after the span.</p>'),
  S('stdi-adjacent-inlines', '<p><b>bold</b> <i>italic</i> <u>under</u> <code>code</code> end</p>'),
  S('stdi-no-space', '<p>a<b>b</b>c<i>d</i>e and x <b>y</b>, z <i>w</i>.</p>'),
  S('stdi-link-in-text', '<p>Read the <a href="#">documentation</a> and the <a href="#">changelog</a> for details.</p>'),
  S('stdi-wrap', '<p>A paragraph with <b>bold</b>, <i>italic</i> and a <span style="background:#fde68a;padding:2px 6px;border-radius:4px">padded span</span> that wraps across lines like it would in a browser.</p>', '', 140),
  S('stdi-newlines', '<p>\n  Line one\n  <b>bold</b>\n  line two\n  <span>span</span>\n  end\n</p>'),
];
