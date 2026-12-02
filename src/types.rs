// Core data types — plain Rust structs, no serde dependency.
// wasm_bindgen attrs are kept only where types are JS-exposed directly.

use wasm_bindgen::prelude::*;

/* ── easing ─────────────────────────────────────────────────────────────── */

/// Cubic bezier control points for an AM easing curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EasingCurve {
    pub x1: f32, pub y1: f32,
    pub x2: f32, pub y2: f32,
}
impl Default for EasingCurve {
    fn default() -> Self { Self { x1:0.25,y1:0.25,x2:0.75,y2:0.75 } }
}
impl EasingCurve {
    pub fn new(x1:f32,y1:f32,x2:f32,y2:f32) -> Self { Self{x1,y1,x2,y2} }
}

/// Kinds of AM-specific easing curves.
#[derive(Debug,Clone,Copy,PartialEq)]
pub enum AmEasingKind {
    CubicBezier, Elastic, Bounce, Cyclic, Step,
    ElasticStep, Random, Reverse, Linear,
}
impl AmEasingKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            AmEasingKind::CubicBezier => "cubicBezier",
            AmEasingKind::Elastic     => "elastic",
            AmEasingKind::Bounce      => "bounce",
            AmEasingKind::Cyclic      => "cyclic",
            AmEasingKind::Step        => "step",
            AmEasingKind::ElasticStep => "elasticStep",
            AmEasingKind::Random      => "random",
            AmEasingKind::Reverse     => "reverse",
            AmEasingKind::Linear      => "linear",
        }
    }
}

/// A named AM easing description carried alongside keyframes.
#[derive(Debug, Clone)]
pub struct AmEasing {
    pub kind: AmEasingKind,
    pub args: Vec<f32>,
}

/// One scalar keyframe sample (time, value, easing).
#[derive(Debug, Clone)]
pub struct Keyframe {
    pub time:  f32,
    pub value: f32,
    pub easing: String,
    pub curve: Option<EasingCurve>,
    pub am:    Option<AmEasing>,
}

/* ── clip / track ────────────────────────────────────────────────────────── */

#[derive(Debug,Clone,Default)]
pub struct EffectParam {
    pub name:  String,
    pub value: f32,
}

#[derive(Debug,Clone)]
pub struct EffectInstance {
    pub id:     String,
    pub hidden: bool,
    pub params: Vec<EffectParam>,
}

#[derive(Debug,Clone,Copy,PartialEq)]
#[wasm_bindgen]
pub enum ClipKind { Video, Image, Audio, Text, Overlay }
impl ClipKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ClipKind::Video   => "video",
            ClipKind::Image   => "image",
            ClipKind::Audio   => "audio",
            ClipKind::Text    => "text",
            ClipKind::Overlay => "overlay",
        }
    }
}

#[derive(Debug,Clone,Copy,PartialEq)]
#[wasm_bindgen]
pub enum TrackKind { Video, Audio, Text, Overlay }
impl TrackKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            TrackKind::Video   => "video",
            TrackKind::Audio   => "audio",
            TrackKind::Text    => "text",
            TrackKind::Overlay => "overlay",
        }
    }
}

/// One clip sitting on a timeline track.
#[derive(Debug,Clone)]
pub struct Clip {
    pub id:       String,
    pub track_id: String,
    pub kind:     ClipKind,
    pub name:     String,
    pub start:    f32,       // seconds on project timeline
    pub duration: f32,
    pub in_point: f32,
    pub speed:    f32,
    pub rect_w:   f32,
    pub rect_h:   f32,
    pub z:        i32,
    pub fit:      String,
    pub volume:   f32,
    pub fade_in:  f32,
    pub fade_out: f32,
    pub color:    String,
    pub media_uri: String,
    pub effects:  Vec<EffectInstance>,
    /// Parallel per-property keyframe arrays.
    /// Index mapping: 0,1=location-x/y  2=rotation  3=opacity  4,5=scale-x/y
    pub kf_times:     Vec<Vec<f32>>,
    pub kf_values:    Vec<Vec<f32>>,
    pub kf_easings:   Vec<Vec<String>>,
}

/// One timeline lane.
#[derive(Debug,Clone)]
pub struct Track {
    pub id:     String,
    pub kind:   TrackKind,
    pub name:   String,
    pub muted:  bool,
    pub locked: bool,
    pub height: i32,
    pub clips: Vec<usize>, // indices into Project.clips
}
impl Track {
    pub fn new(id: &str, kind: TrackKind, name: &str, height: i32) -> Self {
        Self { id: id.to_string(), kind, name: name.to_string(), muted: false, locked: false, height, clips: Vec::new() }
    }
}

/// A user-provided media slot (photo/video/audio file the template asks for).
#[derive(Debug,Clone)]
pub struct MediaSlot {
    pub uri:       String,
    pub file:      String,
    pub name:      String,
    pub kind:      String,
    pub width:     u32,
    pub height:    u32,
    pub duration:  f32,
    pub start:     f32,
    pub end:       f32,
    pub required:  bool,
    pub prefilled: bool,
    pub number:    u32,
}
impl MediaSlot {
    #[allow(clippy::too_many_arguments)]
    pub fn new(uri:String, file:String, name:String, kind:String,
               w:u32, h:u32, dur:f32, start:f32, end:f32,
               req:bool, pref:bool, num:u32) -> Self {
        Self { uri, file, name, kind, width:w, height:h, duration:dur, start, end, required:req, prefilled:pref, number:num }
    }
}

/// Full Alight Motion project, ready for rendering.
#[derive(Debug,Clone)]
pub struct Project {
    pub id:           String,
    pub name:         String,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub export_width: u32,
    pub export_height: u32,
    pub fps:          f32,
    pub background:   String,
    pub duration:     f32,
    pub tracks:       Vec<Track>,
    pub clips:        Vec<Clip>,
    pub slots:        Vec<MediaSlot>,
}