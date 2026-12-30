//! Artwork in skull coordinates. Eyes follow the curvature of the head
//! through a full turn, including the far eye disappearing at the horizon.
use super::V;

#[derive(Clone, Copy)]
pub(super) struct Face {
    pub(super) open: f32,
    pub(super) look: (f32, f32),
    pub(super) iris: V,
    pub(super) slit: bool,
}

impl Face {
    #[inline]
    pub(super) fn pigment(self, point: V) -> Option<u32> {
        let V(x, y, z) = point;
        if z < 0.43 || !(-0.39..0.55).contains(&y) {
            return None;
        }
        // The local tangent frame is mirrored at the nose. Projecting a
        // ring onto each hemisphere leaves a narrow, even luminous edge.
        let u = (0.902 * x.abs() - 0.432 * z) * 3.0;
        if u.abs() > 1. {
            return None;
        }
        let round = 1. - u * u;
        let lid = 0.22 * (1. - self.open) * round;
        let v = (y - 0.092) * 2.71 - lid;
        let ry = 0.112 + 0.888 * self.open;
        let v = v / ry;
        if v * v > round {
            return None;
        }
        let iris = self.iris + V(40., 20., 14.) * v;
        // Keep the iris and lids attached to the skull. Vertical pupil
        // travel is in lid space so it diminishes naturally while blinking.
        let px = u + 0.026 - self.look.0 * x.signum();
        let py = v + 0.04 - self.look.1;
        let pupil = px * px * if self.slit { 5.8 } else { 1. } + py * py;
        let c = if pupil >= 0.67 * (self.open * 4.).min(1.) {
            iris
        } else {
            let hx = u * x.signum() + 0.29;
            let hy = v + 0.35;
            if hx * hx + hy * hy < 0.044 {
                V(255., 255., 249.)
            } else if (hx - 0.54).powi(2) + (hy - 0.66).powi(2) < 0.009 {
                V(220., 238., 235.)
            } else {
                V(6., 6., 12.) + V(9., 8., 12.) * (0.6 - v).max(0.)
            }
        };
        // As the lids meet the luminous ring gives way to a dark crease.
        let c = c.mix(V(7., 6., 12.), (1. - 6. * self.open).max(0.));
        Some(u32::from_le_bytes([c.0 as u8, c.1 as u8, c.2 as u8, 255]))
    }
}
