//! Constraints in pet space. Each target is blended by the shared action
//! clock, so a clip can be interrupted without resetting an individual limb.
use super::{Pose, TILT, V, Y};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub(super) fn ease(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

pub(super) fn gaze(p: &Pose, nap: f32) -> V {
    let c = p.cat;
    let face = p.face as f32;
    let angle = face + 0.43 * face.cos();
    let amount = c.arch.max(c.lick).max(p.wash).max(c.ball).max(nap);
    if amount == 0. {
        return V::heading(angle);
    }
    // Ease the head towards the camera via the shortest arc. Keep the
    // chin directed into the chest during the inward grooming stroke.
    // Select the arc to the camera before adding the animated offset.
    // Otherwise a bouncing toy can flip the chosen arc every half-cycle.
    let camera_turn = (FRAC_PI_2 - angle + PI).rem_euclid(TAU) - PI;
    let turn = camera_turn + 0.48 * nap + 0.62 * c.lick
        - 0.18 * p.wash
        - 0.025 * c.ball_x * c.ball
        - 0.34 * face.cos() * c.arch;
    V::heading(angle + turn * amount)
}

/// The ball is painted in screen coordinates. Choose depth in front of the
/// chest, then unproject the contact point to the same height as the toy.
pub(super) fn bat(p: &Pose, foot: V, side: f32) -> V {
    let c = p.cat;
    let x = c.ball_x;
    let weight = ease(0.5 + side * x * 0.11);
    let z = 14. + 2.5 * c.bat;
    let y = (crate::model::CatPose::BALL_Y - z * TILT.1) / TILT.0;
    let waiting = V(side * 9., y - 2., z - 1.);
    let contact = V(x - side * 5.7, y, z);
    let paw = waiting.mix(contact, c.bat) - Y * (9. * (1. - c.bat) * c.bat);
    foot.mix(paw, c.ball * weight)
}

/// Tail targets relative to the sacrum. A chase curves the tip back towards
/// the nose. At rest it settles last, wrapping around the tucked toes.
pub(super) fn tail(p: &Pose, u: f32, f: V, mut path: V, sleep: f32) -> V {
    let c = p.cat;
    if c.coil > 0. {
        let (s, cos) = (u * 2.64).sin_cos();
        let flick = (p.time as f32 * 7.4 - 4.6 * u).sin();
        // The tip passes below the chin on the near side of the orbit.
        let target = f * (14.4 * (1. - cos)) - f.right() * (14.6 * s * c.turn)
            + Y * (9.2 * u * u - 5.8 * s + 2.8 * u * flick);
        path = path.mix(target, c.coil);
    }
    if c.arch > 0. {
        let angle = 1.84 * u;
        let target = -f * (20. * angle.sin()) - Y * (18. * (1. - angle.cos()));
        path = path.mix(target, c.arch);
    }
    if sleep > 0. {
        let (s, cos) = (u * 2.25).sin_cos();
        let curl = V(18. * (1. - cos), 8. * s + 4. * u, 23. * s + 3. * u);
        let flick = (p.time as f32 * 1.9 - 1.2 * u).sin();
        path = path.mix(curl + Y * (0.57 * u.powi(4) * flick), sleep);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_wrists_meet_the_ball_at_the_same_projected_height() {
        for side in [-1., 1.] {
            let mut p = Pose::default();
            p.cat.ball = 1.;
            p.cat.bat = 1.;
            p.cat.ball_x = side * 18.;
            let anchor = V(0., 20.5, 0.);
            let V(x, y, z) = bat(&p, anchor, side);
            assert!((x + 5.7 * side - p.cat.ball_x).abs() < 0.001);
            assert!((y * TILT.0 + z * TILT.1 - crate::model::CatPose::BALL_Y).abs() < 0.001);
            assert_eq!(bat(&p, anchor, -side).1, anchor.1);
        }
    }
}
