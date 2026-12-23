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
