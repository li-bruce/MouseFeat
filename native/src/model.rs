use serde::Deserialize;

/// Stable order shared by frame packs, 3D rigs and the WPF preview ABI.
pub const STATES: [&str; 15] = [
    "idle", "walk", "run", "click", "drag", "roll", "dizzy", "sleep", "chase", "boost", "portal",
    "look", "stretch", "groom", "play",
];

/// Cat-only animation channels shared by both renderers. All amounts are
/// normalized except angles in radians, turn curvature and the ball's X.
#[derive(Clone, Copy, Debug, Default)]
pub struct CatPose {
    /// Opt in on the render copy only. Older cats and imported models
    /// retain their original proportions and palette.
    pub heitan: bool,
    // Local joints. A cheek rub or a swishing tail must not rotate the
    // ground plane or steer the hind legs of a resting cat.
    pub head_tilt: f32,
    /// Local 3D gestures. Positive nod lowers the nose, ear swivels one
    /// pinna, and knead pairs a signed forepaw reach with a wrist lift.
    pub nod: f32,
    pub ear: f32,
    pub knead: (f32, f32),
    pub tail_sweep: f32,
    pub coil: f32,
    pub turn: f32,
    pub probe: f32,
    /// Raised carpus and lateral weight transfer. They belong to the
    /// shoulder girdle, never to the desktop origin or input hit point.
    pub wrist: f32,
    pub support: f32,
    pub landing: f32,
    /// Normalized catch phase and weight. Only the directed pounce uses
    /// staggered paw contacts; ordinary reaches keep their own targets.
    pub touchdown: (f32, f32),
    pub back: f32,
    pub arch: f32,
    pub jaw: f32,
    pub lick: f32,
    pub tongue: f32,
    pub ball: f32,
    pub bat: f32,
    pub ball_x: f32,
}
impl CatPose {
    // Same contact plane in the 2D rig, the 3D projection and the compositor.
    pub const BALL_Y: f32 = 21.5;
}

/// Visual offsets in screen space. The follow controller and collision
/// mask must never use the skull or the pupil as a position target.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Attention {
    pub eyes: (f32, f32),
    pub head: (f32, f32),
    pub tip: f32,
}
impl Attention {
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let blend = |a: f32, b: f32| a + (b - a) * amount;
        Self {
            eyes: (
                blend(self.eyes.0, other.eyes.0),
                blend(self.eyes.1, other.eyes.1),
            ),
            head: (
                blend(self.head.0, other.head.0),
                blend(self.head.1, other.head.1),
            ),
            tip: blend(self.tip, other.tip),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pose {
    pub attention: Attention,
    pub cat: CatPose,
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
    /// Delayed drive (+ launch, - braking) and cornering load, both in [-1,1].
    /// These are visual signals, independent of the follow position and yaw.
    pub tail_load: f32,
    pub tail_sway: f32,
}

impl Pose {
    pub fn heitan(mut self) -> Self {
        self.cat.heitan = true;
        self
    }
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
    pub bindings: String,
    #[serde(rename = "Cat3D")]
    pub cat_3d: bool,
    // Do not claim an older personal pet just because it is named 黑炭.
    pub full_cat: bool,
    pub cat_rig: String,
    pub chase_play: bool,
    pub boost_percent: i32,
    pub portal_clicks: i32,
    pub free_mode: i32,
    pub wander_enabled: bool,
    pub curious_enabled: bool,
    pub icon_play: bool,
    pub free_delay: i32,
    pub free_interval: i32,
    pub look_weight: i32,
    pub stretch_weight: i32,
    pub groom_weight: i32,
    pub play_weight: i32,
    pub arch_weight: i32,
    pub ball_weight: i32,
    pub lick_weight: i32,
    pub focus_weight: i32,
    pub arrival_pounce_weight: i32,
    pub arrival_spin_weight: i32,
    pub arrival_probe_weight: i32,
    pub scene: String,
    // Empty in earlier builds: infer interaction from Scene and ChasePlay.
    pub startup_mode: String,
    // Studio owns the display name. Runtime behavior depends only on scene.
    #[allow(dead_code)]
    pub scene_name: String,
    pub scene_pointer: String,
    pub scene_response: i32,
    pub scene_distance: i32,
    pub scene_quiet_radius: i32,
    pub size: i32,
    pub distance: i32,
    pub quiet_radius: i32,
    pub response: i32,
    pub sleep: i32,
    pub outline: bool,
    pub gestures: bool,
    pub economy: bool,
}
impl Options {
    /// New 3D installs use the old laser performance as an ordinary pet.
    /// Keep Default unchanged: serde uses it for fields absent from V1 files.
    pub fn black_cat() -> Self {
        Self {
            selected: "黑炭".into(),
            cat_3d: true,
            full_cat: true,
            chase_play: true,
            scene_pointer: "laser".into(),
            distance: 15,
            response: 18,
            ..Self::default()
        }
    }

    // Only the anonymous built-in 3D preset was retired. Named scenes and
    // saved 2D work keep their own identity, controls and animation bindings.
    #[allow(dead_code)] // The preview renderer does not read saved scenes.
    pub fn upgrade_laser(&mut self) {
        if self.scene != "laser" || !self.cat_3d || !self.scene_name.is_empty() {
            return;
        }
        let defaults = Self::black_cat();
        self.selected = defaults.selected;
        self.full_cat = true;
        self.chase_play = true;
        self.scene.clear();
        if self.scene_pointer.is_empty() {
            self.scene_pointer = defaults.scene_pointer;
        }
        self.distance = if (0..=80).contains(&self.scene_distance) {
            self.scene_distance
        } else {
            defaults.distance
        };
        self.response = if (0..=100).contains(&self.scene_response) {
            self.scene_response
        } else {
            defaults.response
        };
        self.quiet_radius = self.scene_quiet_radius;
    }

    /// Preserve an explicitly empty old activity pool on the first upgrade.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut opt: Self = serde_json::from_slice(bytes).ok()?;
        if [
            opt.look_weight,
            opt.stretch_weight,
            opt.groom_weight,
            opt.play_weight,
        ]
        .iter()
        .all(|w| *w == 0)
        {
            let map: serde_json::Value = serde_json::from_slice(bytes).ok()?;
            if map.get("ArchWeight").is_none() {
                opt.arch_weight = 0;
            }
            if map.get("BallWeight").is_none() {
                opt.ball_weight = 0;
            }
            if map.get("LickWeight").is_none() {
                opt.lick_weight = 0;
            }
            if opt.arch_weight == 0
                && opt.ball_weight == 0
                && opt.lick_weight == 0
                && map.get("FocusWeight").is_none()
            {
                opt.focus_weight = 0;
            }
            if [
                opt.arch_weight,
                opt.ball_weight,
                opt.lick_weight,
                opt.focus_weight,
            ] == [0; 4]
            {
                opt.wander_enabled &= map.get("WanderEnabled").is_some();
                opt.curious_enabled &= map.get("CuriousEnabled").is_some();
            }
        }
        Some(opt)
    }
}
impl Default for Options {
    fn default() -> Self {
        Self {
            selected: "墨团".into(),
            bindings: String::new(),
            cat_3d: false,
            full_cat: false,
            cat_rig: String::new(),
            chase_play: false,
            boost_percent: 35,
            portal_clicks: 4,
            free_mode: 1,
            wander_enabled: true,
            curious_enabled: true,
            icon_play: false,
            free_delay: 5,
            free_interval: 9,
            look_weight: 4,
            stretch_weight: 3,
            groom_weight: 2,
            play_weight: 1,
            arch_weight: 1,
            ball_weight: 2,
            lick_weight: 3,
            focus_weight: 2,
            arrival_pounce_weight: 4,
            arrival_spin_weight: 2,
            arrival_probe_weight: 4,
            scene: String::new(),
            startup_mode: String::new(),
            scene_name: String::new(),
            scene_pointer: String::new(),
            scene_response: -1,
            scene_distance: -1,
            scene_quiet_radius: 18,
            size: 100,
            distance: 12,
            quiet_radius: 18,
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
    #[serde(default)]
    pub coat: Option<String>,
    // The workshop owns the catalogue. The desktop only executes validated
    // bindings, but accepts both absent and null catalogues from older files.
    #[allow(dead_code)]
    #[serde(default, deserialize_with = "action_book")]
    pub action_book: Option<String>,
}
fn action_book<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<String>, D::Error> {
    let value = Option::<String>::deserialize(input)?;
    if value.as_ref().is_some_and(|s| s.len() > 64 * 1024) {
        return Err(serde::de::Error::custom("动作目录超过 64 KiB"));
    }
    Ok(value)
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
