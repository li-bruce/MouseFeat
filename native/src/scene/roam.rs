//! A desktop outing owns the visible ground position until the user returns.
//! Keep the real pointer separate: feeding a virtual target into Motion would
//! manufacture clicks, arrivals, and a second chase at the end of each walk.
use super::{chase, leisure::Dice, reading, Action, Appearance, Bounds, Input, Pose, Rest, Scene};
use crate::motion::{cadence, gait_weight, quiet_radii};
use std::f64::consts::{PI, TAU};
#[path = "roam/hide.rs"]
pub(super) mod hide;
#[path = "roam/icons.rs"]
mod icons;
use hide::IconPlay;

type Point = (f64, f64);

fn ease(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn arc(from: f64, to: f64) -> f64 {
    (to - from).sin().atan2((to - from).cos())
}

#[derive(Default)]
pub(super) struct Outings {
    pub enabled: bool,
    rng: Dice,
    next: Option<f64>,
    // Keep the foreground exclusion even after curiosity expires.
    obstacle: Option<Bounds>,
    dialog: Option<f64>,
    interest_until: f64,
    cooldown: f64,
    // The original mouse position is fixed for the entire series of walks.
    anchor: Option<Point>,
    leaving: f64,
    step: Option<Leg>,
    icon: Option<IconPlay>,
    probe: Option<icons::Probe>,
    icon_after: f64,
    stopped: f64,
}

impl Outings {
    pub fn reset(&mut self) {
        self.obstacle = None;
        self.stop();
    }

    fn stop(&mut self) {
        self.anchor = None;
        self.leaving = 0.;
        self.next = None;
        self.dialog = None;
        self.step = None;
        self.icon = None;
        self.probe = None;
    }

    pub fn deadline(&self) -> Option<f64> {
        if self.walking() {
            return None;
        }
        self.dialog.or(self.next)
    }

    pub fn away(&self) -> bool {
        self.anchor.is_some()
    }
    pub fn walking(&self) -> bool {
        self.step.is_some() || self.icon.is_some()
    }
    pub(super) fn mask_icon(&self, s: &mut tiny_skia::PixmapMut<'_>, left: i32, top: i32) {
        if let Some(play) = &self.icon {
            play.mask(s, left, top);
        }
    }
    pub fn pending_exit(&self) -> bool {
        self.leaving > 0.
    }

    fn departed(&mut self, f: Input, radii: Point, dt: f64) -> bool {
        let Some((x, y)) = self.anchor else {
            return false;
        };
        let d = (x - f.x as f64).hypot(y - f.y as f64);
        self.leaving = if d > radii.0 {
            self.leaving + dt.min(0.05)
        } else {
            0.
        };
        d > radii.1 || self.leaving >= 0.15
    }
}

struct Leg {
    start: Pose,
    delta: Point,
    bearing: f64,
    elapsed: f64,
    turn: f64,
    duration: f64,
    hop: f64,
    curious: bool,
    velocity: Point,
}

impl Leg {
    /// Evaluate a small fan of rays against one shared local image. Reject
    /// the entire leg if a single footprint would cover text or the cursor.
    fn choose(
        p: Pose,
        f: Input,
        dialog: Option<Bounds>,
        dice: &mut Dice,
        clear: impl Fn(f64, f64, f64) -> bool,
    ) -> Option<Self> {
        let s = f64::from(p.scale);
        let b = f.bounds;
        let aim = if let Some(rect) = dialog {
            ((rect.top + rect.bottom) * 0.5 - p.y).atan2((rect.left + rect.right) * 0.5 - p.x)
        } else {
            p.spine + (dice.below(181) as f64 - 90.) * PI / 180.
        };
        let style = if dialog.is_some() { 0 } else { dice.below(6) };
        let wanted = (92. + dice.below(121) as f64) * s;
        let gap = (28. * s + 13. * f.dpi as f64)
            .min((p.x - f.x as f64).hypot(p.y - f.y as f64))
            .max(19. * s + 15. * f.dpi as f64);
        let safe = |x: f64, y: f64, angle: f64| {
            let pad = 34. * s;
            x >= b.left + pad
                && x <= b.right - pad
                && y >= b.top + pad
                && y <= b.bottom - pad
                && (x - f.x as f64).hypot(y - f.y as f64) >= gap
                && clear(x, y, angle)
        };
        for i in 0..if dialog.is_some() { 7 } else { 16 } {
            let offset = ((i + 1) / 2) as f64 * if i % 2 == 0 { -1. } else { 1. };
            let bearing = aim + offset * PI / 8.;
            let (dy, dx) = bearing.sin_cos();
            let yaw = arc(p.spine, bearing);
            // A long tail sweeps the inside of a turn before the first step.
            if !(1..=4).all(|n| clear(p.x, p.y, p.spine + yaw * n as f64 / 4.)) {
                continue;
            }
            let short = (42. * s).min(152.);
            for distance in [wanted, wanted * 0.66, (wanted * 0.4).max(short), short] {
                let hop = if style == 5 && distance >= 64. * s {
                    17. * s
                } else {
                    0.
                };
                let n = (distance / (10. * s)).ceil() as i32;
                let delta = (dx * distance, dy * distance);
                if !(1..=n).all(|k| {
                    let t = k as f64 / n as f64;
                    let x = p.x + delta.0 * t;
                    let y = p.y + delta.1 * t;
                    safe(x, y, bearing) && (hop == 0. || safe(x, y - hop, bearing))
                }) {
                    continue;
                }
                let pace = if style >= 4 {
                    270.
                } else {
                    84. + dice.below(33) as f64
                };
                return Some(Self {
                    start: p,
                    delta,
                    bearing,
                    hop,
                    elapsed: 0.,
                    turn: 0.22 + 0.18 * yaw.abs() + 0.28 * p.nap,
                    duration: (1.5 * distance / (s * pace)).max(0.56),
                    curious: dialog.is_some(),
                    velocity: (0., 0.),
                });
            }
        }
        // No safe approach (for instance a dialog beside the pointer).
        // Only glance, without rotating the body into an unchecked area.
        dialog.map(|_| Self {
            start: p,
            delta: (0., 0.),
            bearing: aim,
            hop: 0.,
            elapsed: 0.,
            turn: 0.42,
            duration: 0.1,
            curious: true,
            velocity: (0., 0.),
        })
    }

    fn advance(&mut self, p: &mut Pose, dt: f64) -> bool {
        self.elapsed += dt;
        let a = self.start;
        let age = self.elapsed;
        let u = ((age - self.turn) / self.duration).clamp(0., 1.);
        let t = ease(u);
        let drive = 6. * u * (1. - u) / self.duration;
        self.velocity = (self.delta.0 * drive, self.delta.1 * drive);
        let speed = self.velocity.0.hypot(self.velocity.1) / f64::from(a.scale);
        let step = p.step + TAU * cadence(speed) * dt;
        let lift = if self.hop > 0. {
            (PI * u).sin().powi(2)
        } else {
            0.
        };
        let glance = self.delta == (0., 0.);
        let rotate = |angle, lag| {
            if glance {
                return angle;
            }
            angle + arc(angle, self.bearing) * ease((age - lag) / (self.turn - lag))
        };
        let nap = a.nap * (1. - ease(age / 0.28));
        *p = Pose {
            x: a.x + self.delta.0 * t,
            y: a.y + self.delta.1 * t - self.hop * lift,
            face: rotate(a.face, 0.),
            spine: rotate(a.spine, 0.06),
            tail: rotate(a.tail, 0.13),
            run: gait_weight(speed),
            step: step.rem_euclid(TAU),
            speed,
            lift,
            squash: if self.hop > 0. {
                0.42 * (TAU * u).sin().powi(2) * (1. - lift)
            } else {
                0.
            },
            lean: (u * 2. - 1.) * lift * self.bearing.cos(),
            nap,
            blink: nap,
            pass_age: 1.,
            scale: a.scale,
            time: a.time + age,
            ..Pose::default()
        };
        let stop = age - self.turn - self.duration;
        let watch = if self.curious { 1.85 } else { 0.72 };
        if stop > 0. {
            let w = (PI * (stop / watch).min(1.)).sin().powi(2) as f32;
            if glance {
                p.face += arc(p.face, self.bearing).clamp(-0.28, 0.28) * w as f64;
            }
            p.cat.head_tilt = if self.curious { 0.24 * w } else { -0.10 * w };
            p.cat.tail_sweep = 0.34 * w * (stop * 5.).sin() as f32;
            p.attention.eyes = (self.bearing.cos() as f32 * w * 0.45, -0.24 * w);
        }
        p.state = chase::state(p, false);
        stop >= watch
    }
}

impl Scene {
    pub fn roaming(&self) -> bool {
        self.outings.away()
    }
    pub fn curious(&self) -> bool {
        self.outings.enabled
            && self.opt.free_mode == 1
            && self.opt.curious_enabled
            && !matches!(self.skin, Appearance::Shoal)
    }

    pub fn new_dialog(&mut self, bounds: Option<Bounds>, now: f64) {
        if !self.curious() || self.play.parked {
            return;
        }
        let o = &mut self.outings;
        o.obstacle = bounds;
        o.dialog = None;
        if bounds.is_some() && now >= o.cooldown {
            o.dialog = Some(now + 1.1);
            o.interest_until = now + 5.;
            o.cooldown = now + 16.;
        }
    }

    pub(super) fn outing_pose(&mut self, f: Input, dt: f64, now: f64, event: bool) -> Option<Pose> {
        let touching = self.touch_busy();
        let icons = self.opt.icon_play && matches!(self.skin, Appearance::Model(_));
        let explore = self.opt.wander_enabled || icons;
        let o = &mut self.outings;
        if !o.enabled
            || self.opt.free_mode != 1
            || self.play.parked
            || (!explore && !self.opt.curious_enabled)
            || matches!(self.skin, Appearance::Shoal)
        {
            return None;
        }
        let mut p = self.play.last?;
        let opt = self.play.tuned.as_ref().unwrap_or(&self.opt);
        let interrupted = f.down
            || touching
            || f.wheel != 0
            || f.clicks != 0
            || self.play.action != Action::None
            || self.play.effects.busy()
            || o.icon
                .as_mut()
                .is_some_and(|i| !icons || !i.visible(&p, now));
        if now > o.interest_until {
            o.dialog = None;
        }
        let departed = o.departed(f, quiet_radii(opt, p.scale), dt);
        if interrupted || event || departed {
            if o.away() {
                let v = o
                    .step
                    .as_ref()
                    .map(|l| l.velocity)
                    .or_else(|| o.icon.as_ref().map(|i| i.velocity))
                    .unwrap_or_default();
                self.motion.leave_path(p, v);
                self.play.arrival.clear();
            }
            // Changing foreground may release a reading perch first.
            // Allow that short approach to finish before watching the dialog.
            let incoming = o.dialog.filter(|at| !interrupted && !departed && *at > now);
            o.stop();
            o.dialog = incoming;
            return None;
        }
        if !o.away()
            && (self.motion.chasing()
                || self.play.rest.animating()
                || self.play.rest.target.is_some() && !self.play.rest.resting_at_margin()
                || self.play.arrival.pending()
                || self.cat.active()
                || p.speed > 2.
                || p.lift > 0.
                || self.last_cursor.is_some_and(|q| q != (f.x, f.y)) && !self.motion.settled())
        {
            o.next = None;
            o.probe = None;
            if let Some(at) = &mut o.dialog {
                *at = at.max(now + 0.25);
            }
            return None;
        }
        let interval = self.opt.free_interval.clamp(3, 120) as f64;
        if !o.walking() && o.next.is_none() && explore {
            let delay = self.opt.free_delay.clamp(2, 120) as f64;
            o.next = Some(now + delay + interval * (0.6 + 0.2 * o.rng.below(4) as f64));
        }
        if !o.walking() && o.deadline().is_some_and(|at| now >= at) {
            if self.leisure.playing() || self.release.playing() {
                // Leave an ongoing authored gesture intact, including its release.
                if let Some(at) = &mut o.dialog {
                    *at = now + 0.4;
                } else {
                    o.next = Some(now + 0.4);
                }
            } else {
                let interest = o.dialog.take().and(o.obstacle);
                let try_icon = icons
                    && interest.is_none()
                    && o.obstacle.is_none()
                    && self.play.rest.target.is_none()
                    && self.play.rest.caret.is_none()
                    && now >= o.icon_after;
                if try_icon {
                    match icons::Probe::poll(&mut o.probe, p.x, p.y) {
                        std::task::Poll::Pending => o.next = Some(now + 0.05),
                        std::task::Poll::Ready(Some((desktop, items))) => {
                            o.icon = IconPlay::choose(p, f, desktop, items);
                            if o.icon.is_some() {
                                o.icon_after = now + 30.;
                            }
                        }
                        _ => {}
                    }
                } else {
                    o.probe = None;
                }
                if o.probe.is_none() {
                    o.next = explore.then(|| now + interval * (1.5 + 0.5 * o.rng.below(4) as f64));
                }
                let caret = self.play.rest.caret;
                if o.icon.is_none()
                    && o.probe.is_none()
                    && (self.opt.wander_enabled || interest.is_some())
                {
                    let map = self
                        .play
                        .reading
                        .then(|| reading::walkable(f, &p))
                        .flatten();
                    let blocked = self.play.rest.target.and_then(|r| r.block);
                    let obstacle = o.obstacle;
                    let clear = |x: f64, y: f64, a: f64| {
                        let pad = 34. * p.scale as f64;
                        let outside = |x: f64, y: f64| {
                            obstacle.is_none_or(|r| {
                                x < r.left - pad
                                    || x > r.right + pad
                                    || y < r.top - pad
                                    || y > r.bottom + pad
                            })
                        };
                        outside(x, y)
                            && (obstacle.is_none() || outside(x - pad * a.cos(), y - pad * a.sin()))
                            && caret
                                .is_none_or(|(cx, cy)| (cx as f64 - x).hypot(cy as f64 - y) >= pad)
                            && !blocked.is_some_and(|b| {
                                b.contains(x as i32, y as i32, 20. * p.scale as f64)
                            })
                            && (!self.play.reading
                                || map.as_ref().is_some_and(|test| test(x, y, a)))
                    };
                    o.step = Leg::choose(p, f, interest, &mut o.rng, clear);
                }
                if o.walking() {
                    o.anchor.get_or_insert((f.x as f64, f.y as f64));
                    // A stationary caret isn't evidence of ongoing typing.
                    // Keep it protected and let the next position change wake us.
                    self.play.rest = Rest {
                        caret,
                        ..Default::default()
                    };
                    self.play.arrival.clear();
                    self.leisure.cancel();
                }
            }
        }
        if !o.away() {
            return None;
        }
        let dt = dt.clamp(0., 1. / 24.);
        if o.walking() {
            let done = o.step.as_mut().is_some_and(|leg| leg.advance(&mut p, dt))
                || o.icon.as_mut().is_some_and(|icon| icon.advance(&mut p, dt));
            if done {
                o.step = None;
                o.icon = None;
                o.stopped = now;
                if let Some(next) = &mut o.next {
                    *next = next.max(now + interval);
                }
            }
        } else {
            p.time += dt;
            p.nap = ease((now - o.stopped - self.opt.sleep as f64) / 1.1);
            p.blink = p.nap.max(1. - (p.time % 4.71 - 2.16).abs() / 0.095);
            p.state = chase::state(&p, false);
        }
        self.play.last = Some(p);
        Some(p)
    }
}

#[cfg(test)]
#[test]
fn paths_respect_barriers_and_offer_all_gaits_without_a_teleport() {
    let p = Pose {
        x: 400.,
        y: 300.,
        scale: 1.,
        ..Default::default()
    };
    let f = Input {
        x: 460,
        y: 300,
        dpi: 1.,
        bounds: Bounds {
            left: 0.,
            top: 0.,
            right: 800.,
            bottom: 600.,
        },
        ..Default::default()
    };
    let mut rng = Dice::seeded(913);
    assert!(Leg::choose(p, f, None, &mut rng, |_, _, _| false).is_none());
    let mut styles = [false; 3];
    for _ in 0..64 {
        // The row beyond this narrow text band is clear. Landing there
        // would still be unsafe because the route crosses the band.
        let mut leg =
            Leg::choose(p, f, None, &mut rng, |_, y, _| !(245. ..=265.).contains(&y)).unwrap();
        let mut pose = p;
        let peak = 1.5 * leg.delta.0.hypot(leg.delta.1) / leg.duration;
        styles[if leg.hop > 0. {
            2
        } else {
            usize::from(peak > 120.)
        }] = true;
        for _ in 0..480 {
            let prev = pose;
            let finished = leg.advance(&mut pose, 1. / 60.);
            assert!(pose.y > 265. && (pose.x - prev.x).hypot(pose.y - prev.y) < 6.);
            if finished {
                break;
            }
        }
        assert_eq!(pose.speed, 0.);
    }
    assert!(styles.into_iter().all(|seen| seen));
}
