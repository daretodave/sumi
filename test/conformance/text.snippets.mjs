const W = (name, html, css = '', width = 400, height = 160) => ({ name, width, height, html, css });
const box = 'body{margin:0;background:#fff}.b{display:block;padding:16px;font-size:28px;font-weight:700}';
export default [
  W('text-balance', '<div class="b" style="text-wrap:balance">The quick brown fox jumps over the lazy dog today</div>', box),
  W('text-balance-center', '<div class="b" style="text-wrap:balance;text-align:center">Balanced headline that wraps onto lines</div>', box),
  W('text-nobalance', '<div class="b">The quick brown fox jumps over the lazy dog today</div>', box),
  W('deco-underline-color', '<div class="b" style="text-decoration:underline wavy red">Wavy red</div>', box),
  W('deco-double', '<div class="b" style="text-decoration:underline double blue">Double line</div>', box),
  W('deco-dotted', '<div class="b" style="text-decoration:underline dotted #07c">Dotted text</div>', box),
  W('deco-dashed', '<div class="b" style="text-decoration:underline dashed #07c">Dashed text</div>', box),
  W('deco-overline', '<div class="b" style="text-decoration:overline">Overline text</div>', box),
  W('deco-thick-offset', '<div class="b" style="text-decoration:underline;text-decoration-thickness:4px;text-underline-offset:6px;text-decoration-color:#e0245e">Offset underline</div>', box),
  W('deco-multi', '<div class="b" style="text-decoration:underline overline line-through">All three</div>', box),
  W('text-stroke', '<div class="b" style="font-size:56px;color:transparent;-webkit-text-stroke:2px #111">Outline</div>', box),
  W('text-stroke-fill', '<div class="b" style="font-size:56px;color:#fc0;-webkit-text-stroke:6px #111">Fill</div>', box),
  W('paint-order', '<div class="b" style="font-size:56px;color:#fc0;-webkit-text-stroke:8px #111;paint-order:stroke fill">Fill</div>', box),
  W('tabular-nums', '<div class="b" style="font-variant-numeric:tabular-nums">1111<br>8888</div>', box),
  W('feature-settings', '<div class="b" style="font-feature-settings:\'tnum\' 1, \'zero\' 1">1111 0 O<br>8888</div>', box),
  W('small-caps', '<div class="b" style="font-variant:small-caps">Small Caps Text</div>', box),
  W('per-run-shadow', '<div class="b">plain <span style="text-shadow:3px 3px 0 #f00">shadowed</span> plain</div>', box),
  W('inline-mix', '<div class="b" style="font-weight:400">a <b>bold</b> <i>ital</i> <sup>sup</sup> <small>small</small> <mark>mark</mark> <code>code</code></div>', box),
];
