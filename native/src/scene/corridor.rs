//! Transparent guard around the real cursor and its predicted path. The
//! swept disc is convex, so each row has at most one span to erase. This
//! avoids allocating vector paths and raster masks for every pointer event.
use tiny_skia::PixmapMut;

pub(super) fn erase(dst: &mut PixmapMut<'_>, x: f32, y: f32, dx: f32, dy: f32, r: f32) {
    let (w, h) = (dst.width() as usize, dst.height() as usize);
    let (ex, ey) = (x + dx, y + dy);
    let top = ((y.min(ey) - r).floor() as usize).min(h);
    let bottom = ((y.max(ey) + r).ceil() as usize).min(h);
    let len = dx.hypot(dy);
    let (nx, ny) = if len > 0. {
        (-dy * r / len, dx * r / len)
    } else {
        (0., 0.)
    };
    let slope = if dy.abs() > 1e-5 { dx / dy } else { 0. };
    let pixels = dst.data_mut();
    for row in top..bottom {
        let cy = row as f32 + 0.5;
        let (mut lo, mut hi) = (w as f32, 0f32);
        // Circular end caps also handle a stationary pointer.
        for (cx, center) in [(x, y), (ex, ey)] {
            let q = r * r - (cy - center).powi(2);
            if q >= 0. {
                let width = q.sqrt();
                lo = lo.min(cx - width);
                hi = hi.max(cx + width);
            }
        }
        // Intersect each long edge with this scanline. Horizontal edges
        // need no additional intersection beyond the two end caps.
        if dy.abs() > 1e-5 {
            for sign in [-1., 1.] {
                let scan = cy - sign * ny;
                if scan >= y.min(ey) && scan <= y.max(ey) {
                    let hit = x + sign * nx + (scan - y) * slope;
                    lo = lo.min(hit);
                    hi = hi.max(hit);
                }
            }
        }
        let first = ((lo - 0.5).ceil() as usize).min(w);
        let end = ((hi + 0.5).floor() as usize).min(w);
        if first < end {
            pixels[(row * w + first) * 4..(row * w + end) * 4].fill(0);
        }
    }
}

#[test]
fn mask_matches_segment_distance_at_clipped_edges_and_corners() {
    let mut dst = tiny_skia::Pixmap::new(123, 79).unwrap();
    for n in 0..=32 {
        let angle = n as f32 * std::f32::consts::TAU / 32.;
        let scale = if n == 32 { 0. } else { 90. };
        let (dx, dy) = (angle.cos() * scale, angle.sin() * scale);
        let (x, y) = (61. - dx * 0.85, 39. - dy * 0.85);
        dst.data_mut().fill(255);
        erase(&mut dst.as_mut(), x, y, dx, dy, 15.);
        for (index, px) in dst.data().chunks_exact(4).enumerate() {
            let a = (index % 123) as f32 + 0.5 - x;
            let b = (index / 123) as f32 + 0.5 - y;
            let t = ((a * dx + b * dy) / (scale * scale).max(1.)).clamp(0., 1.);
            let delta = (a - t * dx).hypot(b - t * dy) - 15.;
            if delta.abs() > 0.001 {
                assert_eq!(px == [0; 4], delta < 0.);
            }
        }
    }
}
