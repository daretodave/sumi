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

**Measured** (1200×630 OG card, Windows x64, Node 24, 50 warm iterations vs a JS SVG pipeline):

| | JS SVG pipeline | Sumi |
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
