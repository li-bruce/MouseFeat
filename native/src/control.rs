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
    Look,
    Stretch,
    Groom,
    Play,
    Arch,
    Ball,
    Lick,
    Focus,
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
            Self::Look => "look",
            Self::Stretch => "stretch",
            Self::Groom => "groom",
            Self::Play => "play",
            Self::Arch => "arch",
            Self::Ball => "ball",
            Self::Lick => "lick",
            Self::Focus => "focus",
            _ => return None,
        })
    }
}

// Decode the selected project's sparse event overrides once. An absent
// entry inherits any future global changes, while "none" means disabled.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "PascalCase")]
struct Overrides {
    press: Option<Action>,
    single: Option<Action>,
    double: Option<Action>,
    triple: Option<Action>,
    hold: Option<Action>,
    right: Option<Action>,
    middle: Option<Action>,
    wheel_up: Option<Action>,
    wheel_down: Option<Action>,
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
    pub wheel_version: i32,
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
            press: None,
            single: Click,
            double: Jump,
            triple: Park,
            hold: Sleep,
            right: None,
            middle: Park,
            wheel_up: Roll,
            wheel_down: Roll,
            wheel_version: 0,
        }
    }
}
impl Config {
    pub fn load(base: &Path) -> Self {
        Self::decode(&limited(&base.join("play.json"), 8192).unwrap_or_default())
    }
    pub fn decode(data: &[u8]) -> Self {
        let mut config: Self =
            serde_json::from_slice(data.strip_prefix(&[239, 187, 191]).unwrap_or(data))
                .unwrap_or_default();
        // Migrate the original default pairs. Versioned custom bindings win.
        if config.wheel_version < 2
            && config.press == Action::Click
            && config.single == Action::None
        {
            config.press = Action::None;
            config.single = Action::Click;
        }
        if config.wheel_version < 2
            && config.wheel_up == Action::Roll
            && config.wheel_down == Action::Dizzy
        {
            config.wheel_down = Action::Roll;
        }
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
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Edge {
    pub flags: u32,
    pub time: u32,
    pub x: i32,
    pub y: i32,
}

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub enum ChaseEvent {
    #[default]
    None,
    Boost,
    Portal,
}

/// Shared by the workshop canvas and desktop. Only completed, undragged
/// left clicks on a verified blank surface are passed to this counter.
#[derive(Default)]
pub struct ChaseClicks {
    // Keep the original point, but advance its timestamp. A stream of clicks
    // that slowly drifts across the screen must not become one large combo.
    anchor: Option<Edge>,
    rules: (bool, u8),
    count: u8,
}

impl ChaseClicks {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    fn claimed(&self) -> bool {
        (self.rules.0 && self.count >= 2) || (self.rules.1 > 0 && self.count >= 3)
    }
    fn done(&self) -> bool {
        self.claimed() && (self.rules.1 == 0 || self.count >= self.rules.1)
    }
    pub fn click(&mut self, time: u32, x: i32, y: i32, rules: (bool, u8)) -> ChaseEvent {
        let (boost, threshold) = rules;
        let portal = (3..=6).contains(&threshold);
        if !boost && !portal {
            self.clear();
            return ChaseEvent::None;
        }
        let rules = (boost, if portal { threshold } else { 0 });
        if self.rules != rules
            || self
                .anchor
                .is_none_or(|e| time.wrapping_sub(e.time) >= 300 || far(e, x, y))
        {
            self.count = 0;
            self.rules = rules;
            self.anchor = Some(Edge {
                x,
                y,
                time,
                flags: UP,
            });
        }
        if let Some(anchor) = &mut self.anchor {
            anchor.time = time;
        }
        self.count = self.count.saturating_add(1);
        if boost && self.count == 2 {
            ChaseEvent::Boost
        } else if portal && self.count == threshold {
            ChaseEvent::Portal
        } else {
            ChaseEvent::None
        }
    }
}

/// Bindings have distinct identities even when they map to the same command.
/// A pin made by the middle button cannot be released by a left triple click.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Gesture {
    #[default]
    None,
    Press,
    Single,
    Double,
    Triple,
    Hold,
    Right,
    Middle,
    WheelUp,
    WheelDown,
}
impl Gesture {
    fn override_action(self, c: &Overrides) -> Option<Action> {
        match self {
            Self::None => None,
            Self::Press => c.press,
            Self::Single => c.single,
            Self::Double => c.double,
            Self::Triple => c.triple,
            Self::Hold => c.hold,
            Self::Right => c.right,
            Self::Middle => c.middle,
            Self::WheelUp => c.wheel_up,
            Self::WheelDown => c.wheel_down,
        }
    }
    fn action(self, c: &Config) -> Action {
        match self {
            Self::None => Action::None,
            Self::Press => c.press,
            Self::Single => c.single,
            Self::Double => c.double,
            Self::Triple => c.triple,
            Self::Hold => c.hold,
            Self::Right => c.right,
            Self::Middle => c.middle,
            Self::WheelUp => c.wheel_up,
            Self::WheelDown => c.wheel_down,
        }
    }
}

/// One toggle per burst of middle-button downs. Keep the first position,
/// but advance the timestamp so the third/fourth clicks cannot undo a pin.
#[derive(Default)]
struct MiddleBurst {
    anchor: Option<Edge>,
    consumed: bool,
}
impl MiddleBurst {
    fn pair(&mut self, e: Edge) -> bool {
        if self
            .anchor
            .is_none_or(|old| e.time.wrapping_sub(old.time) >= 300 || far(old, e.x, e.y))
        {
            self.anchor = Some(e);
            self.consumed = false;
            return false;
        }
        if let Some(anchor) = &mut self.anchor {
            anchor.time = e.time;
        }
        !std::mem::replace(&mut self.consumed, true)
    }
}

#[derive(Default)]
struct Buttons {
    press: Option<Edge>,
    last: Option<Edge>,
    count: u8,
    moved: bool,
    held: bool,
    chase: ChaseClicks,
}
pub(crate) const HOLD_SLOP: u32 = 6;
fn far(edge: Edge, x: i32, y: i32) -> bool {
    edge.x.abs_diff(x) > HOLD_SLOP || edge.y.abs_diff(y) > HOLD_SLOP
}
impl Buttons {
    fn cancel_series(&mut self) {
        self.count = 0;
        self.last = None;
        self.chase.clear();
    }
    fn tick(&mut self, t: u32, x: i32, y: i32) -> Gesture {
        if let Some(e) = self.press {
            self.moved |= far(e, x, y);
            if !self.moved && !self.held && t.wrapping_sub(e.time) >= 500 {
                self.held = true;
                self.cancel_series();
                return Gesture::Hold;
            }
        } else if self
            .last
            .is_some_and(|e| t.wrapping_sub(e.time) >= 300 || far(e, x, y))
        {
            let count = self.count;
            self.cancel_series();
            return match count {
                1 => Gesture::Single,
                2 => Gesture::Double,
                _ => Gesture::None,
            };
        }
        Gesture::None
    }
    fn edge(
        &mut self,
        e: Edge,
        rules: Option<(bool, u8)>,
        blank: &mut impl FnMut(Edge) -> bool,
    ) -> (Gesture, ChaseEvent) {
        if e.flags & (RIGHT | MIDDLE) != 0 && self.chase.count > 0 {
            self.cancel_series();
        }
        if e.flags & LEFT != 0 {
            self.press = Some(e);
            self.moved = false;
            self.held = false;
        }
        if e.flags & UP != 0 {
            if let Some(down) = self.press.take() {
                if self.moved || self.held || far(down, e.x, e.y) {
                    self.cancel_series();
                    return (Gesture::None, ChaseEvent::None);
                }
                // Once a chase gesture has won, absorb its trailing clicks
                // until the normal timeout. In particular a teleport may
                // already have ended the chase before the next release.
                if self.chase.claimed() && (self.chase.done() || rules.is_none()) {
                    self.last = Some(e);
                    return (Gesture::None, ChaseEvent::None);
                }
                if let Some(rules) = rules.filter(|_| self.count == 0 || self.chase.count > 0) {
                    if blank(e) {
                        let event = self.chase.click(e.time, e.x, e.y, rules);
                        if self.chase.claimed() {
                            self.count = 0;
                            self.last = self.chase.anchor;
                            return (Gesture::None, event);
                        }
                    } else {
                        self.chase.clear();
                    }
                } else {
                    self.chase.clear();
                }
                self.count += 1;
                self.last = Some(e);
                if self.count == 3 {
                    self.cancel_series();
                    return (Gesture::Triple, ChaseEvent::None);
                }
            }
        }
        let action = if e.flags & LEFT != 0
            && (self.chase.count == 0 || (rules.is_none() && !self.chase.claimed()))
        {
            Gesture::Press
        } else if e.flags & MIDDLE != 0 {
            Gesture::Middle
        } else if e.flags & RIGHT != 0 {
            Gesture::Right
        } else {
            Gesture::None
        };
        (action, ChaseEvent::None)
    }
}

#[derive(Default)]
pub struct Controls {
    pub pointer_revision: u32,
    project: Mode,
    overrides: Overrides,
    pub config: Config,
    pub mode: Mode,
    pub reading: bool,
    pub parked: bool,
    pub freestyle: bool,
    pin_source: Gesture,
    middle: MiddleBurst,
    // Saved preference for the bound project, independent of temporary
    // shortcut changes and of the global system-cursor-only setting.
    project_pointer: String,
    buttons: Buttons,
    pub pointer: String,
    pub action: Action,
    pub chase_event: ChaseEvent,
    pub sign: f64,
}
impl Controls {
    pub fn bind_project(&mut self, scene: &str, json: &str, pointer: &str) {
        self.project = match scene {
            "laser" => Mode::Laser,
            "fish" => Mode::Fish,
            _ => Mode::Pet,
        };
        self.project_pointer.clear();
        if matches!(pointer, "wand" | "laser" | "bait" | "none") {
            self.project_pointer.push_str(pointer);
        }
        self.overrides = if json.is_empty() || json.len() > 1024 {
            Overrides::default()
        } else {
            serde_json::from_str(json).unwrap_or_default()
        };
    }
    fn resolve(&self, event: Gesture) -> Action {
        if self.mode == self.project {
            if let Some(action) = event.override_action(&self.overrides) {
                return action;
            }
        }
        event.action(&self.config)
    }
    // Keep the live mode, pin and temporary prop when saving unrelated globals.
    pub fn apply_globals(&mut self, config: Config) {
        let pointer_changed = config.pointer != self.config.pointer;
        self.config = config;
        self.reading = self.config.reading;
        if pointer_changed {
            self.restore_pointer();
        }
        self.clear_events();
    }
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
        self.middle = MiddleBurst::default();
        self.clear_actions();
    }
    fn clear_actions(&mut self) {
        self.buttons = Buttons::default();
        self.action = Action::None;
        self.chase_event = ChaseEvent::None;
        self.sign = 1.;
    }
    pub fn switch(&mut self, new: Mode) {
        self.clear_events();
        self.parked = false;
        self.freestyle = false;
        self.pin_source = Gesture::None;
        self.mode = new;
        self.restore_pointer();
    }
    fn restore_pointer(&mut self) {
        let selected = match self.mode {
            Mode::Off => "none",
            _ if self.config.pointer == "none" => "none",
            m if m == self.project && !self.project_pointer.is_empty() => &self.project_pointer,
            Mode::Pet => &self.config.pointer,
            Mode::Laser => "laser",
            Mode::Fish => "bait",
        };
        self.pointer.clear();
        self.pointer.push_str(selected);
    }
    pub fn toggle_free(&mut self) {
        self.clear_events();
        self.freestyle = !self.fixed();
        self.parked = false;
        self.pin_source = Gesture::None;
    }
    pub fn toggle_pin(&mut self) {
        self.clear_events();
        self.parked = !self.fixed();
        self.freestyle = false;
        self.pin_source = Gesture::None;
    }
    pub fn fixed(&self) -> bool {
        self.parked || self.freestyle
    }
    /// Timed bindings must also work when an inactive pet is asleep.
    pub fn unlock_wait(&self, now: u32) -> Option<f64> {
        if !self.parked {
            return None;
        }
        let (start, delay) = match self.pin_source {
            Gesture::Hold if !self.buttons.moved && !self.buttons.held => {
                (self.buttons.press?.time, 500u32)
            }
            Gesture::Single | Gesture::Double if self.buttons.press.is_none() => {
                (self.buttons.last?.time, 300u32)
            }
            _ => return None,
        };
        Some(delay.saturating_sub(now.wrapping_sub(start)) as f64 / 1000.)
    }
    pub fn cycle(&mut self) {
        if self.config.pointer == "none" {
            return;
        }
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
    fn fire(&mut self, gesture: Gesture) {
        if gesture == Gesture::None || (self.fixed() && gesture != self.pin_source) {
            return;
        }
        let a = self.resolve(gesture);
        if self.fixed() && a != Action::Park {
            return;
        }
        match a {
            Action::None => (),
            Action::Next => self.cycle(),
            Action::Park => {
                self.clear_actions();
                self.parked = !self.parked;
                self.pin_source = if self.parked { gesture } else { Gesture::None };
            }
            _ => {
                self.action = a;
                self.sign = if gesture == Gesture::WheelDown {
                    -1.
                } else {
                    1.
                }
            }
        }
    }
    #[cfg(test)]
    fn update(&mut self, edges: &[Edge], now: u32, x: i32, y: i32, wheel: i32) {
        self.update_with_chase(edges, now, x, y, wheel, None, |_| false);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn update_with_chase(
        &mut self,
        edges: &[Edge],
        now: u32,
        x: i32,
        y: i32,
        wheel: i32,
        rules: Option<(bool, u8)>,
        mut blank: impl FnMut(Edge) -> bool,
    ) {
        if self.mode == Mode::Off || (self.fixed() && self.pin_source == Gesture::None) {
            return;
        }
        let rules = rules.filter(|&(boost, n)| boost || (3..=6).contains(&n));
        for &e in edges {
            if self.parked && self.pin_source == Gesture::Middle && e.flags & MIDDLE == 0 {
                continue;
            }
            let act = self.buttons.tick(e.time, e.x, e.y);
            self.fire(act);
            let enabled = if self.parked { None } else { rules };
            let (act, event) = self.buttons.edge(e, enabled, &mut blank);
            if act != Gesture::Middle || self.resolve(act) != Action::Park || self.middle.pair(e) {
                self.fire(act);
            }
            if event != ChaseEvent::None && !self.parked {
                self.chase_event = event;
                self.action = Action::None;
            }
        }
        let a = self.buttons.tick(now, x, y);
        self.fire(a);
        if wheel != 0 {
            if self.buttons.chase.count > 0 {
                self.buttons.cancel_series();
            }
            self.fire(if wheel > 0 {
                Gesture::WheelUp
            } else {
                Gesture::WheelDown
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tap(c: &mut Controls, t: u32, blank: bool, rules: Option<(bool, u8)>) -> ChaseEvent {
        let down = Edge {
            flags: LEFT,
            x: 200,
            y: -30,
            time: t,
        };
        let up = Edge {
            flags: UP,
            time: t.wrapping_add(18),
            ..down
        };
        c.update_with_chase(&[down, up], up.time, up.x, up.y, 0, rules, |_| blank);
        std::mem::take(&mut c.chase_event)
    }

    #[test]
    fn overrides_implement_inherit_disabled_and_live_project_switching() {
        let mut c = Controls::default();
        c.config.wheel_down = Action::Dizzy;
        c.bind_project(
            "",
            r#"{"Single":"groom","WheelUp":"none","Middle":"ball"}"#,
            "",
        );
        c.switch(Mode::Pet);
        tap(&mut c, 50, false, None);
        c.update(&[], 380, 200, -30, 0);
        assert_eq!(std::mem::take(&mut c.action), Action::Groom);
        c.update(&[], 400, 0, 0, 1);
        assert_eq!(c.action, Action::None);
        c.update(&[], 410, 0, 0, -1);
        assert_eq!(std::mem::take(&mut c.action), Action::Dizzy);
        c.update(
            &[Edge {
                flags: MIDDLE,
                time: 450,
                ..Default::default()
            }],
            450,
            0,
            0,
            0,
        );
        assert_eq!(c.action, Action::Ball);
        assert!(!c.parked);
        c.switch(Mode::Laser);
        c.update(&[], 490, 0, 0, 1);
        assert_eq!(c.action, Action::Roll);
        c.switch(Mode::Pet);
        c.update(&[], 500, 0, 0, 1);
        assert_eq!(c.action, Action::None);
        c.bind_project("laser", r#"{"WheelUp":"lick"}"#, "");
        c.switch(Mode::Laser);
        c.update(&[], 550, 0, 0, 1);
        assert_eq!(c.action, Action::Lick);
        c.switch(Mode::Off);
        c.update(&[], 580, 0, 0, 1);
        assert_eq!(c.action, Action::None);
    }

    #[test]
    fn blank_series_boosts_once_and_teleports_once_without_parking() {
        for mode in [Mode::Pet, Mode::Laser, Mode::Fish] {
            for threshold in 3u8..=6 {
                let mut c = Controls::default();
                c.switch(mode);
                for n in 1..=10 {
                    let event = tap(&mut c, n as u32 * 115, true, Some((true, threshold)));
                    let expected = if n == 2 {
                        ChaseEvent::Boost
                    } else if n == threshold {
                        ChaseEvent::Portal
                    } else {
                        ChaseEvent::None
                    };
                    assert_eq!(event, expected);
                    assert!(!c.parked);
                    if n >= 2 {
                        assert_eq!(c.action, Action::None);
                    }
                }
                // The last clicks can arrive when the portal has closed.
                for t in [1240, 1340, 1440] {
                    assert_eq!(tap(&mut c, t, true, None), ChaseEvent::None);
                }
                assert!(!c.parked);
                c.update(&[], 1800, 200, -30, 0);
                assert_eq!(c.action, Action::None);
                for t in [1900, 2010, 2120] {
                    tap(&mut c, t, true, None);
                }
                assert!(c.parked);
            }
        }
    }

    #[test]
    fn optional_chase_rules_preserve_single_and_nonblank_bindings() {
        let mut c = Controls::default();
        c.config.single = Action::Walk;
        c.switch(Mode::Pet);
        tap(&mut c, 100, true, Some((true, 4)));
        c.update(&[], 420, 200, -30, 0);
        assert_eq!(c.action, Action::Walk);
        for t in [500, 600] {
            tap(&mut c, t, false, Some((true, 4)));
        }
        c.update(&[], 940, 200, -30, 0);
        assert_eq!(c.action, Action::Jump);
        let portal = Some((false, 4));
        for t in [1000, 1100] {
            assert_eq!(tap(&mut c, t, true, portal), ChaseEvent::None);
        }
        c.update(&[], 1450, 200, -30, 0);
        assert_eq!(c.action, Action::Jump);
        for t in [1600, 1700, 1800] {
            assert_eq!(tap(&mut c, t, true, portal), ChaseEvent::None);
        }
        assert_eq!(tap(&mut c, 1900, true, portal), ChaseEvent::Portal);
        assert!(!c.parked);
        let boost = Some((true, 0));
        tap(&mut c, 2400, true, boost);
        assert_eq!(tap(&mut c, 2500, true, boost), ChaseEvent::Boost);
        for t in [2600, 2700, 2800] {
            assert_eq!(tap(&mut c, t, true, boost), ChaseEvent::None);
        }
        assert!(!c.parked);
    }

    #[test]
    fn skip_sampling_outside_chase_and_cancel_on_drag_hold_or_mode_change() {
        let rules = Some((true, 4));
        let mut c = Controls::default();
        let down = Edge {
            flags: LEFT,
            x: 200,
            y: -30,
            time: 40,
        };
        let up = Edge {
            flags: UP,
            time: 70,
            ..down
        };
        for (mode, parked, enabled) in [
            (Mode::Off, false, rules),
            (Mode::Pet, true, rules),
            (Mode::Pet, false, None),
            (Mode::Laser, false, Some((false, 0))),
        ] {
            c.switch(mode);
            c.parked = parked;
            c.update_with_chase(&[down, up], 70, 200, -30, 0, enabled, |_| panic!("sampled"));
        }
        c.switch(Mode::Laser);
        let drag = Edge { x: 208, ..up };
        c.update_with_chase(&[down, drag], 70, 208, -30, 0, rules, |_| panic!("drag"));
        assert_eq!(tap(&mut c, 145, true, rules), ChaseEvent::None);
        c.clear_events();
        assert_eq!(tap(&mut c, 215, true, rules), ChaseEvent::None);
        c.switch(Mode::Pet);
        assert_eq!(tap(&mut c, 320, true, rules), ChaseEvent::None);
        let down = Edge { time: 430, ..down };
        let up = Edge { time: 950, ..up };
        c.update_with_chase(&[down, up], 950, 200, -30, 0, rules, |_| panic!("hold"));
        assert_eq!(c.action, Action::Sleep);
        assert_eq!(tap(&mut c, 1020, true, rules), ChaseEvent::None);
    }

    #[test]
    fn chase_clock_wrap_anchor_tolerance_and_expiry() {
        let mut clicks = ChaseClicks::default();
        let rules = (true, 4);
        assert_eq!(
            clicks.click(u32::MAX - 100, -1280, 32, rules),
            ChaseEvent::None
        );
        assert_eq!(clicks.click(10, -1275, 32, rules), ChaseEvent::Boost);
        assert_eq!(clicks.click(80, -1270, 32, rules), ChaseEvent::None);
        assert_eq!(clicks.click(140, -1270, 32, rules), ChaseEvent::Boost);
        assert_eq!(clicks.click(440, -1270, 32, rules), ChaseEvent::None);
        clicks.clear();
        assert_eq!(clicks.click(480, -1270, 32, rules), ChaseEvent::None);
    }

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
        c.config.press = Action::Click;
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
        assert_eq!(c.action, Action::None);
        c.toggle_pin();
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
    fn middle_pin_uses_bursts_and_only_its_own_gesture_unlocks() {
        let mut c = Controls::default();
        mouse(&mut c, MIDDLE, 1);
        mouse(&mut c, MIDDLE, 70);
        assert!(!c.fixed());
        c.switch(Mode::Pet);
        for time in [100, 400] {
            mouse(&mut c, MIDDLE, time);
            assert!(!c.fixed());
        }
        let far = Edge {
            flags: MIDDLE,
            x: 19,
            y: 10,
            time: 445,
        };
        c.update(&[far], 445, 19, 10, 0);
        assert!(!c.fixed());
        c.update(&[Edge { time: 500, ..far }], 500, 19, 10, 0);
        assert!(c.parked);
        for time in [580, 665, 780] {
            c.update(&[Edge { time, ..far }], time, 19, 10, 0);
            assert!(c.parked);
        }
        for t in [1200, 1300, 1400] {
            tap(&mut c, t, true, Some((true, 4)));
        }
        mouse(&mut c, RIGHT, 1550);
        mouse(&mut c, LEFT, 1600);
        c.update(&[], 2200, 12, 10, 1);
        mouse(&mut c, UP, 2250);
        c.update(&[], 2320, 40, 100, -1);
        assert!(c.parked);
        assert_eq!((c.action, c.chase_event), (Action::None, ChaseEvent::None));
        mouse(&mut c, MIDDLE, 2400);
        assert!(c.parked);
        mouse(&mut c, MIDDLE, 2530);
        assert!(!c.fixed());
        mouse(&mut c, MIDDLE, 2570);
        mouse(&mut c, MIDDLE, 2710);
        assert!(!c.fixed());
        mouse(&mut c, LEFT, 3100);
        assert_eq!(c.action, Action::None);
        mouse(&mut c, UP, 3120);
        c.update(&[], 3421, 12, 10, 0);
        assert_eq!(c.action, Action::Click);
    }
    #[test]
    fn keyboard_pin_and_free_ignore_mapped_actions_but_unlock_each_other() {
        let mut c = Controls::default();
        c.toggle_pin();
        assert_eq!(c.mode, Mode::Off);
        c.toggle_free();
        assert!(!c.fixed());
        c.switch(Mode::Fish);
        c.toggle_free();
        mouse(&mut c, MIDDLE, 200);
        mouse(&mut c, MIDDLE, 260);
        assert!(c.fixed());
        c.toggle_pin();
        assert!(!c.fixed());
        c.toggle_pin();
        mouse(&mut c, LEFT, 400);
        c.update(&[], 970, 12, 10, 1);
        assert_eq!(c.action, Action::None);
        assert!(c.parked);
        c.toggle_free();
        assert!(!c.fixed());
    }
    #[test]
    fn alternate_park_bindings_release_only_on_the_original_trigger() {
        let mut c = Controls::default();
        c.switch(Mode::Laser);
        for t in [150, 230, 330] {
            tap(&mut c, t, false, None);
        }
        assert!(c.parked);
        mouse(&mut c, MIDDLE, 900);
        mouse(&mut c, MIDDLE, 1000);
        assert!(c.parked);
        for t in [1300, 1400, 1500] {
            tap(&mut c, t, false, None);
        }
        assert!(!c.parked);
        c.config.hold = Action::Park;
        mouse(&mut c, LEFT, 1900);
        c.update(&[], 2400, 12, 10, 0);
        assert!(c.parked);
        mouse(&mut c, UP, 2440);
        mouse(&mut c, LEFT, 3000);
        assert_eq!(c.unlock_wait(3250), Some(0.25));
        c.update(&[], 3500, 12, 10, 0);
        assert!(!c.fixed());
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
