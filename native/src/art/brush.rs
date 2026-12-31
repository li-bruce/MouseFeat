//! Reusable paint operations for baked coat textures and vector artwork.
use super::raster::Rgba;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Rect, Stroke, Transform,
};

pub(crate) fn rgb(hex: &str) -> Rgba {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x242431);
    [(value >> 16) as u8, (value >> 8) as u8, value as u8, 255]
}

pub(crate) fn solid(c: Rgba) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(c[0], c[1], c[2], c[3]);
    paint
}

pub(crate) fn round_pen(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

pub(crate) fn fill(dst: &mut PixmapMut<'_>, t: Transform, path: &Path, paint: &Paint<'_>) {
    dst.fill_path(path, paint, FillRule::Winding, t, None);
}

pub(crate) fn stroke(dst: &mut PixmapMut<'_>, t: Transform, path: &Path, c: Rgba, width: f32) {
    dst.stroke_path(path, &solid(c), &round_pen(width), t, None);
}

pub(crate) fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> Path {
    PathBuilder::from_oval(
        Rect::from_xywh(x - rx, y - ry, 2. * rx, 2. * ry).expect("positive ellipse"),
    )
    .unwrap()
}
