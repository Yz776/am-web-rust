// Core data types — plain Rust, no derive(Clone/Copy) requirements from wasm-bindgen.
// All fields are primitive or Box<String>.

/// A cubic bezier easing curve (AM variant).
#[derive(Debug, Clone)]
pub struct EasingCurve {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

/// Kinds of Alight-Motion easing.
#[derive(Debug, Clone, PartialEq)]
pub enum AmEasingKind {
    CubicBezier,
    Elastic,
    Bounce,
    Cyclic,
    Step,
    ElasticStep,
    Random,
    Reverse,
    Linear,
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

/// An easing of Alight Motion.
#[derive(Debug, Clone)]
pub struct AmEasing {
    pub kind: AmEasingKind,
    pub args: Vec<f32>,
}

/// A single keyframe.
#[derive(Debug, Clone)]
pub struct Keyframe {
    pub time: f32,
    pub value: f32,
    pub easing: String,
    pub curve: Option<EasingCurve>,
    pub am: Option<AmEasing>,
}

/// Transform data for a layer.
#[derive(Debug, Clone)]
pub struct Transform {
    pub loc_x: f32, pub loc_y: f32, pub loc_z: f32,
    pub s_x: f32,  pub s_y: f32,  pub s_z: f32,
    pub rotation: f32,
    pub opacity: f32,
}

/// One clip on a layer.
#[derive(Debug, Clone)]
pub struct Clip {
    pub start: f32,
    pub duration: f32,
    pub in_point: f32,
    pub speed: f32,
    pub media_id: Option<String>,
    pub keyframes: Vec<Keyframe>,
}

/// One effect instance applied to a layer.
#[derive(Debug, Clone)]
pub struct EffectInstance {
    pub effect_id: String,
    pub params: Vec<(String, f32)>,
    pub keyframes: Vec<Keyframe>,
}

/// One layer in the scene.
#[derive(Debug, Clone)]
pub struct Layer {
    pub id: String,
    pub name: String,
    pub transform: Transform,
    pub clips: Vec<Clip>,
    pub effects: Vec<EffectInstance>,
}

/// A media slot that must be filled by the user.
#[derive(Debug, Clone)]
pub struct MediaSlot {
    pub uri: String,
    pub file: String,
    pub name: String,
    pub kind: String,
    pub width: u32,
    pub height: u32,
    pub duration: f32,
    pub start: f32,
    pub end: f32,
    pub required: bool,
    pub prefilled: bool,
    pub number: u32,
}

/// The parsed Alight Motion project.
#[derive(Debug, Clone)]
pub struct Project {
    pub canvas_width:  u32,
    pub canvas_height: u32,
    pub export_width:  u32,
    pub export_height: u32,
    pub fps:           f32,
    pub total_time:    f32,
    pub layers:        Vec<Layer>,
}

/// Template info (project metadata + slot list).
#[derive(Debug, Clone)]
pub struct AmTemplate {
    pub info: Project,
    pub slots: Vec<MediaSlot>,
}
