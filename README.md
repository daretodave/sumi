<p align="center"><img src="assets/banner.svg" alt="Sumi: HTML & CSS to PNG, natively" width="100%"></p>

<p align="center">
  <a href="https://www.npmjs.com/package/@davidkit/sumi"><img alt="npm" src="https://img.shields.io/npm/v/@davidkit/sumi?logo=npm&color=cb3837"></a>
  <a href="https://github.com/daretodave/sumi/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/daretodave/sumi/ci.yml?branch=main&logo=github&label=CI"></a>
  <a href="LICENSE"><img alt="MIT" src="https://img.shields.io/badge/license-MIT-e8452c"></a>
  <img alt="Rust" src="https://img.shields.io/badge/rust-native-dea584?logo=rust&logoColor=white">
  <img alt="napi-rs" src="https://img.shields.io/badge/napi--rs-3-14151a">
  <img alt="Node" src="https://img.shields.io/badge/node-%E2%89%A518-339933?logo=nodedotjs&logoColor=white">
</p>
<p align="center">
  <img alt="warm render" src="https://img.shields.io/badge/render-11%20ms%20per%20OG%20card-34d399">
  <img alt="vs satori" src="https://img.shields.io/badge/vs%20Satori%2Bresvg-14%C3%97%20faster-7c3aed">
  <img alt="cold start" src="https://img.shields.io/badge/cold%20start-15%20ms-ff7a59">
  <img alt="memory" src="https://img.shields.io/badge/memory-76%20MB%20(5%C3%97%20less)-0ea5e9">
</p>

<p align="center"><b>HTML + CSS in, PNG out, in one native call.</b> No browser, no WASM, no SVG detour.</p>

> **Measured, not marketed.** 1200×630 OG card, Windows 11 x64, Node 24, release build, 50 warm iterations (`node scripts/bench.mjs`):
>
> | | Satori + resvg | **Sumi** | |
> |---|---|---|---|
> | warm median | 155.9 ms | **10.9 ms** | **14× faster** |
> | warm p95 | 234.8 ms | **11.5 ms** | |
> | cold (import + first render) | 421 ms | **15 ms** | **28× faster** |
> | RSS after run | 385 MB | **76 MB** | **5× less** |
>
> Satori's numbers swing between runs on this machine (153–204 ms warm median across runs); Sumi's stay at 11–12 ms. One machine, so treat the ratios as indicative and run the benchmark yourself.

# Sumi

**HTML + CSS subset straight to PNG, in one native call.** A Rust + napi-rs Node module meant as a faster,
dependency-light replacement for Satori + resvg.

```
HTML+CSS --parse--> DOM --cascade--> styles --Taffy--> boxes --paint (tiny-skia)--> PNG Buffer
```

No JS<->WASM hops, no SVG detour, no headless browser. One `renderSync()` / `render()` call.

## Why

Satori emits SVG strings that resvg then rasterizes, with layout in WASM and shaping in another layer. Sumi does
parse -> cascade -> Taffy flexbox layout -> cosmic-text shaping -> tiny-skia painting -> PNG inside a single native
function. On the OG-card workload this is roughly 15x faster warm and 25-30x faster cold with ~5x less memory
(numbers below).

## Install

```bash
npm i @davidkit/sumi
```

```js
import { render } from '@davidkit/sumi'
import { writeFileSync } from 'node:fs'
writeFileSync('card.png', await render('<h1 style="color:tomato">Hello</h1>', { width: 1200, height: 630 }))
```

Prebuilt binaries ship for Windows x64, Linux x64 and arm64 (glibc), macOS arm64 and macOS x64 (attached to every [release](https://github.com/daretodave/sumi/releases)). Anywhere else, or to hack on it, build from source.

## Rust (cargo)

Sumi is also a plain Rust library, published on [crates.io](https://crates.io/crates/sumi-render) as **`sumi-render`** (the library itself is named `sumi`, so you write `use sumi::...`).

```bash
cargo add sumi-render
```

```rust
use sumi::{render_png, Options};

fn main() {
    let html = r#"<div style="display:flex;padding:48px;background:linear-gradient(135deg,#ff7a59,#7c3aed);color:#fff">
        <h1 style="font-size:64px">Hello from Rust</h1></div>"#;
    let png: Vec<u8> = render_png(html, &Options { width: 1200.0, height: Some(630.0), ..Default::default() }).unwrap();
    std::fs::write("card.png", png).unwrap();
}
```

`Options` has `css`, `width`, `height` (`None` = auto), `scale`, `background` and `fonts`. There is also `layout_json(html, &opts)` to inspect the computed box tree. API docs: [docs.rs/sumi-render](https://docs.rs/sumi-render).

| Cargo feature | Default | What it does |
|---|---|---|
| `bundled-font` | yes | Embeds Inter (regular, bold and italics, about 1.3 MB) so text works with zero setup |
| `node` | no | N-API bindings. Only needed to build the npm package yourself |

A **fontless build** is one flag away, which saves about 1.3 MB of binary. You then pass your own fonts through `Options::fonts`:

```toml
sumi-render = { version = "0.1", default-features = false }
```

## Build from source

Requires Node >= 18 and a Rust toolchain (MSVC build tools on Windows):

```bash
npm install
npx napi build --platform --release --features node   # produces index.js, index.d.ts and sumi.<platform>.node
npm test                              # node:test corpus (renders to out/)
cargo test                            # unit tests + the doc example
node scripts/compare.mjs              # fidelity vs the existing Satori pipeline -> out/compare/
node scripts/bench.mjs                # benchmark vs the existing pipeline
```

> The `node` feature (N-API bindings) is opt-in, so plain `cargo build` / `cargo test` work as for any Rust crate. `npm run build` enables it.

## Usage

```js
const { renderSync, render, layout } = require('@daretodave/sumi');

const png = renderSync('<div style="padding:40px;background:#111;color:#fff;font-size:48px">Hello</div>', {
  width: 1200, height: 630, scale: 1, background: '#000',
});
const png2 = await render(html, { css: '.a{color:red}' });   // libuv threadpool
const tree = layout(html, { width: 600 });                    // computed box tree (absolute px), for debugging/tests
```

Remote `<img src="https://...">` is **not** fetched. Inline images as `data:` URIs first (unknown sources render as
empty images).

### Options

| option | type | default | meaning |
|---|---|---|---|
| `css` | string | `''` | extra stylesheet, applied after `<style>` blocks |
| `width` | number | 1200 | CSS px, clamped 16..4000 |
| `height` | number | auto | omit for auto height; if given the root is exactly that tall |
| `scale` | number | 1 | pixel ratio, clamped 0.25..4 |
| `background` | CSS color | transparent | painted behind the content |
| `fonts` | `{name, data: Buffer, weight?, style?}[]` | Inter 400/700 (+italics) bundled | extra static TTF/OTF faces |

## Behavior (Satori-compatible defaults)

- `div/section/article/header/footer/main/nav/aside/ul/ol/li/p/h1-h6/blockquote/figure/body` are `display:flex;
  flex-direction:column` unless the element holds only inline content (text, `span b strong i em u a code small mark
  s br ...`): then it is a text container with inline runs and wrapping. An explicit `display:flex` (or any flex
  container property such as `flex-direction`/`gap`/`align-items`) makes children flex items.
- `box-sizing` is `content-box` and `flex-shrink` is 1, as in CSS (verified: Satori behaves the same).
- UA styles: h1-h6 32/24/19/16/13/11px bold with browser margins, `p` margin 16px 0, `ul/ol` padding-left 24px,
  b/strong bold, i/em italic, u/a underline. No list markers are drawn.
- Inheritable: color, font-*, line-height, letter-spacing, text-align, text-transform, text-decoration (propagates),
  white-space, text-shadow, word-break.
- Whitespace collapses; a single space is kept between inline elements and text.
- Unknown properties and invalid values are ignored; the renderer never throws on malformed HTML/CSS.

## Supported CSS

| area | supported | partial | not yet |
|---|---|---|---|
| display | `flex`, `none`, block-ish tags | `block/inline/inline-block` treated as default flow, `grid` falls back to flex | real `grid`, `table` |
| flex | direction, wrap, justify-content, align-items/self/content, gap/row-gap/column-gap, flex/grow/shrink/basis, order | | |
| box | width/height/min/max (px, %, em, rem, vw, vh), aspect-ratio, margin/padding (incl. auto margins), box-sizing | | `calc()`, `fit-content` keywords |
| position | `relative`, `absolute` + top/right/bottom/left/inset, z-index | `fixed`/`sticky` map to absolute/relative | |
| border | per-side width/color, `solid`, `dashed`, `dotted` (uniform), border-radius (px, %, per-corner, elliptical) | per-side dashed falls back to solid | `double/groove/...`, border-image |
| background | color, multiple layers, `linear-gradient`, `radial-gradient` (+repeating), `url(data:)`, size/position/repeat | `space/round` repeat act as `repeat` | conic-gradient, background-clip/attachment |
| effects | opacity, box-shadow (multiple, blur, spread, inset), text-shadow, transform (translate/scale/rotate/skew/matrix) + transform-origin, overflow hidden/clip (rounded) | | filter, mask, clip-path, blend modes, 3D transforms |
| text | font-family/size/weight/style, line-height, letter-spacing, text-align, text-transform, text-decoration (underline/line-through), white-space, word-break, overflow-wrap, text-overflow: ellipsis, line-clamp, `<br>` | inline-span padding/margin ignored (background is painted) | justify (treated as left), vertical text, bidi beyond shaper defaults, color emoji, variable-font axes, font fallback to system fonts |
| images | `<img src="data:...">` PNG/JPEG/WebP/GIF, width/height attrs, object-fit/position | | remote URLs (pre-inline them), inline `<svg>` (space reserved, not drawn - TODO) |
| selectors | tag, `.class`, `#id`, compound, lists, descendant, `>`, `+`, `~`, `[attr]`, `[attr=v]`, `:first-child`, `:last-child`, specificity + `!important` + source order, custom properties with `var()` | | other pseudo-classes, pseudo-elements, `@media`, `@font-face` |

## Architecture

```
            +-------+   +--------+   +---------+   +----------------------+   +-------------------+
 html,css ->| html  |-> | css    |-> | style   |-> | layout               |-> | paint             |-> PNG
            | parse |   | sheets,|   | cascade,|   | box tree + Taffy     |   | tiny-skia: bg,    |
            | (DOM) |   | select.|   | inherit |   | flexbox; text/image  |   | gradients, shadow,|
            +-------+   +--------+   +---------+   | measure callbacks    |   | border, clip,     |
                                                   +----------+-----------+   | glyph outlines    |
                                                              |               +---------+---------+
                                                       +------v------+                 |
                                                       | text        |<----------------+
                                                       | cosmic-text |   glyph paths (swash outlines)
                                                       +-------------+
```

`src/`: `html.rs` tokenizer/tree builder, `css.rs` values + stylesheet/selectors, `style.rs` cascade and computed
style, `layout.rs` box tree + Taffy, `text.rs` fonts/shaping/line layout, `paint.rs` rasterizer, `gradient.rs`,
`shadow.rs` (shadow parsing + box-blur), `img.rs` (data-URI decode), `node.rs` (napi bindings, feature `node`).
Text is drawn as vector outlines (like resvg does), so it scales and transforms exactly.

### Crates

| crate | version | why |
|---|---|---|
| taffy | 0.17 | flexbox with a leaf-measure callback |
| cosmic-text | 0.19 (no fontconfig) | shaping (harfrust), wrapping, ellipsizing; outlines via swash |
| tiny-skia | 0.12 | AA paths, gradients, masks, compositing |
| csscolorparser | 0.9 | color syntaxes |
| image | 0.25 (png/jpeg/webp/gif only) | decoders |
| png | 0.18 | fast encoder (fast deflate, RGB when opaque) |
| napi / napi-derive | 3.x | bindings |

HTML tokenizer, CSS parser, cascade, shadows and gradients are written from scratch.

## Clean-room statement

Sumi is MIT-licensed and independently written from the CSS specifications and the docs of the crates above.
Satori (vercel/satori, MPL-2.0) is only used as a black-box reference: its public behavior and API were observed
by running it; none of its source was copied or translated. Bundled font: Inter (SIL OFL 1.1, `fonts/OFL.txt`).

## Fidelity vs the existing pipeline

`node scripts/compare.mjs` renders every corpus case with `htmlcsstoimage-free/lib/render.js` (Satori + resvg) and
Sumi, flattens onto white and runs `pixelmatch` (threshold 0.1). Side-by-side/diff PNGs go to `out/compare/`.
Measured on this machine (percentage of mismatched pixels; AA-ignored / AA-counted):

| case | mismatch | notes |
|---|---|---|
| red-box, flex row/column/wrap/gap, absolute, overflow-clip, nested-flex | 0.00% | layout is pixel-identical |
| linear / radial / multi gradients, opacity, transform, translate+skew | 0.00% | |
| box-shadow, inset-shadow | 0.00% / 0.04% (AA counted) | |
| border-radius | 0.00% / 0.09% | |
| border-sides (mixed widths, dashed) | 0.50% | dash pattern differs |
| bg-image-size, stylesheet-cascade, scale-2, auto-height, empty | 0.00% | |
| text-align | 0.04% / 1.79% | sub-pixel glyph placement |
| tpl-pr-banner / tpl-quote / tpl-stat | 0.02% / 0.03% / 0.00% | gallery templates |
| tpl-og-card | 0.29% | |
| text-shadow-decoration | 7.5% | underline thickness/position and blur falloff differ slightly |
| text-heavy | 2.0% | reference drops the space around inline `<span>` in `<p>`; Sumi keeps it |
| img-data-uri | 10.4% | reference ignores `object-fit: cover`; Sumi crops per CSS |
| text-wrap-and-clamp | 3.2% | reference ignores `-webkit-line-clamp` |
| inline-spans | 11.7% | reference stacks mixed text/inline children as column items; Sumi flows them inline per the spec |
| garbage-input | skipped | malformed input; reference paints an unrelated black canvas |

Remaining text differences are mostly sub-pixel glyph positioning (different shaping/rounding paths), which shows up
mainly in the "AA counted" column (e.g. 0.4-1.3% on the gallery templates). Where Sumi differs structurally from the
reference (last four rows) Sumi follows CSS; those are reference quirks, not Sumi regressions. All numbers above are
from one run of the committed corpus (`out/compare/report.md`).

## Benchmark

`node scripts/bench.mjs` - each engine/case in its own child process; cold = module import + first render, warm = 50
subsequent renders (Windows 11, Node 24.18, release build, 1200x630 output):

| case | engine | cold (ms) | warm median (ms) | warm p95 (ms) | RSS after (MB) |
|---|---|---|---|---|---|
| tpl-og-card | satori+resvg | 559 | 203.98 | 302.92 | 355 |
| tpl-og-card | sumi | 15 | 11.34 | 13.20 | 76 |
| text-heavy | satori+resvg | 458 | 167.54 | 183.77 | 454 |
| text-heavy | sumi | 17 | 12.26 | 13.31 | 83 |

The reference's warm numbers vary noticeably between runs on this machine (a previous run measured 153 ms median
for the OG card); Sumi's were stable (~11 ms median, ~30 ms before switching to a fast PNG encoder). Single machine,
single run per configuration; treat the ratios as indicative. Sumi's first call includes building the font database
(about 4 ms) on each worker thread; `render()` calls on the threadpool run in parallel (each thread has its own font
cache).

## Known gaps / roadmap

- `display: grid` (Taffy supports it; style plumbing not done), `calc()`, `@media`, `@font-face`, pseudo-elements
- filters, masks, clip-path, blend modes, conic gradients
- inline `<svg>` (currently reserves its box only), color emoji, variable-font axes, system font fallback
  (only bundled/passed fonts are used; missing glyphs render as .notdef)
- inline-box padding/margin on spans, `text-align: justify`, per-run text-shadow, list markers
- writing-mode, RTL/bidi beyond what the shaper provides
- `line-clamp` uses cosmic-text's ellipsizer: the ellipsis lands at the character where the last line is cut, like
  Chrome, but exact placement can differ by a glyph

## License

MIT. Inter is under the SIL Open Font License 1.1.
