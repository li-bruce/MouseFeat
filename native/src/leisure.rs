//! Idle behavior is a separate clock, not a movement command. It asks the
//! existing timer for one wake-up and never advances the follower itself.
//! The desktop and workshop feed this scheduler monotonic seconds.
use crate::model::{Options, Pose, STATES};
use std::f64::consts::{PI, TAU};

pub const FIRST: usize = 11;
pub const DURATIONS: [f64; 4] = [2.4, 2.0, 2.4, 1.6];
// Indices 0..4 are the portable frame/GLB slots. Only the two procedural
// cat renderers can request the remaining channels, never an imported mesh.
pub const FOCUS: usize = 7;
const EXTRA: [(&str, f64); 4] = [("arch", 2.25), ("ball", 3.2), ("lick", 2.8), ("focus", 2.6)];
pub const COUNT: usize = DURATIONS.len() + EXTRA.len();
pub fn duration(i: usize) -> f64 {
    DURATIONS
        .get(i)
        .copied()
        .unwrap_or_else(|| EXTRA[i - DURATIONS.len()].1)
}
pub fn slot(state: &str) -> Option<usize> {
    match state {
        "look" => Some(FIRST),
        "stretch" => Some(FIRST + 1),
        "groom" => Some(FIRST + 2),
        "play" => Some(FIRST + 3),
        _ => EXTRA
            .iter()
            .position(|(name, _)| state == *name)
            .map(|i| STATES.len() + i),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub delay: f64,
    pub interval: f64,
    weights: [u32; COUNT],
}
impl Rules {
    pub fn from_options(opt: &Options, manual: bool, cat: bool) -> Self {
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
                if cat { opt.arch_weight } else { 0 },
                if cat { opt.ball_weight } else { 0 },
                if cat { opt.lick_weight } else { 0 },
                if cat && !manual { opt.focus_weight } else { 0 },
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
#[derive(Default)]
pub struct Schedule {
    rng: Dice,
    prev: Option<usize>,
    settings: Option<Rules>,
    deadline: Option<f64>,
    active: Option<Action>,
}
/// Local, allocation-free random draws. Each event group has its own stream.
pub(crate) struct Dice(u32);
impl Default for Dice {
    fn default() -> Self {
        Self::seeded(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.subsec_nanos()),
        )
    }
}
impl Dice {
    pub(crate) fn seeded(seed: u32) -> Self {
        Self(seed.max(1))
    }

    pub(crate) fn below(&mut self, total: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        ((self.0 as u64 * total as u64) >> 32) as u32
    }

    pub(crate) fn draw(&mut self, pool: &[u32]) -> Option<usize> {
        let total: u32 = pool.iter().sum();
        if total == 0 {
            return None;
        }
        let mut ticket = self.below(total);
        for (i, &weight) in pool.iter().enumerate() {
            if ticket < weight {
                return Some(i);
            }
            ticket -= weight;
        }
        None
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

    fn choose(&mut self, mut pool: [u32; COUNT]) -> Option<usize> {
        if let Some(i) = self.prev {
            if pool.iter().sum::<u32>() > pool[i] {
                pool[i] = 0;
            }
        }
        let index = self.rng.draw(&pool)?;
        self.prev = Some(index);
        Some(index)
    }

    /// A delayed render starts at most one clip. Test pointer availability
    /// only when drawing a new action. Falling asleep, or the
    /// hidden follower crossing text, cannot restart the clock of a clip.
    pub fn sample(
        &mut self,
        now: f64,
        rules: Rules,
        can_focus: bool,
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
        let mut pool = rules.weights;
        if !can_focus {
            pool[FOCUS] = 0;
        }
        let Some(index) = self.choose(pool) else {
            self.deadline = Some(now + rules.interval);
            return None;
        };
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
        let k = k as f32;
        p.attention = p.attention.mix(next.attention, k);
        p.cat.head_tilt = k * next.cat.head_tilt;
        p.cat.tail_sweep = k * next.cat.tail_sweep;
        p.cat.arch = k * next.cat.arch;
        p.cat.jaw = k * next.cat.jaw;
        p.cat.lick = k * next.cat.lick;
        p.cat.tongue = k * next.cat.tongue;
        p.cat.ball = k * next.cat.ball;
        p.cat.bat = k * next.cat.bat;
        p.cat.ball_x = next.cat.ball_x;
    }
}

/// Only the drawn copy is changed. The trajectory and parked anchor never
/// inherit a jumping pose, a turned head or an authored frame's offsets.
pub fn perform(p: &mut Pose, index: usize, phase: f64, authored: bool) {
    p.state = STATES
        .get(FIRST + index)
        .copied()
        .unwrap_or_else(|| EXTRA[index - DURATIONS.len()].0);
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
            // The head turns first. Swivel the tail independently of the hips.
            let glance = |t: f64| 1.1 * ease(t / 0.24) - 1.85 * ease((t - 0.38) / 0.27);
            p.face += w * sign * glance(phase);
            p.cat.tail_sweep = (-w * sign * 0.45 * glance(phase - 0.17)) as f32;
            p.cat.head_tilt = (w * sign * 0.09 * (phase * TAU).sin()) as f32;
            p.y -= w * scale * 1.6;
            p.blink = p.blink.max(arc(phase, 0.41, 0.50));
        }
        "stretch" => {
            // Raise the hips before sliding both front paws forward.
            p.stretch = (w * ease(phase / 0.38)) as f32;
            p.face += sign * w * 0.36;
            p.y += scale * 3.8 * p.stretch as f64;
            p.squash = 0.43 * w;
            p.cat.tail_sweep = (-sign * 0.32 * w) as f32;
            p.lean = sign * 0.25 * w;
            p.blink = p.blink.max(0.93 * w);
        }
        "groom" => {
            // A bent wrist travels up the cheek twice before being lowered.
            let brush = arc(phase, 0.18, 0.48) + arc(phase, 0.50, 0.83);
            p.cat.tongue = (arc(phase, 0.10, 0.24) + arc(phase, 0.44, 0.57)) as f32;
            p.wash = (w * (0.48 + 0.52 * brush)) as f32;
            p.cat.head_tilt = (w * sign * (0.16 + 0.09 * brush)) as f32;
            p.face += w * sign * (0.49 - 0.36 * brush);
            p.cat.tail_sweep = (0.18 * w * (TAU * phase).sin()) as f32;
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
            p.cat.tail_sweep = (sign * 0.54 * w * (phase * TAU - 0.73).sin()) as f32;
        }
        "arch" => {
            // Push up through the shoulders, then part the jaws. The tail
            // recovers after the mouth closes, without an airborne jump.
            let tension = ease(phase / 0.29) * ease((1. - phase) / 0.31);
            let call = ease((phase - 0.26) / 0.12) * ease((0.72 - phase) / 0.21);
            p.cat.arch = tension as f32;
            p.cat.jaw = (call * (0.94 + 0.06 * (phase * TAU * 5.).sin())) as f32;
            p.y -= scale * (2.3 * tension + 1.4 * call);
            p.face -= sign * 0.28 * call;
            p.cat.tail_sweep = (sign * 0.38 * w) as f32;
            p.blink = p.blink.max(arc(phase, 0.73, 0.82));
        }
        "ball" => {
            // Four alternating taps. At contact the ball is under the
            // wrist, then exits the paw rapidly and slows near the next paw.
            let stroke = ((phase - 0.17) / 0.22).clamp(0., 3.);
            let side = if stroke.floor() as i32 % 2 == 0 {
                1.
            } else {
                -1.
            };
            let u = stroke.fract();
            let travel = 1. - (1. - u).powf(1.52);
            p.cat.ball_x = (18. * side * (1. - 2. * travel)) as f32;
            p.cat.ball = w as f32;
            p.cat.bat = (0..4)
                .map(|i| {
                    let contact = 0.17 + 0.22 * i as f64;
                    ease((phase - contact + 0.078) / 0.078)
                        * ease((contact + 0.045 - phase) / 0.045)
                })
                .sum::<f64>() as f32;
            p.squash = 0.36 * w;
            p.y += scale * w * (1. + 0.9 * p.cat.bat as f64);
            p.cat.tail_sweep = (sign * 0.31 * w * (TAU * 2.2 * phase).sin()) as f32;
        }
        "lick" => {
            // Chin dips into the bib before each short tongue stroke.
            let dip = arc(phase, 0.10, 0.39) + arc(phase, 0.34, 0.63) + arc(phase, 0.60, 0.90);
            p.cat.lick = (w * (0.72 + 0.28 * dip)) as f32;
            p.cat.tongue =
                (arc(phase, 0.20, 0.34) + arc(phase, 0.44, 0.58) + arc(phase, 0.70, 0.84)) as f32;
            p.blink = p.blink.max(w * (0.55 + 0.45 * dip));
            p.y += scale * 1.6 * dip;
            p.cat.tail_sweep = (0.15 * w * (phase * TAU).sin()) as f32;
        }
        "focus" => {
            // A deliberate fixation, distinct from scanning the room. Even
            // a stationary pointer gets an eye lead, chin dip and tip flick.
            // The head already faces the planted goal. Add the small live
            // correction separately, after sampling the action clock.
            let (dy, dx) = (p.face as f32).sin_cos();
            let lead = (ease(phase / 0.09) * ease((1. - phase) / 0.17)) as f32;
            let intent = (ease((phase - 0.035) / 0.17) * ease((1. - phase) / 0.23)) as f32;
            p.attention.eyes = (0.58 * dx * lead, 0.58 * dy * lead);
            p.attention.head = (0.56 * dx * intent, (0.44 * dy + 0.18) * intent);
            p.attention.tip = lead
                * (0.65 * arc(phase, 0.10, 0.36) - 0.32 * arc(phase, 0.28, 0.53)
                    + 0.23 * arc(phase, 0.60, 0.84)) as f32;
            p.blink = p.blink.max(0.86 * arc(phase, 0.74, 0.84));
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
            rng: Dice(17),
            ..Default::default()
        };
        let mut prev = None;
        let mut count = [0; 4];
        for _ in 0..5000 {
            let i = seq.choose([8, 0, 2, 1, 0, 0, 0, 0]).unwrap();
            assert_ne!(Some(i), prev);
            count[i] += 1;
            prev = Some(i);
        }
        assert_eq!(count[1], 0);
        assert!(count[0] > count[2] && count[2] > count[3]);
        for _ in 0..8 {
            assert_eq!(seq.choose([0, 1, 0, 0, 0, 0, 0, 0]), Some(1));
        }
        assert_eq!(seq.choose([0; COUNT]), None);
    }
    #[test]
    fn a_single_timer_rearms_after_the_clip_and_cancels_on_activity() {
        let mut s = Schedule::default();
        let mut settings = Rules::from_options(&Options::default(), false, true);
        assert!(s.sample(7., settings, true, |_| 1.).is_none());
        assert_eq!(s.deadline(), Some(12.));
        let (which, phase) = s.sample(40., settings, true, |_| 2.).unwrap();
        assert_eq!(phase, 0.);
        assert_eq!(s.deadline(), None);
        assert_eq!(s.sample(41., settings, true, |_| 0.), Some((which, 0.5)));
        assert!(s.sample(42., settings, true, |_| 0.).is_none());
        assert_eq!(s.deadline(), Some(51.));
        s.cancel();
        assert!(s.sample(51., settings, true, |_| 1.).is_none());
        settings.weights = [0; COUNT];
        assert!(s.sample(54., settings, true, |_| 1.).is_none());
        assert_eq!(s.deadline(), None);
    }

    #[test]
    fn focus_requires_a_real_awake_pointer_only_when_drawn() {
        let mut rules = Rules::from_options(&Options::default(), false, true);
        rules.weights = [0; COUNT];
        rules.weights[FOCUS] = 1;
        let mut s = Schedule::default();
        assert!(s.sample(0., rules, false, duration).is_none());
        assert!(s.sample(5., rules, false, duration).is_none());
        assert_eq!(s.deadline(), Some(14.));
        assert_eq!(s.sample(14., rules, true, duration), Some((FOCUS, 0.)));
        assert_eq!(
            s.sample(15., rules, false, duration),
            Some((FOCUS, 1. / 2.6))
        );
        assert_eq!(
            Rules::from_options(&Options::default(), true, true).weights[FOCUS],
            0
        );
        assert_eq!(
            Rules::from_options(&Options::default(), false, false).weights[FOCUS],
            0
        );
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
    fn all_moves_begin_and_end_at_rest_and_run_once() {
        for i in 0..COUNT {
            for u in [0., 1.] {
                let mut p = Pose {
                    scale: 1.,
                    face: 0.5,
                    ..Default::default()
                };
                perform(&mut p, i, u, false);
                assert_eq!(p.attention, Default::default());
                for v in [
                    p.y,
                    p.face - 0.5,
                    p.spine,
                    p.roll,
                    p.hit,
                    p.lift,
                    p.squash,
                    p.tail,
                    p.cat.head_tilt as f64,
                    p.cat.tail_sweep as f64,
                    p.wash as f64,
                    p.stretch as f64,
                ] {
                    assert!(v.abs() < 1e-6);
                }
            }
        }
    }
}
