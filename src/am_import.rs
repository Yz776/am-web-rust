// AM scene importer — simplified port of src/engine/amImport.ts
// Returns results as flat Vec<f32>/Vec<String> so JS can reconstruct without serde.

use crate::types::*;
use crate::xml::{parse_xml, XmlNode};
use std::collections::HashMap;

fn num(node: &XmlNode, attr: &str, default: f32) -> f32 {
    node.attributes.get(attr).and_then(|s| s.parse::<f32>().ok()).unwrap_or(default)
}

#[allow(dead_code)]
fn attr_str(node: &XmlNode, attr: &str, default: &str) -> String {
    node.attr(attr).unwrap_or(default.to_string())
}

fn parse_am_easing(raw: &str) -> Option<AmEasing> {
    let parts: Vec<&str> = raw.split_whitespace().filter(|s| !s.is_empty()).collect();
    if parts.is_empty() { return None; }
    let mut it = parts.iter();
    while it.next() == Some(&"local") {}
    let kind_str = it.next()?;
    let nums: Vec<f32> = it.map(|s| s.parse().unwrap_or(0.0)).collect();
    let kind = match *kind_str {
        "cubicBezier" => AmEasingKind::CubicBezier,
        "elastic"     => AmEasingKind::Elastic,
        "bounce"      => AmEasingKind::Bounce,
        "cyclic"      => AmEasingKind::Cyclic,
        "step"        => AmEasingKind::Step,
        "elasticStep" => AmEasingKind::ElasticStep,
        "random"      => AmEasingKind::Random,
        "reverse"     => AmEasingKind::Reverse,
        "linear"      => AmEasingKind::Linear,
        _             => return None,
    };
    Some(AmEasing { kind, args: nums })
}

fn parse_keyframes(nodes: &[XmlNode]) -> Vec<Keyframe> {
    nodes.iter().map(|n| {
        let time = num(n, "t", 0.0);
        let value = num(n, "v", 0.0);
        let easing = n.attr("e").unwrap_or_else(|| "linear".to_string());
        let curve_raw = n.attr("c").unwrap_or_default();
        let am_raw = n.attr("am").unwrap_or_default();
        let mut kf = Keyframe { time, value, easing, curve: None, am: None };
        if !curve_raw.is_empty() {
            let p: Vec<f32> = curve_raw.split(',').map(|s| s.trim().parse().unwrap_or(0.0)).collect();
            if p.len() >= 4 {
                kf.curve = Some(EasingCurve { x1: p[0], y1: p[1], x2: p[2], y2: p[3] });
            }
        }
        if !am_raw.is_empty() {
            kf.am = parse_am_easing(&am_raw);
        }
        kf
    }).collect()
}

fn parse_layer(node: &XmlNode) -> Layer {
    let id = node.attr("id").unwrap_or_default();
    let name = node.attr("name").unwrap_or_default();
    let loc = node.attr("location").unwrap_or_default();
    let scale = node.attr("scale").unwrap_or_default();
    let rot = num(node, "rotation", 0.0);
    let opacity = num(node, "opacity", 1.0);
    let lp: Vec<f32> = if loc.is_empty() { vec![0.0; 3] }
        else { loc.split(',').map(|s| s.trim().parse().unwrap_or(0.0)).collect() };
    let sp: Vec<f32> = if scale.is_empty() { vec![1.0; 3] }
        else { scale.split(',').map(|s| s.trim().parse().unwrap_or(1.0)).collect() };
    let transform = Transform {
        loc_x: lp.get(0).copied().unwrap_or(0.0),
        loc_y: lp.get(1).copied().unwrap_or(0.0),
        loc_z: lp.get(2).copied().unwrap_or(0.0),
        s_x: sp.get(0).copied().unwrap_or(1.0),
        s_y: sp.get(1).copied().unwrap_or(1.0),
        s_z: sp.get(2).copied().unwrap_or(1.0),
        rotation: rot,
        opacity,
    };
    let clips: Vec<Clip> = node.children.iter()
        .filter(|c| c.tag == "clip")
        .map(|c| Clip {
            start: num(c, "start", 0.0) * 10.0,
            duration: num(c, "duration", 1.0) * 10.0,
            in_point: num(c, "inPoint", 0.0),
            speed: num(c, "speed", 1.0),
            media_id: c.attr("mediaId"),
            keyframes: parse_keyframes(&c.children),
        })
        .collect();
    Layer { id, name, transform, clips, effects: Vec::new() }
}

/// Parse XML string → Project.
pub fn build_project(xml: &str) -> Result<Project, String> {
    let root = parse_xml(xml).map_err(|e| format!("XML error: {}", e))?;
    let scene = root.child_named("scene")
        .ok_or("no <scene> tag found")?;
    let cw = scene.num_attr("width", 1080.0) as u32;
    let ch = scene.num_attr("height", 1920.0) as u32;
    let ew = scene.num_attr("exportWidth", cw as f32) as u32;
    let eh = scene.num_attr("exportHeight", ch as f32) as u32;
    let fps = scene.num_attr("fps", 30.0);
    let total_time = scene.num_attr("totalTime", 4000.0) / 1000.0;
    let layers: Vec<Layer> = scene.children.iter()
        .filter(|c| c.tag == "layer")
        .map(parse_layer)
        .collect();
    Ok(Project { canvas_width: cw, canvas_height: ch, export_width: ew, export_height: eh, fps, total_time, layers })
}

/// Parse XML string → template info + slots as flat data.
/// Returns (info_flat, slots_vec) where info_flat = [cw,ch,ew,eh,fps,totalTime,nLayers]
/// and each slot is flattened into: [uri, file, name, kind, width, height, dur, start, end, required, prefilled, number]
pub fn get_template_flat(xml: &str) -> Result<(Vec<f32>, Vec<Vec<f32>>), String> {
    let proj = build_project(xml)?;
    let info = vec![
        proj.canvas_width as f32,
        proj.canvas_height as f32,
        proj.export_width as f32,
        proj.export_height as f32,
        proj.fps,
        proj.total_time,
        proj.layers.len() as f32,
    ];
    let mut slots = Vec::new();
    let mut slot_num = 1u32;
    let mut seen: HashMap<String, ()> = HashMap::new();
    for layer in &proj.layers {
        for clip in &layer.clips {
            if let Some(mid) = &clip.media_id {
                if mid.starts_with("amproj:") && seen.insert(mid.clone(), ()).is_none() {
                    let slot = vec![
                        0.0, 0.0, 0.0, 0.0, // placeholder for uri hash
                        proj.export_width as f32,
                        proj.export_height as f32,
                        clip.duration,
                        clip.start,
                        clip.start + clip.duration,
                        1.0,   // required
                        0.0,   // prefilled
                        slot_num as f32,
                    ];
                    slots.push(slot);
                    slot_num += 1;
                }
            }
        }
    }
    Ok((info, slots))
}
