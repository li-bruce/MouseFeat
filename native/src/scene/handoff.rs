//! Keep workshop poses continuous across action selection and pointer takeover.
//! Decay a fixed offset to avoid angle discontinuities at the ±π boundary.
use crate::model::Pose;
use std::f64::consts::TAU;

#[derive(Default)]
pub(super) struct Handoff {
    pub(super) last: Option<Pose>,
    offset: Pose,
    elapsed: f64,
}
impl Handoff {
    pub(super) fn apply(&mut self, p: &mut Pose, changed: bool, dt: f64) {
        const SPAN: f64 = 0.18;
        if let Some(prev) = self.last {
            if changed {
                let wrap = |d: f64| d - (d / TAU).round() * TAU;
                self.offset = Pose {
                    x: prev.x - p.x,
                    y: prev.y - p.y,
                    scale: prev.scale - p.scale,
                    face: wrap(prev.face - p.face),
                    spine: wrap(prev.spine - p.spine),
                    tail: wrap(prev.tail - p.tail),
                    step: wrap(prev.step - p.step),
                    run: prev.run - p.run,
                    bank: prev.bank - p.bank,
                    nap: prev.nap - p.nap,
                    blink: prev.blink - p.blink,
                    speed: prev.speed - p.speed,
                    roll: wrap(prev.roll - p.roll),
                    // Preserve local gesture channels separately. A lifted
                    // wrist should lower even when the new action is idle.
                    ..prev
                };
                self.elapsed = 0.;
            }
            if self.elapsed < SPAN {
                self.elapsed += dt.min(1. / 30.);
                let u = (self.elapsed / SPAN).min(1.);
                let k = 1. - u * u * (3. - 2. * u);
                let d = &self.offset;
                p.x += k * d.x;
                p.y += k * d.y;
                p.scale += k as f32 * d.scale;
                p.face += k * d.face;
                p.spine += k * d.spine;
                p.tail += k * d.tail;
                p.step += k * d.step;
                p.run = (p.run + k * d.run).clamp(0., 1.);
                p.bank = (p.bank + k * d.bank).clamp(-1., 1.);
                p.speed = (p.speed + k * d.speed).max(0.);
                p.nap = (p.nap + k * d.nap).clamp(0., 1.);
                p.blink = (p.blink + k * d.blink).clamp(0., 1.);
                p.roll += k * d.roll;
                let f = k as f32;
                p.attention = p.attention.mix(d.attention, f);
                macro_rules! mix {
                    ($amount:expr,$($channel:ident),+) => {
                        $(p.$channel += $amount*(d.$channel-p.$channel);)+
                    };
                }
                mix!(k, hit, grip, dizzy, tuck, squash, lift, lean);
                mix!(f, wash, stretch, tail_load, tail_sway);
                if d.hit > 0. && k > 0.5 {
                    p.paw = d.paw;
                }
                let c = &mut p.cat;
                if d.cat.ball > 0. && c.ball == 0. {
                    c.ball_x = d.cat.ball_x;
                }
                macro_rules! gesture {
                    ($($channel:ident),+) => {
                        $(c.$channel += f*(d.cat.$channel-c.$channel);)+
                    };
                }
                gesture!(
                    head_tilt, tail_sweep, coil, turn, probe, back, arch, jaw, lick, tongue, ball,
                    bat
                );
            }
        } else {
            // Initial playback has no prior pose to fade out.
            self.elapsed = SPAN;
        }
        self.last = Some(*p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn initial_playback_keeps_authored_gesture() {
        let mut h = Handoff::default();
        h.apply(&mut Pose::default(), false, 0.);
        let mut next = Pose {
            hit: 0.7,
            ..Default::default()
        };
        h.apply(&mut next, false, 0.01);
        assert_eq!(next.hit, 0.7);
    }
    #[test]
    fn change_action_mid_gesture_without_a_pose_or_angle_jump() {
        for rate in [30, 60, 120, 144, 240, 360] {
            let mut h = Handoff::default();
            let mut p = Pose {
                face: 3.12,
                hit: 1.,
                paw: -1,
                scale: 2.,
                ..Default::default()
            };
            p.cat.probe = 1.;
            p.cat.ball = 1.;
            p.cat.ball_x = -17.;
            h.apply(&mut p, false, 1. / rate as f64);
            let mut last = 1.;
            for i in 0..rate / 3 {
                let mut next = Pose {
                    face: -3.12,
                    scale: 4.,
                    ..Default::default()
                };
                h.apply(&mut next, i == 0, 1. / rate as f64);
                assert!(next.hit <= last && last - next.hit < 0.29);
                assert!((next.hit - next.cat.probe as f64).abs() < 0.00001);
                if next.cat.ball > 0. {
                    assert_eq!(next.cat.ball_x, -17.);
                }
                assert!(next.face.cos() < -0.99);
                last = next.hit;
            }
            assert_eq!(last, 0.);
        }
    }
}
