//! Validated, finite performances. No JSON, allocation, or inference in the frame loop.
use super::{feline, leisure, limited, safe, Appearance, Mode, Options, Pose, Scene};
use serde::Deserialize;
use std::{collections::HashMap, path::Path};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Trigger {
    HeadTap,
    BodyTap,
    HeadStroke,
    BodyStroke,
    Hello,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Clip {
    Idle = 0,
    Wait = -1,
    Look = 11,
    Focus = 25,
    Click = 3,
    Stretch = 12,
    Groom = 13,
    Play = 14,
    Lick = 20,
    Arch = 18,
    Ball = 19,
    Roll = 5,
    Sleep = 7,
    Sniff = 26,
    SlowBlink = 27,
    Knead = 28,
    Listen = 29,
    Stalk = 30,
    Pounce = 22,
    Spin = 23,
}

/// Both the editor and a live response advance a complete, time-scaled
/// performance. Only modify a drawn copy, never the follower's rest point.
pub(super) fn sample_pose(p: &mut Pose, id: i32, u: f64) {
    match id {
        3 | 5 => feline::touch(p, id == 5, u),
        7 => {
            p.nap = p.nap.max((u * std::f64::consts::PI).sin().powi(2));
            p.blink = p.blink.max(p.nap);
            p.state = "sleep";
        }
        11..=14 => leisure::perform(p, (id - 11) as usize, u, false),
        18..=20 => leisure::perform(p, (id - 14) as usize, u, false),
        25 => leisure::perform(p, leisure::FOCUS, u, false),
        26..=30 => feline::daily_pose(p,id,u),
        22 => feline::pounce(p,u),
        23 => feline::audition(p,id,Some(u)),
        _ => {}
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Step {
    action: Clip,
    ms: u32,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Rule {
    trigger: Trigger,
    enabled: bool,
    chance: u32,
    a: Vec<Step>,
    b: Vec<Step>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Book {
    version: u32,
    mode: String,
    pointer: String,
    icon_play: bool,
    notes: HashMap<String, String>,
    rules: Vec<Rule>,
}
impl Book {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let b: Book =
            serde_json::from_slice(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes)).ok()?;
        if b.version != 1
            || !matches!(b.mode.as_str(), "companion" | "interact" | "train")
            || !matches!(b.pointer.as_str(), "none" | "laser" | "wand" | "global")
            || b.rules.len() != 5
            || b.notes.len() > 32
            || b.notes.iter().any(|(k, v)| {
                k.trim().is_empty()
                    || k.encode_utf16().count() > 128
                    || v.encode_utf16().count() > 400
            })
        {
            return None;
        }
        for (i, r) in b.rules.iter().enumerate() {
            if r.chance > 100 || b.rules[..i].iter().any(|s| s.trigger == r.trigger) {
                return None;
            }
            for seq in [&r.a, &r.b] {
                if !(1..=8).contains(&seq.len())
                    || seq.iter().any(|s| !(100..=5000).contains(&s.ms))
                    || seq.iter().map(|s| s.ms).sum::<u32>() > 15000
                {
                    return None;
                }
            }
        }
        Some(b)
    }
}

struct Playing {
    rule: usize,
    alternate: bool,
    step: usize,
    elapsed: f64,
}
#[derive(Default)]
pub(super) struct Player {
    hello_until: Option<f64>,
    book: Option<Book>,
    playing: Option<Playing>,
    dice: leisure::Dice,
}
impl Player {
    pub(super) fn load(base: &Path, opt: &mut Options, probe: bool) -> Self {
        opt.icon_play = false;
        if probe || !opt.cat_3d || !opt.scene.is_empty() || !safe(&opt.selected) {
            return Self::default();
        }
        let key = if opt.full_cat && opt.selected == "黑炭" && base.join("Pets/pet-黑炭.pet.json").is_file() {
            "黑炭（内置）"
        } else {
            &opt.selected
        };
        let book = limited(
            &base
                .join("Behaviors")
                .join(format!("cat-{key}.json")),
            65536,
        )
        .and_then(|v| Book::parse(&v));
        opt.icon_play = book.as_ref().is_some_and(|b| b.icon_play);
        Self {
            book,
            ..Self::default()
        }
    }
    fn start(&mut self, code: u32) -> bool {
        let Some(b) = &self.book else { return false };
        let Some((rule, r)) = b
            .rules
            .iter()
            .enumerate()
            .find(|(_, r)| r.enabled && r.trigger as u32 + 1 == code)
        else {
            return false;
        };
        let alternate = self.dice.draw(&[100 - r.chance, r.chance]) == Some(1);
        self.playing = Some(Playing {
            rule,
            alternate,
            step: 0,
            elapsed: 0.,
        });
        true
    }
    pub(super) fn apply(&mut self, p: &mut Pose, dt: f64) -> bool {
        let (Some(b), Some(t)) = (&self.book, &mut self.playing) else {
            return false;
        };
        let r = &b.rules[t.rule];
        let seq = if t.alternate { &r.b } else { &r.a };
        t.elapsed += dt.max(0.) * 1000.;
        while let Some(s) = seq.get(t.step) {
            if t.elapsed >= s.ms as f64 {
                t.elapsed -= s.ms as f64;
                t.step += 1;
                continue;
            }
            let u = t.elapsed / s.ms as f64;
            sample_pose(p, s.action as i32, u);
            return true;
        }
        self.playing = None;
        false
    }
}
impl Scene {
    pub fn allows_touch(&self) -> bool {
        self.touch
            .book
            .as_ref()
            .is_some_and(|b| b.mode == "interact")
            && !self.play.parked
            && matches!(self.skin, Appearance::Model(_))
            && matches!(self.play.mode, Mode::Off | Mode::Pet)
    }
    pub fn touch_busy(&self) -> bool {
        self.touch.playing.is_some()
    }
    pub fn set_touch_enabled(&mut self, enabled: bool) {
        self.touch_enabled = enabled;
    }
    pub fn cancel_touch(&mut self) {
        self.touch.hello_until = None;
        self.touch.playing = None;
        self.touch_enabled = false;
    }
    pub fn touch_event(&mut self, code: u32) {
        if self.allows_touch() && !self.touch_busy() && self.touch.start(code) {
            self.touch.hello_until = None;
            self.play.arrival.clear();
            self.leisure.cancel();
            self.release = Default::default();
            self.cat = Default::default();
        }
    }
    pub fn request_hello(&mut self, now: f64) {
        if self.allows_touch() {
            // Closing the tray moves the target. Let the chase finish before
            // greeting and expire the request if the owner goes back to work.
            self.touch.hello_until = Some(now + 6.);
        }
    }
    pub(super) fn poll_hello(&mut self, now: f64, interrupted: bool) {
        if let Some(deadline) = self.touch.hello_until {
            if interrupted || now > deadline || !self.allows_touch() {
                self.touch.hello_until = None;
            } else if !self.motion.chasing() && !self.play.rest.animating() && !self.roaming() {
                self.touch.hello_until = None;
                self.touch_event(5);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Vec<u8> {
        let rules:Vec<_>=["headTap","bodyTap","headStroke","bodyStroke","hello"].iter().map(|t|
            serde_json::json!({"Trigger":t,"Enabled":true,"Chance":100,"A":[{"Action":"look","Ms":200}],
            "B":[{"Action":"wait","Ms":100},{"Action":"focus","Ms":300}]})).collect();
        serde_json::to_vec(&serde_json::json!({"Version":1,"Mode":"interact","Pointer":"none","IconPlay":true,"Notes":{},"Rules":rules})).unwrap()
    }
    #[test]
    fn extended_steps_cross_the_saved_file_boundary() {
        let source = String::from_utf8(sample()).unwrap();
        for (action, id) in [("sniff",26), ("slowBlink",27), ("knead",28), ("listen",29),
                             ("stalk",30), ("pounce",22), ("spin",23)] {
            let book = Book::parse(source.replace("focus",action).as_bytes()).unwrap();
            assert_eq!(book.rules[0].b[1].action as i32, id);
        }
    }
    #[test]
    fn finite_branch_and_frame_skip() {
        let mut player = Player {
            book: Book::parse(&sample()),
            ..Default::default()
        };
        let mut p = Pose::default();
        assert!(!player.start(0));
        assert!(player.start(3));
        assert!(player.apply(&mut p, 0.15));
        assert_eq!(p.state, "focus");
        assert!(!player.apply(&mut p, 0.25));
        assert!(!player.apply(&mut p, 0.01));
    }
    #[test]
    fn body_permissions_and_pin_are_exclusive() {
        let mut c = super::super::Controls::default();
        let mut scene = Scene::new(Options::default(), Appearance::model(""));
        scene.touch.book = Book::parse(&sample());
        assert!(scene.allows_touch());
        scene.touch_event(1);
        scene.touch_event(2);
        assert_eq!(scene.touch.playing.as_ref().unwrap().rule, 0);
        c.parked = true;
        scene.control(&mut c, false);
        scene.touch_event(3);
        assert!(!scene.touch_busy() && !scene.allows_touch());
        c.parked = false;
        scene.control(&mut c, false);
        for mode in ["companion", "train"] {
            scene.touch.book.as_mut().unwrap().mode = mode.into();
            assert!(!scene.allows_touch());
        }
    }
    #[test]
    fn stale_or_unsafe_book_never_requests_pointer_access() {
        let raw = String::from_utf8(sample()).unwrap();
        for (old, new) in [
            ("headTap", "bodyTap"),
            ("focus", "exec"),
            ("300", "0"),
            ("interact", "invalid"),
        ] {
            assert!(Book::parse(raw.replace(old, new).as_bytes()).is_none());
        }
    }
}
