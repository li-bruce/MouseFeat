//! One transparent layer. Its painted edges are also the occlusion contour.
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point,
    SpreadMode, Transform,
};

fn gradient(top: f32, bottom: f32, a: u32, b: u32) -> Paint<'static> {
    let rgb = |c: u32| Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, 255);
    Paint {
        shader: LinearGradient::new(
            Point::from_xy(0., top),
            Point::from_xy(0., bottom),
            vec![GradientStop::new(0., rgb(a)), GradientStop::new(1., rgb(b))],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap(),
        anti_alias: true,
        ..Paint::default()
    }
}

fn paper(left: f32, top: f32, slope: f32) -> Path {
    let mut p = PathBuilder::new();
    p.move_to(left, 218.);
    p.line_to(left, top + 12.);
    p.quad_to(left, top, left + 12., top);
    p.line_to(492., top + slope);
    p.quad_to(504., top + slope, 504., top + slope + 12.);
    p.line_to(504., 218.);
    p.close();
    p.finish().unwrap()
}

fn front(top: f32, bottom: f32) -> Path {
    let mut p = PathBuilder::new();
    p.move_to(262., top + 44.);
    p.quad_to(262., top + 20., 286., top + 20.);
    p.line_to(334., top + 20.);
    p.cubic_to(356., top + 20., 368., top, 390., top);
    p.line_to(494., top);
    p.quad_to(518., top, 518., top + 24.);
    p.line_to(518., bottom - 26.);
    p.quad_to(518., bottom, 492., bottom);
    p.line_to(288., bottom);
    p.quad_to(262., bottom, 262., bottom - 26.);
    p.close();
    p.finish().unwrap()
}

fn paw() -> Path {
    let mut p = PathBuilder::new();
    p.move_to(390., 247.);
    p.cubic_to(402., 247., 425., 280., 403., 278.);
    p.cubic_to(392., 276., 388., 276., 377., 278.);
    p.cubic_to(355., 280., 378., 247., 390., 247.);
    p.close();
    for side in [-1., 1.] {
        for (x, y, tilt) in [(10., 236., 1.), (25., 247., 3.5)] {
            let x = 390. + side * x;
            let d = side * tilt;
            p.move_to(x + d, y - 9.);
            p.cubic_to(x + d + 9., y - 9., x - d + 9., y + 9., x - d, y + 9.);
            p.cubic_to(x - d - 9., y + 9., x + d - 9., y - 9., x + d, y - 9.);
            p.close();
        }
    }
    p.finish().unwrap()
}

pub(super) fn paint(dst: &mut Pixmap) {
    let mut layer = |path: Path, paint: Paint<'_>| {
        dst.fill_path(&path, &paint, FillRule::Winding, Transform::from_scale(3., 3.), None);
    };
    let mut back = PathBuilder::new();
    back.move_to(263., 300.);
    back.line_to(263., 138.);
    back.quad_to(263., 114., 287., 114.);
    back.line_to(340., 114.);
    back.cubic_to(362., 114., 366., 138., 392., 138.);
    back.line_to(493., 138.);
    back.quad_to(517., 138., 517., 162.);
    back.line_to(517., 300.);
    back.close();
    layer(back.finish().unwrap(), gradient(114., 193., 0xffbd46, 0xd9771e));
    layer(paper(281., 153., -7.), gradient(149., 178., 0xffebbb, 0xe6b974));
    layer(paper(275., 159., 1.), gradient(160., 196., 0xfffdf4, 0xffdfa5));

    // A narrow light-catching lip and a darker rolled bottom edge.
    layer(front(169., 338.), gradient(169., 338., 0xffe8a2, 0xe79229));
    layer(front(172., 334.), gradient(172., 334., 0xffe28a, 0xffb545));
    let pad = paw();
    let glint = pad.clone().transform(Transform::from_translate(0., 2.)).unwrap();
    layer(glint, gradient(227., 280., 0xffe890, 0xffda82));
    layer(pad, gradient(227., 280., 0xf3ad3f, 0xffbf48));
}
