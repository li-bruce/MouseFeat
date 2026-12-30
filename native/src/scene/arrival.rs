//! A one-shot at the end of a real pursuit. Unlike the idle clock this
//! cannot wake a sleeping scene or re-arm itself by moving a drawn paw.
use super::{leisure::Dice, Motion, Options, Pose};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Trick {
    Pounce,
    Spin,
    Probe,
}

#[derive(Default)]
pub(super) struct Arrival {
    dice: Dice,
    distance: f64,
    still: f64,
    waiting: f64,
    interrupted: bool,
}

impl Arrival {
    // The standalone WebAssembly player has no system clock. Its host
    // supplies one seed per instance, never one per frame.
    #[allow(dead_code)]
    pub(super) fn seeded(seed: u32) -> Self {
        Self {
            dice: Dice::seeded(seed),
            distance: 0.,
            still: 0.,
            waiting: 0.,
            interrupted: false,
        }
    }

    pub(super) fn clear(&mut self) {
        self.distance = 0.;
        self.still = 0.;
        self.waiting = 0.;
        self.interrupted = false;
    }

    pub(super) fn interrupt(&mut self, chasing: bool) {
        self.clear();
        // Don't convert the last strides of a drag or wheel burst into
        // an unsolicited second command after the button is released.
        self.interrupted = chasing;
    }

    pub(super) fn pending(&self) -> bool {
        self.distance >= 32.
    }

    pub(super) fn sample(
        &mut self,
        motion: &Motion,
        p: &Pose,
        opt: &Options,
        dt: f64,
    ) -> Option<Trick> {
        let dt = dt.clamp(0., 1. / 24.);
        if opt.arrival_pounce_weight <= 0
            && opt.arrival_spin_weight <= 0
            && opt.arrival_probe_weight <= 0
        {
            self.clear();
            return None;
        }
        if self.interrupted {
            self.interrupted = motion.chasing();
            return None;
        }
        // Measured in pet units, independent of DPI and monitor refresh.
        // A tiny redirection, pass above the pointer or a still pose at
        // startup must never be sufficient to earn another gesture.
        if motion.chasing() {
            if p.speed > 55. {
                self.distance += p.speed * dt;
            }
            self.still = 0.;
            self.waiting = 0.;
            return None;
        }
        // Drop stale events when a user continues slowly steering a cat.
        // Never hold the renderer at full refresh indefinitely.
        self.waiting += dt;
        if !self.pending() || p.nap > 0. || self.waiting > 1.25 {
            self.clear();
            return None;
        }
        if !motion.settled() || p.speed > 6. || p.run > 0.025 {
            self.still = 0.;
            return None;
        }
        self.still += dt;
        if self.still < 0.12 {
            return None;
        }
        self.clear();
        let pool = [
            opt.arrival_pounce_weight,
            opt.arrival_spin_weight,
            opt.arrival_probe_weight,
        ]
        .map(|w| w.clamp(0, 10) as u32);
        let i = self.dice.draw(&pool)?;
        Some([Trick::Pounce, Trick::Spin, Trick::Probe][i])
    }
}
