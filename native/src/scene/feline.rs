//! Cat gestures are overlays on a standing pose. They have their own clock:
//! turning never changes the follower's velocity, anchor or chase state.
use super::{arrival::Trick, Action, Input, Pose};
use std::{f64::consts::TAU, sync::OnceLock};
use tiny_skia::{FillRule, Paint, Path, PathBuilder, PixmapMut, Transform};

const CIRCLE: f64 = 1.26;
const REACH: f64 = 0.90;
fn ease(v: f64) -> f64 {
    let x = v.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

#[derive(Clone, Copy)]
enum Move {
    Circle(f64),
    Spin(f64),
    Pounce(f64, f64, i32),
    Reach(i32),
}
impl Move {
    fn length(self) -> f64 {
        match self {
            Self::Circle(_) => CIRCLE,
            Self::Spin(_) => 0.86,
            Self::Pounce(..) => 0.74,
            Self::Reach(_) => REACH,
        }
    }

    fn apply(self, p: &mut Pose, u: f64, strength: f64) {
        let envelope = strength * ease(u / 0.19) * ease((1. - u) / 0.23);
        p.roll = 0.;
        p.tuck = 0.;
        p.nap *= 1. - envelope;
        p.blink *= 1. - envelope;
        p.dizzy *= 1. - envelope;
        match self {
            Self::Circle(dir) | Self::Spin(dir) => {
                // Seen from above: the nose leads into the circle, the hips
                // follow, then the tail catches up. Always keep the feet down.
                let travel = ease(u);
                let angle = dir * TAU * travel;
                let yaw = if strength < 1. {
                    strength * angle.sin().atan2(angle.cos())
                } else {
                    angle
                };
                let bend = dir * envelope;
                let (s0, c0) = p.spine.sin_cos();
                let (s1, c1) = (p.spine + yaw).sin_cos();
                let quick = matches!(self, Self::Spin(_));
                let r = if quick { 4. } else { 10. } * p.scale as f64;
                p.x += r * (c1 - c0 + dir * 0.62 * (s1 - s0));
                p.y += r * (s1 - s0 - dir * 0.62 * (c1 - c0)) * 0.75;
                p.cat.coil = envelope as f32;
                p.cat.turn = bend as f32;
                p.face += yaw + 0.81 * bend;
                p.spine += yaw;
                p.tail += yaw - 0.54 * bend;
                // Match the closest foot phase during a handoff. Dropping
                // all three steps on the first chase frame would snap a
                // lifted foot to the floor, even while the body still turns.
                let steps = if quick { 2. } else { 3. } * travel;
                p.step += TAU * (steps - steps.round()) * strength;
                p.run = p.run.max(0.73 * envelope);
                p.speed = p.speed.max(86. * envelope);
                if strength == 1. {
                    p.state = "roll"; // stable user rig slot
                }
            }
            Self::Pounce(dx, dy, paw) => {
                // Set the hind feet, spring, catch on the forepaws and
                // transfer the weight back. Aim is frozen at take-off.
                let pulse = |a: f64, b: f64, c: f64| {
                    strength * ease((u - a) / (b - a)) * ease((c - u) / (c - b))
                };
                let coil = pulse(0., 0.16, 0.32);
                let air = pulse(0.17, 0.39, 0.60);
                let catch = pulse(0.49, 0.62, 0.80);
                let spring = pulse(0.17, 0.54, 1.);
                let reach = pulse(0.25, 0.53, 0.86);
                // Both forefeet catch the landing. The leading wrist drops
                // first. The hindquarters follow, with a delayed tail flick.
                p.cat.landing = (pulse(0.31, 0.57, 0.92)) as f32;
                p.cat.wrist = (0.64 * pulse(0.18, 0.32, 0.54)) as f32;
                p.cat.nod = (0.18 * coil - 0.10 * air + 0.24 * catch) as f32;
                p.cat.ear = (0.48 * coil + 0.20 * air) as f32;
                p.attention.tip += (0.58 * pulse(0.48, 0.70, 0.95)) as f32;
                p.x += dx * spring;
                p.y += dy * spring + p.scale as f64 * (1.5 * (coil + catch) - 7. * air);
                p.cat.back = (0.6 * coil) as f32;
                p.squash = p.squash.max(0.55 * coil + 0.42 * catch);
                p.lift = p.lift.max(0.55 * air);
                p.hit = p.hit.max(reach);
                p.paw = paw;
                p.tail += paw as f64 * (0.36 * coil - 0.48 * air + 0.22 * catch);
                if strength == 1. {
                    p.state = "play";
                }
            }
            Self::Reach(paw) => {
                // A small feint, a brief hesitation, one long extension, then
                // a quicker withdrawal. The shoulder keeps its weight aft.
                let crouch = ease(u / 0.23) * ease((1. - u) / 0.29);
                let feel = 0.34 * ease((u - 0.11) / 0.14) - 0.09 * ease((u - 0.25) / 0.08)
                    + 0.75 * ease((u - 0.33) / 0.24);
                let reach = strength * feel * ease((0.88 - u) / 0.23);
                // Load the reaching paw, then settle over the supporting
                // paw. The wrist leads on the way out and folds again on
                // release. The muzzle and tail follow different clocks.
                let beat = |a: f64, b: f64, c: f64| {
                    strength * ease((u - a) / (b - a)) * ease((c - u) / (c - b))
                };
                p.cat.support = (paw as f64
                    * (0.72 * beat(0., 0.085, 0.20)
                        - 1.42 * ease((u - 0.09) / 0.20) * ease((0.98 - u) / 0.19) * strength))
                    as f32;
                p.cat.wrist = (beat(0.11, 0.28, 0.59) + 0.78 * beat(0.64, 0.765, 0.92)) as f32;
                p.cat.ear = (0.55 * beat(0.03, 0.19, 0.37) + 0.48 * beat(0.63, 0.72, 0.94)) as f32;
                p.cat.nod = (0.11 * beat(0.05, 0.27, 0.51) + 0.15 * beat(0.48, 0.62, 0.82)) as f32;
                p.cat.head_tilt += (-0.075 * paw as f64 * beat(0.03, 0.29, 0.77)) as f32;
                p.attention.tip += (paw as f64
                    * (0.68 * beat(0.16, 0.42, 0.64) - 0.55 * beat(0.61, 0.79, 1.)))
                    as f32;
                p.cat.probe = reach as f32;
                p.cat.back = (strength * crouch) as f32;
                p.hit = reach;
                p.paw = paw;
                p.face += 0.11 * paw as f64 * envelope;
                p.cat.tail_sweep -= (0.38 * paw as f64 * envelope) as f32;
                if strength == 1. {
                    p.state = "click";
                }
            }
        }
        if strength == 1. {
            p.cue = Some(p.state);
            p.free_phase = u;
        }
    }
}

#[derive(Default)]
pub(super) struct Performance {
    current: Option<Move>,
    pending: Option<Move>,
    elapsed: f64,
    returning: f64,
    serial: i32,
    automatic: bool,
}
impl Performance {
    pub(super) fn active(&self) -> bool {
        self.current.is_some()
    }

    /// A pin stops at the visible point of the circle or paw reach. The
    /// normal follower stores its unmodified ground position behind it.
    pub(super) fn capture(&self, pose: &mut Pose) {
        if let Some(action) = self.current {
            let k = 1. - ease(self.returning / 0.23);
            action.apply(pose, self.elapsed / action.length(), k);
        }
    }

    fn start(&mut self, action: Move) {
        self.serial = self.serial.wrapping_add(1);
        self.current = Some(action);
        self.elapsed = 0.;
        self.returning = 0.;
        self.automatic = false;
    }

    pub(super) fn arrive(&mut self, trick: Trick, p: &Pose, f: Input) {
        let paw = if self.serial & 1 == 0 { 1 } else { -1 };
        let action = match trick {
            Trick::Pounce => {
                let (dx, dy) = (f.x as f64 - p.x, f.y as f64 - p.y);
                let reach = 0.18_f64.min(9. * p.scale as f64 / dx.hypot(dy).max(1.));
                Move::Pounce(dx * reach, dy * reach, paw)
            }
            Trick::Spin => Move::Spin(paw as f64),
            Trick::Probe => Move::Reach(paw),
        };
        self.start(action);
        self.automatic = true;
    }

    pub(super) fn automatic(&self) -> bool {
        self.current.is_some() && self.automatic
    }

    pub(super) fn advance(
        &mut self,
        p: &mut Pose,
        request: Option<(Action, f64)>,
        busy: bool,
        dt: f64,
    ) {
        let dt = dt.clamp(0.0001, 0.05);
        // Explicit interaction takes priority. Retract from the current
        // pose before executing the user's gesture, without queueing a
        // command across an intervening chase.
        if self.automatic() && request.is_some() && !busy {
            self.pending = request.map(|(action, sign)| self.gesture(action, sign));
            self.returning = self.returning.max(f64::EPSILON);
        }
        if busy || self.returning > 0. {
            if busy {
                self.pending = None;
            }
            // Fade along the shortest arc once, never resume a cancelled
            // circle when braking. In particular, do not bank wheel events.
            if let Some(action) = self.current {
                self.returning += dt;
                let k = 1. - ease(self.returning / 0.23);
                if k <= 0. {
                    self.current = None;
                    self.returning = 0.;
                    if let Some(next) = self.pending.take() {
                        self.start(next);
                    }
                } else {
                    action.apply(p, self.elapsed / action.length(), k);
                }
            }
            return;
        }
        if let Some((action, sign)) = request {
            let next = self.gesture(action, sign);
            if self.current.is_none() {
                self.start(next)
            } else if matches!(next, Move::Circle(_)) {
                // Coalesce a long wheel burst into at most one extra lap.
                self.pending = Some(next);
            }
        }
        let Some(action) = self.current else { return };
        self.elapsed = (self.elapsed + dt).min(action.length());
        p.event = self.serial;
        action.apply(p, self.elapsed / action.length(), 1.);
        if self.elapsed >= action.length() {
            self.current = None;
            if let Some(next) = self.pending.take() {
                self.start(next);
            }
        }
    }

    fn gesture(&self, action: Action, sign: f64) -> Move {
        if action == Action::Roll {
            Move::Circle(if sign < 0. { 1. } else { -1. })
        } else {
            Move::Reach(if self.serial & 1 == 0 { 1 } else { -1 })
        }
    }
}

/// One-shot, local gestures shared by the desktop and timeline. Never
/// translate the root or change heading. All offsets ease back to zero.
#[allow(dead_code)]
pub(crate) fn daily_pose(p: &mut Pose, id: i32, u: f64) {
    let u = u.clamp(0., 1.);
    let envelope = |enter: f64, exit: f64| ease(u / enter) * ease((1. - u) / exit);
    let wave = |cycles: f64, lag: f64| (TAU * (cycles * u - lag)).sin();
    let c = &mut p.cat;
    match id {
        26 => {
            // Dip, sample the scent twice, then let the shoulders rise.
            let bow = envelope(0.34, 0.29);
            c.nod = (bow * (0.92 + 0.08 * wave(4., 0.18))) as f32;
            c.head_tilt += (0.11 * bow * wave(1.5, 0.25)) as f32;
            p.attention.tip += (0.65 * bow * wave(1.4, 0.2)) as f32;
        }
        27 => {
            // Soft eyelids close first; the chin follows and lingers.
            p.blink = p.blink.max(envelope(0.36, 0.49));
            c.nod = (0.22 * envelope(0.55, 0.41)) as f32;
            c.head_tilt += (0.09 * envelope(0.54, 0.36)) as f32;
        }
        28 => {
            // Four alternating presses with weight transfer through the
            // shoulders. Both paws touch down at each change of support.
            let weight = envelope(0.12, 0.12);
            let side = weight * wave(2., 0.);
            let press = 0.5 - 0.5 * wave(4., 0.);
            // Lead with the wrist. It reaches the floor before retracting,
            // so the toes trace an arc instead of sliding up and down a line.
            c.knead = (
                (side * side.abs()) as f32,
                (side * side * (1. - press)) as f32,
            );
            c.head_tilt += (0.095 * side) as f32;
            c.nod = (weight * (-0.28 + 0.09 * press)) as f32;
            p.squash += weight * 0.28 * press;
            p.blink = p.blink.max(0.53 * weight);
            c.tail_sweep += (0.16 * weight * wave(1., 0.16)) as f32;
        }
        29 => {
            // One ear catches the sound before the head tilts towards it.
            let listen = envelope(0.36, 0.31);
            c.ear = (envelope(0.13, 0.38) * (0.84 + 0.16 * wave(3., 0.1))) as f32;
            c.head_tilt -= (0.32 * listen) as f32;
            c.nod = (-0.18 * listen) as f32;
            p.attention.tip += (0.72 * listen * wave(1.5, 0.21)) as f32;
        }
        30 => {
            // Compress the legs without lifting any foot or sliding the
            // pelvis. Tail tip flicks quicken as the body settles.
            let gather = envelope(0.39, 0.23);
            p.squash += 0.96 * gather;
            c.nod = (0.38 * envelope(0.27, 0.28)) as f32;
            c.tail_sweep += (0.21 * gather * wave(1.5, 0.)) as f32;
            p.attention.tip += (gather * wave(1.6 + 1.3 * u, 0.1)) as f32;
        }
        _ => {}
    }
}

pub(super) fn touch(p: &mut Pose, circle: bool, phase: f64) {
    let action = if circle {
        Move::Circle(-1.)
    } else {
        Move::Reach(if p.spine.cos() >= 0. { -1 } else { 1 })
    };
    action.apply(p, phase, 1.);
}

/// The directed pounce has a brief planted interval. A moving root during
/// compression would drag the feet even if the local targets were fixed.
#[allow(dead_code)]
pub(super) fn pounce(p: &mut Pose, u: f64) {
    let (x, y) = (p.x, p.y);
    let (dy, dx) = p.face.sin_cos();
    let scale = p.scale as f64;
    Move::Pounce(0., 0., 1).apply(p, u, 1.);
    let distance = 9. * scale * ease((u - 0.17) / 0.37) * ease((1. - u) / 0.29);
    let air = ease((u - 0.17) / 0.22) * ease((0.57 - u) / 0.18);
    p.x = x + dx * distance;
    p.y = y + dy * distance - 7. * scale * air;
    p.lift = 0.55 * air;
    p.cat.touchdown = (
        u as f32,
        (ease((u - 0.34) / 0.1) * ease((1. - u) / 0.07)) as f32,
    );
    // Let the shoulder accept weight before the back and opposite foreleg.
    p.cat.support = (0.84 * ease((u - 0.48) / 0.09) * ease((0.74 - u) / 0.17)) as f32;
}

/// Both the timeline and the desktop use the same normalized curves.
#[allow(dead_code)] // Preview DLL only.
pub(super) fn audition(p: &mut Pose, id: i32, phase: Option<f64>) {
    let action = match id {
        5 => Move::Circle(-1.),
        21 => Move::Circle(1.),
        22 => {
            let (dy, dx) = p.face.sin_cos();
            let reach = 9. * p.scale as f64;
            Move::Pounce(dx * reach, dy * reach, 1)
        }
        23 => Move::Spin(1.),
        3 | 24 => Move::Reach(if p.spine.cos() >= 0. { -1 } else { 1 }),
        _ => return,
    };
    let u =
        phase.unwrap_or_else(|| ((p.time % (action.length() + 0.38)) / action.length()).min(1.));
    action.apply(p, u, 1.);
}

/// Apply only to the render copy. The unmodified grip still drives hit
/// protection and input handling. A dragged toy is chased on foot, not
/// carried by all four paws. As the stride settles, reach with one paw.
pub(super) fn follow_drag(p: &mut Pose, chasing: bool) {
    if p.grip <= 0. || p.cue == Some("drag") || p.rig_phase >= 1. {
        return;
    }
    let planted = (1. - ease((p.speed - 12.) / 76.)) * (1. - ease(p.run / 0.8));
    let reach = p.grip * planted * (1. - p.nap) * (1. - p.lift);
    p.grip = 0.;
    if p.state == "drag" && planted < 0.5 {
        p.state = crate::chase::state(p, chasing);
    }
    p.hit = p.hit.max(0.73 * reach);
    p.cat.probe = p.cat.probe.max(0.66 * reach as f32);
    p.cat.back = p.cat.back.max(0.42 * reach as f32);
}

// Four immutable paths, transformed in place by the rasterizer. The ball
// belongs to the actor layer so the normal pointer safety mask still applies.
pub(super) fn draw_ball(s: &mut PixmapMut<'_>, p: &Pose, x: f32, y: f32) {
    static PATHS: OnceLock<[Path; 4]> = OnceLock::new();
    let paths = PATHS.get_or_init(|| {
        let mut stripe = PathBuilder::new();
        stripe.move_to(-2.5, -4.2);
        stripe.cubic_to(1.7, -2., 1.7, 2., -2.5, 4.2);
        stripe.cubic_to(4., 3.6, 4., -3.6, -2.5, -4.2);
        stripe.close();
        [
            PathBuilder::from_circle(0., 0., 5.2).unwrap(),
            PathBuilder::from_circle(-0.3, -0.48, 4.55).unwrap(),
            stripe.finish().unwrap(),
            PathBuilder::from_circle(-2., -2., 1.3).unwrap(),
        ]
    });
    let a = p.cat.ball.clamp(0., 1.);
    let scale = (0.72 + 0.28 * a) * p.scale;
    let (cx, cy) = (
        x + p.cat.ball_x * p.scale,
        y + crate::model::CatPose::BALL_Y * p.scale,
    );
    let colors = [
        (156, 63, 40),
        (255, 148, 49),
        (255, 224, 127),
        (255, 250, 222),
    ];
    let mut paint = Paint::default();
    for (i, (r, g, b)) in colors.into_iter().enumerate() {
        let angle = if i == 2 { p.cat.ball_x / 5. } else { 0. };
        let (sin, cos) = angle.sin_cos();
        let transform =
            Transform::from_row(scale * cos, scale * sin, -scale * sin, scale * cos, cx, cy);
        paint.set_color_rgba8(r, g, b, (255. * a) as u8);
        s.fill_path(&paths[i], &paint, FillRule::Winding, transform, None);
    }
}
