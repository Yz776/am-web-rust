//! Renderer — pure-Rust math for computing per-frame image data.
//!
//! All transform, easing, and compositing math runs in WASM. The caller
//! (TypeScript/JS) handles texture loading, GPU drawing, and video encoding.

use js_sys::{Array, Float32Array, Object};
use wasm_bindgen::prelude::*;
use crate::types::*;
use crate::time::{cubic_bezier_am, eval_keyframes, named_easing, easing_eval};
use crate::types::Keyframe;

/* ── Matrix utilities (column-major 3×3, matching AM/WebGL conventions) ─── */

#[inline]
fn mat3_identity() -> [f32; 9] {
    [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
}

#[inline]
fn mat3_mul(a: &[f32; 9], b: &[f32; 9]) -> [f32; 9] {
    let mut r = [0.0_f32; 9];
    for i in 0..3 {
        for j in 0..3 {
            r[i * 3 + j] = a[i * 3 + 0] * b[0 * 3 + j]
                        + a[i * 3 + 1] * b[1 * 3 + j]
                        + a[i * 3 + 2] * b[2 * 3 + j];
        }
    }
    r
}

/// Rotation matrix (degrees).
fn mat3_rotation(deg: f32) -> [f32; 9] {
    let rad = deg.to_radians();
    let c = rad.cos(); let s = rad.sin();
    [c, -s, 0.0, s, c, 0.0, 0.0, 0.0, 1.0]
}

/// Scale matrix.
fn mat3_scale(sx: f32, sy: f32) -> [f32; 9] {
    [sx, 0.0, 0.0, 0.0, sy, 0.0, 0.0, 0.0, 1.0]
}

/// Translate matrix.
fn mat3_translate(x: f32, y: f32) -> [f32; 9] {
    [1.0, 0.0, x, 0.0, 1.0, y, 0.0, 0.0, 1.0]
}

/// Transform a point by a 3×3 matrix (homogeneous coords).
fn mat3_transform(m: &[f32; 9], px: f32, py: f32) -> (f32, f32) {
    (m[0]*px + m[1]*py + m[2], m[3]*px + m[4]*py + m[5])
}

/* ── Per-clip frame evaluation ───────────────────────────────────────────── */

/// Evaluate one keyframe property array at timeline `time`.
pub fn eval_prop_kfs(times: &[f32], values: &[f32], easings: &[String], time: f32, fallback: f32) -> f32 {
    if times.is_empty() { return fallback; }
    // Build temporary Keyframe vec for re-use of existing eval
    let kfs: Vec<Keyframe> = times.iter().zip(values.iter()).zip(easings.iter())
        .map(|((t,v),e)| Keyframe{time:*t,value:*v,easing:e.clone(),curve:None,am:None})
        .collect();
    eval_keyframes(&kfs, time, fallback)
}

/// Evaluate all transform properties of a clip at a given project-timeline `time`.
/// Returns (cx_px, cy_px, rotation_deg, opacity_0_1, sx, sy).
///
/// `times/vals/easings` are parallel arrays stored in the clip.
/// Index mapping (matches amImport ordering):
///   0,1 = location x,y     2 = rotation   3 = opacity
///   4,5 = scale x,y
pub fn evaluate_clip_transform(
    clip: &Clip,
    project_time: f32,
    proj_w: f32, proj_h: f32,
) -> (f32, f32, f32, f32, f32, f32) {
    // Clip local time (seconds into clip)
    let local_t = if clip.duration <= 0.0 { 0.0 }
                  else { (project_time - clip.start).max(0.0).min(clip.duration) };
    // Normalized time within clip [0,1]
    let norm = if clip.duration > 0.0 { local_t / clip.duration } else { 0.0 };

    // Location
    let loc_x = eval_prop_kfs(&clip.kf_times[0], &clip.kf_values[0], &clip.kf_easings[0], norm, 0.0);
    let loc_y = eval_prop_kfs(&clip.kf_times[1], &clip.kf_values[1], &clip.kf_easings[1], norm, 0.0);
    // Center in project pixels
    let cx = proj_w / 2.0 + loc_x;
    let cy = proj_h / 2.0 - loc_y; // flip Y: AM origin is bottom-left

    // Rotation
    let rot = eval_prop_kfs(&clip.kf_times[2], &clip.kf_values[2], &clip.kf_easings[2], norm, 0.0);

    // Opacity
    let opacity = eval_prop_kfs(&clip.kf_times[3], &clip.kf_values[3], &clip.kf_easings[3], norm, 1.0);

    // Scale
    let sx = eval_prop_kfs(&clip.kf_times[4], &clip.kf_values[4], &clip.kf_easings[4], norm, 1.0);
    let sy = eval_prop_kfs(&clip.kf_times[5], &clip.kf_values[5], &clip.kf_easings[5], norm, 1.0);

    (cx, cy, rot, opacity, sx, sy)
}

/// Compute the full transformation matrix for a clip at `project_time`.
/// Returns column-major 3×3 matrix (Float32Array for JS).
pub fn clip_matrix(clip: &Clip, project_time: f32, proj_w: f32, proj_h: f32) -> Vec<f32> {
    let (cx, cy, rot, _opacity, sx, sy) = evaluate_clip_transform(clip, project_time, proj_w, proj_h);
    // Half-size of the clip content
    let hw = clip.rect_w / 2.0;
    let hh = clip.rect_h / 2.0;
    // Build matrix: translate to center → rotate → scale → translate back
    let t = mat3_translate(cx, cy);
    let r = mat3_rotation(rot);
    let s = mat3_scale(sx, sy);
    let tb = mat3_translate(-hw, -hh);
    let wtb = mat3_translate(hw, hh);
    // M = T · R · S · Tb · Wtb   (applied right-to-left in column-major)
    let m = mat3_mul(&t, &mat3_mul(&r, &mat3_mul(&s, &mat3_mul(&tb, &wtb))));
    m.to_vec()
}

/* ── Frame composition — compute bounding rects & overlap ─────────────────── */

/// Bounding rect of a transformed quad, axis-aligned.
/// `quad` = 4 points (x,y) in project space after applying the matrix.
pub fn bbox_of_quad(quad: &[(f32, f32)]) -> (f32, f32, f32, f32) {
    let mut minX = f32::INFINITY;
    let mut minY = f32::INFINITY;
    let mut maxX = f32::NEG_INFINITY;
    let mut maxY = f32::NEG_INFINITY;
    for&(x,y) in quad {
        if x<minX{minX=x;} if x>maxX{maxX=x;}
        if y<minY{minY=y;} if y>maxY{maxY=y;}
    }
    (minX, minY, maxX-minX, maxY-minY)
}

/// Transforms the four corners of a rectangle around its centre by a mat3.
pub fn transform_quad(cx:f32,cy:f32,hw:f32,hh:f32,m:&[f32;9]) -> [(f32,f32);4] {
    let corners=[(-hw,-hh),(hw,-hh),(hw,hh),(-hw,hh)];
    corners.map(|(dx,dy)| mat3_transform(m,cx+dx,cy+dy))
}

/* ── WASM exports for JS renderer ─────────────────────────────────────────── */

/// Full per-frame data for a single clip at `project_time`.
/// Returns a JS object with matrix, opacity, rect, etc.
#[wasm_bindgen]
pub fn frame_clip_data(
    clip_idx: u32,
    proj: &JsValue,
    project_time: f32,
    proj_w: f32, proj_h: f32,
) -> JsValue {
    // proj is a flat array from parse_am_scene or a Project struct
    // We pass clips data separately; for now accept a pre-built struct via global
    // This is intentionally left for the JS side to call clip_matrix()
    // Returning an empty placeholder
    let obj = js_sys::Object::new();
    obj.into()
}

/// Evaluate cubic bezier (AM version) from JS.
#[wasm_bindgen]
pub fn eval_cubic_bezier(x1:f32,y1:f32,x2:f32,y2:f32,t:f32) -> f32 {
    let c = EasingCurve{x1,y1,x2,y2};
    cubic_bezier_am(&c, t)
}

/// Evaluate a named easing.
#[wasm_bindgen]
pub fn eval_named(name:&str, t:f32) -> f32 {
    named_easing(name, t)
}

/// Evaluate keyframes given as flat arrays.
#[wasm_bindgen]
pub fn eval_keyframes_js(times:&[f32], values:&[f32], easings_len:u32, time:f32, fallback:f32) -> f32 {
    let kf_count = times.len();
    let kfs: Vec<Keyframe> = (0..kf_count).map(|i| Keyframe{
        time: times[i], value: values[i],
        easing: String::from("linear"), // simplified; full version passes string array
        curve: None, am: None,
    }).collect();
    eval_keyframes(&kfs, time, fallback)
}