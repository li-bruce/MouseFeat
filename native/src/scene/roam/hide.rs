//! A short desktop-only outing. Explorer keeps both its z-order and input.
//! Occlusion is a local cutout on the cat's premultiplied sprite.
use super::{
    arc, cadence, chase, ease, gait_weight,
    icons::{Desktop, Item, Probe},
    Input, Leg, Point, Pose, PI, TAU,
};
use std::task::Poll;
use tiny_skia::PixmapMut;

const PEEK: f64 = 0.72;
const TURN: f64 = 1.9;

pub(super) struct IconPlay {
    desktop: Desktop,
    item: Item,
    verify: Option<Probe>,
    next_check: f64,
    next_probe: f64,
    path: Path,
    pub velocity: Point,
}

impl IconPlay {
    pub fn choose(p: Pose, f: Input, desktop: Desktop, mut items: Vec<Item>) -> Option<Self> {
        // accLocation includes the label. Use the shortest row to avoid
        // treating a wrapped label as extra icon height.
        let dpi = f.dpi as f64;
        let distance = |item: &Item| {
            let x = item.x as f64 + item.w as f64 * 0.5 - p.x;
            let y = item.y as f64 + item.h as f64 * 0.32 - p.y;
            x * x + y * y
        };
        let reach = (190. * dpi).max(148. * p.scale as f64);
        items.retain(|i| distance(i) <= reach * reach);
        items.sort_unstable_by(|a, b| distance(a).total_cmp(&distance(b)));
        for &item in items.iter().take(8) {
            let height = items.iter().filter(|i| i.w == item.w).map(|i| i.h).min()?;
            let size =
                (height as f64 - 20. * dpi).clamp(0.34 * item.w as f64, 0.82 * item.w as f64);
            let center = (
                item.x as f64 + item.w as f64 / 2.,
                item.y as f64 + size / 2.,
            );
            if let Some(path) = Path::plan(p, f, center, size, |x, y| desktop.visible(x, y)) {
                return Some(Self {
                    desktop,
                    item,
                    path,
                    verify: None,
                    next_check: 0.,
                    next_probe: 0.,
                    velocity: (0., 0.),
                });
            }
        }
        None
    }

    pub fn visible(&mut self, p: &Pose, now: f64) -> bool {
        if now < self.next_check {
            return true;
        }
        self.next_check = now + 0.14;
        let (x, y) = self.path.center;
        if !self.desktop.visible(x, y) || !self.desktop.visible(p.x, p.y) {
            return false;
        }
        // A desktop refresh can move an item without any mouse event.
        // Re-check in the background, at most a few times per outing.
        if self.next_probe == 0. {
            self.next_probe = now + 2.4;
        } else if now >= self.next_probe {
            match Probe::poll(&mut self.verify, x, y) {
                Poll::Pending => {}
                Poll::Ready(Some((_, items))) if items.contains(&self.item) => {
                    self.next_probe = now + 2.4
                }
                _ => return false,
            }
        }
        true
    }

    pub fn advance(&mut self, p: &mut Pose, dt: f64) -> bool {
        let old = (p.x, p.y);
        let done = self.path.advance(p, dt);
        if dt > 0. {
            self.velocity = ((p.x - old.0) / dt, (p.y - old.1) / dt);
        }
        done
    }

    pub fn mask(&self, s: &mut PixmapMut<'_>, left: i32, top: i32) {
        self.path.mask(self.item, s, left, top);
    }
}

// A virtual folder exercises the desktop trajectory and cutout directly.
// No probe, Explorer handles or desktop reads are created for the workshop.
#[allow(dead_code)]
pub(in crate::scene) struct Rehearsal {
    path: Path,
    pub pose: Pose,
    elapsed: f64,
}

#[allow(dead_code)]
impl Rehearsal {
    pub fn new() -> Option<Self> {
        let pose = Pose {
            x: 212.,
            y: 244.,
            scale: 2.8,
            pass_age: 1.,
            ..Pose::default()
        };
        let input = Input {
            dpi: 1.,
            bounds: crate::model::Bounds {
                right: 780.,
                bottom: 470.,
                ..Default::default()
            },
            ..Input::default()
        };
        let path = Path::plan(pose, input, (388., 226.), 245., |_, _| true)?;
        Some(Self {
            path,
            pose,
            elapsed: 0.,
        })
    }

    pub fn advance(&mut self, t: f64) {
        let target = t.clamp(0., 9.);
        while self.elapsed < target {
            let dt = (target - self.elapsed).min(1. / 60.);
            self.path.advance(&mut self.pose, dt);
            self.elapsed += dt;
        }
    }

    pub fn mask(&self, dst: &mut PixmapMut<'_>) {
        self.path.mask(
            Item {
                x: 266,
                y: 138,
                w: 245,
                h: 198,
            },
            dst,
            0,
            0,
        );
    }
}

struct Path {
    approach: Leg,
    center: Point,
    size: f64,
    side: f64,
    across: f64,
    offset: f64,
    depth: f64,
    lap: f64,
    age: f64,
    cover: f64,
}

impl Path {
    fn plan(
        p: Pose,
        f: Input,
        center: Point,
        size: f64,
        desktop: impl Fn(f64, f64) -> bool,
    ) -> Option<Self> {
        let (x, y) = center;
        let scale = p.scale as f64;
        let pad = 13. * scale;
        let b = f.bounds;
        let left = x - b.left - pad;
        let right = b.right - x - pad;
        let side = if right > left { 1. } else { -1. };
        // Compress the far side for icons in the first row / column.
        let reach = (size * 0.5 + 12. * scale).min(54. * scale);
        let far = left.min(right).min(reach);
        let across = (reach + far) * 0.5;
        let offset = (reach - far) * 0.5;
        let depth = (size * 0.18 + 9. * scale)
            .min(y - b.top - pad)
            .min(b.bottom - y - pad);
        let delta = (x - p.x, y - p.y);
        let distance = delta.0.hypot(delta.1);
        if far < 4. * scale
            || depth < 3. * scale
            || reach + 40. * scale > left.max(right)
            || distance < 8. * scale
            || size < 12. * scale
        {
            return None;
        }
        let bearing = delta.1.atan2(delta.0);
        let approach = Leg {
            start: p,
            delta,
            bearing,
            elapsed: 0.,
            turn: 0.25 + 0.18 * arc(p.spine, bearing).abs() + 0.28 * p.nap,
            duration: (distance / (85. * scale)).max(0.55),
            hop: 0.,
            curious: false,
            velocity: (0., 0.),
        };
        let path = Self {
            approach,
            center,
            size,
            side,
            across,
            offset,
            depth,
            lap: (TAU * across / (68. * scale)).clamp(2.3, 4.6),
            age: 0.,
            cover: 0.,
        };
        let gap = 20. * scale + 12. * f.dpi as f64;
        let safe = |x: f64, y: f64| (x - f.x as f64).hypot(y - f.y as f64) >= gap && desktop(x, y);
        // The full route must stay on the visible desktop. Never classify a
        // document, an Explorer folder or a covered icon as a hiding place.
        let n = (distance / (13. * scale)).ceil() as usize;
        if !(0..=n).all(|i| {
            let t = i as f64 / n as f64;
            safe(p.x + delta.0 * t, p.y + delta.1 * t)
        }) || !(0..16).all(|i| {
            let (x, y) = path.orbit(TAU * i as f64 / 16.);
            safe(x, y)
        }) || !(1..=6).all(|i| safe(x + side * (reach + 40. * scale) * i as f64 / 6., y))
        {
            return None;
        }
        Some(path)
    }

    fn orbit(&self, angle: f64) -> Point {
        let (sin, cos) = angle.sin_cos();
        let depth = if sin > 0. {
            self.depth.min(0.25 * self.size)
        } else {
            self.depth
        };
        (
            self.center.0 + self.side * (self.offset + self.across * cos),
            self.center.1 + depth * sin,
        )
    }

    fn advance(&mut self, p: &mut Pose, dt: f64) -> bool {
        let a = &mut self.approach;
        if a.elapsed < a.turn + a.duration {
            a.advance(p, dt);
            self.cover = ease(a.elapsed / 0.30);
            return false;
        }
        self.age += dt;
        let t = self.age;
        let scale = p.scale as f64;
        let peek = ease((t - PEEK) / 0.67);
        let u = ((t - TURN) / self.lap).clamp(0., 1.);
        let angle = TAU * ease(u);
        let leave = t - TURN - self.lap;
        let exit = ease(leave / 0.87);
        let (x, y) = self.orbit(angle);
        let x = self.center.0 + (x - self.center.0) * peek + self.side * exit * 40. * scale;
        let speed = (x - p.x).hypot(y - p.y) / (dt.max(1e-6) * scale);
        let crouch = ease(t / 0.4) * (1. - ease((t - 1.22) / 0.62));
        let glance = (PI * ((t - 0.56) / 1.33).clamp(0., 1.)).sin().powi(2) as f32;
        let outward = if self.side > 0. { 0. } else { PI };
        let tangent = (self.depth * angle.cos()).atan2(-self.side * self.across * angle.sin());
        let follow = ease((t - TURN + 0.41) / 0.5) * (1. - ease((leave + 0.29) / 0.42));
        let aim = outward + arc(outward, tangent) * follow;
        let steer = |from, to, rate: f64| from + arc(from, to) * (1. - (-rate * dt).exp());
        let face = steer(p.face, aim, 10.);
        let spine = steer(p.spine, face, 11.);
        let tail = steer(p.tail, spine, 8.);
        let done = leave >= 1.36;
        *p = Pose {
            x,
            y,
            face,
            spine,
            tail,
            speed,
            scale: p.scale,
            step: (p.step + TAU * cadence(speed) * dt).rem_euclid(TAU),
            run: gait_weight(speed),
            time: p.time + dt,
            pass_age: 1.,
            squash: 0.52 * crouch,
            ..Pose::default()
        };
        p.cat.head_tilt = self.side as f32 * 0.27 * glance;
        p.cat.tail_sweep = (0.31 * (t * 5.).sin() * (1. - exit) * ease(t / 0.42)) as f32;
        p.attention.eyes = (-0.64 * self.side as f32 * glance, -0.35 * glance);
        p.attention.head = (-0.35 * self.side as f32 * glance, -0.14 * glance);
        p.state = chase::state(p, false);
        self.cover = ease((0.43 - angle.sin()) / 0.42) * (1. - exit);
        done
    }

    fn mask(&self, item: Item, s: &mut PixmapMut<'_>, left: i32, top: i32) {
        if self.cover <= 0. {
            return;
        }
        // The shell gives us the item rectangle, never a glyph silhouette.
        // Inset the cutout to avoid leaving a halo above short folder icons.
        let center = (self.center.0, self.center.1 + 0.045 * self.size);
        cutout(
            s,
            left,
            top,
            center,
            (self.size, 0.80 * self.size),
            self.cover,
        );
        // Protect the text while hiding. The short foreground crossing
        // passes over both glyph and label so it never shears off the paws.
        let label = item.h as f64 - self.size;
        if label > 1. {
            let center = (self.center.0, item.y as f64 + self.size + label / 2.);
            cutout(s, left, top, center, (item.w as f64, label), self.cover);
        }
    }
}

// Soft rounded rectangle, clipped to the current overlay. Never modify the
// desktop. Scale all four premultiplied channels using the same factor.
fn cutout(s: &mut PixmapMut<'_>, left: i32, top: i32, center: Point, size: Point, opacity: f64) {
    let (cx, cy) = (
        (center.0 - left as f64) as f32,
        (center.1 - top as f64) as f32,
    );
    let (rx, ry) = (size.0 as f32 * 0.5, size.1 as f32 * 0.5);
    let radius = rx.min(ry) * 0.36;
    let feather = (radius * 0.53).max(1.5);
    let width = s.width() as usize;
    let x0 = (cx - rx).floor() as usize;
    let x1 = ((cx + rx).ceil() as usize).min(width);
    let y0 = (cy - ry).floor() as usize;
    let y1 = ((cy + ry).ceil() as usize).min(s.height() as usize);
    if x0 >= x1 || y0 >= y1 || opacity <= 0. {
        return;
    }
    let bytes = s.data_mut();
    for y in y0..y1 {
        let dy = (y as f32 + 0.5 - cy).abs() - ry + radius;
        for x in x0..x1 {
            let start = 4 * (y * width + x);
            if bytes[start + 3] == 0 {
                continue;
            }
            let dx = (x as f32 + 0.5 - cx).abs() - rx + radius;
            let d = if dx > 0. && dy > 0. {
                (dx * dx + dy * dy).sqrt()
            } else {
                dx.max(dy)
            };
            let fade = 1. - ((radius - d) / feather).clamp(0., 1.) * opacity as f32;
            for c in &mut bytes[start..start + 4] {
                *c = (*c as f32 * fade).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Bounds;

    fn sample() -> (Pose, Input) {
        (
            Pose {
                x: 150.,
                y: 96.,
                scale: 1.,
                ..Default::default()
            },
            Input {
                x: 222,
                y: 149,
                dpi: 1.,
                bounds: Bounds {
                    left: 0.,
                    top: 0.,
                    right: 1024.,
                    bottom: 768.,
                },
                ..Default::default()
            },
        )
    }

    #[test]
    fn first_column_and_corner_laps_are_continuous_across_refresh_rates() {
        let (p, f) = sample();
        let mut previous = None;
        for hz in [24, 60, 144, 240] {
            let dt = 1. / hz as f64;
            let mut pose = p;
            let mut path = Path::plan(p, f, (38., 27.), 48., |_, _| true).unwrap();
            let mut phases = [false; 4];
            let mut elapsed = 0.;
            loop {
                let old = pose;
                let done = path.advance(&mut pose, dt);
                elapsed += dt;
                let moved = (pose.x - old.x).hypot(pose.y - old.y);
                assert!(moved < 140. * dt, "{moved} at {hz} Hz");
                assert!(arc(old.spine, pose.spine).abs() < 14. * dt);
                assert!(pose.x >= 12.99 && pose.y >= 12.99 && elapsed < 13.);
                phases[0] |= pose.x == 38. && path.cover > 0.95 && pose.squash > 0.45;
                phases[1] |= pose.x > 63. && pose.cat.head_tilt.abs() > 0.12;
                phases[2] |= pose.y > 38. && path.cover < 0.04;
                phases[3] |= pose.y < 16. && path.cover > 0.98;
                if done {
                    break;
                }
            }
            assert!(phases.into_iter().all(|p| p), "{phases:?}");
            assert_eq!((pose.speed, pose.run, path.cover), (0., 0., 0.));
            if let Some((x, y, time)) = previous {
                assert_eq!((pose.x, pose.y), (x, y));
                assert!(f64::abs(elapsed - time) < 0.09);
            }
            previous = Some((pose.x, pose.y, elapsed));
        }
    }

    #[test]
    fn rejects_windows_cursor_and_hidden_icon() {
        let (p, mut f) = sample();
        let center = (38., 27.);
        assert!(Path::plan(p, f, center, 48., |_, _| false).is_none());
        assert!(Path::plan(p, f, center, 48., |x, _| !(82. ..=97.).contains(&x)).is_none());
        f.x = 40;
        f.y = 31;
        assert!(Path::plan(p, f, center, 48., |_, _| true).is_none());
    }

    #[test]
    fn mask_clips_and_preserves_premultiplication_on_negative_monitor() {
        let mut bytes = [40, 60, 128, 170].repeat(32 * 32);
        let mut image = PixmapMut::from_bytes(&mut bytes, 32, 32).unwrap();
        cutout(&mut image, -200, 180, (-199., 181.), (24., 21.), 0.5);
        cutout(&mut image, -200, 180, (-170., 208.), (24., 21.), 1.);
        cutout(&mut image, -200, 180, (-600., 208.), (24., 21.), 1.);
        assert_eq!(&bytes[0..4], &[20, 30, 64, 85]);
        assert_eq!(&bytes[4 * 528..4 * 529], &[40, 60, 128, 170]);
        assert_eq!(&bytes[4 * 1023..], &[0; 4]);
        assert!(bytes
            .chunks_exact(4)
            .all(|p| p[..3].iter().all(|&c| c <= p[3])));
    }
}
