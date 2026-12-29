use crate::{
    art::Art,
    media::Media,
    model::{Bounds, Options, Pet, Pose},
    motion::Motion,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    env,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
use tiny_skia::{BlendMode, FillRule, Paint, PathBuilder, PixmapMut, Rect, Transform};

const CAT: &[u8] = include_bytes!("../../pets/cat.pet.json");
const FOX: &[u8] = include_bytes!("../../pets/fox.pet.json");
const RABBIT: &[u8] = include_bytes!("../../pets/rabbit.pet.json");
const BIRD: &[u8] = include_bytes!("../../examples/蓝羽.zip");

fn data_root() -> PathBuf {
    env::var_os("MOUSEFEAT_DATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default()).join("MouseFeat")
        })
}
fn limited(path: &Path, max: usize) -> Option<Vec<u8>> {
    let f = File::open(path).ok()?;
    let n = f.metadata().ok()?.len();
    if n > max as u64 {
        return None;
    }
    let mut out = Vec::with_capacity(n as usize);
    f.take(max as u64 + 1).read_to_end(&mut out).ok()?;
    (out.len() <= max).then_some(out)
}
fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.encode_utf16().count() <= 32
        && !s.ends_with('.')
        && s.trim() == s
        && !s
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
}

enum Appearance {
    Vector(Box<Art>),
    Frames(Media),
}
impl Appearance {
    fn from_pet(bytes: &[u8], name: &str) -> Option<Self> {
        let mut pet: Pet =
            serde_json::from_slice(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes)).ok()?;
        if pet.version != 1
            || pet.name != name
            || !(0.75..=1.3).contains(&pet.bulk)
            || !(0.6..=1.4).contains(&pet.tail_length)
            || ![&pet.body, &pet.belly, &pet.iris, &pet.inner]
                .iter()
                .all(|s| {
                    s.len() == 7
                        && s.starts_with('#')
                        && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
                })
        {
            return None;
        }
        if let Some(blob) = pet.animation.take().filter(|s| !s.is_empty()) {
            if blob.len() > 16 * 1024 * 1024 {
                return None;
            }
            let bytes = STANDARD.decode(blob.as_bytes()).ok()?;
            drop(blob);
            return Media::clips(&bytes).ok().map(Self::Frames);
        }
        if let Some(blob) = pet.image.take().filter(|s| !s.is_empty()) {
            let bytes = STANDARD.decode(blob.as_bytes()).ok()?;
            drop(blob);
            return Media::sticker(bytes).ok().map(Self::Frames);
        }
        Some(Self::Vector(Box::new(Art::new(&pet))))
    }
    fn load(base: &Path, name: &str) -> Option<Self> {
        match name {
            "墨团" => Self::from_pet(CAT, name),
            "枫糖" => Self::from_pet(FOX, name),
            "雪绒" => Self::from_pet(RABBIT, name),
            "蓝羽" => Media::clips(BIRD).ok().map(Self::Frames),
            _ if safe(name) => {
                let path = base.join("Pets").join(format!("pet-{name}.pet.json"));
                let raw = limited(&path, 17 * 1024 * 1024)?;
                Self::from_pet(&raw, name)
            }
            _ => None,
        }
    }
}

#[derive(Copy, Clone, Default)]
pub struct Input {
    pub x: i32,
    pub y: i32,
    pub dpi: f32,
    pub bounds: Bounds,
    pub clicks: i32,
    pub wheel: i32,
    pub down: bool,
}
#[derive(Default)]
struct Guard {
    prev: Option<(i32, i32)>,
    alpha: f64,
}
impl Guard {
    fn protect(
        &mut self,
        frame: Input,
        dt: f64,
        p: &Pose,
        surface: &mut PixmapMut<'_>,
        left: i32,
        top: i32,
    ) -> u8 {
        let (x, y) = self
            .prev
            .replace((frame.x, frame.y))
            .unwrap_or((frame.x, frame.y));
        let (dx, dy) = ((frame.x - x) as f64, (frame.y - y) as f64);
        let dist = (dx * dx + dy * dy).sqrt();
        let dt = dt.clamp(0.001, 0.1);
        let dpi = frame.dpi as f64;
        let mut ahead = (dist * 0.085 / dt).min(140. * dpi);
        let (ux, uy) = if dist == 0. {
            (0., 0.)
        } else {
            (dx / dist, dy / dist)
        };
        let (hx, hy) = (p.x - frame.x as f64, p.y - frame.y as f64);
        let t = (hx * ux + hy * uy).clamp(0., ahead);
        let nearest = ((hx - t * ux).powi(2) + (hy - t * uy).powi(2)).sqrt();
        let close = 1.
            - ((nearest - 16. * p.scale as f64 - 9. * dpi) / (11. * p.scale as f64)).clamp(0., 1.);
        let dragging = frame.down || p.grip > 0.2;
        let desired = if dragging {
            0.30
        } else {
            1. - (0.39 * p.lift).max(0.32 * close)
        };
        let delta = (desired - self.alpha)
            * (1. - (-dt * if desired < self.alpha { 34. } else { 23. }).exp());
        let limit = (dt * 6.8).min(0.14);
        self.alpha += delta.clamp(-limit, limit);
        if !dragging && p.pass_age < 0.065 {
            let h = ((p.pass_age - 0.025) / 0.040).clamp(0., 1.);
            ahead *= h * h * (3. - 2. * h);
        }
        // Do not allocate paths for the common case where the pointer and its entire
        // protection corridor lie beyond the small pet surface.
        let r = if frame.down { 22. } else { 15. } * frame.dpi;
        let (cx, cy) = ((frame.x - left) as f32, (frame.y - top) as f32);
        let (tx, ty) = ((ux * ahead) as f32, (uy * ahead) as f32);
        if cx.min(cx + tx) - r < surface.width() as f32
            && cy.min(cy + ty) - r < surface.height() as f32
            && cx.max(cx + tx) + r > 0.
            && cy.max(cy + ty) + r > 0.
        {
            let mut paint = Paint::default();
            paint.anti_alias = false;
            paint.blend_mode = BlendMode::Clear;
            if let Some(circle) = PathBuilder::from_circle(cx, cy, r) {
                surface.fill_path(
                    &circle,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
                if ahead > 0.5 {
                    let transform =
                        Transform::from_row(ux as f32, uy as f32, -uy as f32, ux as f32, cx, cy);
                    if let Some(rect) = Rect::from_xywh(0., -r, ahead as f32, 2. * r) {
                        surface.fill_rect(rect, &paint, transform, None);
                    }
                    surface.fill_path(
                        &circle,
                        &paint,
                        FillRule::Winding,
                        Transform::from_translate(tx, ty),
                        None,
                    );
                }
            }
        }
        (self.alpha * 255.).round() as u8
    }
}

pub struct Scene {
    skin: Appearance,
    opt: Options,
    motion: Motion,
    guard: Guard,
}
impl Scene {
    pub fn load() -> Self {
        let base = data_root();
        let mut opt: Options = limited(&base.join("options.json"), 4096)
            .and_then(|v| {
                serde_json::from_slice(v.strip_prefix(&[239, 187, 191]).unwrap_or(&v)).ok()
            })
            .unwrap_or_default();
        opt.size = opt.size.clamp(60, 200);
        opt.sleep = opt.sleep.clamp(3, 120);
        opt.response = opt.response.clamp(0, 100);
        opt.distance = opt.distance.clamp(0, 80);
        let skin = Appearance::load(&base, &opt.selected)
            .unwrap_or_else(|| Appearance::from_pet(CAT, "墨团").expect("embedded cat"));
        Self {
            opt,
            skin,
            motion: Motion::new(),
            guard: Guard {
                prev: None,
                alpha: 1.,
            },
        }
    }
    pub fn pose(&mut self, f: Input, dt: f64) -> Pose {
        self.motion.advance(
            f.x as f64,
            f.y as f64,
            f.bounds,
            dt,
            f.dpi * self.opt.size as f32 / 100.,
            &self.opt,
            f.clicks,
            f.wheel,
            f.down,
            false,
        )
    }
    pub fn extent(&self, scale: f32) -> i32 {
        // Pivot follows the head, not the pointer. Leave room for a long brush tail
        // and for a 90px diagonal sheet with an off-centre anchor.
        let reach = match self.skin {
            Appearance::Vector(_) => 108.,
            Appearance::Frames(_) => 130.,
        };
        2 * ((scale * reach).ceil() as i32 + 2).min(1024)
    }
    pub fn draw(
        &mut self,
        s: &mut PixmapMut<'_>,
        f: Input,
        p: &Pose,
        dt: f64,
        left: i32,
        top: i32,
    ) -> u8 {
        s.data_mut().fill(0);
        let (x, y) = ((p.x - left as f64) as f32, (p.y - top as f64) as f32);
        match &mut self.skin {
            Appearance::Vector(v) => v.draw(s, p, x, y, self.opt.outline),
            Appearance::Frames(v) => v.draw(s, p, x, y),
        }
        self.guard.protect(f, dt, p, s, left, top)
    }
    pub fn hz(&self, p: &Pose, quiet: f64, refresh: u32) -> u32 {
        if self.opt.economy && quiet > self.opt.sleep as f64 + 2.8 && p.nap > 0.999 {
            return 0;
        }
        if quiet < 1.35 || (0.005..0.99).contains(&p.nap) {
            return refresh;
        }
        let idle = match &self.skin {
            Appearance::Frames(v) if v.rate() > 0 => v.rate().clamp(6, 60),
            _ => {
                if self.opt.economy {
                    if p.nap > 0.99 {
                        10
                    } else {
                        18
                    }
                } else if p.nap > 0.99 {
                    15
                } else {
                    30
                }
            }
        };
        idle.min(refresh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Pixmap;

    fn private_bytes() -> usize {
        use windows_sys::Win32::System::{ProcessStatus::*, Threading::GetCurrentProcess};
        unsafe {
            let mut c: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
            c.cb = std::mem::size_of_val(&c) as u32;
            assert_ne!(
                K32GetProcessMemoryInfo(
                    GetCurrentProcess(),
                    std::ptr::addr_of_mut!(c).cast(),
                    c.cb
                ),
                0
            );
            c.PrivateUsage
        }
    }

    // Render transitions at full speed, repeatedly replacing the character cache.
    // Sample at identical points in every batch, after all the skins have dropped.
    #[test]
    #[ignore = "run alone with --release -- --ignored --nocapture"]
    fn repeated_switch_sleep_wake() {
        let mut samples = Vec::with_capacity(25);
        for batch in 0..25 {
            for name in ["墨团", "枫糖", "雪绒", "蓝羽"] {
                let mut scene = Scene {
                    opt: Options {
                        sleep: 3,
                        ..Default::default()
                    },
                    motion: Motion::new(),
                    skin: Appearance::load(Path::new("."), name).unwrap(),
                    guard: Guard {
                        alpha: 1.,
                        prev: None,
                    },
                };
                let side = scene.extent(1.25);
                let mut pixels = Pixmap::new(side as u32, side as u32).unwrap();
                let mut f = Input {
                    dpi: 1.25,
                    x: 700,
                    y: 500,
                    bounds: Bounds {
                        left: 0.,
                        top: 0.,
                        right: 1920.,
                        bottom: 1080.,
                    },
                    ..Default::default()
                };
                for i in 0..420 {
                    if i >= 360 {
                        f.x += if i < 390 { 16 } else { -16 };
                    }
                    let p = scene.pose(f, 1. / 60.);
                    let left = p.x.round() as i32 - side / 2;
                    let top = p.y.round() as i32 - side / 2;
                    let alpha = scene.draw(&mut pixels.as_mut(), f, &p, 1. / 60., left, top);
                    assert!(alpha > 0);
                    assert_eq!(
                        pixels
                            .pixel((f.x - left) as u32, (f.y - top) as u32)
                            .unwrap()
                            .alpha(),
                        0
                    );
                    if i == 359 {
                        assert!(p.nap > 0.999);
                    }
                    if i == 419 {
                        assert!(p.nap < 0.001);
                    }
                }
            }
            if batch > 0 {
                samples.push(private_bytes());
            }
        }
        println!(
            "42000 frames / 100 cycles. Post-warmup private KiB: first {}, peak {}, last {}",
            samples[0] / 1024,
            samples.iter().max().unwrap() / 1024,
            samples.last().unwrap() / 1024
        );
        assert!(samples.last().unwrap().saturating_sub(samples[0]) < 8 * 1024 * 1024);
    }

    #[test]
    fn authored_skin_and_economy_policy() {
        let base = Path::new(".");
        let mut s = Scene {
            skin: Appearance::load(base, "墨团").unwrap(),
            opt: Options::default(),
            motion: Motion::new(),
            guard: Guard::default(),
        };
        let mut p = Pose::default();
        assert_eq!(s.hz(&p, 0., 144), 144);
        assert_eq!(s.hz(&p, 2., 144), 18);
        p.nap = 0.5;
        assert_eq!(s.hz(&p, 13., 144), 144);
        p.nap = 1.;
        assert_eq!(s.hz(&p, 15., 144), 0);
        s.opt.economy = false;
        assert_eq!(s.hz(&p, 45., 144), 15);
        s.skin = Appearance::load(base, "蓝羽").unwrap();
        assert_eq!(s.hz(&Pose::default(), 2., 60), 8);
        let mut custom: serde_json::Value = serde_json::from_slice(CAT).unwrap();
        custom["Name"] = "试飞".into();
        custom["Animation"] = STANDARD.encode(BIRD).into();
        let saved = serde_json::to_vec(&custom).unwrap();
        assert!(matches!(
            Appearance::from_pet(&saved, "试飞"),
            Some(Appearance::Frames(_))
        ));
        assert!(Appearance::load(base, "../墨团").is_none());
    }

    #[test]
    fn cursor_and_predicted_corridor_are_clear_in_all_directions() {
        let mut pixels = Pixmap::new(320, 320).unwrap();
        let p = Pose {
            x: 160.,
            y: 160.,
            scale: 1.,
            pass_age: 1.,
            ..Default::default()
        };
        for i in 0..16 {
            let a = i as f64 * std::f64::consts::PI / 8.;
            let (dy, dx) = a.sin_cos();
            let mut guard = Guard {
                prev: Some((
                    160 - (dx * 24.).round() as i32,
                    160 - (dy * 24.).round() as i32,
                )),
                alpha: 1.,
            };
            for down in [false, true] {
                pixels.data_mut().fill(255);
                let frame = Input {
                    x: 160,
                    y: 160,
                    dpi: 1.,
                    down,
                    ..Default::default()
                };
                let opacity = guard.protect(frame, 1. / 60., &p, &mut pixels.as_mut(), 0, 0);
                assert!(opacity >= 196);
                let rad = if down { 20. } else { 13. };
                for r in [0., rad, 78.] {
                    let x = (160. + dx * r).round() as u32;
                    let y = (160. + dy * r).round() as u32;
                    assert_eq!(pixels.pixel(x, y).unwrap().alpha(), 0);
                }
                assert_eq!(pixels.pixel(0, 0).unwrap().alpha(), 255);
                guard.prev = Some((
                    160 - (dx * 24.).round() as i32,
                    160 - (dy * 24.).round() as i32,
                ));
            }
        }
    }
}
