//! Artwork in skull coordinates. Eyes follow the curvature of the head
//! through a full turn, including the far eye disappearing at the horizon.
use super::V;

#[derive(Clone, Copy)]
pub(super) struct Face {
    pub(super) heitan: bool,
    pub(super) open: f32,
    pub(super) look: (f32, f32),
    pub(super) iris: V,
    pub(super) slit: bool,
}

impl Face {
    // The warm edge of the iris stays on the globe. Catchlights belong
    // to the pupil, so they cannot disappear at the far end of a glance.
    #[inline]
    fn heitan_eye(self, x: f32, y: f32, z: f32) -> Option<u32> {
        let u = (0.895 * x.abs() - 0.446 * z) * 2.98;
        if u.abs() >= 1. {
            return None;
        }
        let curve = 1. - u * u;
        let v =
            ((y - 0.083) * 2.64 - 0.24 * (1. - self.open) * curve) / (0.109 + 0.891 * self.open);
        if v * v > curve {
            return None;
        }
        let px = (u + 0.025) * x.signum() - self.look.0;
        let py = v + 0.053 - self.look.1;
        let pupil = px * px * if self.slit { 5.8 } else { 1. } + py * py;
        let c = if pupil > 0.59 || self.open < 0.1 {
            self.iris + V(21., 39., 45.) * v
        } else if (px + 0.255).powi(2) + (py + 0.29).powi(2) < 0.065 {
            V(255., 255., 251.)
        } else if (px - 0.29).powi(2) + (py - 0.26).powi(2) < 0.013 {
            V(255., 243., 204.)
        } else {
            V(3., 4., 9.) + V(10., 12., 19.) * (0.42 - v).max(0.)
        };
        let light = super::posture::ease((self.open - 0.1) / 0.29);
        let c = V(2., 3., 6.).mix(c, light);
        Some(u32::from_le_bytes([c.0 as u8, c.1 as u8, c.2 as u8, 255]))
    }

    #[inline]
    pub(super) fn pigment(self, point: V) -> Option<u32> {
        let V(x, y, z) = point;
        if z < 0.43 || !(-0.39..0.55).contains(&y) {
            return None;
        }
        if self.heitan {
            return self.heitan_eye(x, y, z);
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
