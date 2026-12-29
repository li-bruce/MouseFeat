//! A compact surface pass for the cat's coat. We keep the foremost surface
//! and round the join only where two depths meet. This is a local fillet in
//! camera space, not a blur of the image. A paw crossing in front of the
//! chest can still hide it. Eyes, collar and whiskers bypass this pass.
use super::{paint, Material, Pixel, Volume, PINK, V};
use crate::model::Pet;

/// Colours are bound when a case is loaded. The surface pass retains the same
/// packed normals for every skin and only varies the final light response.
pub(super) struct Palette {
    shadow: V,
    gain: V,
    pub(super) ear: Material,
    pub(super) iris: V,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            shadow: V(13., 12., 20.),
            gain: V(35., 32., 44.),
            ear: PINK,
            iris: V(194., 215., 117.),
        }
    }
}

fn custom(value: &str, original: u32) -> Option<V> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let rgb = u32::from_str_radix(hex, 16).ok()?;
    (rgb != original).then_some(V(
        (rgb >> 16) as f32,
        ((rgb >> 8) & 255) as f32,
        (rgb & 255) as f32,
    ))
}

impl Pixel {
    // Use the colour slot for a signed normal until the coat is lit. Zero
    // high byte denotes an unlit surface. This keeps the buffer at 8 B/pixel.
    #[inline]
    fn normal(self) -> V {
        let [x, y, z, _] = self.color.to_le_bytes();
        V(x as f32 - 127., y as f32 - 127., z as f32) * (1. / 127.)
    }

    #[inline]
    pub(super) fn surface(&mut self, z: f32, n: V, m: Material, radius: f32) {
        if radius == 0. {
            if z > self.z {
                self.z = z;
                self.color = m.shade(n);
            }
            return;
        }
        let d = z - self.z;
        if d <= -radius {
            return;
        }
        let mut normal = n;
        if d < radius && self.color >> 24 == 0 {
            // Cubic smooth maximum. The weights are its derivatives, so
            // light travels across the fillet with the underlying surface.
            let old = self.normal();
            let k = 1. - d.abs() / radius;
            let w = 0.5 * k * k;
            let (front, back) = if d >= 0. { (n, old) } else { (old, n) };
            normal = front.mix(back, w).unit();
            self.z = z.max(self.z) + radius * k * k * k * (1. / 6.);
        } else if d > 0. {
            self.z = z;
        } else {
            return;
        }
        self.color = u32::from_le_bytes([
            (127.5 + 127. * normal.0) as u8,
            (127.5 + 127. * normal.1) as u8,
            (0.5 + 127. * normal.2) as u8,
            0,
        ]);
    }
}

impl Volume {
    pub fn set_coat(&mut self, pet: &Pet) {
        // Preserve the original ink cat's hand-tuned lighting on a round trip.
        let mut coat = Palette::default();
        if let Some(v) = custom(&pet.body, 0x242431) {
            coat.shadow = v * 0.47 + V(1., 1., 4.);
            coat.gain = v * 0.61 + V(19., 18., 21.);
        }
        if let Some(V(r, g, b)) = custom(&pet.inner, 0xef8e9b) {
            coat.ear = paint(r, g, b, 2.);
        }
        if let Some(v) = custom(&pet.iris, 0xc2eb83) {
            coat.iris = v;
        }
        self.coat = coat;
    }

    pub(super) fn light_coat(&mut self) {
        let [left, top, right, bottom] = self.bounds;
        // Preserve capacity across frames, clear stale spans after a crop.
        self.spans.clear();
        self.spans.resize(self.height, [self.width, 0]);
        let scale = 1. / self.zoom;
        for y in top..bottom {
            let start = y * self.width;
            let row = &mut self.pixels[start + left..start + right];
            let Some(first) = row.iter().position(|px| px.color != 0) else {
                continue;
            };
            let end = row.iter().rposition(|px| px.color != 0).unwrap() + 1;
            self.spans[y] = [left + first, left + end];
            for pixel in &mut row[first..end] {
                if pixel.color == 0 || pixel.color >> 24 != 0 {
                    continue;
                }
                let n = pixel.normal();
                // Very broad skylight. Keep fore and hind planes readable
                // via depth, with no reflective ring around each joint.
                let sky = (0.38 - 0.46 * n.1 - 0.19 * n.0 + 0.12 * n.2).max(0.);
                let fill = (0.5 + pixel.z * scale * 0.044).clamp(0., 1.);
                let light = 0.68 * sky * sky + 0.32 * fill;
                let c = self.coat.shadow + self.coat.gain * light;
                pixel.color = u32::from_le_bytes([c.0 as u8, c.1 as u8, c.2 as u8, 255]);
            }
        }
    }
}
