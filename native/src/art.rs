//! The procedural pets use the same local joint coordinates as the studio.
//! The renderer owns just the selected pet's palette and static contours.
pub(crate) mod cat;
pub(crate) mod raster;
pub(crate) mod skin;
pub(crate) mod tail;

use crate::model::{Pet, Pose};
use raster::{line, oval, Rgba, Shade};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder,
    PixmapMut, Point, Rect, SpreadMode, Stroke, Transform,
};

const INK: Rgba = [20, 20, 35, 255];
const MILK: Rgba = [255, 253, 246, 255];
const GOLD: Rgba = [255, 189, 70, 255];
const SHINE: Rgba = [255, 253, 246, 133];
const RIM: Rgba = [255, 255, 249, 247];
const SIDES: [f32; 2] = [-1.0, 1.0];

struct Palette {
    fur: Rgba,
    snout: Rgba,
    ear: Rgba,
    lining: Rgba,
    boot: Rgba,
    pad: Rgba,
    key: Rgba,
    crease: Rgba,
    smile: Rgba,
    whisker: Rgba,
    back: Shade,
    coat: Paint<'static>,
    cheek: Paint<'static>,
    iris: Shade,
}

fn rgb(hex: &str) -> Rgba {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x242431);
    [(value >> 16) as u8, (value >> 8) as u8, value as u8, 255]
}

fn mix(a: Rgba, b: Rgba, f: f32) -> Rgba {
    let channel = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * f) as u8;
    [channel(0), channel(1), channel(2), 255]
}

fn solid(c: Rgba) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(c[0], c[1], c[2], c[3]);
    paint
}

fn gradient(a: Rgba, b: Rgba, y0: f32, y1: f32) -> Paint<'static> {
    let color = |c: Rgba| Color::from_rgba8(c[0], c[1], c[2], c[3]);
    let stops = vec![
        GradientStop::new(0., color(a)),
        GradientStop::new(1., color(b)),
    ];
    let mut paint = solid(a);
    if let Some(shader) = LinearGradient::new(
        Point::from_xy(0., y0),
        Point::from_xy(0., y1),
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        paint.shader = shader;
    }
    paint
}

// A soft key from the upper left. Build once per palette and reuse as the
// camera turns, so changing the eye position never moves the light source.
fn dome(fur: Rgba) -> Paint<'static> {
    let center = Point::from_xy(-6., -8.);
    let stops = [
        (0., mix(fur, MILK, 0.22)),
        (0.62, fur),
        (1., mix(fur, INK, 0.74)),
    ]
    .into_iter()
    .map(|(at, c)| GradientStop::new(at, Color::from_rgba8(c[0], c[1], c[2], 255)))
    .collect();
    let mut paint = solid(fur);
    if let Some(shader) = tiny_skia::RadialGradient::new(
        center,
        center,
        25.,
        stops,
        SpreadMode::Pad,
        Transform::from_scale(1., 0.9),
    ) {
        paint.shader = shader;
    }
    paint
}

impl Palette {
    fn new(pet: &Pet) -> Self {
        let fur = rgb(&pet.body);
        let lining = rgb(&pet.inner);
        let iris = rgb(&pet.iris);
        let deep = mix(fur, INK, 0.38);
        let light = mix(fur, MILK, 0.14);
        let high = fur[0].max(fur[1]).max(fur[2]);
        let low = fur[0].min(fur[1]).min(fur[2]);
        let luminance = (high as f32 + low as f32) / 510.;
        Self {
            fur,
            lining,
            snout: mix(fur, MILK, 0.085),
            ear: mix(fur, INK, 0.12),
            boot: rgb(&pet.belly),
            pad: mix(lining, INK, 0.06),
            key: mix(deep, INK, 0.42),
            crease: mix(fur, INK, 0.58),
            smile: if luminance < 0.43 {
                mix(MILK, fur, 0.68)
            } else {
                INK
            },
            whisker: mix(fur, if luminance < 0.45 { MILK } else { INK }, 0.52),
            back: Shade::new(light, deep, -19., 20.),
            coat: gradient(light, deep, -20., 16.),
            cheek: if cat_rig(pet) {
                dome(fur)
            } else {
                gradient(light, fur, -16., 8.)
            },
            iris: Shade::new(mix(iris, INK, 0.17), mix(iris, MILK, 0.16), -7., 7.),
        }
    }
}

fn spline(start: [f32; 2], segments: &[[f32; 6]], closed: bool) -> Path {
    let mut pb = PathBuilder::new();
    pb.move_to(start[0], start[1]);
    for &[a, b, c, d, u, v] in segments {
        pb.cubic_to(a, b, c, d, u, v);
    }
    if closed {
        pb.close();
    }
    pb.finish().expect("finite cubic geometry")
}

fn round_pen(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

fn fill(dst: &mut PixmapMut<'_>, t: Transform, path: &Path, paint: &Paint<'_>) {
    dst.fill_path(path, paint, FillRule::Winding, t, None);
}

fn stroke(dst: &mut PixmapMut<'_>, t: Transform, path: &Path, c: Rgba, width: f32) {
    dst.stroke_path(path, &solid(c), &round_pen(width), t, None);
}

fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> Path {
    PathBuilder::from_oval(
        Rect::from_xywh(x - rx, y - ry, 2. * rx, 2. * ry).expect("positive ellipse"),
    )
    .unwrap()
}

struct Contour {
    base: Path,
    outline: Path,
    edge: Path,
}

impl Contour {
    fn new(base: Path) -> Self {
        // These never deform. Build both rings only when selecting a pet.
        let outline = base.stroke(&round_pen(3.75), 4.).unwrap();
        let edge = base.stroke(&round_pen(0.85), 4.).unwrap();
        Self {
            base,
            outline,
            edge,
        }
    }
    fn paint(
        &self,
        dst: &mut PixmapMut<'_>,
        t: Transform,
        border: bool,
        paint: &Paint<'_>,
        key: Rgba,
    ) {
        if border {
            fill(dst, t, &self.outline, &solid(RIM));
        } else {
            fill(dst, t, &self.base, paint);
            fill(dst, t, &self.edge, &solid(key));
        }
    }
}

fn ear_pair(kind: &str) -> Option<(Contour, Path)> {
    let (outer, inner) = match kind {
        "none" => return None,
        "round" => (
            ellipse(12.5, -12.5, 6.5, 6.5),
            ellipse(12.75, -12.5, 3.75, 4.),
        ),
        "long" => (
            spline([4., -9.], &[[1., -39., 21., -46., 13., -10.]], true),
            spline([6., -10.], &[[6., -33., 17., -40., 11., -10.]], true),
        ),
        "fold" => (
            spline(
                [7., -12.],
                &[
                    [17., -19., 27., -6., 21., 4.],
                    [15., 10., 15., -3., 7., -12.],
                ],
                true,
            ),
            spline([11., -10.], &[[18., -14., 23., -1., 20., 1.]], true),
        ),
        _ => (
            spline(
                [3., -11.],
                &[
                    [6., -14., 13., -20., 15.5, -19.5],
                    [18., -19., 18.4, -9., 16., -3.],
                ],
                true,
            ),
            spline(
                [7., -11.],
                &[
                    [9., -13., 13., -16., 14.4, -16.1],
                    [15.4, -15., 16., -10., 14.4, -6.],
                ],
                true,
            ),
        ),
    };
    Some((Contour::new(outer), inner))
}

#[derive(PartialEq)]
enum Tail {
    None,
    Puff,
    Brush,
    Curve,
}

// Choose the skeleton independently of fur colour and markings.
fn cat_rig(pet: &Pet) -> bool {
    pet.ears == "point" && pet.tail == "curve"
}

pub struct Art {
    cat: bool,
    cat_paths: cat::Paths,
    skin: skin::Skin,
    colors: Palette,
    ears: Option<(Contour, Path)>,
    head: Contour,
    blaze: Option<Path>,
    spots: bool,
    socks: bool,
    collar: bool,
    tail: Tail,
    length: f32,
    bulk: f32,
    curl: Option<[Path; 3]>,
    shine: Path,
    eyelid: Path,
    mouth: Path,
    glint: Path,
}

impl Art {
    pub(crate) fn is_cat(&self) -> bool {
        self.cat
    }

    pub fn new(pet: &Pet) -> Self {
        let head = spline(
            [-18., 1.],
            &[
                [-18., -9., -10., -14., 0., -14.],
                [10., -14., 18., -9., 18., 1.],
                [19., 10., 8., 13.9, 0., 13.6],
                [-8., 13.9, -19., 10., -18., 1.],
            ],
            true,
        );
        let blaze = (pet.mark == "blaze").then(|| {
            spline(
                [-16., 2.],
                &[
                    [-7., 6., -3., 2., 0., -3.],
                    [3., 2., 7., 6., 16., 2.],
                    [15., 16., -15., 16., -16., 2.],
                ],
                true,
            )
        });
        let curl = if !cat_rig(pet) && matches!(pet.tail.as_str(), "curve" | "brush") {
            let path = spline([-26., 0.], &[[-35., 16., -12., 21., 5., 15.]], false);
            let weight = if pet.tail == "brush" { 12. } else { 6.7 };
            Some(
                [weight + 3.1, weight, weight * 0.69]
                    .map(|width| path.stroke(&round_pen(width), 4.).unwrap()),
            )
        } else {
            None
        };
        Self {
            cat: cat_rig(pet),
            cat_paths: cat::Paths::default(),
            skin: skin::Skin::from_pet(pet),
            colors: Palette::new(pet),
            ears: ear_pair(&pet.ears),
            head: Contour::new(head),
            blaze,
            spots: pet.mark == "spots",
            socks: pet.mark == "socks",
            collar: pet.mark == "solid" && pet.ears == "point",
            tail: match pet.tail.as_str() {
                "none" => Tail::None,
                "puff" => Tail::Puff,
                "brush" => Tail::Brush,
                _ => Tail::Curve,
            },
            length: pet.tail_length,
            bulk: pet.bulk,
            curl,
            shine: spline(
                [6.16, 12.15],
                &[[12.1, 12., 15.84, 7.95, 18.04, 3.9]],
                false,
            )
            .stroke(&round_pen(0.89), 4.)
            .unwrap(),
            eyelid: spline([-3.4, 0.], &[[-2., 2.5, 2., 2.5, 3.4, 0.]], false)
                .stroke(&round_pen(0.83), 4.)
                .unwrap(),
            mouth: spline([0., 6.], &[[0., 7.8, 2.13, 8., 2.62, 6.66]], false)
                .stroke(&round_pen(0.83), 4.)
                .unwrap(),
            glint: spline(
                [-10., -9.2],
                &[[-9., -10.3, -6.6, -11.2, -5.4, -11.2]],
                false,
            )
            .stroke(&round_pen(0.89), 4.)
            .unwrap(),
        }
    }

    pub fn draw(&mut self, dst: &mut PixmapMut<'_>, p: &Pose, x: f32, y: f32, outline: bool) {
        if !(x.is_finite() && y.is_finite() && p.scale > 0.0 && p.scale.is_finite()) {
            return;
        }
        let mut root = Transform::from_translate(x, y).pre_scale(p.scale, p.scale);
        if p.lift > 0. || p.squash > 0. {
            root = root.pre_rotate((12. * p.lean) as f32).pre_scale(
                (1. + 0.10 * p.squash + 0.035 * p.lift) as f32,
                (1. - 0.13 * p.squash + 0.07 * p.lift) as f32,
            );
        }
        let nap = p.nap as f32;
        let run = (p.run * (1. - p.nap) * (1. - p.lift)) as f32;
        let cat = self
            .is_cat()
            .then(|| cat::Gait::new(p, run, self.bulk, self.length));
        let bob = cat.as_ref().map_or_else(
            || (p.time * 3.).sin() as f32 * 0.5 - (p.step.sin() as f32).abs() * 2.15 * run,
            |g| g.bob,
        );
        let squeeze = (0.07 * p.hit + 0.055 * p.tuck) as f32 * (1. - p.cat.probe);
        let roll = if cat.is_some() {
            0.
        } else {
            p.roll.to_degrees() + 11. * p.dizzy * (p.time * 17.).sin()
        };
        let t = root
            .pre_translate(0., bob + 3. * nap)
            .pre_rotate(roll as f32)
            .pre_scale(1. + squeeze, 1. - squeeze);

        let angle = cat.as_ref().map_or_else(
            || 9. * p.face.cos() as f32 + 4. * run * p.step.sin() as f32 - 18. * nap,
            |g| g.tilt,
        );
        let view = cat.as_ref().map(|g| &g.view);
        let neck = cat
            .as_ref()
            .map_or(t, |g| t.pre_translate(g.neck.x, g.neck.y));
        let mut head = neck
            .pre_translate(0., nap * 2. - 1.2 * run)
            .pre_rotate(angle);
        if let Some(v) = view {
            head = v.orient(head);
        }
        let ears = SIDES.map(|s| {
            let twitch = (3.4 * p.time + s as f64).sin().max(0.).powi(24) as f32;
            let base = view.map_or(head, |v| v.ear(head, s));
            base.pre_scale(s, 1.).pre_rotate_at(
                4. * twitch
                    + 13. * nap
                    + 6. * run * p.step.sin() as f32
                    + 34. * p.cat.arch
                    + (10. + 5. * s) * p.cat.back,
                11.,
                -7.,
            )
        });

        let mut paths = std::mem::take(&mut self.cat_paths);
        let c = &self.colors;
        let draw_head = |dst: &mut PixmapMut<'_>, border: bool| {
            if let Some(v) = view {
                if !border && (self.collar || self.skin.collar.is_some()) {
                    v.collar(dst, neck, &self.skin);
                }
            } else if !border && self.collar {
                oval(dst, t, [88, 189, 164, 255], -1., 9., 11.4, 6.4);
                oval(dst, t, GOLD, 1.6, 14., 2.75, 2.75);
                oval(dst, t, INK, 1.6, 14.7, 0.64, 0.74);
                oval(dst, t, MILK, 0.95, 12.95, 0.68, 0.51);
            }
            if let Some((outer, inner)) = &self.ears {
                for (et, s) in ears.into_iter().zip(SIDES) {
                    outer.paint(dst, et, border, &solid(c.ear), c.key);
                    if !border {
                        let mut lining = c.lining;
                        if let Some(v) = view {
                            lining[3] = v.lining(s);
                        }
                        if lining[3] > 0 {
                            fill(dst, et, inner, &solid(lining));
                        }
                    }
                }
            }
            self.head.paint(dst, head, border, &c.cheek, c.key);
            if !border {
                if let Some(v) = view {
                    if let Some(blaze) = &self.blaze {
                        fill(dst, head, blaze, &solid(c.boot));
                    }
                    v.face(dst, head, p, self);
                } else {
                    self.face(dst, head, p);
                }
            }
        };
        if let Some(g) = &cat {
            if outline {
                g.paint(dst, t, p, self, true, &mut paths);
                draw_head(dst, true);
            }
            g.paint(dst, t, p, self, false, &mut paths);
            draw_head(dst, false);
            g.foreground(dst, t, p, self, &mut paths);
            self.cat_paths = paths;
        } else {
            self.draw_other(dst, p, t, run, outline, draw_head);
        }
        if nap > 0.05 {
            if let Some([rim, dark, light]) = &self.curl {
                let curled = t.pre_scale(nap, nap);
                if outline {
                    fill(dst, curled, rim, &solid(RIM));
                }
                fill(dst, curled, dark, &solid(c.ear));
                fill(dst, curled, light, &solid(c.snout));
            }
        }
        effects(dst, t, p);
    }

    fn draw_other(
        &self,
        dst: &mut PixmapMut<'_>,
        p: &Pose,
        t: Transform,
        run: f32,
        outline: bool,
        draw_head: impl Fn(&mut PixmapMut<'_>, bool),
    ) {
        let nap = p.nap as f32;
        let dx = p.spine.cos() as f32;
        let dy = p.spine.sin() as f32;
        let reach =
            (24. * self.bulk + run * 4.) * (1. - 0.6 * p.tuck as f32 - 0.23 * p.lift as f32);
        let x = -dx * reach * (1. - nap) - 14. * nap;
        let y = -dy * reach * 0.78 * (1. - nap) - 5.;
        let radius = (14.4 + nap * 1.8) * self.bulk;
        // Tail paths, the moving feet and their joints are shared by the outline and colour passes.
        let tail = self.rear_tail(p, x, y);
        let tuck = p.tuck.max(0.84 * p.lift) as f32;
        let fore = SIDES.map(|s| {
            let swing = run * p.step.sin() as f32 * s * 8.5;
            let push = ((if p.paw == s as i32 { p.hit } else { 0. }) + p.grip).min(1.) as f32;
            let u = s * 10.4 * (1. - run) + run * (-dy * s * 11. + dx * 6.);
            let v = 11.4 * (1. - run) + run * (dx * s * 10. + dy * 7. + 3.);
            let px = (u + dx * swing) * (1. - push)
                + (p.face.cos() as f32 * 22. - p.face.sin() as f32 * s * 5.3) * push;
            let py = (v + dy * swing) * (1. - push)
                + (p.face.sin() as f32 * 22. + p.face.cos() as f32 * s * 5.3) * push;
            (
                px * (1. - 0.25 * nap - 0.4 * tuck),
                py * (1. - 0.36 * tuck),
                push,
            )
        });
        let torso = t
            .pre_translate(x * 0.66, y * 0.66)
            .pre_rotate(y.atan2(x).to_degrees());
        let w = radius + (x * x + y * y).sqrt() * 0.31;
        let h = radius + (p.time * 3.).sin() as f32 * 0.53 + nap * 1.7;
        let c = &self.colors;
        for border in [true, false] {
            if border && !outline {
                continue;
            }
            if self.tail == Tail::Puff {
                let r = if border { 9. } else { 7.5 };
                oval(
                    dst,
                    t,
                    if border { RIM } else { c.boot },
                    x - p.tail.cos() as f32 * 12.,
                    y - p.tail.sin() as f32 * 12. - 6.,
                    r,
                    r,
                );
            } else if let Some((path, tip)) = &tail {
                self.tail_stroke(dst, t, path, border);
                if !border {
                    if let Some(end) = tip {
                        stroke(dst, t, end, c.boot, self.weight() * 0.8);
                    }
                }
            }
            let (leg, width) = if border { (RIM, 11.3) } else { (c.ear, 8.1) };
            for s in SIDES {
                let shift = -p.step.sin() as f32 * run * s * 8.;
                let px = x - s * dy * 10. * (1. - 0.46 * tuck) + dx * shift;
                let py = y + s * dx * 9. * (1. - 0.46 * tuck) + dy * shift + 5. - 3. * tuck;
                line(dst, t, leg, width, [x * 0.78, y * 0.78, px, py]);
                self.foot(dst, t.pre_translate(px, py), border, 5.55, s, false);
            }
            if border {
                oval(dst, torso, RIM, 0., 0., w + 1.6, h + 1.6);
            } else {
                oval(dst, torso, c.key, 0., 0., w + 0.425, h + 0.425);
                c.back.draw(dst, torso, 0., 0., w - 0.425, h - 0.425);
                if self.spots {
                    oval(
                        dst,
                        torso,
                        c.boot,
                        w * 0.39,
                        -0.31 * h,
                        0.36 * radius,
                        0.42 * radius,
                    );
                    oval(
                        dst,
                        torso,
                        c.boot,
                        w * 0.63,
                        0.32 * h,
                        0.18 * radius,
                        0.15 * radius,
                    );
                }
                fill(
                    dst,
                    torso.pre_scale(w / 22., h / 15.),
                    &self.shine,
                    &solid(SHINE),
                );
            }
            for (s, (u, v, push)) in SIDES.into_iter().zip(fore) {
                line(dst, t, leg, width, [s * 5., 4., u, v]);
                self.foot(
                    dst,
                    t.pre_translate(u, v),
                    border,
                    5.05 + push * 1.65,
                    s,
                    push > 0.44,
                );
                if !border && push > 0.1 && p.grip < 0.3 {
                    spark(
                        dst,
                        t,
                        u + p.face.cos() as f32 * 9.,
                        v + p.face.sin() as f32 * 9.,
                        push * 3.5,
                    );
                }
            }
            draw_head(dst, border);
        }
    }

    fn foot(
        &self,
        dst: &mut PixmapMut<'_>,
        t: Transform,
        border: bool,
        r: f32,
        s: f32,
        lifted: bool,
    ) {
        let c = &self.colors;
        if border {
            oval(dst, t, RIM, 0., 0., r + 1.5, r + 1.5);
            return;
        }
        let fur = if self.socks || self.blaze.is_some() {
            c.boot
        } else {
            c.fur
        };
        oval(dst, t, c.key, 0., 0., r + 0.425, r + 0.425);
        oval(dst, t, fur, 0., 0., r - 0.425, r - 0.425);
        if lifted {
            oval(dst, t, c.pad, 0., 1., 2.95, 2.35);
            for i in [-1.0f32, 0.0, 1.0] {
                oval(dst, t, c.pad, i * 2.68, -2.6 + i.abs() * 0.65, 1., 1.08);
            }
        } else {
            line(
                dst,
                t,
                c.crease,
                0.82,
                [s * 1.6, r - 1.8, s * 1.75, r - 0.68],
            );
            line(
                dst,
                t,
                c.crease,
                0.82,
                [-s * 0.72, r - 1.42, -s * 0.88, r - 0.5],
            );
        }
    }

    fn face(&self, dst: &mut PixmapMut<'_>, t: Transform, p: &Pose) {
        let c = &self.colors;
        if let Some(blaze) = &self.blaze {
            fill(dst, t, blaze, &solid(c.boot));
        }
        if self.spots {
            oval(dst, t, c.boot, -8., -4., 7., 6.);
            oval(dst, t, c.boot, 3., -9., 2.6, 2.2);
        }
        fill(dst, t, &self.glint, &solid(SHINE));
        let (look_y, look_x) = p.face.sin_cos();
        let t = t.pre_translate(look_x as f32 * 1.25, look_y as f32 * 0.9);
        for s in SIDES {
            let u = s * 7.25;
            let v = 0.6;
            if p.dizzy > 0.4 {
                line(dst, t, c.smile, 0.83, [u - 2.9, v - 2.9, u + 2.9, v + 2.9]);
                line(dst, t, c.smile, 0.83, [u + 2.9, v - 2.9, u - 2.9, v + 2.9]);
            } else if p.blink > 0.82 {
                fill(dst, t.pre_translate(u, v), &self.eyelid, &solid(c.smile));
            } else {
                let open = (1. - p.blink) as f32;
                oval(dst, t, INK, u, v, 5.35, 6.08 * open);
                c.iris.draw(dst, t, u, v, 4.72, 5.47 * open);
                let k = u + 0.87 * look_x as f32;
                oval(
                    dst,
                    t,
                    INK,
                    k,
                    v + look_y as f32 * 0.59 * open,
                    2.82,
                    4.58 * open,
                );
                oval(dst, t, MILK, k - 1.01, v - 1.98 * open, 1.29, 1.36 * open);
                oval(dst, t, MILK, k + 1.12, v + 1.66 * open, 0.56, 0.56 * open);
            }
            oval(
                dst,
                t,
                if self.blaze.is_some() {
                    c.boot
                } else {
                    c.snout
                },
                1.45 * s,
                6.3,
                2.42,
                2.13,
            );
            line(dst, t, c.whisker, 0.67, [s * 12.4, 5., s * 20.3, 4.35]);
            line(dst, t, c.whisker, 0.67, [s * 12., 6.75, s * 19.1, 8.7]);
            fill(dst, t.pre_scale(s, 1.), &self.mouth, &solid(c.smile));
        }
        oval(dst, t, c.pad, 0., 5.37, 1.58, 1.08);
    }

    fn weight(&self) -> f32 {
        if self.tail == Tail::Brush {
            12.
        } else {
            6.7
        }
    }

    fn tail_stroke(&self, dst: &mut PixmapMut<'_>, t: Transform, path: &Path, border: bool) {
        let weight = self.weight();
        if border {
            stroke(dst, t, path, RIM, weight + 3.1);
        } else {
            stroke(dst, t, path, self.colors.ear, weight);
            stroke(dst, t, path, self.colors.snout, weight * 0.69);
        }
    }

    fn rear_tail(&self, p: &Pose, x: f32, y: f32) -> Option<(Path, Option<Path>)> {
        if matches!(self.tail, Tail::None | Tail::Puff) {
            return None;
        }
        let len = self.length * (1. - p.tuck as f32 * 0.58) * (1. - p.nap as f32);
        // The sleeping front curl replaces the rear cubic before it degenerates.
        if len < 0.10 {
            return None;
        }
        let dx = -p.tail.cos() as f32;
        let dy = -p.tail.sin() as f32;
        let swing = 11. * (p.time * 3.5).sin() as f32
            + 4. * p.step.sin() as f32 * p.run as f32
            + 9. * p.lean as f32;
        let bend = -21. * dx + 10. * dy + swing;
        let a = x + dx * 21. * len;
        let b = y + dy * 19. * len;
        let c = x + (dx * 36. - dy * bend) * len;
        let d = y + (dy * 31. + dx * bend) * len;
        let u = x + (dx * 18. - dy * bend * 1.24) * len;
        let v = y + (dy * 18. + dx * bend * 1.24) * len;
        let path = spline([x, y], &[[a, b, c, d, u, v]], false);
        // Draw just the last 40% of the same cubic for the contrasting tip.
        let tip = (self.tail == Tail::Brush || self.socks).then(|| {
            spline(
                [
                    0.064 * x + 0.288 * a + 0.432 * c + 0.216 * u,
                    0.064 * y + 0.288 * b + 0.432 * d + 0.216 * v,
                ],
                &[[
                    0.16 * a + 0.48 * c + 0.36 * u,
                    0.16 * b + 0.48 * d + 0.36 * v,
                    0.4 * c + 0.6 * u,
                    0.4 * d + 0.6 * v,
                    u,
                    v,
                ]],
                false,
            )
        });
        Some((path, tip))
    }
}

fn spark(dst: &mut PixmapMut<'_>, t: Transform, x: f32, y: f32, r: f32) {
    static STAR: std::sync::OnceLock<Path> = std::sync::OnceLock::new();
    let star = STAR.get_or_init(|| {
        let mut star = PathBuilder::new();
        star.move_to(1., 0.);
        for i in 1..8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_4;
            let r = if i % 2 == 0 { 1. } else { 0.4 };
            star.line_to(r * a.cos(), r * a.sin());
        }
        star.close();
        star.finish().unwrap()
    });
    fill(
        dst,
        t.pre_translate(x, y).pre_scale(r, r),
        star,
        &solid(GOLD),
    );
}

pub(crate) fn effects(dst: &mut PixmapMut<'_>, t: Transform, p: &Pose) {
    if p.dizzy > 0.02 {
        for i in 0..3 {
            let a = p.time * 5. + i as f64 * 2.094;
            spark(
                dst,
                t,
                a.cos() as f32 * 17.,
                -24. + a.sin() as f32 * 3.,
                p.dizzy as f32 * 3.4,
            );
        }
    }
    if p.nap > 0.65 {
        for offset in [0., 0.5] {
            let a = (p.time * 0.48 + offset).fract() as f32;
            let r = (a * std::f32::consts::PI).sin() * 3.5 * p.nap as f32;
            if r < 0.55 {
                continue;
            }
            let z = t.pre_translate(16. + a * 10., -13. - a * 19.);
            for (ink, width) in [(RIM, 3.75), (INK, 1.35)] {
                line(dst, z, ink, width, [-r, -r, r, -r]);
                line(dst, z, ink, width, [r, -r, -r, r]);
                line(dst, z, ink, width, [-r, r, r, r]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Pixmap;

    #[test]
    fn coats_share_the_cat_rig_and_running_never_rotates_the_sprite() {
        let mut pet: Pet = serde_json::from_str(include_str!("../../pets/cat.pet.json")).unwrap();
        for mark in ["solid", "spots", "socks", "blaze"] {
            pet.mark = mark.into();
            let mut art = Art::new(&pet);
            assert!(art.is_cat());
            let mut p = Pose {
                run: 1.,
                speed: 336.,
                scale: 1.,
                ..Pose::default()
            };
            let mut a = Pixmap::new(160, 120).unwrap();
            art.draw(&mut a.as_mut(), &p, 95., 60., true);
            p.roll = 2.35;
            let mut b = Pixmap::new(160, 120).unwrap();
            art.draw(&mut b.as_mut(), &p, 95., 60., true);
            assert!(a.data() == b.data());
        }
        pet.ears = "long".into();
        assert!(!Art::new(&pet).is_cat());
    }

    #[test]
    fn cat_key_poses_keep_the_head_near_the_anchor() {
        let pet: Pet = serde_json::from_str(include_str!("../../pets/cat.pet.json")).unwrap();
        let mut art = Art::new(&pet);
        let mut sheet = Pixmap::new(1080, 960).unwrap();
        sheet.fill(Color::from_rgba8(212, 223, 229, 255));
        for i in 0..12 {
            let mut p = Pose {
                scale: 3.,
                paw: 1,
                ..Pose::default()
            };
            match i {
                0 => {}
                1 => {
                    p.hit = 1.;
                    p.cat.probe = 1.;
                    p.cat.back = 1.;
                }
                2 => {
                    p.cat.arch = 1.;
                    p.cat.jaw = 1.;
                }
                3 => {
                    p.cat.lick = 1.;
                    p.cat.tongue = 1.;
                }
                4 => p.wash = 1.,
                5 => p.stretch = 1.,
                6 => p.nap = 1.,
                7 => {
                    p.cat.turn = 1.;
                    p.cat.coil = 1.;
                }
                8 => {
                    p.cat.ball = 1.;
                    p.cat.ball_x = 18.;
                    p.cat.bat = 1.;
                }
                _ => {
                    p.run = 1.;
                    p.speed = if i == 9 { 125. } else { 320. };
                    p.step = if i == 10 {
                        std::f64::consts::FRAC_PI_2
                    } else {
                        3. * std::f64::consts::FRAC_PI_2
                    };
                }
            }
            let x = (i % 3 * 360 + 248) as f32;
            let y = (i / 3 * 240 + if i == 2 { 154 } else { 128 }) as f32;
            art.draw(&mut sheet.as_mut(), &p, x, y, true);
            let center = x as u32;
            assert!(
                (center - 32..center + 32).any(|u| sheet.pixel(u, y as u32).unwrap().red() < 120)
            );
        }
        if let Some(path) = std::env::var_os("MOUSEFEAT_CAT_FLAT_SHEET") {
            let mut png = png::Encoder::new(
                std::fs::File::create(path).unwrap(),
                sheet.width(),
                sheet.height(),
            );
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            png.write_header()
                .unwrap()
                .write_image_data(sheet.data())
                .unwrap();
        }
    }

    #[test]
    fn render_clipped_jumps_and_nearly_asleep_short_tails() {
        let mut pet: Pet = serde_json::from_str(include_str!("../../pets/cat.pet.json")).unwrap();
        pet.tail_length = 0.6;
        let mut surface = Pixmap::new(96, 96).unwrap();
        for (ears, mark) in [
            ("point", "solid"),
            ("long", "spots"),
            ("round", "socks"),
            ("none", "solid"),
            ("fold", "blaze"),
        ] {
            pet.ears = ears.into();
            pet.mark = mark.into();
            for tail in ["curve", "brush", "puff", "none"] {
                pet.tail = tail.into();
                let mut art = Art::new(&pet);
                for nap in [0., 0.9971677, 0.998727366, 1.] {
                    surface.fill(Color::TRANSPARENT);
                    let jumping = nap == 0.;
                    let p = Pose {
                        nap,
                        blink: nap,
                        lift: if jumping { 1. } else { 0. },
                        lean: 0.5,
                        scale: if jumping { 2.75 } else { 1.25 },
                        ..Pose::default()
                    };
                    if !jumping {
                        assert!(art.rear_tail(&p, 0., 0.).is_none());
                    }
                    art.draw(&mut surface.as_mut(), &p, 38.5, 47.5, !jumping);
                    assert_eq!(surface.pixel(38, 47).unwrap().alpha(), 255);
                    assert!(surface
                        .data()
                        .chunks_exact(4)
                        .all(|px| px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]));
                }
            }
        }
    }
}
