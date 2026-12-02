pub mod types;
pub mod xml;
pub mod time;
pub mod am_import;

#[cfg(test)]
mod tests;

use wasm_bindgen::prelude::*;

// ── Bezier / easing ───────────────────────────────────────────────────────────

#[wasm_bindgen]
pub fn cubic_bezier_am(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let curve = types::EasingCurve { x1, y1, x2, y2 };
    time::cubic_bezier_am(&curve, t)
}

#[wasm_bindgen]
pub fn named_easing(name: &str, t: f32) -> f32 {
    time::named_easing(name, t)
}

/// Evaluate keyframes given as parallel f32 arrays (linear easing only for now).
#[wasm_bindgen]
pub fn eval_keyframes_f32(times: &[f32], values: &[f32], _easings_len: u32, time: f32, fallback: f32) -> f32 {
    let kfs: Vec<types::Keyframe> = times.iter().zip(values.iter())
        .map(|(t, v)| types::Keyframe {
            time: *t, value: *v,
            easing: "linear".to_string(),
            curve: None, am: None,
        })
        .collect();
    time::eval_keyframes(&kfs, time, fallback)
}

// ── AM import ─────────────────────────────────────────────────────────────────

#[wasm_bindgen]
pub fn parse_scene(xml: &str) -> JsValue {
    match am_import::build_project(xml) {
        Ok(proj) => {
            let arr = js_sys::Array::new();
            arr.push(&(proj.canvas_width as i32).into());
            arr.push(&(proj.canvas_height as i32).into());
            arr.push(&(proj.export_width  as i32).into());
            arr.push(&(proj.export_height as i32).into());
            arr.push(&proj.fps.into());
            arr.push(&proj.total_time.into());
            arr.push(&(proj.layers.len() as i32).into());
            arr.into()
        }
        Err(e) => {
            web_sys::console::error_1(&format!("scene parse error: {}", e).into());
            JsValue::NULL
        }
    }
}

#[wasm_bindgen]
pub fn get_template_info(xml: &str) -> JsValue {
    match am_import::get_template_flat(xml) {
        Ok((info, slots)) => {
            let info_arr = js_sys::Array::new();
            for &f in &info { info_arr.push(&JsValue::from(f)); }
            let slots_arr = js_sys::Array::new();
            for slot in &slots {
                let sa = js_sys::Array::new();
                for &f in slot { sa.push(&JsValue::from(f)); }
                slots_arr.push(&sa);
            }
            // Pack into single array: [info_array, slots_array]
            let out = js_sys::Array::new();
            out.push(&info_arr);
            out.push(&slots_arr);
            out.into()
        }
        Err(e) => {
            web_sys::console::error_1(&format!("template parse error: {}", e).into());
            JsValue::NULL
        }
    }
}
