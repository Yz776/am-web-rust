//! Unit tests for the Rust core — runs natively and in WASM.
use crate::time::{cubic_bezier_am, named_easing, eval_keyframes};
use crate::types::{EasingCurve, Keyframe, ClipKind, TrackKind};

#[test]
fn cubic_bezier_identity() {
    let c = EasingCurve::new(0.25, 0.25, 0.75, 0.75);
    let r = cubic_bezier_am(&c, 0.5);
    assert!((r - 0.5).abs() < 0.01, "identity bezier failed: {}", r);
}

#[test]
fn cubic_bezier_out_curve() {
    let c = EasingCurve::new(0.0, 0.0, 0.0, 1.0);
    let r = cubic_bezier_am(&c, 0.5);
    assert!(r > 0.5 && r < 1.0, "easeOut-like wrong: {}", r);
}

#[test]
fn named_linear() {
    assert!((named_easing("linear", 0.7) - 0.7).abs() < 0.001);
}

#[test]
fn named_ease_in() {
    let r = named_easing("easeIn", 0.5);
    assert!((r - 0.125).abs() < 0.001, "easeIn: {} vs 0.125", r);
}

#[test]
fn named_ease_out() {
    let r = named_easing("easeOut", 0.5);
    assert!((r - 0.875).abs() < 0.001, "easeOut: {} vs 0.875", r);
}

#[test]
fn eval_keyframes_two() {
    let kfs = vec![
        Keyframe { time: 0.0, value: 0.0, easing: "linear".into(), curve: None, am: None },
        Keyframe { time: 1.0, value: 1.0, easing: "linear".into(), curve: None, am: None },
    ];
    let r = eval_keyframes(&kfs, 0.5, 0.0);
    assert!((r - 0.5).abs() < 0.01, "keyframe interp: {} vs 0.5", r);
}

#[test]
fn xml_simple() {
    use crate::xml::parse_xml;
    let xml = "<scene width=\"1080\" height=\"1920\"><layer id=\"l1\"/></scene>";
    let root = parse_xml(xml).expect("parse failed");
    for (k,v) in &root.attributes {
    }
    assert_eq!(root.tag, "scene");
    assert!((root.f32_attr("width", 0.0) - 1080.0).abs() < 0.001);
    assert!(root.child_named("layer").is_some());
}

#[test]
fn build_project_fixture() {
    use crate::am_import::build_project;
    let xml = "\
<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<scene title=\"Fixture Template\" width=\"1080\" height=\"1920\"\n\
       exportWidth=\"1080\" exportHeight=\"1920\"\n\
       totalTime=\"4000\" fps=\"30\" bgcolor=\"#ff000000\">\n\
  <media uri=\"amproj:one.png\" filename=\"one.png\" title=\"one.png\" type=\"image/png\" duration=\"0\" width=\"0\" height=\"0\"/>\n\
  <media uri=\"amproj:two.png\" filename=\"two.png\" title=\"two.png\" type=\"image/png\" duration=\"0\" width=\"0\" height=\"0\"/>\n\
  <shape id=\"s1\" label=\"one.png\" startTime=\"0\" endTime=\"2000\"\n\
         fillType=\"media\" fillImage=\"amproj:one.png\" mediaFillMode=\"fill\">\n\
    <transform>\n\
      <location value=\"540.000000,960.000000,0.000000\"/>\n\
      <scale v=\"1.0,1.0\"/>\n\
      <opacity v=\"1.0\"/>\n\
    </transform>\n\
    <property name=\"size\" type=\"vec2\" value=\"540.000000,960.000000\"/>\n\
    <effect id=\"com.alightcreative.effects.gaussianblur\">\n\
      <property name=\"strength\" type=\"float\" value=\"0.200000\"/>\n\
    </effect>\n\
  </shape>\n\
  <shape id=\"s2\" label=\"two.png\" startTime=\"2000\" endTime=\"4000\"\n\
         fillType=\"media\" fillImage=\"amproj:two.png\" mediaFillMode=\"fill\">\n\
    <transform>\n\
      <location value=\"540.000000,960.000000,0.000000\"/>\n\
      <scale v=\"1.0,1.0\"/>\n\
      <opacity v=\"1.0\"/>\n\
    </transform>\n\
    <property name=\"size\" type=\"vec2\" value=\"540.000000,960.000000\"/>\n\
  </shape>\n\
</scene>";
    let root = crate::xml::parse_xml(xml).expect("parse failed first");
    let proj = build_project(xml).expect("build_project failed");
    assert_eq!(proj.canvas_width, 1080);
    assert_eq!(proj.canvas_height, 1920);
    assert_eq!(proj.export_width, 1080);
    assert_eq!(proj.export_height, 1920);
    assert!((proj.fps - 30.0).abs() < 0.001);
    assert!((proj.duration - 4.0).abs() < 0.01);
    assert_eq!(proj.clips.len(), 2);
    assert_eq!(proj.clips[0].start, 0.0);
    assert!((proj.clips[0].duration - 2.0).abs() < 0.001);
    assert_eq!(proj.clips[0].kind, ClipKind::Image);
    assert_eq!(proj.clips[0].media_uri, "amproj:one.png");
    assert!((proj.clips[0].rect_w - 1080.0).abs() < 0.001);
    assert!((proj.clips[0].rect_h - 1920.0).abs() < 0.001);
    assert_eq!(proj.clips[1].start, 2.0);
    assert!((proj.clips[1].duration - 2.0).abs() < 0.001);
    assert_eq!(proj.clips[1].media_uri, "amproj:two.png");
    assert_eq!(proj.slots.len(), 2);
    assert_eq!(proj.slots[0].uri, "amproj:one.png");
    assert_eq!(proj.slots[1].uri, "amproj:two.png");
    assert!(proj.tracks.iter().any(|t| t.kind == TrackKind::Video && !t.clips.is_empty()));
    println!("OK fixture built: {} clips, {} tracks, {} slots",
             proj.clips.len(), proj.tracks.len(), proj.slots.len());
}
#[test]
fn build_project_real_fixture() {
    use crate::am_import::build_project;
    let xml = std::fs::read_to_string("tests/fixtures/scene.xml")
        .expect("cannot read scene.xml from fixture");
    eprintln!("fixture xml len={}", xml.len());
    eprintln!("first 80 bytes: {:?}", &xml.as_bytes()[..xml.len().min(80)]);
    let proj = build_project(&xml).expect("build_project failed on real fixture");
    assert_eq!(proj.canvas_width, 1080);
    assert_eq!(proj.canvas_height, 1920);
    assert!((proj.duration - 4.0).abs() < 0.01);
    assert_eq!(proj.clips.len(), 2);
    assert_eq!(proj.clips[0].media_uri, "amproj:one.png");
    assert_eq!(proj.clips[1].media_uri, "amproj:two.png");
    // Check keyframes were parsed from <kf> children
    let c0 = &proj.clips[0];
    assert!(!c0.kf_times.is_empty(), "clip 0 should have kf arrays");
    eprintln!("clip0 kf_times.len()={} kf_values.len()={}", c0.kf_times.len(), c0.kf_values.len());
    assert!(c0.kf_values.len() >= 6, "clip 0 should have at least 6 kf property arrays, got {}", c0.kf_values.len());
    eprintln!("✅ real fixture OK: {} clips, kf_props={}", proj.clips.len(), c0.kf_times.len());
}
