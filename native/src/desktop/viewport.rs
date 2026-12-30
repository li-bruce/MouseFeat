//! Keep the full DIB as scratch space. Submit only a padded rectangle around
//! visible ink. Keep the origin while the ink fits. The SIMD alpha scan
//! works in eight-pixel groups: recentering on every scan used to turn a
//! single animated edge pixel into a four-pixel window move and back.
#[derive(Default)]
pub(super) struct Viewport {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    small_for: f64,
}
impl Viewport {
    pub(super) fn area(&self) -> u64 {
        (self.width * self.height) as u64
    }
    pub(super) fn fit(
        &mut self,
        [l, t, r, b]: [usize; 4],
        side: i32,
        dt: f64,
    ) -> (i32, i32, i32, i32) {
        let [l, t, r, b] = [l, t, r, b].map(|v| v as i32);
        if l >= r || t >= b {
            // A hidden frame has no centre. Do not anchor the first visible
            // frame to a placeholder at the top left of the bitmap.
            if self.width == 0 {
                return (0, 0, 16.min(side), 16.min(side));
            }
            return (self.left, self.top, self.width, self.height);
        }

        let padded = |span: i32| ((span + span / 6 + 23) / 16 * 16).min(side);
        let compact = |lo: i32, hi: i32| {
            let size = padded(hi - lo);
            (((lo + hi - size) / 2).clamp(0, side - size), size)
        };
        let (x, w) = compact(l, r);
        let (y, h) = compact(t, b);
        // Reclaim a genuinely oversized layer after a sustained change.
        // Normal breathing, turning and tucking the tail stay in one window.
        if w * h * 2 < self.width * self.height {
            self.small_for += dt.clamp(0., 0.1);
        } else {
            self.small_for = 0.;
        }
        if self.width == 0 || self.small_for >= 1.4 {
            (self.left, self.top, self.width, self.height) = (x, y, w, h);
            self.small_for = 0.;
        } else {
            // If a paw crosses an edge, grow the layer instead of sliding
            // the old-sized crop. A same-size move can reach the compositor
            // one presentation apart from its compensating source offset.
            let grow = |start: i32, size: i32, lo: i32, hi: i32| {
                let end = start + size;
                let pad = (hi - lo) / 12 + 8;
                let a = if lo < start { (lo - pad).max(0) } else { start };
                let b = if hi > end { (hi + pad).min(side) } else { end };
                (a, b - a)
            };
            (self.left, self.width) = grow(self.left, self.width, l, r);
            (self.top, self.height) = grow(self.top, self.height, t, b);
        }
        (self.left, self.top, self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_start_does_not_enlarge_the_first_visible_frame() {
        let mut v = Viewport::default();
        let dt = 1. / 60.;
        let ink = [132, 144, 216, 212];
        v.fit([382, 382, 0, 0], 382, dt);
        assert_eq!(v.fit(ink, 382, dt), Viewport::default().fit(ink, 382, dt));
    }

    #[test]
    fn a_change_of_origin_always_changes_the_layer_size() {
        // At constant world position, a same-sized layer must never move.
        let mut v = Viewport::default();
        let mut last = v.fit([88, 83, 224, 199], 382, 0.);
        for frame in 0..3600 {
            let x = (frame / 6) % 220;
            let y = (frame / 9) % 220;
            let (l, t, w, h) = v.fit([x, y, x + 80, y + 72], 382, 1. / 60.);
            if (w, h) == (last.2, last.3) {
                assert_eq!((l, t), (last.0, last.1));
            }
            assert!(l <= x as i32 && l + w >= x as i32 + 80 && l + w <= 382);
            assert!(t <= y as i32 && t + h >= y as i32 + 72 && t + h <= 382);
            last = (l, t, w, h);
        }
    }

    #[test]
    fn a_flickering_eight_pixel_block_does_not_move_the_layer() {
        let mut v = Viewport::default();
        let base = v.fit([96, 88, 168, 173], 272, 1. / 60.);
        assert_eq!((base.2, base.3), (96, 112));
        for i in 0..1800 {
            let x = [96, 88, 96, 104, 96][i % 5];
            let y = 86 + i % 5;
            assert_eq!(v.fit([x, y, 168, 173], 272, 1. / 60.), base);
        }
        assert_eq!(v.fit([272, 272, 0, 0], 272, 1. / 60.), base);
    }

    #[test]
    fn reaching_outside_the_padding_expands_once_instead_of_sliding() {
        let mut v = Viewport::default();
        let dt = 1. / 120.;
        let first = v.fit([128, 128, 216, 208], 382, dt);
        let right = v.fit([128, 128, 240, 208], 382, dt);
        assert_eq!((right.0, right.1), (first.0, first.1));
        assert!(right.2 > first.2);
        let both = v.fit([96, 116, 216, 208], 382, dt);
        assert!(both.2 > right.2 && both.0 <= 96 && both.0 + both.2 >= 240);
        for i in 0..900 {
            let l = if i % 2 == 0 { 96 } else { 128 };
            assert_eq!(v.fit([l, 116, l + 112, 208], 382, dt), both);
        }
    }

    #[test]
    fn crop_never_loses_a_pixel_or_drifts_on_edges() {
        let mut v = Viewport::default();
        for bounds in [
            [272, 272, 0, 0],
            [0, 0, 1, 1],
            [247, 32, 272, 68],
            [0, 221, 154, 272],
            [20, 3, 234, 250],
            [0, 0, 272, 272],
        ] {
            let (x, y, w, h) = v.fit(bounds, 272, 1. / 144.);
            let [l, t, r, b] = bounds.map(|a| a as i32);
            assert!(w > 0 && h > 0 && x >= 0 && y >= 0 && x + w <= 272 && y + h <= 272);
            assert!(x <= l && x + w >= r && y <= t && y + h >= b);
        }
        for _ in 0..30 {
            v.fit([97, 96, 136, 141], 272, 1. / 60.);
        }
        assert_eq!(v.area(), 272 * 272);
        for _ in 0..80 {
            v.fit([97, 96, 136, 141], 272, 1. / 60.);
        }
        assert!(v.area() < 272 * 272 / 4);
    }
}
