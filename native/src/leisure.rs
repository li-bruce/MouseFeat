//! Idle behavior is a separate clock, not a movement command. It asks the
//! existing timer for one wake-up and never advances the follower itself.
//! The desktop and workshop feed this scheduler monotonic seconds.
use crate::model::{Options, Pose, STATES};
use std::f64::consts::{PI, TAU};

pub const FIRST: usize = 11;
pub const DURATIONS: [f64; 4] = [2.4, 2.0, 2.4, 1.6];
pub fn slot(state: &str) -> Option<usize> {
    match state {
        "look" => Some(FIRST),
        "stretch" => Some(FIRST + 1),
        "groom" => Some(FIRST + 2),
        "play" => Some(FIRST + 3),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub delay: f64,
    pub interval: f64,
    weights: [u32; 4],
}
impl Rules {
    pub fn from_options(opt: &Options, manual: bool) -> Self {
        Self {
            delay: if manual {
                0.36
            } else {
                opt.free_delay.clamp(2, 120) as f64
            },
            interval: opt.free_interval.clamp(3, 120) as f64,
            weights: [
                opt.look_weight,
                opt.stretch_weight,
                opt.groom_weight,
                opt.play_weight,
            ]
            .map(|w| w.clamp(0, 10) as u32),
        }
    }
}

#[derive(Clone, Copy)]
struct Action {
    index: usize,
    started: f64,
    length: f64,
}
pub struct Schedule {
    rng: u32,
    prev: Option<usize>,
    settings: Option<Rules>,
    deadline: Option<f64>,
    active: Option<Action>,
}
impl Default for Schedule {
    fn default() -> Self {
        // Seed once per scene, not once per frame or action.
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.subsec_nanos().max(1));
        Self {
            rng: seed,
            prev: None,
            settings: None,
            deadline: None,
            active: None,
        }
    }
}
impl Schedule {
    pub fn cancel(&mut self) {
        self.active = None;
        self.deadline = None;
        self.settings = None;
    }
    pub fn deadline(&self) -> Option<f64> {
        self.deadline
    }
    pub fn playing(&self) -> bool {
        self.active.is_some()
    }

    fn choose(&mut self, mut pool: [u32; 4]) -> Option<usize> {
        let mut total: u32 = pool.iter().sum();
        if total == 0 {
            return None;
        }
        if let Some(i) = self.prev {
            if total > pool[i] {
                total -= pool[i];
                pool[i] = 0;
            }
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        let mut ticket = ((self.rng as u64 * total as u64) >> 32) as u32;
        for (i, weight) in pool.into_iter().enumerate() {
            if ticket < weight {
                self.prev = Some(i);
                return Some(i);
            }
            ticket -= weight;
        }
        None
    }

    /// A delayed render starts one clip at the next visible frame. A stalled
    /// window never accumulates a backlog of actions to replay on resume.
    pub fn sample(
        &mut self,
        now: f64,
        rules: Rules,
        duration: impl FnOnce(usize) -> f64,
    ) -> Option<(usize, f64)> {
        if self.settings != Some(rules) {
            self.cancel();
            self.settings = Some(rules);
            self.deadline = rules
                .weights
                .iter()
                .any(|w| *w > 0)
                .then_some(now + rules.delay);
        }
        if let Some(a) = self.active {
            let phase = (now - a.started) / a.length;
            if phase < 1. {
                return Some((a.index, phase.max(0.)));
            }
            self.active = None;
            self.deadline = Some(now + rules.interval);
        }
        if now < self.deadline? {
            return None;
        }
        let index = self.choose(rules.weights)?;
        self.deadline = None;
        self.active = Some(Action {
            index,
            started: now,
            length: duration(index),
        });
        Some((index, 0.))
    }
}

fn ease(u: f64) -> f64 {
    let t = u.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn arc(u: f64, start: f64, end: f64) -> f64 {
    (PI * ((u - start) / (end - start)).clamp(0., 1.))
        .sin()
        .powi(2)
}

/// Fade only the gesture offsets when the pointer moves mid-step. The
/// follower can turn immediately, without snapping a raised paw to ground.
#[derive(Default)]
pub struct Release {
    last: Option<(usize, f64, f64)>,
}
impl Release {
    pub fn remember(&mut self, index: usize, phase: f64, now: f64) {
        self.last = Some((index, phase, now));
    }
    pub fn playing(&self) -> bool {
        self.last.is_some()
    }
    pub fn settle(&mut self, p: &mut Pose, now: f64) {
        let Some((index, phase, at)) = self.last else {
            return;
        };
        let k = 1. - ease((now - at) / 0.15);
        if k <= 0. {
            self.last = None;
            return;
        }
        let mut next = *p;
        perform(&mut next, index, phase, false);
        let blend = |a: f64, b: f64| a + k * (b - a);
        p.y = blend(p.y, next.y);
        p.nap = blend(p.nap, next.nap);
        p.blink = blend(p.blink, next.blink);
        p.face = blend(p.face, next.face);
        p.spine = blend(p.spine, next.spine);
        p.tail = blend(p.tail, next.tail);
        p.roll = blend(p.roll, next.roll);
        p.lift = p.lift.max(k * next.lift);
        p.squash = p.squash.max(k * next.squash);
        p.lean = blend(p.lean, next.lean);
        if p.hit < k * next.hit {
            p.hit = k * next.hit;
            p.paw = next.paw;
        }
        p.wash = k as f32 * next.wash;
        p.stretch = k as f32 * next.stretch;
    }
}

/// Only the drawn copy is changed. The trajectory and parked anchor never
/// inherit a jumping pose, a turned head or an authored frame's offsets.
pub fn perform(p: &mut Pose, index: usize, phase: f64, authored: bool) {
    p.state = STATES[FIRST + index];
    p.free_phase = phase;
    p.cue = None;
    let w = ease(phase / 0.19) * ease((1. - phase) / 0.20);
    p.nap *= 1. - w;
    p.blink *= 1. - w;
    if authored {
        return;
    }
    let scale = p.scale as f64;
    let sign = if p.face.cos() < 0. { -1. } else { 1. };
    match p.state {
        "look" => {
            // A head turn leads the shoulder, then the tail catches up.
            let glance = |t: f64| 1.1 * ease(t / 0.24) - 1.85 * ease((t - 0.38) / 0.27);
            p.face += w * sign * glance(phase);
            p.spine += w * sign * 0.27 * glance(phase - 0.08);
            p.tail -= w * sign * 0.52 * glance(phase - 0.17);
            p.roll += w * sign * 0.09 * (phase * TAU).sin();
            p.y -= w * scale * 1.6;
            p.blink = p.blink.max(arc(phase, 0.41, 0.50));
        }
        "stretch" => {
            // Raise the hips before sliding both front paws forward.
            p.stretch = (w * ease(phase / 0.38)) as f32;
            p.face += sign * w * 0.36;
            p.y += scale * 3.8 * p.stretch as f64;
            p.squash = 0.43 * w;
            p.tail -= sign * 0.37 * w;
            p.lean = sign * 0.25 * w;
            p.blink = p.blink.max(0.93 * w);
        }
        "groom" => {
            // A bent wrist travels up the cheek twice before being lowered.
            let brush = arc(phase, 0.18, 0.48) + arc(phase, 0.50, 0.83);
            p.wash = (w * (0.48 + 0.52 * brush)) as f32;
            p.roll += w * sign * (0.16 + 0.09 * brush);
            p.face += w * sign * (0.49 - 0.36 * brush);
            p.tail += 0.21 * w * (TAU * phase).sin();
            p.blink = p.blink.max(w * (0.40 + 0.60 * brush));
            p.y += scale * 1.6 * w * (1. - 0.76 * brush);
        }
        "play" => {
            let leap = arc(phase, 0.25, 0.72);
            let coil = arc(phase, 0.05, 0.33) + 0.7 * arc(phase, 0.65, 0.9);
            p.squash = 0.77 * coil;
            p.lift = 0.69 * leap;
            p.y -= scale * (15. * leap - 2. * coil);
            p.face -= sign * 0.61 * w * (1. - ease((phase - 0.51) / 0.16));
            p.hit = arc(phase, 0.35, 0.81);
            p.paw = if sign > 0. { 1 } else { -1 };
            p.lean = sign * 0.65 * w * (phase * TAU).sin();
            p.tail += sign * 0.63 * w * (phase * TAU - 0.73).sin();
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weighted_bag_skips_disabled_actions_and_avoids_repeating() {
        let mut seq = Schedule {
            rng: 17,
            ..Default::default()
        };
        let mut prev = None;
        let mut count = [0; 4];
        for _ in 0..5000 {
            let i = seq.choose([8, 0, 2, 1]).unwrap();
            assert_ne!(Some(i), prev);
            count[i] += 1;
            prev = Some(i);
        }
        assert_eq!(count[1], 0);
        assert!(count[0] > count[2] && count[2] > count[3]);
        for _ in 0..8 {
            assert_eq!(seq.choose([0, 1, 0, 0]), Some(1));
        }
        assert_eq!(seq.choose([0; 4]), None);
    }
    #[test]
    fn a_single_timer_rearms_after_the_clip_and_cancels_on_activity() {
        let mut s = Schedule::default();
        let mut settings = Rules::from_options(&Options::default(), false);
        assert!(s.sample(7., settings, |_| 1.).is_none());
        assert_eq!(s.deadline(), Some(12.));
        let (which, phase) = s.sample(40., settings, |_| 2.).unwrap();
        assert_eq!(phase, 0.);
        assert_eq!(s.deadline(), None);
        assert_eq!(s.sample(41., settings, |_| 0.), Some((which, 0.5)));
        assert!(s.sample(42., settings, |_| 0.).is_none());
        assert_eq!(s.deadline(), Some(51.));
        s.cancel();
        assert!(s.sample(51., settings, |_| 1.).is_none());
        settings.weights = [0; 4];
        assert!(s.sample(54., settings, |_| 1.).is_none());
        assert_eq!(s.deadline(), None);
    }

    #[test]
    fn interrupt_while_airborne_moves_the_target_without_a_visual_jump() {
        let mut visual = Release::default();
        visual.remember(3, 0.485, 1.);
        let mut offsets = Vec::new();
        for i in 0..=10 {
            let mut p = Pose {
                x: i as f64 * 3.,
                scale: 1.,
                ..Default::default()
            };
            visual.settle(&mut p, 1. + i as f64 / 60.);
            assert_eq!(p.x, i as f64 * 3.);
            offsets.push(p.y);
        }
        assert!(offsets[0] < -14. && offsets[10] == 0. && !visual.playing());
        for w in offsets.windows(2) {
            assert!((0.0..3.0).contains(&(w[1] - w[0])));
        }
    }
    #[test]
    fn all_four_moves_begin_and_end_at_rest_and_run_once() {
        for i in 0..4 {
            for u in [0., 1.] {
                let mut p = Pose {
                    scale: 1.,
                    face: 0.5,
                    ..Default::default()
                };
                perform(&mut p, i, u, false);
                for v in [
                    p.y,
                    p.face - 0.5,
                    p.spine,
                    p.roll,
                    p.hit,
                    p.lift,
                    p.squash,
                    p.tail,
                    p.wash as f64,
                    p.stretch as f64,
                ] {
                    assert!(v.abs() < 1e-6);
                }
            }
        }
    }
}
