use serde::Deserialize;

/// Stable order shared by frame packs, 3D rigs and the WPF preview ABI.
pub const STATES: [&str; 15] = [
    "idle", "walk", "run", "click", "drag", "roll", "dizzy", "sleep", "chase", "boost", "portal",
    "look", "stretch", "groom", "play",
];

#[derive(Clone, Copy, Debug, Default)]
pub struct Pose {
    pub state: &'static str,
    pub boost: f64,
    pub portal: f64,
    pub gate: f64,
    // Positive only when freezing a key in the workshop (1 + fraction).
    pub rig_phase: f64,
    /// Time in a one-shot free action, normalized independently of gait.
    pub free_phase: f64,
    /// Front paw to cheek and hip-to-shoulder extension, in [0,1].
    pub wash: f32,
    pub stretch: f32,
    pub x: f64,
    pub y: f64,
    pub face: f64,
    pub spine: f64,
    pub tail: f64,
    pub time: f64,
    pub step: f64,
    pub run: f64,
    pub nap: f64,
    pub blink: f64,
    pub hit: f64,
    pub grip: f64,
    pub roll: f64,
    pub tuck: f64,
    pub dizzy: f64,
    pub paw: i32,
    pub event: i32,
    pub speed: f64,
    pub lift: f64,
    pub squash: f64,
    pub lean: f64,
    /// Signed, filtered steering load, independent of the dodge animation.
    pub bank: f64,
    pub pass_age: f64,
    pub cue: Option<&'static str>,
    pub scale: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Bounds {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(default, rename_all = "PascalCase")]
pub struct Options {
    pub selected: String,
    #[serde(rename = "Cat3D")]
    pub cat_3d: bool,
    pub cat_rig: String,
    pub chase_play: bool,
    pub boost_percent: i32,
    pub portal_clicks: i32,
    pub free_mode: i32,
    pub free_delay: i32,
    pub free_interval: i32,
    pub look_weight: i32,
    pub stretch_weight: i32,
    pub groom_weight: i32,
    pub play_weight: i32,
    pub scene: String,
    // Studio owns the display name. Runtime behavior depends only on scene.
    #[allow(dead_code)]
    pub scene_name: String,
    pub scene_pointer: String,
    pub scene_response: i32,
    pub scene_distance: i32,
    pub size: i32,
    pub distance: i32,
    pub response: i32,
    pub sleep: i32,
    pub outline: bool,
    pub gestures: bool,
    pub economy: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            selected: "墨团".into(),
            cat_3d: false,
            cat_rig: String::new(),
            chase_play: false,
            boost_percent: 35,
            portal_clicks: 4,
            free_mode: 1,
            free_delay: 5,
            free_interval: 9,
            look_weight: 4,
            stretch_weight: 3,
            groom_weight: 2,
            play_weight: 1,
            scene: String::new(),
            scene_name: String::new(),
            scene_pointer: String::new(),
            scene_response: -1,
            scene_distance: -1,
            size: 100,
            distance: 12,
            response: 70,
            sleep: 12,
            outline: true,
            gestures: true,
            economy: true,
        }
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "PascalCase")]
pub struct Pet {
    pub version: i32,
    pub name: String,
    pub body: String,
    pub belly: String,
    pub inner: String,
    pub iris: String,
    pub ears: String,
    pub tail: String,
    pub mark: String,
    #[serde(default = "one")]
    pub bulk: f32,
    #[serde(default = "one")]
    pub tail_length: f32,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub animation: Option<String>,
    #[serde(default)]
    pub mesh: Option<String>,
    #[serde(default)]
    pub mapping: Option<String>,
}
/// Bindings are a compact, versioned string in the flat portable pet file.
/// Keep the GLB payload separate so reassigning an action never re-parses its geometry.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "PascalCase")]
pub struct Mapping {
    pub version: u8,
    pub clips: [String; STATES.len()],
    pub yaw: i32,
}
impl Mapping {
    pub fn read(s: &str) -> Result<Self, String> {
        if s.len() > 65536 {
            return Err("动作绑定数据过大".into());
        }
        let value: Self = serde_json::from_str(s).map_err(|_| "请检查 15 项动作绑定的格式")?;
        if value.version != 1 || !(-180..=180).contains(&value.yaw) {
            return Err("不支持的动作版本或朝向".into());
        }
        Ok(value)
    }
}
fn one() -> f32 {
    1.0
}
