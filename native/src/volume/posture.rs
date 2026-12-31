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
    let turn_to_viewer = if c.heitan { 0.58 } else { 0.43 };
    let angle = face + turn_to_viewer * face.cos();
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

// Unit tangents on the resting, chasing and arched curves. Only their
// blend weights change between frames. Keep these coefficients off the heap.
const LINKS: usize = 18;
const STEP: f32 = 36.6 / LINKS as f32;
struct Link {
    u: f32,
    v: f32,
    tip: f32,
    radius: f32,
    fluff: f32,
    orbit: V,
    arch: V,
    sleep: V,
}

fn links() -> &'static [Link; LINKS] {
    static CHAIN: std::sync::OnceLock<[Link; LINKS]> = std::sync::OnceLock::new();
    CHAIN.get_or_init(|| {
        std::array::from_fn(|i| {
            let u = (i + 1) as f32 / LINKS as f32;
            let v = (i as f32 + 0.5) / LINKS as f32;
            let (s, c) = (v * 2.64).sin_cos();
            let (a, b) = (v * 1.84).sin_cos();
            let (e, h) = (v * 2.20 - 0.36).sin_cos();
            Link {
                u,
                v,
                tip: ease((v - 0.55) / 0.45),
                radius: 3.12 + 2.78 * (1. - u).powi(7) - 1.17 * u * u,
                fluff: 1.30 * (1. - u.powi(5)),
                orbit: V(s, 0.5 * v - 0.42 * c, c).unit(),
                arch: V(-b, -a, 0.),
                sleep: V(e, 0.26 + 0.36 * (1. - v), h).unit(),
            }
        })
    })
}

/// Transition directions, never positions. Pass through a raised arc when
/// two opposite tangents would otherwise cancel during a change of stance.
fn steer(a: V, b: V, u: f32) -> V {
    let clearance = (-a.dot(b)).max(0.) * 2.4 * u * (1. - u);
    (a.mix(b, u) - Y * clearance).unit()
}

pub(super) fn tail(
    p: &Pose,
    run: f32,
    bank: f32,
    f: V,
    sweep: f32,
) -> impl Iterator<Item = (V, f32)> + '_ {
    let bend = crate::art::tail::Bend::new(p, run, bank);
    let c = p.cat;
    let right = f.right();
    links().iter().map(move |link| {
        let v = link.v;
        let wave = bend.wave(v);
        // The delayed twitch bends the last few links in two planes. The
        // attachment, radius and length of each segment remain unchanged.
        let tip = link.tip * p.attention.tip;
        let mut pitch = bend.elevation(v) + 0.27 * tip;
        let mut yaw = bend.heading
            + v * (sweep + bend.counter)
            + (0.22 + 0.54 * v) * wave
            + 0.28 * bend.flick * v * v
            + 0.14 * tip;
        if c.heitan {
            // Distribute the hook through the full tail instead of putting
            // nearly all the curvature into the last few vertebrae.
            let curl = v * (0.39 * v - 1.84 * (1. - v) * (1. - 1.34 * v));
            pitch += bend.hook * (curl - 0.05);
            if c.coil > 0. {
                // Keep a signed, unwrapped arc around the outside of a
                // turn. Interpolating opposite vectors can make the tail
                // flip through the back when the two tangents cancel.
                let orbit = p.spine as f32 - c.turn.signum() * (1.02 + 2.57 * v);
                yaw += (orbit - yaw) * c.coil;
                pitch +=
                    (0.63 - 0.87 * v - 0.23 * link.tip + 0.16 * bend.flick * v - pitch) * c.coil;
            }
        }
        let (sn, cs) = pitch.sin_cos();
        let mut direction = -V::heading(yaw) * cs - Y * sn;
        if c.coil > 0. && !c.heitan {
            let V(x, y, z) = link.orbit;
            let aim = f * x - right * (c.turn.signum() * z) + Y * (y + 0.24 * v * bend.flick);
            direction = steer(direction, aim.unit(), c.coil);
        }
        if c.arch > 0. {
            let V(x, y, _) = link.arch;
            direction = steer(direction, f * x + Y * y, c.arch);
        }
        if bend.wrap > 0. {
            let aim = link.sleep + Y * (0.066 * link.u.powi(3) * bend.flick);
            direction = steer(direction, aim.unit(), bend.wrap);
        }
        let soft = if c.heitan { 0.56 + 0.87 * link.tip } else { 0. };
        let radius = link.radius + link.fluff * c.arch + 0.72 * bend.wrap + soft;
        (direction * STEP, radius)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tail_keeps_its_length_during_sleep_arch_and_both_orbits() {
        check_tail(false);
    }

    #[test]
    fn heitan_tail_keeps_its_length_during_sleep_arch_and_both_orbits() {
        check_tail(true);
    }

    fn check_tail(heitan: bool) {
        let (mut kink, mut jump) = (1.0_f32, 0.0_f32);
        for heading in 0..16 {
            let yaw = heading as f32 * TAU / 16.;
            let f = V::heading(yaw);
            for action in 0..4 {
                let mut previous = None;
                for i in 0..=120 {
                    let u = i as f32 / 120.;
                    let mut p = Pose {
                        spine: yaw as f64,
                        tail: yaw as f64,
                        time: u as f64,
                        ..Default::default()
                    };
                    p.cat.heitan = heitan;
                    match action {
                        0 => p.nap = u as f64,
                        1 => p.cat.arch = u,
                        _ => {
                            p.cat.coil = u;
                            p.cat.turn = if action == 2 { u } else { -u };
                        }
                    }
                    let mut tip = V::default();
                    let mut before = None;
                    for (segment, _) in tail(&p, 0., 0., f, 0.) {
                        assert!((segment.dot(segment) - STEP * STEP).abs() < 0.0001);
                        tip = tip + segment;
                        if let Some(a) = before {
                            kink = kink.min(segment.dot(a) / (STEP * STEP));
                        }
                        before = Some(segment);
                    }
                    if let Some(a) = previous {
                        let d = tip - a;
                        jump = jump.max(d.dot(d).sqrt());
                    }
                    previous = Some(tip);
                }
            }
        }
        assert!(
            kink > 0.45 && jump < 3.,
            "worst tangent cosine {kink}, max tip delta {jump}"
        );
    }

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
