//! Motion in physical screen coordinates. Keep the equations in sync with the Studio preview.
use crate::model::{Bounds, Options, Pose};
use std::f64::consts::{PI, TAU};

const PASS_DURATION: f64 = 0.225;
const ROLL_DURATION: f64 = 0.47;

#[inline]
fn mix(a: f64, b: f64, rate: f64, dt: f64) -> f64 {
    b + (a - b) * (-rate * dt).exp()
}

#[inline]
fn ease(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
fn length(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

// A faster cat lengthens its stride before increasing cadence. The curve
// approaches 3.5 cycles/s without a hard change from walking to running.
#[inline]
fn cadence(speed: f64) -> f64 {
    3.5 * speed / length(speed, 175.0) * ease((speed - 5.0) / 16.0)
}

// The signed shortest arc. Like Math.IEEERemainder, keep the sign of an exact half-turn.
#[inline]
fn wrap(angle: f64) -> f64 {
    angle - (angle / TAU).round_ties_even() * TAU
}

#[inline]
fn turn(a: f64, b: f64, rate: f64, dt: f64) -> f64 {
    wrap(a + mix(0.0, wrap(b - a), rate, dt))
}

/// Velocity lives in physical pixels / second. A flick can leave the pet far
/// behind the pointer: cap acceleration and speed, never the separation.
#[derive(Default)]
struct Pursuit {
    active: bool,
    vx: f64,
    vy: f64,
    age: f64,
    prepare: f64,
    brake_age: Option<f64>,
}

impl Pursuit {
    fn start(&mut self, scale: f64) {
        self.active = true;
        self.age = 0.;
        self.prepare = 1. - ease(length(self.vx, self.vy) / (480. * scale));
        self.brake_age = None;
    }

    fn advance(
        &mut self,
        p: &mut Pose,
        goal: (f64, f64),
        travel: (f64, f64),
        response: f64,
        dt: f64,
    ) {
        let scale = p.scale as f64;
        let acceleration = (16_000. + 14_000. * response) * scale;
        let rate = 34. + 14. * response;
        // Advance along the sampled cursor segment. Bounded substeps give a
        // similar braking distance on a 30 Hz monitor and on a 240 Hz one.
        let steps = (dt * 240.).ceil() as u32;
        let h = dt / steps as f64;
        let gain = 1. - (-rate * h).exp();
        for i in 0..steps {
            let remaining = 1. - (i as f64 + 0.5) / steps as f64;
            let dx = goal.0 - travel.0 * remaining - p.x;
            let dy = goal.1 - travel.1 * remaining - p.y;
            let distance = length(dx, dy).max(0.001);
            self.age += h;
            // Crouch for a few frames only when launching from rest. A pet
            // already running keeps its momentum when the target changes.
            let drive = 1. - self.prepare * (1. - ease((self.age - 0.032) / 0.058));
            let top = (1550. + 1150. * response) * scale + distance.min(1800. * scale);
            let speed = top
                .min((acceleration * distance).sqrt())
                .min(distance * (14. + 7. * response));
            let factor = drive * speed / distance;
            let ax = dx * factor - self.vx;
            let ay = dy * factor - self.vy;
            let amount = gain.min(acceleration * h / length(ax, ay).max(0.001));
            p.x += (self.vx + ax * amount * 0.5) * h;
            p.y += (self.vy + ay * amount * 0.5) * h;
            let old_speed = length(self.vx, self.vy);
            self.vx += ax * amount;
            self.vy += ay * amount;
            if let Some(age) = &mut self.brake_age {
                *age += h;
            }
            // Don't add a second landing bounce when leaving a short dodge.
            if self.age > 0.14
                && old_speed >= 185. * scale
                && length(self.vx, self.vy) < 185. * scale
                && distance < 20. * scale
            {
                self.brake_age = Some(0.);
            }
        }
        let crouch =
            self.prepare * ease(self.age / 0.044) * (1. - ease((self.age - 0.044) / 0.068));
        let landing = self.brake_age.map_or(0., |age| {
            ease(age / 0.045) * (1. - ease((age - 0.045) / 0.095))
        });
        p.squash = 0.70 * crouch + 0.43 * landing;
        p.tuck = p.tuck.max(0.21 * crouch);
        if self.age >= 0.14
            && length(goal.0 - p.x, goal.1 - p.y) < 1.2 * scale
            && length(self.vx, self.vy) < 11. * scale
            && p.squash < 0.005
        {
            self.active = false;
        }
    }
}

#[derive(Default)]
pub struct Motion {
    pose: Pose,
    started: bool,
    held: bool,
    old_x: f64,
    old_y: f64,
    idle: f64,
    press_x: f64,
    press_y: f64,
    hit_age: f64,
    spin_age: f64,
    dizzy_age: f64,
    last_turn: f64,
    last_dx: f64,
    last_dy: f64,
    spin_sign: f64,
    pending: f64,
    drift: f64,
    aim_vx: f64,
    aim_vy: f64,
    gait_vx: f64,
    gait_vy: f64,
    reversals: u8,
    pass_start: f64,
    pass_arc: f64,
    pass_radius: f64,
    pursuit: Pursuit,
    resuming: bool,
}

impl Motion {
    pub fn wake(&mut self) {
        self.idle = 0.;
    }
    pub fn chasing(&self) -> bool {
        self.pursuit.active || self.resuming
    }

    /// The hidden simulation may have kept following the cursor while parked.
    /// Restart at the last visible pose and ignore the stale input segment.
    pub fn resume_from(&mut self, mut pose: Pose) {
        pose.pass_age = 1.;
        pose.speed = 0.;
        pose.run = 0.;
        pose.grip = 0.;
        *self = Self {
            pose,
            started: true,
            resuming: true,
            ..Self::new()
        };
    }
    pub fn new() -> Self {
        Self {
            hit_age: 1.0,
            spin_age: 1.0,
            dizzy_age: 3.0,
            last_turn: -10.0,
            ..Self::default()
        }
    }

    fn detect_pass(&mut self, dx: f64, dy: f64, distance: f64, dt: f64, gap: f64, bounds: Bounds) {
        let scale = self.pose.scale as f64;
        if self.pose.pass_age < 0.37 || distance < 0.45 * scale || distance / dt < 90.0 * scale {
            return;
        }
        // Sweep the previous sample forward. This also catches a pointer which moved
        // right across the companion in a single frame.
        let hx = self.pose.x - self.old_x;
        let hy = self.pose.y - self.old_y;
        let along = (hx * dx + hy * dy) / distance;
        let side = (hx * dy - hy * dx).abs() / distance;
        if along < 10.0 * scale
            || side > 22.0 * scale
            || side > along * 0.68
            || along > distance + distance / dt * 0.115 + 16.0 * scale
            || distance > (4. + 2400. * dt) * scale
            || length(hx, hy) > gap + 110. * scale
        {
            return;
        }
        self.pass_start = (-hy).atan2(-hx);
        self.pass_radius = length(hx, hy);
        self.pass_arc = wrap(dy.atan2(dx) - self.pass_start);
        let alt = if self.pass_arc > 0.0 {
            self.pass_arc - TAU
        } else {
            self.pass_arc + TAU
        };
        if self.arc_cost(alt, gap, bounds) < self.arc_cost(self.pass_arc, gap, bounds) {
            self.pass_arc = alt;
        }
        self.pose.pass_age = 0.0;
    }

    fn arc_cost(&self, arc: f64, gap: f64, bounds: Bounds) -> f64 {
        let (sin, cos) = (self.pass_start + arc * 0.5).sin_cos();
        let x = self.old_x - cos * gap;
        let y = self.old_y - sin * gap;
        let room = (x - bounds.left)
            .min(bounds.right - x)
            .min(y - bounds.top)
            .min(bounds.bottom - y);
        arc.abs() - sin * 0.48 + (34.0 - room / self.pose.scale as f64).max(0.0) * 0.17
    }

    fn cue(&mut self, name: &'static str) {
        self.pose.event = self.pose.event.wrapping_add(1);
        self.pose.cue = Some(name);
    }

    fn shake(&mut self, dx: f64, dy: f64, travel: f64, dt: f64, gestures: bool) {
        if self.pose.time - self.last_turn > 0.39 {
            self.reversals = 0;
        }
        let scale = self.pose.scale as f64;
        if travel <= 2.0 * scale || travel / dt <= 420.0 * scale {
            return;
        }
        if dx * self.last_dx + dy * self.last_dy
            < -0.58 * travel * length(self.last_dx, self.last_dy)
        {
            if self.drift > 30.0 * scale && self.pose.time - self.last_turn > 0.052 {
                self.last_turn = self.pose.time;
                self.reversals = self.reversals.saturating_add(1);
                if self.reversals >= 4 && self.dizzy_age > 1.65 && gestures {
                    self.reversals = 0;
                    self.dizzy_age = 0.0;
                    self.cue("dizzy");
                }
            }
            self.drift = 0.0;
        }
        self.drift += travel;
        self.last_dx = dx;
        self.last_dy = dy;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn advance(
        &mut self,
        x: f64,
        y: f64,
        bounds: Bounds,
        elapsed: f64,
        scale: f32,
        opt: &Options,
        clicks: i32,
        wheel: i32,
        down: bool,
        preview_nap: bool,
    ) -> Pose {
        // Low-frequency rest frames still consume real animation time. Bound the
        // physical step independently, so a wake-up after a long wait stays gentle.
        let elapsed = elapsed.max(0.00001);
        let resumed = std::mem::take(&mut self.resuming);
        let dt = elapsed.min(if resumed { 1. / 60. } else { 0.1 });
        let first = !self.started;
        let gap = (20.0 * scale) as f64
            + ((15 + opt.distance) as f32 * scale * 100.0 / opt.size as f32) as f64;
        if !self.started {
            self.pose = Pose {
                face: 0.55,
                spine: 0.24,
                tail: 0.42,
                paw: 1,
                pass_age: 1.0,
                x: x - gap * 0.55_f64.cos(),
                y: y - gap * 0.55_f64.sin(),
                ..Pose::default()
            };
            self.old_x = x;
            self.old_y = y;
            self.started = true;
        }
        if resumed {
            self.old_x = x;
            self.old_y = y;
        }
        self.pose.scale = scale;
        let scale = scale as f64;
        self.pose.cue = None;
        self.pose.time += elapsed;
        let dx = x - self.old_x;
        let dy = y - self.old_y;
        let travel = length(dx, dy);
        if travel > (4. + 2400. * dt) * scale {
            // A skipped cursor sample or a new monitor must not drag a jump's
            // entire circular path to the other side of the desktop.
            self.pose.pass_age = self.pose.pass_age.max(PASS_DURATION);
        } else if opt.gestures
            && !down
            && wheel == 0
            && clicks == 0
            && self.spin_age > ROLL_DURATION
        {
            self.detect_pass(dx, dy, travel, dt, gap, bounds);
        }
        // Coming out of an idle wait, do not skip the take-off frames.
        self.pose.pass_age += if self.pose.pass_age == 0.0 {
            dt.min(1.0 / 60.0)
        } else {
            elapsed
        };
        self.idle = if resumed || travel > 0.1 || down || clicks != 0 || wheel != 0 {
            0.0
        } else {
            self.idle + elapsed
        };
        self.shake(dx, dy, travel, dt, opt.gestures);
        self.old_x = x;
        self.old_y = y;

        self.hit_age += elapsed;
        self.spin_age += elapsed;
        self.dizzy_age += elapsed;
        if opt.gestures && clicks > 0 {
            self.pose.paw = -self.pose.paw;
            self.hit_age = 0.0;
            self.cue("click");
        }
        if down && !self.held {
            self.press_x = x;
            self.press_y = y;
        }
        self.held = down;
        let pulling = opt.gestures
            && down
            && (self.pose.grip > 0.15 || length(x - self.press_x, y - self.press_y) > 4.0 * scale);
        self.pose.grip = mix(self.pose.grip, if pulling { 1.0 } else { 0.0 }, 22.0, dt);
        self.pose.hit = ease(self.hit_age / 0.065) * (1.0 - ease((self.hit_age - 0.07) / 0.23));
        // Coalesce wheel bursts, and complete the present roll before reversing.
        if wheel != 0 && opt.gestures {
            self.pending = wheel.signum() as f64;
        }
        if self.spin_age >= ROLL_DURATION && self.pending != 0.0 {
            self.spin_sign = self.pending;
            self.spin_age = 0.0;
            self.pending = 0.0;
            self.cue("roll");
        }
        let p = &mut self.pose;
        let spin = self.spin_age / ROLL_DURATION;
        p.roll = if spin < 1.0 {
            self.spin_sign * TAU * ease(spin)
        } else {
            0.0
        };
        p.tuck = ease(spin * 4.0) * (1.0 - ease((spin - 0.7) / 0.3));
        p.dizzy = ease(self.dizzy_age * 9.0) * (1.0 - ease((self.dizzy_age - 0.75) / 0.68));
        p.nap = if preview_nap || self.idle > opt.sleep as f64 {
            mix(p.nap, 1.0, 4.0, dt)
        } else {
            mix(p.nap, 0.0, 17.0, dt)
        };
        p.blink = p.nap.max(1.0 - (p.time % 4.71 - 2.16).abs() / 0.095);

        let vx = x - p.x;
        let vy = y - p.y;
        let dist = length(vx, vy);
        let margin = gap + 39.0 * scale;
        let edge_x =
            ease((x - bounds.right + margin) / margin) - ease((bounds.left + margin - x) / margin);
        let edge_y =
            ease((y - bounds.bottom + margin) / margin) - ease((bounds.top + margin - y) / margin);
        let edge = length(edge_x, edge_y).min(1.0);
        let mut target = if dist > 2.0 * scale {
            vy.atan2(vx)
        } else {
            p.face
        };
        // Blend pointer direction over several samples. A single pixel of
        // alternating input can otherwise flip the head at high refresh rates.
        let blend = 1.0 - (-32.0 * dt).exp();
        self.aim_vx += (dx / dt - self.aim_vx) * blend;
        self.aim_vy += (dy / dt - self.aim_vy) * blend;
        let aim = ease((length(self.aim_vx, self.aim_vy) / scale - 65.0) / 70.0)
            * ease((1.55 - dist / gap) / 0.2);
        if aim > 0.0 {
            target = turn(target, self.aim_vy.atan2(self.aim_vx), 42.0 * aim, dt);
        }
        if edge > 0.0 {
            target = turn(target, edge_y.atan2(edge_x), 1.0, 5.0 * edge);
        }
        let reach = gap - scale * (p.hit * 3.0 + p.grip * 4.0);
        let pad =
            (26.0 * scale).min(0.4 * (bounds.right - bounds.left).min(bounds.bottom - bounds.top));
        let (old_x, old_y) = (p.x, p.y);
        let u = (p.pass_age / PASS_DURATION).clamp(0.0, 1.0);
        if u < 1.0 {
            self.pursuit.active = false;
            let progress = ((u / 0.86).min(1.0) * PI * 0.5).sin();
            p.lift = if progress < 1.0 {
                (progress * PI).sin()
            } else {
                0.0
            };
            p.squash = ease(u / 0.08) * (1.0 - ease((u - 0.08) / 0.13)) * 0.58
                + ease((u - 0.64) / 0.16) * (1.0 - ease((u - 0.80) / 0.2));
            p.lean = self.pass_arc.signum() * p.lift;
            let angle = self.pass_start + self.pass_arc * progress;
            p.face = turn(angle, target, 15.0 * ease((u - 0.65) / 0.35), dt);
            let radius =
                self.pass_radius + (reach - self.pass_radius) * progress + p.lift * 12.0 * scale;
            p.x = x - p.face.cos() * radius;
            p.y = y - p.face.sin() * radius;
        } else {
            p.lift = 0.0;
            p.squash = 0.0;
            p.lean = 0.0;
            p.face = turn(p.face, target, 20.0 + 0.19 * opt.response as f64, dt);
            let goal = (
                (x - p.face.cos() * reach).clamp(bounds.left + pad, bounds.right - pad),
                (y - p.face.sin() * reach).clamp(bounds.top + pad, bounds.bottom - pad),
            );
            let error = length(goal.0 - p.x, goal.1 - p.y) / scale;
            if !self.pursuit.active
                && !first
                && (error > 56.
                    || (resumed && error > 5.)
                    || (travel > 2. * scale && travel / dt > 740. * scale))
            {
                self.pursuit.start(scale);
            }
            if self.pursuit.active {
                self.pursuit
                    .advance(p, goal, (dx, dy), opt.response as f64 / 100., dt);
                self.idle = 0.;
            } else {
                let rate = 13.0 + 0.39 * opt.response as f64;
                p.x = mix(p.x, goal.0, rate, dt);
                p.y = mix(p.y, goal.1, rate, dt);
            }
        }
        let body = if self.pursuit.active {
            // The eyes turn first; the hips continue along the current bearing.
            let v = &self.pursuit;
            let carry = 0.58 * ease(length(v.vx, v.vy) / (420. * scale));
            p.face + carry * wrap(v.vy.atan2(v.vx) - p.face)
        } else {
            p.face
        };
        p.spine = turn(p.spine, body, 10.5 + 14.0 * p.lift, dt);
        p.tail = turn(p.tail, p.spine, 6.7 + 5.0 * p.lift, dt);
        // The cursor's monitor can change long before the pet crosses the
        // seam. Allow the old position while travelling towards that screen.
        let bound = |v: f64, old: f64, low: f64, high: f64| {
            if self.pursuit.active {
                v.clamp((low + pad).min(old), (high - pad).max(old))
            } else {
                v.clamp(low + pad, high - pad)
            }
        };
        let u = bound(p.x, old_x, bounds.left, bounds.right);
        let v = bound(p.y, old_y, bounds.top, bounds.bottom);
        if p.x != u {
            self.pursuit.vx = 0.;
        }
        if p.y != v {
            self.pursuit.vy = 0.;
        }
        p.x = u;
        p.y = v;
        let vx = (p.x - old_x) / (dt * scale);
        let vy = (p.y - old_y) / (dt * scale);
        let speed = length(vx, vy);
        // Keep actual speed for imported clip selection and pounce detection.
        p.speed = mix(p.speed, speed, 12.0, dt);
        // Filter signed velocity so tiny reversals cancel. Limit only the gait
        // input so a screen jump cannot leave the paws running in place.
        let limit = 600.0 / speed.max(600.0);
        if !self.pursuit.active {
            self.pursuit.vx = vx * scale * limit;
            self.pursuit.vy = vy * scale * limit;
        }
        let before = length(self.gait_vx, self.gait_vy);
        self.gait_vx += (vx * limit - self.gait_vx) * blend;
        self.gait_vy += (vy * limit - self.gait_vy) * blend;
        let after = length(self.gait_vx, self.gait_vy);
        p.run = mix(p.run, ease(after / 125.0), 22.0, dt);
        p.step = (p.step + (cadence(before) + cadence(after)) * PI * dt) % TAU;
        *p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Bounds = Bounds {
        left: -1920.0,
        top: -80.0,
        right: 0.0,
        bottom: 1000.0,
    };
    const RATES: [i32; 5] = [30, 60, 120, 144, 240];

    #[test]
    fn flick_and_resume_both_crouch_accelerate_and_land_outside_hotspot() {
        let opt = Options::default();
        for hz in RATES {
            let dt = 1. / hz as f64;
            for resume in [false, true] {
                let mut motion = Motion::new();
                let start = motion.advance(-1510., 350., SCREEN, dt, 1., &opt, 0, 0, false, false);
                if resume {
                    // Deliberately let the hidden pose walk away during parking.
                    for _ in 0..hz {
                        motion.advance(-260., 620., SCREEN, dt, 1., &opt, 0, 0, false, false);
                    }
                    motion.resume_from(start);
                }
                let mut previous = start;
                let mut crouch = 0.0_f64;
                let mut landing = 0.0_f64;
                let mut peak = 0.0_f64;
                let mut min_gap = f64::INFINITY;
                let mut stopped = None;
                for i in 0..hz {
                    let t = (i + 1) as f64 * dt;
                    let p = motion.advance(-510., 350., SCREEN, dt, 1., &opt, 0, 0, false, false);
                    let speed = length(p.x - previous.x, p.y - previous.y) / dt;
                    let gap = length(p.x + 510., p.y - 350.);
                    assert!(speed < 3450., "{hz} Hz, resume={resume}: {speed}");
                    if i == 0 {
                        assert!(speed < 1. && motion.chasing());
                    }
                    if t <= 0.10 {
                        crouch = crouch.max(p.squash);
                        assert!(gap > 960.);
                    }
                    if (0.18..0.31).contains(&t) {
                        assert!(p.run > 0.85 && speed > 2400.);
                    }
                    if t > 0.38 {
                        landing = landing.max(p.squash);
                    }
                    peak = peak.max(speed);
                    min_gap = min_gap.min(gap);
                    if !motion.chasing() {
                        stopped.get_or_insert(t);
                    }
                    previous = p;
                }
                assert!(peak > 2900. && crouch > 0.50 && landing > 0.35);
                assert!((40.0..46.0).contains(&min_gap));
                assert!((0.62..0.74).contains(&stopped.unwrap()));
                assert!((length(previous.x + 510., previous.y - 350.) - 47.).abs() < 0.15);
                assert!(previous.run < 0.01);
            }
        }
    }

    #[test]
    fn fast_drag_builds_a_gap_and_monitor_changes_do_not_snap() {
        let next = Bounds {
            left: 0.,
            top: 0.,
            right: 1920.,
            bottom: 1080.,
        };
        let opt = Options::default();
        for hz in RATES {
            let dt = 1. / hz as f64;
            let mut m = Motion::new();
            let mut previous = m.advance(-1300., 400., SCREEN, dt, 1., &opt, 0, 0, false, false);
            let mut greatest = 0.0_f64;
            for i in 1..=hz * 2 {
                let t = i as f64 * dt;
                let x = -1300. + 4000. * t.min(0.45);
                let b = if x < 0. { SCREEN } else { next };
                let p = m.advance(x, 400., b, dt, 1., &opt, 0, 0, false, false);
                greatest = greatest.max(x - p.x);
                assert!(length(p.x - previous.x, p.y - previous.y) < 4200. * dt);
                if (0.33..0.40).contains(&t) {
                    assert!(x > 0. && p.x < 0. && m.chasing());
                }
                previous = p;
            }
            assert!(greatest > 350. && !m.chasing());
            assert!((previous.x - 453.).abs() < 1.);
            for _ in 0..hz * 2 {
                m.advance(1919., 0., next, dt, 1., &opt, 0, 0, false, false);
            }
            assert!(!m.chasing() && m.pose.x <= 1894. && m.pose.y >= 26.);
        }
    }

    #[test]
    fn cadence_is_stable_across_refresh_rates_and_stops_cleanly() {
        let opt = Options::default();
        for hz in RATES {
            let dt = 1.0 / hz as f64;
            for (speed, expected) in [(85., 1.5), (270., 3.), (650., 3.35)] {
                let mut m = Motion::new();
                let mut cycles = 0.;
                let mut last = 0.;
                for i in 0..=2 * hz {
                    let x = -1660. + (speed * i as f64 * dt).round();
                    let p = m.advance(x, 400., SCREEN, dt, 1., &opt, 0, 0, false, false);
                    if i > hz {
                        let increment = wrap(p.step - last) / TAU;
                        assert!((0.0..=3.5 * dt).contains(&increment));
                        cycles += increment;
                    }
                    last = p.step;
                }
                assert!(
                    (cycles - expected).abs() < 0.1,
                    "{hz} Hz, {speed}: {cycles}"
                );
                assert!((m.pose.speed - speed).abs() < 8.);
                let x = -1660. + 2. * speed;
                for _ in 0..hz / 2 {
                    m.advance(x, 400., SCREEN, dt, 1., &opt, 0, 0, false, false);
                }
                let rest = m.pose;
                let p = m.advance(x, 400., SCREEN, dt, 1., &opt, 0, 0, false, false);
                assert_eq!(p.step, rest.step);
                assert!(p.run < 0.01);
            }
        }
    }

    #[test]
    fn pixel_noise_does_not_trigger_running_or_turning() {
        let opt = Options::default();
        for hz in RATES {
            let mut m = Motion::new();
            for i in 0..hz {
                let x = -900. + (i & 1) as f64;
                let p = m.advance(
                    x,
                    400.,
                    SCREEN,
                    1. / hz as f64,
                    1.,
                    &opt,
                    0,
                    0,
                    false,
                    false,
                );
                assert!((p.face - 0.55).abs() < 0.03);
                assert!(p.run < 0.03);
            }
        }
    }

    #[test]
    fn chase_sleep_and_wake_on_negative_monitor() {
        let opt = Options::default();
        for hz in RATES {
            let mut m = Motion::new();
            let dt = 1.0 / hz as f64;
            let mut p = Pose::default();
            for i in 0..3 * hz {
                p = m.advance(
                    -1840.0 + 500.0 * i as f64 * dt,
                    400.0,
                    SCREEN,
                    dt,
                    1.0,
                    &opt,
                    0,
                    0,
                    false,
                    false,
                );
                assert!(p.x.is_finite() && p.y.is_finite());
            }
            assert!(p.run > 0.95 && (-420.0..-380.0).contains(&p.x));
            for _ in 0..14 * hz {
                p = m.advance(-345.0, 400.0, SCREEN, dt, 1.0, &opt, 0, 0, false, false);
            }
            assert!(p.nap > 0.99 && p.run < 0.01 && p.blink > 0.99);
            let tap = m.advance(-345.0, 400.0, SCREEN, dt, 1.0, &opt, 1, 0, false, false);
            assert_eq!(tap.cue, Some("click"));
            assert_eq!(tap.paw, -1);
            for _ in 1..hz / 5 {
                p = m.advance(-345.0, 400.0, SCREEN, dt, 1.0, &opt, 0, 0, false, false);
                assert!(p.cue.is_none());
            }
            assert!(p.nap < 0.1 && p.hit > 0.2);
            for i in 0..hz / 4 {
                p = m.advance(
                    -345.0 + i as f64 * 4.0,
                    410.0,
                    SCREEN,
                    dt,
                    1.0,
                    &opt,
                    0,
                    (i == 0) as i32,
                    true,
                    false,
                );
                if i == 0 {
                    assert_eq!(p.cue, Some("roll"));
                }
            }
            assert!(p.grip > 0.8 && p.tuck > 0.94);
            for _ in 0..hz {
                p = m.advance(-1.0, -80.0, SCREEN, dt, 1.0, &opt, 0, 0, false, false);
            }
            assert!(p.x <= -26.0 && p.y >= -54.0 && p.roll == 0.0 && p.grip < 0.01);
        }
    }

    #[test]
    fn one_leap_per_head_on_crossing_and_land() {
        let opt = Options::default();
        let screen = Bounds {
            left: -2000.0,
            top: -2000.0,
            right: 2000.0,
            bottom: 2000.0,
        };
        for hz in RATES {
            for direction in [-1.0, 1.0] {
                let mut m = Motion::new();
                let dt = 1.0 / hz as f64;
                let mut launches = 0;
                let (mut height, mut top, mut landing) = (0.0_f64, 0.0_f64, 0.0_f64);
                for i in -hz..hz {
                    let t = i as f64 * dt;
                    let x = (direction * 1100.0 * if i < 0 { t } else { -t.min(0.27) })
                        .round_ties_even();
                    let p = m.advance(x, 0.0, screen, dt, 1.25, &opt, 0, 0, false, false);
                    if i < 0 {
                        continue;
                    }
                    if p.pass_age <= dt + 0.00001 {
                        launches += 1;
                    }
                    height = height.max(p.lift);
                    top = top.max(-p.y);
                    if p.pass_age > 0.14 {
                        landing = landing.max(p.squash);
                    }
                    assert!(length(p.x - x, p.y) > 40.0);
                    if t > 0.3 {
                        assert_eq!((p.lift, p.squash), (0.0, 0.0));
                    }
                }
                assert_eq!(launches, 1);
                assert!(height > 0.94 && top > 45.0 && landing > 0.66);
            }
        }
    }

    #[test]
    fn shake_requires_repeated_reversals_and_gestures() {
        for gestures in [true, false] {
            let opt = Options {
                gestures,
                ..Options::default()
            };
            let mut m = Motion::new();
            let mut dizzy = 0.0_f64;
            for i in 0..80 {
                let x = -720.0 + 90.0 * (i as f64 * PI / 8.0).cos();
                let p = m.advance(x, 450.0, SCREEN, 1.0 / 60.0, 1.0, &opt, 0, 0, false, false);
                dizzy = dizzy.max(p.dizzy);
                if !gestures {
                    assert!(p.lift == 0.0 && p.cue.is_none());
                }
            }
            assert_eq!(dizzy > 0.8, gestures);
        }
        let mut m = Motion::new();
        let opt = Options::default();
        for i in 0..480 {
            let p = m.advance(
                -720.0 + (i % 2) as f64,
                450.0,
                SCREEN,
                1.0 / 144.0,
                1.0,
                &opt,
                0,
                0,
                false,
                false,
            );
            assert_eq!((p.lift, p.dizzy), (0.0, 0.0));
        }
    }

    #[test]
    fn slow_idle_uses_wall_clock_and_bursts_do_not_skip_roll() {
        let mut m = Motion::new();
        let opt = Options::default();
        for _ in 0..64 {
            m.advance(-700.0, 400.0, SCREEN, 0.25, 1.25, &opt, 0, 0, false, false);
        }
        let p = m.advance(-700.0, 400.0, SCREEN, 0.25, 1.25, &opt, 0, 0, false, false);
        assert!(p.nap > 0.99);
        assert_eq!(p.time, 16.25);
        let mut cues = 0;
        for i in 0..60 {
            let wheel = match i {
                0 => 1,
                1..=5 => -1,
                _ => 0,
            };
            let p = m.advance(
                -700.0,
                400.0,
                SCREEN,
                1.0 / 60.0,
                1.25,
                &opt,
                0,
                wheel,
                false,
                false,
            );
            if p.cue == Some("roll") {
                cues += 1;
            }
            if i == 10 {
                assert!(p.roll > 0.0);
            }
            if i == 40 {
                assert!(p.roll < 0.0);
            }
        }
        assert_eq!(cues, 2);
    }
}
