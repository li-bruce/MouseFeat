//! Offline, synthetic footage. Set MOUSEFEAT_VAULT_DIR to an empty directory,
//! run cargo test --bin mousefeat scene::vault_reel, then pass that directory
//! to tools/EncodePreviews.cs with 168 frames and a 3 centisecond delay.
use super::*;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Transform};
use windows_sys::{
    core::w,
    Win32::{Foundation::RECT, Graphics::Gdi::*},
};

const W: u32 = 768;
const H: u32 = 432;
const N: usize = 168;

fn article(dc: HDC) {
    // Write to an off-screen DIB only. No capture, installed font export or
    // external textures, and no actual user text or cursor positions.
    unsafe {
        let paper = CreateSolidBrush(0xE5F3DF);
        FillRect(
            dc,
            &RECT {
                left: 0,
                top: 0,
                right: W as i32,
                bottom: H as i32,
            },
            paper,
        );
        DeleteObject(paper);
        let font = CreateFontW(
            -23,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            4,
            0,
            w!("Microsoft YaHei UI"),
        );
        assert!(!font.is_null());
        let old = SelectObject(dc, font);
        SetTextColor(dc, 0x454E24);
        SetBkMode(dc, TRANSPARENT as i32);
        for (i, line) in [
            "午后的风翻开了一本书。",
            "猫咪把尾巴搭在书脊上，",
            "眯起眼睛，打了个哈欠。",
            "我读到下一行时，",
            "它已悄悄挪到了旁边。",
        ]
        .into_iter()
        .enumerate()
        {
            let text: Vec<u16> = line.encode_utf16().collect();
            assert_ne!(
                TextOutW(
                    dc,
                    274,
                    181 + 34 * i as i32,
                    text.as_ptr(),
                    text.len() as i32
                ),
                0
            );
        }
        SelectObject(dc, old);
        DeleteObject(font);
    }
}

fn pointer(out: &mut Pixmap, x: i32, y: i32) {
    let mut arrow = PathBuilder::new();
    arrow.move_to(0., 0.);
    for (x, y) in [(15., 12.), (8., 13.), (5., 20.)] {
        arrow.line_to(x, y);
    }
    arrow.close();
    let path = arrow.finish().unwrap();
    let mut paint = Paint::default();
    let tr = Transform::from_translate(x as f32, y as f32);
    paint.set_color_rgba8(255, 255, 255, 255);
    out.stroke_path(
        &path,
        &paint,
        &tiny_skia::Stroke {
            width: 3.,
            ..Default::default()
        },
        tr,
        None,
    );
    paint.set_color_rgba8(23, 50, 41, 255);
    out.fill_path(&path, &paint, FillRule::Winding, tr, None);
}

#[test]
fn text_margin_reel() {
    let output = std::env::var_os("MOUSEFEAT_VAULT_DIR").map(PathBuf::from);
    let mut f = Input {
        x: 420,
        y: 295,
        dpi: 1.5,
        bounds: Bounds {
            left: 0.,
            top: 0.,
            right: W as f64,
            bottom: H as f64,
        },
        ..Default::default()
    };
    let mut scene = Scene::new(
        Options {
            cat_3d: true,
            ..Default::default()
        },
        Appearance::model(""),
    );
    let from = Pose {
        x: 348.,
        y: 296.,
        scale: 1.5,
        face: 0.08,
        spine: 0.03,
        tail: 0.1,
        pass_age: 1.,
        ..Default::default()
    };
    let (paper, to) = reading::test_page(f, &from, article);
    assert!(
        vault::Leap::approach(f, &from, to).is_some(),
        "Unreachable corner: {to:?}"
    );
    if output.is_none() {
        return;
    }
    let dir = output.unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let side = scene.extent(from.scale) as u32;
    let mut body = Pixmap::new(side, side).unwrap();
    let dt = 0.01;
    let mut peak = [0_f64; 2];
    scene.play.reading = true;
    for frame in 0..N * 3 {
        let now = frame as f64 * dt;
        let mut p = Pose { time: now, ..from };
        if frame >= 218 {
            // Pull the cat across the known paragraph. Only synthetic
            // coordinates enter the real pursuit and cursor-mask code.
            let u = ((frame - 218) as f64 / 17.).min(1.);
            let progress = u * u * (3. - 2. * u);
            f.x = 420 + (progress * 296.) as i32;
            f.y = 295 - (progress * 56.) as i32;
            scene.play.rest.cooldown = 10.;
            p = scene.pose(f, dt);
        } else if frame >= 12 {
            scene
                .play
                .rest
                .apply(f, &mut p, dt, true, false, 8., |_, _, _| Some(to));
            scene.play.rest.draw_leap(&mut p, f, dt);
        }
        let n = usize::from(frame >= 218);
        peak[n] = peak[n].max(p.lift);
        if frame % 3 != 0 {
            continue;
        }
        let left = p.x.round() as i32 - side as i32 / 2;
        let top = p.y.round() as i32 - side as i32 / 2;
        let alpha = scene.draw(&mut body.as_mut(), f, &p, dt, left, top);
        let mut out = paper.clone();
        out.draw_pixmap(
            left,
            top,
            body.as_ref(),
            &PixmapPaint {
                opacity: alpha as f32 / 255.,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
        pointer(&mut out, f.x, f.y);
        let file = File::create(dir.join(format!("{:03}.png", frame / 3))).unwrap();
        let mut png = png::Encoder::new(std::io::BufWriter::new(file), W, H);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.set_compression(png::Compression::Fast);
        png.write_header()
            .unwrap()
            .write_image_data(out.data())
            .unwrap();
    }
    assert!(
        peak.iter().all(|h| *h > 0.99),
        "peaks: {peak:?}, perch: {to:?}"
    );
}
