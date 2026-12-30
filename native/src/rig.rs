//! Small, data-only animation layers for the ink cat. Joint rotations are
//! relative to the procedural pose, so a missing track costs no motion.
use crate::leisure;
use crate::model::Pose;
use crate::model::STATES as NAMES;
use serde::de::{self, value::MapAccessDeserializer, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Joints {
    pub head: f32,
    pub spine: f32,
    pub front: f32,
    pub back: f32,
    pub sway: f32,
}

impl Joints {
    fn valid(self) -> bool {
        self.head.abs() <= 30.
            && self.spine.abs() <= 20.
            && self.front.abs() <= 40.
            && self.back.abs() <= 40.
            && self.sway.abs() <= 60.
    }
    fn blend(self, b: Self, k: f32) -> Self {
        let mix = |x: f32, y: f32| x + k * (y - x);
        Self {
            head: mix(self.head, b.head),
            spine: mix(self.spine, b.spine),
            front: mix(self.front, b.front),
            back: mix(self.back, b.back),
            sway: mix(self.sway, b.sway),
        }
    }
}

// Require JSON objects, including for a neutral frame. Serde's default
// derived struct deserializer also accepts positional arrays.
struct Frame(Joints);
impl<'de> Deserialize<'de> for Frame {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Object;
        impl<'de> Visitor<'de> for Object {
            type Value = Frame;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a joint keyframe")
            }
            fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<Frame, M::Error> {
                let pose = Joints::deserialize(MapAccessDeserializer::new(map))?;
                if !pose.valid() {
                    return Err(de::Error::custom("joint out of range"));
                }
                Ok(Frame(pose))
            }
        }
        d.deserialize_map(Object)
    }
}

// Keep the 15 portable frame/GLB slots stable. Append the cat's optional
// leisure tracks using the same indices as the desktop scheduler.
const TRACK_COUNT: usize = leisure::FIRST + leisure::COUNT;
fn track_index(name: &str) -> Option<usize> {
    NAMES
        .iter()
        .position(|&key| key == name)
        .or_else(|| leisure::slot(name))
}

#[derive(Default)]
struct Clips([Vec<Frame>; TRACK_COUNT]);

impl<'de> Deserialize<'de> for Clips {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Names;
        impl<'de> Visitor<'de> for Names {
            type Value = Clips;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a mapping of actions to keyframes")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Clips, M::Error> {
                let mut out = Clips::default();
                while let Some(key) = map.next_key::<String>()? {
                    let Some(i) = track_index(&key) else {
                        return Err(de::Error::custom("unknown joint action"));
                    };
                    if !out.0[i].is_empty() {
                        return Err(de::Error::custom("duplicate joint action"));
                    }
                    let frames: Vec<Frame> = map.next_value()?;
                    if !(1..=16).contains(&frames.len()) {
                        return Err(de::Error::custom("expected 1 to 16 frames"));
                    }
                    out.0[i] = frames;
                }
                Ok(out)
            }
        }
        d.deserialize_map(Names)
    }
}

impl Clips {
    fn resolve(&self, action: &'static str) -> &'static str {
        let mut key = action;
        while self.frames(key).is_empty() {
            key = match key {
                "boost" => "chase",
                "chase" => "run",
                "run" => "walk",
                "portal" => "click",
                _ => return "",
            };
        }
        key
    }
    fn frames(&self, name: &str) -> &[Frame] {
        track_index(name).map_or(&[], |i| &self.0[i][..])
    }
}

fn one() -> f32 {
    1.
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u8,
    #[serde(default = "one")]
    body: f32,
    #[serde(default = "one")]
    legs: f32,
    #[serde(default = "one")]
    tail: f32,
    #[serde(default)]
    clips: Clips,
}

// A periodic cubic Hermite spline. Harmonic tangents preserve limits at
// extrema while carrying angular velocity through intermediate keys.
fn sample(keys: &[Frame], cycle: f64) -> Joints {
    let n = keys.len();
    if n == 0 {
        return Joints::default();
    }
    if n == 1 {
        return keys[0].0;
    }
    let phase = cycle.rem_euclid(1.) * n as f64;
    let i = phase as usize;
    let t = phase.fract() as f32;
    let [a, b, c, d] = [n - 1, 0, 1, 2].map(|offset| keys[(i + offset) % n].0);
    let slope = |x: f32, y: f32| {
        if x * y <= 0. {
            0.
        } else {
            2. * x * y / (x + y)
        }
    };
    let interpolate = |a: f32, b: f32, c: f32, d: f32| {
        let k = t * (1. - t);
        b + (c - b) * t * t * (3. - 2. * t)
            + k * ((1. - t) * slope(b - a, c - b) - t * slope(c - b, d - c))
    };
    Joints {
        head: interpolate(a.head, b.head, c.head, d.head),
        spine: interpolate(a.spine, b.spine, c.spine, d.spine),
        front: interpolate(a.front, b.front, c.front, d.front),
        back: interpolate(a.back, b.back, c.back, d.back),
        sway: interpolate(a.sway, b.sway, c.sway, d.sway),
    }
}

pub(crate) struct Rig {
    profile: Profile,
    current: Option<&'static str>,
    last_event: i32,
    start: f64,
    last_time: f64,
    from: Joints,
    last: Joints,
}

impl Rig {
    pub fn parse(data: &str) -> Option<Self> {
        if data.len() > 32 * 1024 || !data.trim_start().starts_with('{') {
            return None;
        }
        let profile: Profile = serde_json::from_str(data).ok()?;
        if profile.version != 1
            || ![profile.body, profile.legs, profile.tail]
                .iter()
                .all(|v| (0.75..=1.25).contains(v))
        {
            return None;
        }
        Some(Self {
            profile,
            current: None,
            last_event: 0,
            start: 0.,
            last_time: 0.,
            from: Joints::default(),
            last: Joints::default(),
        })
    }

    pub fn proportions(&self) -> (f32, f32, f32) {
        (self.profile.body, self.profile.legs, self.profile.tail)
    }

    pub fn pose(&mut self, p: &Pose) -> Joints {
        let clips = &self.profile.clips;
        let action = clips.resolve(p.state);
        if p.rig_phase >= 1. {
            self.current = None;
            return sample(clips.frames(action), p.rig_phase - 1.);
        }
        let now = p.time;
        if self.current.is_none() || now < self.last_time {
            self.current = Some(action);
            self.start = 0.;
            self.from = sample(clips.frames(action), 0.);
        } else if self.current != Some(action) || (p.cue.is_some() && p.event != self.last_event) {
            self.start = now;
            self.from = self.last;
            self.current = Some(action);
        }
        let age = now - self.start;
        let phase = match action {
            // Follow the actual gate phase across frames skipped while the
            // actor is fully hidden, including a fallback click clip.
            _ if p.state == "portal" && p.gate > 0. => p.gate,
            "look" | "stretch" | "groom" | "play" | "arch" | "ball" | "lick" | "focus" => {
                p.free_phase
            }
            "walk" | "run" | "chase" | "boost" => p.step / std::f64::consts::TAU,
            "idle" => age / 2.,
            "sleep" => age / 3.,
            "click" | "roll" if p.cue == Some(action) => p.free_phase,
            "click" => age / 0.32,
            "roll" => age / 0.48,
            "dizzy" => age / 1.2,
            "portal" => age / 0.5,
            _ => age,
        };
        let target = sample(clips.frames(action), phase);
        let u = (age / 0.10).clamp(0., 1.) as f32;
        self.last = self.from.blend(target, u * u * (3. - 2. * u));
        self.last_time = now;
        self.last_event = p.event;
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_schema_accepts_optional_tracks_and_rejects_broken_rigs() {
        let mut base = Rig::parse(r#"{"version":1}"#).unwrap();
        assert_eq!(base.proportions(), (1., 1., 1.));
        for name in NAMES {
            let p = Pose {
                state: name,
                ..Default::default()
            };
            assert_eq!(base.pose(&p), Joints::default());
        }
        for invalid in [
            r#"{}"#,
            r#"[1]"#,
            r#"{"version":2}"#,
            r#"{"version":1,"legs":null}"#,
            r#"{"version":1,"body":0.74}"#,
            r#"{"version":1,"tail":1.26}"#,
            r#"{"version":1,"clips":[]}"#,
            r#"{"version":1,"clips":{"idle":[]}}"#,
            r#"{"version":1,"clips":{"run":[[]]}}"#,
            r#"{"version":1,"extra":42}"#,
            r#"{"version":1,"clips":{"jump":[{}]}}"#,
            r#"{"version":1,"clips":{"walk":[{}],"walk":[{}]}}"#,
            r#"{"version":1,"clips":{"run":[{"rear":10}]}}"#,
            r#"{"version":1,"clips":{"boost":[{"back":-41}]}}"#,
            r#"{"version":1,"clips":{"drag":[{"head":31}]}}"#,
            r#"{"version":1,"clips":{"sleep":[{"front":41}]}}"#,
            r#"{"version":1,"clips":{"idle":[{"spine":21}]}}"#,
            r#"{"version":1,"clips":{"portal":[{"sway":-61}]}}"#,
        ] {
            assert!(Rig::parse(invalid).is_none(), "{invalid}");
        }
        let keys = |n| {
            format!(
                r#"{{"version":1,"clips":{{"walk":[{}]}}}}"#,
                vec!["{}"; n].join(",")
            )
        };
        assert!(Rig::parse(&keys(16)).is_some());
        assert!(Rig::parse(&keys(17)).is_none());
        assert!(Rig::parse(&(keys(1) + &" ".repeat(32768))).is_none());
    }

    #[test]
    fn missing_clips_inherit_and_switch_without_a_joint_jump() {
        let mut r =
            Rig::parse(r#"{"version":1,"clips":{"walk":[{"front":15}],"click":[{"head":20}]}}"#)
                .unwrap();
        let mut p = Pose {
            state: "boost",
            time: 2.,
            ..Default::default()
        };
        assert_eq!(r.pose(&p).front, 15.);
        p.state = "portal";
        let start = r.pose(&p);
        assert_eq!(start.front, 15.);
        assert_eq!(start.head, 0.);
        p.time += 0.05;
        let mid = r.pose(&p);
        assert!((mid.front - 7.5).abs() < 0.01 && (mid.head - 10.).abs() < 0.01);
        p.time += 0.1;
        assert_eq!(r.pose(&p).head, 20.);
        p.state = "sleep";
        r.pose(&p);
        p.time += 0.15;
        assert_eq!(r.pose(&p), Joints::default());
    }

    #[test]
    fn cat_tracks_follow_leisure_phase_and_keep_portable_indices_stable() {
        assert_eq!(NAMES.len(), 15);
        assert_eq!(TRACK_COUNT, 19);
        for (i, name) in ["arch", "ball", "lick", "focus"].iter().enumerate() {
            let data =
                format!(r#"{{"version":1,"clips":{{"{name}":[{{"head":-4}},{{"head":12}}]}}}}"#);
            let mut rig = Rig::parse(&data).unwrap();
            let mut p = Pose {
                time: 3.0,
                ..Default::default()
            };
            leisure::perform(&mut p, leisure::DURATIONS.len() + i, 0.5, false);
            assert_eq!(p.state, *name);
            assert_eq!(track_index(name), Some(NAMES.len() + i));
            assert_eq!(rig.pose(&p).head, 12.);
            p.time += 0.15;
            p.free_phase = 0.25;
            assert_eq!(rig.pose(&p).head, 4.);
            p.rig_phase = 1.;
            assert_eq!(rig.pose(&p).head, -4.);
            p.rig_phase = 1.5;
            assert_eq!(rig.pose(&p).head, 12.);
            p.state = "idle";
            assert_eq!(rig.pose(&p), Joints::default());
        }
        assert!(Rig::parse(r#"{"version":1,"clips":{"ball":[{}],"ball":[{}]}}"#).is_none());
        assert!(Rig::parse(r#"{"version":1,"clips":{"lick":[{"head":-31}]}}"#).is_none());
    }

    #[test]
    fn sample_carries_velocity_across_the_seam_and_stays_within_limits() {
        let template = Rig::parse(include_str!("../../examples/ink-cat.rig.json")).unwrap();
        for name in NAMES {
            let keys = template.profile.clips.frames(name);
            assert!(!keys.is_empty());
            assert_eq!(sample(keys, 0.), sample(keys, 1.));
            for i in 0..240 {
                assert!(sample(keys, i as f64 / 240.).valid());
            }
        }
        let keys = [-8., 5., 3., -24.].map(|sway| {
            Frame(Joints {
                sway,
                ..Default::default()
            })
        });
        let at = |t| sample(&keys, t).sway;
        let left = at(1.) - at(0.9999);
        let right = at(0.0001) - at(0.);
        assert!(left > 0. && right > 0. && (left - right).abs() < 0.0001);
    }
}
