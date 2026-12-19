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
  <img alt="14x faster than a JS SVG pipeline" src="https://img.shields.io/badge/vs%20a%20JS%20SVG%20pipeline-14%C3%97%20faster-7c3aed">
  <img alt="cold start" src="https://img.shields.io/badge/cold%20start-15%20ms-ff7a59">
  <img alt="memory" src="https://img.shields.io/badge/memory-76%20MB%20(5%C3%97%20less)-0ea5e9">
</p>

<p align="center"><a href="https://sumi.kit.dave.blue"><img src="https://hcf.kit.dave.blue/sumi-live.svg" alt="Sumi dancing, with the live render count and total render time" width="560"></a></p>
<p align="center"><sub>Live numbers from the free hosted API that runs on Sumi. <a href="https://sumi.kit.dave.blue">Playground</a> · <a href="https://cdn.kit.dave.blue/sumi/latest/">CDN build</a> · <a href="https://now.hcf.kit.dave.blue">Edge render</a></sub></p>

<p align="center"><b>HTML + CSS in, PNG out, in one call.</b> No browser, no SVG detour. Native in Node and Rust, WebAssembly in the browser and at the edge.</p>

> **Measured, not marketed.** 1200×630 OG card, Windows 11 x64, Node 24, release build, 50 warm iterations (`node scripts/bench.mjs`):
>
> | | JS SVG pipeline | **Sumi** | |
> |---|---|---|---|
> | warm median | 155.9 ms | **10.9 ms** | **14× faster** |
> | warm p95 | 234.8 ms | **11.5 ms** | |
> | cold (import + first render) | 421 ms | **15 ms** | **28× faster** |
> | RSS after run | 385 MB | **76 MB** | **5× less** |
>
> The JS pipeline's numbers swing between runs on this machine (153–204 ms warm median across runs); Sumi's stay at 11–12 ms. One machine, so treat the ratios as indicative and run the benchmark yourself.

<p align="center"><img src="assets/readme/hero.gif" alt="Sumi bobbing next to the words: HTML and CSS to images, GIFs and video. Open source. A small Rust renderer." width="720"></p>

<p align="center">
  <a href="https://sumi.kit.dave.blue"><b>Try it in your browser</b></a> ·
  <a href="https://sumi.kit.dave.blue/#fonts">Font builder</a> ·
  <a href="https://hcf.kit.dave.blue">Free hosted API</a> ·
  <a href="https://hcf.kit.dave.blue/foundry">The Foundry</a> ·
  <a href="https://cdn.kit.dave.blue/sumi/latest/">CDN build</a> ·
  <a href="https://crates.io/crates/sumi-render">crates.io</a>
</p>

## ✨ What you get

| Feature | What it does |
|---|---|
| 🖼 **PNG, GIF and raw frames** | One call renders a PNG. `renderGif` and `renderFrames` animate from `{{t}}` templates (math included), so loops come from HTML and CSS alone. |
| 🧱 **Real layout** | HTML parsing, the CSS cascade, flexbox (Taffy), text shaping (cosmic-text) and painting (tiny-skia) in one pipeline. Gradients, shadows, transforms, rounded clipping, images. |
| ⚡ **Small and quick** | About 11 ms for a 1200×630 card natively, a 15 ms cold start, 76 MB RSS in my benchmark. The browser build is about 670 KB compressed. |
| 🌐 **Runs where you do** | Node (napi, 5 platforms), Rust (`cargo add sumi-render`), the browser (WebAssembly from a CDN), and Cloudflare Workers. |
| 🔤 **Your fonts** | Inter is bundled; add any TTF/OTF, or build an npm package of fonts in the [font builder](https://sumi.kit.dave.blue/#fonts). |
| 📜 **MIT, clean-room** | Written from the CSS specifications and the docs of the crates it builds on. |

## 🖼 See it

Everything below was drawn by Sumi (these are the hcf examples, which run on it):

<p align="center"><a href="https://hcf.kit.dave.blue/templates"><img src="assets/readme/gallery-templates.png" alt="A grid of 50 example images: OG cards, quotes, certificates, receipts, badges, charts and animations" width="100%"></a></p>

<table align="center"><tr>
<td><img src="assets/readme/card-github.png" alt="A link-preview card for a GitHub repo" width="100%"></td>
<td><img src="assets/readme/card-vercel.png" alt="A link-preview card for vercel.com" width="100%"></td>
<td><img src="assets/readme/card-wikipedia.png" alt="A link-preview card for a Wikipedia article" width="100%"></td>
</tr></table>

## 🔧 How it works

```mermaid
flowchart LR
  A[HTML + CSS] --> B[Parse and cascade]
  B --> C[Flexbox layout<br/>Taffy]
  C --> D[Text shaping<br/>cosmic-text]
  D --> E[Paint<br/>tiny-skia]
  E --> F[PNG]
  E --> G[GIF]
  E --> H[Raw frames<br/>for MP4]
```

## 🚀 Use it anywhere

| Where | How |
|---|---|
| **Node** | `npm i @davidkit/sumi` then `import { render } from '@davidkit/sumi'` |
| **Rust** | `cargo add sumi-render` then `sumi::render_png(html, &opts)?` |
| **Browser** | `import Sumi from 'https://cdn.kit.dave.blue/sumi/latest/sumi.js'` then `await Sumi.toDataURL(html, { width: 1200 })` |
| **Edge** | `https://now.hcf.kit.dave.blue/?html=<h1>Hi</h1>&w=600&h=200` (Sumi inside a Rust Worker) |
| **HTTP API** | `POST https://hcf.kit.dave.blue/api/render`, free and with no signup |

---

# Sumi

**HTML + CSS subset straight to PNG, in one native call.** A Rust + napi-rs Node module meant as a faster,
dependency-light alternative to JS SVG pipelines.

```
HTML+CSS --parse--> DOM --cascade--> styles --Taffy--> boxes --paint (tiny-skia)--> PNG Buffer
```

No JS<->WASM hops, no SVG detour, no headless browser. One `renderSync()` / `render()` call. Animated GIFs and raw
video frames come from the same renderer: `renderGif()` / `renderFrames()` (see [Animation](#animation)).

## Why

A typical JS pipeline emits an SVG string that a separate rasterizer then paints, with layout in WASM and shaping in another layer. Sumi does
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
node scripts/bench.mjs                # benchmark vs the existing pipeline
node scripts/bench-gif.mjs            # animated GIF benchmark vs the JS GIF path
```

> The `node` feature (N-API bindings) is opt-in, so plain `cargo build` / `cargo test` work as for any Rust crate. `npm run build` enables it.

## Usage

```js
const { renderSync, render, layout, renderGifSync, renderGif, renderFramesSync, renderFrames } = require('@davidkit/sumi');

const png = renderSync('<div style="padding:40px;background:#111;color:#fff;font-size:48px">Hello</div>', {
  width: 1200, height: 630, scale: 1, background: '#000',
});
const png2 = await render(html, { css: '.a{color:red}' });   // libuv threadpool
const tree = layout(html, { width: 600 });                    // computed box tree (absolute px), for debugging/tests
const gif = await renderGif(html, { width: 600, height: 340, frameCount: 24, fps: 12 }); // animated GIF, {{ t }} placeholders
const { width, height, fps, frames } = renderFramesSync(html, { width: 1280, height: 720, frameCount: 90, fps: 30 }); // raw RGBA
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

Animation functions add `frames`, `frameCount`, `fps` and `loop`: see [Animation](#animation).

## Animation

`renderGif` / `renderGifSync` return an animated GIF, `renderFrames` / `renderFramesSync` return raw RGBA frames. Both
take every option `render` takes, plus the animation options below, and both render **inside one native call**: the
font database is built once per call and shared by all frames (no per-frame JS<->native hop, no SVG detour).

```js
import { renderGif, renderFrames } from '@davidkit/sumi'

// 1. One templated document. {{ expr }} is evaluated per frame in `html` and in `css`.
const html = `<div style="display:flex;width:600px;height:340px;background:#0f172a;align-items:center;justify-content:center">
  <div style="width:{{ 60 + t*140 }}px;height:{{ 60 + t*140 }}px;border-radius:{{ t*60 }}px;
              background:linear-gradient(135deg,#f97316,#ec4899);transform:rotate({{ t*360 }}deg)"></div>
</div>`
const gif = await renderGif(html, { width: 600, height: 340, frameCount: 24, fps: 12 })

// 2. Or explicit HTML per frame.
const gif2 = await renderGif('', { width: 400, height: 200, frames: [frameA, frameB, frameC], fps: 2 })

// 3. Raw frames: { width, height, fps, frames: Buffer[] }, each frame width*height*4 bytes of straight-alpha RGBA.
const clip = await renderFrames(html, { width: 600, height: 340, frameCount: 120, fps: 30 })
```

### Template expressions

`{{ expr }}` where `expr` is arithmetic (`+ - * / %`, parentheses, unary `-`/`+`), numbers, the variables below and the
functions below. Results are rounded to 3 decimals. There is no `eval`: it is a small recursive-descent parser. An
unknown variable/function, a syntax error or a non-finite result (`1/0`, `sqrt(-1)`) throws an `Error` naming the
expression. Braces that do not hold an expression (`{{ }}`, `{{ a:b }}`, a stray `{{`) are left untouched.
Compatible with `fillFrame` in the JS pipeline (`htmlcsstoimage-free/lib/gif.js`).

| name | meaning |
|---|---|
| `t` | progress 0..1 (`i / (n-1)`; 0 for a single frame) |
| `i`, `n` | frame index (0-based) and frame count |
| `s` | seconds (`i / fps`) |
| `pi` | 3.14159... |
| `sin cos abs round floor ceil sqrt min max` | functions (`min`/`max` take 1+ arguments; `round` rounds halves up like `Math.round`) |

Names are case-insensitive. Examples: `{{ t*360 }}`, `{{ sin(t*2*pi)*20 }}`, `{{ min(100, i*12) }}`, `{{ 50 + 50*cos(s*3) }}`.

### Animation options

Everything in the [options table](#options) (`css`, `width`, `height`, `scale`, `background`, `fonts`) plus:

| option | type | default | meaning |
|---|---|---|---|
| `frames` | string[] | - | explicit HTML per frame (GIF 1..=120, raw 1..=600). Overrides `html` and `frameCount`; placeholders still work |
| `frameCount` | number | 24 | frames rendered from the templated `html`; clamped 2..=120 (GIF) / 2..=600 (raw) |
| `fps` | number | 12 | clamped 1..=50 (GIF) / 1..=240 (raw). GIF delays are whole centiseconds, so 12 fps plays at 12.5 fps |
| `loop` | boolean | true | GIF only: loop forever (`false` plays once) |
| `width` | number | **600** | animation default is 600 (not 1200) |

GIF specifics:

- Max **1000 px per side** of output (after `scale`) and 120 frames; larger input throws instead of silently shrinking.
- GIF has no alpha: frames are composited onto `background` (default white; a translucent `background` is composited over white).
- Every frame must have the same size. With auto height a height that changes between frames throws; pass `height`.
- Encoder: frame-delta optimised (each frame after the first is cropped to the changed rectangle and unchanged pixels
  are written transparent), local palettes per frame. Frames with at most 255 colors in the changed area (flat UI
  usually) get an exact palette; otherwise a median-cut quantiser (no dithering, so smooth gradients show some banding).
  Identical consecutive frames are rendered once and cost a 1x1 patch.

Raw frames (`renderFrames`): `background` defaults to transparent (alpha is kept, straight/unpremultiplied); the whole
set must stay under 1 GiB (it throws with advice to render in chunks otherwise).

### Video with ffmpeg

Frames are plain RGBA, so piping them to ffmpeg is a one-liner (not run on the machine this was developed on, which has
no ffmpeg; the flags are standard `rawvideo` input):

```js
// render.mjs:  node render.mjs | ffmpeg -f rawvideo -pix_fmt rgba -s 1280x720 -r 30 -i - -pix_fmt yuv420p -y out.mp4
import { renderFramesSync } from '@davidkit/sumi'
const { frames } = renderFramesSync(html, { width: 1280, height: 720, frameCount: 90, fps: 30, background: '#000' })
for (const f of frames) process.stdout.write(f)
```

Use `-c:v libvpx-vp9 out.webm` for WebM. `yuv420p` needs even dimensions; set `-s` to `width`x`height` as returned.

### Animation benchmark

`node scripts/bench-gif.mjs` renders the same scene (a rotating, growing gradient card with text and a box-shadow on a
gradient stage; `{{ }}` templated) through each engine, each in its own child process; "total" is the median of 5 warm
runs, "cold" is module import + the first GIF. The JS path is `htmlcsstoimage-free/lib/render.js`
`renderImage({format: 'gif'})` (JS layout -> SVG -> rasterizer -> GIF encoder, one frame at a time). Windows 11 x64, Node 24.18,
release build, **a busy machine** (other builds/servers were running):

| size | frames | engine | total (ms) | ms / frame | output | vs JS | cold (ms) | RSS (MB) |
|---|---|---|---|---|---|---|---|---|
| 600x340 | 24 | JS SVG pipeline + gif encoder | 7937 | 330.7 | 221 KB | 1x | 13605 | 459 |
| 600x340 | 24 | sumi renderGifSync | 249 | 10.4 | 290 KB | 31.9x faster | 259 | 56 |
| 600x340 | 24 | sumi renderFramesSync (raw RGBA) | 181 | 7.5 | 19 MB raw | 43.9x faster | 214 | 170 |
| 600x340 | 60 | JS SVG pipeline + gif encoder | 24394 | 406.6 | 555 KB | 1x | 29343 | 951 |
| 600x340 | 60 | sumi renderGifSync | 396 | 6.6 | 784 KB | 61.6x faster | 467 | 60 |
| 600x340 | 60 | sumi renderFramesSync (raw RGBA) | 305 | 5.1 | 47 MB raw | 79.9x faster | 298 | 340 |
| 1000x560 | 24 | JS SVG pipeline + gif encoder | 5771 | 240.5 | 375 KB | 1x | 6490 | 919 |
| 1000x560 | 24 | sumi renderGifSync | 371 | 15.4 | 481 KB | 15.6x faster | 390 | 58 |
| 1000x560 | 24 | sumi renderFramesSync (raw RGBA) | 262 | 10.9 | 51 MB raw | 22.0x faster | 273 | 363 |
| 1000x560 | 60 | JS SVG pipeline + gif encoder | 13193 | 219.9 | 944 KB | 1x | 14281 | 2058 |
| 1000x560 | 60 | sumi renderGifSync | 720 | 12.0 | 1319 KB | 18.3x faster | 739 | 62 |
| 1000x560 | 60 | sumi renderFramesSync (raw RGBA) | 549 | 9.1 | 128 MB raw | 24.0x faster | 549 | 824 |

Treat the ratios as indicative, not exact. Across three runs on this machine the JS path swung between 140 and 410 ms
per frame (e.g. 600x340 / 24 frames: 3.4 s, 8.1 s, 7.9 s) while Sumi's GIF stayed at 5-15 ms per frame (600x340 / 24
frames: 207-250 ms once the quantiser below was in; the first version, with NeuQuant, was 750 ms), so the speed-up is
roughly **15-60x** depending on size and the JS path's mood. Memory: 56-62 MB RSS for GIFs (frames are encoded as they
are rendered) vs 450-2000 MB for the JS path; raw frames are held in memory (about `frames * width * height * 4` bytes).

Size and quality notes, honestly: on this gradient-and-shadow-heavy scene Sumi's GIFs are about 1.3-1.4x *larger* than the
JS path's (290 vs 221 KB at 600x340 / 24 frames) because gifenc quantises to a coarser palette (fewer distinct colors,
longer LZW runs); Sumi keeps finer palettes and the frame-delta trick only helps where pixels actually stay still
(a flat UI with one small moving element produces very small files: a 60px dot sliding across a 600x340 stage is 14 KB for 24 frames). Neither encoder dithers.


## Behavior (defaults)

- `div/section/article/header/footer/main/nav/aside/ul/ol/li/p/h1-h6/blockquote/figure/body` are `display:flex;
  flex-direction:column` unless the element holds only inline content (text, `span b strong i em u a code small mark
  s br ...`): then it is a text container with inline runs and wrapping. An explicit `display:flex` (or any flex
  container property such as `flex-direction`/`gap`/`align-items`) makes children flex items.
- `box-sizing` is `content-box` and `flex-shrink` is 1, as in CSS.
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
`shadow.rs` (shadow parsing + box-blur), `img.rs` (data-URI decode), `anim.rs` (frame-template expression parser), `gifenc.rs` (GIF encoder), `node.rs` (napi bindings, feature `node`).
Text is drawn as vector outlines, so it scales and transforms exactly.

### Crates

| crate | version | why |
|---|---|---|
| taffy | 0.17 | flexbox with a leaf-measure callback |
| cosmic-text | 0.19 (no fontconfig) | shaping (harfrust), wrapping, ellipsizing; outlines via swash |
| tiny-skia | 0.12 | AA paths, gradients, masks, compositing |
| csscolorparser | 0.9 | color syntaxes |
| image | 0.25 (png/jpeg/webp/gif only) | decoders |
| png | 0.18 | fast encoder (fast deflate, RGB when opaque) |
| gif | 0.14 | GIF89a writer + LZW (palettes/quantisation/delta frames are in `src/gifenc.rs`) |
| napi / napi-derive | 3.x | bindings |

HTML tokenizer, CSS parser, cascade, shadows and gradients are written from scratch.

## Clean-room statement

Sumi is MIT-licensed and independently written from the CSS specifications and the docs of the crates above.
No third-party renderer source was copied, translated or adapted: behavior was checked against observable output only. Bundled font: Inter (SIL OFL 1.1, `fonts/OFL.txt`).

## Fidelity vs a reference JS pipeline

Every corpus case is rendered by a reference JS SVG pipeline and by Sumi, flattened onto white and compared with `pixelmatch` (threshold 0.1).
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
| tpl-og-card | JS SVG pipeline | 559 | 203.98 | 302.92 | 355 |
| tpl-og-card | sumi | 15 | 11.34 | 13.20 | 76 |
| text-heavy | JS SVG pipeline | 458 | 167.54 | 183.77 | 454 |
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
