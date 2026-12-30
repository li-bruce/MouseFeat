//! Project a single short spine, a pair of shoulder/hip girdles and four
//! footfalls into the plane of the desktop. Coordinates are in pet units.
use super::*;
use std::f32::consts::{PI, TAU};
use Point as V;

const DOWN: V = V { x: 0., y: 1. };

fn smooth(x: f32) -> f32 {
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

// A shallow orbit around an ellipsoidal skull. Bias the camera towards a
// readable three-quarter pose for horizontal travel. The head still turns
// all the way away from the camera when the pointer goes north.
pub(super) struct View {
    yaw_sin: f32,
    yaw_cos: f32,
    pitch: f32,
    aim: V,
    sway: f32,
}

impl View {
    fn new(p: &Pose, run: f32) -> Self {
        let (dy, dx) = (p.face as f32).sin_cos();
        let (hx, hy) = p.attention.head;
        let mut yaw = dx.atan2(dy) - 0.93 * dx;
        // A rightward glance turns the skull the other way when seen from
        // behind. Fade continuously through profile, keeping the neck fixed.
        if hx != 0. {
            yaw += 0.125 * hx * yaw.cos();
        }
        let (sin, cos) = yaw.sin_cos();
        let awake = 1. - smooth(p.nap as f32);
        let cat = &p.cat;
        // Dipping to the chest rotates the muzzle inwards. Show the cheek
        // being washed even when we were facing away just before the action.
        let front = cat.lick.max(p.wash).max(cat.arch).max(cat.ball);
        let yaw = sin * (1. - front) - 0.51 * dx * cat.lick + 0.25 * dx * cat.arch;
        let pitch = dy * 1.68 * (1. - front) + 2.05 * cat.lick + 0.8 * cat.tongue - 1.4 * cat.jaw
            + 1.55 * cat.ball
            + 1.4 * hy;
        Self {
            yaw_sin: yaw * awake - 0.21 * (1. - awake),
            yaw_cos: 1. + ((cos - 1.) * (1. - front) - 0.13 * cat.lick) * awake,
            pitch: (pitch + 0.27 * run * (p.step as f32 * 2. - 0.5).sin()) * awake,
            aim: V::from_xy(
                (dx * (1. - front) + cat.ball_x * 0.04 * cat.ball) * awake,
                (dy * (1. - front) + cat.ball + cat.lick) * awake,
            ),
            sway: (run * (p.step as f32 - 0.8).sin() + 1.5 * (p.face - p.spine).sin() as f32)
                * awake,
        }
    }

    pub fn orient(&self, t: Transform) -> Transform {
        let depth = self.aim.y * 0.065;
        t.pre_translate(1.15 * self.aim.x + 0.52 * self.sway, 1.4 * self.aim.y)
            .pre_scale(1. + depth - 0.075 * self.yaw_sin.powi(2), 1. + depth)
    }

    pub fn ear(&self, t: Transform, s: f32) -> Transform {
        let depth = -s * self.yaw_sin;
        // Rotate both bases towards the nape. The receding ear is shorter.
        t.pre_translate(-2.3 * self.yaw_sin, 1.34 * depth - 0.63 * self.pitch)
            .pre_scale(1. + 0.125 * depth, 1. + 0.155 * depth)
    }

    pub fn lining(&self, s: f32) -> u8 {
        let visible = smooth((self.yaw_cos - 0.28 * s * self.yaw_sin + 0.18) / 0.81);
        (visible * 255.) as u8
    }

    pub fn collar(&self, dst: &mut PixmapMut<'_>, t: Transform, style: &skin::Skin) {
        let offset = self.aim.y * 1.2;
        let t = t.pre_translate(-self.aim.x, offset);
        let base = style.collar.unwrap_or([42, 125, 117, 255]);
        let bright = style
            .collar
            .map_or([98, 214, 173, 255], |c| mix(c, MILK, 0.24));
        oval(dst, t, base, 0., 9., 11.6, 6.7);
        oval(dst, t, bright, 0., 8.6, 11.3, 6.4);
        let bell = smooth((self.yaw_cos + 0.18) / 0.85);
        if bell < 0.01 || style.charm == skin::Charm::None {
            return;
        }
        let t = t
            .pre_translate(
                7. * self.yaw_sin + 1.15 * self.sway,
                14.6 - 1.9 * self.yaw_sin.powi(2),
            )
            .pre_scale(bell, bell);
        if style.charm == skin::Charm::Bow {
            for sign in SIDES {
                let wing = t.pre_translate(4.1 * sign, 0.4).pre_rotate(14. * sign);
                oval(dst, wing, base, 0., 0., 3.4, 3.8);
                oval(dst, wing, bright, 0., -1.2, 2.3, 1.35);
            }
            oval(dst, t, GOLD, 0., 0., 2.55, 2.55);
            return;
        }
        oval(dst, t, [191, 107, 38, 255], 0., 0.2, 2.9, 2.9);
        oval(dst, t, GOLD, -0.12, -0.12, 2.7, 2.6);
        oval(dst, t, INK, 0.14, 0.68, 0.64, 0.74);
        oval(dst, t, MILK, -0.75, -1.05, 0.68, 0.51);
    }

    // Rotate the two local eye normals (±0.5, 0, 0.866). The z coordinate
    // controls perspective scale, foreshortening and facial occlusion.
    fn eye(&self, s: f32) -> (V, f32, f32) {
        let x = 0.866 * self.yaw_sin + 0.5 * s * self.yaw_cos;
        let z = 0.866 * self.yaw_cos - 0.5 * s * self.yaw_sin;
        let visibility = smooth((z + 0.13) / 0.36);
        let center = V::from_xy(x * 14.5, 0.45 + self.pitch * z + 0.95 * (z - 0.866));
        let sx = (0.36 + 0.72 * z) * visibility;
        let sy = (0.85 + 0.17 * z) * visibility.sqrt();
        (center, sx, sy)
    }

    // Move both pupils in local iris space. Reserve room for the full
    // pupil near the rim and let the eyelid squash its offset on a blink.
    fn pupil(&self, eyes: (f32, f32)) -> V {
        let base = V::from_xy(0.86 * self.aim.x, 0.62 * self.aim.y);
        if eyes == (0., 0.) {
            return base;
        }
        let offset = base + V::from_xy(0.64 * eyes.0, 0.49 * eyes.1);
        let radius_sq = (offset.x / 1.5).powi(2) + (offset.y / 0.84).powi(2);
        if radius_sq > 1. {
            along(offset, radius_sq.sqrt().recip())
        } else {
            offset
        }
    }

    pub fn face(&self, dst: &mut PixmapMut<'_>, t: Transform, p: &Pose, art: &Art) {
        let c = &art.colors;
        let style = &art.skin;
        if let Some(face) = &style.face {
            let width = (self.yaw_cos + 0.13).clamp(0., 1.);
            if width > 0.05 {
                let local = t
                    .pre_translate(9. * self.yaw_sin, self.pitch * 0.38)
                    .pre_scale(12.4 * width, 11.1 * width.sqrt());
                face.flat(dst, local);
            }
        }
        match style.hat {
            skin::Hat::None => {}
            skin::Hat::Flower => {
                let flower = t.pre_translate(-10. * self.yaw_cos + 4.4 * self.yaw_sin, -11.);
                for k in 0..5 {
                    let petal = flower.pre_rotate(k as f32 * 72.);
                    oval(
                        dst,
                        petal,
                        style.nose.unwrap_or(c.pad),
                        0.,
                        -2.8,
                        1.85,
                        2.36,
                    );
                    oval(dst, petal, [255, 224, 228, 166], 0.5, -3.5, 0.57, 0.77);
                }
                oval(dst, flower, GOLD, 0., 0., 2., 2.);
            }
            skin::Hat::Crown => {
                let hat = t.pre_translate(1.4 * self.yaw_sin, -13.1).pre_rotate(-6.);
                line(dst, hat, GOLD, 3., [-5., 0., 5., 0.]);
                for n in [-1., 0., 1.] {
                    let y = if n == 0. { -6.9 } else { -5.1 };
                    line(dst, hat, GOLD, 2.6, [n * 4., 0., n * 5.6, y]);
                    oval(dst, hat, [255, 220, 115, 255], n * 5.6, y, 1.65, 1.65);
                }
            }
        }
        fill(dst, t, &art.glint, &solid(SHINE));
        let pupil = self.pupil(p.attention.eyes);
        for s in SIDES {
            let (eye, sx, sy) = self.eye(s);
            if sx < 0.01 {
                continue;
            }
            let t = t.pre_translate(eye.x, eye.y).pre_scale(sx, sy);
            if p.dizzy > 0.4 {
                line(dst, t, c.smile, 0.83, [-2.9, -2.9, 2.9, 2.9]);
                line(dst, t, c.smile, 0.83, [2.9, -2.9, -2.9, 2.9]);
            } else if p.blink > 0.82 || p.nap > 0.24 || p.cat.lick > 0.76 || p.wash > 0.82 {
                fill(dst, t, &art.eyelid, &solid(c.smile));
            } else {
                let open = (1. - p.blink.max(3.5 * p.nap)) as f32
                    * (1. - 0.72 * p.cat.lick - 0.52 * p.wash);
                oval(dst, t, INK, 0., 0., 5.35, 6.08 * open);
                c.iris.draw(dst, t, 0., 0., 4.72, 5.47 * open);
                let x = pupil.x;
                let y = pupil.y * open;
                oval(
                    dst,
                    t,
                    INK,
                    x,
                    y,
                    if style.slit {
                        1.08
                    } else {
                        2.82 + 0.65 * p.cat.back + 0.74 * p.cat.ball
                    },
                    4.58 * open,
                );
                oval(dst, t, MILK, x - 1.01, y - 1.98 * open, 1.29, 1.36 * open);
                oval(dst, t, MILK, x + 1.12, y + 1.66 * open, 0.56, 0.56 * open);
            }
        }
        let visible = smooth((self.yaw_cos + 0.21) / 0.52);
        if visible < 0.01 {
            return;
        }
        let nose = V::from_xy(14.8 * self.yaw_sin, self.pitch + 0.45 * self.yaw_cos);
        let muzzle = t
            .pre_translate(nose.x, nose.y + 5.37)
            .pre_scale((0.59 + 0.41 * self.yaw_cos) * visible, visible)
            .pre_translate(0., -5.37);
        for s in SIDES {
            oval(dst, muzzle, c.snout, 1.45 * s, 6.3, 2.42, 2.13);
            fill(dst, muzzle.pre_scale(s, 1.), &art.mouth, &solid(c.smile));
            let emergence = smooth((self.yaw_cos - 0.32 * s * self.yaw_sin + 0.13) / 0.68);
            let w = t.pre_translate(nose.x * 0.6 + s * 8.8 * self.yaw_cos, nose.y);
            let mut whisker = c.whisker;
            whisker[3] = (emergence * 255.) as u8;
            let side = s * (0.93 - 0.18 * s * self.yaw_sin);
            line(dst, w, whisker, 0.63, [side * 1.2, 4.7, side * 11.6, 4.12]);
            line(dst, w, whisker, 0.63, [side * 0.9, 6.1, side * 10.8, 8.8]);
        }
        let jaw = p.cat.jaw;
        if jaw > 0.01 {
            let mouth = muzzle.pre_translate(0., 7.).pre_scale(1., jaw);
            oval(dst, mouth, [61, 24, 43, 255], 0., 2., 3.9, 3.7);
            oval(dst, mouth, c.pad, 0., 3.7, 2.7, 1.5);
            for s in SIDES {
                oval(dst, mouth, MILK, 2.24 * s, 0.55, 0.6, 1.33);
            }
        }
        let tongue = p.cat.tongue;
        if tongue > 0.01 {
            let tip = muzzle.pre_translate(0., 7.1).pre_scale(1., tongue);
            oval(dst, tip, [249, 133, 155, 255], 0., 2.75, 1.95, 3.75);
            line(dst, tip, [182, 80, 107, 255], 0.62, [0., 0., 0., 3.4]);
        }
        oval(
            dst,
            muzzle,
            style.nose.unwrap_or(c.pad),
            0.,
            5.37,
            1.58,
            1.08,
        );
    }
}

fn along(v: V, k: f32) -> V {
    V::from_xy(v.x * k, v.y * k)
}

fn between(a: V, b: V, t: f32) -> V {
    a + along(b - a, t)
}

fn normal(v: V) -> V {
    V::from_xy(-v.y, v.x)
}

fn unit(mut v: V) -> V {
    if !v.normalize() {
        DOWN
    } else {
        v
    }
}

fn cubic(b: &mut PathBuilder, a: V, c: V, d: V) {
    b.cubic_to(a.x, a.y, c.x, c.y, d.x, d.y);
}

struct Leg {
    root: V,
    toe: V,
    knee: V,
    breadth: f32,
    push: f32,
    depth: f32,
    perspective: f32,
}

impl Leg {
    // A continuous outline from the broad haunch through the tucked hock
    // to the flattened toe. Both control handles follow the line of action.
    fn trace(&self, b: &mut PathBuilder, pad: f32) {
        let axis = self.toe - self.root;
        let tangent = unit(axis);
        let cross = normal(tangent);
        let flex = along(cross, self.knee.dot(cross) * (axis.length() / 12.).min(1.));
        let thigh = along(cross, self.breadth + pad);
        let wrist = along(cross, 2.8 * self.perspective + pad);
        let paw = along(cross, 4.35 * self.perspective + pad + self.push * 2.);
        let end = along(
            tangent,
            5.1 * self.perspective + pad * 1.33 + self.push * 2.7,
        );
        let bend = self.root + along(axis, 0.46) + flex;
        let heel = self.toe - along(axis, 0.31) - along(flex, 0.85);
        let start = self.root - thigh;
        b.move_to(start.x, start.y);
        cubic(b, bend - thigh, heel - wrist, self.toe - paw);
        cubic(
            b,
            self.toe - paw + end,
            self.toe + paw + end,
            self.toe + paw,
        );
        cubic(b, heel + wrist, bend + thigh, self.root + thigh);
        b.close();
    }
}

struct Back {
    hip: V,
    shoulder: V,
    arch: V,
    radius: f32,
    depth: f32,
}

impl Back {
    fn trace(&self, b: &mut PathBuilder, pad: f32) {
        let delta = self.shoulder - self.hip;
        let f = unit(delta);
        let side = normal(f);
        let r = self.radius + pad;
        let width = along(side, r * (1. - self.depth));
        let shoulder_width = along(side, r * (0.91 + self.depth));
        let rump = along(f, r * 1.21);
        let chest = along(f, r * 1.05);
        let rear = self.hip + along(delta, 0.22) + self.arch;
        let fore = self.shoulder - along(delta, 0.22) + self.arch;
        let haunch = self.hip - width;
        let neck = self.shoulder - shoulder_width;
        let breast = self.shoulder + shoulder_width;
        let belly = self.hip + width;
        b.move_to(haunch.x, haunch.y);
        cubic(b, rear - width, fore - shoulder_width, neck);
        // Ease the tangent into the haunch and chest on a strong arch.
        let return_bend = along(self.arch, 0.42);
        cubic(
            b,
            neck + chest - return_bend,
            breast + chest - return_bend,
            breast,
        );
        cubic(
            b,
            fore + along(shoulder_width, 0.77),
            rear + along(width, 0.84),
            belly,
        );
        cubic(
            b,
            belly - rump - return_bend,
            haunch - rump - return_bend,
            haunch,
        );
        b.close();
    }

    fn highlight(&self, dst: &mut PixmapMut<'_>, t: Transform, builder: &mut PathBuilder) {
        let x = unit(self.shoulder - self.hip).x;
        let radial = along(unit(V::from_xy(-0.8 * x, -1.)), self.radius);
        let light = self.hip + along(radial, 0.25);
        raster::gleam(
            dst,
            t,
            [222, 218, 255, 20],
            light.x,
            light.y,
            self.radius * 0.79,
        );
        let tangent = normal(radial);
        let center = self.hip + along(radial, 0.68);
        let a = center - along(tangent, 0.39);
        let d = center + along(tangent, 0.39);
        let inner = center + along(radial, 0.11);
        let outer = inner + along(unit(radial), 1.22);
        let span = along(tangent, 0.17);
        let mut b = std::mem::take(builder);
        b.move_to(a.x, a.y);
        cubic(&mut b, outer - span, outer + span, d);
        cubic(&mut b, inner + span, inner - span, a);
        b.close();
        let path = b.finish().unwrap();
        fill(dst, t, &path, &solid(SHINE));
        *builder = path.clear();
    }
}

struct TailCurve {
    root: V,
    elbow: V,
    tip: V,
    start: V,
    mid: V,
    end: V,
}

impl TailCurve {
    // Blend the anchors and handles together so the bend at the elbow stays C1.
    fn blend(&mut self, other: Self, amount: f32) {
        self.root = between(self.root, other.root, amount);
        self.elbow = between(self.elbow, other.elbow, amount);
        self.tip = between(self.tip, other.tip, amount);
        self.start = between(self.start, other.start, amount);
        self.mid = between(self.mid, other.mid, amount);
        self.end = between(self.end, other.end, amount);
    }
    // Two cubics meet with the same tangent. Let the tail taper from the
    // pelvis into a soft hook. Turn and gait travel root -> middle -> tip.
    fn trace(&self, b: &mut PathBuilder, pad: f32) {
        let n0 = along(normal(unit(self.start)), 4.25 + pad);
        let n1 = along(normal(unit(self.mid)), 3.6 + pad);
        let n2 = along(normal(unit(self.end)), 2.85 + pad);
        let cap = along(normal(n2), -1.333);
        let a = self.root - n0;
        let c = self.elbow - n1;
        let d = self.tip - n2;
        let e = self.tip + n2;
        let f = self.elbow + n1;
        let g = self.root + n0;
        b.move_to(a.x, a.y);
        cubic(b, a + self.start, c - self.mid, c);
        cubic(b, c + self.mid, d - self.end, d);
        cubic(b, d + cap, e + cap, e);
        cubic(b, e - self.end, f + self.mid, f);
        cubic(b, f - self.mid, g + self.start, g);
        b.close();
    }
}

/// Reuse two small vertex buffers across both passes and every draw.
/// Paths are cleared after rasterization. No images or poses accumulate.
#[derive(Default)]
pub(super) struct Paths {
    outer: PathBuilder,
    far: PathBuilder,
}

pub(super) struct Gait {
    pub view: View,
    pub neck: V,
    pub bob: f32,
    pub tilt: f32,
    back: Back,
    legs: [Leg; 4],
    tail: Option<TailCurve>,
}

impl Gait {
    pub fn new(p: &Pose, run: f32, bulk: f32, length: f32) -> Self {
        let nap = p.nap as f32;
        let tuck = p.tuck.max(0.84 * p.lift) as f32;
        let phase = p.step as f32;
        let cycle = Stride::new(p, run);
        let (dy, dx) = (p.spine as f32).sin_cos();
        let fw = V::from_xy(dx, dy * 0.71);
        let side = V::from_xy(-dy, dx);
        let (look_y, look_x) = (p.face as f32).sin_cos();
        let look = V::from_xy(look_x, look_y);
        let cat = &p.cat;
        // A probe shifts the weight behind the forefeet. Keep the opposite
        // paw planted while chest, pelvis and muzzle retreat by different amounts.
        let recoil = along(look, -6.3 * cat.back) + along(DOWN, 2.8 * cat.back);
        let neck = between(
            along(recoil, 0.67) - along(fw, 5.1 * cat.lick)
                + along(side, 3.8 * cat.turn)
                + V::from_xy(
                    0.13 * cat.ball * cat.ball_x,
                    4.8 * cat.lick + 1.4 * cat.tongue + 3.5 * p.stretch
                        - 2.4 * cat.arch
                        - 1.8 * cat.jaw,
                ),
            V::from_xy(0., 0.4),
            nap,
        );
        let breath = (p.time * 3.).sin() as f32;
        let extension = cycle.extension;
        let bob = breath * 0.5 * (1. - run) + cycle.bob;
        let tilt = ((9. - 4.8 * run + 17. * cat.lick + 6. * cat.back - 12. * cat.jaw) * look_x
            + 2.8 * run * (phase - 0.46).sin()
            + 6. * cycle.bank
            + 11. * cat.turn)
            * (1. - nap)
            + 17. * nap
            + 1.5 * p.attention.head.0
            + cat.head_tilt.to_degrees();
        let stride = (24. * bulk + run * 5.) * (1. - 0.60 * tuck) * (1. - 0.32 * cat.coil);
        let lengthening = 5.4 * extension + 0.95 * run * (phase * 2. - 1.1).sin() + 5. * p.stretch;
        // The shoulder line turns into a corner before the pelvis. Rotate
        // their transversal axes separately instead of skewing a flat sprite.
        let bank = (p.face - p.spine).sin() as f32 * (1. - nap) + 0.46 * cycle.bank;
        let trailing = (p.tail - p.spine).sin() as f32 * (1. - nap);
        let hip_axis = unit(side - along(fw, 0.32 * trailing - 0.22 * run * phase.cos()));
        let shoulder_axis = unit(side - along(fw, 0.48 * bank + 0.22 * run * phase.cos()));
        let hip = between(
            along(fw, -stride - lengthening)
                + along(recoil, 0.84)
                + along(
                    side,
                    1.3 * run * (phase - 0.73).sin() - 1.9 * trailing + 8. * cat.turn,
                )
                + along(
                    DOWN,
                    -5. - run * 2.2 * (phase - 0.71).sin() - 8. * p.stretch - 7.4 * cat.arch,
                ),
            V::from_xy(-14., -2.8),
            nap,
        );
        let back = Back {
            hip,
            shoulder: between(
                along(fw, -4.2)
                    + recoil
                    + along(
                        DOWN,
                        -4. + run * 1.25 * phase.sin() + 7. * p.stretch - 4. * cat.arch,
                    )
                    + along(side, 1.6 * bank - 0.85 * run * phase.sin()),
                V::from_xy(-3.7, -7.4),
                nap,
            ),
            arch: along(
                DOWN,
                -0.8 + 4.1 * extension - 1.05 * run * (phase * 2. - 0.18).sin() - 10.8 * cat.arch
                    + 1.5 * cat.back,
            ) + along(side, 4.1 * bank - 1.1 * trailing - 8.8 * cat.turn),
            radius: (13.8 + 3.9 * nap) * bulk - 1.4 * extension + 0.49 * breath,
            depth: 0.086 * dy * (1. - nap),
        };
        let legs = std::array::from_fn(|i| {
            let rear = i < 2;
            let s = SIDES[i % 2];
            let depth = s * dx;
            let perspective =
                1. + (depth * 0.14 + dy * if rear { -0.085 } else { 0.085 }) * (1. - nap);
            let axis = if rear { hip_axis } else { shoulder_axis };
            let foot = cycle.foot(rear, s);
            let lift = foot.lift;
            let push = if rear {
                0.
            } else {
                (p.grip
                    + if p.paw == s as i32 {
                        p.hit * (1. - cat.ball as f64)
                    } else {
                        0.
                    })
                .min(1.) as f32
            };
            let planted = if rear {
                hip + along(axis, s * 8.6) + along(DOWN, 10. + 8. * p.stretch + 7.4 * cat.arch)
                    - along(recoil, 0.84)
                    + along(fw, 5. * p.stretch)
            } else {
                between(
                    V::from_xy(s * 10.4, 13.8),
                    along(axis, s * 9.7) + along(fw, 4.),
                    smooth(-dy),
                ) + along(fw, 19. * p.stretch)
            };
            let ground = 17.6 - 7.5 * dy * dy;
            // Do not inherit the spine's foreshortening or vertical bounce
            // at the contact patch. Keep the wrist tucked on the upswing.
            let traveling = along(fw, if rear { -stride } else { 4. })
                + along(V::from_xy(dx, dy), foot.reach)
                + along(between(side, axis, lift), s * (3.7 + 10.9 * dy * dy))
                + along(
                    DOWN,
                    ground
                        - (6.6 + 2.6 * cycle.gallop) * lift * perspective
                        - bob * (1. - lift)
                        - 2.8 * foot.fold,
                );
            let joint = if rear { hip } else { back.shoulder };
            let root = joint + along(axis, s * 5.) + along(DOWN, 1.8);
            let target = along(look, 22. + 3. * cat.probe)
                + along(normal(look), s * (5.3 + cat.probe))
                - along(DOWN, 3.8 * cat.back * (1. - cat.probe));
            let mut toe = between(between(planted, traveling, run), target, push);
            if !rear && cat.ball > 0. {
                let windup = V::from_xy(s * 12., 11.8);
                let contact = V::from_xy(cat.ball_x - 5.6 * s, crate::model::CatPose::BALL_Y - 3.8);
                let weight = smooth(0.5 + s * cat.ball_x * 0.11);
                let tap =
                    between(windup, contact, cat.bat) - along(DOWN, 9. * (1. - cat.bat) * cat.bat);
                toe = between(toe, tap, cat.ball * weight);
            } else if !rear && depth >= 0. && p.wash > 0. {
                let cheek = V::from_xy(s * (14.4 - 6.2 * p.wash), -9.);
                toe = between(toe, cheek, p.wash);
            }
            let tucked = if rear {
                V::from_xy(-11. + 3. * s, 6.)
            } else {
                V::from_xy(-3. + 5. * s, 12.5)
            };
            Leg {
                root,
                toe: between(between(toe, root, 0.55 * tuck), tucked, nap),
                knee: along(
                    fw,
                    (if rear { 4.2 } else { -3.6 })
                        * (1. + 0.68 * lift * run + 0.55 * foot.fold + 0.75 * cat.back),
                ),
                breadth: (if rear { 8.5 } else { 6.6 }) * perspective,
                push,
                depth,
                perspective,
            }
        });
        let len = length;
        let tail = (len >= 0.10).then(|| {
            let bend = crate::art::tail::Bend::new(p, run, cycle.bank);
            let (ty, tx) = bend.heading.sin_cos();
            let turn = (tx + 0.34 * ty).clamp(-1., 1.);
            let root = hip - along(DOWN, 2.);
            // Build the curve from three unit tangents. The constraint on
            // each half prevents a flick or airborne tuck stretching the tip.
            let tangent = |u: f32| {
                let side = bend.counter * (0.05 + 0.4 * u) + 0.09 * bend.wave(u);
                // Only the last tangent responds. Rebuilding the short
                // arc preserves the elbow and never stretches the tail.
                let tip = 0.22 * p.attention.tip * (2. * u - 1.).max(0.);
                let yaw = bend.heading + turn * bend.elevation(u) + side + tip;
                // The inside bend starts at the hips. Turning towards our
                // own tail rotates this tangent in the ground plane.
                let orbit = p.spine as f32
                    - cat.turn.signum() * (0.56 + 3.25 * u + 0.26 * bend.flick * u * u);
                let (s, c) = (yaw + (orbit - yaw) * cat.coil).sin_cos();
                V::from_xy(-c, -s)
            };
            let start = tangent(0.);
            let mid = tangent(0.5);
            let end = tangent(1.);
            let half = len * 18.6;
            let span = |a: V, b: V| {
                let dot = a.x * b.x + a.y * b.y;
                along(unit(a + b), half * (0.90 + 0.10 * dot))
            };
            let elbow = root + span(start, mid);
            let tip = elbow + span(mid, end);
            let mut curve = TailCurve {
                root,
                elbow,
                tip,
                start: along(start, half / 3.),
                mid: along(mid, half / 3.),
                end: along(end, half / 3.),
            };
            if cat.arch > 0. {
                curve.blend(
                    TailCurve {
                        root,
                        elbow: root - along(along(fw, 18.) + along(DOWN, 12.), len),
                        tip: root
                            - along(along(fw, 22.) + along(DOWN, 26. + 2. * bend.wave(1.)), len),
                        start: along(fw, -12. * len),
                        mid: along(DOWN, -8. * len),
                        end: along(fw, -8. * len),
                    },
                    cat.arch,
                );
            }
            if nap > 0. {
                // One continuous tail wraps around the haunch and under the chin.
                let x = -14. - bulk * 16.;
                curve.blend(
                    TailCurve {
                        root: V::from_xy(x + 5., -7.),
                        elbow: V::from_xy(x + 6., 13.),
                        tip: V::from_xy(7. + 8. * (len - 1.), 13. + 0.64 * bend.flick),
                        start: V::from_xy(-10., 1.),
                        mid: V::from_xy(8., 5.7),
                        end: V::from_xy(8., -4.),
                    },
                    bend.wrap,
                );
            }
            curve
        });
        Self {
            view: View::new(p, run),
            neck,
            bob,
            tilt,
            back,
            legs,
            tail,
        }
    }

    // Fade the sleeping tail over the chin. Never spawn a second, disconnected tail.
    pub fn foreground(
        &self,
        dst: &mut PixmapMut<'_>,
        t: Transform,
        p: &Pose,
        art: &Art,
        paths: &mut Paths,
    ) {
        let c = &art.colors;
        if let Some(tail) = self.tail.as_ref().filter(|_| p.nap > 0.35) {
            let mut b = std::mem::take(&mut paths.outer);
            tail.trace(&mut b, 0.);
            let path = b.finish().unwrap();
            let mut fur = mix(c.fur, MILK, 0.16);
            fur[3] = (255. * smooth((p.nap as f32 - 0.35) / 0.65)) as u8;
            fill(dst, t, &path, &solid(fur));
            paths.outer = path.clear();
        }
        if p.wash <= 0. && p.cat.ball <= 0. {
            return;
        }
        for (paw, side) in self.legs[2..].iter().zip(SIDES) {
            let amount = if p.cat.ball > 0. {
                p.cat.ball * smooth(0.5 + side * p.cat.ball_x * 0.11)
            } else if paw.depth >= 0. {
                p.wash
            } else {
                0.
            };
            if amount <= 0.13 {
                continue;
            }
            Self::raised_paw(dst, t, art, paw, smooth((amount - 0.13) / 0.36));
        }
    }

    fn raised_paw(dst: &mut PixmapMut<'_>, t: Transform, art: &Art, paw: &Leg, alpha: f32) {
        let c = &art.colors;
        let pt = paw.toe;
        let mut fur = if art.socks || art.blaze.is_some() {
            c.boot
        } else {
            c.ear
        };
        fur[3] = (255. * alpha) as u8;
        let wrist = [pt.x * 0.74, 10.5, pt.x, pt.y];
        line(dst, t, [89, 80, 112, (144. * alpha) as u8], 9.5, wrist);
        line(dst, t, fur, 8.1, wrist);
        oval(dst, t, fur, pt.x, pt.y, 5.3, 5.5);
        let mut pad = c.pad;
        pad[3] = (184. * alpha) as u8;
        oval(dst, t, pad, pt.x, pt.y + 0.4, 2.3, 1.8);
        for dx in [-1.9, 0., 1.9] {
            oval(dst, t, pad, pt.x + dx, pt.y - 2., 0.7, 0.75);
        }
    }
    pub fn paint(
        &self,
        dst: &mut PixmapMut<'_>,
        t: Transform,
        p: &Pose,
        art: &Art,
        border: bool,
        paths: &mut Paths,
    ) {
        let c = &art.colors;
        let pad = if border { 1.65 } else { 0. };
        // All loops wind in the same direction. A single fill joins the hip,
        // near legs, chest and tail without internal rings or a bitmap mask.
        let mut b = std::mem::take(&mut paths.outer);
        if let Some(tail) = &self.tail {
            tail.trace(&mut b, pad);
        }
        self.back.trace(&mut b, pad);
        for leg in &self.legs {
            leg.trace(
                if !border && leg.depth < 0. {
                    &mut paths.far
                } else {
                    &mut b
                },
                pad,
            );
        }
        let contour = b.finish().unwrap();
        if border {
            fill(dst, t, &contour, &solid(RIM));
            paths.outer = contour.clear();
            return;
        }
        if let Some(path) = std::mem::take(&mut paths.far).finish() {
            let mut color = c.key;
            color[3] = (self.legs[0].depth.abs() * 255.) as u8;
            if color[3] < 255 {
                fill(dst, t, &path, &c.coat);
            }
            fill(dst, t, &path, &solid(color));
            paths.far = path.clear();
        }
        fill(dst, t, &contour, &c.coat);
        paths.outer = contour.clear();
        self.back.highlight(dst, t, &mut paths.outer);
        if let Some(layer) = &art.skin.body {
            let back = &self.back;
            let axis = back.shoulder - back.hip;
            let f = unit(axis);
            let across = along(normal(f), back.radius * 0.65);
            let along_spine = along(axis, 0.43) + along(f, back.radius * 0.52);
            let mid = between(back.hip, back.shoulder, 0.4) + along(back.arch, 0.55);
            let panel = Transform::from_row(
                along_spine.x,
                along_spine.y,
                across.x,
                across.y,
                mid.x,
                mid.y,
            );
            layer.flat(dst, t.pre_concat(panel));
        }
        if art.spots {
            let hip = self.back.hip;
            let r = self.back.radius;
            oval(dst, t, c.boot, hip.x, hip.y - 0.22 * r, 0.35 * r, 0.4 * r);
            oval(
                dst,
                t,
                c.boot,
                hip.x - 0.3 * r,
                hip.y + 0.34 * r,
                0.16 * r,
                0.14 * r,
            );
        }
        if art.socks || art.blaze.is_some() {
            for leg in &self.legs {
                let r = 3.65 * leg.perspective + 1.8 * leg.push;
                oval(dst, t, c.boot, leg.toe.x, leg.toe.y, r, r);
            }
        }
        for leg in &self.legs[2..] {
            let (x, y) = (leg.toe.x, leg.toe.y);
            let reveal = smooth((leg.push - 0.22) / 0.45);
            if reveal > 0.01 {
                let pad = t.pre_translate(x, y).pre_scale(reveal, reveal);
                oval(dst, pad, c.pad, 0., 1., 2.95, 2.35);
                for i in [-1.0f32, 0.0, 1.0] {
                    oval(dst, pad, c.pad, i * 2.68, -2.6 + i.abs() * 0.65, 1., 1.08);
                }
            }
            if leg.push > 0.1 && p.grip < 0.3 && p.cat.probe == 0. && p.cat.ball == 0. {
                spark(
                    dst,
                    t,
                    x + p.face.cos() as f32 * 9.,
                    y + p.face.sin() as f32 * 9.,
                    leg.push * 3.5,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, TAU};

    #[test]
    fn trot_pairs_diagonals_and_blends_into_a_longer_flight() {
        let mut arc = [0.0_f32; 2];
        for i in 0..120 {
            let step = TAU * i as f64 / 120.;
            for (k, speed) in [125., 310.].into_iter().enumerate() {
                let p = Pose {
                    speed,
                    step,
                    ..Pose::default()
                };
                let cycle = Stride::new(&p, 1.);
                for side in SIDES {
                    let fore = cycle.foot(false, side);
                    let hind = cycle.foot(true, -side);
                    if k == 0 {
                        assert!((fore.reach - hind.reach).abs() < 0.001);
                        assert!((fore.lift - hind.lift).abs() < 0.001);
                    }
                    arc[k] = arc[k].max(fore.reach);
                }
            }
        }
        assert!(arc[1] > arc[0]);
    }

    #[test]
    fn click_recoils_on_the_support_paw_and_nap_wraps_the_tail() {
        let mut p = Pose {
            paw: 1,
            hit: 1.,
            ..Pose::default()
        };
        p.cat.probe = 1.;
        p.cat.back = 1.;
        let neutral = facing(0.);
        let probe = Gait::new(&p, 0., 1., 1.);
        assert!(probe.back.shoulder.x < neutral.back.shoulder.x - 5.);
        assert!(probe.neck.x < -3.);
        assert!(probe.legs[3].toe.x > 24.);
        assert_eq!(probe.legs[2].toe, neutral.legs[2].toe);
        let rest = Gait::new(
            &Pose {
                nap: 1.,
                ..Pose::default()
            },
            0.,
            1.,
            1.,
        );
        let tail = rest.tail.unwrap();
        assert!(tail.elbow.x < rest.back.hip.x && tail.tip.x > 0.);
        assert!(rest.legs.iter().all(|leg| leg.toe.y <= tail.tip.y));
        assert!(rest.back.shoulder.distance(rest.back.hip) < 13.);
    }

    fn facing(angle: f64) -> Gait {
        Gait::new(
            &Pose {
                face: angle,
                spine: angle,
                tail: angle,
                ..Pose::default()
            },
            0.,
            1.,
            1.,
        )
    }

    #[test]
    fn glances_move_the_skull_and_tail_tip_without_steering_the_body() {
        for i in 0..48 {
            let angle = TAU * i as f64 / 48.;
            let still = facing(angle);
            let mut p = Pose {
                face: angle,
                spine: angle,
                tail: angle,
                ..Pose::default()
            };
            p.attention.head = (0.8, -0.6);
            p.attention.tip = 1.;
            let glance = Gait::new(&p, 0., 1., 1.);
            assert_eq!(still.back.hip, glance.back.hip);
            assert_eq!(still.back.shoulder, glance.back.shoulder);
            assert_eq!(still.neck, glance.neck);
            for (a, b) in still.legs.iter().zip(&glance.legs) {
                assert_eq!((a.root, a.toe), (b.root, b.toe));
            }
            assert!(glance.view.yaw_sin >= still.view.yaw_sin);
            assert!(glance.view.pitch < still.view.pitch);
            let (a, b) = (still.tail.unwrap(), glance.tail.unwrap());
            assert_eq!((a.root, a.elbow, a.mid), (b.root, b.elbow, b.mid));
            assert!((1.5..2.2).contains(&a.tip.distance(b.tip)));
            assert!(b.tip.distance(b.elbow) <= 18.601);
        }
    }

    #[test]
    fn eyes_can_lead_the_head_and_stay_inside_the_iris() {
        for i in 0..24 {
            let view = facing(TAU * i as f64 / 24.).view;
            let center = view.pupil((0., 0.));
            assert!(view.pupil((1., 0.)).x > center.x);
            assert!(view.pupil((-1., 0.)).x < center.x);
            assert!(view.pupil((0., 1.)).y > center.y);
            assert!(view.pupil((0., -1.)).y < center.y);
            for j in 0..24 {
                let at = view.pupil((super::TAU * j as f32 / 24.).sin_cos());
                for k in 0..32 {
                    let (s, c) = (super::TAU * k as f32 / 32.).sin_cos();
                    let x = (at.x + 2.82 * c) / 4.72;
                    let y = (at.y + 4.58 * s) / 5.47;
                    assert!(x * x + y * y <= 1.);
                }
            }
        }
    }

    #[test]
    fn a_glance_only_moves_open_cat_eyes() {
        let mut pet: Pet =
            serde_json::from_str(include_str!("../../../pets/cat.pet.json")).unwrap();
        for ears in ["point", "long"] {
            pet.ears = ears.into();
            let mut art = Art::new(&pet);
            for blink in [0., 1.] {
                let mut draw = |eyes| {
                    let mut p = Pose {
                        scale: 2.,
                        blink,
                        ..Pose::default()
                    };
                    p.attention.eyes = eyes;
                    let mut frame = tiny_skia::Pixmap::new(220, 140).unwrap();
                    art.draw(&mut frame.as_mut(), &p, 152., 70., false);
                    frame
                };
                let neutral = draw((0., 0.));
                let looking = draw((-0.8, 0.6));
                assert_eq!(
                    neutral.data() != looking.data(),
                    ears == "point" && blink == 0.
                );
            }
        }
    }

    #[test]
    fn orbital_depth_and_leg_perspective_reverse_with_heading() {
        let right = facing(0.);
        let left = facing(TAU / 2.);
        let near = right.view.eye(-1.);
        let far = right.view.eye(1.);
        assert!(near.1 > far.1 * 1.25 && far.1 > 0.);
        assert!((left.view.eye(1.).0.x + near.0.x).abs() < 0.0001);
        assert!((left.view.eye(-1.).1 - far.1).abs() < 0.0001);
        assert!(right.legs[0].perspective < right.legs[1].perspective);
        assert!(left.legs[0].perspective > left.legs[1].perspective);
        let front = facing(FRAC_PI_2);
        let back = facing(-FRAC_PI_2);
        assert!(front.legs[0].perspective < back.legs[0].perspective);
        for s in SIDES {
            assert!(front.view.eye(s).1 > 0.9);
            assert_eq!(back.view.eye(s).1, 0.);
            assert_eq!(back.view.lining(s), 0);
        }
    }

    #[test]
    fn full_orbit_has_no_eye_or_ear_discontinuities() {
        let mut last = facing(-TAU / 2.).view;
        for i in 1..=1440 {
            let view = facing((i as f64 / 1440. - 0.5) * TAU).view;
            for s in SIDES {
                let (a, x, y) = last.eye(s);
                let (b, u, v) = view.eye(s);
                assert!(a.distance(b) < 0.15);
                assert!((x - u).abs() < 0.04 && (y - v).abs() < 0.05);
                assert!(last.lining(s).abs_diff(view.lining(s)) < 6);
            }
            last = view;
        }
    }

    fn sample(step: f64, speed: f64, run: f32) -> Gait {
        Gait::new(
            &Pose {
                step,
                speed,
                ..Pose::default()
            },
            run,
            1.,
            1.,
        )
    }

    #[test]
    fn walk_and_gallop_close_without_a_pose_jump() {
        for (speed, run) in [(85., 0.75), (150., 1.), (270., 1.)] {
            let a = sample(0., speed, run);
            let b = sample(TAU, speed, run);
            assert!(a.back.hip.distance(b.back.hip) < 0.001);
            assert!(a.tail.unwrap().tip.distance(b.tail.unwrap().tip) < 0.001);
            for (l, r) in a.legs.iter().zip(&b.legs) {
                assert!(l.toe.distance(r.toe) < 0.001);
            }
        }
    }

    #[test]
    fn the_turn_seam_and_tuck_do_not_stretch_the_tail() {
        for i in 0..120 {
            let u = i as f64 / 120.;
            let curve = |angle| {
                Gait::new(
                    &Pose {
                        spine: angle,
                        tail: angle - 0.35,
                        step: TAU * u,
                        time: u * 2.,
                        lift: u,
                        speed: 220.,
                        ..Default::default()
                    },
                    (1. - u) as f32,
                    1.,
                    1.,
                )
                .tail
                .unwrap()
            };
            let l = curve(std::f64::consts::PI - 0.0001);
            let r = curve(-std::f64::consts::PI + 0.0001);
            assert!(l.tip.distance(r.tip) < 0.04);
            let chord = l.root.distance(l.elbow) + l.elbow.distance(l.tip);
            assert!((29.5..=37.21).contains(&chord));
        }
    }

    #[test]
    fn gallop_anchors_the_paws_on_contact_and_has_two_airborne_phases() {
        let speed = 336.;
        let hz = crate::motion::cadence(speed);
        let length = speed / hz;
        let mut airborne = [false; 2];
        let mut planted = [0; 4];
        let mut previous = [None; 4];
        for i in 0..240 {
            let t = i as f64 / 240.;
            let p = Pose {
                step: t * TAU,
                speed,
                ..Pose::default()
            };
            let stride = Stride::new(&p, 1.);
            let gait = Gait::new(&p, 1., 1., 1.);
            let mut flying = true;
            for (j, leg) in gait.legs.iter().enumerate() {
                if stride.foot(j < 2, SIDES[j % 2]).lift > 0.000001 {
                    previous[j] = None;
                    continue;
                }
                flying = false;
                let world = leg.toe + V::from_xy((length * t) as f32, gait.bob);
                if let Some(last) = previous[j] {
                    assert!(world.distance(last) < 0.01, "paw {j} slipped at {t}");
                }
                previous[j] = Some(world);
                planted[j] += 1;
            }
            airborne[i / 120] |= flying;
        }
        assert_eq!(airborne, [true, true]);
        assert!(planted.into_iter().all(|count| (45..55).contains(&count)));
    }

    #[test]
    fn a_turn_shortens_inside_steps_and_swings_the_tail_outward() {
        let run = |bank| {
            let p = Pose {
                bank,
                step: FRAC_PI_2,
                speed: 330.,
                ..Pose::default()
            };
            let stride = Stride::new(&p, 1.);
            let tail = Gait::new(&p, 1., 1., 1.).tail.unwrap();
            (stride.foot(false, 1.).reach.abs(), tail.tip.y - tail.root.y)
        };
        let (inner, right) = run(1.);
        let (outer, left) = run(-1.);
        assert!(outer > inner * 1.2 && left - right > 8.);
    }

    #[test]
    fn walk_alternates_support_and_gallop_extends_the_spine() {
        let walk = sample(FRAC_PI_2, 85., 0.75);
        let other = sample(3. * FRAC_PI_2, 85., 0.75);
        assert!(walk.legs[2].toe.y > other.legs[2].toe.y + 3.);
        assert!(walk.legs[3].toe.y < other.legs[3].toe.y - 3.);
        let gathered = sample(FRAC_PI_2, 270., 1.);
        let extended = sample(3. * FRAC_PI_2, 270., 1.);
        assert!(gathered.back.hip.x - extended.back.hip.x > 8.);
        for i in 0..2 {
            // The trailing hind foot is still pushing off at peak reach.
            assert!(gathered.legs[i].toe.x > extended.legs[i].toe.x + 18.);
            assert!(gathered.legs[i + 2].toe.x < extended.legs[i + 2].toe.x - 20.);
        }
    }
}
