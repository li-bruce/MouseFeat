//! Small round primitives dominate the cost of rendering the eyes, paws and
//! whiskers. Evaluate their coverage directly into the clipped premultiplied
//! surface. Only the more complex contours need a vector path.
use tiny_skia::{PixmapMut, Transform};

pub(crate) type Rgba = [u8; 4];

#[inline]
fn over(pixel: &mut [u8], rgba: Rgba, coverage: f32) {
    if coverage <= 0.0 {
        return;
    }
    if coverage >= 1.0 && rgba[3] == 255 {
        pixel.copy_from_slice(&rgba);
        return;
    }
    let a = (coverage.min(1.0) * rgba[3] as f32 + 0.5) as u32;
    let inv = 255 - a;
    for i in 0..3 {
        pixel[i] = ((a * rgba[i] as u32 + pixel[i] as u32 * inv + 127) / 255) as u8;
    }
    pixel[3] = (a + (pixel[3] as u32 * inv + 127) / 255) as u8;
}

#[inline]
fn bounds(center: f32, radius: f32, limit: u32) -> (usize, usize) {
    let n = limit as usize;
    (
        ((center - radius).floor() as usize).min(n),
        ((center + radius).ceil() as usize).min(n),
    )
}

// Local coordinates use a centred ellipse. Invert the affine map once per oval,
// then walk the rows using its basis vectors. Coverage is the signed distance
// to the edge over one pixel, with the distance estimated from its gradient.
pub(crate) fn oval(
    dst: &mut PixmapMut<'_>,
    t: Transform,
    c: Rgba,
    x: f32,
    y: f32,
    rx: f32,
    ry: f32,
) {
    shade_oval(dst, t, |_, _| c, x, y, rx, ry);
}

/// A compact specular lobe that goes to zero with zero slope at the edge.
/// Reuse the same ellipse coverage data as the eye and paw rasterizer.
pub(super) fn gleam(dst: &mut PixmapMut<'_>, t: Transform, c: Rgba, x: f32, y: f32, r: f32) {
    shade_oval(
        dst,
        t,
        |_, e| {
            let mut pixel = c;
            pixel[3] = (e.max(0.).powi(2) * c[3] as f32 + 0.5) as u8;
            pixel
        },
        x,
        y,
        r,
        r,
    );
}

/// Interpolate the body and eyes in local space, avoiding a new vector path
/// and gradient shader on each change to the eyelids or breathing cycle.
pub(super) struct Shade {
    top: f32,
    rate: f32,
    ramp: [Rgba; 128],
}

impl Shade {
    pub(super) fn new(a: Rgba, b: Rgba, y0: f32, y1: f32) -> Self {
        let ramp = std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                ((a[j] as usize * (127 - i) + b[j] as usize * i + 63) / 127) as u8
            })
        });
        Self {
            top: y0,
            rate: 127. / (y1 - y0),
            ramp,
        }
    }

    pub(super) fn draw(
        &self,
        dst: &mut PixmapMut<'_>,
        t: Transform,
        x: f32,
        y: f32,
        rx: f32,
        ry: f32,
    ) {
        let offset = (y - self.top) * self.rate;
        let slope = ry * self.rate;
        shade_oval(
            dst,
            t,
            |v, _| self.ramp[((offset + v * slope + 0.5) as usize).min(127)],
            x,
            y,
            rx,
            ry,
        );
    }
}

fn shade_oval(
    dst: &mut PixmapMut<'_>,
    t: Transform,
    color: impl Fn(f32, f32) -> Rgba,
    x: f32,
    y: f32,
    rx: f32,
    ry: f32,
) {
    let t = t.pre_translate(x, y).pre_scale(rx, ry);
    let Some(inv) = t.invert() else {
        return;
    };
    let (x0, x1) = bounds(t.tx, (t.sx * t.sx + t.kx * t.kx).sqrt() + 0.5, dst.width());
    let (y0, y1) = bounds(t.ty, (t.sy * t.sy + t.ky * t.ky).sqrt() + 0.5, dst.height());
    let dx = x0 as f32 + 0.5 - t.tx;
    let stride = dst.width() as usize * 4;
    let data = dst.data_mut();
    for row in y0..y1 {
        let dy = row as f32 + 0.5 - t.ty;
        let (mut u, mut v) = (dx * inv.sx + dy * inv.kx, dx * inv.ky + dy * inv.sy);
        let start = row * stride;
        for pixel in data[start + 4 * x0..start + 4 * x1].chunks_exact_mut(4) {
            let e = 1.0 - u * u - v * v;
            let gx = u * inv.sx + v * inv.ky;
            let gy = u * inv.kx + v * inv.sy;
            let grad2 = gx * gx + gy * gy;
            if e * e >= grad2 {
                if e > 0.0 {
                    over(pixel, color(v, e), 1.0);
                }
            } else {
                over(pixel, color(v, e), 0.5 + 0.5 * e / grad2.sqrt());
            }
            u += inv.sx;
            v += inv.ky;
        }
    }
}

// A line with round end caps. Evaluate the squared distance to the segment in
// screen space. A zero-length step turns into a dot, never an invalid stroke.
pub(crate) fn line(dst: &mut PixmapMut<'_>, t: Transform, c: Rgba, width: f32, p: [f32; 4]) {
    let [x, y, u, v] = p;
    let ax = x * t.sx + y * t.kx + t.tx;
    let ay = x * t.ky + y * t.sy + t.ty;
    let dx = (u - x) * t.sx + (v - y) * t.kx;
    let dy = (u - x) * t.ky + (v - y) * t.sy;
    let inv = 1.0 / (dx * dx + dy * dy).max(1e-6);
    let radius = width * 0.5 * (t.sx * t.sy - t.kx * t.ky).abs().sqrt();
    let outer = radius + 0.5;
    let (x0, x1) = bounds(ax + dx * 0.5, dx.abs() * 0.5 + outer, dst.width());
    let (y0, y1) = bounds(ay + dy * 0.5, dy.abs() * 0.5 + outer, dst.height());
    let stride = dst.width() as usize * 4;
    let data = dst.data_mut();
    for row in y0..y1 {
        let sy = row as f32 + 0.5 - ay;
        let mut sx = x0 as f32 + 0.5 - ax;
        let start = row * stride;
        for pixel in data[start + 4 * x0..start + 4 * x1].chunks_exact_mut(4) {
            let f = ((sx * dx + sy * dy) * inv).clamp(0.0, 1.0);
            let ex = sx - f * dx;
            let ey = sy - f * dy;
            let d = ex * ex + ey * ey;
            if d < outer * outer {
                over(pixel, c, (outer - d.sqrt()).min(2.0 * radius));
            }
            sx += 1.0;
        }
    }
}
