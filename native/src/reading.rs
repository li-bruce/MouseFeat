//! A one-shot, local estimate of visual obstruction. The scene decides when
//! the pointer has settled. This module stores neither frames nor a timer.
use crate::{model::Pose, scene::Input};
use std::{mem, ptr, slice};
use windows_sys::Win32::Graphics::Gdi::*;

const W: usize = 144;
const H: usize = 112;

#[derive(Clone, Copy, Debug)]
pub struct Advice {
    pub x: f64,
    pub y: f64,
    pub alpha: f64,
}

fn fade(p: &Pose) -> Advice {
    Advice {
        x: p.x,
        y: p.y,
        alpha: 0.22,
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
        let b = f.bounds;
        let (dpi, scale) = (f.dpi, p.scale);
        // At normal size inspect just 352 x 272 logical pixels. Cap readback
        // even on very high-DPI displays. Never straddle a monitor boundary.
        let width = ((176. * dpi).max(130. * scale + 40. * dpi) * 2.).round() as i32;
        let height = ((136. * dpi).max(95. * scale + 40. * dpi) * 2.).round() as i32;
        let width = width.min(640).min((b.right - b.left) as i32);
        let height = height.min(480).min((b.bottom - b.top) as i32);
        if width < 48 || height < 48 || scale <= 0. || dpi <= 0. {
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

    fn choose(&self, f: Input, p: &Pose) -> Option<Advice> {
        let (dpi, scale) = (f.dpi as f64, p.scale as f64);
        let (cx, cy) = (f.x as f64, f.y as f64);
        let before = self.risk(p.x, p.y, scale, p.spine, false)?;
        if before < 0.035 {
            return None;
        }
        let near = (p.x - cx).hypot(p.y - cy).max(29. * scale + 15. * dpi);
        let mut best = fade(p);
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
                if risk > 0.025 || risk > before * 0.35 {
                    continue;
                }
                let score = risk + (x - p.x).hypot(y - p.y) * 0.00016 / dpi;
                if score < cost {
                    cost = score;
                    best = Advice { x, y, alpha: 1. };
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

pub fn assess(f: Input, p: &Pose) -> Option<Advice> {
    match Area::around(f, p).and_then(sample) {
        Some(texture) => texture.choose(f, p),
        None => Some(fade(p)),
    }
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
    fn keeps_original_location_over_blank_space_and_panel_borders() {
        let (f, p) = setup();
        let a = Area::around(f, &p).unwrap();
        let mut pixels = vec![0xffffff; W * H];
        assert!(Texture::new(a, &pixels).choose(f, &p).is_none());
        for y in 0..H {
            pixels[y * W + 53] = 0;
        }
        assert!(Texture::new(a, &pixels).choose(f, &p).is_none());
    }

    #[test]
    fn finds_margin_and_detects_tail_overlap_on_light_and_dark() {
        let (f, p) = setup();
        let area = Area::around(f, &p).unwrap();
        for dark in [false, true] {
            for end in [94, 196] {
                let s = paragraph(|x, _| x < end, dark);
                let t = analyze(s.dc, area).unwrap();
                let advice = t.choose(f, &p).expect("tail or head covers the paragraph");
                assert!(
                    advice.x >= end as f64 + 18. && advice.alpha == 1.,
                    "{advice:?}"
                );
            }
            let s = paragraph(|_, y| (100..172).contains(&y), dark);
            let a = analyze(s.dc, area).unwrap().choose(f, &p).unwrap();
            assert!((a.y - p.y).abs() > 55. && a.alpha == 1., "{a:?}");
        }
    }

    #[test]
    fn fades_on_dense_pages_without_chasing_small_gaps() {
        let (f, p) = setup();
        let area = Area::around(f, &p).unwrap();
        let s = paragraph(|_, _| true, false);
        let advice = analyze(s.dc, area).unwrap().choose(f, &p).unwrap();
        assert_eq!((advice.x, advice.y, advice.alpha), (p.x, p.y, 0.22));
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
