// AM scene importer — full port of src/engine/amImport.ts
use std::collections::{HashMap, HashSet};
use crate::types::*;
use crate::xml::{parse_xml, XmlNode};

use js_sys::Reflect;
use wasm_bindgen::prelude::*;

/* ── helpers ─────────────────────────────────────────────────────────────── */

fn parse_cf_keyframe(node: &XmlNode) -> Keyframe {
    let t = node.f32_attr("t", 0.0);
    let v_str = node.attr("v").unwrap_or_default();
    // For scalar properties, just take the first value
    let v = v_str.split(',').next().unwrap_or("0").trim().parse::<f32>().unwrap_or(0.0);
    let e_raw = node.attr("e").unwrap_or_else(|| "linear".to_string());
    let parts: Vec<&str> = e_raw.split_whitespace().collect();
    let (easing, curve) = if parts.first() == Some(&"cubicBezier") && parts.len() >= 5 {
        let pts: Vec<f32> = parts[1..5].iter().flat_map(|s| s.parse::<f32>().ok()).collect();
        if pts.len() == 4 {
            ("linear".to_string(), Some(EasingCurve::new(pts[0],pts[1],pts[2],pts[3])))
        } else { (e_raw.clone(), None) }
    } else {
        (e_raw.clone(), None)
    };
    Keyframe { time: t, value: v, easing, curve, am: None }
}

/// Read keyframes from a `<scale>` / `<location>` element where each `<kf>` has `v="x,y"`.
/// Returns (times, xs, ys) parallel arrays.
fn read_vec2_kfs(node: &XmlNode) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<String>) {
    let mut times = Vec::new();
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    let mut easings = Vec::new();
    for kf in node.children.iter().filter(|c| c.tag == "kf") {
        let t = kf.f32_attr("t", 0.0);
        let v_str = kf.attr("v").unwrap_or_default();
        let parts: Vec<f32> = v_str.split(',').map(|s| s.trim().parse().unwrap_or(0.0)).collect();
        let x = parts.first().copied().unwrap_or(0.0);
        let y = parts.get(1).copied().unwrap_or(0.0);
        let e_raw = kf.attr("e").unwrap_or_else(|| "linear".to_string());
        times.push(t);
        xs.push(x);
        ys.push(y);
        easings.push(e_raw);
    }
    (times, xs, ys, easings)
}

// read_kf_vec kept for scalar properties; use read_vec2_kfs for vec2
fn read_kf_vec(node: &XmlNode) -> Vec<Keyframe> {
    node.children.iter().filter(|c| c.tag == "kf").map(parse_cf_keyframe).collect()
}

fn read_transform(cx_cy: &XmlNode) -> (f32, f32, f32, f32, f32, f32) {
    let loc_raw = cx_cy.attr("location").unwrap_or_default();
    let lp: Vec<f32> = if loc_raw.is_empty() { vec![0.0; 3] }
        else { loc_raw.split(',').map(|s| s.trim().parse().unwrap_or(0.0)).collect() };
    let (lx, ly) = (lp[0], lp[1]);
    let sc_node = cx_cy.child_named("scale");
    let (sx, sy) = if let Some(sn) = sc_node {
        if sn.attributes.contains_key("v") {
            let v = sn.attr("v").unwrap_or_else(|| "1,1".to_string());
            let p: Vec<f32> = v.split(',').map(|s| s.trim().parse().unwrap_or(1.0)).collect();
            (p.first().copied().unwrap_or(1.0), p.get(1).copied().unwrap_or(1.0))
        } else { (1.0, 1.0) }
    } else { (1.0, 1.0) };
    let op_node = cx_cy.child_named("opacity");
    let opacity = if let Some(on) = op_node {
        if on.attributes.contains_key("v") { on.f32_attr("v", 1.0) }
        else { read_kf_vec(on).first().map(|k| k.value).unwrap_or(1.0) }
    } else { 1.0 };
    let rot_node = cx_cy.child_named("rotation");
    let rotation = if let Some(rn) = rot_node { rn.f32_attr("v", 0.0) } else { 0.0 };
    (lx, ly, rotation, opacity, sx, sy)
}

/// Set a property on a JS object.
fn jset(obj: &js_sys::Object, key: &str, val: impl Into<JsValue>) {
    Reflect::set(obj, &key.into(), &val.into()).unwrap();
}

/* ── build_project ─────────────────────────────────────────────────────────── */

pub fn build_project(xml: &str) -> Result<Project, String> {
    let root = parse_xml(xml).map_err(|e| format!("XML error: {}", e))?;
    // The root of an AM scene XML is the <scene> element itself.
    let scene = if root.tag == "scene" { &root } else { root.child_named("scene").ok_or("no <scene> tag")? };

    let cw  = scene.f32_attr("width", 1080.0) as u32;
    let ch  = scene.f32_attr("height", 1920.0) as u32;
    let ew  = scene.f32_attr("exportWidth", cw as f32) as u32;
    let eh  = scene.f32_attr("exportHeight", ch as f32) as u32;
    let fps = scene.f32_attr("fps", 30.0);
    let duration = scene.f32_attr("totalTime", 4000.0) / 1000.0;
    let bgcolor = scene.attr("bgcolor").unwrap_or_else(|| "#ff000000".to_string());

    // Media slots
    let mut slots: Vec<MediaSlot> = Vec::new();
    let mut seen_uris = HashSet::new();
    let mut slot_num = 1u32;
    for media in scene.children_named("media") {
        let uri = media.attr("uri").unwrap_or_default();
        if !uri.starts_with("amproj:") || !seen_uris.insert(uri.clone()) { continue; }
        let file = media.attr("filename").unwrap_or_else(|| uri.strip_prefix("amproj:").unwrap_or(&uri).to_string());
        let name = media.attr("title").unwrap_or(file.clone());
        let kind = match media.attr("type").as_deref() {
            Some(t) if t.starts_with("video") => "video",
            Some(t) if t.starts_with("audio") => "audio",
            _ => "photo",
        };
        let w = media.f32_attr("width", 0.0) as u32;
        let h = media.f32_attr("height", 0.0) as u32;
        let dur = media.f32_attr("duration", 0.0);
        slots.push(MediaSlot::new(uri, file, name, kind.to_string(), w, h, dur, 0.0, dur, true, false, slot_num));
        slot_num += 1;
    }

    // Clips from <shape> elements
    let mut clips: Vec<Clip> = Vec::new();
    let mut clip_id: u32 = 0;
    let mut track_ctr: u32 = 0;
    let mut track_map: HashMap<String, (String, TrackKind)> = HashMap::new();

    let shapes: Vec<&XmlNode> = scene.children.iter().filter(|c| c.tag == "shape").collect();

    for shape in &shapes {
        let id     = shape.attr("id").unwrap_or_default();
        let label  = shape.attr("label").unwrap_or(id.clone());
        let start_ms  = shape.f32_attr("startTime", 0.0);
        let end_ms   = shape.f32_attr("endTime", start_ms);
        if end_ms <= start_ms { continue; }
        let start_s = start_ms / 1000.0;
        let dur_s   = (end_ms - start_ms) / 1000.0;
        let fill_type = shape.attr("fillType").unwrap_or_else(|| "color".to_string());
        let fill_image = shape.attr("fillImage").unwrap_or_default();
        let is_media = !fill_image.is_empty() && fill_type == "media";
        let media_uri = if is_media { fill_image.clone() } else { String::new() };
        let kind = if is_media { ClipKind::Image } else { ClipKind::Overlay };

        let tr = shape.child_named("transform").unwrap_or(shape);
        let (cx, cy, rotation, opacity, sx, sy) = read_transform(tr);

        // Size property (AM stores half-pixels, real = stored*2)
        let props: Vec<_> = shape.children_named("property"); let size_prop = props.iter()
            .find(|p| p.attr("name") == Some("size".to_string()));
        let (rect_w, rect_h) = if let Some(sp) = size_prop {
            let v = sp.attr("value").unwrap_or_default();
            let p: Vec<f32> = v.split(',').map(|s| s.trim().parse().unwrap_or(0.0)).collect();
            if p.len() >= 2 { (p[0] * 2.0, p[1] * 2.0) } else { (cw as f32, ch as f32) }
        } else { (cw as f32, ch as f32) };

        // Effects
        let effects: Vec<EffectInstance> = shape.children_named("effect").iter().map(|eff| {
            let eid = eff.attr("id").unwrap_or_default();
            let hidden = eff.attr("hidden").map(|s| s.to_lowercase()=="true").unwrap_or(false);
            let params: Vec<EffectParam> = eff.children_named("property").iter().map(|p| {
                EffectParam{ name: p.attr("name").unwrap_or_default(), value: p.f32_attr("value", 0.0) }
            }).collect();
            EffectInstance{ id: eid, hidden, params }
        }).collect();

        // Track assignment
        let tk = if matches!(kind, ClipKind::Image) { "video" } else { "overlay" };
        let (track_id, track_kind) = match track_map.get(tk) {
            Some((tid, tkd)) => (tid.clone(), *tkd),
            None => {
                let tid = format!("trk_{}", track_ctr);
                track_ctr += 1;
                let tkd = if tk == "video" { TrackKind::Video } else { TrackKind::Overlay };
                track_map.insert(tk.to_string(), (tid.clone(), tkd));
                (tid, tkd)
            }
        };

        // Build parallel keyframe arrays per transform property
        let mut kf_times: Vec<Vec<f32>>   = Vec::new();
        let mut kf_values: Vec<Vec<f32>>  = Vec::new();
        let mut kf_easings: Vec<Vec<String>> = Vec::new();

        macro_rules! add_kfs {
            ($node:expr) => {{
                let kfs: Vec<Keyframe> = if let Some(n) = $node {
                    if n.attributes.contains_key("v") {
                        vec![Keyframe{time:0.0,value:n.f32_attr("v",0.0),easing:"linear".into(),curve:None,am:None}]
                    } else { read_kf_vec(n) }
                } else { vec![] };
                kf_times.push(kfs.iter().map(|k|k.time).collect());
                kf_values.push(kfs.iter().map(|k|k.value).collect());
                kf_easings.push(kfs.iter().map(|k|k.easing.clone()).collect());
            }};
        }

        // location → x, y
        let loc_node = tr.child_named("location");
        if let Some(ln) = loc_node {
            if ln.attributes.contains_key("v") {
                let v: Vec<f32> = ln.attr("v").unwrap_or_default().split(',').map(|s|s.trim().parse().unwrap_or(0.0)).collect();
                kf_times.push(vec![0.0]);      kf_values.push(vec![v.get(0).copied().unwrap_or(0.0)]);      kf_easings.push(vec!["linear".into()]);
                kf_times.push(vec![0.0]);      kf_values.push(vec![v.get(1).copied().unwrap_or(0.0)]);      kf_easings.push(vec!["linear".into()]);
            } else {
                let (times, xs, ys, easings) = read_vec2_kfs(ln);
                if !times.is_empty() {
                    for i in 0..times.len() {
                        kf_times.push(vec![times[i]]); kf_values.push(vec![xs[i]]); kf_easings.push(vec![easings[i].clone()]);
                        kf_times.push(vec![times[i]]); kf_values.push(vec![ys[i]]); kf_easings.push(vec![easings[i].clone()]);
                    }
                } else {
                    kf_times.push(vec![0.0]); kf_values.push(vec![cx]); kf_easings.push(vec!["linear".into()]);
                    kf_times.push(vec![0.0]); kf_values.push(vec![cy]); kf_easings.push(vec!["linear".into()]);
                }
            }
        } else {
            kf_times.push(vec![0.0]); kf_values.push(vec![cx]); kf_easings.push(vec!["linear".into()]);
            kf_times.push(vec![0.0]); kf_values.push(vec![cy]); kf_easings.push(vec!["linear".into()]);
        }
        // rotation
        add_kfs!(tr.child_named("rotation"));
        // opacity
        add_kfs!(tr.child_named("opacity"));
        // scaleX, scaleY
        if let Some(sc) = tr.child_named("scale") {
            if sc.attributes.contains_key("v") {
                let v = sc.attr("v").unwrap_or_else(|| "1,1".to_string());
                let p: Vec<f32> = v.split(',').map(|s|s.trim().parse().unwrap_or(1.0)).collect();
                kf_times.push(vec![0.0]); kf_values.push(vec![p.get(0).copied().unwrap_or(1.0)]); kf_easings.push(vec!["linear".into()]);
                kf_times.push(vec![0.0]); kf_values.push(vec![p.get(1).copied().unwrap_or(1.0)]); kf_easings.push(vec!["linear".into()]);
            } else {
                let (times, xs, ys, easings) = read_vec2_kfs(sc);
                if !times.is_empty() {
                    for i in 0..times.len() {
                        kf_times.push(vec![times[i]]); kf_values.push(vec![xs[i]]); kf_easings.push(vec![easings[i].clone()]);
                        kf_times.push(vec![times[i]]); kf_values.push(vec![ys[i]]); kf_easings.push(vec![easings[i].clone()]);
                    }
                } else {
                    kf_times.push(vec![0.0]); kf_values.push(vec![sx]); kf_easings.push(vec!["linear".into()]);
                    kf_times.push(vec![0.0]); kf_values.push(vec![sy]); kf_easings.push(vec!["linear".into()]);
                }
            }
        } else {
            kf_times.push(vec![0.0]); kf_values.push(vec![sx]); kf_easings.push(vec!["linear".into()]);
            kf_times.push(vec![0.0]); kf_values.push(vec![sy]); kf_easings.push(vec!["linear".into()]);
        }

        let clip = Clip {
            id: format!("clip_{}", clip_id),
            track_id,
            kind,
            name: if label.is_empty() { id.clone() } else { label },
            start: start_s, duration: dur_s,
            in_point: 0.0, speed: 1.0,
            rect_w, rect_h, z: 0,
            fit: shape.attr("mediaFillMode").unwrap_or_else(|| "cover".to_string()),
            volume: 1.0, fade_in: 0.0, fade_out: 0.0,
            color: if !is_media { "#ff000000".into() } else { String::new() },
            media_uri,
            effects,
            kf_times, kf_values, kf_easings,
        };
        clip_id += 1;
        clips.push(clip);
    }

    clips.sort_by(|a,b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
    for (i,c) in clips.iter_mut().enumerate() { c.z = i as i32; }

    // Build tracks
    let mut tracks: Vec<Track> = Vec::new();
    for (tkind, tname) in &[
        (TrackKind::Video,   "Video 1"),
        (TrackKind::Overlay, "Overlay 1"),
        (TrackKind::Text,    "Text"),
        (TrackKind::Audio,   "Music"),
    ] {
        let tid = track_map.iter()
            .find(|(_,(_,tk))| tk==tkind)
            .map(|(_, (tid,_))| tid.clone())
            .unwrap_or(format!("trk_def_{}", tracks.len()));
        let mut track = Track::new(&tid, *tkind, tname, 48);
        for (ci,c) in clips.iter().enumerate() { if c.track_id == tid { track.clips.push(ci); } }
        if !track.clips.is_empty() { tracks.push(track); }
    }

    Ok(Project {
        id: "am_proj".into(), name: "AM Project".into(),
        canvas_width:cw, canvas_height:ch, export_width:ew, export_height:eh,
        fps, background:bgcolor, duration, tracks, clips, slots,
    })
}

/* ── wasm exports ─────────────────────────────────────────────────────────── */

#[wasm_bindgen]
pub fn parse_am_scene(xml: &str) -> JsValue {
    match build_project(xml) {
        Ok(proj) => {
            let obj = js_sys::Object::new();
            jset(&obj, "canvasWidth",  proj.canvas_width as i32);
            jset(&obj, "canvasHeight", proj.canvas_height as i32);
            jset(&obj, "exportWidth",  proj.export_width  as i32);
            jset(&obj, "exportHeight", proj.export_height as i32);
            jset(&obj, "fps",           proj.fps);
            jset(&obj, "duration",      proj.duration);
            jset(&obj, "bgColor",       proj.background.clone());
            jset(&obj, "trackCount",    proj.tracks.len() as i32);
            jset(&obj, "clipCount",     proj.clips.len() as i32);
            jset(&obj, "slotCount",     proj.slots.len() as i32);

            let ca = js_sys::Array::new();
            for c in &proj.clips {
                let co = js_sys::Object::new();
                jset(&co,"id",c.id.clone()); jset(&co,"kind",c.kind.as_str());
                jset(&co,"start",c.start);  jset(&co,"duration",c.duration);
                jset(&co,"rectW",c.rect_w); jset(&co,"rectH",c.rect_h);
                jset(&co,"z",c.z);          jset(&co,"mediaUri",c.media_uri.clone());
                jset(&co,"fit",c.fit.clone());jset(&co,"effectsCount",c.effects.len() as i32);
                jset(&co,"kfPropCount",c.kf_times.len() as i32);
                // Export keyframe data as typed arrays per property
                let kt = js_sys::Uint32Array::new_with_length(c.kf_times.len() as u32);
                for (i, prop_t) in c.kf_times.iter().enumerate() {
                    kt.set_index(i as u32, prop_t.len() as u32);
                }
                // Flatten all keyframe times/values/easings into single arrays
                let all_times  = js_sys::Float32Array::new_with_length(
                    c.kf_times.iter().map(|v| v.len()).sum::<usize>() as u32);
                let all_values = js_sys::Float32Array::new_with_length(
                    c.kf_values.iter().map(|v| v.len()).sum::<usize>() as u32);
                let all_easings = js_sys::Array::new();
                let mut ti = 0u32;
                let mut vi = 0u32;
                for pi in 0..c.kf_times.len() {
                    for t in &c.kf_times[pi] {
                        all_times.set_index(ti, *t); ti += 1;
                    }
                    for v in &c.kf_values[pi] {
                        all_values.set_index(vi, *v); vi += 1;
                    }
                    for e in &c.kf_easings[pi] {
                        all_easings.push(&JsValue::from(e.as_str()));
                    }
                }
                jset(&co, "kf_times_all",  JsValue::from(all_times));
                jset(&co, "kf_values_all", JsValue::from(all_values));
                jset(&co, "kf_easings_all",all_easings);
                jset(&co, "kf_prop_lens",  JsValue::from(kt));
                // Export effects array
                let ea = js_sys::Array::new();
                for ef in &c.effects {
                    let eo = js_sys::Object::new();
                    jset(&eo, "id", ef.id.clone());
                    let pa = js_sys::Array::new();
                    for pp in &ef.params {
                        let po = js_sys::Object::new();
                        jset(&po, "name", pp.name.clone()); jset(&po, "value", pp.value);
                        pa.push(&po.into());
                    }
                    jset(&eo, "params", &pa);
                    ea.push(&eo.into());
                }
                jset(&co, "effects", &ea);
                ca.push(&co.into());
            }
            jset(&obj, "clips", &ca);

            let sa = js_sys::Array::new();
            for s in &proj.slots {
                let so = js_sys::Object::new();
                jset(&so,"uri",s.uri.clone()); jset(&so,"file",s.file.clone());
                jset(&so,"name",s.name.clone());jset(&so,"kind",s.kind.clone());
                jset(&so,"width",s.width as i32);jset(&so,"height",s.height as i32);
                jset(&so,"number",s.number as i32);
                sa.push(&so.into());
            }
            jset(&obj, "slots", &sa);
            obj.into()
        }
        Err(e) => { web_sys::console::error_1(&format!("parse error: {}", e).into()); JsValue::NULL }
    }
}