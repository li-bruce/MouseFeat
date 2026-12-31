//! Four-legged locomotion shared by the desktop and 3D training renderer.
use crate::model::Pose;
use std::f32::consts::{PI, TAU};

pub(crate) fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

// Both renderers sample the same feet against a fixed ground plane. The head
// moves first in a turn, followed by the chest, the hips and finally the tail.
pub(crate) struct Stride {
    phase: f32,
    hind_phase: f32,
    length: f32,
    contact: f32,
    pub(crate) gallop: f32,
    pub(crate) extension: f32,
    pub(crate) bank: f32,
    pub(crate) bob: f32,
}

pub(crate) struct Footfall {
    pub(crate) reach: f32,
    pub(crate) lift: f32,
    pub(crate) fold: f32,
}

impl Stride {
    pub(crate) fn new(p: &Pose, run: f32) -> Self {
        let phase = p.step as f32;
        // Walk -> two-beat diagonal trot -> paired, slightly staggered gallop.
        // Move the contacts on a single clock so a speed change never restarts a leg.
        let trot = smooth((p.speed as f32 - 52.) / 48.);
        let gallop = smooth((p.speed as f32 - 145.) / 115.) * run;
        // Clamp only outside the walking/running range. During slow settling
        // the cadence falls to zero, and a dodge can exceed running speed.
        let speed = p.speed.clamp(24., 400.);
        let length = (speed / crate::motion::cadence(speed)) as f32;
        let bank = p.bank as f32 * run;
        let extension = -phase.sin() * gallop;
        // Two weight transfers per cycle, with higher clearance during
        // extended flight. The head bobs less than the shoulders and pelvis.
        let bounce =
            (phase * 2. - 0.25).cos() * (1.94 * gallop - 0.70) - 0.78 - 0.5 * gallop - extension;
        Self {
            phase,
            hind_phase: PI - 0.72 * (1. - trot) - 0.21 * gallop,
            length,
            contact: 0.55 - 0.11 * trot - 0.23 * gallop,
            gallop,
            extension,
            bank,
            bob: run * bounce,
        }
    }

    pub(crate) fn foot(&self, rear: bool, side: f32) -> Footfall {
        // At speed the lead and trailing feet arrive a little apart,
        // leaving two short aerial phases.
        let offset = PI * 0.5 * (1. - self.gallop) + 0.38 * self.gallop;
        let hind = if rear { self.hind_phase } else { 0. };
        let phase = (self.phase + side * offset + hind) / TAU;
        let half = self.contact * 0.5;
        let u = (phase + half).rem_euclid(1.) - half;
        let swing = ((u - half) / (1. - self.contact)).max(0.);
        // The foot travels backwards exactly one body displacement while
        // planted. Cubic recovery matches that velocity at lift-off and landing.
        let lift = (4. * swing * (1. - swing)).powi(2);
        // The shorter support phase would paradoxically make a running cat
        // take smaller steps. Sweep back then forward in flight only. Both
        // displacement and its derivative still vanish at either contact.
        let sweep = 18. * self.gallop * lift * (2. * swing - 1.);
        let reach = self.length * (smooth(swing) - u) + sweep;
        Footfall {
            reach: reach * (1. - 0.12 * self.bank * side),
            lift,
            fold: lift * (1. - swing) * self.gallop,
        }
    }
}
