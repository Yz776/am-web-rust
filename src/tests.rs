//! Pure Rust unit tests — no WASM needed.
use crate::time::{cubic_bezier_am, named_easing, eval_keyframes};
use crate::types::{EasingCurve, Keyframe};

#[test]
fn cubic_bezier_identity() {
    let c = EasingCurve { x1: 0.25, y1: 0.25, x2: 0.75, y2: 0.75 };
    let r = cubic_bezier_am(&c, 0.5);
    assert!((r - 0.5).abs() < 0.01, "identity bezier failed: {}", r);
}

#[test]
fn cubic_bezier_quarter() {
    // Standard ease-in-out curve at t=0.5 should be around 0.5
    let c = EasingCurve { x1: 0.42, y1: 0.0, x2: 0.58, y2: 1.0 };
    let r = cubic_bezier_am(&c, 0.5);
    assert!(r > 0.3 && r < 0.7, "quarter bezier out of range: {}", r);
}

#[test]
fn named_easing_linear() {
    assert!((named_easing("linear", 0.7) - 0.7).abs() < 0.001);
}

#[test]
fn named_easing_ease_in() {
    let r = named_easing("easeIn", 0.5);
    assert!((r - 0.125).abs() < 0.001, "easeIn wrong: {} (expected 0.125)", r);
}

#[test]
fn named_easing_ease_out() {
    let r = named_easing("easeOut", 0.5);
    assert!((r - 0.875).abs() < 0.001, "easeOut wrong: {} (expected 0.875)", r);
}

#[test]
fn eval_keyframes_two_points() {
    let kfs = vec![
        Keyframe { time: 0.0, value: 0.0, easing: "linear".into(), curve: None, am: None },
        Keyframe { time: 1.0, value: 1.0, easing: "linear".into(), curve: None, am: None },
    ];
    let r = eval_keyframes(&kfs, 0.5, 0.0);
    assert!((r - 0.5).abs() < 0.01, "keyframe interp wrong: {}", r);
}

#[test]
fn eval_keyframes_before_first() {
    let kfs = vec![
        Keyframe { time: 0.5, value: 1.0, easing: "linear".into(), curve: None, am: None },
    ];
    let r = eval_keyframes(&kfs, 0.0, 99.0);
    assert!((r - 1.0).abs() < 0.01, "before first kf: {}", r);
}

#[test]
fn eval_keyframes_after_last() {
    let kfs = vec![
        Keyframe { time: 0.0, value: 0.0, easing: "linear".into(), curve: None, am: None },
        Keyframe { time: 1.0, value: 1.0, easing: "linear".into(), curve: None, am: None },
    ];
    let r = eval_keyframes(&kfs, 2.0, 99.0);
    assert!((r - 1.0).abs() < 0.01, "after last kf: {}", r);
}

#[test]
fn xml_parse_simple() {
    #[allow(unused_imports)]
    use crate::xml::parse_xml;
    let xml = r#"<scene width="1080" height="1920"><layer id="l1"/></scene>"#;
    let root = parse_xml(xml).unwrap();
    assert_eq!(root.tag, "scene");
    assert_eq!(root.num_attr("width", 0.0), 1080.0);
    let layer = root.child_named("layer").unwrap();
    assert_eq!(layer.attr("id").as_deref(), Some("l1"));
}

#[test]
fn xml_parse_nested() {
    #[allow(unused_imports)]
    use crate::xml::parse_xml;
    let xml = r#"
<scene fps="30">
  <layer>
    <clip start="0" duration="1">
      <keyframe t="0" v="0" e="linear"/>
      <keyframe t="1" v="1" e="easeOut"/>
    </clip>
  </layer>
</scene>"#;
    let root = parse_xml(xml).unwrap();
    assert_eq!(root.num_attr("fps", 0.0), 30.0);
    let scene_children = &root.children;
    assert_eq!(scene_children.len(), 1);
    assert_eq!(scene_children[0].tag, "layer");
    let clips = scene_children[0].children_named("clip");
    assert_eq!(clips.len(), 1);
    let kfs = clips[0].children_named("keyframe");
    assert_eq!(kfs.len(), 2);
    assert_eq!(kfs[0].num_attr("t", -1.0), 0.0);
    assert_eq!(kfs[1].attr("e").as_deref(), Some("easeOut"));
}
