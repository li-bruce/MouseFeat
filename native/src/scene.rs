use crate::{
    art::Art,
    control::{Action, Controls, Mode},
    media::Media,
    model::{Bounds, Options, Pet, Pose},
    motion::Motion,
    play::Play,
    reading,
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

pub(crate) fn data_root() -> PathBuf {
    env::var_os("MOUSEFEAT_DATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default()).join("MouseFeat")
        })
}
pub(crate) fn limited(path: &Path, max: usize) -> Option<Vec<u8>> {
    let f = File::open(path).ok()?;
    let n = f.metadata().ok()?.len();
    if n > max as u64 {
        return None;
    }
    let mut out = Vec::with_capacity(n as usize);
    f.take(max as u64 + 1).read_to_end(&mut out).ok()?;
    (out.len() <= max).then_some(out)
}
pub(crate) fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.encode_utf16().count() <= 32
        && !s.ends_with('.')
        && s.trim() == s
        && !s
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
}

enum Appearance {
    Shoal,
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

#[derive(Default)]
struct Rest {
    last: Option<(i32, i32)>,
    quiet: f64,
    cooldown: f64,
    checked: bool,
    advice: Option<reading::Advice>,
    blend: f64,
    target: Option<reading::Advice>,
}
impl Rest {
    fn apply(
        &mut self,
        f: Input,
        p: &mut Pose,
        dt: f64,
        enabled: bool,
        inspect: impl FnOnce(Input, &Pose) -> Option<reading::Advice>,
    ) {
        let pt = (f.x, f.y);
        let changed = self.last.replace(pt) != Some(pt) || f.down || f.clicks != 0 || f.wheel != 0;
        self.cooldown = (self.cooldown - dt).max(0.);
        if changed || !enabled {
            self.quiet = 0.;
            self.checked = false;
            self.advice = None;
        } else {
            self.quiet += dt;
            if !self.checked && self.quiet >= 0.65 && self.cooldown == 0. {
                self.checked = true;
                self.cooldown = 2.;
                self.advice = inspect(f, p);
                if self.advice.is_some() {
                    self.target = self.advice;
                }
            }
        }
        let Some(to) = self.target else { return };
        let want = if self.advice.is_some() { 1. } else { 0. };
        self.blend = want + (self.blend - want) * (-18. * dt).exp();
        if want == 0.
            && (self.blend < 0.002 || (p.x - to.x).hypot(p.y - to.y) > 240. * f.dpi as f64)
        {
            self.target = None;
            self.blend = 0.;
            return;
        }
        let t = self.blend * self.blend * (3. - 2. * self.blend);
        // A margin may be on the opposite side of the pointer. Approach it
        // along an arc so a straight handover never cuts across the hotspot.
        let (cx, cy) = (f.x as f64, f.y as f64);
        let (ax, ay) = (p.x - cx, p.y - cy);
        let (bx, by) = (to.x - cx, to.y - cy);
        let delta = (ax * by - ay * bx).atan2(ax * bx + ay * by);
        let radius = ax.hypot(ay) * (1. - t) + bx.hypot(by) * t;
        let (dy, dx) = (ay.atan2(ax) + t * delta).sin_cos();
        p.x = cx + radius * dx;
        p.y = cy + radius * dy;
        let angle = (f.y as f64 - p.y).atan2(f.x as f64 - p.x);
        for v in [&mut p.face, &mut p.spine, &mut p.tail] {
            let d = angle - *v;
            *v += d.sin().atan2(d.cos()) * t;
        }
    }
    fn opacity(&self) -> f64 {
        self.target
            .map(|to| 1. - (1. - to.alpha) * self.blend)
            .unwrap_or(1.)
    }
}
#[derive(Default)]
struct Interaction {
    tuned: Option<Options>,
    display: Play,
    mode: Mode,
    pointer: String,
    custom: Option<Media>,
    parked: bool,
    last: Option<Pose>,
    fixed: Option<Pose>,
    reading: bool,
    rest: Rest,
    action: Action,
    age: f64,
    sign: f64,
    serial: i32,
    chase: f64,
    stilled: f64,
}
impl Interaction {
    fn animate(&mut self, p: &mut Pose, dt: f64, duration: Option<f64>) {
        if self.action == Action::None {
            return;
        }
        let span = duration.unwrap_or(match self.action {
            Action::Click => 0.32,
            Action::Roll => 0.48,
            Action::Jump => 0.34,
            Action::Dizzy => 1.2,
            Action::Sleep => 2.3,
            _ => 0.92,
        });
        let u = (self.age / span).clamp(0., 1.);
        if u >= 1. {
            self.action = Action::None;
            return;
        }
        self.age += dt;
        let arc = (u * std::f64::consts::PI).sin();
        let weight = (arc * 3.).min(1.);
        p.cue = self.action.cue();
        p.event = self.serial;
        p.nap = 0.;
        p.dizzy = 0.;
        p.roll = 0.;
        p.tuck = 0.;
        p.grip = 0.;
        p.hit = 0.;
        match self.action {
            Action::Idle => p.run = 0.,
            Action::Walk | Action::Run => {
                let run = self.action == Action::Run;
                p.speed = if run { 270. } else { 85. };
                p.step = self.age * std::f64::consts::TAU * if run { 3. } else { 1.5 };
                p.run = weight * if run { 1. } else { 0.75 };
            }
            Action::Click => {
                p.hit = arc;
                p.paw = if self.serial & 1 == 0 { 1 } else { -1 };
            }
            Action::Drag => p.grip = weight,
            Action::Roll => {
                p.roll = self.sign * std::f64::consts::TAU * u * u * (3. - 2. * u);
                p.tuck = weight;
            }
            Action::Dizzy => p.dizzy = weight,
            Action::Sleep => {
                p.nap = weight;
                p.blink = weight;
            }
            Action::Jump => {
                p.lift = arc;
                p.y -= p.scale as f64 * 29. * arc;
                p.lean = self.sign * arc;
                p.squash = (u * std::f64::consts::TAU).sin().abs().powi(3) * 0.45;
            }
            _ => (),
        }
    }
}

// Never overwrite the ordinary pet's settings or apply a custom chase's
// settings to a different chase activated temporarily by a shortcut.
fn chase_options(opt: &Options, mode: Mode) -> Option<Options> {
    let (name, distance, response) = match mode {
        Mode::Laser => ("laser", 15, 18),
        Mode::Fish => ("fish", 6, 12),
        _ => return None,
    };
    let mut tuned = opt.clone();
    tuned.distance = distance;
    tuned.response = response;
    if opt.scene == name {
        if (0..=80).contains(&opt.scene_distance) {
            tuned.distance = opt.scene_distance;
        }
        if (0..=100).contains(&opt.scene_response) {
            tuned.response = opt.scene_response;
        }
    }
    Some(tuned)
}

pub struct Scene {
    play: Interaction,
    skin: Appearance,
    opt: Options,
    motion: Motion,
    guard: Guard,
}
impl Scene {
    pub fn load(c: &mut Controls, probe: bool) -> Self {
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
        Self::restore(&base, opt, c, probe)
    }
    fn restore(base: &Path, opt: Options, c: &mut Controls, probe: bool) -> Self {
        c.switch(match opt.scene.as_str() {
            "laser" if !probe => Mode::Laser,
            "fish" if !probe => Mode::Fish,
            _ => Mode::Off,
        });
        // Seed once. Cycling props while playing must survive subsequent frames.
        if c.mode != Mode::Off && matches!(opt.scene_pointer.as_str(), "wand" | "laser" | "bait") {
            c.pointer.clone_from(&opt.scene_pointer);
        }
        // A saved chase starts directly in its own skin. Defer decoding a
        // potentially large imported pet until the user returns to it.
        let skin = if c.mode == Mode::Off {
            Appearance::load(base, &opt.selected)
                .unwrap_or_else(|| Appearance::from_pet(CAT, "墨团").expect("embedded cat"))
        } else {
            Appearance::Shoal // Allocation-free until control selects the scene below.
        };
        let mut scene = Self::new(opt, skin);
        scene.control(c, probe);
        scene
    }
    fn new(opt: Options, skin: Appearance) -> Self {
        Self {
            opt,
            skin,
            play: Interaction::default(),
            motion: Motion::new(),
            guard: Guard {
                prev: None,
                alpha: 1.,
            },
        }
    }
    pub fn control(&mut self, c: &mut Controls, probe: bool) {
        if c.mode != self.play.mode {
            if matches!(c.mode, Mode::Laser | Mode::Fish)
                || matches!(self.play.mode, Mode::Laser | Mode::Fish)
            {
                self.skin = match c.mode {
                    Mode::Laser => Appearance::from_pet(CAT, "墨团").unwrap(),
                    Mode::Fish => Appearance::Shoal,
                    _ => Appearance::load(&data_root(), &self.opt.selected)
                        .unwrap_or_else(|| Appearance::from_pet(CAT, "墨团").unwrap()),
                };
            }
            self.play = Interaction {
                mode: c.mode,
                tuned: chase_options(&self.opt, c.mode),
                ..Default::default()
            };
            self.motion = Motion::new();
            self.guard = Guard {
                alpha: 1.,
                prev: None,
            };
        }
        let a = &mut self.play;
        if a.pointer != c.pointer {
            a.pointer.clone_from(&c.pointer);
            a.custom = c
                .pointer
                .strip_prefix("png:")
                .filter(|name| safe(name))
                .and_then(|name| {
                    let bytes = limited(
                        &data_root()
                            .join("Pointers")
                            .join(format!("prop-{name}.png")),
                        2 * 1024 * 1024,
                    )?;
                    Media::sticker(bytes).ok()
                });
        }
        a.reading = c.reading && c.mode == Mode::Off && !probe;
        a.parked = c.parked;
        if c.action != Action::None {
            let next = std::mem::take(&mut c.action);
            if next != a.action || a.age >= 0.11 {
                a.action = next;
                a.age = 0.;
                a.sign = c.sign;
                a.serial = a.serial.checked_sub(1).unwrap_or(-1);
            }
        }
    }
    pub fn has_pointer(&self) -> bool {
        self.play.mode != Mode::Off
            && (self.play.custom.is_some()
                || matches!(self.play.pointer.as_str(), "wand" | "laser" | "bait"))
    }
    pub fn draw_pointer(
        &mut self,
        s: &mut PixmapMut<'_>,
        f: Input,
        p: &Pose,
        dt: f64,
        left: i32,
        top: i32,
    ) -> u8 {
        s.data_mut().fill(0);
        let a = &mut self.play;
        if let Some(img) = a.custom.as_mut() {
            let mut pose = *p;
            pose.scale = f.dpi * 0.63;
            pose.roll = 0.;
            pose.dizzy = 0.;
            pose.lift = 0.;
            pose.squash = 0.;
            pose.nap = 0.;
            let dx = if f.x as f64 - f.bounds.left > 43. * f.dpi as f64 {
                -22.
            } else {
                22.
            };
            let dy = if f.y as f64 - f.bounds.top > 43. * f.dpi as f64 {
                -22.
            } else {
                22.
            };
            img.draw(
                s,
                &pose,
                (f.x - left) as f32 + dx * f.dpi,
                (f.y - top) as f32 + dy * f.dpi,
            );
        } else {
            a.display.pointer(s, &a.pointer, f, p, left, top, dt);
        }
        if f.down {
            145
        } else {
            255
        }
    }
    pub fn pose(&mut self, f: Input, dt: f64) -> Pose {
        let a = &mut self.play;
        let playing = a.mode != Mode::Off;
        let opt = a.tuned.as_ref().unwrap_or(&self.opt);
        if playing && (f.clicks != 0 || f.wheel != 0 || a.action != Action::None) {
            self.motion.wake();
        }
        let mut p = self.motion.advance(
            f.x as f64,
            f.y as f64,
            f.bounds,
            dt,
            f.dpi * self.opt.size as f32 / 100.,
            opt,
            if playing { 0 } else { f.clicks },
            if playing { 0 } else { f.wheel },
            f.down,
            false,
        );
        if a.reading || a.rest.target.is_some() {
            a.rest.apply(f, &mut p, dt, a.reading, reading::assess)
        } else {
            a.rest = Rest::default();
        }
        if a.parked {
            let fixed = a.fixed.get_or_insert_with(|| a.last.unwrap_or(p));
            p.x = fixed.x;
            p.y = fixed.y;
            p.face = fixed.face;
            p.spine = fixed.spine;
            p.tail = fixed.tail;
            p.run = 0.;
            p.speed = 0.;
            p.lift = 0.;
            p.squash = 0.;
            p.grip = 0.;
            p.dizzy = 0.;
            p.cue = None;
        } else {
            a.fixed = None;
            if a.mode == Mode::Laser && !f.down {
                // After a fast chase the cat briefly pounces when the dot stops.
                if p.speed > 245. {
                    a.chase = 0.5;
                    a.stilled = 0.;
                } else if a.chase > 0. {
                    a.chase -= dt;
                    if p.speed < 96. {
                        a.stilled += dt.min(0.05);
                    }
                    let u = (a.stilled / 0.32).min(1.);
                    let lunge = (u * std::f64::consts::PI).sin();
                    p.hit = p.hit.max(lunge);
                    p.x += (f.x as f64 - p.x) * lunge * 0.15;
                    p.y += (f.y as f64 - p.y) * lunge * 0.15;
                    p.lift = p.lift.max(lunge * 0.5);
                }
            }
        }
        let duration = match &self.skin {
            Appearance::Frames(m) => a.action.cue().and_then(|cue| m.duration(cue)),
            _ => None,
        };
        a.animate(&mut p, dt, duration);
        a.last = Some(p);
        p
    }
    pub fn extent(&self, scale: f32) -> i32 {
        // Pivot follows the head, not the pointer. Leave room for a long brush tail
        // and for a 90px diagonal sheet with an off-centre anchor.
        let reach = match self.skin {
            Appearance::Shoal => 112.,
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
        self.draw_actor(s, f, p, dt, left, top);
        (self.guard.protect(f, dt, p, s, left, top) as f64 * self.play.rest.opacity()).round() as u8
    }
    fn draw_actor(
        &mut self,
        s: &mut PixmapMut<'_>,
        f: Input,
        p: &Pose,
        dt: f64,
        left: i32,
        top: i32,
    ) {
        s.data_mut().fill(0);
        let (x, y) = ((p.x - left as f64) as f32, (p.y - top as f64) as f32);
        match &mut self.skin {
            Appearance::Vector(v) => v.draw(s, p, x, y, self.opt.outline),
            Appearance::Frames(v) => v.draw(s, p, x, y),
            Appearance::Shoal => self.play.display.fish(s, f, p, left, top, dt),
        }
    }
    pub fn hz(&self, p: &Pose, quiet: f64, refresh: u32) -> u32 {
        if self.play.action != Action::None
            && (quiet < 1.35 || !matches!(&self.skin,Appearance::Frames(m) if m.rate()>0))
        {
            return refresh;
        }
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
#[path = "scene/preview.rs"]
mod preview;

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Pixmap;

    #[test]
    fn one_local_sample_per_stop_and_no_polling_while_still() {
        let mut rest = Rest::default();
        let mut f = Input {
            dpi: 1.,
            x: 100,
            y: 200,
            ..Default::default()
        };
        let mut calls = 0;
        for frame in 0..950 {
            if frame == 60 {
                f.wheel = 1;
            } else {
                f.wheel = 0;
            }
            let mut p = Pose {
                x: 53.,
                y: 200.,
                ..Default::default()
            };
            rest.apply(f, &mut p, 1. / 60., frame < 900, |_, _| {
                calls += 1;
                Some(reading::Advice {
                    x: 147.,
                    y: 200.,
                    alpha: 1.,
                })
            });
            assert!((p.x - 100.).hypot(p.y - 200.) >= 46.99);
            if frame == 35 {
                assert_eq!(calls, 0)
            }
            if frame == 146 {
                assert_eq!(calls, 1)
            }
            if frame == 899 {
                assert!((p.x - 147.).abs() < 0.01)
            }
            if frame == 949 {
                assert_eq!(p.x, 53.)
            }
        }
        assert_eq!(calls, 2);
    }

    #[test]
    fn saved_scene_is_restored_only_on_apply_or_startup() {
        let mut c = Controls::default();
        let base = Path::new(".");
        for (name, mode, pointer, distance, response) in [
            ("laser", Mode::Laser, "laser", 15, 18),
            ("fish", Mode::Fish, "bait", 6, 12),
        ] {
            let saved = serde_json::json!({"Selected":"蓝羽","Scene":name});
            let opt: Options = serde_json::from_value(saved).unwrap();
            let mut scene = Scene::restore(base, opt.clone(), &mut c, false);
            assert_eq!((c.mode, c.pointer.as_str()), (mode, pointer));
            let tuned = scene.play.tuned.as_ref().unwrap();
            assert_eq!((tuned.distance, tuned.response), (distance, response));
            assert!(scene.has_pointer());
            assert!(matches!(
                (&scene.skin, mode),
                (Appearance::Vector(_), Mode::Laser) | (Appearance::Shoal, Mode::Fish)
            ));
            c.switch(Mode::Off);
            scene.control(&mut c, false);
            assert!(matches!(scene.skin, Appearance::Frames(_)));
            assert!(!scene.has_pointer() && scene.play.tuned.is_none());
            assert_eq!(scene.opt.scene, name);
            let probe = Scene::restore(base, opt, &mut c, true);
            assert!(matches!(probe.skin, Appearance::Frames(_)));
            assert_eq!(c.mode, Mode::Off);
        }
        for saved in [
            serde_json::json!({"Selected":"雪绒"}),
            serde_json::json!({"Selected":"雪绒","Scene":"unknown"}),
        ] {
            c.switch(Mode::Laser);
            let scene = Scene::restore(base, serde_json::from_value(saved).unwrap(), &mut c, false);
            assert_eq!(c.mode, Mode::Off);
            assert_eq!(scene.opt.selected, "雪绒");
        }
    }

    #[test]
    fn custom_chase_settings_are_local_and_pointer_can_still_cycle() {
        let mut c = Controls::default();
        for (name, pointer, distance, response, other, defaults) in [
            ("laser", "wand", 80, 0, Mode::Fish, (6, 12)),
            ("fish", "laser", 0, 100, Mode::Laser, (15, 18)),
            ("laser", "bait", 22, 48, Mode::Fish, (6, 12)),
        ] {
            let saved = serde_json::json!({
                "Scene": name, "SceneName": "自定义追逐", "ScenePointer": pointer,
                "SceneDistance": distance, "SceneResponse": response,
                "Distance": 19, "Response": 64
            });
            let opt: Options = serde_json::from_value(saved).unwrap();
            assert_eq!(opt.scene_name, "自定义追逐");
            let mut scene = Scene::restore(Path::new("."), opt, &mut c, false);
            assert_eq!(scene.play.pointer, pointer);
            let tuned = scene.play.tuned.as_ref().unwrap();
            assert_eq!((tuned.distance, tuned.response), (distance, response));
            c.cycle();
            for _ in 0..3 {
                scene.control(&mut c, false);
                assert_ne!(scene.play.pointer, pointer);
                assert_eq!(scene.play.pointer, c.pointer);
            }
            c.switch(other);
            scene.control(&mut c, false);
            let tuned = scene.play.tuned.as_ref().unwrap();
            assert_eq!((tuned.distance, tuned.response), defaults);
            c.switch(Mode::Off);
            scene.control(&mut c, false);
            assert!(scene.play.tuned.is_none());
            assert_eq!((scene.opt.distance, scene.opt.response), (19, 64));
        }
    }

    #[test]
    fn malformed_chase_settings_fall_back_per_field() {
        let mut c = Controls::default();
        for (distance, response, expected) in
            [(-1, 101, (6, 12)), (81, 33, (6, 33)), (49, -20, (49, 12))]
        {
            let opt = Options {
                scene: "fish".into(),
                scene_pointer: "png:custom".into(),
                scene_distance: distance,
                scene_response: response,
                ..Default::default()
            };
            let scene = Scene::restore(Path::new("."), opt, &mut c, false);
            let tuned = scene.play.tuned.as_ref().unwrap();
            assert_eq!((tuned.distance, tuned.response), expected);
            assert_eq!(scene.play.pointer, "bait");
        }
    }

    #[test]
    fn pin_then_restore_pet_and_clear_pending_effects() {
        let mut scene = Scene {
            skin: Appearance::load(Path::new("."), "蓝羽").unwrap(),
            opt: Options {
                selected: "蓝羽".into(),
                ..Default::default()
            },
            motion: Motion::new(),
            play: Interaction::default(),
            guard: Guard {
                alpha: 1.,
                prev: None,
            },
        };
        let mut c = Controls::default();
        let mut f = Input {
            dpi: 1.,
            x: 600,
            y: 400,
            bounds: Bounds {
                left: 0.,
                top: 0.,
                right: 1600.,
                bottom: 900.,
            },
            ..Default::default()
        };
        c.switch(Mode::Fish);
        scene.control(&mut c, false);
        assert!(matches!(scene.skin, Appearance::Shoal) && scene.has_pointer());
        let start = scene.pose(f, 1. / 60.);
        c.parked = true;
        scene.control(&mut c, false);
        f.x += 480;
        for _ in 0..120 {
            let p = scene.pose(f, 1. / 60.);
            assert_eq!((start.x, start.y), (p.x, p.y));
        }
        c.switch(Mode::Laser);
        scene.control(&mut c, false);
        assert!(matches!(scene.skin, Appearance::Vector(_)));
        c.action = Action::Roll;
        scene.control(&mut c, false);
        for _ in 0..5 {
            scene.pose(f, 1. / 60.);
        }
        assert!(scene.pose(f, 1. / 60.).roll.abs() > 0.);
        c.switch(Mode::Off);
        scene.control(&mut c, false);
        let p = scene.pose(f, 1. / 60.);
        assert!(matches!(scene.skin, Appearance::Frames(_)) && !scene.has_pointer());
        assert_eq!((p.roll, p.cue), (0., None));
        c.switch(Mode::Pet);
        c.action = Action::Run;
        scene.control(&mut c, false);
        for _ in 0..24 {
            assert_eq!(scene.pose(f, 1. / 60.).cue, Some("run"));
        }
        // 8 frames at 20 Hz have now elapsed.
        scene.pose(f, 1. / 60.);
        assert_eq!(scene.pose(f, 1. / 60.).cue, None);
    }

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
                    play: Interaction::default(),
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
            play: Interaction::default(),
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
