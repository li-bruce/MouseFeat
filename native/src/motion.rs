//! Motion in physical screen coordinates. Keep the equations in sync with the Studio preview.
use crate::model::{Bounds, Options, Pose};
use std::f64::consts::{PI, TAU};

const PASS_DURATION: f64 = 0.34;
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

// The renderer also uses this curve to move a planted paw backwards by
// the distance the body travels during contact.
#[inline]
pub(crate) fn cadence(speed: f64) -> f64 {
    // A short adjustment needs a short stride. Otherwise the whole
    // correction can finish before the next paw leaves the ground.
    let stride =
        22. + 30. * ease((speed - 22.) / 54.) + 49. * speed.powi(2) / (speed.powi(2) + 185. * 185.);
    (speed / stride).min(4.35) * ease((speed - 5.) / 16.)
}

/// Bring the walking pose in early on genuine steps. Keep the floor
/// completely still during subpixel braking and pointer noise.
#[inline]
pub(crate) fn gait_weight(speed: f64) -> f64 {
    ease(speed / 125.).max(0.36 * ease((speed - 6.) / 28.))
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

// A short nudge, a long run and a redirected chase use the same velocity
// state. "active" adds anticipation and landing, never a position shortcut.
#[derive(Default)]
struct Pursuit {
    boost: f64,
    active: bool,
    vx: f64,
    vy: f64,
    yaw: f64,
    age: f64,
    prepare: f64,
    brake_age: Option<f64>,
}

impl Pursuit {
    fn start(&mut self, scale: f64) {
        self.active = true;
        self.age = 0.;
        self.prepare = 1. - ease(length(self.vx, self.vy) / (145. * scale));
        self.brake_age = None;
    }

    fn look(&mut self, p: &mut Pose, target: f64, dt: f64) {
        let mut delta = wrap(target - p.face);
        // Keep the chosen shoulder during a U-turn, even if the cursor
        // alternates on either side of the exact opposite bearing.
        if delta.abs() > PI - 0.26 && self.yaw.abs() > 0.65 {
            delta = delta.abs().copysign(self.yaw);
        }
        self.yaw = mix(self.yaw, (delta * 12.).clamp(-9.2, 9.2), 29., dt);
        p.face = wrap(p.face + self.yaw * dt);
        let load = (self.yaw / 8.).clamp(-1., 1.)
            * ease(length(self.vx, self.vy) / (160. * p.scale as f64));
        p.bank = mix(p.bank, load, 12., dt);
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
        let response = response.clamp(0., 1.);
        let cruise = (226. + 158. * response) * scale * (1. + self.boost);
        let thrust = (760. + 580. * response) * scale * (1. + self.boost);
        let braking = (960. + 680. * response) * scale * (1. + self.boost * 1.6);
        let approach = 5.6 + 1.6 * response;
        let steps = (dt * 240.).ceil() as u32;
        let h = dt / steps as f64;
        let gain = 1. - (-4. * approach * h).exp();
        let (sin, cos) = p.face.sin_cos();
        for i in 0..steps {
            let remaining = 1. - (i as f64 + 0.5) / steps as f64;
            let dx = goal.0 - travel.0 * remaining - p.x;
            let dy = goal.1 - travel.1 * remaining - p.y;
            let distance = length(dx, dy).max(0.001);
            self.age += h;
            let drive = if self.active {
                1. - self.prepare * (1. - ease((self.age - 0.065) / 0.215))
            } else {
                1.
            };
            // Blend the final few strides into a critically damped stop.
            // Distance never increases top speed. A moving target changes
            // the intended velocity, not the pet's position or step phase.
            let ratio = approach * distance / cruise;
            let speed = approach * distance / (1. + ratio.powi(4)).sqrt().sqrt();
            let forward = (dx * cos + dy * sin) / distance;
            // A short backstep can finish without turning around. Cap
            // the backstep speed smoothly: a distance-based gain used to
            // accelerate again while crossing the last 30 pixels.
            let alignment = 0.16 + 0.84 * ease((forward + 0.88) / 1.65);
            let backstep = 0.78 / (1. + (speed / (18. * approach * scale)).powi(2)).sqrt();
            let alignment = alignment.max(backstep);
            let factor = drive * speed * alignment / distance;
            let ax = dx * factor - self.vx;
            let ay = dy * factor - self.vy;
            let limit = if ax * self.vx + ay * self.vy < 0. {
                braking
            } else {
                thrust
            };
            let amount = gain.min(limit * h / length(ax, ay).max(0.001));
            p.x += (self.vx + ax * amount * 0.5) * h;
            p.y += (self.vy + ay * amount * 0.5) * h;
            let old_speed = length(self.vx, self.vy);
            self.vx += ax * amount;
            self.vy += ay * amount;
            if let Some(age) = &mut self.brake_age {
                *age += h;
            }
            if self.active
                && self.age > 0.22
                && old_speed >= 105. * scale
                && length(self.vx, self.vy) < 105. * scale
                && distance < 22. * scale
            {
                self.brake_age = Some(0.);
            }
        }
        if !self.active {
            return;
        }
        let crouch = self.prepare * ease(self.age / 0.09) * (1. - ease((self.age - 0.09) / 0.16));
        let landing = self.brake_age.map_or(0., |age| {
            ease(age / 0.085) * (1. - ease((age - 0.085) / 0.16))
        });
        p.squash = 0.45 * crouch + 0.23 * landing;
        p.tuck = p.tuck.max(0.13 * crouch);
        if self.age >= 0.25
            && length(goal.0 - p.x, goal.1 - p.y) < 1.2 * scale
            && length(self.vx, self.vy) < 11. * scale
            && p.squash < 0.005
        {
            self.active = false;
        }
    }
}

/// Cache the final bearing before braking finishes. Steering from the
/// changing chin position feeds the edge bias back into the next target,
/// which otherwise makes the feet orbit an entirely stationary pointer.
struct Landing {
    face: f64,
    planted: bool,
}

fn follow_gap(opt: &Options, scale: f32) -> f64 {
    (20.0 * scale) as f64
        + ((15 + opt.distance) as f32 * scale * 100.0 / opt.size.max(1) as f32) as f64
}

/// Physical pixels, shared by the live actor and the Studio overlay. Four
/// units of the requested radius scale with the body. The rest scale with
/// the display. The quiet core must leave at least half the stand-off clear.
pub(crate) fn quiet_radii(opt: &Options, scale: f32) -> (f64, f64) {
    let dpi = scale as f64 * 100. / opt.size.max(1) as f64;
    let requested = (opt.quiet_radius.clamp(4, 48) - 4) as f64 * dpi + 4. * scale as f64;
    let radius = requested.min(0.5 * follow_gap(opt, scale));
    let margin = (0.30 * radius).clamp(3. * dpi, 8. * dpi);
    (radius, radius + margin)
}

/// The destination, never the cat's head or an animated paw, owns the
/// stationary area. Keep the centre fixed until a departure is confirmed.
/// A few quiet samples on the way in also give us an aim for the final
/// stride if the hand starts trembling before the feet have settled.
#[derive(Default)]
struct QuietZone {
    center: (f64, f64),
    radius: f64,
    outer: f64,
    dwell: f64,
    leaving: Option<f64>,
}
impl QuietZone {
    fn contains(&self, x: f64, y: f64, radius: f64) -> bool {
        radius > 0. && (x - self.center.0).powi(2) + (y - self.center.1).powi(2) <= radius * radius
    }

    /// Ignore short trips across the inner edge. Time spent inside the
    /// circle or asleep *before* the first excursion never counts. A
    /// single intentional move beyond the outer edge still wins at once.
    fn departed(&mut self, (x, y): (f64, f64), elapsed: f64) -> bool {
        if self.contains(x, y, self.radius) {
            self.leaving = None;
            return false;
        }
        if !self.contains(x, y, self.outer) {
            return true;
        }
        let age = self.leaving.map_or(0., |t| t + elapsed);
        self.leaving = Some(age);
        age >= 0.150 - 1e-9
    }

    fn update(&mut self, point: (f64, f64), radii: (f64, f64), dt: f64, near: bool) {
        let delta = length(point.0 - self.center.0, point.1 - self.center.1);
        let limit = if self.dwell >= 0.12 {
            radii.0
        } else {
            0.2 * radii.0
        };
        if delta > limit || self.dwell == 0. {
            self.center = point;
            self.dwell = 0.;
        }
        self.dwell += dt;
        if self.dwell >= 0.12 && near {
            (self.radius, self.outer) = radii;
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
    nap_phase: f64,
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
    follow_target: (f64, f64),
    pointer_center: (f64, f64),
    zone: QuietZone,
    landing: Option<Landing>,
    gait_vx: f64,
    gait_vy: f64,
    reversals: u8,
    pass_start: (f64, f64),
    pass_side: (f64, f64),
    pass_velocity: (f64, f64),
    pursuit: Pursuit,
    resuming: bool,
}

impl Motion {
    pub fn set_boost(&mut self, extra: f64) {
        self.pursuit.boost = extra.clamp(0., 0.70);
    }
    pub fn wake(&mut self) {
        self.idle = 0.;
    }
    pub fn chasing(&self) -> bool {
        self.pursuit.active || self.resuming
    }
    /// Safe to start a local gesture. Neither a mid-turn pause nor the
    /// anticipation before a run counts as arriving at the pointer.
    pub fn settled(&self) -> bool {
        self.landing.as_ref().is_some_and(|s| s.planted)
    }

    pub fn quiet_radius(&self) -> f64 {
        self.zone.radius
    }

    pub fn quiet_outer_radius(&self) -> f64 {
        self.zone.outer
    }

    pub fn quiet_pending(&self) -> bool {
        self.zone.leaving.is_some()
    }

    pub fn quiet_center(&self) -> Option<(f64, f64)> {
        (self.zone.radius > 0.).then_some(self.zone.center)
    }

    pub fn in_quiet_core(&self, x: f64, y: f64) -> bool {
        self.zone.contains(x, y, self.zone.radius)
    }

    pub fn quiet_target(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        if self.zone.contains(x, y, self.quiet_outer_radius()) {
            self.quiet_center()
        } else {
            None
        }
    }

    pub fn moved_while_held(&self, slop: f64) -> bool {
        self.held
            && ((self.old_x - self.press_x).abs() > slop
                || (self.old_y - self.press_y).abs() > slop)
    }

    /// The hidden simulation may have kept following the cursor while parked.
    /// Restart at the last visible pose and ignore the stale input segment.
    pub fn resume_from(&mut self, mut pose: Pose) {
        pose.pass_age = 1.;
        pose.speed = 0.;
        pose.run = 0.;
        pose.grip = 0.;
        pose.free_phase = 0.;
        pose.attention = Default::default();
        pose.cat = Default::default();
        pose.wash = 0.;
        pose.stretch = 0.;
        // Invert smoothstep once at a handoff, including a parked cat
        // halfway through curling up. The first wake frame starts there.
        let nap_phase = 0.5 - ((1. - 2. * pose.nap.clamp(0., 1.)).asin() / 3.).sin();
        *self = Self {
            pose,
            nap_phase,
            started: true,
            resuming: true,
            ..Self::new()
        };
    }
    /// A paragraph may disappear mid-step. Continue from the visible
    /// tangent instead of re-launching from a standstill.
    pub fn leave_path(&mut self, p: Pose, velocity: (f64, f64)) {
        // A paragraph may simply have registered an already safe spot.
        // Re-seeding the controller on exit would turn a harmless click
        // into a fresh target a few pixels away from the original one.
        if self.settled()
            && (p.x, p.y, p.face, p.scale)
                == (self.pose.x, self.pose.y, self.pose.face, self.pose.scale)
            && velocity == (0., 0.)
        {
            return;
        }
        self.resume_from(p);
        let (vx, vy) = velocity;
        let scale = p.scale.max(0.1) as f64;
        if length(vx, vy) > 15. * scale {
            self.pursuit.vx = vx;
            self.pursuit.vy = vy;
            self.gait_vx = vx / scale;
            self.gait_vy = vy / scale;
            self.pose.run = p.run;
            self.pose.speed = p.speed;
        }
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
        // A single integer step at 240 Hz looks like a fast swipe. Require
        // a consistent approach over time as well as a heading at the cat.
        let approach = self.aim_vx * dx + self.aim_vy * dy;
        if self.pose.pass_age < 0.37
            || distance < 0.45 * scale
            || approach < 180. * scale * distance
        {
            return;
        }
        // Sweep the previous sample forward. This also catches a pointer which moved
        // right across the companion in a single frame.
        let hx = self.pose.x - self.old_x;
        let hy = self.pose.y - self.old_y;
        let along = (hx * dx + hy * dy) / distance;
        let side = (hx * dy - hy * dx).abs() / distance;
        // In a compact playfield a confirmed sweep may leave the outer
        // ring less than ten units from the nose. Preserve the runway for
        // that crossing without reducing the desktop's normal threshold.
        if along < (10.0 * scale).min(0.30 * gap)
            || side > 22.0 * scale
            || side > along * 0.68
            || along > distance + (approach / distance).min(distance / dt) * 0.115 + 16.0 * scale
            || distance > (4. + 2400. * dt) * scale
            || length(hx, hy) > gap + 110. * scale
        {
            return;
        }
        // Anchor the sidestep in world space. The pointer can continue
        // across the whole monitor without dragging the leap along with it.
        let (nx, ny) = (-dy / distance, dx / distance);
        let choose = |sign: f64| {
            let x = self.pose.x + nx * sign * 56. * scale;
            let y = self.pose.y + ny * sign * 56. * scale;
            let room = (x - bounds.left)
                .min(bounds.right - x)
                .min(y - bounds.top)
                .min(bounds.bottom - y);
            let offset = (hx * nx + hy * ny) * sign;
            (room / scale - 28.).min(0.) * 4. + offset / scale - ny * sign * 10.
        };
        let direction = if choose(1.) >= choose(-1.) { 1. } else { -1. };
        self.pass_start = (self.pose.x, self.pose.y);
        self.pass_side = (nx * direction, ny * direction);
        self.pass_velocity = (self.pursuit.vx, self.pursuit.vy);
        self.pose.pass_age = 0.0;
    }

    fn cue(&mut self, name: &'static str) {
        self.pose.event = self.pose.event.wrapping_add(1);
        self.pose.cue = Some(name);
    }

    fn shake(&mut self, dx: f64, dy: f64, travel: f64, dt: f64) {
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
                if self.reversals >= 4 && self.dizzy_age > 1.65 {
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
        let suspended = elapsed > 0.10 && self.pose.nap > 0.99;
        let dt = elapsed.min(if resumed || suspended {
            1. / 60.
        } else {
            1. / 24.
        });
        let first = !self.started;
        let gap = follow_gap(opt, scale);
        let radii = quiet_radii(opt, scale);
        if !self.started {
            self.pose = Pose {
                face: 0.55,
                spine: 0.55,
                tail: 0.55,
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
        let resized = self.pose.scale != scale;
        self.pose.scale = scale;
        let scale = scale as f64;
        self.pose.cue = None;
        self.pose.time += elapsed;
        let dx = x - self.old_x;
        let dy = y - self.old_y;
        let travel = length(dx, dy);
        let raw = (x, y);
        let pad =
            (26.0 * scale).min(0.4 * (bounds.right - bounds.left).min(bounds.bottom - bounds.top));
        let outside = self.pose.x < bounds.left + pad
            || self.pose.x > bounds.right - pad
            || self.pose.y < bounds.top + pad
            || self.pose.y > bounds.bottom - pad;
        // Button edges aren't movement. A planted actor keeps its original
        // centre through clicks and short selections. A drag crossing the
        // boundary uses the same exit test as an unpressed pointer.
        let planted_before_input = self.settled();
        let reset = outside
            || resized
            || ((down || self.held) && !planted_before_input)
            || self.pose.pass_age < PASS_DURATION;
        let departed = if !reset && self.zone.radius > 0. {
            (self.zone.radius, self.zone.outer) = radii;
            self.zone.departed(raw, elapsed)
        } else {
            false
        };
        if reset || departed {
            self.landing = None;
            self.zone = QuietZone::default();
        }
        // The low-pass follower can briefly look stationary while a pen
        // is still travelling one pixel at a time. After a release, wait
        // for the raw tangent to decay or reverse before locking again.
        let progressing = self.zone.radius == 0.
            && !self.pursuit.active
            && dx * self.aim_vx + dy * self.aim_vy >= 0.
            && length(self.aim_vx, self.aim_vy) > 6. * scale;
        if progressing {
            self.zone.dwell = 0.;
        } else if self.zone.radius == 0. && !down && !outside && self.pose.pass_age >= PASS_DURATION
        {
            let near =
                self.pursuit.active && length(x - self.pose.x, y - self.pose.y) < gap + 24. * scale;
            self.zone.update(raw, radii, dt, near);
        }
        // Gate the input *before* predicting passes, shakes and idle time.
        // Retain the physical sample separately so leaving the zone at one
        // pixel per frame will not look like a sudden 18-pixel swipe.
        let quiet = self.quiet_target(x, y);
        let (x, y) = quiet.unwrap_or(raw);
        // Signed velocity cancels alternating noise. A discontinuity from
        // a page landmark, a monitor change or a button release has no
        // useful tangent; it must not arm a dodge on the next small move.
        if first || resumed {
            self.follow_target = (x, y);
        }
        if first || resumed || departed {
            // Discard the stale input filter when a new position is
            // accepted. Keep the feet and their velocity continuous.
            self.pointer_center = (x, y);
        }
        if down || self.held || travel > (4. + 2400. * dt) * scale {
            self.aim_vx = 0.;
            self.aim_vy = 0.;
        } else {
            let gain = 1. - (-19. * dt).exp();
            self.aim_vx += (dx / dt - self.aim_vx) * gain;
            self.aim_vy += (dy / dt - self.aim_vy) * gain;
        }
        // Keep the actual tangent for a real sweep out of a compact
        // zone. While inside, it cannot steer the head or launch a dodge.
        let intent = if quiet.is_some() {
            0.
        } else {
            length(self.aim_vx, self.aim_vy) / scale
        };
        if opt.gestures
            && quiet.is_none()
            && !down
            && !self.held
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
        self.idle = if resumed
            || departed
            || (travel > 0.1 && quiet.is_none())
            || down
            || clicks != 0
            || wheel != 0
        {
            0.0
        } else {
            self.idle + elapsed
        };
        // A drag can contain many reversals, especially while selecting
        // text. Don't bank them for a shake on the first free sample.
        if down || self.held || quiet.is_some() || !opt.gestures {
            self.reversals = 0;
            self.drift = 0.;
            self.last_dx = 0.;
            self.last_dy = 0.;
        } else {
            self.shake(dx, dy, travel, dt);
        }
        (self.old_x, self.old_y) = raw;

        self.hit_age += elapsed;
        self.spin_age += elapsed;
        self.dizzy_age += elapsed;
        if opt.gestures && clicks > 0 {
            self.pose.paw = -self.pose.paw;
            self.hit_age = 0.0;
            self.cue("click");
        }
        let just_pressed = down && !self.held;
        if just_pressed {
            (self.press_x, self.press_y) = raw;
        }
        self.held = down;
        let pulling = opt.gestures
            && down
            && (self.pose.grip > 0.15
                || length(raw.0 - self.press_x, raw.1 - self.press_y) > 4.0 * scale);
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
        // A reversible, bounded clock starts and ends at zero velocity.
        // A long timer sleep must not consume the opening wake frames.
        self.nap_phase = if preview_nap || self.idle > opt.sleep as f64 {
            (self.nap_phase + elapsed.min(0.25) / 1.10).min(1.)
        } else {
            (self.nap_phase - dt / 0.225).max(0.)
        };
        p.nap = ease(self.nap_phase);
        p.blink = p.nap.max(1.0 - (p.time % 4.71 - 2.16).abs() / 0.095);

        // Only steer the animal. The physical cursor and its safety mask
        // always use raw coordinates. Compare against the last *target*,
        // not the previous mouse sample, so a slow, steady pull still wins.
        let (a, b) = self.follow_target;
        let unit = scale.max(1.);
        let offset = length(x - a, y - b) / unit;
        // Use a short running centre and a continuous dead band. Switching
        // filters at a particular gait speed made a shaky hand steer the
        // head repeatedly as the feet slowed down. A real pull blends
        // back to the raw destination before any long chase starts.
        let direct = ease((offset - 6.) / 14.);
        let (cx, cy) = if down || direct == 1. {
            (x, y)
        } else {
            (
                mix(self.pointer_center.0, x, 12., dt),
                mix(self.pointer_center.1, y, 12., dt),
            )
        };
        self.pointer_center = (cx, cy);
        // Keep the raw cursor available to the compositor. A pull releases
        // the feet by displacement from a fixed point, even when the user
        // moves just one physical pixel per event.
        let radius = length(cx - a, cy - b) / unit;
        let can_land =
            !outside && !down && p.pass_age >= PASS_DURATION && p.hit == 0. && p.grip < 0.01;
        if !can_land && !planted_before_input {
            self.landing = None;
        }
        let (dx, dy) = if self.landing.is_some() {
            (0., 0.)
        } else if down {
            let pull = 1. - (-5.4 * dt).exp();
            ((x - a) * pull, (y - b) * pull)
        } else {
            let local = (1. - direct) * (1. - 2.65 / radius.max(2.65));
            (
                (cx - a) * local + (x - a) * direct,
                (cy - b) * local + (y - b) * direct,
            )
        };
        let (x, y) = (a + dx, b + dy);
        self.follow_target = (x, y);
        let vx = x - p.x;
        let vy = y - p.y;
        let dist = length(vx, vy);
        let margin = gap + 39.0 * scale;
        let edge_x =
            ease((x - bounds.right + margin) / margin) - ease((bounds.left + margin - x) / margin);
        let edge_y =
            ease((y - bounds.bottom + margin) / margin) - ease((bounds.top + margin - y) / margin);
        let edge = length(edge_x, edge_y).min(1.0);
        // The bearing at the chin is ill-defined. Keep the planted
        // heading, then turn progressively as the target clears the paws.
        let nearby = !down && !self.pursuit.active && p.pass_age >= PASS_DURATION;
        let weight = if down {
            ease((dist / gap - 0.76) / 0.62)
        } else {
            ease((dist / gap - 0.4) / 0.55)
        };
        let mut target = p.face + weight * wrap(vy.atan2(vx) - p.face);
        let blend = 1.0 - (-32.0 * dt).exp();
        let aim = ease((intent - 125.) / 110.)
            * ease((1.55 - dist / gap) / 0.2)
            * ease(length(dx, dy) / (scale * dt * 55.));
        if aim > 0.0 {
            target = turn(target, self.aim_vy.atan2(self.aim_vx), 42.0 * aim, dt);
        }
        if edge > 0.0 {
            target = turn(target, edge_y.atan2(edge_x), 1.0, 5.0 * edge);
        }
        if self.landing.is_none()
            && !progressing
            && can_land
            && length(dx, dy) < 4. * dt * unit
            && (offset < 3.2 || radius < 2.4 && offset < 5.)
            && (dist - gap).abs() < 18. * scale
            && wrap(target - p.face).abs() < 0.07
            && self.pursuit.yaw.abs() < 0.65
        {
            if self.zone.radius == 0. {
                self.zone.center = raw;
                (self.zone.radius, self.zone.outer) = radii;
            }
            self.landing = Some(Landing {
                face: target,
                planted: false,
            });
        }
        let planted = self.landing.as_ref().is_some_and(|s| s.planted);
        if let Some(stop) = &self.landing {
            target = if planted { p.face } else { stop.face };
        }
        let reach = gap - scale * (p.hit * 3.0 + p.grip * 4.0);
        let (old_x, old_y) = (p.x, p.y);
        let u = (p.pass_age / PASS_DURATION).clamp(0.0, 1.0);
        self.pursuit.look(p, target, dt);
        if u < 1.0 {
            self.pursuit.active = false;
            let progress = ease(u / 0.90);
            p.lift = (progress * PI).sin();
            p.squash = ease(u / 0.08) * (1.0 - ease((u - 0.08) / 0.18)) * 0.45
                + ease((u - 0.64) / 0.16) * (1.0 - ease((u - 0.80) / 0.2)) * 0.72;
            p.lean = self.pass_side.0 * p.lift;
            let slide = 0.075 * (1. - (1. - p.pass_age / 0.15).max(0.).powi(2));
            let side = 56. * scale * progress;
            p.x = self.pass_start.0 + self.pass_velocity.0 * slide + self.pass_side.0 * side;
            p.y = self.pass_start.1 + self.pass_velocity.1 * slide + self.pass_side.1 * side;
            self.pursuit.vx = (p.x - old_x) / dt;
            self.pursuit.vy = (p.y - old_y) / dt;
        } else if !planted {
            p.lift = 0.0;
            p.squash = 0.0;
            p.lean = 0.0;
            let mut goal = (
                (x - p.face.cos() * reach).clamp(bounds.left + pad, bounds.right - pad),
                (y - p.face.sin() * reach).clamp(bounds.top + pad, bounds.bottom - pad),
            );
            let mut goal_travel = (dx, dy);
            if nearby && dist < reach && (dx != 0. || dy != 0.) {
                // While the pointer is coming towards the cat, plant its
                // feet rather than sliding backwards indefinitely. The
                // exact cursor mask still protects the user's destination.
                let closing = -(self.aim_vx * p.face.cos() + self.aim_vy * p.face.sin()) / scale;
                let plant = ease((closing - 4.) / 18.) * ease((reach - dist) / (0.38 * gap));
                goal.0 += (p.x - goal.0) * plant;
                goal.1 += (p.y - goal.1) * plant;
                // Substeps must approach the same softened target. Keeping
                // the full pointer delta here kicks the cat forward first.
                goal_travel = (dx * (1. - plant), dy * (1. - plant));
            }
            let error = length(goal.0 - p.x, goal.1 - p.y) / scale;
            if !self.pursuit.active
                && !first
                && (error > 56.
                    || outside
                    || (resumed && error > 5.)
                    || (intent > 740. && travel > 2. * scale))
            {
                self.pursuit.start(scale);
            }
            self.pursuit
                .advance(p, goal, goal_travel, opt.response as f64 / 100., dt);
            if self.pursuit.active {
                self.idle = 0.;
            } else if let Some(stop) = &mut self.landing {
                // Leave the last fraction of a pixel where it is. Snapping
                // to the mathematically exact goal can flip a rounded pixel.
                if error < 0.09
                    && length(self.pursuit.vx, self.pursuit.vy) < 1.8 * scale
                    && self.pursuit.yaw.abs() < 0.003
                    && wrap(stop.face - p.face).abs() < 0.0005
                    && p.speed < 10.
                {
                    self.pursuit.vx = 0.;
                    self.pursuit.vy = 0.;
                    self.pursuit.yaw = 0.;
                    stop.planted = true;
                }
            }
        }
        // The gaze leads the shoulders; a runner can lean into a turn while
        // its centre of mass is still travelling in the old direction.
        let body = if self.pursuit.active {
            let v = &self.pursuit;
            let carry = 0.47 * ease(length(v.vx, v.vy) / (240. * scale));
            p.face + carry * wrap(v.vy.atan2(v.vx) - p.face).clamp(-1.35, 1.35)
        } else {
            p.face
        };
        // Let the head lead small changes in bearing. Once the feet move
        // or a real turn begins, restore the normal shoulder response.
        let spine_rate = if nearby && !self.pursuit.active {
            let stride = ease(p.speed / 65.);
            let turn = ease(wrap(body - p.spine).abs() / 0.68);
            3.2 + 6.3 * stride.max(turn)
        } else {
            9.5 + 4.0 * p.lift
        };
        // These two bearings also position the hips, unlike the local
        // head and tail animations. Once planted they are ground contacts.
        if !planted {
            p.spine = turn(p.spine, body, spine_rate, dt);
            p.tail = turn(p.tail, p.spine, 6.4 + 3.0 * p.lift, dt);
        }
        // The cursor's monitor can change long before the pet crosses the
        // seam. Allow the old position while travelling towards that screen.
        let bound = |v: f64, old: f64, low: f64, high: f64| {
            if self.pursuit.active || u < 1. {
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
        let last_speed = p.speed;
        p.speed = mix(p.speed, speed, 12.0, dt);
        // The pelvis reacts before the tail. Reuse the filtered speed to
        // estimate acceleration without differentiating noisy mouse samples.
        // Both filters advance in seconds, including at fractional refresh.
        let load = ((p.speed - last_speed) / (1200. * dt)).clamp(-1., 1.);
        p.tail_load = mix(p.tail_load as f64, load, 10., dt) as f32;
        p.tail_sway = mix(p.tail_sway as f64, p.bank, 8., dt) as f32;
        // Filter signed velocity so tiny reversals cancel. Limit only the gait
        // input so a screen jump cannot leave the paws running in place.
        let limit = 600.0 / speed.max(600.0);
        let before = length(self.gait_vx, self.gait_vy);
        self.gait_vx += (vx * limit - self.gait_vx) * blend;
        self.gait_vy += (vy * limit - self.gait_vy) * blend;
        let after = length(self.gait_vx, self.gait_vy);
        p.run = mix(p.run, gait_weight(after), 22.0, dt);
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
    fn quiet_radii_scale_and_follow_live_changes_without_disturbing_the_feet() {
        let mut opt = Options::default();
        assert_eq!(quiet_radii(&opt, 1.), (18., 23.4));
        assert_eq!(quiet_radii(&opt, 2.), (36., 46.8));
        opt.quiet_radius = 48;
        opt.distance = 80;
        assert_eq!(quiet_radii(&opt, 1.), (48., 56.));
        opt.size = 150;
        assert_eq!(quiet_radii(&opt, 3.), (100., 116.));

        let mut m = Motion::new();
        let pose = |m: &mut Motion, opt: &Options| {
            m.advance(-750., 350., SCREEN, 1. / 60., 1.5, opt, 0, 0, false, false)
        };
        for _ in 0..120 {
            pose(&mut m, &opt);
        }
        let planted = pose(&mut m, &opt);
        assert_eq!(m.quiet_radius(), 50.);
        opt.distance = 0;
        pose(&mut m, &opt);
        assert_eq!(m.quiet_radius(), 22.5);
        opt.quiet_radius = 4;
        let after = pose(&mut m, &opt);
        assert_eq!((m.quiet_radius(), m.quiet_outer_radius()), (6., 9.));
        assert_eq!(m.quiet_center(), Some((-750., 350.)));
        assert_eq!((after.x, after.y), (planted.x, planted.y));
        assert!(m.settled() && !m.chasing());
    }

    #[test]
    fn slow_subpixel_departure_does_not_relock_during_the_pull() {
        let opt = Options {
            distance: -13,
            response: 18,
            ..Options::default()
        };
        for hz in RATES {
            let dt = 1. / hz as f64;
            let mut m = Motion::new();
            let sample = |m: &mut Motion, x: f64, y: f64| {
                m.advance(x, y, SCREEN, dt, 1., &opt, 0, 0, false, false)
            };
            sample(&mut m, -800., 0.);
            for _ in 0..3 * hz {
                sample(&mut m, -450., 90.);
            }
            assert_eq!(m.quiet_radius(), 11.);
            for i in 1..=70 {
                sample(&mut m, -450. + 0.5 * i as f64, 90.);
                if (30..70).contains(&i) {
                    assert_eq!(m.quiet_radius(), 0., "{hz} Hz, step {i}");
                }
            }
            for _ in 0..2 * hz {
                sample(&mut m, -415., 90.);
            }
            assert_eq!(m.quiet_center(), Some((-415., 90.)));
            assert!(m.pose.x > -440., "{hz} Hz: x = {}", m.pose.x);
        }
    }

    #[test]
    fn jitter_on_the_old_rim_cannot_relaunch_a_short_confirmed_step() {
        let opt = Options::default();
        for hz in RATES {
            let dt = 1. / hz as f64;
            let mut m = Motion::new();
            m.resume_from(Pose {
                x: -767.,
                y: 450.,
                scale: 1.,
                ..Default::default()
            });
            let sample = |m: &mut Motion, dx: f64| {
                m.advance(-720. + dx, 450., SCREEN, dt, 1., &opt, 0, 0, false, false)
            };
            for _ in 0..hz {
                sample(&mut m, 0.);
            }
            for _ in 0..=(hz as f64 * 0.15).ceil() as i32 {
                sample(&mut m, 20.);
            }
            assert!(!m.settled() && !m.quiet_pending());
            let mut backtrack = 0.;
            let mut before = m.pose.x;
            for i in 0..4 * hz {
                let p = sample(&mut m, if (i * 4 / hz) % 2 == 0 { 14. } else { 22. });
                backtrack += (before - p.x).max(0.);
                before = p.x;
                assert_eq!((p.lift, p.dizzy), (0., 0.));
                assert!(!m.chasing());
            }
            assert!(
                m.settled() && backtrack < 0.1,
                "{hz} Hz: backtrack {backtrack}, settled {}",
                m.settled()
            );
            assert!(m.pose.x > -755.);
            sample(&mut m, 220.);
            assert!(m.chasing() && m.quiet_radius() == 0.);
        }
    }

    #[test]
    fn wake_after_suspension_preserves_the_first_uncurl_frames() {
        let opt = Options::default();
        for hz in RATES {
            let mut m = Motion::new();
            let mut p = m.advance(-1350., 350., SCREEN, 1., 1., &opt, 0, 0, false, false);
            p.nap = 1.;
            m.resume_from(p);
            let wake = m.advance(-800., 350., SCREEN, 45., 1., &opt, 0, 0, false, false);
            assert!(wake.nap > 0.975, "skipped out of sleep at {hz}Hz");
            let mut last = wake.nap;
            for _ in 0..hz / 4 {
                let next = m.advance(
                    -800.,
                    350.,
                    SCREEN,
                    1. / hz as f64,
                    1.,
                    &opt,
                    0,
                    0,
                    false,
                    false,
                );
                assert!((0.0..=7. / hz as f64).contains(&(last - next.nap)));
                last = next.nap;
            }
            assert_eq!(last, 0.);
        }
    }

    #[test]
    fn tail_carries_momentum_at_launch_braking_and_on_a_turn() {
        let opt = Options::default();
        for hz in RATES {
            let dt = 1. / hz as f64;
            let mut motion = Motion::new();
            let mut p = motion.advance(-1590., 350., SCREEN, dt, 1., &opt, 0, 0, false, false);
            let (mut launch, mut braking, mut bank) = (0_f32, 0_f32, 0_f32);
            for tick in 0..7 * hz {
                let y = if tick < hz { 350. } else { 840. };
                let prev = p;
                p = motion.advance(-450., y, SCREEN, dt, 1., &opt, 0, 0, false, false);
                launch = launch.max(p.tail_load);
                braking = braking.min(p.tail_load);
                bank = bank.max(p.tail_sway.abs());
                assert!((prev.tail_load - p.tail_load).abs() < 20. * dt as f32);
                assert!(p.tail_load.abs() <= 1. && p.tail_sway.abs() <= 1.);
            }
            assert!(
                launch > 0.55 && braking < -0.38 && bank > 0.13,
                "{hz}Hz: launch {launch}, braking {braking}, bank {bank}"
            );
            assert!(p.tail_load.abs() + p.tail_sway.abs() < 0.001);
        }
    }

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
                for i in 0..5 * hz {
                    let t = (i + 1) as f64 * dt;
                    let p = motion.advance(-510., 350., SCREEN, dt, 1., &opt, 0, 0, false, false);
                    let speed = length(p.x - previous.x, p.y - previous.y) / dt;
                    let gap = length(p.x + 510., p.y - 350.);
                    assert!(speed < 338., "{hz} Hz, resume={resume}: {speed}");
                    if i == 0 {
                        assert!(speed < 1. && motion.chasing());
                    }
                    if t <= 0.10 {
                        crouch = crouch.max(p.squash);
                        assert!(gap > 960.);
                    }
                    if (0.52..2.86).contains(&t) {
                        assert!(
                            p.run > 0.95 && (325.0..338.0).contains(&speed),
                            "{hz} {t} {speed}"
                        );
                    }
                    if t > 2.94 {
                        landing = landing.max(p.squash);
                    }
                    peak = peak.max(speed);
                    min_gap = min_gap.min(gap);
                    if !motion.chasing() {
                        stopped.get_or_insert(t);
                    }
                    previous = p;
                }
                eprintln!("1000px at {hz} Hz, resumed={resume}, peak={peak:.2}, gap={min_gap:.2}, stop={stopped:?}");
                assert!(peak > 330. && crouch > 0.35 && landing > 0.18);
                assert!((42.0..47.1).contains(&min_gap));
                assert!((3.42..3.98).contains(&stopped.unwrap()));
                assert!((length(previous.x + 510., previous.y - 350.) - 47.).abs() < 0.15);
                assert!(previous.run < 0.01);
            }
        }
    }

    #[test]
    fn reversal_keeps_momentum_then_banks_and_runs_back() {
        for hz in RATES {
            let dt = 1. / hz as f64;
            for response in [0, 70, 100] {
                let opt = Options {
                    response,
                    ..Options::default()
                };
                let mut m = Motion::new();
                let mut p = m.advance(-1500., 430., SCREEN, dt, 1., &opt, 0, 0, false, false);
                for _ in 0..hz {
                    p = m.advance(-170., 430., SCREEN, dt, 1., &opt, 0, 0, false, false);
                }
                let origin = p.x;
                let mut ahead = 0_f64;
                let mut bank = 0_f64;
                let mut last_v = (m.pursuit.vx, m.pursuit.vy);
                for i in 0..hz * 5 {
                    let prev = p;
                    p = m.advance(-1770., 480., SCREEN, dt, 1., &opt, 0, 0, false, false);
                    let vel = (m.pursuit.vx, m.pursuit.vy);
                    let accel = length(vel.0 - last_v.0, vel.1 - last_v.1) / dt;
                    assert!(accel <= 1641. && (p.x - prev.x).hypot(p.y - prev.y) <= 385. * dt);
                    assert!(wrap(p.face - prev.face).abs() <= 9.21 * dt);
                    assert!((0.0..=4.36 * dt).contains(&(wrap(p.step - prev.step) / TAU)));
                    if i == 0 {
                        assert!(vel.0 > 150. && p.x > origin);
                    }
                    ahead = ahead.max(p.x - origin);
                    bank = bank.max(p.bank.abs());
                    last_v = vel;
                }
                assert!(
                    (18.0..65.0).contains(&ahead) && bank > 0.25,
                    "{hz} Hz response={response} ahead={ahead} bank={bank}"
                );
                assert!(!m.chasing() && (p.x + 1770.).hypot(p.y - 480.) < 48.);
            }
        }
    }

    #[test]
    fn short_adjustments_and_a_paused_clock_cannot_skip_a_stride() {
        for hz in RATES {
            let dt = 1. / hz as f64;
            let mut m = Motion::new();
            let opt = Options {
                response: 100,
                ..Default::default()
            };
            let mut last = m.advance(-1300., 500., SCREEN, dt, 1., &opt, 0, 0, false, false);
            for i in 0..hz * 3 {
                let x = if i < hz { -1254. } else { -200. };
                let elapsed = if i == hz + hz / 2 { 4. } else { dt };
                let p = m.advance(x, 500., SCREEN, elapsed, 1., &opt, 0, 0, false, false);
                let moved = (last.x - p.x).hypot(last.y - p.y);
                assert!(moved <= 385. * elapsed.min(1. / 24.), "{i}: {moved}");
                last = p;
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
            for i in 1..=hz * 7 {
                let t = i as f64 * dt;
                let x = -1300. + 4000. * t.min(0.45);
                let b = if x < 0. { SCREEN } else { next };
                let p = m.advance(x, 400., b, dt, 1., &opt, 0, 0, false, false);
                greatest = greatest.max(x - p.x);
                assert!(length(p.x - previous.x, p.y - previous.y) < 338. * dt);
                if (0.33..0.40).contains(&t) {
                    assert!(x > 0. && p.x < 0. && m.chasing());
                }
                previous = p;
            }
            assert!(
                greatest > 1600. && !m.chasing(),
                "{hz} {greatest} {}",
                m.pose.x
            );
            assert!((previous.x - 453.).abs() < 1.);
            for _ in 0..hz * 6 {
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
            for (speed, expected) in [(85., 1.4), (270., 3.17), (650., 3.76)] {
                let mut m = Motion::new();
                let mut cycles = 0.;
                let mut last = 0.;
                for i in 0..=2 * hz {
                    let x = -1660. + (speed * i as f64 * dt).round();
                    let p = m.advance(x, 400., SCREEN, dt, 1., &opt, 0, 0, false, false);
                    if i > hz {
                        let increment = wrap(p.step - last) / TAU;
                        assert!((0.0..=4.35 * dt).contains(&increment));
                        cycles += increment;
                    }
                    last = p.step;
                }
                assert!(
                    (cycles - expected).abs() < 0.1,
                    "{hz} Hz, {speed}: {cycles}"
                );
                assert!(
                    (m.pose.speed - speed.min(336.6)).abs() < 8.,
                    "{}",
                    m.pose.speed
                );
                let x = -1660. + 2. * speed;
                for _ in 0..hz * 4 {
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
    fn near_pointer_noise_and_slow_approach_do_not_launch_a_dodge() {
        for hz in RATES {
            let dt = 1. / hz as f64;
            for distance in [-13, 12] {
                let opt = Options {
                    distance,
                    ..Options::default()
                };
                let gap = (35 + distance) as f64;
                let mut m = Motion::new();
                let x = -720. - gap;
                m.resume_from(Pose {
                    x,
                    y: 450.,
                    scale: 1.,
                    ..Default::default()
                });
                for i in 0..3 * hz {
                    let noise = [0., -2., 1., -1.][i as usize % 4];
                    let p = m.advance(
                        -720. + noise,
                        450.,
                        SCREEN,
                        dt,
                        1.,
                        &opt,
                        0,
                        0,
                        false,
                        false,
                    );
                    assert_eq!((p.x, p.y, p.lift, p.run), (x, 450., 0., 0.));
                    assert!(!m.chasing());
                }
                let shift_total = m.quiet_radius() + 3.;
                for i in 0..hz {
                    let shift = (45. * i as f64 * dt).round().min(shift_total);
                    let p = m.advance(
                        -720. - shift,
                        450.,
                        SCREEN,
                        dt,
                        1.,
                        &opt,
                        0,
                        0,
                        false,
                        false,
                    );
                    assert_eq!((p.lift, p.dizzy), (0., 0.));
                    assert!(p.spine.abs() < 0.05 && p.speed < 60.);
                }
                // A sustained movement still reaches the follower, even
                // when every individual sample was below the quiet band.
                assert!(m.pose.x < x - 3.);
                // Backing away is slower than running forward. After the
                // pointer stops, the remaining gap must close monotonically.
                for _ in 0..hz * 3 {
                    let before = m.pose.x;
                    let p = m.advance(
                        -720. - shift_total,
                        450.,
                        SCREEN,
                        dt,
                        1.,
                        &opt,
                        0,
                        0,
                        false,
                        false,
                    );
                    assert!(p.x <= before + 1e-6 && p.x >= x - shift_total - 0.1);
                    assert_eq!(p.lift, 0.);
                }
                assert!(
                    m.pose.x < x - shift_total + 4.,
                    "{hz} Hz, gap={gap}, dx={}",
                    m.pose.x - x
                );
            }
        }
    }

    #[test]
    fn a_short_backstep_never_kicks_forward_or_speeds_up_at_touchdown() {
        // Isolate a closing approach from the separate fly-by dodge.
        let opt = Options {
            gestures: false,
            ..Default::default()
        };
        for hz in RATES {
            let mut m = Motion::new();
            m.resume_from(Pose {
                x: -900.,
                y: 450.,
                scale: 1.,
                ..Default::default()
            });
            let dt = 1. / hz as f64;
            let mut prev = m.advance(-853., 450., SCREEN, dt, 1., &opt, 0, 0, false, false);
            let mut last = 0.;
            for i in 1..=2 * hz {
                let p = m.advance(-888., 450., SCREEN, dt, 1., &opt, 0, 0, false, false);
                let speed = (prev.x - p.x) / dt;
                assert!(speed >= -1e-6, "{hz}Hz, frame {i} reversed by {speed}");
                if prev.x <= -915. {
                    assert!(speed <= last + 1e-6, "{hz}Hz, {last} to {speed}");
                }
                last = speed;
                prev = p;
            }
            assert!(m.settled() && (-935.1..-933.).contains(&prev.x));
        }
    }

    #[test]
    fn switching_monitors_by_a_single_pixel_releases_the_previous_footing() {
        let opt = Options::default();
        let next = Bounds {
            left: 0.,
            right: 1920.,
            ..SCREEN
        };
        for hz in RATES {
            let dt = 1. / hz as f64;
            let mut m = Motion::new();
            for _ in 0..3 * hz {
                m.advance(-1., 450., SCREEN, dt, 1., &opt, 0, 0, false, false);
            }
            assert!(m.settled() && m.pose.x < -26.);
            let mut last = m.pose;
            for i in 0..3 * hz {
                let p = m.advance(0., 450., next, dt, 1., &opt, 0, 0, false, false);
                if i == 0 {
                    assert!(m.chasing() && !m.settled());
                }
                assert!(length(p.x - last.x, p.y - last.y) < 338. * dt);
                last = p;
            }
            assert!(m.settled() && m.pose.x > 26.);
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
            assert!(
                p.run > 0.95 && (-1010.0..-885.0).contains(&p.x),
                "{hz} {p:?}"
            );
            for _ in 0..17 * hz {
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
            for _ in 0..hz * 3 {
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
                m.resume_from(Pose {
                    x: -direction * 58.75,
                    y: 0.,
                    scale: 1.25,
                    face: if direction > 0. { 0. } else { PI },
                    ..Default::default()
                });
                let dt = 1.0 / hz as f64;
                let mut launches = 0;
                let (mut height, mut top, mut landing) = (0.0_f64, 0.0_f64, 0.0_f64);
                for i in -hz..hz {
                    let t = i as f64 * dt;
                    let x = (direction * 840.0 * if i < 0 { 0. } else { -t.min(0.27) })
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
                    // A fast cursor can fly through the pet before its paws
                    // leave the floor. The desktop mask protects the hotspot.
                    // The body must stay on the original side of the screen.
                    if t < 0.3 {
                        assert!((p.x + direction * 58.75).abs() < 1.);
                    }
                    if (0.22..0.35).contains(&t) {
                        assert!(length(p.x - x, p.y) > 50.);
                    }
                    if t > 0.39 && t < 0.5 {
                        assert_eq!(p.lift, 0.0);
                    }
                }
                assert_eq!(launches, 1);
                assert!(
                    height > 0.94 && top > 45.0 && landing > 0.65,
                    "{hz} {height} {top} {landing}"
                );
            }
        }
    }

    #[test]
    fn dragging_back_and_forth_is_not_a_shake_but_a_sustained_pull_turns() {
        let opt = Options {
            distance: -13,
            ..Options::default()
        };
        for hz in [30, 60, 144, 240] {
            let dt = 1. / hz as f64;
            let mut m = Motion::new();
            let mut turn = 0.;
            for i in 0..3 * hz {
                let x = -720. + 48. * (i as f64 * dt * 2. * TAU).sin();
                let last = m.pose.spine;
                let p = m.advance(x, 450., SCREEN, dt, 1., &opt, 0, 0, true, false);
                assert_eq!((p.dizzy, p.lift), (0., 0.));
                if i > hz / 4 {
                    turn += wrap(p.spine - last).abs();
                }
            }
            assert!(turn < 1., "{hz} Hz: {turn} radians");
            for _ in 0..hz {
                m.advance(-1200., 450., SCREEN, dt, 1., &opt, 0, 0, true, false);
            }
            assert!(m.pose.spine.cos() < -0.9 && m.pose.x < -820.);
            let released = m.advance(-600., 450., SCREEN, dt, 1., &opt, 0, 0, false, false);
            assert_eq!((released.dizzy, released.lift), (0., 0.));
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
