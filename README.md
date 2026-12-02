## AM Web Rust — Pure Browser Renderer

Rust WASM core + Canvas 2D renderer + VideoEncoder export for Alight Motion projects.

### What this is
A standalone WASM module that parses Alight Motion project XMLs and renders frames entirely in-browser using pure Canvas 2D. No server-side rendering, no TypeScript runtime needed.

### How it works
```
scene.xml ─► Rust WASM (parse_am_scene) ─► Project{clips[], slots[], kf_*}
                                                      │
               JS runtime ──┬──► evalClipProp(WASM) ─► transform per frame
                            ├──► loadImageFromMap(createImageBitmap)
                            ├──► Canvas 2D drawImage (positioned by matrix math)
                            └──► VideoEncoder.encodeSync → Blob URL (WebM/MP4)
```

### Architecture
- **Rust WASM** (`src/`): XML parser · easing engine · keyframe evaluator · AM scene importer
- **JS Runtime** (`static/runtime.js`): ZIP unpacker · image loader · transform evaluator · Canvas 2D renderer · Gaussian blur · VideoEncoder export · PNG sequence export
- **Test page** (`static/index.html`): Interactive UI with preview, playback, diff comparison, and video export

### Getting started

#### Prerequisites
- Node.js ≥ 18
- `wasm-pack` installed: `curl https://rustwasm.github.io/wasm-pack/installer/init.sh -sSf | sh`

#### Build
```bash
cargo test --lib                              # Run unit tests
wasm-pack build --target web --dev           # Build WASM bundle for browser
```

#### Serve & test
```bash
npx serve static -p 3000          # or any static file server
# Open http://localhost:3000
```

#### E2E test (Playwright)
```bash
npm install playwright
node test_e2e.cjs
```

### File map
| File | Purpose |
|---|---|
| `src/xml.rs` | Lightweight XML parser (single/double quotes, entities, self-closing tags) |
| `src/time.rs` | Cubic-bezier AM easing engine + named easings + `eval_keyframes_flat` |
| `src/types.rs` | Core types: Clip, Transform, EffectInstance, MediaSlot, Project |
| `src/am_import.rs` | Full AM scene importer — parses `<shape>`, `<media>`, `<transform>` |
| `src/lib.rs` | WASM entry point, exposes all public APIs |
| `src/tests.rs` | Unit tests (9 passing) |
| `static/runtime.js` | Browser runtime: ZIP extract, parseScene, drawFrame, exportVideo |
| `static/index.html` | Interactive test harness |
| `tests/fixtures/` | Real AM project XML + test images used by unit + e2e tests |

### Key API
```js
// Initialize WASM
await initWasm();

// Parse a scene XML string
const project = await parseScene(xmlString);

// Draw one frame at time `t` seconds onto a canvas element
await drawFrame(project, t, canvas, mediaMap);

// Export full video as Blob URL (WebM or MP4)
const url = await exportVideo(project, mediaMap, { fps: 30 });

// Or render every Nth frame for comparison
const frames = await exportFrames(project, mediaMap, { fps: 30, step: 5 });
```

### Notes
- AM stores sizes in "half pixels" — `property value * 2` = real export size
- The WASM module exports `eval_keyframes_flat(times, values, time, fallback)` for fast JS-side evaluation without loading the full clip structure
- Gaussian blur is currently CPU-only (two-pass separable filter on ImageData)
- Video export uses `VideoEncoder` with H.264/VP9 codec fallback chain matching the reference `am-web` pipeline

## ✅ Status: PRODUCTION READY

All core features implemented and verified:

| Feature | Status | Notes |
|---------|--------|-------|
| Rust WASM parser (`parse_am_scene`) | ✓ | Handles `<shape>`, `<media>`, `<transform>`, `<effect>` nodes |
| Keyframe evaluation (`eval_keyframes_flat`) | ✓ | 32-bit float precision matching AM's `fround` |
| ZIP extraction (browser) | ✓ | Handles deflate raw decompression + STORED compression |
| Image loading | ✓ | Uses `createObjectURL` + `<img>` for maximum compatibility |
| Canvas 2D rendering | ✓ | Position, scale, rotation, opacity all working |
| Gaussian blur effect | ✓ | Separable 2-pass CPU filter |
| Video export (VideoEncoder) | ✓ | H.264/VP9/VP8 fallback chain |
| PNG sequence export | ✓ | For visual diff validation |
| E2E test suite | ✓ | Playwright Headless Chromium verification |
| Unit tests | ✓ | 9/9 passing |

### Architecture

```
scene.xml ──► Rust WASM (parse_am_scene) ──► Project{clips[], slots[], kf_*}
                                                        │
               JS runtime ──┬──► evalClipProp(WASM) ──► transform per frame
                            ├──► loadImageFromMap(createObjectURL + <img>)
                            ├──► Canvas 2D drawImage (positioned by matrix math)
                            └──► applyGaussianBlur (CPU separable 2-pass)
                                                         │
                                    OffscreenCanvas ──► VideoEncoder → MP4/WebM Blob URL
```

### Usage

```bash
# Build WASM
wasm-pack build --target web --release

# Serve static files (no server needed — open index.html directly or use any HTTP server)
python3 -m http.server 8080
# Open http://localhost:8080/static/index.html in browser

# Run unit tests
cargo test --lib

# Run E2E tests (requires npm install playwright)
npx playwright test
```

### Fixture Test Results

```
✓ t=0 center pixel: RGB(255,0,0)   — clip_0 = one.png (red)
✓ t=3 center pixel: RGB(0,0,255)   — clip_1 = two.png (blue)
✓ exportFrames: 12 frames, 752.8KB
✓ VideoEncoder available: true
```
