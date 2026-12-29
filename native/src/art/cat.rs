//! Project a single short spine, a pair of shoulder/hip girdles and four
//! footfalls into the plane of the desktop. Coordinates are in pet units.
use super::*;
use std::f32::consts::PI;
use Point as V;

const DOWN: V = V { x: 0., y: 1. };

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
        let wrist = along(cross, 2.8 + pad);
        let paw = along(cross, 4.35 + pad + self.push * 2.);
        let end = along(tangent, 5.1 + pad * 1.33 + self.push * 2.7);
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
}

impl Back {
    fn trace(&self, b: &mut PathBuilder, pad: f32) {
        let delta = self.shoulder - self.hip;
        let f = unit(delta);
        let side = normal(f);
        let r = self.radius + pad;
        let width = along(side, r);
        let rump = along(f, r * 1.21);
        let chest = along(f, r * 1.05);
        let rear = self.hip + along(delta, 0.38) + self.arch;
        let fore = self.shoulder - along(delta, 0.36) + self.arch;
        let haunch = self.hip - width;
        let neck = self.shoulder - along(width, 0.9);
        let breast = self.shoulder + along(width, 0.9);
        let belly = self.hip + width;
        b.move_to(haunch.x, haunch.y);
        cubic(b, rear - width, fore - along(width, 0.91), neck);
        cubic(b, neck + chest, breast + chest, breast);
        cubic(
            b,
            fore + along(width, 0.70),
            rear + along(width, 0.84),
            belly,
        );
        cubic(b, belly - rump, haunch - rump, haunch);
        b.close();
    }

    fn highlight(&self, dst: &mut PixmapMut<'_>, t: Transform, builder: &mut PathBuilder) {
        let x = unit(self.shoulder - self.hip).x;
        let radial = along(unit(V::from_xy(-0.8 * x, -1.)), self.radius);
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
        // Speed is smoothed by the motion integrator. The loop-only editor
        // can also supply an explicit gait without a moving world position.
        let gallop = if p.speed > 0. {
            ((p.speed as f32 - 86.) / 136.).clamp(0., 1.) * run
        } else {
            ((run - 0.76) / 0.24).clamp(0., 1.)
        };
        let gallop = gallop * gallop * (3. - 2. * gallop);
        let (dy, dx) = (p.spine as f32).sin_cos();
        let fw = V::from_xy(dx, dy * 0.78);
        let side = V::from_xy(-dy, dx);
        let (look_y, look_x) = (p.face as f32).sin_cos();
        let look = V::from_xy(look_x, look_y);
        let breath = (p.time * 3.).sin() as f32;
        let extension = -phase.sin() * gallop;
        let bounce = (phase * 2. - 0.55).cos() * 0.92 - 1.25 - extension * 0.92;
        let bob = breath * 0.5 * (1. - run) + run * bounce;
        let tilt = (9. - 4.8 * run) * look_x + 2.8 * run * (phase - 0.46).sin() - 18. * nap;
        let stride = (24. * bulk + run * 5.) * (1. - 0.60 * tuck);
        let lengthening = 4.5 * extension + 0.95 * run * (phase * 2. - 1.1).sin();
        let hip = between(
            along(fw, -stride - lengthening)
                + along(side, 1.3 * run * (phase - 0.73).sin())
                + along(DOWN, -5. - run * 2.2 * (phase - 0.71).sin()),
            V::from_xy(-14., -5.),
            nap,
        );
        let back = Back {
            hip,
            shoulder: along(fw, -4.2 * (1. - nap)) + along(DOWN, -4. + run * 1.25 * phase.sin()),
            arch: along(
                DOWN,
                -0.8 + 3.55 * extension - 1.05 * run * (phase * 2. - 0.18).sin(),
            ) + along(side, 3.65 * run * (p.face - p.spine).sin() as f32),
            radius: (13.8 + 2.3 * nap) * bulk - 1.4 * extension + 0.49 * breath,
        };
        let legs = std::array::from_fn(|i| {
            let rear = i < 2;
            let s = SIDES[i % 2];
            let depth = s * dx;
            // Diagonal walk resolves to two offset fore and hind contacts.
            // During support only the foot advances backwards. Lifting and
            // folding the wrist belong to the returning half of the cycle.
            let offset = PI * 0.5 * (1. - gallop) + 0.47 * gallop;
            let a = phase + s * offset + if rear { PI - 0.48 } else { 0. };
            let (swing, contact) = a.sin_cos();
            let lift = (0.5 - 0.5 * contact).powi(2);
            let reach = -swing * (11.5 + 5.2 * gallop);
            let push = if rear {
                0.
            } else {
                (p.grip + if p.paw == s as i32 { p.hit } else { 0. }).min(1.) as f32
            };
            let planted = if rear {
                hip + along(side, s * 8.6) + along(DOWN, 10.)
            } else {
                V::from_xy(s * 10.4, 13.8)
            };
            let fold = gallop * swing.max(0.).powi(2);
            let reach = if rear {
                reach - stride
            } else {
                reach + 4. + 5.7 * fold
            };
            let ground = 17.6 - 8.8 * dy * dy - if rear { 0. } else { 3.5 * fold };
            let traveling = along(fw, reach)
                + along(side, s * (3. + 11. * dy * dy))
                + along(
                    DOWN,
                    ground - 6.6 * lift - bob * (1. - lift) - 2.6 * extension.max(0.),
                );
            let joint = if rear { hip } else { back.shoulder };
            let root = joint + along(side, s * 5.) + along(DOWN, 1.8);
            let target = along(look, 22.) + along(normal(look), s * 5.3);
            let toe = between(between(planted, traveling, run), target, push);
            Leg {
                root,
                toe: between(toe, root, 0.55 * tuck + 0.28 * nap),
                knee: along(
                    fw,
                    (if rear { 4.2 } else { -3.6 }) * (1. + 0.68 * lift * run),
                ),
                breadth: if rear { 8.5 } else { 6.6 },
                push,
                depth,
            }
        });
        let len = length * (1. - 0.58 * tuck) * (1. - nap);
        let tail = (len >= 0.10).then(|| {
            let (ty, tx) = (p.tail as f32).sin_cos();
            let trail = V::from_xy(-tx, -ty);
            let curl = normal(trail);
            let wave = (p.time * 3.5).sin() as f32 * 5. + p.lean as f32 * 8.;
            let turn = (tx + 0.6 * ty).clamp(-1., 1.);
            let root = hip - along(DOWN, 2.);
            let tip = root
                + along(trail, (34. - 18. * turn.abs() * (1. - run)) * len)
                + along(
                    curl,
                    ((25. - 13. * run) * turn + wave + 4. * run * (phase - 2.).sin()) * len,
                );
            // Split one centreline at t=1/2 before offsetting its contours.
            // The midpoint derivative follows the same smooth bend as the tip.
            let a =
                root - along(fw, (29. - 13. * run) * len) - along(DOWN, (2.5 + run * 2.2) * len);
            let b = tip + along(trail, (16. * turn.abs() * (1. - run) - 10. * run) * len)
                - along(
                    curl,
                    (5. * turn
                        + 3.2 * run * (phase - 0.93).sin()
                        + 2.6 * (p.time * 4.6).cos() as f32)
                        * len,
                );
            TailCurve {
                root,
                elbow: along(root + tip, 0.125) + along(a + b, 0.375),
                tip,
                start: along(a - root, 0.5),
                mid: along(b + tip - root - a, 0.125),
                end: along(tip - b, 0.5),
            }
        });
        Self {
            bob,
            tilt,
            back,
            legs,
            tail,
        }
    }

    pub fn paint(
        &self,
        dst: &mut PixmapMut<'_>,
        t: Transform,
        p: &Pose,
        c: &Palette,
        border: bool,
        paths: &mut Paths,
    ) {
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
        for leg in &self.legs[2..] {
            let (x, y) = (leg.toe.x, leg.toe.y);
            if leg.push > 0.44 {
                oval(dst, t, c.pad, x, y + 1., 2.95, 2.35);
                for i in [-1.0f32, 0.0, 1.0] {
                    oval(
                        dst,
                        t,
                        c.pad,
                        x + i * 2.68,
                        y - 2.6 + i.abs() * 0.65,
                        1.,
                        1.08,
                    );
                }
            }
            if leg.push > 0.1 && p.grip < 0.3 {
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
