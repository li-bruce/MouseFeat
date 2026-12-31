//! Offline film for #hide. Run from the repo root, see web/README.md.
//! Use the real 3D rig. The web prop owns its silhouette, so a desktop
//! rectangle, opacity ramp or transparent cutout is never needed.
#![allow(dead_code)]
#[path = "../../native/src"]
mod shared {
    pub mod art;
    pub mod volume;
}
use shared::{art, volume};
#[path = "peek/folder.rs"]
mod folder;
#[path = "../../native/src/leisure.rs"]
mod leisure;
#[path = "../../native/src/model.rs"]
mod model;
#[path = "../../native/src/motion.rs"]
mod motion;
#[path = "../../native/src/rig.rs"]
mod rig;
#[path = "../../native/src/surface.rs"]
mod surface;

use std::{
    f64::consts::{FRAC_PI_2, PI, TAU},
    io::Write,
    process::{Command, Stdio},
};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Transform};

const FPS: usize = 60;
const FRAMES: usize = 10 * FPS;
const SS: f32 = 3.;
const W: u32 = 780 * 3;
const H: u32 = 470 * 3;

fn ease(x: f64) -> f64 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn pulse(t: f64, c: f64, r: f64) -> f64 {
    ease(1. - ((t - c) / r).abs())
}

// Turn the head before the shoulders. Keep the cat clear of the folder at
// both depth crossings, even with the lag of the last few tail joints.
fn tuck(t: f64) -> f64 {
    1. - ease(t / 1.16) + ease((t - 9.) / 0.84)
}
fn orbit(t: f64) -> (f64, f64, f64) {
    let angle = -FRAC_PI_2 + 0.88 * ease((t - 0.18) / 1.18) - 0.18 * pulse(t, 3.14, 0.47)
        + (TAU - 0.88) * ease((t - 3.15) / 6.73);
    // Cross the loop seam deep behind the folder, out of sight.
    let tucked = tuck(t);
    let peeking = ease((t - 0.24) / 1.10) * (1. - ease((t - 3.2) / 1.18));
    (
        390. + 222. * angle.cos() + 32. * tucked,
        276. + 59. * angle.sin() + 22. * tucked - 19. * peeking,
        angle,
    )
}
fn heading(t: f64) -> f64 {
    let a = orbit(t).2;
    let q = (0.54 * a.cos()).atan2(-a.sin());
    if a > PI / 2. {
        q + TAU
    } else {
        q
    }
}
fn pose(t: f64, step: &mut f64) -> (model::Pose, bool) {
    let (x, y, a) = orbit(t);
    let (px, py, _) = orbit(t - 1. / FPS as f64);
    let depth = 0.5 + 0.5 * a.sin();
    let size = 2.79 + 0.51 * depth - 0.27 * tuck(t);
    let speed = (x - px).hypot(y - py) * FPS as f64 / size;
    *step += TAU * motion::cadence(speed) / FPS as f64;
    let glance = ease((t - 0.45) / 0.94) * (1. - ease((t - 3.15) / 0.84));
    let mut p = model::Pose {
        state: if speed > 6. { "walk" } else { "idle" },
        scale: size as f32 * SS,
        x,
        y,
        time: t,
        speed,
        step: *step,
        run: motion::gait_weight(speed),
        pass_age: 1.,
        face: heading(t + 0.11) + 0.88 * glance,
        spine: heading(t) + 0.27 * glance,
        tail: heading(t - 0.13) + 0.08 * glance,
        squash: 0.36 * glance + 0.17 * pulse(t, 3.16, 0.42),
        blink: pulse(t, 2.56, 0.145).max(pulse(t, 7.31, 0.13)),
        ..Default::default()
    }
    .heitan();
    p.cat.head_tilt = (0.30 * pulse(t, 1.77, 0.74) - 0.16 * pulse(t, 2.94, 0.45)) as f32;
    p.cat.ear = (0.48 * pulse(t, 2.02, 0.18) - 0.17 * pulse(t, 2.23, 0.16)) as f32;
    p.cat.tail_sweep = (0.36 * (4.4 * t).sin() * (0.5 + glance)) as f32;
    p.attention.eyes = (
        (-0.35 * glance + 0.51 * pulse(t, 2.93, 0.32)) as f32,
        (-0.20 * glance) as f32,
    );
    (p, a.sin() >= 0.)
}

fn oval(im: &mut Pixmap, x: f32, y: f32, rx: f32, ry: f32, c: Color) {
    let mut paint = Paint::default();
    paint.set_color(c);
    let path =
        PathBuilder::from_oval(Rect::from_xywh(x - rx, y - ry, 2. * rx, 2. * ry).unwrap()).unwrap();
    im.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::from_scale(SS, SS),
        None,
    );
}
fn shadow(im: &mut Pixmap, x: f32, y: f32, w: f32, h: f32) {
    for i in 1..=20 {
        let k = i as f32 / 20.;
        oval(
            im,
            x,
            y,
            w * k.sqrt(),
            h * k,
            Color::from_rgba8(55, 32, 83, 3),
        );
    }
}
fn backdrop() -> Pixmap {
    let mut bg = Pixmap::new(W, H).unwrap();
    bg.fill(Color::from_rgba8(242, 238, 255, 255));
    for y in (10..470).step_by(22) {
        for x in (10..780).step_by(22) {
            oval(
                &mut bg,
                x as f32,
                y as f32,
                1.05,
                1.05,
                Color::from_rgba8(160, 132, 214, 75),
            );
        }
    }
    shadow(&mut bg, 390., 338., 153., 18.);
    shadow(&mut bg, 390., 337., 135., 8.);
    bg
}

fn main() {
    let samples = std::env::args()
        .skip(1)
        .map(|s| s.parse::<usize>().unwrap())
        .collect::<Vec<_>>();
    let mut cat = volume::Volume::default();
    assert!(cat.set_rig(include_str!("../../examples/ink-cat.rig.json")));
    let bg = backdrop();
    let mut prop = Pixmap::new(W, H).unwrap();
    folder::paint(&mut prop);
    let mut stage = bg.clone();
    let mut crossings = Pixmap::new(W, H).unwrap();
    let mut encoder = samples.is_empty().then(|| {
        Command::new(std::env::var_os("FFMPEG").unwrap_or("ffmpeg".into()))
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s",
                "2340x1410",
                "-r",
                "60",
                "-i",
                "-",
                "-an",
                "-vf",
                "scale=1404:846:flags=lanczos:out_color_matrix=bt709",
                "-colorspace",
                "bt709",
                "-c:v",
                "libx264",
                "-preset",
                "slow",
                "-threads",
                "5",
                "-crf",
                "17",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                "docs/site/folder.mp4",
            ])
            .stdin(Stdio::piped())
            .spawn()
            .expect("ffmpeg")
    });
    let mut step = 0.;
    // Start playback on the same curious glance as the poster.
    const START: usize = 114;
    // Warm the skeletal blend as well as the gait clock before frame zero.
    // Otherwise the loop changes to a different idle pose for a single beat.
    for n in 0..START {
        let (p, _) = pose(n as f64 / FPS as f64, &mut step);
        cat.draw(
            &mut stage.as_mut(),
            &p,
            p.x as f32 * SS,
            p.y as f32 * SS,
            false,
        );
    }
    for n in START..START + FRAMES {
        let n = n % FRAMES;
        if n == 0 {
            step = 0.;
        }
        let t = n as f64 / FPS as f64;
        let (p, front) = pose(t, &mut step);
        if !samples.is_empty() && !samples.contains(&n) {
            cat.draw(
                &mut stage.as_mut(),
                &p,
                p.x as f32 * SS,
                p.y as f32 * SS,
                false,
            );
            continue;
        }
        stage.data_mut().copy_from_slice(bg.data());
        let (x, y) = (p.x as f32, p.y as f32);
        let s = p.scale / SS;
        shadow(&mut stage, x, y + 18. * s, 31. * s, 5.5 * s);
        let folder = |dst: &mut Pixmap| {
            dst.draw_pixmap(
                0,
                0,
                prop.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            )
        };
        // Check the two frames on either side of each depth change.
        // Any overlap would make a part of the cat pop over the lip.
        if [-1., 1.]
            .iter()
            .any(|d| (orbit(t + d / FPS as f64).2.sin() >= 0.) != front)
        {
            crossings.fill(Color::TRANSPARENT);
            cat.draw(&mut crossings.as_mut(), &p, x * SS, y * SS, false);
            assert!(
                !crossings
                    .pixels()
                    .iter()
                    .zip(prop.pixels())
                    .any(|(a, b)| a.alpha() > 0 && b.alpha() > 0),
                "depth change overlaps prop at {n}"
            );
        }
        if front {
            folder(&mut stage);
        }
        cat.draw(&mut stage.as_mut(), &p, x * SS, y * SS, false);
        if !front {
            folder(&mut stage);
        }
        if let Some(ref mut child) = encoder {
            child
                .stdin
                .as_mut()
                .unwrap()
                .write_all(stage.data())
                .unwrap();
        } else {
            eprintln!("frame {n} at {x:.0},{y:.0}, front {front}");
            let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or(".".into()))
                .join(format!("peek-{n}.png"));
            let mut png = png::Encoder::new(std::fs::File::create(path).unwrap(), W, H);
            png.set_color(png::ColorType::Rgba);
            png.write_header()
                .unwrap()
                .write_image_data(stage.data())
                .unwrap();
        }
    }
    if let Some(mut child) = encoder {
        assert!(child.wait().unwrap().success());
    }
}
