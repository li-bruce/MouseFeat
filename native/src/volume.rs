//! Small software 3D renderer for the original ink cat. Coordinates are in
//! cat units, with +Y towards the ground and +Z towards the viewer. Project
//! solid quadrics with an orthographic camera. The nearest surface wins.
//! Only the active 3D pet owns a depth buffer.
use crate::art::cat::Stride;
use crate::model::Pose;
use crate::rig::Rig;
use std::ops::{Add, Mul, Neg, Sub};
use tiny_skia::PixmapMut;

#[derive(Copy, Clone, Default, Debug)]
struct V(f32, f32, f32);
const X: V = V(1., 0., 0.);
const Y: V = V(0., 1., 0.);
const Z: V = V(0., 0., 1.);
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
    light: f32,
}
const fn paint(r: f32, g: f32, b: f32, gloss: f32) -> Material {
    Material {
        rgb: V(r, g, b),
        gloss,
        light: 0.,
    }
}
const COAT: Material = paint(54., 53., 72., 11.);
const CHEEK: Material = paint(76., 72., 91., 5.);
const PAW: Material = paint(49., 47., 64., 8.);
const PINK: Material = paint(247., 134., 154., 11.);
const GOLD: Material = paint(255., 177., 47., 68.);
const JADE: Material = paint(48., 192., 159., 24.);
const IRIS: Material = paint(184., 222., 104., 22.);
const BLACK: Material = paint(15., 15., 28., 5.);
const WHITE: Material = Material {
    rgb: V(255., 255., 249.),
    gloss: 0.,
    light: 1.,
};
const SILVER: Material = paint(154., 151., 170., 10.);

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
        let c = self.rgb * (0.45 + 0.64 * diffuse + self.light)
            + V(1., 0.96, 0.93) * glint
            + V(35., 44., 61.) * fill;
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
        let y = v.1 * 0.78 + v.2 * 0.62578;
        let z = v.2 * 0.78 - v.1 * 0.62578;
        let (s, c) = self.bank;
        V(v.0 * c - y * s, v.0 * s + y * c, z)
    }

    // Intersect a parallel ray with an arbitrarily oriented ellipsoid. Use
    // the inverse transpose of its basis to recover true surface normals.
    fn solid(&mut self, pos: V, axes: [V; 3], r: V, m: Material) {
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
                if depth <= pix.z {
                    continue;
                }
                let local = u * rx + v * ry + d * z;
                let normal = (a * local.0 + b * local.1 + c * local.2).unit();
                pix.z = depth;
                pix.color = m.shade(normal);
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
                if depth <= pix.z {
                    continue;
                }
                pix.z = depth;
                pix.color = m.shade(V(u - d.0 * t, v - d.1 * t, z) * (1. / (r + dr * t)));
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
        let gaze = V::heading(face + 0.38 * face.cos());
        let side = gaze.right();
        let pitch = 0.43 - 0.32 * nap + 0.03 * run * (p.step as f32).sin() + raise;
        let front = gaze * pitch.cos() - Y * pitch.sin();
        let down = front.cross(side);
        let (sn, cs) = (0.41 * gaze.0 + 0.10 * p.bank as f32 * run).sin_cos();
        let (side, down) = (side * cs + down * sn, down * cs - side * sn);
        let at_local = |x: f32, y: f32, z: f32| at + side * x + down * y + front * z;
        let axes = [side, down, front];
        self.solid(at, axes, V(16.8, 14.5, 13.6), COAT);
        let open = (1. - p.blink as f32).clamp(0., 1.);
        for sign in [-1., 1.] {
            let twitch = 0.52 * (time * 3.2 + sign).sin() + p.hit as f32 * 1.7;
            let base = at_local(sign * 10., -9., -0.4);
            let tip = at_local(sign * (14. + nap * 2.7), -21.3 + twitch + 6. * nap, -1.);
            self.sweep(base, tip, 7.05, 1.35, COAT);
            self.sweep(
                base.mix(tip, 0.18) + front * 3.4,
                base.mix(tip, 0.77) + front * 2.55,
                3.61,
                0.67,
                PINK,
            );
            let eye = at_local(6.85 * sign, 0., 11.65);
            self.solid(
                eye,
                axes,
                V(5.55, 0.75 + 6.22 * open, 2.15 + 0.43 * open),
                BLACK,
            );
            if open > 0.09 {
                self.solid(eye + front * 0.83, axes, V(4.98, 6.16 * open, 2.39), IRIS);
                let pupil =
                    eye + front * 2.28 + side * (0.60 * face.cos() - 0.37 * sign) - down * 0.23;
                self.solid(pupil, axes, V(3.32, 5.0 * open, 1.5), BLACK);
                self.oval(
                    pupil + front * 1.36 - side * 1.21 - down * (1.86 * open),
                    V(1.22, 1.22 * open, 1.22),
                    WHITE,
                );
                self.oval(
                    pupil + front * 1.27 + side * 1.36 + down * (1.93 * open),
                    V(0.58, 0.58 * open, 0.58),
                    WHITE,
                );
            }
            self.solid(
                at_local(2.1 * sign, 6., 12.35),
                axes,
                V(2.68, 2.12, 1.51),
                CHEEK,
            );
            for i in 0..2 {
                let j = i as f32;
                self.link(
                    at_local(6.9 * sign, 5.6 + 1.72 * j, 10.9),
                    at_local(sign * (20. - j), 4.4 + 5.3 * j, 10.),
                    0.33,
                    SILVER,
                );
            }
        }
        self.solid(at_local(0., 4.8, 14.), axes, V(1.8, 1.16, 1.1), PINK);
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
        let y = 2. + cycle.bob + 4.8 * squash + 3.8 * rest
            - (p.lift as f32) * 4.
            - (legs - 1.) * 12.8 * (1. - rest);
        let head = Y * (y - 4. + 0.48 * (t * 3.).sin() * (1. - run))
            + right * (run * a.sin() * 0.73 - 3.9 * cycle.bank);
        let shoulder = Y * (y + 2. + run * 1.1 * a.sin() + 1.45 * p.stretch)
            - f * 8.
            - right * (2.6 * cycle.bank);
        let length = 13. + run * 5.5 + stride * 4.9 + 6. * p.stretch;
        let hips = (shoulder - f * (length * body) - hind * 4.
            + right * (2. * run * (a - 0.67).sin() + 3.7 * cycle.bank)
            - Y * (2.3 + 2.1 * run * (a - 0.65).sin() + 10. * p.stretch))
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
        let belly = (hips + shoulder) * 0.5 + Y * (2.76 * stride - 2.6 + 1.8 * rest);
        let torso = ((shoulder - hips).unit() + f * 0.3).unit();
        let rib = torso.cross(Y).unit();
        let skin = [torso, rib, torso.cross(rib)];
        let height = 11.5 - stride * 1.46 - 1.8 * squash;
        self.solid(
            belly,
            skin,
            V(
                10.9 + (hips - shoulder).dot(hips - shoulder).sqrt() * 0.46,
                11.2,
                height,
            ),
            COAT,
        );
        self.oval(hips, V(11.8, 11.4, 11.8), COAT);
        self.oval(shoulder, V(10.7, 11.3, 10.7), COAT);
        // Undo the camera's depth foreshortening for ground travel. Keep the
        // heel independent of the up/down and fore/aft motion of the torso.
        let ground = V(f.0, 0., f.2 / 0.62578);
        for rear in [false, true] {
            let swing = (if rear { joints.back } else { joints.front }).to_radians();
            for s in [-1., 1.] {
                let root = (if rear { hips } else { shoulder }) + right * (s * 6.4) + Y * 3.7;
                // In camera coordinates the near side is -right when facing east.
                let step = cycle.foot(rear, -s);
                let lift = run * step.lift;
                let stance = root + f * (if rear { -1.6 } else { 1.8 }) + Y * (20.5 - root.1);
                let track =
                    f * (if rear {
                        -32. - length * (body - 1.)
                    } else {
                        -3.7
                    }) + right * (s * 6.4 + 1.3 * cycle.bank)
                        + ground * step.reach
                        + Y * (20.5 - (7.6 + 3.4 * cycle.gallop) * step.lift - 3. * step.fold);
                let mut foot = stance.mix(track, run);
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
                let knee = root.mix(foot, 0.53)
                    + f * (if rear { 4.4 } else { -2.7 }) * (1. + lift * 0.7 + 0.74 * step.fold);
                let (knee, foot) = if swing == 0. {
                    (knee, foot)
                } else {
                    (
                        root + (knee - root).rotate(right, swing),
                        root + (foot - root).rotate(right, swing),
                    )
                };
                self.sweep(root, knee, if rear { 6.55 } else { 4.84 }, 3.55, COAT);
                self.sweep(knee, foot, 3.55, 3.29, COAT);
                let (sn, cs) = (0.88 * step.fold * (1. - grip) * (1. - reach) - swing).sin_cos();
                let toe = f * cs + Y * sn;
                self.solid(
                    foot + toe,
                    [toe, right, Y * cs - f * sn],
                    V(5.02, 4., 3.55),
                    PAW,
                );
            }
        }
        let root = hips - hind * 7. - Y * 3.;
        let mut prev = root;
        for k in 1..=19 {
            let u = k as f32 / 19.;
            let wag =
                (t * 2.45 - u * 3.1).sin() * (1. - 0.64 * run) + run * 0.56 * (a - 2.35 * u).sin();
            let curl = u * (1.1 + 0.86 * (1. - run));
            let h = hind * (-(19. + 6. * run) * curl.sin())
                - Y * (24. * (1. - curl.cos()) * 0.69 + 4.1 * wag * u)
                + right * (u * u * (8. * wag + 5.8 * cycle.bank));
            let curled = f * (u * 24.) + right * (15. * (u * 2.4).sin()) + Y * (11. * u);
            let b = root + h.mix(curled, rest).rotate(-Y, joints.sway.to_radians() * u) * tail;
            self.sweep(prev, b, 4.0 - 1.64 * (u - 1. / 19.), 4.0 - 1.64 * u, COAT);
            prev = b;
        }
        let collar = head + Y * 8. - f * 5.;
        self.solid(collar, [f, right, Y], V(7.6, 12.85, 9.1), JADE);
        let bell = collar + Y * 9.4 + f * 5.1 + right * (run * 2.6 * (a - 0.5).sin());
        self.oval(bell, V(3.1, 3.1, 3.1), GOLD);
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
        let w = (x.ceil() as i32 + radius).min(dst.width() as i32) - left;
        let h = (y.ceil() as i32 + radius).min(dst.height() as i32) - top;
        if w <= 0 || h <= 0 {
            return;
        }
        let (w, h) = (w as usize * ss, h as usize * ss);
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
        self.pixels.resize(w * h, Pixel::default());
        self.pixels.fill(Pixel {
            z: f32::NEG_INFINITY,
            color: 0,
        });
        self.cat(p);
        self.composite(dst, left as usize, top as usize, ss, outline);
    }
    fn composite(
        &self,
        dst: &mut PixmapMut<'_>,
        left: usize,
        top: usize,
        ss: usize,
        outline: bool,
    ) {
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
        let z = V(0., -0.62578, 0.78);
        let r = V(8., 8., 8.);
        renderer.oval(z * 3., r, IRIS);
        let first = renderer.pixels[48 * 96 + 48];
        assert!(first.color != 0 && first.z > 20.);
        renderer.oval(z * (-3.), r, COAT);
        assert_eq!(renderer.pixels[48 * 96 + 48].color, first.color);
        renderer.oval(z * 6., r, COAT);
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
