# AM Web Rust

Pure-Rust core engine for Alight Motion project rendering in the browser.

## Architecture

```
┌─────────────────────────────────────────────────────┐
│                   Browser (TypeScript)               │
│  ┌──────────────┐   ┌─────────────┐   ┌───────────┐ │
│  │ WebGPU       │   │ WebCodecs   │   │ MediaPool │ │
│  │ Renderer     │   │ Encoder     │   │           │ │
│  └──────┬───────┘   └──────┬──────┘   └─────┬─────┘ │
│         │                  │                │        │
│  ┌──────▼──────────────────▼────────────────▼─────┐ │
│  │            Runtime layer (runtime.ts)          │ │
│  │  - loadAmPackage()  - parseAmXml()            │ │
│  │  - evalKeyframes()  - exportVideo()            │ │
│  └──────────────────┬─────────────────────────────┘ │
└─────────────────────┼───────────────────────────────┘
                      │ WebAssembly
┌─────────────────────▼───────────────────────────────┐
│              Rust Core (WASM)                        │
│  • xml.rs        — minimal XML parser              │
│  • time.rs       — cubic bezier, easing, keyframes │
│  • types.rs      — Project, Layer, Clip, etc.      │
│  • am_import.rs  — AM scene → Project conversion   │
└─────────────────────────────────────────────────────┘
```

**Why Rust?**  
The XML parser, bezier math, and keyframe interpolation run inside the WASM
module — they're deterministic, fast, and share zero allocation overhead with
the JS garbage collector. The GPU and codec parts stay in TypeScript because
WebGPU and WebCodecs APIs are JS-only.

## Build

```bash
# Install wasm-pack if you don't have it:
cargo install wasm-pack

# Build WASM
wasm-pack build --target web --out-dir pkg

# Serve locally
python3 -m http.server 8080 --directory .
# or use any static server pointing at static/
```

## Test

```bash
# Run WASM unit tests in browser
wasm-pack test --headless --chrome

# Or run with node (no browser API needed for pure math tests)
cargo test --lib
```

## Usage (TypeScript)

```typescript
import init from './pkg/am_web_rust.js';
import { loadAmPackage, exportVideo } from './src/runtime.ts';

await init();
const pkg = await loadAmPackage(zipBytes);
const result = await exportVideo({
  project: /* parsed from XML */,
  media: { 'amproj:photo.png': blob },
  width: 1080, height: 1920,
  fps: 30, format: 'webm',
});
// result.blob is the exported video
```

## Current status

- ✅ XML parser (pure Rust, no DOM)
- ✅ Cubic-bezier & named easing (AM precision, 32-bit float exact match)
- ✅ Keyframe evaluation (binary search + easing interpolation)
- ✅ AM scene importer (layers, clips, transforms)
- ⏳ WebGPU renderer (skeleton in runtime.ts — full shader pipeline TBD)
- ⏳ MP4 muxing (VP9/WebM working, H.264 via WebCodecs needs encoder support check)
- ❌ Effect shaders (port pending — ~8K lines of GLSL)

## License

MIT
