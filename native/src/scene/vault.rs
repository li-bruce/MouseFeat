//! A reading leap adds height to an existing ground path. Both the walk
//! into the margin and the live pursuit on departure keep their own timing
//! and steering. No second readback, timer, path buffer or velocity impulse.
use super::{reading, Input, Pose};

fn smooth(v: f64) -> f64 {
    let x = v.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

// A short compression on either side of the ballistic part of the arc.
// Round the ends to leave and meet the ground with zero vertical speed.
fn altitude(progress: f64) -> f64 {
    let t = ((progress - 0.04) / 0.89).clamp(0., 1.);
    let arch = 4. * t * (1. - t);
    arch * arch * (1.4 - 0.4 * arch)
}

pub(super) struct Leap {
    start: (f64, f64),
    axis: (f64, f64),
    span: f64,
    height: f64,
    phase: f64,
    age: f64,
    stalled: f64,
    landing: Option<f64>,
    paragraph: reading::Block,
    fade: f64,
}

impl Leap {
    pub(super) fn approach(f: Input, p: &Pose, to: reading::Advice) -> Option<Self> {
        if to.alpha < 1. {
            return None;
        }
        Self::plan(f, p, to.block?, to.x, to.y)
    }

    /// The cursor has left the paragraph on the opposite side. Land just
    /// beyond the last line, leaving the normal pursuit to cover the rest.
    pub(super) fn depart(f: Input, p: &Pose, to: reading::Advice) -> Option<Self> {
        let b = to.block?;
        if to.alpha < 1. {
            return None;
        }
        let (dx, dy) = (f.x as f64 - p.x, f.y as f64 - p.y);
        let (_, exit) = b.crossing(p.x, p.y, dx, dy)?;
        let fraction = exit + 38. * p.scale as f64 / dx.hypot(dy);
        if fraction >= 1. {
            return None;
        }
        Self::plan(f, p, b, p.x + fraction * dx, p.y + fraction * dy)
    }

    fn plan(f: Input, p: &Pose, block: reading::Block, x: f64, y: f64) -> Option<Self> {
        let s = p.scale.max(0.1) as f64;
        let (dx, dy) = (x - p.x, y - p.y);
        let length = dx.hypot(dy);
        let (enter, exit) = block.crossing(p.x, p.y, dx, dy)?;
        // Do not jump at a single edge, in a short field or over the top
        // of a monitor. Leave space for a tail and a safe landing on screen.
        let headroom = p.y.min(y) - f.bounds.top - 44. * s;
        if !(84. ..=440.).contains(&(length / s))
            || length * (exit - enter) < 26. * s
            || headroom < 34. * s
            || block.contains(x as i32, y as i32, 21. * s)
            || !(f.bounds.left + 24. * s..=f.bounds.right - 24. * s).contains(&x)
            || y > f.bounds.bottom - 24. * s
        {
            return None;
        }
        let clearance = 0.5 * (p.y + y) - block.top + 27. * s;
        let height = (0.34 * length + 25. * s)
            .max(clearance)
            .min(134. * s)
            .min(headroom);
        if height < clearance {
            return None;
        }

        // A high arc can intersect a pointer above a perfectly clear walk.
        // Reject this path once, retaining the existing detour and mask.
        let keep = 20. * s + 15. * f.dpi as f64;
        for i in 0..=32 {
            let t = i as f64 / 32.;
            let u = p.x + dx * t - f.x as f64;
            let v = p.y + dy * t - altitude(t) * height - f.y as f64;
            if u * u + v * v < keep * keep {
                return None;
            }
        }
        Some(Self {
            start: (p.x, p.y),
            axis: (dx / length, dy / length),
            span: length,
            height,
            phase: 0.,
            age: 0.,
            stalled: 0.,
            landing: None,
            paragraph: block,
            fade: 0.,
        })
    }

    pub(super) fn seconds(&self, s: f64) -> f64 {
        // Limit peak travel, including the vertical part of a short jump.
        0.32 + (1.5 * self.span + 1.9 * self.height) / (435. * s)
    }

    pub(super) fn interrupt(&mut self) {
        self.landing.get_or_insert(0.);
    }

    pub(super) fn opacity(&self) -> f64 {
        1. - self.fade
    }

    /// Return true for the last frame. Never fold the visual offset into
    /// the pursuit state. On a reversal lower the paws at the current XY.
    pub(super) fn draw(&mut self, p: &mut Pose, f: Input, dt: f64) -> bool {
        let (dx, dy) = (p.x - self.start.0, p.y - self.start.1);
        let (ax, ay) = self.axis;
        let along = (dx * ax + dy * ay) / self.span;
        let s = p.scale.max(0.1) as f64;
        let dt = dt.clamp(0., 1. / 24.);
        self.age += dt;
        // A live departure can stop before the planned landing because the
        // cursor moved or the follow distance exceeds our clearance. Once
        // airborne, bring the paws down without waiting for the span timeout.
        let launched = self.phase > 0.04 || self.age > 0.34;
        self.stalled = if launched && (along - self.phase) * self.span < 12. * s * dt {
            self.stalled + dt
        } else {
            0.
        };
        if along + 0.01 < self.phase
            || (dx * ay - dy * ax).abs() > 28. * s
            || self.stalled >= 0.08
            || self.age > 1.1 + self.span / (155. * s)
        {
            self.interrupt();
        }
        let strength = if let Some(landing) = &mut self.landing {
            *landing += dt;
            1. - smooth(*landing / (0.16 + 0.0026 * self.height / s))
        } else {
            self.phase = self.phase.max(along).min(1.);
            1.
        };
        let t = self.phase;
        let lift = strength * altitude(t);
        let crouch = smooth(t / 0.045) * smooth((0.14 - t) / 0.095);
        let touch = smooth((t - 0.82) / 0.11) * smooth((1. - t) / 0.07);
        let tilt = ax * (2. * t - 1.) * lift;
        let room = (p.y - f.bounds.top - 36. * s).max(0.);
        p.y -= (self.height * lift).min(room);
        p.lift = p.lift.max(lift);
        let b = self.paragraph;
        let overlap = (p.x - b.left)
            .min(b.right - p.x)
            .min(p.y - b.top)
            .min(b.bottom - p.y);
        let near = smooth((overlap / s + 29.) / 40.);
        let goal = 0.66 * near * smooth(t / 0.075) * smooth((1. - t) / 0.14) * strength;
        self.fade += (goal - self.fade) * (1. - (-26. * dt).exp());
        self.fade = self.fade.min(0.66 * strength * smooth((1. - t) / 0.09));
        p.squash = p.squash.max((0.58 * crouch + 0.66 * touch) * strength);
        p.lean = (p.lean + tilt).clamp(-1., 1.);
        p.tail -= 0.46 * tilt;
        t >= 1. - 1e-8 || strength <= 0.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{Bounds, Options},
        scene::{Appearance, Rest, Scene, CAT},
    };

    fn example() -> (Input, Pose, reading::Advice) {
        let f = Input {
            x: 466,
            y: 286,
            dpi: 1.,
            bounds: Bounds {
                left: 0.,
                top: 0.,
                right: 1280.,
                bottom: 768.,
            },
            ..Default::default()
        };
        let p = Pose {
            x: 421.,
            y: 292.,
            scale: 1.,
            ..Default::default()
        };
        let advice = reading::Advice {
            x: 269.,
            y: 231.,
            alpha: 1.,
            face: 0.18,
            block: Some(reading::Block {
                left: 305.,
                top: 228.,
                right: 545.,
                bottom: 365.,
                ink: true,
            }),
        };
        (f, p, advice)
    }

    #[test]
    fn vault_to_margin_samples_once_and_lands_at_the_same_corner_at_every_rate() {
        for hz in [30, 60, 120, 144, 240, 360] {
            let (f, from, to) = example();
            let (mut calls, mut height, mut low, mut landing) = (0, 0_f64, 1_f64, 0_f64);
            let dt = 1. / hz as f64;
            let mut rest = Rest::default();
            let mut prev = from;
            for _ in 0..hz * 4 {
                let mut p = from;
                assert!(!rest.apply(f, &mut p, dt, true, false, 9., |_, _, _| {
                    calls += 1;
                    Some(to)
                }));
                rest.draw_leap(&mut p, f, dt);
                assert!((p.x - prev.x).hypot(p.y - prev.y) < 570. * dt);
                assert!((p.x - f.x as f64).hypot(p.y - f.y as f64) > 35.);
                if p.lift > 0.96 {
                    assert!(p.y < to.block.unwrap().top - 20.);
                }
                height = height.max(p.lift);
                low = low.min(rest.opacity());
                if height > 0.95 {
                    landing = landing.max(p.squash);
                }
                prev = p;
            }
            assert_eq!(calls, 1);
            assert!(height > 0.99 && low < 0.53 && landing > 0.53);
            assert_eq!(
                (prev.x, prev.y, prev.lift, rest.opacity()),
                (to.x, to.y, 0., 1.)
            );
            assert!(!rest.animating());
        }
    }

    #[test]
    fn no_launch_for_placeholder_caret_low_ceiling_short_moves_or_cursor_conflict() {
        let (f, p, to) = example();
        let b = to.block.unwrap();
        assert!(Leap::approach(f, &p, to).is_some());
        let mut typing = Rest::default();
        typing.caret(Some((f.x, f.y)));
        let mut pose = p;
        typing.apply(f, &mut pose, 0.06, true, false, 9., |_, _, caret| {
            assert!(caret);
            Some(to)
        });
        assert!(typing.target.is_some() && typing.leap.is_none());
        assert!(Leap::approach(
            f,
            &p,
            reading::Advice {
                block: Some(reading::Block { ink: false, ..b }),
                ..to
            }
        )
        .is_none());
        assert!(Leap::approach(
            Input {
                bounds: Bounds {
                    top: 180.,
                    ..f.bounds
                },
                ..f
            },
            &p,
            to
        )
        .is_none());
        assert!(Leap::approach(
            f,
            &Pose {
                x: 318.,
                y: 235.,
                ..p
            },
            to
        )
        .is_none());
        assert!(Leap::approach(
            Input {
                x: 345,
                y: 180,
                ..f
            },
            &p,
            to
        )
        .is_none());
        assert!(Leap::approach(f, &p, reading::Advice { alpha: 0.22, ..to }).is_none());
        assert!(b.crossing(269., 231., -210., 20.).is_none());
    }

    #[test]
    fn a_follow_target_that_stops_short_does_not_leave_the_cat_suspended() {
        for hz in [30, 60, 120, 144, 240, 360] {
            let (f, start, to) = example();
            let mut jump = Leap::approach(f, &start, to).unwrap();
            let mut lowest = f64::INFINITY;
            let mut done = false;
            let mut previous = start;
            let dt = 1. / hz as f64;
            for i in 1..=hz {
                // A departure uses live follow positions. A changed cursor
                // or large safety gap can stop the path short of the far edge.
                let phase = (i as f64 * dt).min(0.5);
                let mut p = Pose {
                    x: start.x + phase * (to.x - start.x),
                    y: start.y + phase * (to.y - start.y),
                    ..start
                };
                done = jump.draw(&mut p, f, dt);
                assert!((p.y - previous.y).abs() <= 570. * dt);
                previous = p;
                if phase >= 0.5 {
                    assert!(p.lift <= lowest + 1e-6);
                    lowest = p.lift;
                }
                if done {
                    assert_eq!((p.lift, p.squash), (0., 0.));
                    break;
                }
            }
            assert!(done, "{hz} Hz, hanging at lift {lowest}");
        }
    }

    #[test]
    fn leaving_across_text_uses_the_live_follower_even_during_a_reversal() {
        for reverse in [false, true] {
            let (mut f, from, to) = example();
            let mut scene = Scene::new(
                Options::default(),
                Appearance::from_pet(CAT, "墨团").unwrap(),
            );
            scene.play.reading = true;
            let rest = &mut scene.play.rest;
            rest.origin = from;
            rest.last = Pose {
                x: to.x,
                y: to.y,
                face: to.face,
                ..from
            };
            rest.anchor = Some((f.x, f.y));
            rest.target = Some(to);
            rest.checked = true;
            rest.cooldown = 10.; // No screen read, even after reaching the new cursor.
            let mut previous = rest.last;
            f.x = 845;
            f.y = 309;
            let mut high = 0_f64;
            let mut reversed = false;
            for n in 0..225 {
                if !reverse {
                    f.x = (555 + n * 10).min(845);
                }
                let p = scene.pose(f, 1. / 120.);
                high = high.max(p.lift);
                assert!(
                    (p.x - previous.x).hypot(p.y - previous.y) < 7.5,
                    "jump at ({},{})",
                    p.x,
                    p.y
                );
                if !reversed && reverse && p.lift > 0.94 {
                    reversed = true;
                    f.x = 120;
                }
                previous = p;
            }
            assert!(high > 0.94);
            assert!(scene.play.rest.leap.is_none());
            assert!(if reverse {
                previous.x < 400.
            } else {
                previous.x > 660.
            });
        }
    }
}
