//! Offline previews of the production renderer, using only synthetic pointer traces.
use super::*;
use crate::art::raster::{line, oval};
use std::f64::consts::TAU;
use tiny_skia::{Color, Pixmap, PixmapPaint};

const W: u32 = 720;
const H: u32 = 400;
const DT: f64 = 0.015; // two engine updates for each 3-centisecond GIF frame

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

fn input(mode: Mode, frame: f64, period: f64) -> Input {
    let (x, y) = if mode == Mode::Pet {
        // One fast flick, one movement while pinned, and a gentle return.
        // Only the cursor is scripted. Every body position comes from Scene.
        let (mut x, mut y) = (266., 176.);
        for (start, end, tx, ty, bend) in [
            (13., 17., 600., 138., -21.),
            (59., 70., 106., 230., 59.),
            (116., 137., 266., 176., 38.),
        ] {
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
        let (mut x, mut y) = (228., 179.);
        // Each dash ends with a dwell long enough for the real chase logic
        // to trigger and finish its pounce. No artificial paw events.
        for (start, end, tx, ty, bend) in [
            (12., 40., 552., 184., -31.),
            (62., 94., 164., 188., 35.),
            (115., 137., 467., 166., -26.),
            (153., 172., 228., 179., 31.),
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

fn replay(dir: &Path, mode: Mode, frames: i32, model: bool) {
    std::fs::create_dir_all(dir).unwrap();
    let mut scene = Scene {
        skin: Appearance::from_pet(CAT, "墨团").unwrap(),
        play: Interaction::default(),
        motion: Motion::new(),
        opt: Options {
            size: if mode == Mode::Fish { 112 } else { 104 },
            ..Options::default()
        },
        guard: Guard {
            prev: None,
            alpha: 1.,
        },
    };
    if model {
        scene.skin = Appearance::Model(Box::default());
        scene.opt.cat_3d = true;
    }
    let mut ctl = Controls::default();
    ctl.switch(mode);
    let chase = mode == Mode::Pet;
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
        2 * frames
    } else if mode == Mode::Fish {
        140
    } else {
        160
    };
    let mut first = Pose::default();
    let mut pinned_at = None;
    for i in -warmup..2 * frames {
        let frame = i.rem_euclid(frames * 2) as f64 / 2.;
        let f = input(mode, frame, frames as f64);
        if chase {
            ctl.parked = (50. ..89.).contains(&frame);
            scene.control(&mut ctl, true);
        }
        let p = scene.pose(f, DT);
        let (x, y) = (
            p.x.round() as i32 - side as i32 / 2,
            p.y.round() as i32 - side as i32 / 2,
        );
        let (u, v) = (f.x - 88, f.y - 88);
        let alpha = scene.draw(&mut body.as_mut(), f, &p, DT, x, y);
        let tip = if chase {
            0
        } else {
            scene.draw_pointer(&mut target.as_mut(), f, &p, DT, u, v)
        };
        if i < 0 || i % 2 != 0 {
            continue;
        }
        if p.hit > 0.8 {
            hits += 1;
        }
        let mut out = bg.clone();
        overlay(&mut out, &body, x, y, alpha);
        if chase {
            cue(&mut out, f, &p, ctl.parked);
            let distance = (p.x - f.x as f64).hypot(p.y - f.y as f64);
            if ctl.parked {
                assert_eq!(*pinned_at.get_or_insert((p.x, p.y)), (p.x, p.y));
            }
            match i / 2 {
                0 => first = p,
                17 | 89 => assert!(distance > 230., "expected a lead at {frame}: {distance}"),
                41 | 113 => assert!(distance < 100., "missed catch at {frame}: {distance}"),
                90 => {
                    let (a, b) = pinned_at.unwrap();
                    assert!((p.x - a).hypot(p.y - b) < 6., "instant jump after unpin");
                }
                n if n == frames - 1 => {
                    assert!((first.x - p.x).hypot(first.y - p.y) < 2., "loop seam")
                }
                _ => (),
            }
        } else {
            overlay(&mut out, &target, u, v, tip);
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
    replay(&base.join("chase"), Mode::Pet, 157, false);
    replay(&base.join("chase-3d"), Mode::Pet, 157, true);
    replay(&base.join("laser"), Mode::Laser, 180, false);
    replay(&base.join("fish"), Mode::Fish, 120, false);
}
