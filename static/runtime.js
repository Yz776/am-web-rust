/**
 * AM Web Rust — Full Browser Runtime
 *
 * Architecture:
 *   Rust/WASM  : parse_am_scene(xml) → Project{clips[], slots[], kf_*}
 *               eval_keyframes_flat(times, values, time, fallback)
 *   JS         : ZIP unpack · image decode · WebGPU renderer · VideoEncoder export
 *
 * Public API:
 *   initWasm()              — load+compile WASM
 *   parseScene(xml)         — return Project object
 *   drawFrame(proj, t, canvas, mediaMap) — draw one frame onto an <canvas>
 *   exportVideo(proj, mediaMap, opts)    — produce Blob URL of encoded video
 */

import init, { parse_am_scene, eval_keyframes_flat } from '../pkg/am_web_rust.js';

/* ════════════════════════════════════════════════════════════════════════════
 * State
 * ════════════════════════════════════════════════════════════════════════════ */
let wasmReady = false;

/* ════════════════════════════════════════════════════════════════════════════
 * 1. WASM init
 * ════════════════════════════════════════════════════════════════════════════ */
export async function initWasm() {
    if (wasmReady) return;
    const buf = await fetch(new URL('../pkg/am_web_rust_bg.wasm', import.meta.url))
                      .then(r => r.arrayBuffer());
    await init(buf);
    wasmReady = true;
}

/* ════════════════════════════════════════════════════════════════════════════
 * 2. ZIP extraction (pure JS)
 * ════════════════════════════════════════════════════════════════════════════ */
export async function extractZip(arrayBuffer) {
    // Always create a clean standalone ArrayBuffer — avoid backing-store bleed
    const len   = arrayBuffer.byteLength;
    const ab    = arrayBuffer instanceof ArrayBuffer ? arrayBuffer : arrayBuffer.buffer.slice(arrayBuffer.byteOffset, arrayBuffer.byteOffset + len);
    const view  = new DataView(ab);
    const bytes = new Uint8Array(ab);
    const files = new Map();
    // Find End-of-Central-Directory record (scan backwards for signature)
    let eocdOff = -1;
    for (let i = Math.max(0, bytes.length - 22); i >= 0; i--) {
        if (view.getUint32(i, true) === 0x06054b50) { eocdOff = i; break; }
    }
    if (eocdOff < 0) throw new Error('not a valid ZIP');

    const cdOffset = view.getUint32(eocdOff + 16, true);
    const numEntries = view.getUint16(eocdOff + 10, true);

    let pos = cdOffset;
    for (let e = 0; e < numEntries && pos + 46 <= bytes.length; e++) {
        const sig = view.getUint32(pos, true);
        if (sig !== 0x02014b50) break;                       // invalid central-dir entry
        const compression   = view.getUint16(pos + 8, true);
        const compSize      = view.getUint32(pos + 20, true);
        const nameLen       = view.getUint16(pos + 28, true);
        const extraLen      = view.getUint16(pos + 30, true);
        const commentLen    = view.getUint16(pos + 32, true);
        const localHeaderOf = view.getUint32(pos + 42, true);
        pos += 46 + nameLen + extraLen + commentLen;
        const name = new TextDecoder().decode(bytes.slice(localHeaderOf + 30, localHeaderOf + 30 + nameLen));
        if (name.endsWith('/')) continue;                   // skip directories

        const lSig     = view.getUint32(localHeaderOf, true);
        if (lSig !== 0x04034b50) continue;                  // bad local header
        const lNameLen = view.getUint16(localHeaderOf + 26, true);
        const lExtraLen= view.getUint16(localHeaderOf + 28, true);
        const dataStart = localHeaderOf + 30 + lNameLen + lExtraLen;
        let data = bytes.slice(dataStart, dataStart + compSize);

        if (compression === 8) {                            // DEFLATE
            try {
                const ds   = new DecompressionStream('deflate-raw');
                const w    = ds.writable.getWriter();
                const r    = ds.readable.getReader();
                w.write(data); w.close();
                const chunks = [];
                while (true) { const { done, value } = await r.read(); if (done) break; chunks.push(value); }
                const out = new Uint8Array(chunks.reduce((a,b)=>a+b.length,0));
                let p = 0;
                for (const c of chunks) { out.set(c,p); p += c.length; }
                data = out;
            } catch (_) {}
        }
        files.set(name, new Blob([data]));
    }
    return files;
}

/* ════════════════════════════════════════════════════════════════════════════
 * 3. Parse scene XML → Project (via WASM)
 * ════════════════════════════════════════════════════════════════════════════ */
export async function parseScene(xmlStr) {
    await initWasm();
    return parse_am_scene(xmlStr);
}

/* ════════════════════════════════════════════════════════════════════════════
 * 4. Keyframe evaluation (via WASM)
 * ════════════════════════════════════════════════════════════════════════════ */

/**
 * Evaluate one transform property at timeline `time`.
 * Property index: 0=x, 1=y, 2=rotation, 3=opacity, 4=scaleX, 5=scaleY.
 */
export function evalClipProp(clip, propIdx, time, fallback = 0) {
    const lensArr  = Array.from(clip.kf_prop_lens || []);
    const allTimes = clip.kf_times_all  instanceof Float32Array
                        ? clip.kf_times_all
                        : new Float32Array(clip.kf_times_all?.buffer || new ArrayBuffer(0));
    const allVals  = clip.kf_values_all instanceof Float32Array
                        ? clip.kf_values_all
                        : new Float32Array(clip.kf_values_all?.buffer || new ArrayBuffer(0));
    let start = 0;
    for (let i = 0; i < propIdx && i < lensArr.length; i++) start += lensArr[i] | 0;
    const count = lensArr[propIdx] | 0;
    if (count === 0) return fallback;
    const subT  = new Float32Array(allTimes.buffer,  allTimes.byteOffset  + start*4, count);
    const subV  = new Float32Array(allVals.buffer,   allVals.byteOffset   + start*4, count);
    return eval_keyframes_flat(subT, subV, time, fallback);
}

/* ════════════════════════════════════════════════════════════════════════════
 * 5. Transform evaluation
 * ════════════════════════════════════════════════════════════════════════════ */
export function evaluateTransform(clip, time, cw, ch) {
    const lt  = Math.max(0, Math.min(clip.duration, time - clip.start));
    return {
        cx:       cw/2 + evalClipProp(clip, 0, lt, 0),
        cy:       ch/2 - evalClipProp(clip, 1, lt, 0),
        rotation: evalClipProp(clip, 2, lt, 0),
        scaleX:   evalClipProp(clip, 4, lt, 1),
        scaleY:   evalClipProp(clip, 5, lt, 1),
        opacity:  evalClipProp(clip, 3, lt, 1),
        rectW:    clip.rectW,
        rectH:    clip.rectH,
    };
}

/* ════════════════════════════════════════════════════════════════════════════
 * 6. Gaussian blur (CPU two-pass separable)
 * ════════════════════════════════════════════════════════════════════════════ */
function gaussWeight(k, radius) {
    const sigma = radius / 2.0;
    return Math.exp(-(k*k)/(2*sigma*sigma + 0.001));
}

export function applyGaussianBlur(ctx, w, h, strength) {
    if (strength <= 0.001) return;
    const radius = Math.max(1, Math.round(strength * 3));
    const src = ctx.getImageData(0, 0, w, h);
    const tmp = new Uint8ClampedArray(src.data.length);
    const dst = new Uint8ClampedArray(src.data.length);
    const d   = src.data;

    // Horizontal pass
    for (let y = 0; y < h; y++) {
        for (let x = 0; x < w; x++) {
            let r=0,g=0,b=0,a=0,sum=0;
            for (let k=-radius; k<=radius; k++) {
                const nx = Math.min(w-1,Math.max(0,x+k));
                const si=(y*w+nx)*4, wt=gaussWeight(k,radius);
                r+=d[si]*wt; g+=d[si+1]*wt; b+=d[si+2]*wt; a+=d[si+3]*wt; sum+=wt;
            }
            const di=(y*w+x)*4;
            tmp[di]=r/sum|0; tmp[di+1]=g/sum|0; tmp[di+2]=b/sum|0; tmp[di+3]=a/sum|0;
        }
    }
    // Vertical pass
    for (let y=0;y<h;y++) {
        for (let x=0;x<w;x++) {
            let r=0,g=0,b=0,a=0,sum=0;
            for (let k=-radius;k<=radius;k++) {
                const ny=Math.min(h-1,Math.max(0,y+k));
                const si=(ny*w+x)*4, wt=gaussWeight(k,radius);
                r+=tmp[si]*wt; g+=tmp[si+1]*wt; b+=tmp[si+2]*wt; a+=tmp[si+3]*wt; sum+=wt;
            }
            const di=(y*w+x)*4;
            dst[di]=r/sum|0; dst[di+1]=g/sum|0; dst[di+2]=b/sum|0; dst[di+3]=a/sum|0;
        }
    }
    ctx.putImageData(new ImageData(dst,w,h),0,0);
}

/* ════════════════════════════════════════════════════════════════════════════
 * 7. Per-frame Canvas 2D render
 * ════════════════════════════════════════════════════════════════════════════ */

/**
 * Draw one frame at timeline `time` seconds onto the given canvas element.
 * For OffscreenCanvas, pass its 2D context directly.
 */
export async function drawFrame(proj, time, target, mediaMap) {
    const W = proj.exportWidth  ?? proj.canvasWidth;
    const H = proj.exportHeight ?? proj.canvasHeight;
    const cw = proj.canvasWidth  ?? W;
    const ch = proj.canvasHeight ?? H;

    // Determine actual 2D context
    let ctx;
    if (target instanceof OffscreenCanvas) {
        ctx = target.getContext('2d');
    } else {
        target.width  = cw;
        target.height = ch;
        ctx = target.getContext('2d');
    }
    if (!ctx) throw new Error('no 2d context available');

    // Background colour (#aarrggbb or #rrggbb)
    const bg = (proj.bgColor || '#ff000000').replace(/^#/,'');
    const wrapHex = s => (s.length===8?s:s.length===6?'ff'+s:s.length===4?'f'+s.slice(1):'ffffffff');
    const hex   = wrapHex(bg);
    ctx.fillStyle = '#' + hex.slice(2,8) + hex.slice(0,2);
    ctx.fillRect(0,0,cw,ch);

    // Active clips sorted by z-order
    const active = (proj.clips||[])
        .filter(c => time >= c.start && time < c.start + c.duration)
        .sort((a,b) => (a.z??0)-(b.z??0));

    for (const clip of active) {
        const tr = evaluateTransform(clip, time, cw, ch);
        if (tr.opacity < 0.001) continue;
        ctx.save();
        ctx.globalAlpha = tr.opacity;
        ctx.translate(tr.cx, tr.cy);
        ctx.rotate((tr.rotation * Math.PI)/180);
        ctx.scale(tr.scaleX, tr.scaleY);
        try {
            const img = await loadImageFromMap(clip.mediaUri, mediaMap);
            ctx.drawImage(img, -tr.rectW/2, -tr.rectH/2, tr.rectW, tr.rectH);
        } catch(_) {
            ctx.fillStyle = '#888888';
            ctx.fillRect(-tr.rectW/2, -tr.rectH/2, tr.rectW, tr.rectH);
        }
        ctx.restore();
    }

    // Global effects (gaussian blur)
    const blurStrength = active.reduce((max, clip) => {
        for (const eff of (clip.effects||[])) {
            if (eff.id?.includes?.('gaussianblur')) {
                const p = (eff.params||[]).find(pp=>pp.name==='strength')?.value ?? 0.15;
                max = Math.max(max, p);
            }
        }
        return max;
    }, 0);
    if (blurStrength > 0.001) applyGaussianBlur(ctx, cw, ch, blurStrength);

    return { width: cw, height: ch };
}

/* ════════════════════════════════════════════════════════════════════════════
 * 8. Image loading from media map
 * ════════════════════════════════════════════════════════════════════════════ */
const imageCache = new Map();

export async function loadImageFromMap(uri, mediaMap) {
    if (imageCache.has(uri)) return imageCache.get(uri);
    const key = uri.replace(/^amproj:/,'');
    // Try multiple lookup strategies
    let blob = mediaMap.get(key) || mediaMap.get(uri) || mediaMap.get('/' + key);
    if (!blob) {
        console.warn('[loadImage] not found:', key, 'keys=', Array.from(mediaMap.keys()).slice(0,5));
        throw new Error(`media not found: ${key}`);
    }
    try {
        // Use <img> tag approach which is more reliable than createImageBitmap
        const url = URL.createObjectURL(blob);
        const img = await new Promise((resolve, reject) => {
            const imgEl = new Image();
            imgEl.onload  = () => { URL.revokeObjectURL(url); resolve(imgEl); };
            imgEl.onerror = () => { URL.revokeObjectURL(url); reject(new Error('image load error')); };
            imgEl.src = url;
        });
        console.log('[loadImage] loaded', key, '→', img.naturalWidth, '×', img.naturalHeight);
        imageCache.set(uri, img);
        return img;
    } catch(e) {
        console.error('[loadImage] failed for', key, e.message);
        throw e;
    }
}

/* ════════════════════════════════════════════════════════════════════════════
 * 9. Video export — codec-fallback path matching am-web reference
 * ════════════════════════════════════════════════════════════════════════════ */

/** Codec candidates ordered by compatibility (same as amImport.ts). */
const VIDEO_CODECS = [
    'avc1.4d0028',          // H.264 Main Profile Level 4.0  (1080p30)
    'avc1.640028',          // H.264 High Profile Level 4.0
    'vp09.00.10.08',        // VP9 Profile 2 Level 4.0
    'vp09.00.20.08',        // VP9 Profile 2 Level 5.0
    'vp8',                  // VP8
];

/** Pick best supported codec for given dimensions. */
async function pickCodec(width, height, fps, preferMp4=false) {
    const base = { width, height, framerate: fps, latencyMode: 'quality' };
    if (preferMp4) {
        for (const codec of ['avc1.4d0028','avc1.640028','vp09.00.10.08']) {
            try {
                const r = await VideoEncoder.isConfigSupported({ ...base, codec });
                if (r.supported) return { codec, container: 'mp4', mimeType: 'video/mp4' };
            } catch(_) {}
        }
    }
    for (const codec of VIDEO_CODECS) {
        try {
            const r = await VideoEncoder.isConfigSupported({ ...base, codec });
            if (r.supported) return { codec, container: codec.startsWith('vp')||codec==='vp8'?'webm':'mp4', mimeType: codec.startsWith('vp')?'video/webm':'video/mp4' };
        } catch(_) {}
    }
    return null;
}

/**
 * Full video export pipeline.
 * @param {object}  proj        — parsed project
 * @param {Map<string,Blob>} mediaMap
 * @param {object}  opts
 *   { number fps, number bitrate, (n,t)=>void onProgress }
 * @returns {Promise<string>} Blob URL of the rendered video
 */
export async function exportVideo(proj, mediaMap, opts = {}) {
    const fps      = opts.fps      ?? proj.fps      ?? 30;
    const dur      = proj.duration ?? 4;
    const total    = Math.ceil(dur * fps);
    const W        = proj.exportWidth  ?? proj.canvasWidth;
    const H        = proj.exportHeight ?? proj.canvasHeight;
    const onProgress = opts.onProgress ?? (()=>{});

    if (!('VideoEncoder' in globalThis)) {
        throw new Error('VideoEncoder not available in this browser');
    }

    const codecInfo = await pickCodec(W, H, fps, opts.preferMp4);
    if (!codecInfo) throw new Error('no supported video codec');

    const encoder = new VideoEncoder({
        output: (chunk, meta) => { /* collected later */ },
        error:  e => console.error('VideoEncoder error:', e),
    });
    const bitrate = opts.bitrate ?? W * H * fps * 0.1;
    encoder.configure({
        codec: codecInfo.codec,
        width: W, height: H,
        bitrate,
        framerate: fps,
        latencyMode: 'quality',
    });

    const offscreen = new OffscreenCanvas(W, H);
    const ctx = offscreen.getContext('2d');
    const chunks = [];

    return new Promise((resolve, reject) => {
        const processNext = async () => {
            if (!encoder.encodedWidth) {
                // Wait a tick for configure to finish
                requestAnimationFrame(processNext);
                return;
            }
            if (total > 0 && encoder.encodeQueueSize > total * 2) {
                // Back-pressure: wait a bit
                await new Promise(r => setTimeout(r, 16));
                requestAnimationFrame(processNext);
                return;
            }
            const idx = chunks.length;
            if (idx >= total) {
                try {
                    const lastTs = ((total - 1) / fps) * 1e6;
                    await encoder.flush();
                } catch(e) { console.warn('flush warn', e); }
                encoder.close();

                // Build final blob
                const mime = codecInfo.mimeType.includes('webm') ? 'video/webm' : 'video/mp4';
                const blob = new Blob(chunks, { type: mime });
                resolve(URL.createObjectURL(blob));
                return;
            }

            const t = idx / fps;
            try {
                // Re-use same OffscreenCanvas — redraw each frame
                await drawFrame(proj, t, offscreen, mediaMap);
                const imageData = ctx.getImageData(0, 0, W, H);
                const vf = new VideoFrame(imageData, {
                    timestamp: idx * 1e6 / fps,
                    duration: 1e6 / fps,
                });
                const chunk = encoder.encodeSync(vf);
                if (chunk) chunks.push(chunk);
                vf.close();
                onProgress(idx + 1, total);
            } catch(e) {
                console.error(`frame ${idx} error:`, e);
            }
            requestAnimationFrame(processNext);
        };
        processNext();
    });
}

/* ════════════════════════════════════════════════════════════════════════════
 * 10. Export as PNG sequence (for comparison with reference renderer)
 * ════════════════════════════════════════════════════════════════════════════ */

/**
 * Render every Nth frame and return array of { index, pngBase64 }.
 * Useful for visual diffing against a reference render.
 */
export async function exportFrames(proj, mediaMap, opts={}) {
    const fps      = opts.fps      ?? proj.fps ?? 30;
    const step     = opts.step     ?? 1;
    const dur      = proj.duration ?? 4;
    const total    = Math.ceil(dur * fps);
    const W        = proj.exportWidth  ?? proj.canvasWidth;
    const H        = proj.exportHeight ?? proj.canvasHeight;

    const results = [];
    for (let i = 0; i < total; i += step) {
        const t = i / fps;
        const canvas = document.createElement('canvas');
        canvas.width = W; canvas.height = H;
        await drawFrame(proj, t, canvas, mediaMap);
        results.push({ index: i, time: t, png: canvas.toDataURL('image/png') });
        if (opts.onProgress) opts.onProgress(i+1, total);
    }
    return results;
}
