//! Orthographic software rasterizer. Only a pet-sized square gets depth
//! storage. The largest primitive fixes the projected-vertex scratch size.
use super::{
    animation::Rig,
    mesh::{Batch, Mesh},
};
use crate::model::Pose;
use glam::{Mat4, Vec2, Vec3};
use tiny_skia::PixmapMut;

#[derive(Clone, Copy, Default)]
struct Point {
    pos: Vec3,
    rgb: Vec3,
    uv: Vec2,
    alpha: f32,
}
#[derive(Clone, Copy, Default)]
struct Pixel {
    z: f32,
    rgba: [u8; 4],
}
#[derive(Default)]
pub(super) struct Canvas {
    pixels: Vec<Pixel>,
    vertices: Vec<Point>,
    width: usize,
    height: usize,
    bounds: [usize; 4],
    work: usize,
}

// Apply the filtered torso lag and lateral load in the aligned model's
// frame. This works for a rigid mesh too, without guessing bone names.
fn view(p: &Pose, yaw: f32, roll: f32) -> Mat4 {
    let run = if p.rig_phase >= 1. {
        0.
    } else {
        p.run.clamp(0., 1.) as f32
    };
    let heading = p.face as f32 + 0.45 * run * (p.spine - p.face).sin() as f32;
    let bank = 0.10 * p.bank as f32 * run;
    Mat4::from_rotation_z(-roll - 0.08 * p.lean as f32)
        * Mat4::from_rotation_x(0.21)
        * Mat4::from_rotation_y(-heading - 0.15 * heading.cos())
        * Mat4::from_rotation_x(bank)
        * Mat4::from_rotation_y(yaw)
}

#[test]
fn banking_wraps_continuously_and_leaves_authored_preview_alone() {
    let mut p = Pose {
        face: std::f64::consts::PI - 0.01,
        spine: -std::f64::consts::PI + 0.02,
        bank: 0.75,
        run: 1.,
        ..Default::default()
    };
    let turning = view(&p, 0.65, 0.);
    p.face -= std::f64::consts::TAU;
    assert!(turning.abs_diff_eq(view(&p, 0.65, 0.), 1e-5));
    p.rig_phase = 1.25;
    let preview = view(&p, 0.65, 0.);
    assert!(!turning.abs_diff_eq(preview, 0.01));
    p.bank = 0.;
    p.spine = p.face;
    p.run = 0.;
    assert_eq!(view(&p, 0.65, 0.), preview);
}

#[test]
fn outline_covers_diagonals_without_wrapping_at_the_crop_edge() {
    let mut canvas = Canvas {
        pixels: vec![Pixel::default(); 64],
        width: 8,
        height: 8,
        bounds: [0, 0, 8, 8],
        ..Default::default()
    };
    canvas.pixels[0].rgba = [0, 0, 0, 255];
    let mut dst = tiny_skia::Pixmap::new(8, 8).unwrap();
    canvas.composite::<1>(&mut dst.as_mut(), 0, 0, 3);
    assert_eq!(dst.pixel(0, 0).unwrap().alpha(), 255);
    assert_eq!(dst.pixel(2, 2).unwrap().alpha(), 231);
    assert_eq!(dst.pixel(6, 1).unwrap().alpha(), 0);
}

impl Canvas {
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        dst: &mut PixmapMut<'_>,
        mesh: &Mesh,
        rig: &mut Rig,
        p: &Pose,
        x: f32,
        y: f32,
        outline: bool,
        yaw: f32,
    ) {
        let scale = p.scale.clamp(0.01, 10.);
        let ss = if scale < 2.2 { 2usize } else { 1 };
        let r = (scale * 64.).ceil().min(384.) as i32;
        let left = (x.floor() as i32 - r).max(0);
        let top = (y.floor() as i32 - r).max(0);
        let w = (x.ceil() as i32 + r).min(dst.width() as i32) - left;
        let h = (y.ceil() as i32 + r).min(dst.height() as i32) - top;
        if w <= 0 || h <= 0 {
            return;
        }
        let len = w as usize * h as usize * ss * ss;
        crate::surface::prepare(
            &mut self.pixels,
            self.width,
            self.bounds,
            len,
            Pixel {
                z: f32::NEG_INFINITY,
                rgba: [0; 4],
            },
        );
        self.width = w as usize * ss;
        self.height = h as usize * ss;
        self.bounds = [self.width, self.height, 0, 0];
        // Prevent extreme overdraw from stalling the desktop input loop.
        self.work = (len * 40).clamp(350_000, 3_000_000);
        let zoom = scale * ss as f32;
        let roll = if rig.map[5].is_none() {
            p.roll as f32
        } else {
            0.
        };
        let view = view(p, yaw, roll);
        let center = Vec3::new(x - left as f32, y - top as f32, 0.) * ss as f32;
        let scale = Vec3::new(1., -1., 1.) * (mesh.scale * zoom);
        // Fold the camera into the joint palette once per bone, not once
        // per vertex. Rig::update rebuilds this palette before the next draw.
        let camera = view * Mat4::from_translation(-mesh.center);
        for m in &mut rig.palette {
            *m = camera * *m;
        }
        for part in &mesh.parts {
            if self.vertices.len() < part.vertices.len() {
                self.vertices.resize(part.vertices.len(), Point::default());
            }
            for (out, v) in self.vertices.iter_mut().zip(&part.vertices) {
                let skin = v.skin(&rig.palette);
                let pos = (skin * v.pos).truncate();
                let n = (skin * v.normal).truncate().normalize_or_zero();
                // Wrap the key onto the underside. The soft terminator and
                // broad, subdued highlights avoid a bright seam at each joint.
                let key = 0.5 + 0.5 * n.dot(Vec3::new(-0.38, 0.71, 0.59));
                let rim = (1. - n.z.abs()).max(0.).powi(2) * (0.7 + 0.3 * n.y);
                let glint = n.dot(Vec3::new(-0.18, 0.36, 0.91)).max(0.).powi(8);
                let rgb = v.rgb * (0.69 + 0.36 * key * key)
                    + Vec3::new(11., 14., 19.) * rim
                    + Vec3::splat(glint * 6.);
                *out = Point {
                    pos: center + pos * scale,
                    rgb,
                    uv: v.uv,
                    alpha: v.alpha,
                };
            }
            let mirrored = part.vertices[0].skin(&rig.palette).determinant() < 0.;
            self.batch(
                part,
                part.texture.and_then(|id| mesh.textures.sampler(id)),
                mirrored,
            );
        }
        let rim = if outline {
            (zoom * 1.18).round().clamp(1., 9.) as usize
        } else {
            0
        };
        if ss == 2 {
            self.composite::<2>(dst, left as usize, top as usize, rim)
        } else {
            self.composite::<1>(dst, left as usize, top as usize, rim)
        }
    }

    fn batch(
        &mut self,
        part: &Batch,
        sampler: Option<super::texture::Sampler<'_>>,
        mirrored: bool,
    ) {
        let (w, h) = (self.width, self.height);
        for &face in &part.faces {
            let [a, b, c] = face.map(|i| self.vertices[i as usize]);
            let (u, v) = (b.pos - a.pos, c.pos - a.pos);
            let area = u.x * v.y - u.y * v.x;
            if !area.is_finite()
                || area.abs() < 1e-6
                || ((area > 0.) != mirrored && !part.double_sided)
            {
                continue;
            }
            let min = a.pos.min(b.pos).min(c.pos);
            let max = a.pos.max(b.pos).max(c.pos);
            let lo = (min.x as usize).min(w);
            let top = (min.y as usize).min(h);
            let hi = (max.x.ceil() as usize).min(w);
            let bottom = (max.y.ceil() as usize).min(h);
            if lo >= hi || top >= bottom {
                continue;
            }
            let Some(left) = self.work.checked_sub((hi - lo) * (bottom - top)) else {
                return;
            };
            self.work = left;
            self.bounds[0] = self.bounds[0].min(lo);
            self.bounds[1] = self.bounds[1].min(top);
            self.bounds[2] = self.bounds[2].max(hi);
            self.bounds[3] = self.bounds[3].max(bottom);
            let inv = area.recip();
            let du = v.y * inv;
            let dv = -u.y * inv;
            let col_u = b.rgb - a.rgb;
            let col_v = c.rgb - a.rgb;
            let dx = lo as f32 + 0.5 - a.pos.x;
            for y in top..bottom {
                let dy = y as f32 + 0.5 - a.pos.y;
                let first = (dx * v.y - dy * v.x) * inv;
                let second = (dy * u.x - dx * u.y) * inv;
                for (i, px) in self.pixels[y * w + lo..y * w + hi].iter_mut().enumerate() {
                    let s = first + du * i as f32;
                    let t = second + dv * i as f32;
                    if s < -1e-5 || t < -1e-5 || s + t > 1.00001 {
                        continue;
                    }
                    let z = a.pos.z + s * u.z + t * v.z;
                    if z <= px.z {
                        continue;
                    }
                    let mut color = a.rgb + col_u * s + col_v * t;
                    let mut alpha = a.alpha + (b.alpha - a.alpha) * s + (c.alpha - a.alpha) * t;
                    if let Some(texture) = sampler {
                        let uv = a.uv + (b.uv - a.uv) * s + (c.uv - a.uv) * t;
                        let base = texture.color(uv);
                        color *= base.truncate();
                        alpha *= base.w;
                    }
                    if alpha < part.threshold {
                        continue;
                    }
                    px.z = z;
                    px.rgba = [color.x as u8, color.y as u8, color.z as u8, 255];
                }
            }
        }
    }

    // Supersample RGB and coverage together to produce premultiplied pixels.
    fn composite<const SS: usize>(&self, dst: &mut PixmapMut<'_>, x0: usize, y0: usize, r: usize) {
        let ss = SS;
        let stride = dst.width() as usize;
        let dst = dst.data_mut();
        let [l, t, right, bottom] = self.bounds;
        let (w, h) = (self.width, self.height);
        // A cross alone visibly pinches the stroke along diagonal contours.
        let d = (r as f32 * std::f32::consts::FRAC_1_SQRT_2).round() as usize;
        for y in t.saturating_sub(r) / ss..(bottom + r).min(h).div_ceil(ss) {
            for x in l.saturating_sub(r) / ss..(right + r).min(w).div_ceil(ss) {
                let mut sum = [0u16; 4];
                for j in 0..ss {
                    for i in 0..ss {
                        let (col, row) = (x * ss + i, y * ss + j);
                        let p = row * w + col;
                        let mut rgba = self.pixels[p].rgba;
                        let touches_row = |center: usize, offset: usize| {
                            (col >= offset && self.pixels[center - offset].rgba[3] > 0)
                                || (col + offset < w && self.pixels[center + offset].rgba[3] > 0)
                        };
                        if r > 0
                            && rgba[3] == 0
                            && (touches_row(p, r)
                                || (row >= r && self.pixels[p - r * w].rgba[3] > 0)
                                || (row + r < h && self.pixels[p + r * w].rgba[3] > 0)
                                || (r > 1 && row >= d && touches_row(p - d * w, d))
                                || (r > 1 && row + d < h && touches_row(p + d * w, d)))
                        {
                            rgba = [231, 231, 231, 231];
                        }
                        for i in 0..4 {
                            sum[i] += rgba[i] as u16
                        }
                    }
                }
                if sum[3] == 0 {
                    continue;
                }
                let pos = ((y + y0) * stride + x + x0) * 4;
                let v = if ss == 1 {
                    sum.map(|v| v as u8)
                } else {
                    sum.map(|v| ((v + 2) >> 2) as u8)
                };
                dst[pos..pos + 4].copy_from_slice(&v);
            }
        }
    }
}
