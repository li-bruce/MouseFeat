//! A one-shot, local estimate of visual obstruction. The scene decides when
//! the pointer has settled. This module stores neither frames nor a timer.
use crate::{model::Pose, scene::Input};
use std::{mem, ptr, slice};
use windows_sys::Win32::Graphics::Gdi::*;

const W: usize = 232;
const H: usize = 152;

/// Geometric retention region. Only these four edges survive the readback.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    /// A native caret can mark a blank field. It merits a margin, not a leap.
    pub ink: bool,
}

impl Block {
    pub fn contains(self, x: i32, y: i32, pad: f64) -> bool {
        let (x, y) = (x as f64, y as f64);
        (self.left - pad..=self.right + pad).contains(&x)
            && (self.top - pad..=self.bottom + pad).contains(&y)
    }

    /// Clip a segment against the detected paragraph. Both parameters are
    /// fractions of the straight ground path. No second screen read is needed.
    pub fn crossing(self, x: f64, y: f64, dx: f64, dy: f64) -> Option<(f64, f64)> {
        if !self.ink {
            return None;
        }
        let (mut enter, mut exit) = (0_f64, 1_f64);
        for (v, delta, lo, hi) in [
            (x, dx, self.left, self.right),
            (y, dy, self.top, self.bottom),
        ] {
            if delta.abs() < 0.001 {
                if v < lo || v > hi {
                    return None;
                }
                continue;
            }
            let (a, b) = ((lo - v) / delta, (hi - v) / delta);
            enter = enter.max(a.min(b));
            exit = exit.min(a.max(b));
        }
        (enter < exit).then_some((enter, exit))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Advice {
    pub x: f64,
    pub y: f64,
    pub alpha: f64,
    pub block: Option<Block>,
    pub face: f64,
}

impl Advice {
    /// A native insertion caret and the physical cursor can be far apart.
    /// Never walk to a margin underneath the cursor. Hold the current
    /// position at low opacity and keep the same paragraph instead.
    pub fn guard_cursor(self, f: Input, p: &Pose) -> Self {
        let clearance = 19. * p.scale as f64 + 15. * f.dpi as f64;
        if (self.x - f.x as f64).hypot(self.y - f.y as f64) < clearance {
            Self {
                block: self.block,
                ..fade(p)
            }
        } else {
            self
        }
    }
}

fn fade(p: &Pose) -> Advice {
    Advice {
        x: p.x,
        y: p.y,
        alpha: 0.22,
        block: None,
        face: p.face,
    }
}

#[derive(Clone, Copy)]
struct Area {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

impl Area {
    fn around(f: Input, p: &Pose) -> Option<Self> {
        let (dpi, scale) = (f.dpi, p.scale);
        // Leave room to see both margins of a short paragraph. Never straddle
        // a monitor boundary or sample outside the requested physical bounds.
        let width = (608. * dpi).max(400. * scale).round() as i32;
        let height = (368. * dpi).max(250. * scale).round() as i32;
        if scale <= 0. || dpi <= 0. {
            return None;
        }
        Self::centered(f, width.min(640), height.min(480))
    }

    fn centered(f: Input, width: i32, height: i32) -> Option<Self> {
        let b = f.bounds;
        let width = width.min((b.right - b.left) as i32);
        let height = height.min((b.bottom - b.top) as i32);
        if width < 48 || height < 48 {
            return None;
        }
        Some(Self {
            left: (f.x - width / 2).clamp(b.left as i32, b.right as i32 - width),
            top: (f.y - height / 2).clamp(b.top as i32, b.bottom as i32 - height),
            width,
            height,
        })
    }
}

/// Screen-independent summed area table. A cluster of at least four rapid
/// horizontal changes is a proxy for strokes in a line of text. Single panel
/// borders, whitespace and horizontal rules do not trigger a move.
struct Texture {
    area: Area,
    sums: [[u16; W + 1]; H + 1],
}

impl Texture {
    fn new(area: Area, pixels: &[u32]) -> Self {
        let mut sums = [[0u16; W + 1]; H + 1];
        for (y, line) in pixels.chunks_exact(W).enumerate() {
            let mut prev = 0;
            let mut edges = [W; 4];
            let mut row = [0u16; W];
            for (x, &v) in line.iter().enumerate() {
                let luma = (77 * ((v >> 16) & 255) + 150 * ((v >> 8) & 255) + 29 * (v & 255)) >> 8;
                if x != 0 && luma.abs_diff(prev) >= 16 {
                    edges.rotate_left(1);
                    edges[3] = x;
                    if edges[0] != W && x - edges[0] <= 12 {
                        for i in edges {
                            row[i] = 1;
                        }
                    }
                }
                prev = luma;
            }
            let mut count = 0;
            for (x, value) in row.into_iter().enumerate() {
                count += value;
                sums[y + 1][x + 1] = sums[y][x + 1] + count;
            }
        }
        Self { area, sums }
    }

    fn density(&self, x: f64, y: f64, r: f64, candidate: bool) -> Option<f64> {
        let a = self.area;
        let x = x - a.left as f64;
        let y = y - a.top as f64;
        let (w, h) = (a.width as f64, a.height as f64);
        // Ignore clipped parts of the *current* pose but never recommend
        // putting any part of a new pose outside the area we could examine.
        if candidate && (x < r || y < r || x + r > w || y + r > h) {
            return None;
        }
        let l = (((x - r) * W as f64 / w) as usize).min(W);
        let t = (((y - r) * H as f64 / h) as usize).min(H);
        let b = (((y + r) * H as f64 / h).ceil() as usize).min(H);
        let r = (((x + r) * W as f64 / w).ceil() as usize).min(W);
        let s = &self.sums;
        let count = (s[b][r] - s[b][l]) - (s[t][r] - s[t][l]);
        Some(count as f64 / ((r - l) * (b - t)).max(1) as f64)
    }

    // The renderer places the torso behind the head and bends the tail away
    // from the spine. Include the curled sleeping silhouette near the head.
    fn risk(&self, x: f64, y: f64, scale: f64, angle: f64, candidate: bool) -> Option<f64> {
        let (dy, dx) = angle.sin_cos();
        let body = (x - 24. * dx * scale, y - (5. + 19. * dy) * scale);
        let tail = (body.0 - 23. * dx * scale, body.1 - 19. * dy * scale);
        let bend = (21. * dx - 10. * dy) * scale;
        let head = self.density(x, y, 25. * scale, candidate)?;
        let torso = self.density(body.0, body.1, 21. * scale, candidate)?;
        let root = self.density(tail.0, tail.1, 15. * scale, candidate)?;
        let tip = self.density(
            tail.0 + dy * bend,
            tail.1 - dx * bend,
            17. * scale,
            candidate,
        )?;
        Some(head.max(torso * 0.9).max(root * 0.65).max(tip * 0.55))
    }

    // Recover local line extents from the integral image. For each scanline
    // keep only the run nearest the anchor; a column gutter breaks a run.
    // A larger vertical gap breaks the paragraph rather than joining a title.
    fn block(&self, f: Input) -> Option<Block> {
        let a = self.area;
        let dx = a.width as f64 / W as f64;
        let dy = a.height as f64 / H as f64;
        let cx = (f.x - a.left) as f64 / dx;
        let cy = (f.y - a.top) as f64 / dy;
        let dpi = f.dpi as f64;
        let join = (15. * dpi / dx).ceil() as usize;
        // Allow the whitespace between short lowercase glyphs on a 26 px
        // baseline grid, but keep a blank line as a paragraph boundary.
        let line_gap = (18. * dpi / dy).ceil() as usize;
        let mut rows = [(W, 0usize); H];
        let mut seed = None;
        let mut best = 11. * dpi;
        for (y, row) in rows.iter_mut().enumerate() {
            let mut left = W;
            let mut last = 0;
            let mut count = 0;
            let mut closest = 42. * dpi;
            for x in 0..=W {
                let ink = x < W
                    && (self.sums[y + 1][x + 1] - self.sums[y + 1][x])
                        > (self.sums[y][x + 1] - self.sums[y][x]);
                if count > 0 && (x == W || x - last > join) {
                    if count >= 4 {
                        let distance = ((left as f64 - cx).max(cx - last as f64)).max(0.) * dx;
                        if distance < closest {
                            closest = distance;
                            *row = (left, last + 1);
                        }
                    }
                    count = 0;
                }
                if ink {
                    if count == 0 {
                        left = x;
                    }
                    count += 1;
                    last = x;
                }
            }
            // Prefer a full scanline over a tiny ascender or punctuation
            // fragment directly under the pointer.
            let distance = ((y as f64 - cy).abs() * dy).hypot(closest)
                + if row.1.saturating_sub(row.0) as f64 * dx < 16. * dpi {
                    4. * dpi
                } else {
                    0.
                };
            if distance <= best {
                seed = Some(y);
                best = distance;
            }
        }
        let seed = seed?;
        let (mut top, mut bottom) = (seed, seed);
        let (mut left, mut right) = rows[seed];
        let mut strokes = 1;
        for dir in [-1isize, 1] {
            let mut anchor = seed;
            for n in 1..H {
                let y = (seed as isize + n as isize * dir) as usize;
                if y >= H || y.abs_diff(anchor) > line_gap + 1 {
                    break;
                }
                let (l, r) = rows[y];
                if r == 0 {
                    continue;
                }
                if l > right + join || r + join < left {
                    // An isolated stroke in the adjacent column is not a
                    // boundary. Skip it without extending our vertical reach.
                    continue;
                }
                left = left.min(l);
                right = right.max(r);
                top = top.min(y);
                bottom = bottom.max(y);
                strokes += 1;
                anchor = y;
            }
        }
        if strokes < 2 || (right - left) as f64 * dx < 16. * dpi {
            return None;
        }
        Some(Block {
            ink: true,
            left: a.left as f64 + left as f64 * dx,
            top: a.top as f64 + top as f64 * dy,
            right: a.left as f64 + right as f64 * dx,
            bottom: a.top as f64 + (bottom + 1) as f64 * dy,
        })
    }

    fn corner(&self, f: Input, p: &Pose, b: Block) -> Option<Advice> {
        use std::f64::consts::PI;
        const MAX_RISK: f64 = 0.013;
        let (s, dpi) = (p.scale as f64, f.dpi as f64);
        let gap = 30. * s + 6. * dpi;
        let clearance = 25. * s + 16. * dpi;
        // Leave the full head radius and a 3 DIP gutter even at the
        // innermost point of the accepted region.
        let tolerance = gap - (25. * s + 3. * dpi);
        let a = self.area;
        // A clipped edge tells us nothing about the actual corner. Prefer
        // a verified outer gutter over a perch directly above the first line.
        if b.top <= a.top as f64 + 2. * dpi {
            return None;
        }
        let mut best = None;
        let mut cost = f64::INFINITY;
        for (edge, side) in [(b.left, -1.), (b.right, 1.)] {
            if edge <= a.left as f64 + 2. * dpi || edge >= (a.left + a.width) as f64 - 2. * dpi {
                continue;
            }
            for (x, y, face, penalty) in [
                (
                    edge + side * gap,
                    b.top + 3. * dpi,
                    if side < 0. { 0.18 } else { PI - 0.18 },
                    0.,
                ),
                (
                    edge,
                    b.top - gap,
                    if side < 0. { PI - 0.13 } else { 0.13 },
                    38.,
                ),
            ] {
                let distance = (x - p.x).hypot(y - p.y);
                // A detected edge can shift by a few pixels between reads.
                // Keep planted feet in place while retaining the block for
                // exit detection. Check both the visible and resting spine.
                if distance <= tolerance
                    && p.speed <= 5.
                    && (p.x - f.x as f64).hypot(p.y - f.y as f64) >= clearance
                    && [p.spine, p.face].into_iter().all(|angle| {
                        self.risk(p.x, p.y, s, angle, true)
                            .is_some_and(|risk| risk <= MAX_RISK)
                    })
                {
                    return Some(Advice {
                        x: p.x,
                        y: p.y,
                        alpha: 1.,
                        block: Some(b),
                        face: p.face,
                    });
                }
                if (x - f.x as f64).hypot(y - f.y as f64) < clearance {
                    continue;
                }
                let Some(risk) = self.risk(x, y, s, face, true) else {
                    continue;
                };
                if risk > MAX_RISK {
                    continue;
                }
                let score = distance / dpi + penalty + risk * 1400.;
                if score < cost {
                    best = Some(Advice {
                        x,
                        y,
                        alpha: 1.,
                        block: Some(b),
                        face,
                    });
                    cost = score;
                }
            }
        }
        best
    }

    fn choose(&self, f: Input, p: &Pose, typing: bool) -> Option<Advice> {
        let (dpi, scale) = (f.dpi as f64, p.scale as f64);
        let (cx, cy) = (f.x as f64, f.y as f64);
        let before = self.risk(p.x, p.y, scale, p.spine, false)?;
        let block = self.block(f).or_else(|| {
            // Empty input fields and the beginning of an IME composition can
            // have a native caret before any strokes can be detected.
            (typing && (p.x - cx).hypot(p.y - cy) < 112. * dpi + 50. * scale).then_some(Block {
                ink: false,
                left: cx - 32. * dpi,
                right: cx + 78. * dpi,
                top: cy - 10. * dpi,
                bottom: cy + 12. * dpi,
            })
        });
        if let Some(b) = block {
            if let Some(perch) = self.corner(f, p, b) {
                return Some(perch);
            }
        }
        if before < 0.035 && block.is_none() {
            return None;
        }
        let near = (p.x - cx).hypot(p.y - cy).max(29. * scale + 15. * dpi);
        let mut best = fade(p);
        best.block = block;
        let mut cost = f64::INFINITY;
        // Prefer a nearby clean margin over moving across a paragraph.
        for i in 0..16 {
            let angle = i as f64 * std::f64::consts::PI / 8.;
            let (dy, dx) = angle.sin_cos();
            for gap in [near, near + 24. * dpi, near + 58. * dpi] {
                let (x, y) = (cx - dx * gap, cy - dy * gap);
                let Some(risk) = self.risk(x, y, scale, angle, true) else {
                    continue;
                };
                if risk > 0.025
                    || risk > before.max(0.035) * 0.35
                    || block.is_some_and(|b| b.contains(x as i32, y as i32, 23. * scale))
                {
                    continue;
                }
                let score = risk + (x - p.x).hypot(y - p.y) * 0.00016 / dpi;
                if score < cost {
                    cost = score;
                    best = Advice {
                        x,
                        y,
                        alpha: 1.,
                        block,
                        face: angle,
                    };
                }
            }
        }
        Some(best)
    }
}

struct Screen(HDC);

impl Drop for Screen {
    fn drop(&mut self) {
        unsafe {
            ReleaseDC(ptr::null_mut(), self.0);
        }
    }
}

struct Sample {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
}

impl Drop for Sample {
    fn drop(&mut self) {
        unsafe {
            if !self.old.is_null() {
                SelectObject(self.dc, self.old);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
        }
    }
}

impl Sample {
    fn new(source: HDC, w: i32, h: i32) -> Option<Self> {
        unsafe {
            let mut s = Sample {
                dc: CreateCompatibleDC(source),
                bitmap: ptr::null_mut(),
                old: ptr::null_mut(),
                bits: ptr::null_mut(),
            };
            if s.dc.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = mem::zeroed();
            info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            let mut bits = ptr::null_mut();
            s.bitmap = CreateDIBSection(s.dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            if s.bitmap.is_null() || bits.is_null() {
                return None;
            }
            s.bits = bits.cast();
            s.old = SelectObject(s.dc, s.bitmap);
            if s.old.is_null() || SetStretchBltMode(s.dc, HALFTONE) == 0 {
                return None;
            }
            SetBrushOrgEx(s.dc, 0, 0, ptr::null_mut());
            Some(s)
        }
    }
}

fn analyze(source: HDC, area: Area) -> Option<Texture> {
    let s = Sample::new(source, W as i32, H as i32)?;
    unsafe {
        ptr::write_bytes(s.bits, 0, W * H);
        // Never request layered windows with CAPTUREBLT. The DIB is read
        // synchronously after GdiFlush and released before returning.
        if StretchBlt(
            s.dc,
            0,
            0,
            W as i32,
            H as i32,
            source,
            area.left,
            area.top,
            area.width,
            area.height,
            SRCCOPY,
        ) == 0
            || GdiFlush() == 0
        {
            return None;
        }
        let pixels = slice::from_raw_parts(s.bits, W * H);
        Some(Texture::new(area, pixels))
    }
}

fn sample(area: Area) -> Option<Texture> {
    let dc = unsafe { GetDC(ptr::null_mut()) };
    if dc.is_null() {
        return None;
    }
    let screen = Screen(dc);
    analyze(screen.0, area)
}

/// One bounded read for an entire outing decision, never one per direction
/// or animation frame. Drop the integral image as soon as the route is chosen.
pub(crate) fn walkable(f: Input, p: &Pose) -> Option<impl Fn(f64, f64, f64) -> bool> {
    let center = Input {
        x: p.x.round() as i32,
        y: p.y.round() as i32,
        ..f
    };
    // At very high DPI a single enlarged animal can fill the usual sample.
    // Expand only the source crop. The integral table stays the same size.
    let mut area = Area::around(center, p)?;
    if p.scale > 3.0 {
        let width = (180. * p.scale).clamp(640., 1080.) as i32;
        let height = (144. * p.scale).clamp(480., 864.) as i32;
        area = Area::centered(center, width, height)?;
    }
    route_filter(sample(area)?, p)
}

fn route_filter(texture: Texture, p: &Pose) -> Option<impl Fn(f64, f64, f64) -> bool> {
    let scale = f64::from(p.scale);
    let (sx, sy) = (p.x, p.y);
    let start = texture.risk(sx, sy, scale, p.spine, false)?.min(0.035);
    // A safe reading perch can already have a few edges. Allow the first
    // stride to clear them, but never increase coverage to get out.
    Some(move |x: f64, y: f64, angle| {
        let near = (1. - (x - sx).hypot(y - sy) / (28. * scale)).max(0.);
        let limit = 0.024 + near * (start - 0.024).max(0.);
        texture
            .risk(x, y, scale, angle, true)
            .is_some_and(|r| r <= limit)
            && texture
                .density(x, y, 14. * scale, true)
                .is_some_and(|d| d <= limit)
    })
}

pub fn assess(f: Input, p: &Pose, typing: bool) -> Option<Advice> {
    match Area::around(f, p).and_then(sample) {
        Some(texture) => texture.choose(f, p, typing),
        None => Some(fade(p)),
    }
}

/// Render an authored test paragraph on an isolated memory DC, then return
/// the same detector result and pixels for the optional offline replay.
#[cfg(test)]
pub(crate) fn test_page(
    f: Input,
    p: &Pose,
    paint: impl FnOnce(HDC),
) -> (tiny_skia::Pixmap, Advice) {
    let (w, h) = (f.bounds.right as i32, f.bounds.bottom as i32);
    let page = Sample::new(ptr::null_mut(), w, h).unwrap();
    paint(page.dc);
    unsafe {
        GdiFlush();
    }
    let area = Area::around(f, p).unwrap();
    let advice = analyze(page.dc, area)
        .unwrap()
        .choose(f, p, false)
        .expect("no paragraph");
    let mut frame = tiny_skia::Pixmap::new(w as u32, h as u32).unwrap();
    for (dst, &src) in frame
        .data_mut()
        .chunks_exact_mut(4)
        .zip(unsafe { slice::from_raw_parts(page.bits, (w * h) as usize) })
    {
        dst.copy_from_slice(&[(src >> 16) as u8, (src >> 8) as u8, src as u8, 255]);
    }
    (frame, advice)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Bounds;

    fn setup() -> (Input, Pose) {
        let f = Input {
            x: 176,
            y: 136,
            dpi: 1.,
            bounds: Bounds {
                left: 0.,
                top: 0.,
                right: 352.,
                bottom: 272.,
            },
            ..Default::default()
        };
        let p = Pose {
            x: 129.,
            y: 136.,
            scale: 1.,
            ..Default::default()
        };
        (f, p)
    }

    // Deliberately synthetic. Use a memory DC as the source of StretchBlt
    // so that tests never inspect the real desktop.
    fn paragraph(ink: impl Fn(i32, i32) -> bool, dark: bool) -> Sample {
        let source = Sample::new(ptr::null_mut(), 352, 272).unwrap();
        let pixels = unsafe { slice::from_raw_parts_mut(source.bits, 352 * 272) };
        for y in 0..272 {
            for x in 0..352 {
                let stroke =
                    y % 20 < 13 && (x % 13 < 2 || x % 13 == 7 || (y % 6 < 2 && x % 13 < 9));
                let black = (ink(x, y) && stroke) != dark;
                pixels[(y * 352 + x) as usize] = if black { 0x161616 } else { 0xfdfdfd };
            }
        }
        source
    }

    #[test]
    fn outing_filter_checks_the_whole_cat_on_light_and_dark_paragraphs() {
        let (f, p) = setup();
        for dark in [false, true] {
            let page = paragraph(|x, _| x > 200, dark);
            let area = Area::around(f, &p).unwrap();
            let clear = route_filter(analyze(page.dc, area).unwrap(), &p).unwrap();
            assert!(clear(129., 136., 0.));
            assert!(!clear(236., 136., 0.));
            assert!(!clear(165., 136., std::f64::consts::PI)); // tail in text
            assert!(!clear(350., 136., 0.)); // outside the sample
        }
    }

    #[test]
    fn keeps_original_location_over_blank_space_and_panel_borders() {
        let (f, p) = setup();
        let a = Area::around(f, &p).unwrap();
        let mut pixels = vec![0xffffff; W * H];
        assert!(Texture::new(a, &pixels).choose(f, &p, false).is_none());
        for y in 0..H {
            pixels[y * W + 53] = 0;
        }
        assert!(Texture::new(a, &pixels).choose(f, &p, false).is_none());
    }

    #[test]
    fn finds_margin_and_detects_tail_overlap_on_light_and_dark() {
        let (f, p) = setup();
        let area = Area::around(f, &p).unwrap();
        for dark in [false, true] {
            for end in [94, 196] {
                let s = paragraph(|x, _| x < end, dark);
                let t = analyze(s.dc, area).unwrap();
                let advice = t
                    .choose(f, &p, false)
                    .expect("tail or head covers the paragraph");
                assert!(
                    advice.x >= end as f64 + 18. && advice.alpha == 1.,
                    "{advice:?}"
                );
            }
            let s = paragraph(|_, y| (100..172).contains(&y), dark);
            let a = analyze(s.dc, area).unwrap().choose(f, &p, false).unwrap();
            assert!((a.y - p.y).abs() > 55. && a.alpha == 1., "{a:?}");
        }
    }

    #[test]
    fn fades_on_dense_pages_without_chasing_small_gaps() {
        let (f, p) = setup();
        let area = Area::around(f, &p).unwrap();
        let s = paragraph(|_, _| true, false);
        let advice = analyze(s.dc, area).unwrap().choose(f, &p, false).unwrap();
        assert_eq!((advice.x, advice.y, advice.alpha), (p.x, p.y, 0.22));
    }

    #[test]
    fn identifies_both_top_corners_and_retains_the_paragraph() {
        let (f, p) = setup();
        let area = Area::around(f, &p).unwrap();
        for dark in [false, true] {
            for (left, right, is_left) in [(128, 341, true), (8, 216, false)] {
                let s = paragraph(
                    |x, y| (left..right).contains(&x) && (80..188).contains(&y),
                    dark,
                );
                let t = analyze(s.dc, area).unwrap();
                let a = t.choose(f, &p, false).unwrap();
                let block = a.block.unwrap();
                assert!(
                    (block.left - left as f64).abs() < 14.
                        && (block.right - right as f64).abs() < 14.,
                    "{a:?}"
                );
                assert!(
                    (block.top - 80.).abs() < 6. && block.contains(175, 173, 0.),
                    "{a:?}"
                );
                assert!((a.y - block.top).abs() < 8., "{a:?}");
                assert!(
                    if is_left {
                        a.x < block.left - 24.
                    } else {
                        a.x > block.right + 24.
                    },
                    "{a:?}"
                );
                assert_eq!(a.alpha, 1.);
            }
        }
    }

    #[test]
    fn a_safe_pose_near_either_corner_keeps_its_exact_anchor_and_facing() {
        let (f, mut p) = setup();
        let area = Area::around(f, &p).unwrap();
        for (left, right, side) in [(128, 341, -1.), (8, 216, 1.)] {
            let page = paragraph(
                |x, y| (left..right).contains(&x) && (80..188).contains(&y),
                false,
            );
            let t = analyze(page.dc, area).unwrap();
            let b = t.block(f).unwrap();
            let edge = if side < 0. { b.left } else { b.right };
            p.x = edge + side * 31.75;
            p.y = b.top + 3.25;
            p.face = if side < 0. {
                0.35
            } else {
                std::f64::consts::PI - 0.35
            };
            p.spine = p.face;
            let advice = t.choose(f, &p, false).unwrap();
            assert_eq!((advice.x, advice.y, advice.face), (p.x, p.y, p.face));
            assert!(advice.block.unwrap().contains(f.x, f.y, 0.));
            assert_eq!(advice.alpha, 1.);

            // The same anchor with the torso pointing into the lines is unsafe.
            p.spine = std::f64::consts::PI - p.face;
            let shift = t.choose(f, &p, false).unwrap();
            assert_ne!((shift.x, shift.y), (p.x, p.y));
        }
    }

    #[test]
    fn a_nearby_corner_does_not_relax_cursor_clearance() {
        let (mut f, mut p) = setup();
        let area = Area::around(f, &p).unwrap();
        let t = Texture::new(area, &vec![0xffffff; W * H]);
        let block = Block {
            left: 134.,
            right: 240.,
            top: 116.,
            bottom: 200.,
            ink: false,
        };
        (p.x, p.y) = (102., 119.);
        (f.x, f.y) = (141, 119);
        let advice = t.corner(f, &p, block).unwrap();
        assert_eq!((advice.x, advice.y), (98., 119.));

        // The same pose is safe when the caret moves into the field.
        f.x += 10;
        let advice = t.corner(f, &p, block).unwrap();
        assert_eq!((advice.x, advice.y), (p.x, p.y));
        p.speed = 40.;
        let advice = t.corner(f, &p, block).unwrap();
        assert_eq!((advice.x, advice.y), (98., 119.));
    }

    #[test]
    fn native_caret_guards_an_empty_input_without_ocr() {
        let (f, p) = setup();
        let area = Area::around(f, &p).unwrap();
        let t = Texture::new(area, &vec![0xffffff; W * H]);
        assert!(t.choose(f, &p, false).is_none());
        let a = t.choose(f, &p, true).unwrap();
        assert!(!a.block.unwrap().ink);
        assert!(a.block.unwrap().contains(f.x, f.y, 0.));
        assert!((a.x - f.x as f64).hypot(a.y - f.y as f64) > 46.);
    }

    #[test]
    fn locates_printed_text_on_a_memory_surface() {
        use windows_sys::core::w;
        let (mut f, mut p) = setup();
        f.bounds.right = 608.;
        f.bounds.bottom = 368.;
        f.x = 285;
        f.y = 161;
        p.x = 242.;
        p.y = 160.;
        let area = Area::around(f, &p).unwrap();
        for label in [
            "The quick brown fox went over the hill.",
            "桌宠在段落旁边停下，等我打完这行字。",
        ] {
            let text: Vec<u16> = label.encode_utf16().collect();
            let src = Sample::new(ptr::null_mut(), 608, 368).unwrap();
            unsafe {
                ptr::write_bytes(src.bits, 255, 608 * 368);
                let font = CreateFontW(
                    -18,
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
                let old = SelectObject(src.dc, font);
                SetTextColor(src.dc, 0x2a2420);
                // A blank line separates the two rows above from the target.
                for line in [-3, -2, 0, 1, 2, 3, 4, 5] {
                    assert_ne!(
                        TextOutW(
                            src.dc,
                            134,
                            104 + 26 * line,
                            text.as_ptr(),
                            text.len() as i32
                        ),
                        0
                    );
                }
                GdiFlush();
                SelectObject(src.dc, old);
                DeleteObject(font);
            }
            let t = analyze(src.dc, area).unwrap();
            let advice = t.choose(f, &p, false).expect("no text");
            let b = advice.block.expect("missing text block");
            assert!(
                (b.top - 108.).abs() < 9.
                    && (b.left - 134.).abs() < 15.
                    && (b.bottom - 253.).abs() < 11.,
                "{label}: {advice:?}"
            );
            assert!(
                advice.x < b.left - 24. && (advice.y - b.top).abs() < 8.,
                "{label}: {advice:?}"
            );
        }
    }

    #[test]
    fn sampling_stays_inside_negative_monitor_and_size_cap() {
        let (mut f, mut p) = setup();
        f.bounds = Bounds {
            left: -1920.,
            top: -1080.,
            right: 0.,
            bottom: 0.,
        };
        f.dpi = 2.5;
        p.scale = 5.;
        for (x, y) in [(-1920, -1080), (-1, -1080), (-1, -1), (-1920, -1)] {
            f.x = x;
            f.y = y;
            let a = Area::around(f, &p).unwrap();
            assert!(
                a.left >= -1920 && a.top >= -1080 && a.left + a.width <= 0 && a.top + a.height <= 0
            );
            assert_eq!((a.width, a.height), (640, 480));
        }
    }
}
