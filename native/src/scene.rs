#[path = "scene/arrival.rs"]
mod arrival;
#[path = "scene/attention.rs"]
mod attention;
#[path = "scene/behavior.rs"]
mod behavior;
#[path = "scene/feline.rs"]
mod feline;
#[path = "scene/parking.rs"]
mod parking;
#[path = "scene/roam.rs"]
mod roam;
#[path = "scene/vault.rs"]
mod vault;
use crate::{
    art::Art,
    chase::{self, Effects},
    control::{Action, ChaseEvent, Controls, Mode, HOLD_SLOP},
    leisure::{self, Rules, Schedule},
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
use tiny_skia::PixmapMut;
#[path = "scene/corridor.rs"]
mod corridor;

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
    Model(Box<crate::volume::Volume>),
    Mesh(Box<crate::glb::Model>),
    Frames(Media),
}
impl Appearance {
    fn model(data: &str) -> Self {
        let mut model = Box::<crate::volume::Volume>::default();
        if !data.is_empty() {
            model.set_rig(data);
        }
        Self::Model(model)
    }
    fn is_cat(&self) -> bool {
        match self {
            Self::Model(_) => true,
            Self::Vector(art) => art.is_cat(),
            _ => false,
        }
    }
    fn with_coat(mut self, coat: Option<&Pet>) -> Self {
        if let (Self::Model(model), Some(pet)) = (&mut self, coat) {
            model.set_coat(pet);
        }
        self
    }
    fn selected(base: &Path, opt: &Options) -> Self {
        if opt.cat_3d && opt.full_cat && opt.selected == "黑炭" {
            return Self::model(&opt.cat_rig);
        }
        let custom = !opt.cat_rig.is_empty()
            && safe(&opt.selected)
            && !matches!(opt.selected.as_str(), "枫糖" | "雪绒" | "蓝羽");
        if opt.cat_3d && (opt.selected == "墨团" || custom) {
            let coat = if custom && opt.selected != "墨团" {
                let path = base
                    .join("Pets")
                    .join(format!("pet-{}.pet.json", opt.selected));
                // A portable profile can include a rig and painted layers.
                limited(&path, 512 * 1024)
                    .and_then(|v| {
                        serde_json::from_slice::<Pet>(
                            v.strip_prefix(&[239, 187, 191]).unwrap_or(&v),
                        )
                        .ok()
                    })
                    .filter(|p| p.version == 1 && p.name == opt.selected)
            } else {
                None
            };
            Self::model(&opt.cat_rig).with_coat(coat.as_ref())
        } else {
            Self::load(base, &opt.selected)
                .unwrap_or_else(|| Self::from_pet(CAT, "墨团").expect("embedded cat"))
        }
    }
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
        if let Some(blob) = pet.mesh.take().filter(|s| !s.is_empty()) {
            if blob.len() > 16 * 1024 * 1024
                || pet.image.as_deref().is_some_and(|v| !v.is_empty())
                || pet.animation.as_deref().is_some_and(|v| !v.is_empty())
            {
                return None;
            }
            let mapping = crate::model::Mapping::read(pet.mapping.as_deref()?).ok()?;
            let bytes = STANDARD.decode(blob.as_bytes()).ok()?;
            drop(blob);
            let model = crate::glb::Model::load(&bytes, &mapping.clips, mapping.yaw as f32).ok()?;
            return Some(Self::Mesh(Box::new(model)));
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
    fn clip_duration(&self, index: usize) -> Option<f64> {
        let state = *crate::model::STATES.get(leisure::FIRST + index)?;
        match self {
            Self::Mesh(m) => m.duration(state),
            Self::Frames(m) => m.duration(state),
            _ => None,
        }
    }
    fn free_length(&self, index: usize) -> f64 {
        self.clip_duration(index)
            .unwrap_or_else(|| leisure::duration(index))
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
struct Guard {
    prev: Option<(i32, i32)>,
    quiet: Option<(f64, f64)>,
    projection: (f64, f64),
    settling: bool,
    alpha: f64,
}
impl Default for Guard {
    fn default() -> Self {
        Self {
            prev: None,
            quiet: None,
            projection: (0., 0.),
            settling: false,
            alpha: 1.,
        }
    }
}
impl Guard {
    /// The previous transparent cutout still covers the actual hotspot
    /// with at least eight DIP to spare. No forecast is in flight here.
    fn covered(&self, f: Input) -> bool {
        self.quiet.is_some()
            && !self.settling
            && self.prev.is_some_and(|(x, y)| {
                (x as f64 - f.x as f64).hypot(y as f64 - f.y as f64) <= 7. * f.dpi as f64
            })
    }
    // Keep the real hotspot exact. Only extrapolate a filtered velocity:
    // one pixel at 240 Hz would otherwise punch a 20 px tunnel for one frame.
    fn forecast(&mut self, dx: f64, dy: f64, dt: f64, dpi: f64) -> (f64, f64, f64) {
        let ramp = |t: f64| {
            let u = t.clamp(0., 1.);
            u * u * (3. - 2. * u)
        };
        let distance = (dx * dx + dy * dy).sqrt();
        let travel = distance / dpi;
        // A real flick must protect its destination immediately. Require
        // both speed and travel so isolated high-refresh ticks stay quiet.
        let flick = ramp((travel - 2.) / 8.) * ramp((travel / dt - 380.) / 520.);
        let gain = 1. - (1. - flick) * (-32. * dt).exp();
        let factor = (0.085 / dt).min(140. * dpi / distance.max(0.001));
        let (x, y) = &mut self.projection;
        *x += (dx * factor - *x) * gain;
        *y += (dy * factor - *y) * gain;
        let length = (*x * *x + *y * *y).sqrt();
        if length <= 6. * dpi {
            return (0., 0., 0.);
        }
        let ahead = length.min(140. * dpi) * ramp((length / dpi - 6.) / 15.);
        (*x / length, *y / length, ahead)
    }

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
        let dt = dt.clamp(0.001, 0.1);
        let dpi = f64::from(frame.dpi).max(0.1);
        // The physical hotspot is always cleared. Hand tremor should
        // neither cut a projected tunnel nor pulse the whole pet's alpha.
        let (ux, uy, mut ahead) = if self.quiet.is_some() {
            self.projection = (0., 0.);
            (0., 0., 0.)
        } else {
            self.forecast(dx, dy, dt, dpi)
        };
        let (x, y) = self.quiet.unwrap_or((frame.x as f64, frame.y as f64));
        let (hx, hy) = (p.x - x, p.y - y);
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
        self.settling = (desired - self.alpha).abs() > 0.003;
        if cx.min(cx + tx) - r < surface.width() as f32
            && cy.min(cy + ty) - r < surface.height() as f32
            && cx.max(cx + tx) + r > 0.
            && cy.max(cy + ty) + r > 0.
        {
            self.settling |= ahead > 0.5;
            corridor::erase(surface, cx, cy, tx, ty, r);
        }
        (self.alpha * 255.).round() as u8
    }
}

#[derive(Default)]
struct Rest {
    // Last sampled anchor, never a screenshot or a history of user input.
    anchor: Option<(i32, i32)>,
    mouse: Option<(i32, i32)>,
    quiet_mouse: Option<(i32, i32)>,
    caret: Option<(i32, i32)>,
    caret_lost: bool,
    outside: f64,
    quiet: f64,
    cooldown: f64,
    checked: bool,
    target: Option<reading::Advice>,
    leap: Option<vault::Leap>,
    exiting: Option<(reading::Advice, f64)>,
    origin: Pose,
    last: Pose,
    elapsed: f64,
    flight: f64,
    // One shared turn through the landing, with the shoulders and tail
    // following the head. None during the approach.
    landing: Option<[f64; 4]>,
    turning: bool,
    bend: (f64, f64),
    velocity: (f64, f64),
    veil: f64,
}
impl Rest {
    fn caret(&mut self, point: Option<(i32, i32)>) {
        if point.is_none() || self.caret.is_none() {
            self.checked = false;
        }
        self.caret_lost = point.is_none() && self.caret.is_some() && self.target.is_some();
        self.caret = point;
    }

    fn animating(&self) -> bool {
        let goal = self.target.map_or(0., |advice| 1. - advice.alpha);
        self.leap.is_some()
            || self.exiting.is_some()
            || self.outside > 0.
            || self.elapsed < self.flight
            || self.turning
            || (self.veil - goal).abs() > 0.002
            // A single caret event must be enough to finish the short dwell
            // when an otherwise idle renderer has cancelled its sleep timer.
            || (self.caret.is_some() && self.target.is_none() && !self.checked)
    }

    fn resting_at_margin(&self) -> bool {
        // Briefly brushing the edge keeps the exit timer awake, but the
        // visible cat is still stationary until the paragraph is released.
        self.target.is_some_and(|site| site.alpha >= 1.)
            && self.elapsed >= self.flight
            && self.leap.is_none()
            && !self.turning
    }

    fn opacity(&self) -> f64 {
        (1. - self.veil) * self.leap.as_ref().map_or(1., vault::Leap::opacity)
    }

    fn draw_leap(&mut self, p: &mut Pose, f: Input, dt: f64) {
        if self.leap.as_mut().is_some_and(|leap| leap.draw(p, f, dt)) {
            self.leap = None;
        }
    }

    fn orient(&mut self, p: &mut Pose, heading: f64, goal: f64, dt: f64) {
        let wrap = |a: f64| a.sin().atan2(a.cos());
        let age = self.elapsed - self.flight + (0.24 * self.flight).min(0.32);
        if age < 0. {
            let steer = |a: f64, b: f64, rate: f64| {
                a + (wrap(b - a) * (1. - (-rate * dt).exp())).clamp(-9. * dt, 9. * dt)
            };
            p.face = steer(self.last.face, heading, 14.);
            p.spine = steer(self.last.spine, p.face, 10.);
            p.tail = steer(self.last.tail, p.spine, 6.4);
            return;
        }
        // The safe perch often faces back across the paragraph. Choose
        // the shoulder once, so a near-180° turn can't change direction
        // between joints or flip when a last subpixel step rounds to zero.
        let [head, spine, tail, end] = *self.landing.get_or_insert_with(|| {
            let head = self.last.face;
            let spine = head + wrap(self.last.spine - head);
            let tail = spine + wrap(self.last.tail - self.last.spine);
            [head, spine, tail, head + wrap(goal - head)]
        });
        let span = (end - head)
            .abs()
            .max((end - spine).abs())
            .max((end - tail).abs());
        let length = 0.18 + 0.16 * span;
        let turn = |from: f64, lag: f64| {
            let u = ((age - lag) / length).clamp(0., 1.);
            end + (from - end) * (1. - u * u * (3. - 2. * u))
        };
        p.face = turn(head, 0.);
        p.spine = turn(spine, 0.065);
        p.tail = turn(tail, 0.14);
        // Keep the display clock awake through the last visible movement.
        self.turning = span > 0. && age < length + 0.14;
    }

    // A cleared target hands its final visible pose back to the pursuit
    // controller. Never interpolate from the invisible companion at the mouse.
    fn release(&mut self, p: &mut Pose) -> bool {
        self.exiting = None;
        if let Some(leap) = &mut self.leap {
            leap.interrupt();
        }
        self.anchor = None;
        self.checked = false;
        self.quiet = 0.;
        self.flight = 0.;
        self.landing = None;
        self.turning = false;
        self.caret_lost = false;
        self.outside = 0.;
        if self.target.take().is_none() {
            return false;
        }
        // A hidden follower may have dodged, blinked or felt dizzy while
        // the visible pet was on the corner. Inherit only its clock.
        let time = p.time;
        *p = self.last;
        p.time = time;
        p.pass_age = 1.;
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn apply(
        &mut self,
        f: Input,
        p: &mut Pose,
        dt: f64,
        enabled: bool,
        chasing: bool,
        sleep: f64,
        inspect: impl FnOnce(Input, &Pose, bool) -> Option<reading::Advice>,
    ) -> bool {
        let dt = dt.clamp(0., 0.1);
        let dpi = f.dpi as f64;
        // Route around the real cursor, but debounce reading and caret
        // changes against the same stationary aim as the motion controller.
        let mouse = self.quiet_mouse.unwrap_or((f.x, f.y));
        let old = self.mouse.get_or_insert(mouse);
        let goal = self.target.map_or(0., |advice| 1. - advice.alpha);
        self.veil += (goal - self.veil) * (1. - (-16. * dt).exp());
        self.cooldown = (self.cooldown - dt).max(0.);
        if !enabled || f.down || f.clicks != 0 || f.wheel != 0 {
            self.caret = None;
            return self.release(p);
        }
        if (old.0 as f64 - mouse.0 as f64).hypot(old.1 as f64 - mouse.1 as f64) > dpi {
            *old = mouse;
            self.caret = None;
            self.caret_lost = false;
        }
        if self.caret.is_some_and(|(x, y)| {
            let b = f.bounds;
            !(b.left..b.right).contains(&(x as f64))
                || !(b.top..b.bottom).contains(&(y as f64))
                || (x as f64 - mouse.0 as f64).hypot(y as f64 - mouse.1 as f64) > 280. * dpi
        }) {
            self.caret = None;
        }
        let pt = self.caret.unwrap_or(mouse);
        let delta = self.anchor.map_or(f64::INFINITY, |(x, y)| {
            (pt.0 as f64 - x as f64).hypot(pt.1 as f64 - y as f64)
        });
        if let Some(to) = self.target {
            if (self.origin.scale - p.scale).abs() > 0.01
                || !(f.bounds.left..f.bounds.right).contains(&to.x)
                || !(f.bounds.top..f.bounds.bottom).contains(&to.y)
            {
                return self.release(p);
            }
            // A line can be detected up to 11 DIP outside its ink. Keep a
            // wider exit band, including at the chosen corner where the
            // cursor mask already protects the pointer. A brief brush of the
            // edge or a transient missing IME caret shouldn't restart pursuit.
            let near = |pad: f64| {
                delta <= pad * dpi || to.block.is_some_and(|b| b.contains(pt.0, pt.1, pad * dpi))
            };
            if near(16.) {
                self.outside = 0.;
            } else {
                self.outside += dt;
            }
            if self.outside >= 0.14 || (!self.caret_lost && !near(40.)) {
                let depart = self.elapsed >= self.flight
                    && self.caret.is_none()
                    && !self.caret_lost
                    && self.leap.is_none()
                    && to.block.is_some_and(|b| b.ink);
                let released = self.release(p);
                if depart {
                    self.leap = vault::Leap::depart(f, p, to);
                    if self.leap.is_none() {
                        // A high-polling mouse crosses the edge one pixel at
                        // a time. Give it a short lead before choosing a jump.
                        self.exiting = Some((to, 0.22));
                    }
                }
                return released;
            }
        } else {
            if let Some((to, left)) = self.exiting.take() {
                if left > dt && self.caret.is_none() && (self.origin.scale - p.scale).abs() < 0.01 {
                    self.leap = vault::Leap::depart(f, p, to);
                    if self.leap.is_none() {
                        self.exiting = Some((to, left - dt));
                    }
                }
            }
            // Tolerate hand tremor and slow motion into text. A native insertion
            // point shortens dwell, but key repeats cannot bypass the rate limit.
            let typing = self.caret.is_some();
            if delta > if typing { 48. * dpi } else { 11. * dpi } {
                self.anchor = Some(pt);
                self.quiet = 0.;
                self.checked = false;
            }
            self.quiet += dt;
            if self.checked
                || self.leap.is_some()
                || self.exiting.is_some()
                || self.cooldown > 0.
                || self.quiet < if typing { 0.05 } else { 0.25 }
                || chasing
                || p.speed > 105.
                || p.lift > 0.
                || p.tuck > 0.
                || p.dizzy > 0.
                || p.hit > 0.
            {
                return false;
            }
            self.checked = true;
            self.cooldown = 1.2;
            let input = Input {
                x: pt.0,
                y: pt.1,
                ..f
            };
            let Some(advice) = inspect(input, p, typing) else {
                return false;
            };
            let advice = advice.guard_cursor(f, p);
            self.target = Some(advice);
            self.anchor = Some(pt);
            self.origin = *p;
            self.elapsed = 0.;
            self.last = *p;
            let (dx, dy) = (advice.x - p.x, advice.y - p.y);
            let distance = dx.hypot(dy).max(0.001);
            let scale = p.scale.max(0.1) as f64;
            // Route around the hotspot. Only bend the path if a straight
            // walk to the margin would cut across the user's pointer.
            let (nx, ny) = (-dy / distance, dx / distance);
            let (mx, my) = (f.x as f64 - p.x, f.y as f64 - p.y);
            let across = nx * mx + ny * my;
            let along = (dx * mx + dy * my) / (distance * distance);
            let offset = if (0.0..1.0).contains(&along) {
                -(52. * scale - across.abs())
                    .max(0.)
                    .min(distance * 0.58)
                    .copysign(across)
            } else {
                0.
            };
            self.bend = (nx * offset, ny * offset);
            // Bound peak velocity even for a far corner or a large arc.
            let extent = if offset.abs() > 0. {
                std::f64::consts::PI * (distance * 0.5).max(offset.abs())
            } else {
                distance
            };
            self.flight = 0.25 + 1.5 * extent / (325. * scale);
            // A live insertion caret gets the quiet walk, even on a page
            // with enough real text and headroom for a leap.
            if !typing {
                if let Some(leap) = vault::Leap::approach(f, p, advice) {
                    self.bend = (0., 0.);
                    self.flight = leap.seconds(scale);
                    self.leap = Some(leap);
                }
            }
        }
        let to = self.target.unwrap();
        self.elapsed += if self.elapsed < self.flight || self.turning {
            dt.min(1. / 24.)
        } else {
            dt
        };
        let u = (self.elapsed / self.flight).min(1.);
        let t = u * u * (3. - 2. * u);
        let from = self.origin;
        let b = f.bounds;
        let pad = (24. * p.scale as f64).min((b.right - b.left).min(b.bottom - b.top) * 0.4);
        let (t, bend) = if self.bend != (0., 0.) {
            let (sin, cos) = (std::f64::consts::PI * t).sin_cos();
            (0.5 - 0.5 * cos, sin)
        } else {
            (t, 0.)
        };
        let at = |a: f64, z: f64, offset: f64, lo: f64, hi: f64| {
            if t >= 1. {
                return z;
            }
            (a + (z - a) * t + bend * offset)
                .clamp((lo + pad).min(a).min(z), (hi - pad).max(a).max(z))
        };
        p.x = at(from.x, to.x, self.bend.0, b.left, b.right);
        p.y = at(from.y, to.y, self.bend.1, b.top, b.bottom);
        // The end of the smoothstep is stationary even if the final
        // sample covers a fraction of a pixel.
        let (dx, dy) = if u >= 1. {
            (0., 0.)
        } else {
            (p.x - self.last.x, p.y - self.last.y)
        };
        let frame = dt.min(1. / 24.).max(0.0001);
        self.velocity = (dx / frame, dy / frame);
        let speed = dx.hypot(dy) / (frame * p.scale.max(0.1) as f64);
        // A slow first step already has a direction. Looking at the final
        // resting angle first and then at the path causes a double reversal.
        let heading = if (to.x - from.x).hypot(to.y - from.y) > 24. * p.scale as f64 && speed > 0. {
            dy.atan2(dx)
        } else {
            to.face
        };
        // A safe corner (or a fade in place) can coincide with the exact
        // current pose. Don't manufacture a turn or a wake-up in that case.
        let in_place = (to.x, to.y, to.face) == (from.x, from.y, from.face);
        if in_place {
            (p.face, p.spine, p.tail) = (from.face, from.spine, from.tail);
        } else {
            self.orient(p, heading, to.face, frame);
        }
        p.bank = self.last.bank * (-12. * frame).exp();
        // The invisible follower is still responding to the pointer. Its
        // acceleration and dodge clock must not animate the resting tail.
        let decay = (-10. * frame).exp() as f32;
        p.tail_load = self.last.tail_load * decay;
        p.tail_sway = self.last.tail_sway * decay;
        p.pass_age = 1.;
        p.speed = speed;
        p.run = crate::motion::gait_weight(speed);
        p.step = (self.last.step + std::f64::consts::TAU * crate::motion::cadence(speed) * frame)
            % std::f64::consts::TAU;
        p.grip = 0.;
        p.hit = 0.;
        p.lift = 0.;
        p.lean = 0.;
        p.squash = 0.;
        p.roll = 0.;
        p.tuck = 0.;
        p.dizzy = 0.;
        p.cue = None;
        // A new insertion point can move a sleeping pet without a mouse
        // wake-up. Uncurl from the visible pose before taking a full stride.
        let wake = (self.elapsed / 0.225).min(1.);
        let uncurl = if in_place && from.nap > 0. {
            from.nap + (1. - from.nap) * (self.elapsed / 1.1).min(1.)
        } else {
            from.nap * (1. - wake * wake * (3. - 2. * wake))
        };
        p.nap = uncurl.max(1. - (-4. * (self.elapsed - self.flight - sleep).max(0.)).exp());
        p.blink = p.nap.max(1. - (p.time % 4.71 - 2.16).abs() / 0.095);
        self.last = *p;
        false
    }
}
#[derive(Default)]
struct Interaction {
    tuned: Option<Options>,
    effects: Effects,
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
    arrival: arrival::Arrival,
}
impl Interaction {
    const SLEEP_SPAN: f64 = 2.3;

    fn animate(&mut self, p: &mut Pose, dt: f64, duration: Option<f64>) {
        if self.action == Action::None {
            return;
        }
        let free = self
            .action
            .cue()
            .and_then(leisure::slot)
            .map(|i| i - leisure::FIRST);
        let span = duration.unwrap_or_else(|| match self.action {
            Action::Click => 0.32,
            Action::Roll => 0.48,
            Action::Jump => 0.34,
            Action::Dizzy => 1.2,
            Action::Sleep => Self::SLEEP_SPAN,
            _ => free.map(leisure::duration).unwrap_or(0.92),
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
        if let Some(index) = free {
            // Manual and random versions use the same authored clock or
            // the same procedural fallback. Neither moves the anchor.
            leisure::perform(p, index, u, duration.is_some());
            p.cue = self.action.cue();
            return;
        }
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
    // Temporary shortcuts must not inherit another pet's calibrated radius.
    tuned.quiet_radius = 18;
    if opt.scene == name {
        tuned.quiet_radius = opt.scene_quiet_radius.clamp(4, 48);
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
    touch: behavior::Player,
    touch_enabled: bool,
    outings: roam::Outings,
    play: Interaction,
    skin: Appearance,
    leisure: Schedule,
    release: leisure::Release,
    cat: feline::Performance,
    tracking: attention::Tracker,
    /// Capture the target once when the user leaves the pet to itself.
    /// The live pointer is still supplied to the compositor's safety mask.
    pinned_input: Option<Input>,
    last_cursor: Option<(i32, i32)>,
    opt: Options,
    motion: Motion,
    guard: Guard,
}
impl Scene {
    pub fn load(c: &mut Controls, probe: bool) -> Self {
        let mut scene = Self::load_at(&data_root(), c, probe);
        // The editor and synthetic benchmarks never inspect the desktop.
        scene.outings.enabled = !probe;
        scene
    }
    fn load_at(base: &Path, c: &mut Controls, probe: bool) -> Self {
        let path = base.join("options.json");
        let mut opt = limited(&path, 128 * 1024)
            .and_then(|v| Options::read(v.strip_prefix(&[239, 187, 191]).unwrap_or(&v)))
            // New profiles start with the full 3D cat. Keep missing fields
            // in older personal profiles compatible with the old renderer.
            .unwrap_or_else(|| if path.exists() { Options::default() } else { Options::black_cat() });
        opt.upgrade_laser();
        opt.size = opt.size.clamp(60, 200);
        opt.sleep = opt.sleep.clamp(3, 120);
        opt.response = opt.response.clamp(0, 100);
        opt.distance = opt.distance.clamp(0, 80);
        opt.quiet_radius = opt.quiet_radius.clamp(4, 48);
        let touch = behavior::Player::load(base, &mut opt, probe);
        let mut scene = Self::restore(base, opt, c, probe);
        scene.touch = touch;
        scene
    }
    fn restore(base: &Path, opt: Options, c: &mut Controls, probe: bool) -> Self {
        c.bind_project(&opt.scene, &opt.bindings, &opt.scene_pointer);
        c.switch(match opt.scene.as_str() {
            _ if probe || opt.startup_mode == "off" => Mode::Off,
            "laser" => Mode::Laser,
            "fish" => Mode::Fish,
            "" if opt.chase_play || opt.startup_mode == "on" => Mode::Pet,
            _ => Mode::Off,
        });
        c.freestyle = !probe && opt.free_mode == 2;
        // A saved chase starts directly in its own skin. Defer decoding a
        // potentially large imported pet until the user returns to it.
        let skin = if matches!(c.mode, Mode::Off | Mode::Pet) {
            Appearance::selected(base, &opt)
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
            outings: Default::default(),
            touch: Default::default(),
            touch_enabled: false,
            leisure: Schedule::default(),
            release: leisure::Release::default(),
            cat: Default::default(),
            tracking: Default::default(),
            pinned_input: None,
            last_cursor: None,
            play: Interaction::default(),
            motion: Motion::new(),
            guard: Guard::default(),
        }
    }
    pub fn control(&mut self, c: &mut Controls, probe: bool) {
        let parked = c.fixed();
        if self.play.parked != parked || c.mode != self.play.mode {
            self.cancel_touch();
            self.outings.reset();
            self.leisure.cancel();
            self.play.arrival.clear();
            self.pinned_input = None;
            self.play.action = Action::None;
            if parked {
                self.play.rest = Rest::default();
                if let Some(last) = &mut self.play.last {
                    self.cat.capture(last);
                }
            }
            self.cat = Default::default();
        }
        if c.mode != self.play.mode {
            self.tracking = Default::default();
            self.release = leisure::Release::default();
            let continuity = self.play.last.or(self.play.fixed);
            if matches!(c.mode, Mode::Laser | Mode::Fish)
                || matches!(self.play.mode, Mode::Laser | Mode::Fish)
            {
                self.skin = match c.mode {
                    Mode::Laser if self.opt.cat_3d => Appearance::model(&self.opt.cat_rig),
                    Mode::Laser => Appearance::from_pet(CAT, "墨团").unwrap(),
                    Mode::Fish => Appearance::Shoal,
                    _ => Appearance::selected(&data_root(), &self.opt),
                };
            }
            self.play = Interaction {
                last: continuity,
                mode: c.mode,
                tuned: chase_options(&self.opt, c.mode),
                ..Default::default()
            };
            self.motion = Motion::new();
            if let Some(pose) = continuity {
                self.motion.resume_from(pose);
            }
            self.guard = Guard::default();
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
        a.reading = c.reading && !probe && !parked;
        if a.parked && !parked {
            if let Some(fixed) = a.fixed.take() {
                self.motion.resume_from(a.last.unwrap_or(fixed));
            }
        }
        a.parked = parked;
        if parked {
            a.effects = Effects::default();
            c.action = Action::None;
        }
        let event = std::mem::take(&mut c.chase_event);
        if event != ChaseEvent::None && !parked && c.mode != Mode::Off {
            a.effects.start(event, a.last);
            a.action = Action::None;
            a.arrival.clear();
            c.action = Action::None;
        }
        if c.action != Action::None && !a.effects.crossing() {
            let next = std::mem::take(&mut c.action);
            if next != a.action || a.age >= 0.11 {
                a.action = next;
                a.age = 0.;
                a.sign = c.sign;
                a.serial = a.serial.checked_sub(1).unwrap_or(-1);
            }
        }
    }
    pub fn chase_rules(&self) -> Option<(bool, u8)> {
        let a = &self.play;
        if a.mode == Mode::Off
            || self.outings.away()
            || a.parked
            || a.rest.target.is_some()
            || a.effects.crossing()
            || !(self.motion.chasing() || a.last.is_some_and(|p| p.speed > 120.))
        {
            return None;
        }
        chase::rules(&self.opt)
    }
    pub fn resume(&mut self) {
        self.outings.reset();
        self.tracking = Default::default();
        self.leisure.cancel();
        self.play.arrival.clear();
        self.release = leisure::Release::default();
        self.cat = Default::default();
        self.play.effects = Effects::default();
        if !self.play.parked {
            if let Some(pose) = self.play.last {
                self.motion.resume_from(pose);
                self.play.rest = Rest::default();
            }
        }
    }
    pub fn has_pointer(&self) -> bool {
        !self.play.parked
            && self.play.mode != Mode::Off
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
    fn leave_paragraph(&mut self) {
        let rest = &mut self.play.rest;
        let mut visible = rest.last;
        if rest.release(&mut visible) {
            self.motion.leave_path(visible, rest.velocity);
        }
    }
    pub fn caret(&mut self, point: Option<(i32, i32)>, foreground_changed: bool) {
        if self.play.reading {
            // Different windows can have identical caret geometry. An old
            // paragraph never establishes a safe location in a new window.
            if foreground_changed {
                self.leave_paragraph();
                self.play.rest.mouse = None;
                self.play.rest.caret = None;
            }
            self.play.rest.caret(point);
        }
    }
    pub fn next_free_action(&self) -> Option<f64> {
        match (self.leisure.deadline(), self.outings.deadline()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
    /// The independent, absolute schedule continues across a suspended
    /// renderer. Motion only advances by a bounded step on the wake frame.
    pub fn resident_pose(&mut self, input: Input, dt: f64, now: f64, active: bool) -> Pose {
        let excursion = self.outing_pose(input, dt, now, active);
        let mut p = excursion.unwrap_or_else(|| self.pose(input, dt));
        self.poll_hello(now, input.down || input.wheel != 0 || input.clicks != 0);
        if self.touch_busy() {
            if input.down || input.wheel != 0 || input.clicks != 0 || self.play.parked
                || self.play.rest.animating() || self.motion.chasing() {
                self.cancel_touch();
            } else if self.touch.apply(&mut p, dt) {
                return p;
            }
        }
        let a = &self.play;
        let point = (input.x, input.y);
        let moved = self
            .last_cursor
            .replace(point)
            .is_some_and(|old| old != point);
        // A quiet paragraph corner is a valid rest site. The hidden
        // follower and insertion caret may keep moving while the cat stays
        // there. Keep a faded cat still when no clear corner was available.
        let resting = if excursion.is_some() {
            !self.outings.walking()
        } else {
            match a.rest.target {
                Some(_) => a.rest.resting_at_margin(),
                None => {
                    !active
                        && (!moved || self.motion.settled())
                        && !a.rest.animating()
                        && !self.motion.chasing()
                        && !a.arrival.pending()
                }
            }
        };
        let may_play = a.parked
            || (self.opt.free_mode == 1
                && resting
                && !input.down
                && a.action == Action::None
                && !self.cat.active()
                && !a.effects.busy()
                && p.speed < 8.);
        let cat = self.skin.is_cat();
        let local = excursion.is_none()
            && !a.parked
            && a.rest.target.is_none()
            && !a.rest.animating()
            && !a.effects.busy()
            && !self.cat.active()
            && !input.down
            && input.clicks == 0
            && input.wheel == 0;
        if !may_play {
            self.leisure.cancel();
            self.release.settle(&mut p, now);
        } else if let Some((index, phase)) = self.leisure.sample(
            now,
            Rules::from_options(&self.opt, a.parked, cat),
            local && p.nap == 0. && self.motion.settled() && self.motion.quiet_radius() > 0.,
            |i| self.skin.free_length(i),
        ) {
            let authored = self.skin.clip_duration(index).is_some();
            if !authored {
                self.release.remember(index, phase, now);
            }
            leisure::perform(&mut p, index, phase, authored);
        } else {
            self.release.settle(&mut p, now);
        }
        if cat {
            // The attention layer owns its own fade. In particular, the
            // end of a focus clip must not make a live gaze dip and return.
            self.tracking.apply(
                &mut p,
                &self.motion,
                (input.x as f64, input.y as f64),
                input.dpi,
                local,
                dt,
            );
        }
        p
    }
    pub fn pose(&mut self, f: Input, dt: f64) -> Pose {
        if self.play.parked {
            return self.parked_pose(f, dt);
        }
        if self.play.rest.target.is_some() && (f.down || f.clicks != 0 || f.wheel != 0) {
            // Reset pursuit before consuming the event so the first click or
            // roll survives the transition out of a paragraph.
            self.leave_paragraph();
        }
        let a = &mut self.play;
        let playing = a.mode != Mode::Off;
        let opt = a.tuned.as_ref().unwrap_or(&self.opt);
        let cat = self.skin.is_cat();
        if (playing || (cat && opt.gestures))
            && (f.clicks != 0 || f.wheel != 0 || a.action != Action::None)
        {
            self.motion.wake();
        }
        let boost = a.effects.speed(dt);
        self.motion
            .set_boost(boost * self.opt.boost_percent.clamp(0, 70) as f64 / 100.);
        let mut p = self.motion.advance(
            f.x as f64,
            f.y as f64,
            f.bounds,
            dt,
            f.dpi * self.opt.size as f32 / 100.,
            opt,
            if playing || cat { 0 } else { f.clicks },
            if playing || cat { 0 } else { f.wheel },
            f.down,
            false,
        );
        p.boost = boost;
        p.portal = 0.;
        p.gate = 0.;
        if a.effects.crossing() {
            self.cat = Default::default();
            a.effects.warp(&mut p, f, opt, dt, &mut self.motion);
            a.last = Some(p);
            return p;
        }
        let aim = self
            .motion
            .quiet_target(f.x as f64, f.y as f64)
            .map(|(x, y)| (x.round() as i32, y.round() as i32));
        if a.reading || a.rest.target.is_some() || a.rest.animating() {
            a.rest.quiet_mouse = aim;
            let enabled = a.reading
                && a.action == Action::None
                && !self.cat.active()
                && f.wheel == 0
                && f.clicks == 0;
            if a.rest.apply(
                f,
                &mut p,
                dt,
                enabled,
                self.motion.chasing(),
                opt.sleep as f64,
                reading::assess,
            ) {
                self.motion.leave_path(p, a.rest.velocity);
            }
            // Only the ground tangent is handed to the pursuit controller.
            a.rest.draw_leap(&mut p, f, dt);
        } else {
            a.rest = Rest::default();
        }
        // A cat never enters the generic screen-space spin. Keep the
        // displayed offsets out of a.last, which owns the pin/resume anchor.
        let mut request = None;
        if cat {
            if matches!(a.action, Action::Roll | Action::Click) {
                request = Some((std::mem::take(&mut a.action), a.sign));
            } else if !playing && opt.gestures {
                if f.wheel != 0 {
                    request = Some((Action::Roll, f.wheel.signum() as f64));
                } else if f.clicks > 0 {
                    request = Some((Action::Click, 1.));
                }
            }
        }
        let duration = match &self.skin {
            Appearance::Mesh(m) => a.action.cue().and_then(|cue| m.duration(cue)),
            Appearance::Frames(m) => a.action.cue().and_then(|cue| m.duration(cue)),
            _ => None,
        };
        // Mirror the sleep envelope on early movement, or leave the
        // plateau via its last quarter second. Even a just-started nap
        // must never jump to a fully curled pose on the first drag frame.
        if cat && a.action == Action::Sleep && self.motion.moved_while_held(HOLD_SLOP.into()) {
            let span = Interaction::SLEEP_SPAN;
            a.age = a.age.max(span - a.age.min(0.25));
        }
        a.animate(&mut p, dt, duration);
        p.state = chase::state(&p, a.rest.target.is_none() && self.motion.chasing());
        a.last = Some(Pose {
            attention: Default::default(),
            ..p
        });
        if cat {
            let busy = self.motion.chasing()
                || a.rest.leap.is_some()
                || p.speed > 68.
                || p.run > 0.52
                || p.lift > 0.1
                || p.grip > 0.15
                || a.effects.busy()
                || a.action != Action::None
                || a.rest.target.is_some();
            // Do not let a drag, dodging the pointer or a text detour
            // count as catching the mouse. A new chase can start while
            // the previous gesture is still easing out.
            if f.down
                || f.clicks != 0
                || f.wheel != 0
                || request.is_some()
                || a.action != Action::None
                || p.grip > 0.02
            {
                a.arrival.interrupt(self.motion.chasing());
            } else if a.rest.target.is_some()
                || a.rest.leap.is_some()
                || a.rest.exiting.is_some()
                || p.lift > 0.01
                || p.dizzy > 0.
                || (!self.motion.chasing() && (self.cat.active() || a.effects.busy()))
            {
                a.arrival.clear();
            } else if let Some(trick) = a.arrival.sample(&self.motion, &p, &self.opt, dt) {
                let (x, y) = aim.unwrap_or((f.x, f.y));
                self.cat.arrive(trick, &p, Input { x, y, ..f });
            }
            let busy = busy || (self.cat.automatic() && (f.down || p.speed > 24. || p.dizzy > 0.));
            self.cat.advance(&mut p, request, busy, dt);
        }
        p
    }
    pub fn extent(&self, scale: f32) -> i32 {
        // Pivot follows the head, not the pointer. Leave room for a long brush tail
        // and for a 90px diagonal sheet with an off-centre anchor.
        let reach = match self.skin {
            Appearance::Shoal => 112.,
            Appearance::Model(_) | Appearance::Vector(_) => 108.,
            Appearance::Mesh(_) | Appearance::Frames(_) => 130.,
        };
        2 * ((scale * reach).ceil() as i32 + 2).min(1024)
    }
    pub fn quiet_pointer(&self, f: Input) -> bool {
        !self.play.parked
            && !f.down
            && f.clicks == 0
            && f.wheel == 0
            && self.motion.quiet_radius() > 0.
            && self.motion.quiet_target(f.x as f64, f.y as f64).is_some()
    }
    pub fn can_hold_frame(&self, f: Input) -> bool {
        !self.outings.away()
            && !self.has_pointer()
            && self.guard.covered(f)
            && self.motion.in_quiet_core(f.x as f64, f.y as f64)
            && !self.motion.quiet_pending()
    }
    pub fn resolving_boundary(&self) -> bool {
        !self.play.parked && (self.motion.quiet_pending() || self.outings.pending_exit())
    }
    /// Raw mouse traffic outside the pinned overlay cannot change pixels.
    /// Always allow one last repaint to erase a previous cursor cutout.
    pub fn pin_mask_changed(&self, x: i32, y: i32) -> bool {
        if self.guard.prev == Some((x, y)) {
            return false;
        }
        let Some(p) = self.play.last else { return true };
        let r =
            self.extent(p.scale) as f64 / 2. + 24. * self.pinned_input.map_or(1., |f| f.dpi as f64);
        let near = |(x, y): (i32, i32)| (p.x - x as f64).abs() <= r && (p.y - y as f64).abs() <= r;
        near((x, y)) || self.guard.prev.is_some_and(near)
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
        self.guard.quiet = if self.play.parked {
            None
        } else {
            self.motion.quiet_target(f.x as f64, f.y as f64)
        };
        // School steering also consumes the pointer. Keep the bait and
        // safety mask at the physical position, just as for a single pet.
        let actor_input = self.guard.quiet.map_or(f, |(x, y)| Input {
            x: x.round() as i32,
            y: y.round() as i32,
            ..f
        });
        self.draw_actor(s, actor_input, p, dt, left, top);
        self.outings.mask_icon(s, left, top);
        if self.touch_enabled && self.allows_touch() {
            self.guard.settling = false;
            return (255. * self.play.rest.opacity()).round() as u8;
        }
        let mut mask = f;
        if self.play.parked {
            // Far-away drags must neither dim nor steer a resting animal.
            let radius = (s.width() as i32 / 2 + (22. * f.dpi).ceil() as i32) as f64;
            if (p.x - f.x as f64).abs() > radius || (p.y - f.y as f64).abs() > radius {
                self.guard.prev = Some((f.x, f.y));
                self.guard.projection = (0., 0.);
                // Do not flash from a dimmed silhouette to full opacity
                // when a fast pointer leaves the overlay in one sample.
                if self.guard.alpha >= 0.997 {
                    self.guard.settling = false;
                    self.guard.alpha = 1.;
                    return 255;
                }
            }
            mask.down = false;
        }
        // A text jump fades only over the lettering. The pointer corridor
        // still applies once the cat has cleared the paragraph.
        let mut guard_pose;
        let guarded = if self.play.rest.leap.is_some() || self.cat.automatic() {
            guard_pose = *p;
            guard_pose.lift = 0.;
            &guard_pose
        } else {
            p
        };
        (self.guard.protect(mask, dt, guarded, s, left, top) as f64 * self.play.rest.opacity())
            .round() as u8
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
        chase::draw(s, p, x, y);
        if p.portal >= 0.96 {
            return;
        }
        let mut actor = *p;
        actor.scale *= 1. - p.portal as f32;
        if actor.grip > 0. && self.skin.is_cat() {
            feline::follow_drag(&mut actor, self.motion.chasing());
        }
        let p = &actor;
        match &mut self.skin {
            Appearance::Mesh(v) => v.draw(s, p, x, y, self.opt.outline),
            Appearance::Model(v) if self.opt.full_cat => v.draw(s, &p.heitan(), x, y, self.opt.outline),
            Appearance::Model(v) => v.draw(s, p, x, y, self.opt.outline),
            Appearance::Vector(v) => v.draw(s, p, x, y, self.opt.outline),
            Appearance::Frames(v) => v.draw(s, p, x, y),
            Appearance::Shoal => {
                self.play
                    .display
                    .fish(s, self.pinned_input.unwrap_or(f), p, left, top, dt)
            }
        }
        if p.cat.ball > 0. {
            feline::draw_ball(s, p, x, y);
        }
    }
    pub fn uses_mesh(&self) -> bool {
        matches!(self.skin, Appearance::Mesh(_))
    }
    /// The scene requests a cadence. The resident applies the measured CPU
    /// and compositor budget separately, even during high-rate raw input.
    pub fn hz(&self, p: &Pose, quiet: f64, refresh: u32) -> u32 {
        // Finish retracting a visible cursor cutout before a sleeping or
        // parked cat stops drawing. Distant pointer motion stays cheap.
        if self.guard.settling || self.tracking.moving() || self.outings.walking() {
            return refresh;
        }
        if self.touch_busy() || self.leisure.playing() {
            if let Appearance::Frames(m) = &self.skin {
                if m.playing_free_clip() {
                    return m.rate().clamp(6, 60).min(refresh);
                }
            }
            return refresh;
        }
        if self.cat.active()
            || (p.cue.is_some() && self.skin.is_cat())
            || self.play.arrival.pending()
            || self.release.playing()
            || (!self.roaming() && self.play.rest.animating())
            || self.play.effects.busy()
        {
            return refresh;
        }
        let perched = self.play.rest.target.is_some() && !self.has_pointer();
        if !perched && !self.play.parked && self.motion.chasing() {
            return refresh;
        }
        if self.play.action != Action::None
            && (quiet < 1.35 || !matches!(&self.skin,Appearance::Frames(m) if m.rate()>0))
        {
            return refresh;
        }
        if self.opt.economy && quiet > self.opt.sleep as f64 + 2.8 && p.nap > 0.999 {
            return 0;
        }
        if (!perched && quiet < 1.35) || (0.005..0.99).contains(&p.nap) {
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
#[path = "scene/arrival_tests.rs"]
mod arrival_tests;
#[cfg(test)]
#[path = "scene/commands.rs"]
mod commands;
#[cfg(test)]
#[path = "scene/feline_tests.rs"]
mod feline_tests;
#[cfg(test)]
#[path = "scene/leisure_tests.rs"]
mod leisure_tests;
#[cfg(test)]
#[path = "scene/mesh_tests.rs"]
mod mesh_tests;
#[cfg(test)]
#[path = "scene/preview.rs"]
mod preview;
#[cfg(test)]
#[path = "scene/reading_tests.rs"]
mod reading_tests;
#[cfg(test)]
#[path = "scene/settle_tests.rs"]
mod settle_tests;
#[cfg(test)]
#[path = "scene/vault_reel.rs"]
mod vault_reel;

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Pixmap;

    #[test]
    fn manual_leisure_uses_the_same_pose_and_clock_as_random_activity() {
        let opt = Options {
            chase_play: true,
            bindings: r#"{"WheelDown":"ball"}"#.into(),
            ..Default::default()
        };
        let mut c = Controls::default();
        let mut scene = Scene::restore(Path::new("."), opt, &mut c, false);
        c.update_with_chase(&[], 0, 300, 420, -1, None, |_| false);
        scene.control(&mut c, false);
        let f = Input {
            dpi: 1.,
            x: 300,
            y: 420,
            bounds: Bounds {
                right: 1920.,
                bottom: 1080.,
                ..Default::default()
            },
            ..Default::default()
        };
        for _ in 0..60 {
            scene.pose(f, 1. / 60.);
        }
        let p = scene.pose(f, 1. / 60.);
        assert_eq!(p.state, "ball");
        assert!((p.free_phase - 1. / leisure::duration(5)).abs() < 1e-6);
        assert!(p.cat.ball > 0.9);
        for _ in 0..150 {
            scene.pose(f, 1. / 60.);
        }
        assert_eq!(scene.play.action, Action::None);
    }

    #[test]
    fn one_local_sample_per_stop_and_no_polling_while_still() {
        let mut rest = Rest::default();
        let mut f = Input {
            dpi: 1.,
            x: 100,
            y: 200,
            bounds: Bounds {
                left: 0.,
                top: 0.,
                right: 800.,
                bottom: 500.,
            },
            ..Default::default()
        };
        let mut calls = 0;
        // Allow a full walk around the cursor, 12s of rest and a sleep transition.
        for frame in 0..1070 {
            f.wheel = i32::from(frame == 60);
            let mut p = Pose {
                x: 53.,
                y: 200.,
                scale: 1.,
                ..Default::default()
            };
            rest.apply(f, &mut p, 1. / 60., frame < 1020, false, 12., |_, _, _| {
                calls += 1;
                Some(reading::Advice {
                    x: 147.,
                    y: 200.,
                    alpha: 1.,
                    block: None,
                    face: std::f64::consts::PI,
                })
            });
            assert!((p.x - 100.).hypot(p.y - 200.) >= 46.99);
            if frame == 12 {
                assert_eq!(calls, 0)
            }
            if frame == 79 {
                assert_eq!(calls, 1)
            }
            if frame == 1019 {
                assert_eq!(p.x, 147.);
                assert!(p.nap > 0.995)
            }
            if frame == 1069 {
                assert_eq!(p.x, 53.)
            }
        }
        assert_eq!(calls, 2);
    }

    #[test]
    fn typing_parks_once_and_resumes_at_the_last_visible_position() {
        let mut rest = Rest::default();
        let mut f = Input {
            dpi: 1.,
            x: 210,
            y: 195,
            bounds: Bounds {
                left: 0.,
                top: 0.,
                right: 1100.,
                bottom: 750.,
            },
            ..Default::default()
        };
        let mut calls = 0;
        let mut resumed = 0;
        for i in 0..270 {
            if i < 110 && i % 3 == 0 {
                rest.caret(Some((210 + i, 195)));
            }
            if (120..240).contains(&i) {
                f.x += 1;
            }
            if i == 240 {
                f.x = 660;
            }
            let mut p = Pose {
                x: (f.x - 47) as f64,
                y: 195.,
                scale: 1.,
                speed: 70.,
                run: 0.9,
                ..Default::default()
            };
            if rest.apply(
                f,
                &mut p,
                1. / 60.,
                true,
                i >= 240,
                1.,
                |input, _, typing| {
                    calls += 1;
                    assert!(typing);
                    assert_eq!(input.x, 210);
                    Some(reading::Advice {
                        x: 115.,
                        y: 145.,
                        alpha: 1.,
                        face: 0.1,
                        block: Some(reading::Block {
                            ink: true,
                            left: 154.,
                            top: 145.,
                            right: 450.,
                            bottom: 253.,
                        }),
                    })
                },
            ) {
                resumed += 1;
                assert_eq!(i, 240);
                assert_eq!((p.x, p.y), (115., 145.));
            }
            if i == 5 {
                assert_eq!(calls, 1);
            }
            if (60..240).contains(&i) {
                assert_eq!((p.x, p.y), (115., 145.));
                assert_eq!(p.run, 0.);
            }
        }
        assert_eq!((calls, resumed), (1, 1));
    }

    #[test]
    fn leaving_a_paragraph_preserves_the_first_gesture_and_forgets_old_windows() {
        let dt = 1. / 60.;
        let f = Input {
            dpi: 1.,
            x: 470,
            y: 200,
            bounds: Bounds {
                left: 0.,
                top: 0.,
                right: 840.,
                bottom: 540.,
            },
            ..Default::default()
        };
        for event in 0..6 {
            let mut scene = Scene::new(
                Options {
                    gestures: true,
                    ..Default::default()
                },
                if event >= 4 {
                    Appearance::from_pet(FOX, "枫糖").unwrap()
                } else {
                    Appearance::from_pet(CAT, "墨团").unwrap()
                },
            );
            let pose = Pose {
                x: 126.,
                y: 134.,
                scale: 1.,
                ..Default::default()
            };
            scene.play.reading = true;
            scene.play.rest.last = pose;
            scene.play.rest.anchor = Some((470, 200));
            scene.play.rest.checked = true;
            scene.play.rest.target = Some(reading::Advice {
                x: pose.x,
                y: pose.y,
                alpha: 1.,
                face: 0.,
                block: None,
            });
            assert!(scene.hz(&pose, 0., 60) < 60);
            if event < 2 || event >= 4 {
                let first = scene.pose(
                    Input {
                        clicks: if event % 4 == 0 { 1 } else { 0 },
                        wheel: if event % 4 == 1 { 120 } else { 0 },
                        ..f
                    },
                    dt,
                );
                assert!((first.x - pose.x).abs() < 6.);
                let next = scene.pose(f, dt);
                match event {
                    4 => assert!(next.hit > 0.),
                    5 => assert!(next.roll > 0.),
                    _ => {
                        // The paragraph anchor is far from the cursor:
                        // cats must resume pursuit instead of tumbling.
                        assert!(scene.motion.chasing());
                        assert_eq!((next.roll, next.cat.turn), (0., 0.));
                    }
                }
            } else {
                let point = (event == 2).then_some((470, 200));
                scene.caret(point, true);
                assert_eq!(scene.play.rest.caret, point);
                assert!(!scene.play.rest.checked);
                let next = scene.pose(f, dt);
                assert!((next.x - pose.x).abs() < 6.);
                assert_eq!(scene.hz(&next, 0., 60), 60);
            }
            assert!(scene.play.rest.target.is_none());
        }
    }
    #[test]
    fn one_caret_event_wakes_just_long_enough_for_a_single_read() {
        let mut rest = Rest::default();
        let f = Input {
            x: 90,
            y: 90,
            dpi: 1.,
            bounds: Bounds {
                left: 0.,
                top: 0.,
                right: 1920.,
                bottom: 1080.,
            },
            ..Default::default()
        };
        let mut calls = 0;
        rest.caret(Some((100, 100)));
        for i in 0..12 {
            rest.apply(
                f,
                &mut Pose::default(),
                1. / 60.,
                true,
                false,
                5.,
                |_, _, typing| {
                    assert!(typing);
                    calls += 1;
                    None
                },
            );
            if i == 0 {
                assert!(rest.animating());
            }
        }
        assert_eq!(calls, 1);
        assert!(!rest.animating());
    }

    #[test]
    fn no_reads_during_pursuit_drag_or_disabled_reading() {
        let mut rest = Rest::default();
        for frame in 0..200 {
            let f = Input {
                dpi: 1.,
                x: 100,
                y: 100,
                down: (60..120).contains(&frame),
                ..Default::default()
            };
            rest.apply(
                f,
                &mut Pose::default(),
                1. / 60.,
                frame < 120,
                frame < 60,
                5.,
                |_, _, _| panic!("unexpected read"),
            );
        }
    }

    #[test]
    fn first_launch_picks_the_3d_cat_without_changing_legacy_2d_profiles() {
        let mut c = Controls::default();
        let base = env::temp_dir().join(format!("MouseFeat-new-user-{}", std::process::id()));
        let scene = Scene::load_at(&base, &mut c, false);
        assert!(matches!(scene.skin, Appearance::Model(_)));
        assert_eq!(scene.opt.selected, "黑炭");
        assert!(scene.opt.full_cat);
        assert_eq!(scene.opt.free_mode, 1);
        assert_eq!(c.mode, Mode::Pet);
        assert_eq!(c.pointer, "laser");
        assert!(scene.has_pointer() && !base.join("options.json").exists());
        for json in [r#"{"Selected":"墨团"}"#, r#"{"Cat3D":false}"#] {
            let old = Options::read(json.as_bytes()).unwrap();
            let scene = Scene::restore(&base, old, &mut c, false);
            assert!(matches!(scene.skin, Appearance::Vector(_)));
        }
    }

    #[test]
    fn laser_migration_preserves_user_choices_and_named_scenes() {
        let mut saved = Options {
            scene: "laser".into(),
            cat_3d: true,
            scene_distance: 29,
            scene_response: 47,
            scene_quiet_radius: 26,
            scene_pointer: "none".into(),
            cat_rig: "custom".into(),
            ..Default::default()
        };
        let mut named = saved.clone();
        named.scene_name = "我的场景".into();
        named.upgrade_laser();
        assert_eq!(named.scene, "laser");
        assert!(!named.full_cat);
        saved.upgrade_laser();
        assert!(saved.full_cat && saved.scene.is_empty());
        assert_eq!((saved.distance,saved.response,saved.quiet_radius),(29,47,26));
        assert_eq!(saved.cat_rig, "custom");
        assert_eq!(saved.scene_pointer, "none");
        assert!(saved.chase_play);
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
    fn startup_mode_preserves_the_scene_when_interaction_is_disabled() {
        let mut c = Controls::default();
        for (name, mode) in [
            ("", Mode::Pet),
            ("laser", Mode::Laser),
            ("fish", Mode::Fish),
        ] {
            for (flag, enabled) in [("off", false), ("on", true)] {
                let saved = serde_json::json!({
                    "Scene": name, "StartupMode": flag, "ChasePlay": !enabled,
                    "ScenePointer": "wand", "SceneDistance": 35
                });
                let opt = Options::read(&serde_json::to_vec(&saved).unwrap()).unwrap();
                let mut scene = Scene::restore(Path::new("."), opt, &mut c, false);
                assert_eq!(c.mode, if enabled { mode } else { Mode::Off });
                assert_eq!(scene.has_pointer(), enabled);
                c.switch(mode);
                scene.control(&mut c, false);
                assert_eq!(scene.play.pointer, "wand");
                if !name.is_empty() {
                    assert_eq!(scene.play.tuned.as_ref().unwrap().distance, 35);
                }
                assert_eq!(scene.opt.startup_mode, flag);
            }
        }
    }

    #[test]
    fn global_cursor_only_hides_without_replacing_project_or_losing_gestures() {
        use crate::control::Config;
        for (name, mode, prop) in [
            ("laser", Mode::Laser, "laser"),
            ("fish", Mode::Fish, "wand"),
            ("", Mode::Pet, "bait"),
        ] {
            let mut c = Controls::default();
            let saved = Options {
                chase_play: true,
                scene: name.into(),
                scene_pointer: prop.into(),
                ..Default::default()
            };
            let hidden = || Config::decode(br#"{"Pointer":"none"}"#);
            c.apply_globals(hidden());
            let mut scene = Scene::restore(Path::new("."), saved, &mut c, false);
            assert_eq!(c.mode, mode);
            assert!(!scene.has_pointer());
            c.cycle();
            c.update_with_chase(&[], 100, 0, 0, 1, None, |_| false);
            assert_eq!(c.action, Action::Roll);
            scene.control(&mut c, false);
            assert!(!scene.has_pointer());
            c.apply_globals(Config::default());
            scene.control(&mut c, false);
            assert!(scene.has_pointer());
            assert_eq!(scene.play.pointer, prop);
            c.apply_globals(hidden());
            scene.control(&mut c, false);
            assert!(!scene.has_pointer());
            assert_eq!(c.mode, mode);
        }
    }

    #[test]
    fn scoped_cursor_only_survives_shortcut_reentry_and_global_reload() {
        for (name, mode, other) in [
            ("laser", Mode::Laser, Mode::Fish),
            ("fish", Mode::Fish, Mode::Laser),
        ] {
            let mut c = Controls::default();
            let saved = Options {
                scene: name.into(),
                scene_pointer: "none".into(),
                ..Default::default()
            };
            let mut scene = Scene::restore(Path::new("."), saved, &mut c, false);
            assert_eq!(c.mode, mode);
            assert!(!scene.has_pointer());
            c.switch(other);
            scene.control(&mut c, false);
            assert!(scene.has_pointer());
            c.switch(mode);
            scene.control(&mut c, false);
            assert!(!scene.has_pointer());
            c.toggle_pin();
            c.apply_globals(crate::control::Config::decode(br#"{"Pointer":"laser"}"#));
            assert!(c.fixed());
            c.toggle_pin();
            scene.control(&mut c, false);
            assert!(!scene.has_pointer());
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
                "Distance": 19, "Response": 64,
                "QuietRadius": 9, "SceneQuietRadius": 21
            });
            let opt: Options = serde_json::from_value(saved).unwrap();
            assert_eq!(opt.scene_name, "自定义追逐");
            let mut scene = Scene::restore(Path::new("."), opt, &mut c, false);
            assert_eq!(scene.play.pointer, pointer);
            let tuned = scene.play.tuned.as_ref().unwrap();
            assert_eq!((tuned.distance, tuned.response), (distance, response));
            assert_eq!(tuned.quiet_radius, 21);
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
            assert_eq!(tuned.quiet_radius, 18);
            c.switch(Mode::Off);
            scene.control(&mut c, false);
            assert!(scene.play.tuned.is_none());
            assert_eq!((scene.opt.distance, scene.opt.response), (19, 64));
            assert_eq!(scene.opt.quiet_radius, 9);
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
    fn moving_the_laser_mid_pounce_cannot_drag_the_cat_or_skip_the_landing() {
        let mut c = Controls::default();
        let mut scene = Scene::restore(
            Path::new("."),
            Options {
                arrival_spin_weight: 0,
                arrival_probe_weight: 0,
                ..Default::default()
            },
            &mut c,
            true,
        );
        c.switch(Mode::Laser);
        scene.control(&mut c, true);
        let mut f = Input {
            x: 420,
            y: 450,
            dpi: 1.,
            bounds: Bounds {
                left: 0.,
                top: 0.,
                right: 1920.,
                bottom: 1080.,
            },
            ..Default::default()
        };
        let dt = 1. / 60.;
        let mut p = scene.pose(f, dt);
        f.x = 1600;
        for _ in 0..420 {
            p = scene.pose(f, dt);
            if p.hit > 0.86 {
                break;
            }
        }
        assert!(p.hit > 0.86);
        f.x = 60;
        for frame in 0..45 {
            let next = scene.pose(f, dt);
            let travel = (next.x - p.x).hypot(next.y - p.y);
            assert!(travel < 6., "lunge jumped {travel} on frame {frame}");
            if frame == 0 {
                assert!(next.hit > 0.8);
            }
            p = next;
        }
        assert!(p.hit == 0. && p.x > 1250. && p.run > 0.8);
    }

    #[test]
    fn rest_is_a_walk_and_keeps_momentum_if_interrupted() {
        let mut rest = Rest::default();
        let mut f = Input {
            x: 720,
            y: 490,
            dpi: 1.,
            bounds: Bounds {
                left: 0.,
                top: 0.,
                right: 1920.,
                bottom: 1080.,
            },
            ..Default::default()
        };
        let mut p = Pose {
            x: 668.,
            y: 490.,
            scale: 1.,
            ..Default::default()
        };
        let dt = 1. / 60.;
        let mut steps = 0.;
        for i in 0..70 {
            let old = p;
            if i == 69 {
                f.x = 90;
            }
            let released = rest.apply(f, &mut p, dt, true, false, 12., |_, _, _| {
                Some(reading::Advice {
                    x: 345.,
                    y: 215.,
                    alpha: 1.,
                    face: 0.1,
                    block: None,
                })
            });
            assert!((old.x - p.x).hypot(old.y - p.y) <= 326. * dt);
            steps += (p.step - old.step).rem_euclid(std::f64::consts::TAU);
            assert_eq!(released, i == 69);
        }
        assert!(steps > std::f64::consts::TAU && rest.velocity.0 < -140.);
        let mut m = Motion::new();
        m.leave_path(p, rest.velocity);
        let next = m.advance(
            90.,
            490.,
            f.bounds,
            dt,
            1.,
            &Options::default(),
            0,
            0,
            false,
            false,
        );
        assert!(next.x < p.x - 1. && next.run > 0.8);
    }

    #[test]
    fn pin_then_restore_pet_and_clear_pending_effects() {
        let mut scene = Scene::new(
            Options {
                selected: "蓝羽".into(),
                ..Default::default()
            },
            Appearance::load(Path::new("."), "蓝羽").unwrap(),
        );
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
        c.parked = false;
        scene.control(&mut c, false);
        let released = scene.pose(f, 1. / 60.);
        assert!((released.x - start.x).abs() < 40., "snap from parked");
        for _ in 0..120 {
            scene.pose(f, 1. / 60.);
        }
        let settled = scene.pose(f, 1. / 60.);
        assert!((settled.x - f.x as f64).abs() < 90.);
        scene.resume();
        f.x -= 650;
        assert!(
            (scene.pose(f, 1. / 60.).x - settled.x).abs() < 40.,
            "snap from hidden"
        );
        c.switch(Mode::Laser);
        scene.control(&mut c, false);
        assert!(matches!(scene.skin, Appearance::Vector(_)));
        c.action = Action::Roll;
        scene.control(&mut c, false);
        for _ in 0..5 {
            scene.pose(f, 1. / 60.);
        }
        assert_eq!(scene.pose(f, 1. / 60.).roll, 0., "no roll during pursuit");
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

    #[test]
    fn cat_3d_persists_and_uses_the_same_motion_on_every_frame() {
        let opts: Options = serde_json::from_str(r#"{"Selected":"墨团","Cat3D":true}"#).unwrap();
        let mut c = Controls::default();
        let mut solid = Scene::restore(Path::new("."), opts, &mut c, false);
        let mut flat = Scene::restore(Path::new("."), Options::default(), &mut c, false);
        // Give the two independent scenes the same one-shot gesture.
        for scene in [&mut flat, &mut solid] {
            scene.opt.arrival_spin_weight = 0;
            scene.opt.arrival_probe_weight = 0;
        }
        assert!(matches!(solid.skin, Appearance::Model(_)));
        let mut f = Input {
            dpi: 1.,
            x: 350,
            y: 400,
            bounds: Bounds {
                right: 1600.,
                bottom: 900.,
                ..Default::default()
            },
            ..Default::default()
        };
        for i in 0..300 {
            f.x = if (25..130).contains(&i) { 1230 } else { 350 };
            c.parked = (90..145).contains(&i);
            for scene in [&mut flat, &mut solid] {
                scene.control(&mut c, true);
            }
            let p = flat.pose(f, 1. / 60.);
            let q = solid.pose(f, 1. / 60.);
            assert_eq!(
                (p.x, p.y, p.face, p.step, p.squash),
                (q.x, q.y, q.face, q.step, q.squash)
            );
        }
        for mode in [Mode::Laser, Mode::Fish, Mode::Off] {
            c.switch(mode);
            solid.control(&mut c, false);
            assert_eq!(
                matches!(solid.skin, Appearance::Model(_)),
                mode != Mode::Fish
            );
        }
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
            for (name, cat_3d) in [
                ("墨团", false),
                ("墨团", true),
                ("枫糖", false),
                ("雪绒", false),
                ("蓝羽", false),
            ] {
                let mut scene = Scene::new(
                    Options {
                        sleep: 3,
                        cat_3d,
                        ..Default::default()
                    },
                    if cat_3d {
                        Appearance::Model(Box::default())
                    } else {
                        Appearance::load(Path::new("."), name).unwrap()
                    },
                );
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
                    // The pointer outruns the small overlay during the flick.
                    // It must be clear while inside, and actually leave it.
                    let (x, y) = (f.x - left, f.y - top);
                    let inside = (0..side).contains(&x) && (0..side).contains(&y);
                    if inside {
                        assert_eq!(pixels.pixel(x as u32, y as u32).unwrap().alpha(), 0);
                    }
                    if i == 359 {
                        assert!(inside && p.nap > 0.999);
                    }
                    if i == 389 {
                        assert!(!inside && p.run > 0.90);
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
            "52500 frames / 125 cycles. Post-warmup private KiB: first {}, peak {}, last {}",
            samples[0] / 1024,
            samples.iter().max().unwrap() / 1024,
            samples.last().unwrap() / 1024
        );
        assert!(samples.last().unwrap().saturating_sub(samples[0]) < 8 * 1024 * 1024);
    }

    #[test]
    fn authored_skin_and_economy_policy() {
        let base = Path::new(".");
        let mut s = Scene::new(Options::default(), Appearance::load(base, "墨团").unwrap());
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
    fn guard_ignores_quantized_pointer_noise_but_tracks_the_real_hotspot() {
        let mut pixels = Pixmap::new(160, 80).unwrap();
        for hz in [60, 144, 240, 360] {
            for dpi in [1., 1.5, 2.] {
                let mut guard = Guard::default();
                let p = Pose {
                    x: 64. + 42. * dpi,
                    y: 40.,
                    scale: dpi as f32,
                    pass_age: 1.,
                    ..Default::default()
                };
                for n in 0..48 {
                    let x = 64 + [0, 2, 2, 0][n % 4];
                    let frame = Input {
                        x,
                        y: 40,
                        dpi: dpi as f32,
                        ..Default::default()
                    };
                    pixels.data_mut().fill(255);
                    let alpha =
                        guard.protect(frame, 1. / hz as f64, &p, &mut pixels.as_mut(), 0, 0);
                    assert_eq!(alpha, 255);
                    let r = (15. * dpi) as u32;
                    assert_eq!(pixels.pixel(x as u32 + r - 1, 40).unwrap().alpha(), 0);
                    assert_eq!(pixels.pixel(x as u32 + r + 1, 40).unwrap().alpha(), 255);
                }
            }
        }
    }

    #[test]
    fn guard_follows_a_fast_reversal_and_retracts_after_stopping() {
        for hz in [60, 144, 240, 360] {
            let dt = 1. / hz as f64;
            let mut guard = Guard::default();
            for direction in [1., -1.] {
                let travel = (1440. * dt).round() * direction;
                let mut ahead = 0.;
                for _ in 0..(hz / 24) {
                    let (x, _, length) = guard.forecast(travel, 0., dt, 1.);
                    ahead = direction * x * length;
                }
                assert!(ahead > 78. && ahead <= 140., "{hz} Hz, ahead {ahead}");
            }
            let mut last = 140.;
            for n in 0..(hz / 6) {
                let (_, _, ahead) = guard.forecast(0., 0., dt, 1.);
                assert!(ahead <= last);
                if n == 0 {
                    assert!(ahead > 30.);
                }
                last = ahead;
            }
            assert_eq!(last, 0.);
        }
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
                ..Default::default()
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
