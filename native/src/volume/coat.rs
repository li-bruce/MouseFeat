//! A compact surface pass for the cat's coat. We keep the foremost surface
//! and round the join only where two depths meet. This is a local fillet in
//! camera space, not a blur of the image. A paw crossing in front of the
//! chest can still hide it. Eyes, collar and whiskers bypass this pass.
use super::{paint, Material, Pixel, Volume, JADE, PINK, V, Y};
use crate::art::skin::Skin;
use crate::model::Pet;

/// Colours are bound when a case is loaded. The surface pass retains the same
/// packed normals for every skin and only varies the final light response.
pub(super) struct Palette {
    // Heitan has a darker base and amber eyes. Only use these defaults
    // when the author has not supplied independent color overrides.
    custom_body: bool,
    custom_iris: bool,
    pub(super) custom_ear: bool,
    shadow: V,
    gain: V,
    pub(super) ear: Material,
    pub(super) nose: Material,
    pub(super) collar: Material,
    pub(super) iris: V,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            custom_body: false,
            custom_iris: false,
            custom_ear: false,
            shadow: V(13., 12., 20.),
            gain: V(35., 32., 44.),
            ear: PINK,
            nose: PINK,
            collar: JADE,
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

impl Palette {
    pub(super) fn eye_color(&self, heitan: bool) -> V {
        if heitan && !self.custom_iris {
            V(243., 196., 110.)
        } else {
            self.iris
        }
    }

    #[inline]
    pub(super) fn pigment(&self, ink: [u8; 4], normal: V) -> u32 {
        let [r, g, b, a] = ink;
        let shade = V(r as f32, g as f32, b as f32)
            + (self.shadow + self.gain * 0.52) * (1. - a as f32 / 255.);
        paint(shade.0, shade.1, shade.2, 2.).shade(normal)
    }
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
            coat.custom_body = true;
            coat.shadow = v * 0.47 + V(1., 1., 4.);
            coat.gain = v * 0.61 + V(19., 18., 21.);
        }
        if let Some(V(r, g, b)) = custom(&pet.inner, 0xef8e9b) {
            coat.custom_ear = true;
            coat.ear = paint(r, g, b, 2.);
        }
        if let Some(v) = custom(&pet.iris, 0xc2eb83) {
            coat.custom_iris = true;
            coat.iris = v;
        }
        self.skin = Skin::from_pet(pet);
        if let Some([r, g, b, _]) = self.skin.nose {
            coat.nose = paint(r as f32, g as f32, b as f32, 2.);
        }
        if let Some([r, g, b, _]) = self.skin.collar {
            coat.collar = paint(r as f32, g as f32, b as f32, 24.);
        }
        self.coat = coat;
    }

    // Sample the two flanks in the animated hip-to-shoulder frame. At this
    // point only torso depths exist; the legs, tail, neck and head retain
    // normal occlusion and never inherit a stamp meant for the torso.
    pub(super) fn paint_torso(&mut self, hip: V, crest: V, shoulder: V, radius: f32) {
        let Some(layer) = &self.skin.body else {
            return;
        };
        let axis = shoulder - hip;
        let along = axis.unit();
        let down = (Y - along * along.1).unit();
        let origin = hip.mix(shoulder, 0.4);
        let bend = (crest - origin).dot(down);
        let center = self.center + self.camera(origin) * self.zoom;
        let u = self.camera(along)
            * (1. / ((axis.dot(axis).sqrt() * 0.47 + radius * 0.84) * self.zoom));
        let v = self.camera(down) * (1. / self.zoom);
        let [left, top, right, bottom] = self.bounds;
        for y in top..bottom {
            let row = &mut self.pixels[y * self.width + left..y * self.width + right];
            for (k, pixel) in row.iter_mut().enumerate() {
                if pixel.color == 0 {
                    continue;
                }
                let offset = V(
                    (left + k) as f32 + 0.5 - center.0,
                    y as f32 + 0.5 - center.1,
                    pixel.z - center.2,
                );
                let x = offset.dot(u);
                let z = (offset.dot(v) - bend * (1. - 1.8 * x * x).max(0.)) / (radius * 0.91);
                if let Some(ink) = layer.sample(x, z) {
                    pixel.color = self.coat.pigment(ink, pixel.normal());
                }
            }
        }
    }

    pub(super) fn light_coat(&mut self, heitan: bool) {
        let [left, top, right, bottom] = self.bounds;
        // Preserve capacity across frames, clear stale spans after a crop.
        self.spans.clear();
        self.spans.resize(self.height, [self.width, 0]);
        let scale = 1. / self.zoom;
        let (shadow, gain) = if heitan && !self.coat.custom_body {
            (V(7., 8., 13.), V(38., 39., 48.))
        } else {
            (self.coat.shadow, self.coat.gain)
        };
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
                let c = shadow + gain * light;
                pixel.color = u32::from_le_bytes([c.0 as u8, c.1 as u8, c.2 as u8, 255]);
            }
        }
    }
}
