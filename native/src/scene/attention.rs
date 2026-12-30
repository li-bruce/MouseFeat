//! A planted cat can follow a small displacement with its eyes. This layer
//! only writes render channels on the final pose, never the physical target,
//! the idle timer, the event queue or the random action clock.
use crate::model::{Attention, Pose};
use crate::motion::Motion;

type Point = (f32, f32);
const ZERO: Point = (0., 0.);

fn approach(a: Point, b: Point, amount: f32) -> Point {
    (a.0 + (b.0 - a.0) * amount, a.1 + (b.1 - a.1) * amount)
}

fn distance(a: Point, b: Point) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Keep a small disc of slack around the last accepted aim. Unlike rounding
/// to a pixel grid, hovering across a boundary cannot flip between two bins.
fn steady(old: Point, raw: Point, slack: f32) -> Point {
    let d = distance(old, raw);
    if d <= slack {
        old
    } else {
        approach(raw, old, slack / d)
    }
}

fn overlay(base: Point, delta: Point) -> Point {
    let v = (base.0 + delta.0, base.1 + delta.1);
    let length = distance(v, ZERO).max(1.);
    (v.0 / length, v.1 / length)
}

#[derive(Default)]
pub(super) struct Tracker {
    previous: Point,
    mean: Point,
    fixation: Option<Point>,
    aim: Point,
    shown: Attention,
    follow: Point,
    moving: bool,
}

impl Tracker {
    /// Independent of "busy": raising visual cadence must never count as
    /// user activity or postpone the next spontaneous action.
    pub(super) fn moving(&self) -> bool {
        self.moving
    }

    pub(super) fn apply(
        &mut self,
        p: &mut Pose,
        motion: &Motion,
        point: (f64, f64),
        dpi: f32,
        enabled: bool,
        dt: f64,
    ) {
        let dt = dt.clamp(0., 1. / 18.) as f32;
        let gain = |rate: f32| 1. - (-rate * dt).exp();
        let eligible = enabled
            && motion.settled()
            && !motion.chasing()
            && matches!(p.state, "idle" | "focus")
            && p.nap == 0.
            && p.grip < 0.01
            && p.dizzy < 0.01
            && p.lift == 0.
            && p.portal == 0.;
        if let Some((cx, cy)) = motion.quiet_target(point.0, point.1).filter(|_| eligible) {
            let radius = motion.quiet_radius() as f32;
            let offset = (
                (point.0 - cx) as f32 / radius,
                (point.1 - cy) as f32 / radius,
            );
            // The 150 ms departure band is still the same gaze target.
            // Saturate continuously at the inner edge instead of toggling.
            let len = distance(offset, ZERO).max(1.);
            let raw = (offset.0 / len, offset.1 / len);
            let slack = (1.5 * dpi / radius).clamp(0.045, 0.27);
            let sample = approach(self.previous, raw, 0.5);
            self.previous = raw;
            self.mean = approach(self.mean, sample, gain(23.));
            // Once aligned, centre the tolerance on the *measured* point.
            // Otherwise a further one-pixel nudge in the same direction
            // can still push an aim sitting on the edge of its slack.
            if self
                .fixation
                .is_some_and(|at| distance(at, self.mean) > slack)
            {
                self.fixation = None;
            }
            if self.fixation.is_none() {
                self.aim = if distance(self.mean, ZERO) < 0.5 * slack {
                    ZERO
                } else {
                    steady(self.aim, self.mean, slack)
                };
                if distance(sample, self.mean) < 0.002 {
                    self.fixation = Some(self.mean);
                }
            }
            // No springs or derivatives of raw input. Eyes acquire the
            // aim first, the skull follows, and a delayed difference bends
            // the tail tip once before relaxing to its authored idle wave.
            self.shown.eyes = approach(self.shown.eyes, self.aim, gain(24.));
            self.shown.head = approach(self.shown.head, self.shown.eyes, gain(10.));
            let dx = self.shown.head.0 - self.follow.0;
            let dy = self.shown.head.1 - self.follow.1;
            let impulse = (1.55 * dx - 0.95 * dy).clamp(-1., 1.);
            self.follow = approach(self.follow, self.shown.head, gain(4.8));
            self.shown.tip += (impulse - self.shown.tip) * gain(12.);
            self.moving = distance(self.aim, self.shown.eyes) > 0.025
                || distance(self.aim, self.shown.head) > 0.025
                || (impulse - self.shown.tip).abs() > 0.04;
        } else {
            // An authored gesture owns the face. Let the previous offset
            // dissolve without sampling any new input until the clip ends.
            let mut shown = self.shown;
            if shown != Attention::default() {
                shown = shown.mix(Attention::default(), gain(29.));
            }
            let moving = p.nap < 0.99
                && (distance(shown.eyes, ZERO) > 0.006
                    || distance(shown.head, ZERO) > 0.006
                    || shown.tip.abs() > 0.006);
            *self = Self::default();
            if !moving {
                return;
            }
            self.shown = shown;
            self.moving = true;
        }
        // When fixating, the authored pose aims forward at the mouse.
        // Keep small corrections, but an inward movement must not make
        // the cat look *away* from a target still in front of its nose.
        let correct = |base: Point, live: Point| {
            let weight = 1. - distance(base, ZERO).min(1.);
            overlay(base, (weight * live.0, weight * live.1))
        };
        p.attention.eyes = correct(p.attention.eyes, self.shown.eyes);
        p.attention.head = correct(p.attention.head, self.shown.head);
        p.attention.tip = (p.attention.tip + self.shown.tip).clamp(-1., 1.);
    }
}
