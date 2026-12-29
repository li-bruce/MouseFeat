//! Optional chase effects. They share the pet surface, including its pointer mask.
//! No extra windows, wall-clock timers or loaded effect textures.
use crate::art::raster::{line, oval};
use crate::control::ChaseEvent;
use crate::model::{Options, Pose};
use crate::motion::Motion;
use crate::scene::Input;
use tiny_skia::{PixmapMut, Transform};

pub const STATES: [&str; 11] = [
    "idle", "walk", "run", "click", "drag", "roll", "dizzy", "sleep", "chase", "boost", "portal",
];

pub fn rules(o: &Options) -> Option<(bool, u8)> {
    let boost = (1..=70).contains(&o.boost_percent);
    let n = if (3..=6).contains(&o.portal_clicks) {
        o.portal_clicks as u8
    } else {
        0
    };
    (boost || n != 0).then_some((boost, n))
}
fn smooth(t: f64) -> f64 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

#[derive(Default)]
pub struct Effects {
    sprint: Option<f64>,
    trip: Option<f64>,
    crossed: bool,
    origin: Option<Pose>,
}
impl Effects {
    pub fn busy(&self) -> bool {
        self.trip.is_some() || self.sprint.is_some()
    }
    pub fn crossing(&self) -> bool {
        self.trip.is_some()
    }
    pub fn start(&mut self, event: ChaseEvent, prev: Option<Pose>) {
        if self.crossing() {
            return;
        }
        match event {
            ChaseEvent::Boost => {
                if self.sprint.is_none() {
                    self.sprint = Some(0.);
                }
            }
            ChaseEvent::Portal => {
                self.trip = Some(0.);
                self.origin = prev;
                self.crossed = false;
                self.sprint = None;
            }
            ChaseEvent::None => {}
        }
    }
    pub fn speed(&mut self, dt: f64) -> f64 {
        if let Some(age) = self.sprint {
            let t = age + dt.clamp(0., 0.05);
            self.sprint = (t < 1.85).then_some(t);
            smooth(t / 0.23) * smooth((1.85 - t) / 0.55)
        } else {
            0.
        }
    }
    // Transfer only while the silhouette is completely inside the ring.
    // The exit uses the cursor's current monitor, without moving the cursor.
    pub fn warp(&mut self, p: &mut Pose, f: Input, o: &Options, dt: f64, motion: &mut Motion) {
        let Some(age) = self.trip else { return };
        let age = (age + dt.clamp(0., 0.045)).min(0.5);
        let u = age / 0.5;
        if u >= 0.5 && !self.crossed {
            let b = f.bounds;
            let scale = p.scale as f64;
            let pad = (36. * scale).min(0.4 * (b.right - b.left).min(b.bottom - b.top));
            let gap = 20. * scale + (o.distance.clamp(0, 80) + 15) as f64 * f.dpi as f64;
            let side = if f.x as f64 - b.left >= gap + pad {
                1.
            } else {
                -1.
            };
            let x = (f.x as f64 - side * gap).clamp(b.left + pad, b.right - pad);
            let y = (f.y as f64).clamp(b.top + pad, b.bottom - pad);
            let a = (f.y as f64 - y).atan2(f.x as f64 - x);
            let dest = Pose {
                x,
                y,
                scale: p.scale,
                face: a,
                spine: a,
                tail: a,
                step: p.step,
                time: p.time,
                pass_age: 1.,
                paw: p.paw,
                event: p.event,
                ..Default::default()
            };
            self.origin = Some(dest);
            self.crossed = true;
        }
        let now = p.time;
        *p = *self.origin.get_or_insert(*p);
        p.time = now;
        p.run *= 1. - smooth(u * 3.);
        p.speed *= 1. - smooth(u * 3.);
        p.nap = 0.;
        p.portal = smooth((u - 0.05) / 0.39) * smooth((0.95 - u) / 0.39);
        p.gate = u;
        p.boost = 0.;
        p.squash = 0.25 * (1. - p.portal) * (std::f64::consts::PI * u).sin();
        p.state = "portal";
        self.trip = (u < 1.).then_some(age);
        if self.trip.is_none() {
            self.origin = None;
            let mut dest = *p;
            dest.state = "idle";
            dest.gate = 0.;
            dest.portal = 0.;
            motion.resume_from(dest);
        }
    }
}

pub fn state(p: &Pose, chasing: bool) -> &'static str {
    if p.gate > 0. {
        "portal"
    } else if let Some(cue) = p.cue {
        cue
    } else if p.nap > 0.25 {
        "sleep"
    } else if p.grip > 0.2 {
        "drag"
    } else if p.tuck > 0.1 && p.roll.abs() > 0.001 {
        "roll"
    } else if p.dizzy > 0.1 {
        "dizzy"
    } else if p.hit > 0.05 {
        "click"
    } else if p.boost > 0.01 && (chasing || p.run > 0.1) {
        "boost"
    } else if chasing {
        "chase"
    } else if p.speed > 210. {
        "run"
    } else if p.run > 0.1 {
        "walk"
    } else {
        "idle"
    }
}

pub fn draw(s: &mut PixmapMut<'_>, p: &Pose, x: f32, y: f32) {
    let tr = Transform::from_translate(x, y).pre_scale(p.scale, p.scale);
    if p.portal > 0. || (p.gate > 0. && p.gate < 1.) {
        let u = p.gate as f32;
        let open = (smooth(p.gate / 0.22) * smooth((1. - p.gate) / 0.22)) as f32;
        if open < 0.005 {
            return;
        }
        let gold = u < 0.5;
        let outer = if gold {
            [255, 147, 44, 247]
        } else {
            [23, 164, 177, 247]
        };
        let inner = if gold {
            [255, 226, 121, 255]
        } else {
            [115, 254, 229, 255]
        };
        let t = tr.pre_scale(open, open);
        for (r, color) in [
            (34., outer),
            (31., [255, 255, 251, 255]),
            (29., inner),
            (26., [25, 39, 63, 239]),
            (18., [52, 64, 100, 230]),
            (13., [19, 33, 59, 247]),
        ] {
            oval(s, t, color, 0., 0., r * 0.83, r);
        }
        for i in 0..18 {
            let a = i as f32 * 2.39996 + u * 8.;
            let r = if i < 10 {
                44. - (i % 3) as f32 * 3.
            } else {
                5. + (i - 10) as f32 * 2.3
            };
            let (sn, cs) = a.sin_cos();
            oval(
                s,
                t,
                if i % 3 == 0 {
                    [255, 255, 248, 255]
                } else {
                    inner
                },
                cs * r * 0.83,
                sn * r,
                1.7,
                1.7,
            );
        }
    } else if p.boost > 0.03 && p.run > 0.18 {
        let t = tr.pre_rotate((p.spine as f32).to_degrees());
        let k = (p.boost * p.run) as f32;
        for (i, dy) in [-15., -6., 6., 15.].into_iter().enumerate() {
            let phase = (p.time as f32 * 4.1 + i as f32 * 0.37).fract();
            let x = -36. - phase * 32.;
            let alpha = (240. * k * (std::f32::consts::PI * phase).sin()) as u8;
            line(s, t, [249, 151, 35, alpha], 2.6, [x, dy, x - 11. * k, dy]);
            line(
                s,
                t,
                [255, 248, 192, alpha],
                1.1,
                [x, dy - 0.6, x - 10. * k, dy - 0.6],
            );
        }
    }
}
