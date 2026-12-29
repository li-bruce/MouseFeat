//! Pointer toys and a small school of koi. All motion is in logical pixels;
//! one fixed-size state belongs to the scene. These routines never move,
//! replace, capture or hide the Windows cursor.
use crate::{
    art::raster::{line, oval, Rgba},
    model::Pose,
    scene::Input,
};
use std::{
    f32::consts::{PI, TAU},
    sync::OnceLock,
};
use tiny_skia::{
    FillRule, LineJoin, Paint, Path, PathBuilder, PixmapMut, Point, Stroke, Transform,
};

const MILK: Rgba = [255, 253, 239, 255];
const INK: Rgba = [30, 41, 60, 255];

fn xy(x: f32, y: f32) -> Point {
    Point::from_xy(x, y)
}
fn mul(v: Point, k: f32) -> Point {
    xy(v.x * k, v.y * k)
}
fn rotate(v: Point, a: f32) -> Point {
    let (s, c) = a.sin_cos();
    xy(c * v.x - s * v.y, s * v.x + c * v.y)
}
fn blend(dt: f32, rate: f32) -> f32 {
    1. - (-dt * rate).exp()
}
fn turn(a: f32, b: f32, rate: f32, dt: f32) -> f32 {
    let arc = (b - a + PI).rem_euclid(TAU) - PI;
    (a + arc * blend(dt, rate)).rem_euclid(TAU)
}
fn local(c: Point, scale: f32, angle: f32) -> Transform {
    let (s, w) = angle.sin_cos();
    Transform::from_row(w * scale, s * scale, -s * scale, w * scale, c.x, c.y)
}

fn fill(s: &mut PixmapMut<'_>, t: Transform, path: &Path, c: Rgba) {
    let mut paint = Paint::default();
    paint.set_color_rgba8(c[0], c[1], c[2], c[3]);
    s.fill_path(path, &paint, FillRule::Winding, t, None);
}

// Precompute the rim and the thin inner contour. Drawing a scaled path keeps
// every tail beat smooth even at 200% scaling without an atlas of poses.
struct Shape {
    path: Path,
    rim: Path,
    edge: Path,
}
impl Shape {
    fn new(x: f32, y: f32, segments: &[[f32; 6]]) -> Self {
        let mut b = PathBuilder::new();
        b.move_to(x, y);
        for &[x1, y1, x2, y2, x3, y3] in segments {
            b.cubic_to(x1, y1, x2, y2, x3, y3);
        }
        b.close();
        let path = b.finish().unwrap();
        let stroke = |width| {
            path.stroke(
                &Stroke {
                    width,
                    line_join: LineJoin::Round,
                    ..Default::default()
                },
                3.,
            )
            .unwrap()
        };
        Self {
            rim: stroke(2.8),
            edge: stroke(0.95),
            path,
        }
    }
    fn paint(&self, s: &mut PixmapMut<'_>, t: Transform, c: Rgba) {
        fill(s, t, &self.rim, MILK);
        fill(s, t, &self.path, c);
        fill(s, t, &self.edge, [24, 50, 73, 199]);
    }
}

#[derive(Copy, Clone, Default)]
struct Fish {
    offset: Point,
    face: f32,
    fin: f32,
    phase: f32,
}

#[derive(Default)]
pub struct Play {
    group: [Fish; 6],
    previous: Option<Point>,
    heading: f32,
    pointer_prev: Option<Point>,
    angle: f32,
    swing: f32,
}

// Staggered lanes are relative to the leader. Size, base colour and markings
// distinguish individuals across changes of direction.
const SCHOOL: [(f32, f32, f32, Rgba, Rgba); 6] = [
    (15., 0., 1.06, [255, 235, 185, 255], [247, 82, 39, 255]),
    (-3., -26., 0.89, [95, 222, 224, 255], [13, 126, 166, 255]),
    (-4., 25., 0.96, [255, 158, 132, 255], [226, 57, 87, 255]),
    (-23., 0., 0.83, [255, 216, 77, 255], [246, 119, 25, 255]),
    (-40., -25., 0.81, [183, 179, 255, 255], [90, 81, 189, 255]),
    (-41., 23., 0.76, [245, 245, 226, 255], [38, 93, 112, 255]),
];

impl Play {
    fn swim(&mut self, f: Input, p: &Pose, elapsed: f64) {
        let center = xy(p.x as f32, p.y as f32);
        let dt = elapsed.clamp(0.00001, 0.1) as f32;
        let scale = p.scale.max(0.1);
        let old = self.previous.replace(center);
        let mut travel = mul(center - old.unwrap_or(center), 1. / scale);
        if travel.length() > 15. {
            travel.set_length(15.);
        }
        let food = mul(xy(f.x as f32, f.y as f32) - center, 1. / scale);
        let t = p.time as f32;
        let active = (1. - p.nap as f32).clamp(0., 1.);
        let target = p.face as f32;
        self.heading = if old.is_none() {
            target
        } else {
            turn(self.heading, target, 11., dt)
        };
        let row =
            self.heading + 0.35 * (p.roll as f32).sin() + 0.28 * (p.dizzy as f32) * (t * 14.).sin();
        for (i, (fish, &(x, y, ..))) in self.group.iter_mut().zip(SCHOOL.iter()).enumerate() {
            let j = i as f32;
            let a = 1.9 * j + t * (1.5 + 0.1 * j);
            let wag = 3.8 * active;
            let lane = xy(
                x + wag * a.sin() + p.hit as f32 * (9. - j),
                y * (1. + p.grip as f32 * 0.18) + wag * (1.22 * a + j).cos(),
            );
            let goal = rotate(lane, row);
            if old.is_none() {
                fish.offset = goal;
                fish.face = row;
                fish.fin = row;
                fish.phase = 1.2 * j;
            } else {
                // Only part of the leader's travel carries the school. The
                // smaller fish further back have a longer reaction time.
                fish.offset -= mul(travel, 0.16 + 0.06 * j);
                fish.offset += mul(goal - fish.offset, blend(dt, 21. - 1.7 * j));
            }
            fish.phase = (fish.phase
                + dt * (1. + 0.045 * j) * (6.8 + 13. * p.run as f32 + 6. * p.hit as f32) * active)
                .rem_euclid(TAU);
        }
        // Leave room for moving fins at the edges of the active screen.
        let b = f.bounds;
        let corner = mul(xy(b.left as f32, b.top as f32) - center, 1. / scale);
        let extent = mul(xy(b.right as f32, b.bottom as f32) - center, 1. / scale);
        let bounded = extent.x - corner.x > 52. && extent.y - corner.y > 52.;
        let axis = rotate(xy(1., 0.), row);
        // Three positional projections keep the 15 pairs apart. Compress
        // distances along the school axis to allow more space for tails.
        for _ in 0..3 {
            for i in 0..self.group.len() {
                for j in 0..i {
                    let d = self.group[i].offset - self.group[j].offset;
                    let len = (d - mul(axis, 0.315 * axis.dot(d))).length();
                    let min_dist = 12.2 * (SCHOOL[i].2 + SCHOOL[j].2);
                    if len < min_dist {
                        let push = if len > 0.01 {
                            mul(d, 0.5 * (min_dist - len) / len)
                        } else {
                            xy(0., min_dist * 0.5)
                        };
                        self.group[i].offset += push;
                        self.group[j].offset -= push;
                    }
                }
            }
            for (fish, &(_, _, size, ..)) in self.group.iter_mut().zip(&SCHOOL) {
                let away = fish.offset - food;
                let clearance = 13. * size + if f.down { 22. } else { 15. } * f.dpi / scale;
                let gap = clearance - away.length();
                if gap > 0. {
                    fish.offset += mul(away, gap.min(125. * dt) / away.length().max(0.1));
                }
                if bounded {
                    let margin = 23. * size;
                    fish.offset.x = fish.offset.x.clamp(corner.x + margin, extent.x - margin);
                    fish.offset.y = fish.offset.y.clamp(corner.y + margin, extent.y - margin);
                }
                if fish.offset.length() > 73. {
                    fish.offset.set_length(73.);
                }
            }
        }
        for (i, fish) in self.group.iter_mut().enumerate() {
            let delta = food - fish.offset;
            let face = if delta.length() > 1. {
                delta.y.atan2(delta.x)
            } else {
                row
            };
            fish.face = turn(fish.face, face, 21. - 1.2 * i as f32, dt);
            fish.fin = turn(fish.fin, fish.face, 10., dt);
        }
    }

    pub fn fish(
        &mut self,
        s: &mut PixmapMut<'_>,
        f: Input,
        p: &Pose,
        left: i32,
        top: i32,
        dt: f64,
    ) {
        self.swim(f, p, dt);
        let origin = xy((p.x - left as f64) as f32, (p.y - top as f64) as f32);
        for (fish, &(_, _, size, base, mark)) in self.group.iter().zip(SCHOOL.iter()).rev() {
            let c = origin + mul(fish.offset, p.scale);
            let amplitude = 0.95 + 0.34 * p.run as f32 - 0.62 * p.nap as f32;
            let heading = fish.face + fish.phase.sin() * 0.08 * amplitude;
            let lag = (fish.fin - heading + PI).rem_euclid(TAU) - PI;
            let tail = (fish.phase - 0.85).sin() * 0.56 * amplitude + lag.clamp(-0.65, 0.65);
            koi(
                s,
                local(c, p.scale * size, heading),
                base,
                mark,
                tail,
                fish.phase,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pointer(
        &mut self,
        s: &mut PixmapMut<'_>,
        kind: &str,
        f: Input,
        p: &Pose,
        left: i32,
        top: i32,
        dt: f64,
    ) {
        if !matches!(kind, "laser" | "wand" | "bait") {
            self.pointer_prev = None;
            return;
        }
        let dpi = f.dpi.max(0.5);
        let cursor = xy(f.x as f32, f.y as f32);
        let prev = self.pointer_prev.replace(cursor);
        let motion = cursor - prev.unwrap_or(cursor);
        let dt = dt.clamp(0.00001, 0.1) as f32;
        // Place the toy beside the OS pointer. Swing to the other side near
        // the monitor edge, smoothing the angle rather than snapping.
        let b = f.bounds;
        let reach = if kind == "wand" { 47. } else { 23. } * dpi;
        let mut dir = if kind == "laser" {
            xy(-0.42, -1.)
        } else {
            xy(-1., -1.)
        };
        if b.right > b.left && b.bottom > b.top {
            if cursor.x < b.left as f32 + reach {
                dir.x = -dir.x;
            }
            if cursor.y < b.top as f32 + reach {
                dir.y = 1.;
            }
        }
        if kind == "wand" && motion.length() > dt * 35. * dpi {
            dir = -motion;
            if cursor.x < b.left as f32 + reach {
                dir.x = dir.x.abs();
            }
            if cursor.x > b.right as f32 - reach {
                dir.x = -dir.x.abs();
            }
            if cursor.y < b.top as f32 + reach {
                dir.y = dir.y.abs();
            }
            if cursor.y > b.bottom as f32 - reach {
                dir.y = -dir.y.abs();
            }
        }
        let face = dir.y.atan2(dir.x);
        if prev.is_none() {
            self.angle = face;
            self.swing = face;
        }
        self.angle = turn(self.angle, face, 22., dt);
        self.swing = turn(self.swing, self.angle, 8., dt);
        let transform = local(cursor - xy(left as f32, top as f32), dpi, self.angle);
        let t = p.time as f32;
        let pressed = if f.down { 1. } else { p.hit as f32 };
        match kind {
            "laser" => laser(s, transform, t, pressed),
            "bait" => bait(s, transform, t, pressed),
            "wand" => wand(
                s,
                transform,
                t,
                pressed,
                (self.swing - self.angle + PI).rem_euclid(TAU) - PI,
            ),
            _ => {}
        }
    }
}

fn koi(s: &mut PixmapMut<'_>, t: Transform, base: Rgba, mark: Rgba, bend: f32, phase: f32) {
    static BODY: OnceLock<Shape> = OnceLock::new();
    static TAIL: OnceLock<Shape> = OnceLock::new();
    let tail = TAIL.get_or_init(|| {
        Shape::new(
            2.3,
            0.,
            &[
                [0., -4., -5., -6.8, -10.5, -6.1],
                [-9.7, -3.4, -8., -1.1, -5., 0.],
                [-8., 1.1, -9.7, 3.4, -10.5, 6.1],
                [-5., 6.8, 0., 4., 2.3, 0.],
            ],
        )
    });
    let body = BODY.get_or_init(|| {
        Shape::new(
            11.2,
            0.,
            &[
                [11., -4.9, 6.1, -7.9, 0., -6.6],
                [-6.1, -5.7, -7.4, -2.5, -13., -1.3],
                [-13.7, -0.7, -13.7, 0.7, -13., 1.3],
                [-7.4, 2.5, -6.1, 5.7, 0., 6.6],
                [6.1, 7.9, 11., 4.9, 11.2, 0.],
            ],
        )
    });
    let fan = t.pre_translate(-11.4, 0.).pre_rotate(bend.to_degrees());
    tail.paint(s, fan, mark);
    for k in [-1., 1.] {
        line(
            s,
            fan,
            [255, 251, 222, 185],
            0.85,
            [-0.7, 0., -7.9, 4.45 * k],
        );
        let fin = t
            .pre_translate(1., 4.8 * k)
            .pre_rotate((-44. + phase.sin() * 14.) * k);
        oval(s, fin, MILK, -2., 0., 4.85, 2.95);
        oval(s, fin, mark, -2., 0., 4.15, 2.1);
    }
    body.paint(s, t, base);
    oval(s, t, mark, -5., -0.5, 3.95, 3.04);
    oval(s, t, mark, 3.6, 0.25, 3.8, 3.65);
    oval(s, t, mark, -0.8, 3.7, 1.95, 1.73);
    line(s, t, [255, 255, 241, 174], 1.07, [-6., -1.8, 2.9, -3.2]);
    for k in [-1., 1.] {
        oval(s, t, MILK, 6.4, 4.46 * k, 2.47, 2.28);
        oval(s, t, INK, 6.65, 4.48 * k, 1.68, 1.7);
        oval(s, t, MILK, 7.06, 3.95 * k, 0.59, 0.59);
    }
    oval(s, t, [255, 255, 255, 221], 7.45, -1.36, 1.18, 0.62);
}

fn ring(s: &mut PixmapMut<'_>, t: Transform, c: Rgba, r: f32) {
    static RING: OnceLock<Path> = OnceLock::new();
    let path = RING.get_or_init(|| {
        PathBuilder::from_circle(0., 0., 6.)
            .unwrap()
            .stroke(
                &Stroke {
                    width: 1.1,
                    ..Default::default()
                },
                2.,
            )
            .unwrap()
    });
    fill(s, t.pre_scale(r / 6., r / 6.), path, c)
}
fn laser(s: &mut PixmapMut<'_>, t: Transform, time: f32, press: f32) {
    let t = t.pre_translate(10.5, 0.);
    for i in 0..7 {
        let r = 5. - 0.33 * i as f32;
        oval(s, t, [255, 11, 55, 17 + i * 5], 0., 0., r, r);
    }
    let r = 2.85 + 0.24 * (time * 5.2).sin() + press * 0.31;
    oval(s, t, [186, 12, 46, 255], 0., 0., r + 0.47, r + 0.47);
    oval(s, t, [255, 42, 65, 255], 0., 0., r, r);
    oval(s, t, [255, 250, 230, 255], 0., 0., r * 0.53, r * 0.53);
    if press > 0.01 {
        ring(s, t, [255, 38, 77, (press * 151.) as u8], 4. + press * 0.55);
    }
}
fn bait(s: &mut PixmapMut<'_>, t: Transform, time: f32, press: f32) {
    let t = t.pre_translate(15., 0.);
    let phase = (time * 0.84 + press * 0.12).fract();
    ring(
        s,
        t,
        [20, 146, 155, ((1. - phase) * 205.) as u8],
        4.7 + 4.5 * phase,
    );
    ring(
        s,
        t,
        [255, 255, 248, ((1. - phase) * 230.) as u8],
        4. + 4.5 * phase,
    );
    let tr = t.pre_rotate(time * 45.);
    for a in [0., 124., 240.] {
        let piece = tr.pre_rotate(a);
        oval(s, piece, [200, 103, 27, 255], 5.8, 0., 1.33, 1.33);
        oval(s, piece, [255, 222, 121, 255], 5.9, 0., 0.78, 0.78);
    }
    oval(s, t, MILK, 0., 0., 4.3, 4.3);
    oval(s, t, [141, 77, 33, 255], 0., 0., 3.57, 3.57);
    oval(s, t, [248, 143, 30, 255], 0., 0., 2.86, 2.86);
    oval(s, t, [255, 227, 120, 255], 0.69, 0.63, 1.48, 1.37);
}

fn wand(s: &mut PixmapMut<'_>, t: Transform, time: f32, press: f32, lag: f32) {
    static FEATHER: OnceLock<Shape> = OnceLock::new();
    let feather = FEATHER.get_or_init(|| {
        Shape::new(
            0.,
            0.,
            &[
                [3., -3.9, 10., -4.35, 15., -0.25],
                [9., 2.7, 6., 5., 0., 0.],
            ],
        )
    });
    let flex = lag.clamp(-0.78, 0.78) + 0.16 * (time * 4.8).sin();
    let rod = [8., 0., 20., 0.];
    line(s, t, MILK, 4.3, rod);
    line(s, t, INK, 2.83, rod);
    line(s, t, [151, 131, 243, 255], 1.22, [8., -0.3, 15., -0.3]);
    let mut ribbon = t.pre_translate(20., 0.);
    for j in 0..4 {
        let a = flex * 0.24 + 0.27 * (time * 5.7 - j as f32 * 0.98).sin();
        ribbon = ribbon.pre_rotate(a.to_degrees());
        line(s, ribbon, [69, 47, 82, 255], 1.9, [0., 0., 2.55, 0.]);
        line(s, ribbon, [255, 181, 96, 255], 1., [0., 0., 2.55, 0.]);
        ribbon = ribbon.pre_translate(2.55, 0.);
    }
    let tuft = ribbon.pre_rotate((0.25 * flex).to_degrees());
    for (angle, col, k) in [
        (-37., [255, 192, 73, 255], 0.8),
        (35., [87, 219, 207, 255], 0.84),
        (0., [248, 80, 127, 255], 1.),
    ] {
        let pen = tuft.pre_rotate(angle * (1. + 0.32 * press)).pre_scale(k, k);
        feather.paint(s, pen, col);
        line(s, pen, [255, 250, 239, 221], 0.81, [0., 0., 11.9, -0.4]);
    }
    oval(s, tuft, INK, 0., 0., 3.15, 3.15);
    oval(s, tuft, [255, 183, 64, 255], 0., 0., 2.43, 2.43);
    oval(s, tuft, MILK, 0.65, -0.72, 0.91, 0.91);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Bounds;
    use tiny_skia::{Color, Pixmap};
    const SCREEN: Bounds = Bounds {
        left: -1920.,
        right: 0.,
        top: 0.,
        bottom: 1080.,
    };
    fn input(x: i32, y: i32, dpi: f32) -> Input {
        Input {
            x,
            y,
            dpi,
            bounds: SCREEN,
            ..Default::default()
        }
    }

    #[test]
    fn fish_keep_distance_and_turn_at_mixed_rates() {
        for hz in [18., 60., 144., 240.] {
            let mut play = Play::default();
            for i in 0..(4. * hz) as i32 {
                let time = i as f64 / hz;
                let x = -800. + 300. * (4. * time).sin();
                let s = 1.25;
                let angle = if (time * 4.).cos() > 0. {
                    0.
                } else {
                    std::f64::consts::PI
                };
                let p = Pose {
                    x,
                    y: 600.,
                    face: angle,
                    run: 1.,
                    time,
                    scale: s,
                    ..Pose::default()
                };
                let f = input((x + 57. * angle.cos()) as i32, 600, s);
                let last = play.group;
                play.swim(f, &p, 1. / hz);
                for (index, fish) in play.group.iter().enumerate() {
                    assert!(fish.offset.length() <= 73.01 && fish.face.is_finite());
                    if i > 0 {
                        assert!((fish.offset - last[index].offset).length() < 70.);
                    }
                    for other in &play.group[..index] {
                        assert!(fish.offset.distance(other.offset) > 13.);
                    }
                }
            }
        }
    }

    #[test]
    fn toys_leave_the_cursor_hotspot_clear() {
        let mut surface = Pixmap::new(256, 256).unwrap();
        for dpi in [1., 1.25, 2.5] {
            for kind in ["none", "laser", "wand", "bait"] {
                let mut play = Play::default();
                for j in 0..48 {
                    let f = input(-1920 + j * 11, 200 + (j % 4) * 31, dpi);
                    let p = Pose {
                        time: j as f64 * 0.3,
                        hit: 0.9,
                        ..Default::default()
                    };
                    surface.fill(Color::TRANSPARENT);
                    play.pointer(
                        &mut surface.as_mut(),
                        kind,
                        f,
                        &p,
                        f.x - 128,
                        f.y - 128,
                        1. / 60.,
                    );
                    for y in 125..131 {
                        for x in 125..131 {
                            assert_eq!(surface.pixel(x, y).unwrap().alpha(), 0);
                        }
                    }
                    assert_eq!(
                        surface.pixels().iter().any(|pixel| pixel.alpha() > 160),
                        kind != "none"
                    );
                }
            }
        }
    }

    #[test]
    #[ignore = "set PLAY_OUTPUT to a directory for PNG inspection"]
    fn render_play() {
        let Some(dir) = std::env::var_os("PLAY_OUTPUT") else {
            return;
        };
        let mut play = Play::default();
        let mut out = Pixmap::new(1080, 720).unwrap();
        for i in 0..6 {
            let x = 180 + i % 3 * 360;
            let y = 180 + i / 3 * 360;
            let s = if i < 3 { 2.1 } else { 4.5 };
            let kind = ["bait", "bait", "bait", "laser", "wand", "bait"][i as usize];
            let mut tile = Pixmap::new(360, 360).unwrap();
            tile.fill(if i % 2 == 0 {
                Color::from_rgba8(239, 249, 245, 255)
            } else {
                Color::from_rgba8(19, 45, 58, 255)
            });
            for j in 0..60 {
                let time = (i * 60 + j) as f64 / 60.;
                let face = [0., -0.65, 1.85, 0., 0., 0.][i as usize];
                let p = Pose {
                    x: -800.,
                    y: 420.,
                    face,
                    time,
                    run: 1.,
                    scale: s,
                    ..Pose::default()
                };
                let f = input(
                    -800 + (s * 47. * (face.cos() as f32)) as i32,
                    420 + (s * 47. * (face.sin() as f32)) as i32,
                    s,
                );
                let offset = if i < 3 {
                    (-980, 240)
                } else {
                    (f.x - 225, f.y - 225)
                };
                if j == 59 {
                    if i < 3 {
                        play.fish(&mut tile.as_mut(), f, &p, offset.0, offset.1, 1. / 60.);
                    }
                    play.pointer(
                        &mut tile.as_mut(),
                        kind,
                        f,
                        &p,
                        offset.0,
                        offset.1,
                        1. / 60.,
                    );
                } else {
                    play.swim(f, &p, 1. / 60.);
                }
            }
            out.draw_pixmap(
                x - 180,
                y - 180,
                tile.as_ref(),
                &Default::default(),
                Transform::identity(),
                None,
            );
        }
        let file = std::fs::File::create(std::path::PathBuf::from(dir).join("play.png")).unwrap();
        let mut enc = png::Encoder::new(file, out.width(), out.height());
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(out.data())
            .unwrap();
    }
}
