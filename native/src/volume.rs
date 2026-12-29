//! Small software 3D renderer for the original ink cat. Coordinates are in
//! cat units, with +Y towards the ground and +Z towards the viewer. Project
//! solid quadrics with an orthographic camera. The nearest surface wins.
//! Only the active 3D pet owns a depth buffer.
mod coat;
mod face;
use crate::art::cat::Stride;
use crate::model::Pose;
use crate::rig::Rig;
use face::Face;
use std::ops::{Add, Mul, Neg, Sub};
use tiny_skia::PixmapMut;

#[derive(Copy, Clone, Default, Debug)]
struct V(f32, f32, f32);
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
    rig: Option<Box<Rig>>,
    pixels: Vec<Pixel>,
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
    fn head(&mut self, at: V, p: &Pose, nap: f32, run: f32, raise: f32) {
        let face = p.face as f32;
        let time = p.time as f32;
        let gaze = V::heading(face + 0.43 * face.cos());
        let side = gaze.right();
        let pitch = 0.406 - 0.31 * nap + 0.045 * run * (p.step as f32 - 0.6).sin() + raise;
        let front = gaze * pitch.cos() - Y * pitch.sin();
        let down = front.cross(side);
        let (sn, cs) =
            (0.28 * gaze.0 + 0.14 * p.bank as f32 * run + 0.035 * (time * 2.4).sin() * (1. - run))
                .sin_cos();
        let (side, down) = (side * cs + down * sn, down * cs - side * sn);
        let at_local = |x: f32, y: f32, z: f32| at + side * x + down * y + front * z;
        let axes = [side, down, front];
        let eyes = Face {
            open: (1. - p.blink as f32).clamp(0., 1.),
            look: 0.067 * face.cos(),
        };
        self.ellipsoid(at, axes, V(16.7, 14.3, 13.5), fur(3.0), Some(eyes));
        for sign in [-1., 1.] {
            let twitch = 0.43 * (time * 3.2 + sign).sin()
                + p.hit as f32 * 1.7
                + 1.0 * run * (p.step as f32 * 2. - 1.3 + sign * 0.28).sin();
            let base = at_local(sign * 9.35, -8., -0.8);
            let tip = at_local(
                sign * (12.8 + nap * 2.5),
                -20.8 + twitch + 4. * nap,
                -2. - 2.1 * run,
            );
            self.sweep(base, tip, 7.0, 1.85, fur(8.));
            self.sweep(
                base.mix(tip, 0.32) + front * 4.04,
                base.mix(tip, 0.79) + front * 2.94,
                2.72,
                0.64,
                PINK,
            );
            for i in 0..2 {
                let j = i as f32;
                self.link(
                    at_local(5.8 * sign, 6.4 + 1.53 * j, 11.8),
                    at_local(sign * (17.8 - j), 6.7 + 4.65 * j, 10.5),
                    0.235,
                    SILVER,
                );
            }
        }
        self.solid(at_local(0., 5.35, 13.1), axes, V(1.36, 0.87, 0.77), PINK);
    }
    fn cat(&mut self, p: &Pose) {
        let (body, legs, tail) = self.rig.as_deref().map_or((1., 1., 1.), Rig::proportions);
        let joints = self
            .rig
            .as_deref_mut()
            .map(|rig| rig.pose(p))
            .unwrap_or_default();
        let arch = joints.spine.to_radians();
        let (t, a) = (p.time as f32, p.step as f32);
        let rest = p.nap as f32;
        let tuck = (p.tuck as f32).max(p.lift as f32 * 0.68);
        let grip = p.grip as f32;
        let squash = p.squash as f32;
        let run = (p.run as f32) * (1. - rest) * (1. - tuck);
        let cycle = Stride::new(p, run);
        let f = V::heading(p.spine as f32);
        let right = f.right();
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
        let head = Y * (y - 5.1 + 0.56 * breath - 0.48 * cycle.bob + 1.75 * stride + 2.2 * rest)
            + f * (1.35 * stride + 1.5 * p.stretch)
            + right * (run * a.sin() * 0.73 - 3.9 * cycle.bank);
        let shoulder = Y
            * (y + 1.4 + run * 1.55 * (a - 0.19).sin() + 2.7 * p.stretch + 0.46 * breath)
            - f * 8.
            - right * (2.6 * cycle.bank);
        let length = 12. + run * 5.3 + stride * 6.65 + 6. * p.stretch;
        let hips = (shoulder - f * (length * body) - hind * 4.
            + right * (2. * run * (a - 0.67).sin() + 3.7 * cycle.bank)
            - Y * (1.45 + 3.2 * run * (a - 0.79).sin() + 11. * p.stretch))
            .mix(shoulder - f * 5. - right * 8., (rest + tuck * 0.65).min(1.));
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
            - Y * (1.77 + 3.18 * flex + 0.36 * breath + 0.89 * ripple)
            - right * (1.85 * cycle.bank + 0.64 * run * (a - 0.8).sin());
        let rib = 10.08 + 1.02 * flex - 0.85 * p.stretch + 0.34 * breath;
        let rump = 11.37 - 0.65 * stride + 0.36 * rest;
        let chest = 10.62 - 0.52 * stride;
        let lumbar = hips.mix(waist, 0.67);
        let thorax = waist.mix(shoulder, 0.33);
        let lumbar_r = rump * 0.22 + rib * 0.78;
        let thorax_r = chest * 0.22 + rib * 0.78;
        let crest = (lumbar + waist * 2. + thorax) * 0.25;
        self.sweep(hips, lumbar, rump, lumbar_r, COAT);
        self.sweep(lumbar, crest, lumbar_r, rib, fur(3.7));
        self.sweep(crest, thorax, rib, thorax_r, fur(3.7));
        self.sweep(thorax, shoulder, thorax_r, chest, fur(3.7));
        // The neck follows the head even in a deep bow or a custom pose.
        self.sweep(shoulder, head - f * 2., 10.25, 10.8, fur(4.5));
        // Undo the camera's depth foreshortening for ground travel. Keep the
        // heel independent of the up/down and fore/aft motion of the torso.
        let ground = V(f.0, 0., f.2 / TILT.1);
        for rear in [false, true] {
            let swing = (if rear { joints.back } else { joints.front }).to_radians();
            for s in [-1., 1.] {
                let base = if rear { hips } else { shoulder };
                let root = base + right * (s * 5.35) + Y * 2.85;
                // In camera coordinates the near side is -right when facing east.
                let step = cycle.foot(rear, -s);
                let lift = run * step.lift;
                let stance = root + f * (if rear { -1.6 } else { 1.8 }) + Y * (20.5 - root.1);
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
                let mut foot = stance.mix(track, run)
                    + f * (flight * push)
                    + Y * (if rear { flight * 3.35 } else { 0. });
                if !rear {
                    foot = foot + f * (16. * p.stretch) - Y * (3.8 * p.stretch);
                    if s * f.0 <= 0. && p.wash > 0. {
                        // Roll the near paw against the muzzle, allowing the
                        // depth buffer to uncover the cheek as it drops.
                        let cheek =
                            head + V::heading(p.face as f32) * 14. + right * (s * 8.) - Y * 2.;
                        foot = foot.mix(cheek, p.wash);
                    }
                }
                let reach = if !rear && (s > 0.) == (p.paw >= 0) {
                    p.hit as f32
                } else {
                    0.
                };
                foot = foot.mix(
                    head + V::heading(p.face as f32) * 24. + right * (s * 5.) + Y * 3.,
                    reach,
                );
                foot = foot.mix(root + f * 6. + Y * 5., tuck.max(rest));
                foot = foot.mix(
                    root + Y * (14. * legs) + f * (if rear { -4. } else { 5. }) + right * (s * 1.7),
                    grip,
                );
                let knee = root.mix(foot, 0.49)
                    + f * (if rear { 3.85 } else { -2.45 }) * (1. + lift * 0.7 + 0.74 * step.fold)
                    + right * (s * (0.65 + lift));
                let (knee, foot) = if swing == 0. {
                    (knee, foot)
                } else {
                    (
                        root + (knee - root).rotate(right, swing),
                        root + (foot - root).rotate(right, swing),
                    )
                };
                // Round a flexing elbow with a quadratic arc. The radius
                // decreases along the upper leg and fills back out at the
                // toes. Keep the end point on the original footfall track.
                let high = root.mix(knee, 0.69);
                let low = knee.mix(foot, 0.39);
                let bend = (high + low + knee * 2.) * 0.25;
                let upper = if rear { 6.8 } else { 5.75 };
                self.sweep(root - Y * 1.6, high, upper, 4.76, fur(7.2));
                self.sweep(high, bend, 4.76, 4.32, fur(2.6));
                self.sweep(bend, low, 4.32, 3.85, fur(2.2));
                self.sweep(low, foot, 3.85, 3.68, fur(2.2));
                let (sn, cs) = (0.82 * step.fold * (1. - grip) * (1. - reach) - swing).sin_cos();
                let toe = f * cs + Y * sn;
                self.sweep(foot, foot + toe * 2.14, 3.68, 3.73, fur(1.55));
            }
        }

        // Integrate a travelling bend, not a changing end point. Each
        // link keeps its length as the tail uncurls into the slipstream.
        let root = hips - hind * 6.6 - Y * 3.5;
        let mut prev = root;
        let mut radius = 5.9;
        let sweep = joints.sway.to_radians();
        let relax = 1. - run;
        let mut extended = V::default();
        for k in 1..=18 {
            let u = k as f32 / 18.;
            let v = u - 0.5 / 18.;
            let wave = (t * 2.4 - 3.35 * v).sin() * relax + 0.39 * run * (a - 3.7 * v).sin();
            let pitch = 0.18
                + relax * (2.25 * v + 0.37 * (3.9 * v).sin())
                + run * (0.22 * (std::f32::consts::TAU * v - 1.1).sin() + 0.20 * v)
                + (0.18 + 0.46 * v) * wave;
            let outward = hind.rotate(-Y, sweep * v + (0.24 + v * 0.58) * wave + cycle.bank * v);
            let (sn, cs) = pitch.sin_cos();
            extended = extended - (outward * cs + Y * sn) * (1.94 + 0.14 * relax);
            let curled = f * (u * 27.) + right * (16.5 * (u * 2.55).sin()) + Y * (10.3 * u);
            let b = root + extended.mix(curled, rest) * tail;
            let next = 3.12 + 2.78 * (1. - u).powi(7) - 1.17 * u * u;
            self.sweep(prev, b, radius, next, fur(if k == 1 { 6. } else { 0.68 }));
            prev = b;
            radius = next;
        }
        let collar = head + Y * 7.65 - f * 4.3;
        self.solid(collar, [f, right, Y], V(7.3, 12.05, 8.6), JADE);
        let bell = collar + Y * 9.6 + f * 6.5 + right * (run * 2.45 * (a - 0.8).sin());
        self.oval(bell, V(2.56, 2.56, 2.56), GOLD);
        self.head(head, p, rest, run, arch + joints.head.to_radians());
    }
    pub fn draw(&mut self, dst: &mut PixmapMut<'_>, p: &Pose, x: f32, y: f32, outline: bool) {
        let scale = p.scale.clamp(0.1, 10.);
        let ss = if scale < 2.2 { 2usize } else { 1 };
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
        self.bank = (p.roll as f32
            + 0.18 * p.dizzy as f32 * (17. * p.time as f32).sin()
            + 0.19 * p.lean as f32)
            .sin_cos();
        self.cat(p);
        self.light_coat();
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
