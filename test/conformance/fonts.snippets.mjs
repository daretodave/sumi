const W = (name, html, css = '', width = 420, height = 90) => ({ name, width, height, html, css });
const box = 'body{margin:0;background:#fff}.b{display:block;padding:12px;font-size:36px}';
export default [
  W('emoji-basic', '<div class="b">Hello 👋🌍🎉 ❤️ 👨‍👩‍👧 🇯🇵</div>', box),
  W('emoji-skin', '<div class="b">👍🏽 👩🏻‍💻 😀</div>', box),
  W('emoji-heart-vs16', '<div class="b">❤ ❤️ ☺️ ✔️</div>', box),
  W('font-arial', '<div class="b" style="font-family:Arial">Arial: Sphinx of black quartz</div>', box, 520),
  W('font-consolas', '<div class="b" style="font-family:Consolas">Consolas 0O1l</div>', box),
  W('font-serif', '<div class="b" style="font-family:serif">Serif text fox</div>', box),
  W('font-monospace', '<div class="b" style="font-family:monospace">mono 0O1l</div>', box),
  W('font-fallback-cjk', '<div class="b">Mixed 日本語 text</div>', box),
];
