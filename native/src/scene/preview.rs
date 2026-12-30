//! Offline previews of the production renderer, using only synthetic pointer traces.
use super::*;
use crate::art::raster::{line, oval};
use crate::control::ChaseClicks;
use std::f64::consts::TAU;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Transform};

const W: u32 = 720;
const H: u32 = 400;
// Match the delays in BuildPreviews.ps1. Sample the controller twice per GIF frame.
const CHASE_FRAMES: i32 = 500;
const PIN: i32 = 145;
const RESUME: i32 = 215;
// The pointer is stationary for both sequences of completed clicks.
const TAPS: [&[i32]; 2] = [&[30, 37], &[190, 196, 202, 208]];

#[derive(PartialEq, Eq)]
enum View {
    Standard,
    Solid,
    Portal,
}

fn background(mode: Mode) -> Pixmap {
    let mut out = Pixmap::new(W, H).unwrap();
    let mut s = out.as_mut();
    let tr = Transform::identity();
    if mode == Mode::Fish {
        s.fill(Color::from_rgba8(22, 61, 78, 255));
        for (x, y, r) in [
            (37., 49., 10.),
            (54., 28., 4.),
            (73., 53., 2.),
            (674., 346., 13.),
            (692., 318., 5.),
            (643., 323., 4.),
            (609., 361., 2.),
            (97., 353., 4.),
            (634., 35., 5.),
        ] {
            oval(&mut s, tr, [97, 186, 197, 130], x, y, r, r);
            oval(&mut s, tr, [22, 61, 78, 255], x, y, r - 1.4, r - 1.4);
            oval(
                &mut s,
                tr,
                [149, 230, 226, 180],
                x - r * 0.41,
                y - r * 0.44,
                r * 0.19,
                r * 0.16,
            );
        }
    } else {
        s.fill(Color::from_rgba8(220, 242, 231, 255));
        for row in 0..13 {
            for col in 0..24 {
                oval(
                    &mut s,
                    tr,
                    [173, 214, 194, 159],
                    15. + col as f32 * 30.,
                    16. + row as f32 * 30.,
                    1.05,
                    1.05,
                );
            }
        }
        for (x, y, r, gold) in [
            (63., 56., 11., true),
            (84., 40., 5., false),
            (657., 343., 9., false),
            (638., 356., 4., true),
        ] {
            let c = if gold {
                [247, 180, 57, 255]
            } else {
                [79, 157, 134, 255]
            };
            line(&mut s, tr, c, 3., [x - r, y, x + r, y]);
            line(&mut s, tr, c, 3., [x, y - r, x, y + r]);
            oval(&mut s, tr, c, x, y, r * 0.4, r * 0.4);
        }
    }
    out
}

fn input(mode: Mode, frame: f64, period: f64, portal: bool) -> Input {
    let (x, y) = if mode == Mode::Pet {
        // Only the pointer is scripted. Scene produces all of the cat's poses.
        let (mut x, mut y, segments) = if portal {
            // Sprint to the right, open the gate on the return, then follow
            // the last two arcs normally with no further clicks.
            (
                118.,
                224.,
                [
                    (19., 29., 620., 176., 79.),
                    (89., 112., 591., 143., -34.),
                    (178., 189., 96., 223., -79.),
                    (281., 317., 506., 119., 99.4),
                    (355., 382., 118., 224., 76.),
                ],
            )
        } else {
            // Redirect mid-run, hold for braking and pin, then reverse.
            (
                128.,
                226.,
                [
                    (20., 32., 600., 239., 76.),
                    (46., 60., 504., 85., -9.),
                    (160., 185., 126., 182., 51.),
                    (312., 330., 608., 152., -99.),
                    (368., 389., 128., 226., 91.),
                ],
            )
        };
        for (start, end, tx, ty, bend) in segments {
            let u = ((frame - start) / (end - start)).clamp(0., 1.);
            let a = u * u * (3. - 2. * u);
            x += (tx - x) * a;
            y += (ty - y) * a + bend * (a * std::f64::consts::PI).sin();
        }
        (x, y)
    } else if mode == Mode::Fish {
        let u = frame * TAU / period;
        (364. + 211. * u.sin(), 185. + 59. * (2. * u).sin())
    } else {
        let (mut x, mut y) = (131., 208.);
        // Wide arcs leave room for a full stride, braking and a spontaneous
        // pounce before the dot starts moving again. No artificial paw events.
        for (start, end, tx, ty, bend) in [
            (12., 30., 603., 193., 76.),
            (82., 102., 123., 171., -90.),
            (152., 172., 591., 190., 78.),
            (222., 241., 131., 208., -87.),
        ] {
            let u = ((frame - start) / (end - start)).clamp(0., 1.);
            let a = u * u * (3. - 2. * u);
            x += (tx - x) * a;
            y += (ty - y) * a + bend * (a * std::f64::consts::PI).sin();
        }
        (x, y)
    };
    Input {
        x: x.round() as i32,
        y: y.round() as i32 + 19,
        dpi: 1.75,
        bounds: Bounds {
            left: 0.,
            right: W as f64,
            top: 0.,
            bottom: H as f64,
        },
        ..Default::default()
    }
}

fn overlay(out: &mut Pixmap, img: &Pixmap, x: i32, y: i32, alpha: u8) {
    let paint = PixmapPaint {
        opacity: alpha as f32 / 255.,
        ..Default::default()
    };
    out.draw_pixmap(x, y, img.as_ref(), &paint, Transform::identity(), None);
}

// Synthetic cursor and pin indicators for the offline replay only. No screen
// capture, real mouse position or system cursor image is used.
fn cue(out: &mut Pixmap, f: Input, p: &Pose, pinned: bool) {
    let mut dst = out.as_mut();
    let id = Transform::identity();
    if pinned {
        let (x, y) = (p.x as f32, p.y as f32 - 74.);
        oval(&mut dst, id, [255, 255, 251, 252], x, y, 18., 18.);
        oval(&mut dst, id, [18, 102, 89, 255], x, y, 15., 15.);
        for a in [x - 4., x + 4.] {
            line(
                &mut dst,
                id,
                [255, 255, 251, 255],
                4.5,
                [a, y - 5., a, y + 5.],
            );
        }
    }
    let mut path = PathBuilder::new();
    path.move_to(0., 0.);
    for (a, b) in [
        (4., 28.),
        (10., 21.),
        (16., 33.),
        (22., 30.),
        (16., 18.),
        (26., 17.),
    ] {
        path.line_to(a, b);
    }
    path.close();
    let cursor = path.finish().unwrap();
    let t = Transform::from_translate(f.x as f32, f.y as f32);
    let mut paint = Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    let stroke = tiny_skia::Stroke {
        width: 4.,
        line_join: tiny_skia::LineJoin::Round,
        ..Default::default()
    };
    dst.stroke_path(&cursor, &paint, &stroke, t, None);
    paint.set_color_rgba8(24, 46, 51, 255);
    dst.fill_path(&cursor, &paint, FillRule::Winding, t, None);
}

// Mark only the synthetic clicks. Trails, gate and cat are drawn by Scene.
fn tap_cue(out: &mut Pixmap, f: Input, frame: i32) {
    for taps in TAPS {
        let count = taps.partition_point(|&n| n <= frame);
        if count == 0 {
            continue;
        }
        let age = frame - taps[count - 1];
        if age >= 43 {
            continue;
        }
        let mut dst = out.as_mut();
        let tr = Transform::from_translate(f.x as f32, f.y as f32);
        let a = (255 * (43 - age).min(12) / 12) as u8;
        let r = (taps.len() - 1) as f32 * 7.;
        line(&mut dst, tr, [19, 78, 70, a], 23., [-r, 55., r, 55.]);
        for n in 0..taps.len() {
            let color = if n < count {
                [255, 210, 99, a]
            } else {
                [98, 151, 140, a]
            };
            oval(&mut dst, tr, color, n as f32 * 14. - r, 55., 4.5, 4.5);
        }
        if age < 12 {
            let mut paint = Paint::default();
            paint.set_color_rgba8(9, 126, 113, (230 - 18 * age) as u8);
            let ring = PathBuilder::from_circle(0., 0., 9. + 2.3 * age as f32).unwrap();
            let stroke = tiny_skia::Stroke {
                width: 3.,
                ..Default::default()
            };
            dst.stroke_path(&ring, &paint, &stroke, tr, None);
        }
    }
}

fn replay(dir: &Path, mode: Mode, frames: i32, view: View) {
    std::fs::create_dir_all(dir).unwrap();
    let mut scene = Scene::new(
        Options {
            size: if mode == Mode::Fish { 112 } else { 104 },
            // Deterministic promotional reel, irrespective of a random draw.
            arrival_pounce_weight: if mode == Mode::Laser { 4 } else { 0 },
            arrival_spin_weight: 0,
            arrival_probe_weight: 0,
            ..Options::default()
        },
        Appearance::from_pet(CAT, "墨团").unwrap(),
    );
    let portal = view == View::Portal;
    if portal {
        scene.opt.chase_play = true;
        scene.opt.cat_rig = include_str!("../../../examples/ink-cat.rig.json").into();
    }
    if view != View::Standard {
        scene.skin = Appearance::model(&scene.opt.cat_rig);
        scene.opt.cat_3d = true;
    }
    let mut ctl = Controls::default();
    ctl.switch(mode);
    let chase = mode == Mode::Pet;
    let dt = if chase { 0.010 } else { 0.015 };
    if chase {
        ctl.pointer = "none".into();
    }
    scene.control(&mut ctl, true);
    assert_eq!(scene.has_pointer(), !chase);
    let bg = background(mode);
    let side = scene.extent(1.75 * scene.opt.size as f32 / 100.) as u32;
    let mut body = Pixmap::new(side, side).unwrap();
    let mut target = Pixmap::new(176, 176).unwrap();
    let mut hits = 0;
    let mut end_marks = 0;
    let warmup = if chase {
        // Prime a full trajectory before recording so inertia, tail and
        // breathing are already present at the seam of each loop.
        2 * frames + 340
    } else if mode == Mode::Fish {
        140
    } else {
        2 * frames
    };
    let mut first = Pose::default();
    let mut pinned_at = None;
    let mut before_turn = Pose::default();
    let mut clicks = ChaseClicks::default();
    let mut peak_boost = 0_f64;
    for i in -warmup..2 * frames {
        let tick = i.rem_euclid(frames * 2);
        let frame = tick as f64 / 2.;
        let f = input(mode, frame, frames as f64, portal);
        if chase {
            ctl.parked = !portal && (PIN as f64..RESUME as f64).contains(&frame);
            if portal && tick % 2 == 0 {
                for taps in TAPS {
                    if let Some(index) = taps.iter().position(|&n| n == tick / 2) {
                        let rules = scene.chase_rules().expect("tap outside a chase");
                        let ms = (i + warmup) as u32 * 10;
                        ctl.chase_event = clicks.click(ms, f.x, f.y, rules);
                        let expected = match index + 1 {
                            2 => ChaseEvent::Boost,
                            4 => ChaseEvent::Portal,
                            _ => ChaseEvent::None,
                        };
                        assert_eq!(ctl.chase_event, expected, "tap at frame {frame}");
                    }
                }
            }
            scene.control(&mut ctl, true);
        }
        let p = scene.pose(f, dt);
        let (x, y) = (
            p.x.round() as i32 - side as i32 / 2,
            p.y.round() as i32 - side as i32 / 2,
        );
        let (u, v) = (f.x - 88, f.y - 88);
        let alpha = scene.draw(&mut body.as_mut(), f, &p, dt, x, y);
        let tip = if chase {
            0
        } else {
            scene.draw_pointer(&mut target.as_mut(), f, &p, dt, u, v)
        };
        if i < 0 || i % 2 != 0 {
            continue;
        }
        if p.hit > 0.8 {
            hits += 1;
        }
        let mut out = bg.clone();
        overlay(&mut out, &body, x, y, alpha);
        if portal {
            tap_cue(&mut out, f, i / 2);
        }
        if chase {
            cue(&mut out, f, &p, ctl.parked);
        } else {
            overlay(&mut out, &target, u, v, tip);
        }
        if portal {
            let distance = (p.x - f.x as f64).hypot(p.y - f.y as f64);
            match i / 2 {
                0 => first = p,
                38..=85 if p.boost > 0.75 => peak_boost = peak_boost.max(p.speed),
                155 => {
                    assert!(peak_boost > 340., "sprint speed {peak_boost}");
                    assert_eq!((p.gate, p.boost), (0., 0.));
                }
                207 => {
                    assert!(
                        p.boost > 0.5 && distance > 180.,
                        "insufficient lead {distance}"
                    );
                    before_turn = p;
                }
                220 => assert!(p.gate > 0. && p.portal > 0.96, "visible during transfer"),
                255 => {
                    assert_eq!((p.gate, p.boost, p.portal), (0., 0., 0.));
                    assert!((60. ..108.).contains(&distance), "exit distance {distance}");
                    assert!((before_turn.x - p.x).hypot(before_turn.y - p.y) > 85.);
                }
                350 => {
                    assert_eq!((p.gate, p.boost), (0., 0.));
                    assert!(p.x > 350. && distance < 105., "missed ordinary follow");
                }
                n if n == frames - 1 => {
                    assert!(p.speed < 10. && (first.x - p.x).hypot(first.y - p.y) < 3.);
                }
                _ => (),
            }
        } else if chase {
            let distance = (p.x - f.x as f64).hypot(p.y - f.y as f64);
            if ctl.parked {
                assert_eq!(*pinned_at.get_or_insert((p.x, p.y)), (p.x, p.y));
            }
            match i / 2 {
                0 => first = p,
                32 | RESUME => assert!(distance > 230., "expected a lead at {frame}: {distance}"),
                46 => {
                    assert!(p.run > 0.5, "expected a mid-run turn");
                    before_turn = p;
                }
                143 | 308 => {
                    assert!(distance < 100., "missed catch at {frame}: {distance}");
                    assert!(p.speed < 15., "no braking at {frame}: {}", p.speed);
                    if i / 2 == 143 {
                        assert!(before_turn.y - p.y > 50., "missed the upward turn");
                    }
                }
                n if n == RESUME + 1 => {
                    let (a, b) = pinned_at.unwrap();
                    assert!((p.x - a).hypot(p.y - b) < 6., "instant jump after unpin");
                }
                n if n == frames - 1 => {
                    assert!((first.x - p.x).hypot(first.y - p.y) < 2., "loop seam")
                }
                _ => (),
            }
        }
        let border = (0..H).any(|j| {
            [0, W - 1]
                .iter()
                .any(|&c| out.pixel(c, j) != bg.pixel(c, j))
        }) || (0..W).any(|j| {
            [0, H - 1]
                .iter()
                .any(|&r| out.pixel(j, r) != bg.pixel(j, r))
        });
        if border {
            end_marks += 1;
            println!("{mode:?} touches edge at {}", i / 2);
        }
        let file = File::create(dir.join(format!("{:03}.png", i / 2))).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W, H);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        enc.write_header()
            .unwrap()
            .write_image_data(out.data())
            .unwrap();
    }
    println!("{mode:?}: {frames} frames, {hits} pounce frames, {end_marks} touching viewport.");
    assert_eq!(end_marks, 0, "A preview touches the edge");
    if mode == Mode::Laser {
        assert!(hits > 0);
    }
}

#[test]
#[ignore = "run tools/BuildPreviews.ps1 to render the GIFs"]
fn make_previews() {
    let Some(path) = std::env::var_os("MOUSEFEAT_PREVIEW_DIR") else {
        return;
    };
    let base = PathBuf::from(path);
    replay(&base.join("portal"), Mode::Pet, CHASE_FRAMES, View::Portal);
    if std::env::var_os("MOUSEFEAT_PREVIEW_PORTAL_ONLY").is_none() {
        replay(&base.join("chase"), Mode::Pet, CHASE_FRAMES, View::Standard);
        replay(&base.join("chase-3d"), Mode::Pet, CHASE_FRAMES, View::Solid);
        replay(&base.join("laser"), Mode::Laser, 280, View::Standard);
        replay(&base.join("fish"), Mode::Fish, 120, View::Standard);
    }
}
