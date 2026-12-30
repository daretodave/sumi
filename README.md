<p align="center"><img src="assets/banner.svg" alt="Sumi: HTML & CSS to PNG, natively" width="100%"></p>

<p align="center">
  <a href="https://www.npmjs.com/package/@davidkit/sumi"><img alt="npm: slim" src="https://img.shields.io/npm/v/@davidkit/sumi?logo=npm&color=34d399&label=slim"></a>
  <a href="https://www.npmjs.com/package/@davidkit/sumi-full"><img alt="npm: full" src="https://img.shields.io/npm/v/@davidkit/sumi-full?logo=npm&color=ff9a5a&label=full"></a>
  <a href="https://www.npmjs.com/package/@davidkit/sumi-max"><img alt="npm: max" src="https://img.shields.io/npm/v/@davidkit/sumi-max?logo=npm&color=e8452c&label=max"></a>
  <a href="https://crates.io/crates/sumi-render"><img alt="crates.io" src="https://img.shields.io/crates/v/sumi-render?logo=rust&color=dea584"></a>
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

<p align="center"><a href="https://sumi.kit.dave.blue"><img src="https://hcf.kit.dave.blue/sumi-live.svg" alt="Sumi dancing, with the live render count and total render time" width="560"></a></p>
<p align="center"><sub>Live numbers from the free hosted API that runs on Sumi. <a href="https://sumi.kit.dave.blue">Playground</a> · <a href="https://cdn.kit.dave.blue/sumi/latest/">CDN build</a> · <a href="https://now.hcf.kit.dave.blue">Edge render</a></sub></p>

<p align="center"><b>HTML + CSS in, PNG out, in one call.</b> No browser, no SVG detour. Native in Node and Rust, WebAssembly in the browser and at the edge.</p>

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

<p align="center"><img src="assets/readme/hero.gif" alt="Sumi bobbing next to the words: HTML and CSS to images, GIFs and video. Open source. A small Rust renderer." width="720"></p>

<p align="center">
  <a href="https://sumi.kit.dave.blue"><b>Try it in your browser</b></a> ·
  <a href="https://sumi.kit.dave.blue/#fonts">Font builder</a> ·
  <a href="https://hcf.kit.dave.blue">Free hosted API</a> ·
  <a href="https://hcf.kit.dave.blue/foundry">The Foundry</a> ·
  <a href="https://cdn.kit.dave.blue/sumi/latest/">CDN build</a> ·
  <a href="https://crates.io/crates/sumi-render">crates.io</a>
</p>

## 📦 One API, three sizes

<p align="center"><img src="assets/readme/tiers.png" alt="Three cards. slim, 3.1 MB: flexbox, grid, gradients, filters, transforms, inline SVG. full, 3.7 MB: adds floats, tables, multi-column, CSS animations, form controls. max, 6.5 MB: adds inline scripts with a small DOM, color emoji and system fonts." width="100%"></p>

```js
import { render } from '@davidkit/sumi'        // slim: cards, social images, most static pages
import { render } from '@davidkit/sumi-full'   // + floats, tables, columns, CSS animations, forms
import { render } from '@davidkit/sumi-max'    // + inline <script>, color emoji, system fonts
```

The API is identical in all three, so moving up a tier is a one-word change. Start with slim; move up when a page
needs something from the next tier. In Rust the same choice is a cargo feature: `--features full` or `--features max`.

### Same HTML, three builds

Each row below is one piece of ordinary HTML and CSS, rendered unchanged by the three published packages. Where a build
does not have a feature you see what it actually draws instead: a table falls apart into stacked text, a float stops
wrapping, emoji become empty boxes.

<p align="center"><img src="assets/readme/tier-compare.png" alt="A grid with one column per build. Tables, floats, multi-column text and form controls render correctly in full and max but not in slim. A bar chart built by an inline script and color emoji with a system font render only in max." width="100%"></p>

### A CSS animation becomes a GIF

With the full tier a plain `@keyframes` animation is sampled once per frame. No template placeholders, no JavaScript:

<p align="center"><img src="assets/readme/tier-animation.gif" alt="Two panels showing the same stylesheet with a spinner, bouncing dots and a progress bar. The slim build draws them still; the full build animates them." width="780"></p>

```js
import { renderGif } from '@davidkit/sumi-full'

const gif = await renderGif('<div class="ring"></div>', {
  css: `.ring{width:64px;height:64px;border-radius:50%;border:8px solid #eee;border-top-color:#e8452c;
         animation:spin 2s linear infinite} @keyframes spin{to{transform:rotate(360deg)}}`,
  width: 200, height: 200, fps: 15, frameCount: 30,   // 30 frames at 15 fps = one 2 s loop
})
```

A still `render()` ignores animations unless you pass `time` (in seconds), so an entrance animation can never leave you
with an invisible card.

<sub>Every picture in this section was drawn by Sumi itself: `node scripts/readme-tiers.mjs` renders the demos with the
three packages and then uses the max build to lay them out.</sub>

## ✨ What you get

| Feature | What it does |
|---|---|
| 🖼 **PNG, GIF and raw frames** | One call renders a PNG. `renderGif` and `renderFrames` animate from `{{t}}` templates (math included), so loops come from HTML and CSS alone. |
| 🧱 **Real layout** | HTML parsing, the CSS cascade, flexbox and grid (Taffy), text shaping (cosmic-text) and painting (tiny-skia) in one pipeline. Gradients, filters, masks, clip paths, 3D transforms, inline SVG, images. |
| 🎯 **Checked against Chrome** | A differential test renders 700 snippets in real Chrome and in Sumi and compares the pixels. See [Conformance](#conformance). |
| 📦 **Three sizes** | slim by default; `full` adds floats, tables, multi-column, CSS animations and form controls; `max` adds JavaScript, emoji and system fonts. See [Build tiers](#build-tiers). |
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
  A -. max tier .-> J[Run inline scripts<br/>Boa + Sumi's DOM]
  J -.-> B
  B --> C[Layout: flexbox, grid, block<br/>Taffy]
  C --> D[Text shaping<br/>cosmic-text]
  D --> E[Paint<br/>tiny-skia]
  E --> F[PNG]
  E --> G[GIF]
  E --> H[Raw frames<br/>for MP4]
```

## 🚀 Use it anywhere

| Where | How |
|---|---|
| **Node** | `npm i @davidkit/sumi` (or `-full`, `-max`) then `import { render } from '@davidkit/sumi'` |
| **Rust** | `cargo add sumi-render` then `sumi::render_png(html, &opts)?` |
| **Browser** | `import Sumi from 'https://cdn.kit.dave.blue/sumi/latest/sumi.js'` then `await Sumi.toDataURL(html, { width: 1200 })` |
| **Edge** | `https://now.hcf.kit.dave.blue/?html=<h1>Hi</h1>&w=600&h=200` (Sumi inside a Rust Worker) |
| **HTTP API** | `POST https://hcf.kit.dave.blue/api/render`, free and with no signup |

---

# Sumi

**HTML + CSS straight to PNG, in one native call.** A Rust + napi-rs Node module meant as a faster,
dependency-light alternative to JS SVG pipelines and to starting a headless browser for one image.

```
HTML+CSS --parse--> DOM --cascade--> styles --Taffy--> boxes --paint (tiny-skia)--> PNG Buffer
```

No JS<->WASM hops, no SVG detour, no headless browser. One `renderSync()` / `render()` call. Animated GIFs and raw
video frames come from the same renderer: `renderGif()` / `renderFrames()` (see [Animation](#animation)).

## Why

A typical JS pipeline emits an SVG string that a separate rasterizer then paints, with layout in WASM and shaping in another layer. Sumi does
parse -> cascade -> Taffy layout (flexbox, grid, block) -> cosmic-text shaping -> tiny-skia painting -> PNG inside a single native
function. On the OG-card workload this is roughly 15x faster warm and 25-30x faster cold with ~5x less memory
(numbers below).

## Build tiers

Sumi comes in three sizes with the same API. The default stays small; the larger tiers add the parts of the web
platform that cost binary size. With default features the output is byte-identical to a build without them (checked
over 620 renders).

| tier | npm | cargo features | download per platform | adds |
|---|---|---|---|---|
| **slim** | `@davidkit/sumi` | default | about 3.1 MB | everything in [Supported CSS](#supported-css) |
| **full** | `@davidkit/sumi-full` | `full` | about 3.7 MB | `float` / `clear`, tables, multi-column layout, CSS animations (`@keyframes` sampled per frame), more text layout (indent, word spacing, list styles, synthetic italic and bold), WOFF2 fonts, form controls, newer CSS syntax (nesting, relative colors, `@property`, `@scope`) |
| **max** | `@davidkit/sumi-max` | `max` | about 6.5 MB | `full` plus a JavaScript engine with a small DOM for inline `<script>`, color emoji and system fonts |

```sh
npm i @davidkit/sumi          # slim
npm i @davidkit/sumi-full
npm i @davidkit/sumi-max

cargo add sumi-render                       # slim
cargo add sumi-render --features full
cargo add sumi-render --features max
```

`sumi::tier()` returns `"slim"`, `"full"` or `"max"` and `sumi::features()` lists the optional features compiled in. Single
features work too, for example `--features table,css-animation`. See [Full and max tiers](#full-and-max-tiers) for what
each area supports and where it still falls short.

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
sumi-render = { version = "0.3", default-features = false }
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
| `time` | number (seconds) | none | **full tier.** Sample CSS animations at this instant. Without it a still image ignores animations (so an entrance animation cannot hide the content); GIF and frame renders sample frame `i` at `i / fps` automatically |
| `scripts` | boolean | `false` | **max tier.** Run inline `<script>` elements against a small DOM before layout. No network, hard limits on loops, nodes and time |
| `standards` | boolean | `false` | browser semantics: user-agent stylesheet, block and inline layout, margin collapsing, list markers (see [Standards mode](#standards-mode)) |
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
`renderImage({format: 'gif'})` (Satori -> SVG -> resvg -> gifenc, one frame at a time). Windows 11 x64, Node 24.18,
release build, **a busy machine** (other builds/servers were running):

| size | frames | engine | total (ms) | ms / frame | output | vs JS | cold (ms) | RSS (MB) |
|---|---|---|---|---|---|---|---|---|
| 600x340 | 24 | satori+resvg+gifenc (JS) | 7937 | 330.7 | 221 KB | 1x | 13605 | 459 |
| 600x340 | 24 | sumi renderGifSync | 249 | 10.4 | 290 KB | 31.9x faster | 259 | 56 |
| 600x340 | 24 | sumi renderFramesSync (raw RGBA) | 181 | 7.5 | 19 MB raw | 43.9x faster | 214 | 170 |
| 600x340 | 60 | satori+resvg+gifenc (JS) | 24394 | 406.6 | 555 KB | 1x | 29343 | 951 |
| 600x340 | 60 | sumi renderGifSync | 396 | 6.6 | 784 KB | 61.6x faster | 467 | 60 |
| 600x340 | 60 | sumi renderFramesSync (raw RGBA) | 305 | 5.1 | 47 MB raw | 79.9x faster | 298 | 340 |
| 1000x560 | 24 | satori+resvg+gifenc (JS) | 5771 | 240.5 | 375 KB | 1x | 6490 | 919 |
| 1000x560 | 24 | sumi renderGifSync | 371 | 15.4 | 481 KB | 15.6x faster | 390 | 58 |
| 1000x560 | 24 | sumi renderFramesSync (raw RGBA) | 262 | 10.9 | 51 MB raw | 22.0x faster | 273 | 363 |
| 1000x560 | 60 | satori+resvg+gifenc (JS) | 13193 | 219.9 | 944 KB | 1x | 14281 | 2058 |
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

- Block tags without a `display` of their own (`div section article header footer main nav aside ul ol li p h1-h6
  blockquote figure body ...`, and unknown tags) are stacked: their parent acts as `display:flex; flex-direction:column`.
  An explicit `display:flex` or `display:grid` (or any flex container property such as `flex-direction`/`gap`/
  `align-items`) makes children flex or grid items.
- An `<img>` or `<svg>` stands in the line when there is text next to it (an icon and its label) or when it is inside an
  inline element such as a link. Between blocks it is a block of its own, without the gap a browser leaves below it.
- Text and inline elements flow in lines and wrap, as in a browser. That covers the usual inline tags (`span b strong i
  em u a code small mark s sub sup ...`) and everything with an inline `display`: `inline` on any tag, `inline-block`,
  `inline-flex`, `inline-grid`, and in the full tier form controls, `<label>` and `inline-table`. Inline elements take
  padding, margins, borders, radius and backgrounds, and boxes in a line follow `vertical-align`.
- Also as in a browser, `width` and `height` have no effect on `display:inline`. For a box of a fixed size inside a line
  of text use `inline-block`.
- An `inline-*` child that sets `align-self`, `flex-grow` or an `auto` margin is placed as a flex item, not in a line.
- `box-sizing` is `content-box` and `flex-shrink` is 1, as in CSS.
- UA styles: h1-h6 32/24/19/16/13/11px bold with browser margins, `p` margin 16px 0, `ul/ol` padding-left 24px,
  b/strong bold, i/em italic, u/a underline. List markers are drawn in standards mode only.
- Inheritable: color, font-*, line-height, letter-spacing, text-align, text-transform, text-decoration (propagates),
  white-space, text-shadow, word-break.
- Whitespace collapses; a single space is kept between inline elements and text.
- Unknown properties and invalid values are ignored; the renderer never throws on malformed HTML/CSS.

### Standards mode

The flex-column default is convenient for cards and is what existing users rely on, so it stays the default. Pass
`standards: true` to lay the document out the way a browser does:

- a user-agent stylesheet (block and inline display types, `body` margin 8px, em-based heading and paragraph margins,
  list padding, link colour) and real `html` / `body` elements whose background fills the canvas;
- block formatting with margin collapsing, `width:auto` fill, `margin:auto` centering, `flow-root`, `display:contents`;
- `<img>` and `<svg>` stand in the line of text like any inline element;
- `ul` / `ol` markers (disc, circle, square, numbers).

Lines of text, `display:flex` and `display:grid` work the same in both modes. (One difference is left: a
paragraph of nothing but text keeps the line height of earlier versions in the default mode, 19.36px for 16px Inter. With
a box in one of its lines, and in standards mode, it is 20px as in Chrome.) `float` / `clear` and tables need the full tier.

## Supported CSS

This table is the **slim** tier, the default build, as of 0.3.0. The [full and max tiers](#full-and-max-tiers) add to it.

| area | supported | partial or not yet |
|---|---|---|
| display | `flex`, `grid`, `none`, `inline`, `inline-block`, `inline-flex`, `inline-grid`; with `standards` also browser block layout with `block`, `flow-root`, `list-item`, and `contents` | `table`, `float`, multi-column (full tier) |
| flex | direction, wrap, justify-content, align-items/self/content, gap, flex/grow/shrink/basis, order | |
| grid | `grid-template-columns/rows` (px, %, fr, auto, min/max-content, `minmax()`, `fit-content()`, `repeat()` with auto-fill/auto-fit, named lines), `grid-template-areas`, `grid-area/row/column` (span, negative and named lines), `grid-auto-flow` (dense), `grid-auto-rows/columns`, justify/align/place items, self and content, the `grid` and `grid-template` shorthands | subgrid, masonry, `calc()` inside track sizes |
| box | width/height/min/max, aspect-ratio, margin/padding (auto margins), box-sizing, logical properties (`inline-size`, `margin-inline`, ...) | |
| values | `calc()`, `min()`, `max()`, `clamp()`, math functions, `env()`; units px, %, em, rem, vw, vh, vmin, vmax, ch, ex, lh, pt, cm, in, dvh...; `var()` with fallbacks; `inherit` / `initial` / `unset`, `all` | `%` inside `calc()` on auto-sized flex children is estimated; `revert` acts as `initial`; `ch` / `ex` are approximations |
| colors | hex (3/4/6/8), named, `rgb()`, `hsl()`, `hwb()`, `lab()`, `lch()`, `oklab()`, `oklch()`, `color()`, `color-mix()`, `light-dark()`, `currentColor` | wide-gamut colors are mapped to sRGB |
| at-rules | `@media` (width, height, aspect-ratio, orientation, resolution, range syntax, and/or/not) against the render size, `@supports`, `@layer`, `@container` size queries, `@font-face` with `data:` sources (TTF, OTF, TTC, WOFF) | `@keyframes` (rendering is static: use the `{{t}}` templates), CSS nesting, `!important` layer reversal, WOFF2, remote font URLs (listed by `font_face_urls()` so you can pre-fetch them) |
| selectors | tag, `.class`, `#id`, `*`, compound, lists, descendant, `>`, `+`, `~`, every attribute operator with `i`/`s` flags, `:not()`, `:is()`, `:where()`, `:has()`, `:nth-child()` (with `of S`), `:nth-of-type()` and the last/only/first variants, `:empty`, `:root`, form-state pseudo-classes, specificity + `!important` + source order | user-state pseudo-classes (`:hover`, `:focus`, ...) never match, by design |
| pseudo-elements | `::before` / `::after` as real boxes; `content` strings, `attr()`, `counter()` / `counters()`, quotes; `counter-reset/increment/set`; `::first-letter` (best effort) | `::first-line`, `::marker` styling, `::selection`, `var()` inside `content` |
| position | `relative`, `absolute`, `fixed` (to the canvas), inset, z-index with stacking contexts and negative z-index | `sticky` acts as `relative`; `fixed` inside a transformed ancestor |
| border | all styles (`solid`, `dashed`, `dotted`, `double`, `groove`, `ridge`, `inset`, `outset`) per side, border-radius (px, %, per-corner, elliptical), `border-image` (gradients and data images; slice, width, outset, repeat modes), `outline` + `outline-offset` | `outline: auto` draws a plain ring |
| background | color, multiple layers, `linear-`, `radial-` and `conic-gradient` (+ repeating, color hints, hard stops), `url(data:)`, size/position (3 and 4 values)/repeat (`space`, `round`), `background-clip` (`text`, `padding-box`, `content-box`), `background-origin`, `image-set()` | gradient interpolation is always sRGB |
| effects | opacity, box-shadow (multiple, blur, spread, inset), text-shadow, `filter` (blur, brightness, contrast, grayscale, hue-rotate, invert, opacity, saturate, sepia, drop-shadow), `backdrop-filter`, `clip-path` (inset, circle, ellipse, polygon, path), `mask-image` (gradients and data images, size/position/repeat/mode/composite), `mix-blend-mode`, `background-blend-mode`, `isolation`, overflow hidden/clip (rounded) | conic gradients as mask images, `mask-clip` / `mask-origin`, SVG filter references (`url(#f)`) on HTML elements |
| transforms | translate/scale/rotate/skew/matrix, the individual `translate` / `rotate` / `scale` properties, 3D (`perspective`, `rotateX/Y`, `rotate3d`, `translate3d`, `matrix3d`, `perspective-origin`, `backface-visibility`, `preserve-3d` with depth sorting) | intersecting 3D planes are not split |
| text | font-family/size/weight/style, the `font` shorthand, line-height, letter-spacing, text-align, text-transform, text-decoration (underline/overline/line-through; solid, double, dotted, dashed, wavy; color, thickness, offset), `-webkit-text-stroke`, `paint-order`, `text-wrap: balance`, white-space, word-break, overflow-wrap, text-overflow: ellipsis, line-clamp, `vertical-align`, `<sub>` / `<sup>`, soft hyphens, `<wbr>`, right-to-left text, `font-feature-settings`, `font-variant-*`, `font-kerning` | `dir` and `direction` (a paragraph runs in the direction of its first letter), `text-indent`, `word-spacing`, automatic hyphenation, variable-font axes, vertical writing, color emoji, system font fallback (only bundled and passed fonts are used) |
| svg | inline `<svg>`, `<img src="data:image/svg+xml,...">` and SVG backgrounds: shapes, paths (all commands), `<use>` / `<symbol>`, gradients, patterns, `clipPath`, masks, strokes and dashes, transforms, `<text>`, `<image>`, basic filters, `currentColor`, `viewBox` + `preserveAspectRatio`, page CSS reaching into the SVG | markers, `textPath`, the less common filter primitives |
| images | `<img src="data:...">` PNG/JPEG/WebP/GIF/SVG, width/height attrs, object-fit/position, `image-rendering: pixelated` | remote URLs (pre-inline them) |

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
style, `layout.rs` box tree + Taffy, `standards.rs` + `inline.rs` line boxes for both modes and browser block layout,
`text.rs` fonts/shaping/plain text, `paint.rs` rasterizer, `gradient.rs`,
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

## Fidelity vs Satori + resvg

Every corpus case is rendered by Satori + resvg and by Sumi, flattened onto white and compared with `pixelmatch` (threshold 0.1).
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

## Full and max tiers

| area | feature | tier | works | not yet |
|---|---|---|---|---|
| floats | `float` | full | `float`, `clear`, text wrapping around floats, clearfix patterns, shrink-to-fit, `shape-outside` (circle, ellipse, inset, polygon). Standards mode only | a float in the middle of a text run is placed after the text before it; `shape-outside` from images |
| tables | `table` | full | the `<table>` family and every `display: table*` value in both modes, auto and fixed layout, `colspan` / `rowspan`, separate and collapsed borders, captions, legacy attributes | `<col>` borders in collapsed mode, `border-style: hidden` |
| multi-column | `multicol` | full | `columns`, `column-count/width/gap/rule/fill`, `column-span: all`, `break-inside` and friends, text continuing across columns | flex, grid and table children are never split; deep nesting; `columns` inside a table cell or an inline-block stays one column |
| CSS animations | `css-animation` | full | `@keyframes`, the `animation` shorthand and longhands, every easing incl. `cubic-bezier()`, `steps()`, `linear()`, interpolation of lengths, colors, transforms, filters, shadows, SVG properties; sampled with the `time` option or per GIF frame | `transition` (a static render has no state change), `animation-timeline`, mismatched 3D transform lists switch discretely |
| text | `text-extra` | full | synthetic italic and bold when the face is missing, `font-synthesis`, `text-indent`, `word-spacing`, `tab-size`, `text-align-last`, list styles (`list-style-type`, position, `<ol start reversed>`) | `::first-line`, `::marker` styling, hyphenation, vertical writing, variable-font axes |
| fonts | `woff2` | full | WOFF2 in `@font-face` `data:` sources and the `fonts` option | font collections |
| form controls | `forms` | full | `<input>` of every common type, `<textarea>`, `<select>`, `<button>`, `<fieldset>`, `<progress>`, `<meter>`, `<details>`, `<dialog open>`, `accent-color`, `appearance: none`, drawn like Chrome's light theme and placed in the line of text | the textarea resize grip, exact date and time icons |
| newer CSS | `css-extra` | full | nesting with `&`, relative color syntax, gradient interpolation spaces (`in oklch`), `@property`, `@scope`, `revert` / `revert-layer`, `@layer` with `!important`, container query units, `style()` queries, `:lang()`, `:dir()`, `zoom` | subgrid, conic gradients as mask images |
| JavaScript | `script` | max | inline classic and module scripts run in document order before layout: `document` queries, node creation and editing, `innerHTML`, `classList`, `style`, `dataset`, timers and promises on a virtual clock, `console` captured (`sumi::script_log()`) | no network (`fetch` does not exist, by design), no layout geometry (`getBoundingClientRect` returns zeros), no `<canvas>`, scripts inserted at runtime do not run |
| emoji | `emoji` | max | color glyphs (COLR v0 layers, CBDT and sbix bitmaps), ZWJ and skin-tone sequences, per-glyph font fallback | COLR v1 gradients (drawn flat); no emoji font is bundled, so pass one in `fonts` or use `system-fonts` |
| system fonts | `system-fonts` | max | the operating system's fonts for named and generic families and for fallback. Native only | not available in WebAssembly |

The JavaScript engine is [Boa](https://github.com/boa-dev/boa); the DOM bindings are Sumi's own. Scripts run with a
loop limit, a recursion limit, a node cap and a wall-clock budget, with no file, network or host access. Treat it as
you would any code execution: it is off unless you pass `scripts: true`.

## Conformance

`scripts/chrome-diff.mjs` renders each snippet in `test/conformance/` twice, in headless Chrome and in Sumi, with the
same Inter font, and compares the pixels with `pixelmatch`. It writes a side-by-side image per snippet (Chrome, Sumi,
difference) so a failure can be looked at, not just counted. It reports two measures:

- **strict** (threshold 0.1): any visible difference counts, including how heavily a glyph's strokes are filled in.
  Chrome on Windows draws small text heavier than tiny-skia does, so a page of 16px body text differs by about 5% here
  even when every line breaks and sits in exactly the same place.
- **layout** (threshold 0.35): tolerates stroke weight, still counts misplaced boxes, different line breaks and wrong
  colors.

```
node scripts/chrome-diff.mjs test/conformance/*.snippets.mjs        (max build)
700 snippets | 443 within 1% of Chrome (strict) | 650 within 1% on the layout measure | 0 errors | median diff 0.35%
```

| snippets for | count | strict, within 1% | layout, within 1% |
|---|---|---|---|
| slim tier areas | 314 | 291 | 304 |
| inline layout in the default mode | 100 | 12 | 98 |
| full tier areas | 251 | 120 | 223 |
| max tier areas | 35 | 20 | 25 |

The inline and full-tier snippets are text-heavy (badges and buttons in sentences, articles around floats, multi-column
text, tables), which is why their strict score is low while their layout score is not. These are snippets we wrote, on one machine and one Chrome version: treat
the numbers as a regression guard and a map of where to look, not as a claim of browser equivalence.

## Known gaps / roadmap

- `<canvas>`, network access from scripts, layout geometry in scripts
- CSS transitions (a single render has no state change), `animation-timeline`
- hyphenation, vertical writing, variable-font axes, `::first-line`, `::marker` styling
- subgrid, COLR v1 emoji gradients, a bundled emoji font
- system font fallback and color emoji need the max tier; missing glyphs render as .notdef otherwise
- small text is drawn lighter than Chrome draws it on Windows (stroke weight, not position)
- `line-clamp` uses cosmic-text's ellipsizer: the ellipsis lands at the character where the last line is cut, like
  Chrome, but exact placement can differ by a glyph

## License

MIT. Inter is under the SIL Open Font License 1.1.
