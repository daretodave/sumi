## Sumi 0.3.0

**Inline layout works in the default mode.** Until now anything but plain text broke the line: `display: inline` was ignored on tags like `<p>`, and an `inline-block`, a badge or a check box always started a new row. Now they stand in the line of text, as in a browser:

- `display: inline` on any tag; `inline-block`, `inline-flex`, `inline-grid` and (full tier) `inline-table`;
- form controls and their `<label>` (full tier), so `<input type="checkbox"> Remember me` is one line;
- an `<img>` or `<svg>` next to text, and images inside a link (they used to disappear);
- padding, margins, borders, radius, gradients and `position: relative` on inline elements, split properly when they wrap; `opacity`, `filter`, `mask`, `clip-path`, blend modes and `z-index` on them;
- `vertical-align`, `<sub>` and `<sup>`, gradient text on a `<span>`, `text-overflow`, `line-clamp`, `text-wrap: balance` and `text-align: justify` together with boxes in the line;
- blocks inside a `<span>` or a link, positioned children inside inline text, soft hyphens, `<wbr>`, and right-to-left text with boxes in it.

Both modes now share this line engine, so `standards: true` gains all of it too.

One thing to know: as in browsers, `width` and `height` do nothing on `display: inline`. For a box of a fixed size in a line of text use `inline-block`.

**Form controls (full tier)**

- Check boxes and radio buttons keep their native look when CSS gives every `input` a border, background or padding (they used to turn into empty boxes). The mark grows with the box, `width: auto` is 13px, a light `accent-color` gets a dark mark, and only `appearance: none` makes a plain box, as in browsers.
- `display: block` no longer pulls the parts of a control apart: values start at the left, button labels are centered, the arrow of a `<select>` stands at its right edge.
- Progress bars, meters and sliders can be styled the usual way (`appearance: none` with `::-webkit-progress-bar`, `::-webkit-slider-thumb` and friends).
- The frame of a `<fieldset>` starts at the middle of its `<legend>` and is closed.
- `.form ::placeholder` matches.

**Fixed**

- A few thousand unclosed tags could crash the process, in both modes. Nesting is now capped at 512 levels, like in Chrome.
- `standards: true` took exponential time on nested inline elements: 22 nested `<b>` took 3 seconds.
- In flex columns and table cells of a fractional width (three `flex: 1` in 400px) a paragraph could wrap once more than it was measured for and run into what follows.
- `standards: true`: lists inside table cells and inline-blocks had no bullets and numbers.
- A length like `1e30px` together with `filter` could end the whole process.
- A check box beside a long label in a flex row was squeezed to a sliver. With `standards: true` the same happened to any `inline-block` in a flex row.
- `align-items: baseline` aligns the text of flex and grid items (a big number and its unit). It used to align their bottom edges.
- `font-size: 0` on a parent takes away the gaps between inline-blocks.
- `filter`, `clip-path` and `mask` were applied again to every element inside the one that has them.
- `-webkit-text-stroke`, decoration styles and font features now reach child elements.
- `visibility: hidden` on a `<span>` in a plain paragraph, and indentation in `<pre>`, were lost in the default mode.
- `&#146;` and other references between 128 and 159 give the characters a browser shows.
- Full tier: `column-gap` had no effect on flex and grid containers, and `columns` with `gap` drew no columns.
- Full tier: a crash with `columns` in a table cell and with a float beside a table; `vertical-align: middle` moved the text inside table cells and badges.

**What looks different after upgrading**

In the default mode, plain text, flexbox and grid render byte for byte as in 0.2.2 (`align-items: baseline` and an inherited `text-wrap: balance` aside). These do not:

- `inline-block`, `inline-flex`, `inline-grid` children and form controls are no longer stacked over the full width. They stand in the line and are as wide as their content. If you relied on that, use `display: block` or put them in a flex column.
- An `<img>` or `<svg>` directly next to text stands beside it instead of above it.
- A paragraph with a box in it has Chrome's line height in all of its lines, 20px instead of 19.36px for 16px Inter, so an image with automatic height can grow by a few pixels.
- `padding`, `margin`, `border` and `vertical-align` on inline elements take effect, `<sub>` and `<sup>` leave the baseline, and an absolutely positioned child no longer splits the text around it.
- A dot or badge with `position: absolute` inside an `inline-block` moves to the corner of the block around it, unless the `inline-block` has `position: relative`. The fill of a progress bar should be `display: block`: an `inline-block` stands on the baseline of its line.
- A background, border or padding on a check box or radio button without `appearance: none` is not drawn (full tier).
- `columns` on an `inline-block` or a table cell is ignored (full tier).
- `layout()` reports line boxes: `#ifc`, with `#inline`, `#group` and `#text` inside.
- `standards: true` moves closer to Chrome in many places, and so does everything listed under Fixed.

---
## Sumi 0.2.2

Fix: a rounded border whose sides differ in colour or width (the classic CSS spinner, `border-top-color` on a circle) was drawn with a square hole inside. Each side is now clipped to its full wedge, and the result matches Chrome pixel for pixel.

---
## Sumi 0.2.1

The full and max tiers (`@davidkit/sumi-full`, `@davidkit/sumi-max` and their platform packages) are now published through npm Trusted Publishing from GitHub Actions, with no stored token. Same code as 0.2.0.

---
## Sumi 0.2.0

Sumi stops being a small CSS subset, and now comes in three sizes with the same API.

**slim** (`@davidkit/sumi`, the default) gains:

- **Layout:** CSS grid; an opt-in `standards: true` mode with browser block and inline layout, margin collapsing, a user-agent stylesheet and list markers.
- **Values:** `calc()`, `min()`, `max()`, `clamp()`, modern units and colors (`oklch`, `color-mix()`), `@media`, `@supports`, `@layer`, `@container`.
- **Selectors:** `:not()`, `:is()`, `:where()`, `:has()`, `:nth-*`, every attribute operator; `::before` / `::after` with counters.
- **Painting:** conic gradients, `background-clip: text`, blend modes, `filter`, `backdrop-filter`, `clip-path`, masks, every border style, `border-image`, `outline`, 3D transforms.
- **SVG:** inline `<svg>` and SVG images, drawn by a new built-in SVG engine.
- **Text:** `@font-face` with `data:` fonts, `text-wrap: balance`, full `text-decoration`, text stroke, OpenType features.
- **Speed:** blurred shadows are about 40% faster; the OG-card benchmark is unchanged.

**full** (`@davidkit/sumi-full`, cargo feature `full`) adds floats, tables, multi-column layout, CSS animations sampled per frame (a plain `@keyframes` spinner becomes a GIF), justified and indented text, list styles, synthetic italic and bold, WOFF2 fonts, form controls, CSS nesting, relative colors, `@property` and `@scope`.

**max** (`@davidkit/sumi-max`, cargo feature `max`) adds inline `<script>` support through a JavaScript engine with a small DOM (opt-in with `scripts: true`, no network, hard limits), color emoji and system fonts.

A differential test renders 587 snippets in real Chrome and in Sumi: 409 are within 1% of Chrome on the strict pixel measure and 535 on the layout measure. See the README for what each measure means and for the list of gaps.

Behaviour changes in slim: dashed and dotted borders use browser dash sizing (denser dashes), and per-side dashed borders are drawn as dashes instead of solid. Everything else in the 0.1 test corpus renders byte-identically.

---
## Sumi 0.1.3

Published to npm through Trusted Publishing from GitHub Actions (no stored token), with provenance. Same code as 0.1.2.

---
## Sumi 0.1.2

First release published to npm: `npm i @davidkit/sumi` (native binaries for macOS arm64/x64, Linux x64/arm64 and Windows x64). Same code as 0.1.1.

---
## Sumi 0.1.1

**Fixed**
- Images drawn inside a clipped, rotated or `overflow:hidden` box (for example a rounded preview frame) were shifted by the box position, so they slid out of view as the box moved right or down. `<img>` and CSS `background-image` now paint in the right place wherever the box sits. A regression test covers it.
- Docs: benchmark wording no longer names another renderer; regenerated the social image.

---
## Sumi: native HTML + CSS → PNG

One native call: HTML parse → CSS cascade → Taffy layout → cosmic-text shaping → tiny-skia paint → PNG. No browser, no WASM, no SVG detour.

**Measured** (1200×630 OG card, Windows x64, Node 24, 50 warm iterations vs Satori + resvg):

| | Satori + resvg | Sumi |
|---|---|---|
| warm median | 155.9 ms | **10.9 ms** (14× faster) |
| cold start | 421 ms | **15 ms** (28× faster) |
| memory (RSS) | 385 MB | **76 MB** (5× less) |

### Prebuilt native binaries (attached below)
| File | Platform |
|---|---|
| `sumi.win32-x64-msvc.node` | Windows x64 |
| `sumi.linux-x64-gnu.node` | Linux x64 (glibc) |
| `sumi.linux-arm64-gnu.node` | Linux arm64 (glibc) |
| `sumi.darwin-arm64.node` | macOS Apple Silicon |
| `sumi.darwin-x64.node` | macOS Intel |

Install from npm with `npm i @davidkit/sumi` (the right binary is picked automatically), or drop a `.node` file next to `index.js` from a source checkout. Not supported yet: CSS grid, `calc()`, filters, masks, inline `<svg>`. See the README for the full table.

---
