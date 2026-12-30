//! Shared tail signals. Sample the clock once per pose and send a wave
//! from the base to the tip. A change of direction never swaps sides at ±π.
use crate::model::Pose;

pub(crate) struct Bend {
    /// Yaw of the trailing axis, before local joint deformation.
    pub heading: f32,
    pub hook: f32,
    pub counter: f32,
    pub flick: f32,
    pub wrap: f32,
    wave: [f32; 2],
    pitch: f32,
}

impl Bend {
    pub fn new(p: &Pose, run: f32, bank: f32) -> Self {
        let (idle, follow) = (p.time * 2.37).sin_cos();
        let (step, foot) = p.step.sin_cos();
        let rest = 1. - run;
        let c = p.cat;
        let load = p.tail_load;
        let lift = p.lift as f32;
        let hook = (rest * (1. - 0.63 * lift) - 0.24 * load - 0.14 * c.back + 0.13 * p.stretch)
            .clamp(0., 1.);
        // A brief twitch breaks the pendulum rhythm. The tip also reacts
        // when the paw hesitates, bats a toy, or the cat spots its tail.
        let beat = (p.time * 1.32).sin().max(0.).powi(8) as f32;
        let flick = ((p.time * 8.7).sin() as f32 * (beat * rest + 0.65 * c.coil)
            + 0.56 * (c.back - c.probe)
            + 0.46 * c.bat)
            .clamp(-1., 1.);
        let nap = p.nap as f32;
        Self {
            heading: p.spine as f32 + 0.87 * (p.tail - p.spine).sin() as f32 + c.tail_sweep,
            hook,
            counter: 0.81 * bank + 0.31 * p.tail_sway + 0.6 * p.lean as f32,
            flick,
            wrap: nap * (0.71 + 0.29 * nap),
            wave: [
                idle as f32 * rest + 0.48 * run * step as f32,
                follow as f32 * rest + 0.48 * run * foot as f32,
            ],
            pitch: 0.19 - 0.17 * load + 0.24 * lift - 0.21 * p.squash as f32,
        }
    }

    /// Quadratic travelling bend, evaluated without per-link trigonometry.
    #[inline]
    pub fn wave(&self, u: f32) -> f32 {
        (1. - 2. * u) * self.wave[0] - (4. * u * (1. - u)) * self.wave[1]
    }

    #[inline]
    pub fn elevation(&self, u: f32) -> f32 {
        let arc = u * (1. - u);
        let curl = u * (2.23 + 1.84 * (1. - u) * (1. - 1.34 * u));
        let stream = u * 0.20 + (6.25 * arc - 0.92) * 0.23;
        self.pitch
            + self.hook * curl
            + (1. - self.hook) * stream
            + (0.12 + 0.41 * u) * self.wave(u)
            + 0.52 * self.flick * u * u * u
    }
}
