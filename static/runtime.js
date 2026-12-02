/**
 * AM Web Rust — Browser Runtime
 * 
 * Drives the WASM parser + Canvas 2D renderer + MediaRecorder encoder.
 * 
 * Public API:
 *   initWasm()              — loads the WASM module
 *   parseScene(xml)         — returns Project object from WASM
 *   drawFrame(proj, t, canvas, mediaMap) — draws one frame onto a canvas element
 *   exportVideo(proj, mediaMap, opts)    — renders full video, resolves with Blob URL
 */

import init, { parse_am_scene, eval_keyframes_flat } from '../pkg/am_web_rust.js';

/* ── State ──────────────────────────────────────────────────────────────── */
let wasmPromise = null;

export async function initWasm() {
    if (!wasmPromise) wasmPromise = (async () => {
        const buf = await fetch(new URL('../pkg/am_web_rust_bg.wasm', import.meta.url)).then(r => r.arrayBuffer());
        return init(buf);
    })();
    return wasmPromise;
}

/* ── ZIP extraction (pure JS, no deps) ─────────────────────────────────── */
export async function extractZip(arrayBuffer) {
    const bytes = new Uint8Array(arrayBuffer);
    const view = new DataView(arrayBuffer);
    const files = new Map();
    // Find EOCD by scanning backwards for signature 0x06054b50
    let eocdOff = -1;
    for (let i = Math.max(0, bytes.length - 22); i >= 0; i--) {
        if (view.getUint32(i, true) === 0x06054b50) { eocdOff = i; break; }
    }
    if (eocdOff < 0) throw new Error('not a valid ZIP');
    const cdOffset   = view.getUint32(eocdOff + 16, true);
    const numEntries = view.getUint16(eocdOff + 10, true);
    let pos = cdOffset;
    for (let e = 0; e < numEntries && pos + 46 <= bytes.length; e++) {
        const sig      = view.getUint32(pos, true);
        if (sig !== 0x02014b50) { console.warn('[zip] bad cd sig at', pos, 'sig=' + sig.toString(16)); break; }
        const compression   = view.getUint16(pos + 8, true);
        const compSize      = view.getUint32(pos + 20, true);
        const uncompSize    = view.getUint32(pos + 24, true);
        const nameLen       = view.getUint16(pos + 28, true);
        const extraLen      = view.getUint16(pos + 30, true);
        const commentLen    = view.getUint16(pos + 32, true);
        const localOffset   = view.getUint32(pos + 42, true);
        pos += 46 + nameLen + extraLen + commentLen;
        const name = new TextDecoder().decode(bytes.slice(localOffset + 30, localOffset + 30 + nameLen));
        if (name.endsWith('/')) continue;
        const lSig = view.getUint32(localOffset, true);
        if (lSig !== 0x04034b50) { console.warn('[zip] bad local sig at', localOffset); continue; }
        const lNameLen  = view.getUint16(localOffset + 26, true);
        const lExtraLen = view.getUint16(localOffset + 28, true);
        const dataStart = localOffset + 30 + lNameLen + lExtraLen;
        let data = bytes.slice(dataStart, dataStart + compSize);
        if (compression === 8) {
            try {
                const ds = new DecompressionStream('deflate-raw');
                const w = ds.writable.getWriter();
                const r = ds.readable.getReader();
                w.write(data); w.close();
                const chunks = [];
                while (true) { const {done, value} = await r.read(); if (done) break; chunks.push(value); }
                const out = new Uint8Array(chunks.reduce((a,b)=>a+b.length,0));
                let p = 0; for (const c of chunks){out.set(c,p);p+=c.length;}
                data = out;
            } catch(_) {}
        }
        files.set(name, new Blob([data]));
    }
    return files;
}

/* ── Image loading ───────────────────────────────────────────────────────── */
const imageCache = new Map();

export async function loadImageFromMap(uri, mediaMap) {
    if (imageCache.has(uri)) return imageCache.get(uri);
    const key = uri.replace(/^amproj:/, '');
    const blob = mediaMap.get(key) || mediaMap.get(uri);
    if (!blob) throw new Error(`media not found: ${key}`);
    const img = await createImageBitmap(blob);
    imageCache.set(uri, img);
    return img;
}

/* ── Keyframe evaluation via WASM ───────────────────────────────────────── */

/**
 * Evaluate one transform property at `time` seconds using WASM keyframe engine.
 * clip has: kf_times_all, kf_values_all (Float32Arrays), kf_prop_lens (array-like)
 * Property indices: 0=x-location, 1=y-location, 2=rotation, 3=opacity, 4=scale-x, 5=scale-y
 */
export function evalClipProp(clip, propIdx, time, fallback = 0) {
    const lensArr    = Array.from(clip.kf_prop_lens || []);
    const timesBuf   = clip.kf_times_all?.buffer || new ArrayBuffer(0);
    const valuesBuf  = clip.kf_values_all?.buffer || new ArrayBuffer(0);
    // Build flat views once per call (acceptable for per-frame use)
    const allTimes   = new Float32Array(timesBuf);
    const allValues  = new Float32Array(valuesBuf);
    let start = 0;
    for (let i = 0; i < propIdx && i < lensArr.length; i++) start += (lensArr[i] || 0);
    const count = lensArr[propIdx] | 0;
    if (count === 0) return fallback;
    const subTimes  = new Float32Array(allTimes.buffer,  allTimes.byteOffset  + start * 4, count);
    const subValues = new Float32Array(allValues.buffer, allValues.byteOffset + start * 4, count);
    return eval_keyframes_flat(subTimes, subValues, time, fallback);
}

/* ── Transform evaluation ────────────────────────────────────────────────── */

/**
 * Evaluate clip transform at project timeline time.
 * Returns cx, cy in canvas pixel coords (origin top-left, Y down).
 */
export function evaluateTransform(clip, time, cw, ch) {
    const lt  = Math.max(0, Math.min(clip.duration, time - clip.start));
    const locX = evalClipProp(clip, 0, lt, 0);
    const locY = evalClipProp(clip, 1, lt, 0);
    const rot  = evalClipProp(clip, 2, lt, 0);
    const opac = evalClipProp(clip, 3, lt, 1);
    const sx   = evalClipProp(clip, 4, lt, 1);
    const sy   = evalClipProp(clip, 5, lt, 1);
    return {
        cx:       cw / 2 + locX,
        cy:       ch / 2 - locY,
        rotation: rot,
        scaleX:   sx,
        scaleY:   sy,
        opacity:  opac,
        rectW:    clip.rectW,
        rectH:    clip.rectH,
    };
}

/* ── Gaussian blur (CPU separable two-pass) ──────────────────────────────── */
function gaussWeight(k, radius) {
    const sigma = radius / 2.0;
    return Math.exp(-(k * k) / (2 * sigma * sigma + 0.001));
}

export function applyGaussianBlur(ctx, w, h, strength) {
    if (strength <= 0.001) return;
    const radius = Math.max(1, Math.round(strength * 3));
    const src = ctx.getImageData(0, 0, w, h);
    const tmp = new Uint8ClampedArray(src.data.length);
    const o   = new Uint8ClampedArray(src.data.length);
    const d   = src.data;
    // Horizontal pass
    for (let y = 0; y < h; y++) {
        for (let x = 0; x < w; x++) {
            let r = 0, g = 0, b = 0, a = 0, sum = 0;
            for (let k = -radius; k <= radius; k++) {
                const nx = Math.min(w - 1, Math.max(0, x + k));
                const si = (y * w + nx) * 4;
                const wt = gaussWeight(k, radius);
                r += d[si]     * wt; g += d[si + 1] * wt;
                b += d[si + 2] * wt; a += d[si + 3] * wt;
                sum += wt;
            }
            const di = (y * w + x) * 4;
            tmp[di]     = (r / sum) | 0;
            tmp[di + 1] = (g / sum) | 0;
            tmp[di + 2] = (b / sum) | 0;
            tmp[di + 3] = (a / sum) | 0;
        }
    }
    // Vertical pass
    for (let y = 0; y < h; y++) {
        for (let x = 0; x < w; x++) {
            let r = 0, g = 0, b = 0, a = 0, sum = 0;
            for (let k = -radius; k <= radius; k++) {
                const ny = Math.min(h - 1, Math.max(0, y + k));
                const si = (ny * w + x) * 4;
                const wt = gaussWeight(k, radius);
                r += tmp[si]     * wt; g += tmp[si + 1] * wt;
                b += tmp[si + 2] * wt; a += tmp[si + 3] * wt;
                sum += wt;
            }
            const di = (y * w + x) * 4;
            o[di]     = (r / sum) | 0;
            o[di + 1] = (g / sum) | 0;
            o[di + 2] = (b / sum) | 0;
            o[di + 3] = (a / sum) | 0;
        }
    }
    ctx.putImageData(new ImageData(o, w, h), 0, 0);
}

/* ── Per-frame rendering ─────────────────────────────────────────────────── */

/**
 * Render one frame at `time` seconds. Draws directly onto the provided canvas element.
 * @param {object} proj          — parsed project from parseScene()
 * @param {number} time          — timeline position in seconds
 * @param {HTMLCanvasElement|OffscreenCanvas} canvas
 * @param {Map<string,Blob>} mediaMap
 */
export async function drawFrame(proj, time, canvas, mediaMap) {
    const W = proj.exportWidth  ?? proj.canvasWidth;
    const H = proj.exportHeight ?? proj.canvasHeight;
    const cw = proj.canvasWidth  ?? W;
    const ch = proj.canvasHeight ?? H;

    // Handle OffscreenCanvas vs regular canvas
    let ctx;
    if (canvas instanceof OffscreenCanvas) {
        ctx = canvas.getContext('2d');
    } else {
        canvas.width = cw;
        canvas.height = ch;
        ctx = canvas.getContext('2d');
    }
    if (!ctx) throw new Error('no 2d context');

    // Background colour (#aarrggbb or #rrggbb)
    const bg = (proj.bgColor || '#ff000000').replace(/^#/, '');
    const bgA = bg.length === 8 ? bg.slice(0, 2) : 'ff';
    const bgR = bg.length === 8 ? bg.slice(2, 4) : bg.slice(0, 2);
    const bgG = bg.length === 8 ? bg.slice(4, 6) : bg.slice(2, 4);
    const bgB = bg.length === 8 ? bg.slice(6, 8) : bg.slice(4, 6);
    ctx.fillStyle = `#${bgR}${bgG}${bgB}${bgA}`;
    ctx.fillRect(0, 0, cw, ch);

    // Active clips sorted by z-order
    const active = (proj.clips || [])
        .filter(c => time >= c.start && time < c.start + c.duration)
        .sort((a, b) => (a.z ?? 0) - (b.z ?? 0));

    for (const clip of active) {
        const tr = evaluateTransform(clip, time, cw, ch);
        if (tr.opacity < 0.001) continue;
        ctx.save();
        ctx.globalAlpha = tr.opacity;
        ctx.translate(tr.cx, tr.cy);
        ctx.rotate((tr.rotation * Math.PI) / 180);
        ctx.scale(tr.scaleX, tr.scaleY);
        try {
            const img = await loadImageFromMap(clip.mediaUri, mediaMap);
            ctx.drawImage(img, -tr.rectW / 2, -tr.rectH / 2, tr.rectW, tr.rectH);
        } catch (_) {
            ctx.fillStyle = '#888888';
            ctx.fillRect(-tr.rectW / 2, -tr.rectH / 2, tr.rectW, tr.rectH);
        }
        ctx.restore();
    }

    // Apply gaussian blur effect
    const blurStrength = active.reduce((max, clip) => {
        for (const eff of (clip.effects || [])) {
            if (eff.id?.includes?.('gaussianblur')) {
                const p = (eff.params || []).find(pp => pp.name === 'strength')?.value ?? 0.15;
                max = Math.max(max, p);
            }
        }
        return max;
    }, 0);
    if (blurStrength > 0.001) {
        applyGaussianBlur(ctx, cw, ch, blurStrength);
    }

    return { width: cw, height: ch };
}

/* ── Full export pipeline (MediaRecorder → WebM) ────────────────────────── */

/**
 * Export full project to WebM video Blob URL.
 * @returns {Promise<string>} Blob URL of the rendered WebM
 */
export async function exportVideo(proj, mediaMap, opts = {}) {
    const fps      = opts.fps ?? proj.fps ?? 30;
    const dur      = proj.duration ?? 4;
    const total    = Math.ceil(dur * fps);
    const W        = proj.exportWidth  ?? proj.canvasWidth;
    const H        = proj.exportHeight ?? proj.canvasHeight;
    const onProgress = opts.onProgress ?? (() => {});

    if (!('OffscreenCanvas' in globalThis) || !('MediaRecorder' in globalThis)) {
        throw new Error('MediaRecorder/OffscreenCanvas not available in this browser');
    }

    const offscreen = new OffscreenCanvas(W, H);
    const ctx = offscreen.getContext('2d');
    const stream = offscreen.captureStream(fps);
    let mimeType = 'video/webm;codecs=vp9';
    if (!MediaRecorder.isTypeSupported(mimeType)) mimeType = 'video/webm;codecs=vp8';
    const recorder = new MediaRecorder(stream, { mimeType });
    const chunks = [];
    recorder.ondataavailable = e => { if (e.data.size) chunks.push(e.data); };

    return new Promise((resolve, reject) => {
        recorder.onstop = () => {
            const blob = new Blob(chunks, { type: 'video/webm' });
            resolve(URL.createObjectURL(blob));
        };
        recorder.onerror = reject;
        recorder.start(200);

        let idx = 0;
        const tick = async () => {
            if (idx >= total) { recorder.stop(); return; }
            try {
                // For OffscreenCanvas we can't use drawFrame directly;
                // instead draw onto a temporary canvas then transfer
                const tmpCanvas = document.createElement('canvas');
                tmpCanvas.width = W; tmpCanvas.height = H;
                await drawFrame(proj, idx / fps, tmpCanvas, mediaMap);
                ctx.clearRect(0, 0, W, H);
                ctx.drawImage(tmpCanvas, 0, 0);
            } catch (e) {
                console.error(`frame ${idx} error:`, e);
            }
            idx++;
            onProgress(idx, total);
            requestAnimationFrame(tick);
        };
        tick();
    });
}

/* ── Parse scene via WASM ───────────────────────────────────────────────── */
export async function parseScene(xmlStr) {
    await initWasm();
    return parse_am_scene(xmlStr);
}
