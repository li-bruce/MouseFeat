//! A pinned animal has no steering target. Its animation clock still drives
//! breathing, eyelids, sleep, the idle scheduler and any authored clip.
use super::{chase, Input, Motion, Pose, Scene};
use std::f64::consts::PI;

const SETTLE: f64 = 0.26;

fn ease(t: f64) -> f64 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

impl Scene {
    pub(super) fn parked_pose(&mut self, input: Input, dt: f64) -> Pose {
        let a = &mut self.play;
        let opt = a.tuned.as_ref().unwrap_or(&self.opt);
        let f = *self.pinned_input.get_or_insert(Input {
            down: false,
            clicks: 0,
            wheel: 0,
            ..input
        });
        let anchor = *a.fixed.get_or_insert_with(|| {
            // Discard all velocity, predicted passes and pending gestures.
            // Only a startup in free mode needs a first location.
            self.motion = Motion::new();
            a.last.unwrap_or_else(|| {
                self.motion.advance(
                    f.x as f64,
                    f.y as f64,
                    f.bounds,
                    dt,
                    f.dpi * opt.size as f32 / 100.,
                    opt,
                    0,
                    0,
                    false,
                    false,
                )
            })
        });

        let mut p = a.last.unwrap_or(anchor);
        if p.time < anchor.time + SETTLE {
            p = settle(anchor, p.time - anchor.time + dt.clamp(0., 1. / 24.));
        } else {
            p.time += dt.max(0.);
        }
        let wait = if anchor.nap > 0. {
            0.
        } else {
            opt.sleep as f64
        };
        p.nap = anchor.nap + (1. - anchor.nap) * ease((p.time - anchor.time - wait) / 1.1);
        p.blink = p.nap.max(1. - (p.time % 4.71 - 2.16).abs() / 0.095);
        p.state = chase::state(&p, false);
        a.last = Some(p);
        p
    }
}

fn settle(anchor: Pose, age: f64) -> Pose {
    let mut p = anchor;
    p.time += age;
    let u = (age / SETTLE).min(1.);
    let k = 1. - ease(u);
    // Integrate a decelerating final stride instead of starting a
    // second pursuit and copying over its position every frame.
    let align = |angle: f64| {
        let d = angle - anchor.face;
        d.sin().atan2(d.cos()).clamp(-0.72, 0.72) * anchor.run
    };
    p.spine -= align(anchor.spine) * (1. - k);
    p.tail -= align(anchor.tail) * (1. - k).powi(2);
    p.step += 2.4 * anchor.run * u * (2. - u);
    p.run *= k;
    p.speed *= k;
    p.bank *= k;
    p.tail_load *= k as f32;
    p.tail_sway *= k as f32;
    p.lift *= k;
    p.squash = anchor.squash * k + anchor.run * 0.18 * (u * PI).sin().powi(2);
    p.lean *= k;
    p.hit *= k;
    p.grip *= k;
    p.tuck *= k;
    p.dizzy *= k;
    p.roll = anchor.roll.sin().atan2(anchor.roll.cos()) * k;
    p.wash *= k as f32;
    p.stretch *= k as f32;
    let c = &mut p.cat;
    c.head_tilt *= k as f32;
    c.tail_sweep *= k as f32;
    c.back *= k as f32;
    c.probe *= k as f32;
    c.turn *= k as f32;
    c.coil *= k as f32;
    c.arch *= k as f32;
    c.jaw *= k as f32;
    c.lick *= k as f32;
    c.tongue *= k as f32;
    c.ball *= k as f32;
    c.bat *= k as f32;
    p.boost = 0.;
    p.portal *= k;
    p.gate *= k;
    p.cue = None;
    p.pass_age = 1.;
    p.free_phase = 0.;
    p
}
