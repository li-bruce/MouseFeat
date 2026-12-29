//! Mouse commands never consume or synthesize desktop input.
use crate::scene::{limited, safe};
use serde::Deserialize;
use std::path::Path;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    RI_MOUSE_LEFT_BUTTON_DOWN as LEFT, RI_MOUSE_LEFT_BUTTON_UP as UP,
    RI_MOUSE_MIDDLE_BUTTON_DOWN as MIDDLE, RI_MOUSE_RIGHT_BUTTON_DOWN as RIGHT,
};
#[derive(Clone, Copy, PartialEq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    #[default]
    None,
    Park,
    Next,
    Jump,
    Idle,
    Walk,
    Run,
    Click,
    Drag,
    Roll,
    Dizzy,
    Sleep,
}
impl Action {
    pub fn cue(self) -> Option<&'static str> {
        Some(match self {
            Self::Idle => "idle",
            Self::Walk => "walk",
            Self::Run => "run",
            Self::Click => "click",
            Self::Drag => "drag",
            Self::Roll => "roll",
            Self::Dizzy => "dizzy",
            Self::Sleep => "sleep",
            _ => return None,
        })
    }
}
#[derive(Deserialize, Debug)]
#[serde(default, rename_all = "PascalCase")]
pub struct Config {
    pub pointer: String,
    pub hotkeys: bool,
    pub reading: bool,
    pub press: Action,
    pub single: Action,
    pub double: Action,
    pub triple: Action,
    pub hold: Action,
    pub right: Action,
    pub middle: Action,
    pub wheel_up: Action,
    pub wheel_down: Action,
}
impl Default for Config {
    fn default() -> Self {
        use Action::*;
        Self {
            pointer: "wand".into(),
            hotkeys: true,
            reading: true,
            press: Click,
            single: None,
            double: Jump,
            triple: Park,
            hold: Sleep,
            right: None,
            middle: Park,
            wheel_up: Roll,
            wheel_down: Dizzy,
        }
    }
}
impl Config {
    pub fn load(base: &Path) -> Self {
        let mut config: Self = limited(&base.join("play.json"), 8192)
            .and_then(|data| {
                serde_json::from_slice(data.strip_prefix(&[239, 187, 191]).unwrap_or(&data)).ok()
            })
            .unwrap_or_default();
        if !matches!(config.pointer.as_str(), "wand" | "laser" | "bait" | "none")
            && !config.pointer.strip_prefix("png:").is_some_and(safe)
        {
            config.pointer = "wand".into()
        }
        config
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mode {
    #[default]
    Off,
    Pet,
    Laser,
    Fish,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Edge {
    pub flags: u32,
    pub time: u32,
    pub x: i32,
    pub y: i32,
}
#[derive(Default)]
struct Buttons {
    press: Option<Edge>,
    last: Option<Edge>,
    count: u8,
    moved: bool,
    held: bool,
}
fn far(edge: Edge, x: i32, y: i32) -> bool {
    edge.x.abs_diff(x) > 6 || edge.y.abs_diff(y) > 6
}
impl Buttons {
    fn tick(&mut self, t: u32, x: i32, y: i32, c: &Config) -> Action {
        if let Some(e) = self.press {
            self.moved |= far(e, x, y);
            if !self.moved && !self.held && t.wrapping_sub(e.time) >= 500 {
                self.held = true;
                self.count = 0;
                self.last = None;
                return c.hold;
            }
        } else if self
            .last
            .is_some_and(|e| t.wrapping_sub(e.time) >= 300 || far(e, x, y))
        {
            self.last = None;
            return match std::mem::take(&mut self.count) {
                1 => c.single,
                2 => c.double,
                _ => Action::None,
            };
        }
        Action::None
    }
    fn edge(&mut self, e: Edge, c: &Config) -> Action {
        if e.flags & LEFT != 0 {
            self.press = Some(e);
            self.moved = false;
            self.held = false;
        }
        if e.flags & UP != 0 {
            if let Some(down) = self.press.take() {
                if self.moved || self.held || far(down, e.x, e.y) {
                    self.count = 0;
                    self.last = None;
                    return Action::None;
                }
                self.count += 1;
                self.last = Some(e);
                if self.count == 3 {
                    self.count = 0;
                    self.last = None;
                    return c.triple;
                }
            }
        }
        if e.flags & LEFT != 0 {
            c.press
        } else if e.flags & MIDDLE != 0 {
            c.middle
        } else if e.flags & RIGHT != 0 {
            c.right
        } else {
            Action::None
        }
    }
}

#[derive(Default)]
pub struct Controls {
    pub pointer_revision: u32,
    pub config: Config,
    pub mode: Mode,
    pub reading: bool,
    pub parked: bool,
    buttons: Buttons,
    pub pointer: String,
    pub action: Action,
    pub sign: f64,
}
impl Controls {
    pub fn load(base: &Path) -> Self {
        let config = Config::load(base);
        Self {
            reading: config.reading,
            config,
            sign: 1.,
            ..Default::default()
        }
    }
    pub fn clear_events(&mut self) {
        self.buttons = Buttons::default();
        self.action = Action::None;
        self.sign = 1.;
    }
    pub fn switch(&mut self, new: Mode) {
        self.clear_events();
        self.parked = false;
        self.mode = new;
        self.pointer = match new {
            Mode::Pet => self.config.pointer.clone(),
            Mode::Off => "none".into(),
            Mode::Laser => "laser".into(),
            Mode::Fish => "bait".into(),
        };
    }
    pub fn cycle(&mut self) {
        self.pointer_revision = self.pointer_revision.wrapping_add(1);
        if self.mode == Mode::Off {
            self.switch(Mode::Pet);
            return;
        }
        self.pointer = match self.pointer.as_str() {
            "wand" => "laser",
            "laser" => "bait",
            "bait" => "none",
            "none" if self.config.pointer.starts_with("png:") => self.config.pointer.as_str(),
            _ => "wand",
        }
        .to_owned()
    }
    fn fire(&mut self, a: Action, sign: f64) {
        match a {
            Action::None => (),
            Action::Next => self.cycle(),
            Action::Park => self.parked = !self.parked,
            _ => {
                self.action = a;
                self.sign = sign
            }
        }
    }
    pub fn update(&mut self, edges: &[Edge], now: u32, x: i32, y: i32, wheel: i32) {
        if self.mode == Mode::Off {
            return;
        }
        for &e in edges {
            let act = self.buttons.tick(e.time, e.x, e.y, &self.config);
            self.fire(act, 1.);
            let act = self.buttons.edge(e, &self.config);
            self.fire(act, 1.);
        }
        let a = self.buttons.tick(now, x, y, &self.config);
        self.fire(a, 1.);
        if wheel != 0 {
            self.fire(
                if wheel > 0 {
                    self.config.wheel_up
                } else {
                    self.config.wheel_down
                },
                wheel.signum() as f64,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mouse(c: &mut Controls, flags: u32, time: u32) {
        c.update(
            &[Edge {
                flags,
                time,
                x: 12,
                y: 10,
            }],
            time,
            12,
            10,
            0,
        )
    }
    #[test]
    fn reading_defaults_on_but_respects_opt_out() {
        assert!(Config::default().reading);
        assert!(serde_json::from_str::<Config>("{}").unwrap().reading);
        assert!(
            !serde_json::from_str::<Config>(r#"{"Reading":false}"#)
                .unwrap()
                .reading
        );
    }
    #[test]
    fn distinct_clicks_hold_drag_and_cancel() {
        let mut c = Controls::default();
        c.config.single = Action::Run;
        mouse(&mut c, LEFT, 10);
        assert_eq!(c.action, Action::None);
        c.switch(Mode::Pet);
        mouse(&mut c, LEFT, 30);
        assert_eq!(std::mem::take(&mut c.action), Action::Click);
        mouse(&mut c, UP, 50);
        c.update(&[], 349, 12, 10, 0);
        assert_eq!(c.action, Action::None);
        c.update(&[], 350, 12, 10, 0);
        assert_eq!(c.action, Action::Run);
        for t in [400, 500] {
            mouse(&mut c, LEFT, t);
            mouse(&mut c, UP, t + 10)
        }
        c.update(&[], 820, 12, 10, 0);
        assert_eq!(c.action, Action::Jump);
        for t in [900, 990, 1090] {
            mouse(&mut c, LEFT, t);
            mouse(&mut c, UP, t + 10)
        }
        assert!(c.parked);
        mouse(&mut c, LEFT, 1200);
        c.update(&[], 1701, 12, 10, 0);
        assert_eq!(c.action, Action::Sleep);
        mouse(&mut c, UP, 1800);
        c.update(&[], 2199, 12, 10, 0);
        assert_eq!(c.action, Action::Sleep);
        mouse(&mut c, LEFT, 2200);
        c.update(&[], 2700, 50, 10, 0);
        mouse(&mut c, UP, 2710);
        c.update(&[], 3011, 12, 10, 0);
        assert_eq!(c.action, Action::Click);
        mouse(&mut c, LEFT, 3200);
        mouse(&mut c, UP, 3210);
        c.switch(Mode::Off);
        c.switch(Mode::Pet);
        c.update(&[], 3700, 12, 10, 0);
        assert!(!c.parked);
        assert_eq!(c.action, Action::None);
    }
    #[test]
    fn mapping_and_wheel() {
        let mut c = Controls::default();
        c.config = serde_json::from_str(
            r#"{"Pointer":"laser","WheelUp":"jump","WheelDown":"roll","Middle":"next"}"#,
        )
        .unwrap();
        c.switch(Mode::Pet);
        mouse(&mut c, MIDDLE, 10);
        assert_eq!(c.pointer, "bait");
        c.update(&[], 200, 12, 10, 1);
        assert_eq!(c.action, Action::Jump);
        c.update(&[], 250, 12, 10, -1);
        assert_eq!((c.action, c.sign), (Action::Roll, -1.));
        c.switch(Mode::Off);
        c.update(&[], 300, 12, 10, -1);
        assert_eq!(c.action, Action::None);
        assert!(!c.parked)
    }
}
