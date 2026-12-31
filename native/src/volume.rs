//! Small software 3D renderer for the original ink cat. Coordinates are in
//! cat units, with +Y towards the ground and +Z towards the viewer. Project
//! solid quadrics with an orthographic camera. The nearest surface wins.
//! Only the active 3D pet owns a depth buffer.
mod coat;
mod face;
mod posture;
use crate::art::skin::{Charm, Hat, Skin};
use crate::art::stride::Stride;
use crate::model::Pose;
use crate::rig::{Joints, Rig};
use face::Face;
use std::ops::{Add, Mul, Neg, Sub};
use tiny_skia::PixmapMut;

#[derive(Copy, Clone, Default, Debug)]
struct V(f32, f32, f32);
impl From<V> for [f32; 3] {
    fn from(v: V) -> Self {
        [v.0, v.1, v.2]
    }
}
const X: V = V(1., 0., 0.);
const Y: V = V(0., 1., 0.);
const Z: V = V(0., 0., 1.);
// A low three-quarter view leaves air under the belly at mid-stride.
const TILT: (f32, f32) = (0.85252, 0.52269);
impl Add for V {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        V(self.0 + b.0, self.1 + b.1, self.2 + b.2)
    }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        V(self.0 - b.0, self.1 - b.1, self.2 - b.2)
    }
}
impl Neg for V {
    type Output = Self;
    fn neg(self) -> Self {
        self * (-1.)
    }
}
impl Mul<f32> for V {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        V(self.0 * k, self.1 * k, self.2 * k)
    }
}
impl V {
    fn dot(self, b: Self) -> f32 {
        self.0 * b.0 + self.1 * b.1 + self.2 * b.2
    }
    fn cross(self, b: Self) -> Self {
        V(
            self.1 * b.2 - self.2 * b.1,
            self.2 * b.0 - self.0 * b.2,
            self.0 * b.1 - self.1 * b.0,
        )
    }
    fn unit(self) -> Self {
        self * (1. / self.dot(self).max(1e-10).sqrt())
    }
    fn mix(self, b: Self, t: f32) -> Self {
        self + (b - self) * t
    }
    fn heading(a: f32) -> Self {
        V(a.cos(), 0., a.sin())
    }
    fn right(self) -> Self {
        Y.cross(self)
    }
    // Rotate a bone about its parent's local axis without changing its length.
    fn rotate(self, axis: V, angle: f32) -> V {
        if angle == 0. {
            return self;
        }
        let (s, c) = angle.sin_cos();
        self * c + axis.cross(self) * s + axis * (axis.dot(self) * (1. - c))
    }
}

// Relative projected weights of the rump, chest and skull, estimated from
// the side-on silhouette. The independently moving tail carries no weight.
fn horizontal_support(hips: V, shoulder: V, head: V) -> f32 {
    (7. * hips.0 + 4. * shoulder.0 + 5. * head.0) / 16.
}

#[derive(Clone, Copy)]
struct Material {
    rgb: V,
    gloss: f32,
    fillet: f32,
}
const fn paint(r: f32, g: f32, b: f32, gloss: f32) -> Material {
    Material {
        rgb: V(r, g, b),
        gloss,
        fillet: 0.,
    }
}
// Contact radii are specified in cat units, independent of DPI and zoom.
const fn fur(fillet: f32) -> Material {
    Material {
        fillet,
        ..paint(0., 0., 0., 0.)
    }
}
const COAT: Material = fur(7.6);
const PINK: Material = paint(209., 111., 127., 2.);
const GOLD: Material = paint(255., 177., 47., 68.);
const JADE: Material = paint(48., 192., 159., 24.);
const SILVER: Material = paint(131., 126., 147., 1.);

impl Material {
    #[inline]
    fn shade(self, n: V) -> u32 {
        // A broad key, cool bounce from below, and a thin grazing rim.
        let diffuse = (-0.43 * n.0 - 0.70 * n.1 + 0.57 * n.2).max(0.);
        let half = (-0.24 * n.0 - 0.40 * n.1 + 0.884 * n.2).max(0.);
        let h2 = half * half;
        let h4 = h2 * h2;
        let h8 = h4 * h4;
        let glint = self.gloss * h8 * h8;
        let rim = (1. - n.2).clamp(0., 1.);
        let fill = rim * rim * (0.57 - 0.35 * n.1 + 0.26 * n.0);
        let c = self.rgb * (0.45 + 0.64 * diffuse)
            + V(1., 0.96, 0.93) * glint
            + V(10., 13., 18.) * fill;
        u32::from_le_bytes([c.0 as u8, c.1 as u8, c.2 as u8, 255])
    }
}

#[derive(Clone, Copy, Default)]
struct Pixel {
    z: f32,
    color: u32,
}

#[derive(Default)]
pub struct Volume {
    coat: coat::Palette,
    skin: Skin,
    rig: Option<Box<Rig>>,
    pixels: Vec<Pixel>,
    /// Occupied subpixel columns [first, end) gathered by the lighting pass.
    spans: Vec<[usize; 2]>,
    width: usize,
    height: usize,
    zoom: f32,
    center: V,
    bank: (f32, f32),
    bounds: [usize; 4],
}
impl Volume {
    /// Swap only after successful validation. The default cat has no clip
    /// allocations, and drawing never parses JSON or reads a file.
    pub fn set_rig(&mut self, data: &str) -> bool {
        if data.is_empty() {
            self.rig = None;
        } else if let Some(parsed) = Rig::parse(data) {
            self.rig = Some(Box::new(parsed));
        } else {
            return false;
        }
        true
    }

    fn camera(&self, v: V) -> V {
        let (up, depth) = TILT;
        let y = v.1 * up + v.2 * depth;
        let z = v.2 * up - v.1 * depth;
        let (s, c) = self.bank;
        V(v.0 * c - y * s, v.0 * s + y * c, z)
    }

    // Intersect a parallel ray with an arbitrarily oriented ellipsoid. Use
    // the inverse transpose of its basis to recover true surface normals.
    fn solid(&mut self, pos: V, axes: [V; 3], r: V, m: Material) {
        self.ellipsoid(pos, axes, r, m, None)
    }
    fn ellipsoid(&mut self, pos: V, axes: [V; 3], r: V, m: Material, face: Option<Face>) {
        let center = self.center + self.camera(pos) * self.zoom;
        let [a, b, c] = axes.map(|v| self.camera(v));
        let (a, b, c) = (a * (1. / r.0), b * (1. / r.1), c * (1. / r.2));
        let u = V(a.0, b.0, c.0);
        let v = V(a.1, b.1, c.1);
        let d = V(a.2, b.2, c.2);
        let inv = 1. / d.dot(d);
        let (dx, dy) = (-u.dot(d) * inv, -v.dot(d) * inv);
        let (i, j) = (u + d * dx, v + d * dy);
        let (xx, xy, yy) = (i.dot(i), i.dot(j), j.dot(j));
        let skew = xy / xx;
        let cut = (yy - xy * skew).max(0.00001);
        let radius = self.zoom / cut.sqrt();
        let top = ((center.1 - radius).floor() as usize).min(self.height);
        let end = ((center.1 + radius).ceil() as usize).min(self.height);
        let step = 1. / self.zoom;
        let radius = m.fillet * self.zoom;
        for y in top..end {
            let ry = (y as f32 + 0.5 - center.1) * step;
            let slice = 1. - cut * ry * ry;
            if slice <= 0. {
                continue;
            }
            let mid = center.0 - self.zoom * skew * ry;
            let rx_max = self.zoom * (slice / xx).sqrt();
            let l = ((mid - rx_max + 0.5) as usize).min(self.width);
            let h = ((mid + rx_max + 0.5) as usize).min(self.width);
            if l >= h {
                continue;
            }
            self.bounds[0] = self.bounds[0].min(l);
            self.bounds[1] = self.bounds[1].min(y);
            self.bounds[2] = self.bounds[2].max(h);
            self.bounds[3] = self.bounds[3].max(y + 1);
            for (k, pix) in self.pixels[y * self.width + l..y * self.width + h]
                .iter_mut()
                .enumerate()
            {
                let rx = ((l + k) as f32 + 0.5 - center.0) * step;
                let sx = rx + skew * ry;
                let t = ((slice - xx * sx * sx).max(0.) * inv).sqrt();
                let z = dx * rx + dy * ry + t;
                let depth = center.2 + z * self.zoom;
                if depth <= pix.z - radius {
                    continue;
                }
                let local = u * rx + v * ry + d * z;
                if let Some(ink) = face.and_then(|f| f.pigment(local)) {
                    if depth > pix.z {
                        *pix = Pixel {
                            z: depth,
                            color: ink,
                        };
                    }
                    continue;
                }
                let normal = (a * local.0 + b * local.1 + c * local.2).unit();
                if face.is_some() && local.2 > 0.36 && depth > pix.z {
                    if let Some(layer) = &self.skin.face {
                        if let Some(ink) = layer.sample(local.0 * 1.25, local.1 * 1.25) {
                            pix.z = depth;
                            pix.color = self.coat.pigment(ink, normal);
                            continue;
                        }
                    }
                }
                pix.surface(depth, normal, m, radius);
            }
        }
    }
    fn oval(&mut self, at: V, r: V, m: Material) {
        self.solid(at, [X, Y, Z], r, m)
    }
    // A tapered sweep is the envelope of every sphere on a segment. Solve
    // the extrema analytically so adjoining pieces share a round cap and
    // lighting normals. This avoids seams on bending tails, ears and paws.
    fn sweep(&mut self, from: V, to: V, r0: f32, r1: f32, m: Material) {
        let a = self.center + self.camera(from) * self.zoom;
        let b = self.center + self.camera(to) * self.zoom;
        let d = b - a;
        let (r, s) = (r0 * self.zoom, r1 * self.zoom);
        let dr = s - r;
        let radius = m.fillet * self.zoom;
        let k = d.0 * d.0 + d.1 * d.1 - dr * dr;
        let reach = (k + d.2 * d.2).max(0.000001).sqrt();
        let l = (((a.0 - r).min(b.0 - s)).floor() as usize).min(self.width);
        let h = (((a.0 + r).max(b.0 + s)).ceil() as usize).min(self.width);
        let top = (((a.1 - r).min(b.1 - s)).floor() as usize).min(self.height);
        let end = (((a.1 + r).max(b.1 + s)).ceil() as usize).min(self.height);
        if l >= h || top >= end {
            return;
        }
        self.bounds[0] = self.bounds[0].min(l);
        self.bounds[1] = self.bounds[1].min(top);
        self.bounds[2] = self.bounds[2].max(h);
        self.bounds[3] = self.bounds[3].max(end);
        for y in top..end {
            let v = y as f32 + 0.5 - a.1;
            for x in l..h {
                let u = x as f32 + 0.5 - a.0;
                let c = r * r - u * u - v * v;
                let dot = u * d.0 + v * d.1 + r * dr;
                let t = if k > 0.0001 {
                    let disc = c * k + dot * dot;
                    if disc <= 0. {
                        continue;
                    }
                    ((dot + d.2 * disc.sqrt() / reach) / k).clamp(0., 1.)
                } else {
                    // Nearly end-on. The larger projected cap contains the
                    // other one, but either end can be nearer to the camera.
                    let other = c + 2. * dot - k;
                    if other >= 0. && (c < 0. || d.2 + other.sqrt() > c.sqrt()) {
                        1.
                    } else {
                        0.
                    }
                };
                let z2 = c + t * (2. * dot - k * t);
                if z2 < 0. {
                    continue;
                }
                let z = z2.sqrt();
                let depth = a.2 + t * d.2 + z;
                let pix = &mut self.pixels[y * self.width + x];
                if depth <= pix.z - radius {
                    continue;
                }
                let normal = V(u - d.0 * t, v - d.1 * t, z) * (1. / (r + dr * t));
                pix.surface(depth, normal, m, radius);
            }
        }
    }
    fn link(&mut self, from: V, to: V, r: f32, m: Material) {
        let delta = to - from;
        let length = delta.dot(delta).sqrt();
        if length < 0.01 {
            self.oval(from, V(r, r, r), m);
            return;
        }
        let axis = delta * (1. / length);
        let second = axis.cross(if axis.1.abs() > 0.9 { X } else { Y }).unit();
        self.solid(
            (from + to) * 0.5,
            [axis, second, axis.cross(second)],
            V(length * 0.5 + r * 0.72, r, r),
            m,
        );
    }
    fn head<const GUIDE: bool>(
        &mut self,
        at: V,
        p: &Pose,
        nap: f32,
        run: f32,
        raise: f32,
        points: &mut [[f32; 3]],
    ) {
        let action = p.cat;
        let heitan = action.heitan;
        let time = p.time as f32;
        let gaze = posture::gaze(p, nap);
        let side = gaze.right();
        let follow = if heitan {
            0.064 - 0.07 * action.landing
                + 0.07 * p.lift as f32
                + 0.03 * (time * 2.35 - 0.54).sin() * (1. - run) * (1. - nap)
        } else {
            0.
        };
        let pitch = 0.406 - 0.20 * nap + 0.045 * run * (p.step as f32 - 0.6).sin() + raise + follow
            - 0.28 * action.lick
            - 0.08 * action.tongue
            - 0.18 * p.wash
            - 0.24 * action.ball
            - 0.15 * action.back
            + 0.18 * action.jaw
            - 0.56 * action.nod
            - 0.20 * p.stretch;
        let front = gaze * pitch.cos() - Y * pitch.sin();
        let down = front.cross(side);
        let (sn, cs) =
            (0.28 * gaze.0 + 0.14 * p.bank as f32 * run + 0.035 * (time * 2.4).sin() * (1. - run)
                - 0.24 * nap
                - 0.28 * action.turn
                + 0.25 * action.lick
                + action.head_tilt
                + 0.16 * action.back
                - 0.23 * p.wash)
                .sin_cos();
        let (side, down) = (side * cs + down * sn, down * cs - side * sn);
        // Project screen motion onto the local skull axes. Turning away from
        // the viewer reverses the local horizontal axis, without a yaw seam.
        // Rotate only the skull, never the muzzle target used by the paws.
        let tangent = |(x, y): (f32, f32), side: V, down: V| {
            let u = self.camera(side);
            let v = self.camera(down);
            (x * u.0 + y * u.1, x * v.0 + y * v.1)
        };
        let (side, down, front) = if p.attention.head == (0., 0.) {
            (side, down, front)
        } else {
            let (yaw, nod) = tangent(p.attention.head, side, down);
            // A tangent of 0.12 limits the extra turn to just under 7°.
            let front = (front + (side * yaw + down * nod) * 0.12).unit();
            let side = down.cross(front).unit();
            (side, front.cross(side), front)
        };
        let at_local = |x: f32, y: f32, z: f32| at + side * x + down * y + front * z;
        let axes = [side, down, front];
        let (eye_x, eye_y) = tangent(p.attention.eyes, side, down);
        let lids = if heitan {
            // Let a tucked chin and the squash on impact reach the lids
            // a beat after the wrist. A listening cat keeps both eyes open.
            let catch = action.touchdown.1
                * posture::ease((action.touchdown.0 - 0.56) / 0.07)
                * posture::ease((0.79 - action.touchdown.0) / 0.16);
            0.32 * catch + 0.22 * p.dizzy as f32 + 0.13 * action.arch
        } else {
            0.
        };
        let eyes = Face {
            heitan,
            open: (1.
                - (p.blink as f32).max(nap)
                - 0.86 * action.lick
                - 0.74 * p.wash
                - 0.6 * p.stretch
                - 0.26 * action.back
                - lids)
                .clamp(0., 1.),
            look: (
                0.067 * gaze.0
                    + 0.084 * action.turn
                    + 0.006 * action.ball_x * action.ball
                    + 0.12 * eye_x,
                0.12 * eye_y,
            ),
            iris: self.coat.eye_color(heitan),
            slit: self.skin.slit,
        };
        let nose = if heitan {
            at_local(0., 5.28, 13.94)
        } else {
            at_local(0., 5.35, 13.1)
        };
        if GUIDE {
            points[6] = nose.into();
        } else if heitan {
            let load = (p.squash as f32 + 0.26 * action.landing).min(1.);
            let r = V(18.55 + 0.59 * load, 15.67 - 0.64 * load, 14.6);
            self.ellipsoid(at, axes, r, fur(5.4), Some(eyes));
        } else {
            self.ellipsoid(at, axes, V(16.7, 14.3, 13.5), fur(3.0), Some(eyes));
        }
        for (index, sign) in [-1., 1.].into_iter().enumerate() {
            let twitch = 0.43 * (time * 3.2 + sign).sin()
                + p.hit as f32 * 1.7
                + 1.0 * run * (p.step as f32 * 2. - 1.3 + sign * 0.28).sin();
            let base = if heitan {
                at_local(sign * 10.45, -8.25, -0.86)
            } else {
                at_local(sign * 9.35, -8., -0.8)
            };
            let ear = if sign > 0. { action.ear } else { 0. };
            let tip = if heitan {
                // Pin the ears back at speed. A brief, asymmetric twitch
                // travels to the opposite ear after the load has peaked.
                let ripple =
                    (time * 1.58 + sign * 0.28).sin().max(0.).powi(14) * (1. - run) * (1. - nap);
                let fold = 0.65 * run
                    + 0.36 * p.grip as f32
                    + 0.45 * action.landing
                    + 0.39 * p.lift as f32
                    + 0.18 * ripple
                    + 0.3 * p.dizzy as f32;
                at_local(
                    sign * (14.45 + 2.6 * nap + 4.1 * action.arch + 3.6 * ear + 1.7 * fold),
                    -21.4
                        + 0.6 * twitch
                        + 3.45 * nap
                        + 6.1 * action.arch
                        + 3.6 * ear
                        + 2.6 * fold
                        + 0.72 * ripple,
                    -2.1 - 4.4 * fold - 6. * action.arch - 2. * action.back - 6.3 * ear,
                )
            } else {
                at_local(
                    sign * (12.8 + nap * 2.5 + 5.6 * action.arch + 2. * action.back + 4.2 * ear),
                    -20.8 + twitch + 5. * nap + 7.4 * action.arch + 3.8 * ear,
                    -2. - 2.1 * run - 6.8 * action.arch - 2. * action.back - 6.5 * ear,
                )
            };
            if GUIDE {
                points[7 + index] = tip.into();
                points[9 + index] = if heitan {
                    at_local(sign * 8.24, 1.3, 13.03)
                } else {
                    at_local(sign * 7.2, 1.32, 12.)
                }
                .into();
                continue;
            }
            if heitan {
                self.sweep(base, tip, 7.65, 2.42, fur(8.));
                self.sweep(
                    base.mix(tip, 0.42) + front * 4.45,
                    base.mix(tip, 0.79) + front * 3.24,
                    2.86,
                    1.04,
                    if self.coat.custom_ear {
                        self.coat.ear
                    } else {
                        paint(229., 144., 152., 1.)
                    },
                );
                for j in [0., 1.] {
                    let root = at_local(sign * 7.5, 7.52 + 1.54 * j, 11.83);
                    let end = at_local(
                        sign * (19.6 - 1.2 * j),
                        7.6 + 4.2 * j - 1.1 * action.probe,
                        10.4,
                    );
                    self.sweep(root, end, 0.26, 0.115, paint(95., 99., 113., 1.));
                }
                continue;
            }
            self.sweep(base, tip, 7.0, 1.85, fur(8.));
            self.sweep(
                base.mix(tip, 0.32) + front * 4.04,
                base.mix(tip, 0.79) + front * 2.94,
                2.72,
                0.64,
                self.coat.ear,
            );
            for i in 0..2 {
                let j = i as f32;
                let root = at_local(5.8 * sign, 6.4 + 1.53 * j, 11.8);
                let bend = at_local(11.9 * sign, 5.94 + 3.02 * j, 11.75);
                let tip = at_local(sign * (18.2 - j), 6.8 + 4.3 * j - 0.76 * action.probe, 10.5);
                self.link(root, bend, 0.24, SILVER);
                self.sweep(bend, tip, 0.235, 0.13, SILVER);
            }
        }
        if GUIDE {
            return;
        }
        match self.skin.hat {
            Hat::None => {}
            Hat::Flower => {
                for i in 0..5 {
                    let (s, c) = (std::f32::consts::TAU * i as f32 / 5.).sin_cos();
                    self.solid(
                        at_local(-10. + 2.75 * s, -11. - 2.75 * c, 7.2),
                        axes,
                        V(2.05, 2.05, 1.3),
                        self.coat.nose,
                    );
                }
                self.oval(at_local(-10., -11., 8.7), V(1.9, 1.9, 1.8), GOLD);
            }
            Hat::Crown => {
                self.solid(at_local(0., -13.7, 1.5), axes, V(7., 2., 5.3), GOLD);
                for n in [-1., 0., 1.] {
                    let apex = at_local(6.4 * n, if n == 0. { -20. } else { -18.5 }, 3.4);
                    self.sweep(at_local(4.25 * n, -14.4, 2.8), apex, 2.5, 0.75, GOLD);
                    self.oval(apex, V(1.35, 1.35, 1.35), GOLD);
                }
            }
        }
        if heitan {
            let color = if self.skin.nose.is_some() {
                self.coat.nose
            } else {
                paint(245., 151., 157., 5.)
            };
            self.solid(nose, axes, V(1.48, 0.98, 0.81), color);
            // Two short curves below the nose turn with the skull.
            for s in [-1., 1.] {
                let a = at_local(0., 6.04, 13.7);
                let b = at_local(s * 1.12, 7.04, 13.1);
                let c = at_local(s * 2.65, 6.45, 13.22);
                let ink = paint(3., 3., 6., 0.);
                self.sweep(a, b, 0.32, 0.41, ink);
                self.sweep(b, c, 0.41, 0.18, ink);
            }
        } else {
            self.solid(nose, axes, V(1.36, 0.87, 0.77), self.coat.nose);
        }
        // Keep the gape, teeth and tongue in skull space so that turning
        // away naturally hides the far side of the mouth.
        let muzzle = if heitan { 1.18 } else { 0. };
        if action.jaw > 0.025 {
            let j = action.jaw;
            self.solid(
                at_local(0., 6.9 + 1.6 * j, 11. + muzzle),
                axes,
                V(2.9 + 1.8 * j, 0.44 + 3.55 * j, 1.55),
                paint(57., 21., 34., 0.),
            );
            self.solid(
                at_local(0., 7.1 + 3.4 * j, 11.5 + muzzle),
                axes,
                V(2.47 * j, 1.16 * j, 1.),
                PINK,
            );
            for x in [-2.4, 2.4] {
                self.sweep(
                    at_local(x, 6.9, 12.2 + muzzle),
                    at_local(x * 0.88, 6.9 + 2.3 * j, 12.2 + muzzle),
                    0.88 * j,
                    0.15 * j,
                    paint(255., 245., 222., 2.),
                );
            }
        }
        if action.tongue > 0.02 {
            let l = action.tongue;
            self.sweep(
                at_local(0., 7., 11.4 + muzzle),
                at_local(0.8 * l, 7. + 5.3 * l, 12.2 + 2.1 * l + muzzle),
                1.7 * l,
                1.35 * l,
                paint(241., 118., 147., 3.),
            );
        }
    }
    // Workshop-only sampling. Use the identical kinematics with a different
    // compile-time output, so the resident never allocates or fills a rig map.
    #[allow(dead_code)]
    pub(crate) fn skeleton(p: &Pose, values: &[f32], points: &mut [[f32; 3]]) {
        let joints = Joints {
            head: values[3],
            spine: values[4],
            front: values[5],
            back: values[6],
            sway: values[7],
        };
        Self::default().cat::<true>(p, (values[0], values[1], values[2]), joints, points);
    }
    fn cat<const GUIDE: bool>(
        &mut self,
        p: &Pose,
        (body, legs, tail): (f32, f32, f32),
        joints: Joints,
        points: &mut [[f32; 3]],
    ) {
        let arch = joints.spine.to_radians();
        let (t, a) = (p.time as f32, p.step as f32);
        let rest = posture::ease(p.nap as f32);
        let nap = posture::ease((p.nap as f32 - 0.19) / 0.81);
        let c = p.cat;
        let heitan = c.heitan;
        // Damp both amplitude and frequency so the ears can follow.
        let (wobble, rate) = if heitan { (0.105, 11.) } else { (0.18, 17.) };
        self.bank =
            (p.roll as f32 + wobble * p.dizzy as f32 * (rate * t).sin() + 0.19 * p.lean as f32)
                .sin_cos();
        let tuck = (p.tuck as f32).max(p.lift as f32 * 0.68);
        let grip = p.grip as f32;
        let squash = p.squash as f32;
        let run = (p.run as f32) * (1. - rest) * (1. - tuck);
        let cycle = Stride::new(p, run);
        let f = V::heading(p.spine as f32);
        let right = f.right();
        if !GUIDE && heitan && rest > 0. {
            // A folded, thicker tail changes the projected centre of mass.
            // Counter the lost silhouette in the camera only, leaving the
            // physical support, animation root and cursor targets at rest.
            // The extra term fades once the far-side rump has turned in.
            let crossing = (-f.0).max(0.) * 4. * rest * (1. - rest);
            let folded = 0.8 + f.0 * (0.52 - 1.38 * f.2);
            self.center.0 += self.zoom * (1.25 * crossing * (1. - f.2) - rest * folded);
        }
        let hind = V::heading(p.tail as f32);
        let stride = cycle.extension;
        // Raise the pelvis when legs grow, keeping the ground plane and
        // the distance travelled by each planted paw independent of scale.
        let breath = (t * 2.35).sin() * (1. - run);
        let y = 1.7 + cycle.bob + 4.8 * squash + 3.8 * rest
            - (p.lift as f32) * 4.
            - (legs - 1.) * 12.8 * (1. - rest);
        // Keep the gaze steady. Weight reaches the shoulder before the
        // pelvis, and the back gathers when the legs pass underneath.
        let head = Y
            * (y - 5.1 + 0.56 * breath - 0.48 * cycle.bob
                + 1.75 * stride
                + 3.5 * c.back
                + 5.8 * p.stretch
                + 8.6 * c.nod
                + 3. * c.lick
                + 0.94 * c.tongue
                - 2. * c.jaw)
            + f * (1.35 * stride + 1.5 * p.stretch - 4.1 * c.back - 3.4 * c.lick)
            + right * (run * a.sin() * 0.73 - 3.9 * cycle.bank - 3.5 * c.turn + 0.75 * c.support);
        let shoulder = Y
            * (y + 1.4
                + run * 1.55 * (a - 0.19).sin()
                + 5.3 * p.stretch
                + 3.1 * c.nod
                + 0.46 * breath
                + 2.8 * c.back
                - 2.4 * c.arch)
            - f * (8. + 5.4 * c.back)
            - right * (2.6 * cycle.bank - c.support);
        let length =
            12. + run * (2.9 + 2.4 * cycle.gallop) + stride * 6.65 + 6. * p.stretch - 4.2 * c.coil;
        let hips = (shoulder - f * (length * body) - hind * 4.
            + right * (2. * run * (a - 0.67).sin() + 3.7 * cycle.bank - 5.5 * c.turn)
            - Y * (1.45
                + (1.5 * run + 1.7 * cycle.gallop) * (a - 0.79).sin()
                + 15. * p.stretch
                + 1.8 * c.arch))
            .mix(shoulder - f * 5. - right * 8., tuck * 0.65);
        let (head, shoulder, hips) = if heitan {
            // Load the front during contact, then let the pelvis absorb
            // the landing. Both terms vanish before recovery. Sideways
            // kneading is carried by the neck, never by the planted paw.
            let (phase, weight) = c.touchdown;
            let settle = |start, end| {
                weight * posture::ease((phase - start) / 0.11) * posture::ease((end - phase) / 0.17)
            };
            let impact = settle(0.51, 0.79);
            let rebound = settle(0.64, 0.94);
            let lead = 0.58 * c.knead.0 + 0.4 * c.ear * (1. - c.landing);
            (
                head + Y * (0.58 * impact - 0.72 * rebound - 0.62 * p.grip as f32) - right * lead,
                shoulder + Y * (0.9 * impact - 0.71 * rebound),
                hips + Y * (1.18 * rebound - 0.47 * impact),
            )
        } else {
            (head, shoulder, hips)
        };
        // The walking origin follows the head. Align the folded pose to
        // the standing support so curling never drags the body towards it.
        let (hips, shoulder, head, bed) = if rest > 0. {
            let rump = V(-10.8, 4.4 + 0.39 * breath, -0.4);
            let chest = V(9.5, 5.9, -5.);
            let chin = V(6.5, 5.4 + 0.32 * breath, 9.8);
            let bed = X
                * (horizontal_support(hips, shoulder, head)
                    - horizontal_support(rump, chest, chin));
            // Fold laterally together. The chin can still settle onto the
            // paws a little later without pulling the body sideways.
            let target = chin + bed;
            let lowered = head.mix(target, nap);
            // Facing the opposite way, lower the forequarters first and
            // bring the chin around the front of the rump.
            let turn = (-f.0).max(0.) * 4. * rest * (1. - rest);
            (
                hips.mix(rump + bed, rest) - Y * (5. * turn),
                shoulder.mix(chest + bed, rest) + Y * (2. * turn),
                V(
                    head.0 + (target.0 - head.0) * rest,
                    lowered.1,
                    lowered.2 + 9. * turn,
                ),
                bed,
            )
        } else {
            (hips, shoulder, head, V::default())
        };
        // Hip -> shoulder -> head. The front legs move with the shoulder,
        // while the rear legs and tail remain attached to the hip.
        let (head, shoulder) = if arch == 0. {
            (head, shoulder)
        } else {
            (
                hips + (head - hips).rotate(right, arch),
                hips + (shoulder - hips).rotate(right, arch),
            )
        };
        // A flexible lumbar curve links the two girdles. As the back
        // lengthens, narrow the waist instead of scaling the entire cat.
        let flex = (a - 0.32).sin() * cycle.gallop;
        let ripple = (2. * a - 1.23).sin() * (run - cycle.gallop);
        let waist = hips.mix(shoulder, 0.48)
            - Y * (1.77 + 3.18 * flex + 0.36 * breath + 0.89 * ripple + 12.5 * c.arch)
            - right * (1.85 * cycle.bank + 0.64 * run * (a - 0.8).sin() - 5.1 * c.turn);
        let waist = waist.mix(V(-1., 2.5 + 0.54 * breath, -11.) + bed, rest);
        // Gather under the chest, then narrow through the airborne stride.
        // Keep the feet and the follower's anchor independent of this volume.
        let fullness = if heitan {
            1.66 + 0.75 * squash - 0.43 * stride - 0.31 * c.arch - 0.83 * rest
        } else {
            0.
        };
        let rib = 10.08 + 1.02 * flex - 0.85 * p.stretch
            + 0.34 * breath
            + 1.4 * c.arch
            + 1.6 * rest
            + fullness;
        let rump = 11.37 - 0.65 * stride + 1.6 * rest + fullness * 0.87;
        let chest = 10.62 - 0.52 * stride + fullness;
        let lumbar = hips.mix(waist, 0.67);
        let thorax = waist.mix(shoulder, 0.33);
        let lumbar_r = rump * 0.22 + rib * 0.78;
        let thorax_r = chest * 0.22 + rib * 0.78;
        let crest = (lumbar + waist * 2. + thorax) * 0.25;
        if GUIDE {
            points[..6]
                .copy_from_slice(&[hips, lumbar, crest, thorax, shoulder, head].map(Into::into));
        } else {
            if heitan {
                // The spine bulges at its crest. Two overlapping sweeps
                // share a tangent there and eliminate stacked joint rims.
                self.sweep(hips, crest, rump, rib, COAT);
                self.sweep(crest, shoulder, rib, chest, fur(6.1));
            } else {
                self.sweep(hips, lumbar, rump, lumbar_r, COAT);
                self.sweep(lumbar, crest, lumbar_r, rib, fur(3.7));
                self.sweep(crest, thorax, rib, thorax_r, fur(3.7));
                self.sweep(thorax, shoulder, thorax_r, chest, fur(3.7));
            }
            if self.skin.body.is_some() {
                self.paint_torso(hips, crest, shoulder, rib);
            }
            // The neck follows the head even in a deep bow or a custom pose.
            if heitan {
                self.sweep(shoulder, head - f * 2., chest, 12.9, fur(7.4));
            } else {
                self.sweep(shoulder, head - f * 2., 10.25, 10.8, fur(4.5));
            }
        }
        // Undo the camera's depth foreshortening for ground travel. Keep the
        // heel independent of the up/down and fore/aft motion of the torso.
        let ground = V(f.0, 0., f.2 / TILT.1);
        let muzzle = posture::gaze(p, nap);
        for rear in [false, true] {
            let swing = (if rear { joints.back } else { joints.front }).to_radians();
            for s in [-1., 1.] {
                let base = if rear { hips } else { shoulder };
                let axis = right.mix(X, rest.max(c.ball).max(p.wash));
                let lead = !rear && (s > 0.) == (p.paw >= 0);
                let reach = if lead { p.hit as f32 } else { 0. };
                let fold = if lead { c.wrist } else { 0. };
                let root = base + axis * (s * 5.35) + Y * 2.85;
                // In camera coordinates the near side is -right when facing east.
                let step = cycle.foot(rear, -s);
                let lift = run * step.lift;
                // Weight goes back before a tentative tap. Three feet
                // stay planted and absorb the retreat through the elbows.
                let stance = root
                    + f * ((if rear { -1.6 } else { 1.8 }) + 5.4 * c.back)
                    + Y * (20.5 - root.1)
                    - right * c.support;
                let track =
                    f * (if rear {
                        -30. - length * (body - 1.)
                    } else {
                        -3.7
                    }) + right * (s * 6.4 + 1.3 * cycle.bank)
                        + ground * step.reach
                        + Y * (20.5 - (6.85 + 1.95 * cycle.gallop) * step.lift - 3. * step.fold);
                // Extend the leading paws only in flight. A zero value and
                // slope at contact preserve the floor velocity on landing.
                let flight = stride.max(0.).powi(2) * step.lift;
                let push = if rear { -17. } else { 10. };
                let orbit = stance + f * (0.54 * step.reach) - Y * (6.8 * step.lift);
                let mut foot = stance.mix(track.mix(orbit, c.coil), run)
                    + f * (flight * push)
                    + Y * (if rear { flight * 3.35 } else { 0. });
                if !rear {
                    foot = foot + f * (19. * p.stretch) - Y * (1.5 * p.stretch);
                    // The opposite paw stays planted while this wrist folds.
                    let (reach, lift) = c.knead;
                    if s * reach > 0. {
                        foot = foot + f * (14.8 * reach.abs()) - Y * (9.4 * lift);
                    }
                    if s < 0. && p.wash > 0. {
                        // The raised wrist slides from muzzle to ear. A
                        // second pass over the same arc cleans the cheek.
                        let cheek = head + muzzle * 14. - muzzle.right() * (6. + 4. * p.wash)
                            + Y * (9. - 16. * p.wash);
                        foot = foot.mix(cheek, p.wash);
                    }
                    if c.ball > 0. {
                        foot = posture::bat(p, foot, s);
                    }
                }
                // A feline shoulder glides forward before the elbow opens.
                // Keep the three supporting feet in world space. A raised
                // wrist follows a higher arc than the withdrawing toes.
                let root = root + f * (5.6 * reach + 1.7 * fold) + Y * (1.45 * reach);
                if lead {
                    let direction = f.mix(V::heading(p.face as f32), 0.55).unit();
                    let target = head
                        + direction * (18.8 + 1.4 * c.probe)
                        + right * (s * 6.)
                        + Y * (11.9 + 3.4 * c.probe + 2.5 * c.landing);
                    foot = foot.mix(target, reach) - Y * (6.6 * fold) + axis * (s * 1.6 * fold);
                } else if !rear && c.landing > 0. {
                    foot = foot + f * (12.6 * c.landing) - Y * (3.6 * c.landing);
                }
                foot = foot.mix(root + f * 6. + Y * 5., tuck);
                let (phase, weight) = c.touchdown;
                if weight > 0. {
                    // The two forefeet take the impact before the heels.
                    // Lock to a torso-independent floor target through the
                    // compression, then lift one wrist at a time to recover.
                    let (contact, release, ahead) = if rear {
                        (0.66, 0.78, -11. - 12. * body)
                    } else if lead {
                        (0.57, 0.71, 5.4)
                    } else {
                        (0.61, 0.75, 2.1)
                    };
                    let catch = posture::ease((phase - contact + 0.16) / 0.16);
                    let retract = posture::ease((phase - release) / 0.18);
                    let lift = 4. * (1. - catch) + 13. * retract * (1. - retract);
                    let target = f * ahead + right * (s * 5.35) + Y * (20.5 - lift);
                    foot = foot.mix(target, weight * catch * (1. - retract));
                }
                let folded = if rear {
                    V(-8. + 3. * s, 11., 8.)
                } else {
                    V(2. + s * 4.2, 12., 16.)
                };
                foot = foot.mix(folded + bed, rest);
                foot = foot.mix(
                    root + Y * (14. * legs) + f * (if rear { -4. } else { 5. }) + right * (s * 1.7),
                    grip,
                );
                let hinge = if heitan {
                    if rear {
                        2.65
                    } else {
                        -1.97
                    }
                } else if rear {
                    3.85
                } else {
                    -2.45
                };
                let knee = root.mix(foot, 0.49)
                    + f * hinge
                        * (1. + lift * 0.7 + 0.74 * step.fold)
                        * (1. - 0.48 * c.arch)
                        * (1. - rest)
                    + axis * (s * (0.65 + lift))
                    + Y * (3.9 * reach - 3.5 * fold + 2. * p.wash);
                let (knee, foot) = if swing == 0. {
                    (knee, foot)
                } else {
                    (
                        root + (knee - root).rotate(right, swing),
                        root + (foot - root).rotate(right, swing),
                    )
                };
                if GUIDE {
                    let row = 11 + 6 * rear as usize + 3 * (s > 0.) as usize;
                    points[row..row + 3].copy_from_slice(&[root, knee, foot].map(Into::into));
                    continue;
                }
                // Round a flexing elbow with a quadratic arc. The radius
                // decreases along the upper leg and fills back out at the
                // toes. Keep the end point on the original footfall track.
                let high = root.mix(knee, 0.69);
                let low = knee.mix(foot, 0.39);
                let bend = (high + low + knee * 2.) * 0.25;
                if heitan {
                    let upper = if rear { 7.42 } else { 6.26 };
                    self.sweep(root - Y * 1.6, bend, upper, 5.05, fur(6.9));
                    let wrist =
                        low.mix(foot, 0.46) - Y * (1.86 * fold + 1.4 * reach + 1.27 * step.fold);
                    self.sweep(bend, wrist, 5.05, 3.95, fur(3.2));
                    self.sweep(wrist, foot, 3.95, 3.74, fur(2.2));
                } else {
                    let upper = if rear { 6.8 } else { 5.75 };
                    self.sweep(root - Y * 1.6, high, upper, 4.76, fur(7.2));
                    self.sweep(high, bend, 4.76, 4.32, fur(2.6));
                    self.sweep(bend, low, 4.32, 3.85, fur(2.2));
                    if reach > 0. || fold > 0. {
                        let wrist = low.mix(foot, 0.64) - Y * (2.6 * fold + 1.35 * reach);
                        let width = 3.78 - 0.70 * reach - 0.34 * fold;
                        self.sweep(low, wrist, 3.85, width, fur(1.62));
                        self.sweep(wrist, foot, width, 3.68, fur(1.45));
                    } else {
                        self.sweep(low, foot, 3.85, 3.68, fur(2.2));
                    }
                }
                let (sn, cs) = (0.82 * step.fold * (1. - grip) * (1. - reach) - swing).sin_cos();
                let mut toe = (f * cs + Y * sn).mix(Z, rest);
                if !rear {
                    toe = toe
                        .mix(X * s, c.ball * c.bat)
                        .mix(-Y, p.wash * (if s < 0. { 1. } else { 0. }))
                        .mix(V::heading(p.face as f32) + Y * 0.26, reach)
                        .mix(Y, fold * 0.84);
                }
                if heitan {
                    let load = (squash + 0.28 * c.landing).min(1.) * (1. - lift);
                    let pad = foot + toe * 1.85 - Y * 0.33;
                    // A soft oval mitten flattens under weight without
                    // sinking below the floor. Toe direction still follows
                    // a folded wrist or a sideways reach for the ball.
                    self.solid(
                        pad,
                        [f, right, Y],
                        V(4.76 + load * 0.45, 4.2 + load * 0.55, 4.03),
                        fur(2.2),
                    );
                } else {
                    self.sweep(foot, foot + toe * 2.14, 3.68, 3.73, fur(1.55));
                }
                if reach > 0. && self.zoom > 1.6 {
                    let amount = posture::ease(reach);
                    // Three overlapping toe volumes, never three detached
                    // spheres. Pad width eases open near contact.
                    for j in [-1.0_f32, 0., 1.] {
                        let end = foot
                            + toe * (2.1 + amount * (2.5 - 0.62 * j.abs()))
                            + axis * (j * 2.22 * amount)
                            + Y * (0.61 * amount);
                        self.oval(end, V(1.96, 1.97, 1.96), fur(0.45));
                    }
                }
            }
        }

        // Integrate a travelling bend, not a changing end point. Each
        // link keeps its length as the tail uncurls into the slipstream.
        let root = (hips - hind * 6.6 - Y * 3.5).mix(V(-16., 4., -2.) + bed, rest);
        let mut prev = root;
        let mut radius = 5.9;
        if GUIDE {
            points[23] = root.into();
        }
        let links = posture::tail(p, run, cycle.bank, f, joints.sway.to_radians());
        for (i, (segment, next)) in links.enumerate() {
            let b = prev + segment * tail;
            if GUIDE {
                points[24 + i] = b.into();
            } else {
                self.sweep(prev, b, radius, next, fur(if i == 0 { 6. } else { 0.68 }));
            }
            prev = b;
            radius = next;
        }
        let raise = arch + joints.head.to_radians();
        if GUIDE || (heitan && self.skin.collar.is_none()) {
            self.head::<GUIDE>(head, p, rest, run, raise, points);
            return;
        }
        let collar = (head + Y * 7.65 - f * 4.3).mix(shoulder, nap);
        self.solid(collar, [f, right, Y], V(7.3, 12.05, 8.6), self.coat.collar);
        let bell =
            collar + (Y * 9.6 + f * 6.5 + right * (run * 2.45 * (a - 0.8).sin())) * (1. - nap);
        match self.skin.charm {
            Charm::Bell => self.oval(bell, V(2.56, 2.56, 2.56), GOLD),
            Charm::Bow => {
                for side in [-1., 1.] {
                    self.sweep(
                        bell,
                        bell + right * (side * 5.4),
                        1.0,
                        3.1,
                        self.coat.collar,
                    );
                }
                self.oval(bell + f, V(2.1, 2.1, 2.1), GOLD);
            }
            Charm::None => {}
        }
        self.head::<false>(head, p, rest, run, raise, points);
    }
    pub fn draw(&mut self, dst: &mut PixmapMut<'_>, p: &Pose, x: f32, y: f32, outline: bool) {
        let scale = p.scale.clamp(0.1, 10.);
        let detailed =
            p.rig_phase >= 1. && u64::from(dst.width()) * u64::from(dst.height()) <= 640 * 420;
        let ss = if scale < 2.2 || detailed { 2usize } else { 1 };
        let extra = self.rig.as_deref().map_or(0., |rig| {
            let (body, _, tail) = rig.proportions();
            ((body - 1.).max(0.) + (tail - 1.).max(0.)) * 36.
        });
        let radius = ((84. + extra) * scale).ceil() as i32;
        let left = (x.floor() as i32 - radius).max(0);
        let top = (y.floor() as i32 - radius).max(0);
        let w = (x.floor() as i32 + radius + 1).min(dst.width() as i32) - left;
        let h = (y.floor() as i32 + radius + 1).min(dst.height() as i32) - top;
        if w <= 0 || h <= 0 {
            return;
        }
        let (w, h) = (w as usize * ss, h as usize * ss);
        crate::surface::prepare(
            &mut self.pixels,
            self.width,
            self.bounds,
            w * h,
            Pixel {
                z: f32::NEG_INFINITY,
                color: 0,
            },
        );
        self.width = w;
        self.height = h;
        self.zoom = scale * ss as f32;
        self.bounds = [w, h, 0, 0];
        self.center = V(
            (x - left as f32) * ss as f32,
            (y - top as f32) * ss as f32,
            0.,
        );
        let scale = self.rig.as_deref().map_or((1., 1., 1.), Rig::proportions);
        let joints = self
            .rig
            .as_deref_mut()
            .map(|rig| rig.pose(p))
            .unwrap_or_default();
        self.cat::<false>(p, scale, joints, &mut []);
        self.light_coat(p.cat.heitan);
        if ss == 2 {
            self.composite::<2>(dst, left as usize, top as usize, outline);
        } else {
            self.composite::<1>(dst, left as usize, top as usize, outline);
        }
    }
    fn composite<const SS: usize>(
        &self,
        dst: &mut PixmapMut<'_>,
        left: usize,
        top: usize,
        outline: bool,
    ) {
        let (w, h) = (self.width, self.height);
        let [a, b, c, d] = self.bounds;
        if a >= c || b >= d {
            return;
        }
        let r = if outline {
            (self.zoom * 1.33).round().max(1.) as usize
        } else {
            0
        };
        let m = (r * 7 + 5) / 10;
        let stride = dst.width() as usize;
        let out = dst.data_mut();
        // Expand only rows that can supply a horizontal, vertical or diagonal
        // outline tap. A thin tail used to cost as much as a solid rectangle.
        for v in b.saturating_sub(r) / SS..(d + r).min(h).div_ceil(SS) {
            let mut start = w;
            let mut end = 0;
            let mut cover = |y: usize, pad: usize| {
                let [x0, x1] = self.spans[y];
                if x1 != 0 {
                    start = start.min(x0.saturating_sub(pad));
                    end = end.max(x1 + pad);
                }
            };
            for y in v * SS..v * SS + SS {
                cover(y, r);
                if outline {
                    cover(y.saturating_sub(r), 0);
                    cover((y + r).min(h - 1), 0);
                    cover(y.saturating_sub(m), m);
                    cover((y + m).min(h - 1), m);
                }
            }
            if end == 0 {
                continue;
            }
            let lo = start / SS;
            let hi = end.min(w).div_ceil(SS);
            let offset = (top + v) * stride + left;
            let row = &mut out[4 * (offset + lo)..4 * (offset + hi)];
            for (u, px) in (lo..hi).zip(row.chunks_exact_mut(4)) {
                let x = u * SS;
                let y = v * SS;
                let sample = |x: usize, y: usize| {
                    let rgba = self.pixels[y * w + x].color;
                    if rgba != 0 || !outline {
                        return rgba;
                    }
                    let l = x.saturating_sub(m);
                    let rt = (x + m).min(w - 1);
                    let t = y.saturating_sub(m) * w;
                    let bot = (y + m).min(h - 1) * w;
                    let occupied = |i: usize| self.pixels[i].color != 0;
                    if occupied(y * w + x.saturating_sub(r))
                        || occupied(y * w + (x + r).min(w - 1))
                        || occupied(y.saturating_sub(r) * w + x)
                        || occupied((y + r).min(h - 1) * w + x)
                        || occupied(t + l)
                        || occupied(t + rt)
                        || occupied(bot + l)
                        || occupied(bot + rt)
                    {
                        u32::from_le_bytes([255, 255, 248, 255])
                    } else {
                        0
                    }
                };
                let color = if SS == 1 {
                    sample(x, y)
                } else {
                    // Separate channels into 16-bit lanes. Four bytes sum to
                    // at most 1020, so no carry crosses into a neighbour.
                    const MASK: u64 = 0x00ff_00ff_00ff_00ff;
                    let wide = |c: u32| ((c as u64) | ((c as u64) << 24)) & MASK;
                    let sum = wide(sample(x, y))
                        + wide(sample(x + 1, y))
                        + wide(sample(x, y + 1))
                        + wide(sample(x + 1, y + 1));
                    let avg = (sum >> 2) & MASK;
                    (avg | (avg >> 24)) as u32
                };
                if color >> 24 != 0 {
                    px.copy_from_slice(&color.to_le_bytes());
                }
            }
        }
    }

    // Scalar oracle for the row culling and integer supersample resolve.
    #[cfg(test)]
    fn composite_reference<const SS: usize>(
        &self,
        dst: &mut PixmapMut<'_>,
        left: usize,
        top: usize,
        outline: bool,
    ) {
        let ss = SS;
        let (w, h) = (self.width, self.height);
        let r = if outline {
            (self.zoom * 1.33).round().max(1.) as usize
        } else {
            0
        };
        let [a, b, c, d] = self.bounds;
        let stride = dst.width() as usize;
        let out = dst.data_mut();
        for v in b.saturating_sub(r) / ss..(d + r).min(h).div_ceil(ss) {
            for u in a.saturating_sub(r) / ss..(c + r).min(w).div_ceil(ss) {
                let mut sum = [0u32; 4];
                for j in 0..ss {
                    for i in 0..ss {
                        let (x, y) = (u * ss + i, v * ss + j);
                        let idx = y * w + x;
                        let mut color = self.pixels[idx].color;
                        if color == 0 && outline {
                            let lo = x.saturating_sub(r);
                            let hi = (x + r).min(w - 1);
                            let up = y.saturating_sub(r);
                            let dn = (y + r).min(h - 1);
                            let m = (r * 7 + 5) / 10;
                            let l = x.saturating_sub(m);
                            let t = y.saturating_sub(m);
                            let rt = (x + m).min(w - 1);
                            let bot = (y + m).min(h - 1);
                            if [
                                y * w + lo,
                                y * w + hi,
                                up * w + x,
                                dn * w + x,
                                t * w + l,
                                t * w + rt,
                                bot * w + l,
                                bot * w + rt,
                            ]
                            .iter()
                            .any(|&n| self.pixels[n].color != 0)
                            {
                                color = u32::from_le_bytes([255, 255, 248, 255]);
                            }
                        }
                        for (v, c) in sum.iter_mut().zip(color.to_le_bytes()) {
                            *v += c as u32;
                        }
                    }
                }
                if sum[3] > 0 {
                    let idx = ((top + v) * stride + left + u) * 4;
                    for n in 0..4 {
                        out[idx + n] = (sum[n] / (ss * ss) as u32) as u8;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Pixmap;

    fn skeleton(p: &Pose, body: f32) -> [V; 42] {
        let mut points = [[0.; 3]; 42];
        Volume::skeleton(p, &[body, 1., 1., 0., 0., 0., 0., 0.], &mut points);
        points.map(|[x, y, z]| V(x, y, z))
    }

    #[test]
    fn sleep_silhouette_stays_near_its_standing_center() {
        check_sleep_silhouette(false);
    }

    #[test]
    fn heitan_sleep_silhouette_stays_near_its_standing_center() {
        check_sleep_silhouette(true);
    }

    fn check_sleep_silhouette(heitan: bool) {
        let mut volume = Volume::default();
        let mut frame = Pixmap::new(192, 192).unwrap();
        let mut centroid = |p: &Pose| {
            frame.data_mut().fill(0);
            volume.draw(&mut frame.as_mut(), p, 96., 96., false);
            let mut moment = 0.;
            let mut area = 0.;
            for (i, pixel) in frame.pixels().iter().enumerate() {
                let alpha = f64::from(pixel.alpha());
                moment += ((i % 192) as f64 - 95.5) * alpha;
                area += alpha;
            }
            moment / area
        };
        // Include the startup stance above and to the left of the cursor.
        let headings = (0..32).map(|i| i as f64 * std::f64::consts::TAU / 32.);
        for angle in headings.chain([0.55]) {
            let mut p = Pose {
                scale: 1.,
                face: angle,
                spine: angle,
                tail: angle,
                time: 3.,
                ..Pose::default()
            };
            p.cat.heitan = heitan;
            let start = centroid(&p);
            for k in 1..=32 {
                p.nap = k as f64 / 32.;
                p.time = 3. + p.nap * 1.1;
                let shift = (centroid(&p) - start).abs();
                // The tail wraps around the feet and changes the outline
                // most in mid-turn. Test the silhouette as well as joints.
                let limit = if k == 32 { 1.3 } else { 3. };
                assert!(shift < limit, "angle {angle}, sample {k}, shift {shift}");
            }
        }
    }

    #[test]
    fn sleep_and_wake_fold_around_the_same_horizontal_support() {
        for body in [0.75, 1., 1.25] {
            for heading in 0..32 {
                let angle = heading as f64 * std::f64::consts::TAU / 32.;
                let mut p = Pose {
                    face: angle,
                    spine: angle,
                    tail: angle,
                    ..Pose::default()
                };
                let stance = skeleton(&p, body);
                let anchor = horizontal_support(stance[0], stance[4], stance[5]);
                for step in 1..=120 {
                    let u = step as f64 / 60.;
                    p.nap = 1. - (u - 1.).abs();
                    p.time = 1.7 + u;
                    let points = skeleton(&p, body);
                    let support = horizontal_support(points[0], points[4], points[5]);
                    assert!((support - anchor).abs() < 1e-5, "{body} {angle} {step}");
                    // Even during a half-turn, the two girdles stay apart.
                    let spine = points[4] - points[0];
                    assert!(spine.dot(spine) > 7. * 7., "{body} {angle} {step}");
                }
            }
        }
    }

    #[test]
    fn head_tilt_rotates_the_ears_without_tipping_the_body() {
        for angle in [0.55, 2.51, 4.2, 5.3] {
            let mut p = Pose {
                face: angle,
                spine: angle,
                tail: angle,
                wash: 0.7,
                ..Pose::default()
            };
            let sample = |p: &Pose| {
                let mut points = [[0.; 3]; 42];
                Volume::skeleton(p, &[1., 1., 1., 0., 0., 0., 0., 0.], &mut points);
                points
            };
            let before = sample(&p);
            p.cat.head_tilt = 0.2;
            let after = sample(&p);
            assert_ne!(before[7], after[7]);
            assert_ne!(before[8], after[8]);
            assert_eq!(&before[..6], &after[..6]);
            assert_eq!(&before[11..], &after[11..]);
        }
    }

    #[test]
    fn a_glance_turns_the_head_and_curls_only_the_tip_at_every_heading() {
        let sample = |p: &Pose| {
            let mut joints = [[0.; 3]; 42];
            Volume::skeleton(p, &[1., 1., 1., 0., 0., 0., 0., 0.], &mut joints);
            joints.map(|[x, y, z]| V(x, y, z))
        };
        for i in 0..64 {
            let angle = (i % 32) as f64 * std::f64::consts::TAU / 32.;
            let mut p = Pose {
                face: angle,
                spine: angle,
                tail: angle,
                time: 0.48,
                // The washing paw also has a target on the cheek.
                wash: if i < 32 { 0. } else { 0.72 },
                ..Pose::default()
            };
            let still = sample(&p);
            for (x, y) in [(-1., 0.), (1., 0.), (0., -1.), (0., 1.)] {
                p.attention.head = (x, y);
                p.attention.tip = x + y;
                let moved = sample(&p);
                // Midpoint between the eyes, projected onto the request.
                let delta = (moved[9] + moved[10] - still[9] - still[10]) * 0.5;
                let request = V(x, TILT.0 * y, TILT.1 * y);
                assert!(delta.dot(request) > 0.01 && delta.dot(delta) < 2.3);
                for k in (0..6).chain(11..34) {
                    let d = moved[k] - still[k];
                    assert_eq!(d.dot(d), 0., "anchor, limb or tail root {k} moved");
                }
                for k in 24..42 {
                    let link = moved[k] - moved[k - 1];
                    assert!((link.dot(link).sqrt() - 36.6 / 18.).abs() < 1e-5);
                }
                let tip = moved[41] - still[41];
                assert!((1.0..6.25).contains(&tip.dot(tip)));
            }
        }
    }

    #[test]
    fn both_pupils_follow_screen_motion_independently_of_the_skull() {
        let mut v = Volume::default();
        let mut draw = |eyes| {
            let mut image = Pixmap::new(224, 224).unwrap();
            let mut p = Pose {
                face: std::f64::consts::FRAC_PI_2,
                scale: 3.,
                ..Default::default()
            };
            p.attention.eyes = eyes;
            v.draw(&mut image.as_mut(), &p, 112., 112., false);
            image
        };
        for (x, y) in [(1., 0.), (0., 1.)] {
            let before = draw((-x, -y));
            let after = draw((x, y));
            let mut shift = [0.; 2];
            for (i, (a, b)) in before.pixels().iter().zip(after.pixels()).enumerate() {
                if a == b {
                    continue;
                }
                // The newly covered edge of each iris darkens. Test the
                // signed displacement on each half of the face separately.
                let side = usize::from(i % 224 >= 112);
                let dx = (i % 224) as f32 - [90., 134.][side];
                let dy = (i / 224) as f32 - 112.;
                assert!(dx.abs() < 19. && dy.abs() < 19. && a.alpha() == b.alpha());
                shift[side] += (dx * x + dy * y) * (a.green() as f32 - b.green() as f32);
            }
            assert!(shift.iter().all(|n| *n > 1000.), "{shift:?}");
        }
    }

    #[test]
    fn scanline_resolve_matches_scalar_at_both_sample_rates_and_cropped_edges() {
        let mut v = Volume::default();
        for outline in [false, true] {
            for (k, (scale, x, y)) in [
                (1.0_f32, 104.3_f32, 94.2_f32),
                (1.25, 0.5, 1.),
                (2.19, 188.1, 172.),
                (2.2, 79., 87.),
                (3., 4., 173.),
                (2.6, 191., 0.),
                (0.5, -36., 22.),
            ]
            .into_iter()
            .enumerate()
            {
                let pose = Pose {
                    scale,
                    face: k as f64 * 0.96,
                    step: 1.7,
                    nap: if k == 1 || k == 3 { 1. } else { 0. },
                    run: if k % 2 == 0 { 1. } else { 0. },
                    speed: 250.,
                    ..Default::default()
                };
                let mut result = Pixmap::new(191, 173).unwrap();
                result.fill(tiny_skia::Color::from_rgba8(3, 155, 250, 180));
                let mut reference = result.clone();
                v.draw(&mut result.as_mut(), &pose, x, y, outline);
                let radius = (84. * scale).ceil();
                let left = (x.floor() - radius).max(0.) as usize;
                let top = (y.floor() - radius).max(0.) as usize;
                if scale < 2.2 {
                    v.composite_reference::<2>(&mut reference.as_mut(), left, top, outline);
                } else {
                    v.composite_reference::<1>(&mut reference.as_mut(), left, top, outline);
                }
                assert!(
                    result.data() == reference.data(),
                    "case {k}, outline {outline}"
                );
            }
        }
    }

    #[test]
    fn palette_does_not_change_the_rig_and_can_be_reset() {
        for heitan in [false, true] {
            check_palette(heitan);
        }
    }

    fn check_palette(heitan: bool) {
        let mut v = Volume::default();
        let mut pose = Pose {
            face: 1.14,
            scale: 2.,
            ..Default::default()
        };
        pose.cat.heitan = heitan;
        let render = |v: &mut Volume| {
            let mut image = Pixmap::new(240, 240).unwrap();
            v.draw(&mut image.as_mut(), &pose, 120., 120., false);
            image
        };
        let default = render(&mut v);
        let mut pet: crate::model::Pet =
            serde_json::from_str(include_str!("../../pets/cat.pet.json")).unwrap();
        let original = pet.clone();
        for target in [0, 1, 2] {
            pet.clone_from(&original);
            match target {
                0 => pet.body = "#F58D27".into(),
                1 => pet.inner = "#C35B42".into(),
                _ => pet.iris = "#84D0EF".into(),
            }
            v.set_coat(&pet);
            let changed = render(&mut v);
            assert!(default.data() != changed.data(), "heitan={heitan}, target={target}");
            assert!(default.data().iter().skip(3).step_by(4).eq(changed
                .data()
                .iter()
                .skip(3)
                .step_by(4)));
        }
        v.set_coat(&original);
        assert!(default.data() == render(&mut v).data());
    }

    #[test]
    fn poses_fit_the_same_buffer_and_sleep_folds_the_tail_in() {
        let mut v = Volume::default();
        let mut frame = Pixmap::new(600, 600).unwrap();
        let mut samples = [Pose {
            scale: 2.48,
            face: 0.28,
            ..Default::default()
        }; 16];
        samples[1].cat.back = 1.;
        samples[2].cat.back = 1.;
        samples[2].cat.probe = 1.;
        samples[2].hit = 1.;
        samples[2].paw = -1;
        samples[3].stretch = 1.;
        samples[4].cat.arch = 1.;
        samples[4].cat.jaw = 1.;
        samples[5].cat.lick = 1.;
        samples[5].cat.tongue = 1.;
        samples[5].blink = 1.;
        samples[6].wash = 1.;
        samples[7].nap = 1.;
        for (i, p) in samples[8..12].iter_mut().enumerate() {
            p.run = 1.;
            p.speed = if i < 2 { 100. } else { 280. };
            p.step = (i as f64 + 0.5) * std::f64::consts::PI;
        }
        for (i, p) in samples[12..14].iter_mut().enumerate() {
            p.cat.coil = 1.;
            p.cat.turn = if i == 0 { 1. } else { -1. };
            p.face += 0.81 * p.cat.turn as f64;
            p.tail -= 0.54 * p.cat.turn as f64;
            p.run = 0.73;
            p.speed = 86.;
        }
        for (i, p) in samples[14..].iter_mut().enumerate() {
            p.cat.ball = 1.;
            p.cat.bat = 1.;
            p.cat.ball_x = if i == 0 { 18. } else { -18. };
        }
        let mut width = [0; 16];
        let mut cap = 0;
        for (i, p) in samples.iter().enumerate() {
            frame.data_mut().fill(0);
            v.draw(&mut frame.as_mut(), p, 300., 300., false);
            let [x, y, r, b] = v.bounds;
            assert!(x > 0 && y > 0 && r < v.width && b < v.height);
            width[i] = r - x;
            if i == 0 {
                cap = v.pixels.capacity();
            }
            assert_eq!(cap, v.pixels.capacity());
        }
        assert!(width[7] < width[0]);
        assert!(width[2] > width[1]);
    }

    #[test]
    fn coat_welds_contacts_but_keeps_occlusions_and_detail() {
        assert_eq!(std::mem::size_of::<Pixel>(), 8);
        let mut p = Pixel {
            z: f32::NEG_INFINITY,
            color: 0,
        };
        let a = V(-0.8, 0., 0.6);
        let b = V(0.8, 0., 0.6);
        p.surface(12., a, COAT, 6.);
        p.surface(12., b, COAT, 6.);
        let [x, _, z, tag] = p.color.to_le_bytes();
        assert!(x.abs_diff(127) <= 1 && z >= 126 && tag == 0);
        assert!((p.z - 13.).abs() < 1e-4);
        let mid = p.color;
        p.surface(4., b, COAT, 6.);
        assert_eq!(p.color, mid);
        p.surface(14., Z, JADE, 0.);
        p.surface(13.9, b, COAT, 6.);
        assert_eq!(p.color, JADE.shade(Z));
        p.surface(22., a, COAT, 6.);
        assert_eq!(p.z, 22.);
        assert!(p.color.to_le_bytes()[0] < 30);
    }

    #[test]
    fn cropped_turns_and_resizes_match_clean_buffers() {
        let mut used = Volume::default();
        for (i, &(x, scale)) in [
            (110., 1.25),
            (109.4, 1.25),
            (-82., 1.),
            (21., 2.5),
            (169., 1.75),
            (45.3, 1.),
            (114., 1.25),
        ]
        .iter()
        .enumerate()
        {
            let angle = i as f64 * 1.84;
            let pose = Pose {
                face: angle,
                spine: angle - 0.3,
                tail: angle - 0.6,
                time: angle,
                run: 1.,
                speed: 257.,
                step: angle,
                scale,
                ..Default::default()
            };
            let frame = |v: &mut Volume| {
                let mut image = Pixmap::new(224, 208).unwrap();
                v.draw(&mut image.as_mut(), &pose, x, 97.3, true);
                image
            };
            assert!(frame(&mut used).data() == frame(&mut Volume::default()).data());
        }
    }

    #[test]
    fn flight_lengthens_the_body_without_changing_the_head_anchor() {
        let mut v = Volume::default();
        let mut dst = Pixmap::new(240, 240).unwrap();
        let mut width = |step| {
            let p = Pose {
                step,
                scale: 1.25,
                run: 1.,
                speed: 270.,
                ..Default::default()
            };
            v.draw(&mut dst.as_mut(), &p, 120., 120., true);
            let [l, _, r, _] = v.bounds;
            (r - l) as f32 / v.zoom
        };
        let quarter = std::f64::consts::FRAC_PI_2;
        assert!(width(3. * quarter) > width(quarter) + 6.);
    }

    #[test]
    fn imported_rig_changes_geometry_and_invalid_replacement_keeps_it() {
        let mut v = Volume::default();
        let p = Pose {
            state: "idle",
            time: 0.5,
            face: 0.5,
            scale: 1.5,
            ..Default::default()
        };
        let render = |v: &mut Volume| {
            let mut out = Pixmap::new(300, 300).unwrap();
            v.draw(&mut out.as_mut(), &p, 150., 150., true);
            out
        };
        let neutral = render(&mut v);
        assert!(v.set_rig(r#"{"version":1}"#));
        assert!(render(&mut v).data() == neutral.data());
        for property in ["head", "spine", "front", "back", "sway"] {
            let data = format!(r#"{{"version":1,"clips":{{"idle":[{{"{property}":19}}]}}}}"#);
            assert!(v.set_rig(&data));
            assert!(render(&mut v).data() != neutral.data(), "{property}");
        }
        assert!(v.set_rig(include_str!("../../examples/ink-cat.rig.json")));
        let authored = render(&mut v);
        assert!(authored.data() != neutral.data());
        assert!(!v.set_rig(r#"{"version":1,"legs":99}"#));
        assert!(render(&mut v).data() == authored.data());
        assert!(v.set_rig(""));
        assert!(render(&mut v).data() == neutral.data());
    }
    #[test]
    fn long_body_and_extreme_joint_angles_fit_the_overlay() {
        let mut v = Volume::default();
        let mut dst = Pixmap::new(216, 216).unwrap();
        assert!(v.set_rig(
            r#"{"version":1,"body":1.25,"legs":1.25,"tail":1.25,
             "clips":{"run":[{"head":30,"spine":20,"front":40,"back":-40,"sway":60},
                              {"head":-30,"spine":-20,"front":-40,"back":40,"sway":-60}]}}"#
        ));
        for k in 0..48 {
            let a = k as f64 * std::f64::consts::TAU / 48.;
            let p = Pose {
                state: "run",
                scale: 1.,
                run: 1.,
                speed: 350.,
                step: a * 5.,
                spine: a,
                face: a,
                tail: a,
                time: 1. + a,
                roll: a * 3.,
                ..Default::default()
            };
            v.draw(&mut dst.as_mut(), &p, 108., 108., true);
            let [l, t, r, b] = v.bounds;
            assert!(l > 1 && t > 1 && r + 1 < v.width && b + 1 < v.height);
        }
    }

    #[test]
    fn depth_test_is_draw_order_independent() {
        let mut renderer = Volume {
            width: 96,
            height: 96,
            zoom: 2.,
            center: V(48., 48., 0.),
            bank: (0., 1.),
            ..Default::default()
        };
        renderer.pixels.resize(
            96 * 96,
            Pixel {
                z: f32::NEG_INFINITY,
                color: 0,
            },
        );
        let z = V(0., -TILT.1, TILT.0);
        let r = V(8., 8., 8.);
        renderer.oval(z * 3., r, JADE);
        let first = renderer.pixels[48 * 96 + 48];
        assert!(first.color != 0 && first.z > 20.);
        renderer.oval(z * (-3.), r, GOLD);
        assert_eq!(renderer.pixels[48 * 96 + 48].color, first.color);
        renderer.oval(z * 6., r, GOLD);
        assert_ne!(renderer.pixels[48 * 96 + 48].color, first.color);
    }
    #[test]
    fn rotation_and_pose_samples_stay_inside_the_overlay() {
        let mut v = Volume::default();
        let mut out = Pixmap::new(220, 220).unwrap();
        let mut cap = 0;
        for i in 0..48 {
            let angle = i as f64 * std::f64::consts::TAU / 48.;
            let p = Pose {
                face: angle,
                spine: angle - 0.2,
                tail: angle - 0.3,
                run: 1.,
                speed: 280.,
                step: angle * 5.,
                time: angle,
                scale: 1.,
                roll: if i % 3 == 0 { angle } else { 0. },
                ..Default::default()
            };
            out.data_mut().fill(0);
            v.draw(&mut out.as_mut(), &p, 110., 110., true);
            let [x, y, r, b] = v.bounds;
            assert!(x > 0 && y > 0 && r < v.width && b < v.height);
            if i == 0 {
                cap = v.pixels.capacity();
            }
            assert_eq!(v.pixels.capacity(), cap);
            assert!(out.data().chunks_exact(4).filter(|p| p[3] > 100).count() > 650);
        }
    }
}
