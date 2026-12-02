//! Unit tests for the Rust core — runs in wasm32 via wasm-bindgen-test.
#![cfg(target_arch = "wasm32")]

use wasm_bindgen_test::*;

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen_test]
fn test_cubic_bezier_identity() {
    // Identity curve: x1==y1 && x2==y2 => output == input
    let result = am_web_rust::cubic_bezier_am(0.25, 0.25, 0.75, 0.75, 0.5);
    assert!((result - 0.5).abs() < 0.01, "identity bezier failed: {}", result);
}

#[wasm_bindgen_test]
fn test_named_easing_linear() {
    let r = am_web_rust::named_easing("linear", 0.7);
    assert!((r - 0.7).abs() < 0.001, "linear easing wrong: {}", r);
}

#[wasm_bindgen_test]
fn test_named_easingEaseIn() {
    let r = am_web_rust::named_easing("easeIn", 0.5);
    let expected = 0.5 * 0.5 * 0.5; // t^3
    assert!((r - expected).abs() < 0.001, "easeIn wrong: {} vs {}", r, expected);
}

#[wasm_bindgen_test]
fn test_eval_keyframes_linear() {
    let times = vec![0.0_f32, 1.0];
    let values = vec![0.0_f32, 1.0];
    let easings = vec!["linear".to_string(), "linear".to_string()];
    let r = am_web_rust::eval_keyframes_f32(&times, &values, &easings, 0.5, 0.0);
    assert!((r - 0.5).abs() < 0.01, "keyframe interp wrong: {}", r);
}

#[wasm_bindgen_test]
fn test_parse_scene() {
    let xml = r#"<?xml version="1.0"?>
<scene width="1080" height="1920" exportWidth="1080" exportHeight="1920" fps="30" totalTime="4000">
  <layer id="l1"><transform location="0,0,0" scale="1,1,1" rotation="0" opacity="1"/></layer>
</scene>"#;
    let result = am_web_rust::parse_scene(xml);
    assert_ne!(result.is_null(), true, "parse_scene returned null");
    // result is a JS array — first element should be canvas width
    use wasm_bindgen::JsValue;
    let arr: js_sys::Array = JsValue::from(result).dyn_into().unwrap();
    assert_eq!(arr.get(0).as_f64().unwrap() as u32, 1080, "canvas width mismatch");
    assert_eq!(arr.get(1).as_f64().unwrap() as u32, 1920, "canvas height mismatch");
    assert_eq!(arr.get(4).as_f64().unwrap(), 30.0, "fps mismatch");
    assert_eq!(arr.get(5).as_f64().unwrap(), 4.0, "totalTime mismatch");
}
