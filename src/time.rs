// Bezier / easing / keyframe evaluation — port of bezier.ts + time.ts + amEasing.ts
use std::f32::consts::PI;
use crate::types::*;
use wasm_bindgen::prelude::*;

const EPS: f32 = 1e-9;

#[inline(always)]
fn fr(x: f32) -> f32 { (x * 65536.0).round() / 65536.0 }

// ── cubic bezier (AM variant, 32-bit float arithmetic) ───────────────────────

fn calc_bezier(u: f32, a: f32, b: f32) -> f32 {
    let qa = fr(fr(1.0 - fr(b * 3.0)) + fr(a * 3.0));
    let qb = fr(fr(b * 3.0) - fr(a * 6.0));
    let qc = fr(a * 3.0);
    let s1 = fr(qa * u);
    let s2 = fr(s1 + qb);
    let s3 = fr(s2 * u);
    fr(s3 + qc) * u
}

fn bezier_slope(u: f32, a: f32, b: f32) -> f32 {
    3.0 * fr(
        fr((1.0 - u).powi(2)) * a
            + fr(2.0 * (1.0 - u) * u) * fr(1.0 - 2.0 * a - b)
            + fr(u.powi(2)) * fr(1.0 - b),
    )
}

fn am_t_for_x(t: f32, p1x: f32, p2x: f32) -> f32 {
    let cx1 = fr(p1x.min(0.95));
    let cx2 = fr(p2x.max(0.05));
    let factor = if t < 0.05 || t > 0.95 { 3.0 } else { 1.0 };
    let max_iter = (factor * 8.0) as usize;
    let mut guess = t;
    let mut prev_slope = 1000.0;
    for i in 0..max_iter {
        let slope = bezier_slope(guess, cx1, cx2);
        if slope == 0.0
            || (i > 2 && (fr(slope - prev_slope)).abs() < 0.01 / factor)
        {
            break;
        }
        let diff = fr(calc_bezier(guess, cx1, cx2) - t);
        let next = fr(guess - fr(diff / slope));
        if (next - guess).abs() < 1e-7 { break; }
        guess = next;
        prev_slope = slope;
    }
    guess
}

/// Evaluate the AM cubic-bezier easing at parameter `t`.
pub fn cubic_bezier_am(curve: &EasingCurve, t: f32) -> f32 {
    let x1 = fr(curve.x1);
    let y1 = fr(curve.y1);
    let x2 = fr(curve.x2);
    let y2 = fr(curve.y2);
    let time = fr(t);
    if x1 == y1 && x2 == y2 { return time; }
    if time >= 0.0 {
        return calc_bezier(am_t_for_x(time, x1, x2), y1, y2);
    }
    let slope = fr(
        (calc_bezier(am_t_for_x(0.01, x1, x2), y1, y2)
            - calc_bezier(am_t_for_x(0.0, x1, x2), y1, y2))
            / 0.01,
    );
    fr(time * slope)
}

// ── named easings ────────────────────────────────────────────────────────────

pub fn named_easing(name: &str, t: f32) -> f32 {
    let t = fr(t);
    match name {
        "linear" => t,
        "easeIn" => t * t * t,
        "easeOut" => { let o = 1.0 - t; 1.0 - o * o * o }
        "easeInOut" => {
            if t < 0.5 { 4.0 * t * t * t }
            else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
        }
        "hold" => 0.0,
        _ => t,
    }
}

// ── AM-specific easings ──────────────────────────────────────────────────────

fn elastic_am(t: f32, step_length: f32, attack: f32, _decay: f32, magnitude: f32) -> f32 {
    let t = fr(t);
    if t <= 0.0 { return 0.0; }
    if t >= 1.0 { return 1.0; }
    let period = step_length;
    let envelope = fr((-attack * t).exp());
    let arg = fr((t - period / (2.0 * PI * attack)) % period);
    let sin_val = (2.0 * PI / period * (t - arg * period)).sin();
    fr(envelope * magnitude * sin_val)
}

fn bounce_am(t: f32, first_step_len: f32, bounciness: f32) -> f32 {
    let t = fr(t);
    if t <= 0.0 { return 0.0; }
    if t >= 1.0 { return 1.0; }
    let mut step = first_step_len;
    let mut acc = 0.0_f32;
    let mut dir = 1.0_f32;
    let mut seg_t = t;
    for _ in 0..10 {
        if seg_t <= step { break; }
        seg_t -= step;
        acc += dir * (1.0 - fr((seg_t / step).powi(2) * bounciness));
        dir = -dir;
        step *= 0.5;
    }
    let h = fr(dir * (1.0 - fr((seg_t / step).powi(2) * bounciness)));
    fr(acc + h)
}

fn cyclic_am(t: f32, step_len: f32, sharpness: f32, skew: f32, decay: f32, _: f32) -> f32 {
    let t = fr(t);
    if t <= 0.0 { return 0.0; }
    if t >= 1.0 { return 1.0; }
    let cycles = (t / step_len).floor();
    let ct = fr((t - cycles * step_len) / step_len);
    let env = fr((1.0 - decay * cycles).max(0.0));
    let base = fr(ct * (1.0 + sharpness * skew) - sharpness * skew * ct * ct)
        .min(1.0)
        .max(0.0);
    fr(env * base)
}

fn step_am(t: f32, step_length: f32, smoothing: f32) -> f32 {
    let t = fr(t);
    let steps = (t / step_length).floor();
    let frac = fr((t - steps * step_length) / step_length);
    fr(steps + (1.0 - smoothing) * frac)
}

fn elastic_step_am(t: f32, step_length: f32, magnitude: f32) -> f32 {
    let t = fr(t);
    let steps = (t / step_length).floor();
    let frac = fr((t - steps * step_length) / step_length);
    fr(steps + magnitude * frac.sin())
}

fn random_am(
    t: f32, freq: f32, mag: f32, seed: f32, atten: f32, warp: f32, tilt: f32,
) -> f32 {
    let t = fr(t);
    let hash = fr(((t * freq + seed).fract() * 127.13).fract());
    fr(t + mag * hash * atten * (1.0 + warp * tilt))
}

fn eval_inner(easing: &AmEasing, t: f32) -> f32 {
    let time = fr(t);
    match easing.kind {
        AmEasingKind::Linear => time,
        AmEasingKind::CubicBezier => {
            if easing.args.len() >= 4 {
                let c = EasingCurve { x1: easing.args[0], y1: easing.args[1], x2: easing.args[2], y2: easing.args[3] };
                cubic_bezier_am(&c, time)
            } else { time }
        }
        AmEasingKind::Elastic => {
            if easing.args.len() >= 4 {
                elastic_am(time, easing.args[0], easing.args[1], easing.args[2], easing.args[3])
            } else { time }
        }
        AmEasingKind::Bounce => {
            if easing.args.len() >= 2 { bounce_am(time, easing.args[0], easing.args[1]) }
            else { time }
        }
        AmEasingKind::Cyclic => {
            if easing.args.len() >= 5 {
                cyclic_am(time, easing.args[0], easing.args[1], easing.args[2], easing.args[3], easing.args[4])
            } else { time }
        }
        AmEasingKind::Step => {
            if easing.args.len() >= 2 { step_am(time, easing.args[0], easing.args[1]) }
            else { time }
        }
        AmEasingKind::ElasticStep => {
            if easing.args.len() >= 2 { elastic_step_am(time, easing.args[0], easing.args[1]) }
            else { time }
        }
        AmEasingKind::Random => {
            if easing.args.len() >= 6 {
                random_am(time, easing.args[0], easing.args[1], easing.args[2], easing.args[3], easing.args[4], easing.args[5])
            } else { time }
        }
        AmEasingKind::Reverse => 1.0 - time, // simplified
    }
}

/// Evaluate an AM easing curve at parameter `t`.
pub fn eval_am_easing(easing: &AmEasing, t: f32) -> f32 {
    eval_inner(easing, t)
}

// ── generic easing evaluator ─────────────────────────────────────────────────

/// Match `name` against a known easing curve and evaluate.
pub fn easing_eval(name: &str, t: f32, curve: Option<&EasingCurve>, am: Option<&AmEasing>) -> f32 {
    if let Some(a) = am { return eval_am_easing(a, t); }
    if let Some(c) = curve { return cubic_bezier_am(c, t); }
    named_easing(name, t)
}

// ── keyframe evaluation ──────────────────────────────────────────────────────

pub fn eval_keyframes(kfs: &[Keyframe], time: f32, fallback: f32) -> f32 {
    if kfs.is_empty() { return fallback; }
    if kfs.len() == 1 { return kfs[0].value; }
    if time <= kfs[0].time { return kfs[0].value; }
    let last = &kfs[kfs.len() - 1];
    if time >= last.time { return last.value; }
    // linear scan (keyframe lists are short)
    let mut i = 0;
    while i < kfs.len() - 2 && kfs[i + 1].time <= time { i += 1; }
    let a = &kfs[i];
    let b = &kfs[i + 1];
    if (time - a.time).abs() <= EPS { return a.value; }
    let span = b.time - a.time;
    if span <= 0.0 { return b.value; }
    let raw = (time - a.time) / span;
    let t = easing_eval(&b.easing, raw.min(1.0).max(0.0), b.curve.as_ref(), b.am.as_ref());
    a.value + (b.value - a.value) * t
}

// ── wasm exports ─────────────────────────────────────────────────────────────

#[wasm_bindgen]
pub fn cubic_bezier_am_wrap(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let c = EasingCurve { x1, y1, x2, y2 };
    cubic_bezier_am(&c, t)
}

#[wasm_bindgen]
pub fn named_easing_wrap(name: &str, t: f32) -> f32 {
    named_easing(name, t)
}

#[wasm_bindgen]
/// Evaluate parallel keyframe arrays. `times`, `values` are same-length float32 arrays.
/// All keyframes use linear easing.
pub fn eval_keyframes_flat(times: &[f32], values: &[f32], time: f32, fallback: f32) -> f32 {
    let kfs: Vec<Keyframe> = times.iter().zip(values.iter())
        .map(|(t, v)| Keyframe {
            time: *t, value: *v,
            easing: "linear".to_string(),
            curve: None, am: None,
        })
        .collect();
    eval_keyframes(&kfs, time, fallback)
}