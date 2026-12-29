//! Keep the full DIB as scratch space. Submit only a padded rectangle around
//! visible ink. The source origin may move every frame, but its dimensions
//! grow immediately and shrink slowly so the compositor need not churn buffers.
#[derive(Default)]
pub(super) struct Viewport {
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
        let (w, h) = ((r - l).max(0), (b - t).max(0));
        let round = |v: i32| ((v + v / 6 + 23) / 16 * 16).min(side);
        if w > self.width || h > self.height || self.width == 0 {
            if w > self.width || self.width == 0 {
                self.width = round(w);
            }
            if h > self.height || self.height == 0 {
                self.height = round(h);
            }
            self.small_for = 0.;
        } else if round(w) * round(h) * 4 < self.width * self.height * 3 {
            self.small_for += dt.clamp(0., 0.1);
            if self.small_for >= 1.4 {
                self.width = round(w);
                self.height = round(h);
                self.small_for = 0.;
            }
        } else {
            self.small_for = 0.;
        }
        let x = ((l + r - self.width) / 2).clamp(0, side - self.width);
        let y = ((t + b - self.height) / 2).clamp(0, side - self.height);
        (x, y, self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
