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
