//! WPF owns the Pbgra32 buffer and calls us on its UI thread. There is no
//! background timer, screen capture, file access or global input in this path.
use super::*;
use crate::control::ChaseClicks;
use std::f64::consts::{PI, TAU};

#[repr(C)]
#[derive(Default)]
pub struct Frame {
    time: f64,
    delta: f64,
    rig_phase: f64,
    x: i32,
    y: i32,
    live: i32,
    action: i32,
    size: i32,
    distance: i32,
    response: i32,
    sleep: i32,
    outline: i32,
    gestures: i32,
    clicks: i32,
    wheel: i32,
    down: i32,
    prop: i32,
    cat_3d: i32,
    boost_percent: i32,
    portal_clicks: i32,
    releases: i32,
    free_mode: i32,
    free_delay: i32,
    free_interval: i32,
    look_weight: i32,
    stretch_weight: i32,
    groom_weight: i32,
    play_weight: i32,
    arch_weight: i32,
    ball_weight: i32,
    lick_weight: i32,
}

pub struct Preview {
    scene: Scene,
    live: bool,
    pursuit: bool,
    transition: Handoff,
    flat: Option<Appearance>,
    coat: Option<Pet>,
    taps: ChaseClicks,
    last_action: i32,
    last_time: f64,
}

// Only for taking over from the automatic preview. Decay the initial offset
// instead of re-interpolating to the latest angle across the ±π boundary.
#[derive(Default)]
struct Handoff {
    last: Option<Pose>,
    offset: Pose,
    elapsed: f64,
}
impl Handoff {
    fn apply(&mut self, p: &mut Pose, changed: bool, dt: f64) {
        const SPAN: f64 = 0.18;
        if let Some(prev) = self.last {
            if changed {
                let wrap = |d: f64| d - (d / TAU).round() * TAU;
                self.offset = Pose {
                    x: prev.x - p.x,
                    y: prev.y - p.y,
                    scale: prev.scale - p.scale,
                    face: wrap(prev.face - p.face),
                    spine: wrap(prev.spine - p.spine),
                    tail: wrap(prev.tail - p.tail),
                    step: wrap(prev.step - p.step),
                    run: prev.run - p.run,
                    bank: prev.bank - p.bank,
                    nap: prev.nap - p.nap,
                    blink: prev.blink - p.blink,
                    speed: prev.speed - p.speed,
                    roll: wrap(prev.roll - p.roll),
                    ..Default::default()
                };
                self.elapsed = 0.;
            }
            if self.elapsed < SPAN {
                self.elapsed += dt.min(1. / 30.);
                let u = (self.elapsed / SPAN).min(1.);
                let k = 1. - u * u * (3. - 2. * u);
                let d = &self.offset;
                p.x += k * d.x;
                p.y += k * d.y;
                p.scale += k as f32 * d.scale;
                p.face += k * d.face;
                p.spine += k * d.spine;
                p.tail += k * d.tail;
                p.step += k * d.step;
                p.run = (p.run + k * d.run).clamp(0., 1.);
                p.bank = (p.bank + k * d.bank).clamp(-1., 1.);
                p.speed = (p.speed + k * d.speed).max(0.);
                p.nap = (p.nap + k * d.nap).clamp(0., 1.);
                p.blink = (p.blink + k * d.blink).clamp(0., 1.);
                p.roll += k * d.roll;
            }
        }
        self.last = Some(*p);
    }
}

#[no_mangle]
pub unsafe extern "C" fn mf_preview_new(json: *const u8, len: i32, mode: i32) -> *mut Preview {
    let empty = std::ptr::null_mut();
    if json.is_null() || !(1..=17 * 1024 * 1024).contains(&len) || !(0..=2).contains(&mode) {
        return empty;
    }
    let bytes = std::slice::from_raw_parts(json, len as usize);
    let mut coat = None;
    let skin = if mode == 0 {
        let Ok(pet) = serde_json::from_slice::<Pet>(bytes) else {
            return empty;
        };
        let name = pet.name.clone();
        if bytes.len() <= 128 * 1024
            && pet.mesh.as_deref().unwrap_or("").is_empty()
            && pet.image.as_deref().unwrap_or("").is_empty()
            && pet.animation.as_deref().unwrap_or("").is_empty()
        {
            coat = Some(pet);
        } else {
            drop(pet);
        }
        let Some(art) = Appearance::from_pet(bytes, &name) else {
            return empty;
        };
        art
    } else {
        Appearance::Shoal
    };
    let view = make_preview(skin, mode);
    (*view).coat = coat;
    view
}

fn make_preview(skin: Appearance, mode: i32) -> *mut Preview {
    let mut scene = Scene::new(Options::default(), skin);
    if mode != 0 {
        let mut ctl = Controls::default();
        ctl.switch(if mode == 1 { Mode::Laser } else { Mode::Fish });
        scene.control(&mut ctl, true);
    }
    Box::into_raw(Box::new(Preview {
        scene,
        live: false,
        pursuit: false,
        transition: Handoff::default(),
        flat: None,
        coat: None,
        last_action: -1,
        last_time: 0.,
        taps: ChaseClicks::default(),
    }))
}

/// Decode a self-contained GLB without marshaling a base64 project through
/// the preview ABI. The caller owns the output bytes; no Rust slice survives.
#[no_mangle]
pub unsafe extern "C" fn mf_glb_open_v1(
    data: *const u8,
    size: i32,
    out: *mut u8,
    capacity: i32,
) -> *mut Preview {
    let none = std::ptr::null_mut();
    if data.is_null()
        || out.is_null()
        || !(1..=12 * 1024 * 1024).contains(&size)
        || !(2..=256 * 1024).contains(&capacity)
    {
        return none;
    }
    let bytes = std::slice::from_raw_parts(data, size as usize);
    let (ptr, report) = match crate::glb::Model::load(bytes, &[], 0.) {
        Ok(model) => {
            let report = serde_json::json!({"clips":model.clips()});
            (make_preview(Appearance::Mesh(Box::new(model)), 0), report)
        }
        Err(message) => (none, serde_json::json!({"error":message})),
    };
    let report = report.to_string();
    if report.len() >= capacity as usize {
        mf_preview_free(ptr);
        return none;
    }
    std::ptr::copy_nonoverlapping(report.as_ptr(), out, report.len());
    *out.add(report.len()) = 0;
    ptr
}

#[no_mangle]
pub unsafe extern "C" fn mf_glb_map_v1(ptr: *mut Preview, bytes: *const u8, size: i32) -> i32 {
    let Some(view) = ptr.as_mut() else { return 0 };
    let Appearance::Mesh(model) = &mut view.scene.skin else {
        return 0;
    };
    if bytes.is_null() || !(1..=65536).contains(&size) {
        return 0;
    }
    let Ok(raw) = std::str::from_utf8(std::slice::from_raw_parts(bytes, size as usize)) else {
        return 0;
    };
    let Ok(map) = crate::model::Mapping::read(raw) else {
        return 0;
    };
    if model.rebind(&map.clips, map.yaw as f32).is_err() {
        return 0;
    }
    view.last_action = -1;
    1
}

#[no_mangle]
pub unsafe extern "C" fn mf_preview_rig_v1(ptr: *mut Preview, bytes: *const u8, size: i32) -> i32 {
    let Some(view) = ptr.as_mut() else {
        return 0;
    };
    if !(0..=32768).contains(&size) || (size > 0 && bytes.is_null()) {
        return 0;
    }
    let data = if size == 0 {
        ""
    } else {
        let Ok(json) = std::str::from_utf8(std::slice::from_raw_parts(bytes, size as usize)) else {
            return 0;
        };
        json
    };
    if let Appearance::Model(model) = &mut view.scene.skin {
        if !model.set_rig(data) {
            return 0;
        }
    } else if !data.is_empty() && !crate::volume::Volume::default().set_rig(data) {
        return 0;
    }
    view.scene.opt.cat_rig = data.to_owned();
    1
}

#[no_mangle]
pub unsafe extern "C" fn mf_preview_free(ptr: *mut Preview) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr));
    }
}

fn sample(action: i32, t: f64, scale: f32, w: f64, h: f64) -> Pose {
    let sleeping = action == 7;
    let mut p = Pose {
        time: t,
        state: crate::model::STATES
            .get(action as usize)
            .copied()
            .unwrap_or("idle"),
        scale,
        face: 0.55,
        spine: 0.24,
        tail: 0.42,
        paw: 1,
        pass_age: 1.,
        blink: (1. - (t % 4.2 - 2.8).abs() / 0.1).max(0.),
        x: w * 0.5 + (if sleeping { 11. } else { 14. }) * scale as f64,
        y: h * 0.5 + (if sleeping { 2. } else { 5. }) * scale as f64,
        ..Default::default()
    };
    match action {
        1 | 2 => {
            let fast = action == 2;
            p.step = t * TAU * if fast { 3. } else { 1.5 };
            p.speed = if fast { 270. } else { 85. };
            p.run = if fast { 1. } else { 0.75 };
            p.face = 0.10;
            p.spine = 0.015;
            p.tail = 0.05;
        }
        3 => {
            p.hit = ((t + 0.04) * 5.4).sin().max(0.).powf(1.3);
            p.face = 0.8;
        }
        4 => {
            p.grip = 0.95;
            p.face = 0.35;
            p.step = t * TAU * 1.5;
            p.run = 0.6;
        }
        5 => {
            let u = ((t % 1.5) / 0.78).min(1.);
            p.tuck = (u * PI).sin();
            p.roll = TAU * u * u * (3. - 2. * u);
        }
        6 => p.dizzy = 0.95,
        7 => {
            p.nap = 1.;
            p.blink = 1.;
        }
        _ => {}
    }
    p
}

// Only the target is scripted. The pet runs the same motion controller as on
// the desktop, including through the reversal before the first catch.
const PURSUIT: i32 = 8;
fn chase_target(t: f64, w: f64, h: f64) -> (i32, i32) {
    let mut x = 0.175;
    let mut y = 0.575;
    let time = t % 8.;
    for (start, duration, to_x, to_y, arc) in [
        (0.92, 0.46, 0.830, 0.48, -0.21),
        (1.67, 0.50, 0.180, 0.44, 0.24),
        (3.92, 0.46, 0.825, 0.57, -0.20),
        (6.10, 0.52, 0.175, 0.575, -0.21),
    ] {
        if time < start {
            break;
        }
        let u = ((time - start) / duration).min(1.);
        let s = u * u * (3. - 2. * u);
        x += (to_x - x) * s;
        y += (to_y - y) * s + 4. * s * (1. - s) * arc;
    }
    ((x * w).round() as i32, (y * h).round() as i32)
}

fn draw_target(dst: &mut PixmapMut<'_>, f: Input) {
    use std::sync::OnceLock;
    use tiny_skia::{FillRule, Paint, PathBuilder, Transform};
    static DISCS: OnceLock<[tiny_skia::Path; 3]> = OnceLock::new();
    let discs = DISCS.get_or_init(|| {
        [13., 10., 7.5].map(|radius| PathBuilder::from_circle(0., 0., radius).unwrap())
    });
    let transform = Transform::from_translate(f.x as f32, f.y as f32);
    let mut paint = Paint::default();
    let colors = [(255, 255, 255), (186, 83, 17), (255, 169, 41)];
    for (path, (r, g, b)) in discs.iter().zip(colors) {
        paint.set_color_rgba8(r, g, b, 255);
        dst.fill_path(path, &paint, FillRule::Winding, transform, None);
    }
}

// A solo clip loops at the author's FPS. The guided playlist demonstrates
// all four slots in order, while the sandbox exercises the real sampler.
fn leisure_preview(scene: &mut Scene, args: &Frame, t: f64) -> Option<(usize, f64)> {
    if args.action == 15 {
        let mut rules = Rules::from_options(&scene.opt, args.free_mode == 2, scene.skin.is_cat());
        // Only shorten the pauses. Keep the authored movement rate intact.
        rules.delay = (rules.delay * 0.10).clamp(0.16, 1.5);
        rules.interval = (rules.interval * 0.10).clamp(0.35, 2.);
        scene
            .leisure
            .sample(t, rules, |i| scene.skin.free_length(i))
    } else if args.action == 16 {
        let count = if scene.skin.is_cat() {
            leisure::COUNT
        } else {
            leisure::DURATIONS.len()
        };
        let spans = std::array::from_fn::<_, { leisure::COUNT }, _>(|i| {
            if i < count {
                scene.skin.free_length(i)
            } else {
                0.
            }
        });
        let mut elapsed = t % spans.iter().sum::<f64>();
        for (i, span) in spans.into_iter().enumerate() {
            if elapsed < span {
                return Some((i, elapsed / span));
            }
            elapsed -= span;
        }
        Some((0, 0.))
    } else {
        let index = match args.action {
            11..=14 => args.action as usize - leisure::FIRST,
            18..=20 if scene.skin.is_cat() => args.action as usize - 18 + leisure::DURATIONS.len(),
            _ => return None,
        };
        Some((index, (t / scene.skin.free_length(index)).fract()))
    }
}

impl Preview {
    fn render(&mut self, dst: &mut PixmapMut<'_>, args: &Frame) -> u8 {
        let scene = &mut self.scene;
        let (w, h) = (dst.width() as f64, dst.height() as f64);
        let t = args.time.max(0.);
        let dt = args.delta.clamp(0.0001, 0.1);
        let free = matches!(args.action, 11..=16 | 18..=20);
        let props = args.action == 17;
        let live = args.live != 0 && !free;
        let demo = scene.play.mode != Mode::Off;
        let scripted = matches!(args.action, 9 | 10);
        let pursuit = (!demo && args.action == PURSUIT) || scripted || props;
        let reset = self.last_action != args.action || t < self.last_time || (self.live != live);
        let before = if reset { 0. } else { self.last_time };
        self.last_time = t;
        self.last_action = args.action;
        if reset {
            self.taps.clear();
            scene.leisure.cancel();
            scene.cat = Default::default();
            if !live && (!pursuit || !self.pursuit || scripted) {
                scene.play.effects = Effects::default();
            }
        }
        let fish = scene.play.mode == Mode::Fish;
        let mesh = matches!(scene.skin, Appearance::Mesh(_));
        let model = args.cat_3d != 0 && !fish && !mesh;
        if model && self.flat.is_none() {
            self.flat = Some(std::mem::replace(
                &mut scene.skin,
                Appearance::model(&scene.opt.cat_rig).with_coat(self.coat.as_ref()),
            ));
        } else if !model {
            if let Some(vector) = self.flat.take() {
                scene.skin = vector;
            }
        }
        let size = args.size.clamp(60, 200);
        let opt = &mut scene.opt;
        opt.size = size;
        opt.boost_percent = args.boost_percent;
        opt.portal_clicks = args.portal_clicks;
        opt.free_mode = args.free_mode;
        opt.free_delay = args.free_delay;
        opt.free_interval = args.free_interval;
        opt.look_weight = args.look_weight;
        opt.stretch_weight = args.stretch_weight;
        opt.groom_weight = args.groom_weight;
        opt.play_weight = args.play_weight;
        opt.arch_weight = args.arch_weight;
        opt.ball_weight = args.ball_weight;
        opt.lick_weight = args.lick_weight;
        opt.distance = args.distance.clamp(0, 80);
        opt.response = args.response.clamp(0, 100);
        opt.sleep = args.sleep.clamp(3, 120);
        opt.outline = args.outline != 0;
        opt.gestures = args.gestures != 0;
        if let Some(tuned) = &mut scene.play.tuned {
            let pointer = match args.prop {
                1 => "laser",
                2 => "bait",
                3 => "wand",
                4 => "none",
                _ if fish => "bait",
                _ => "laser",
            };
            if scene.play.pointer != pointer {
                scene.play.pointer.clear();
                scene.play.pointer.push_str(pointer);
            }
            tuned.distance = opt.distance;
            tuned.response = opt.response;
            tuned.size = size;
            tuned.sleep = opt.sleep;
            tuned.gestures = opt.gestures;
        }
        // Mouse takeover in pursuit changes only the target, never the cat's
        // current position, velocity or phase. Keep this true on mouse exit.
        let changed = pursuit != self.pursuit || (!pursuit && live != self.live);
        self.live = live;
        self.pursuit = pursuit;
        if changed && !demo {
            scene.motion = Motion::new();
            if let Some(last) = self.transition.last {
                scene.motion.resume_from(last);
            }
            scene.guard = Guard {
                prev: None,
                alpha: 1.,
            };
        }
        let zoom = (size as f32 / 100.).sqrt();
        let scale = if pursuit {
            (1.85 * zoom).clamp(1.5, 2.1)
        } else if demo {
            2.35 * zoom
        } else if live {
            3.25 * zoom
        } else {
            5.4 * zoom
        };
        // The mapping editor can study an action at its native pace, without
        // the pursuit path, gates, or live pointer shortening the source clip.
        if mesh && args.rig_phase >= 3. && (0..15).contains(&args.action) {
            let mut pose = sample(0, t, 4.9 * zoom.min(1.1), w, h);
            pose.x = w * 0.5;
            pose.y = h * 0.46;
            pose.state = crate::model::STATES[args.action as usize];
            pose.cue = Some(pose.state);
            pose.rig_phase = 1. + (args.rig_phase - 3.).clamp(0., 0.999999);
            pose.free_phase = pose.rig_phase - 1.;
            scene.draw_actor(dst, Input::default(), &pose, dt, 0, 0);
            return 255;
        }
        if model && (1.0..2.0).contains(&args.rig_phase) {
            let phase = args.rig_phase - 1.;
            let base = match args.action {
                8 | 9 => 2,
                10 => 0,
                action => action,
            };
            let mut p = sample(base, phase * 0.78, 4.3 * zoom.min(1.14), w, h);
            p.step = phase * TAU;
            p.rig_phase = args.rig_phase;
            p.state = crate::model::STATES
                .get(args.action as usize)
                .copied()
                .unwrap_or("idle");
            feline::audition(&mut p, args.action, Some(phase));
            p.boost = if args.action == 9 { 1. } else { 0. };
            if (11..=14).contains(&args.action) {
                leisure::perform(&mut p, args.action as usize - leisure::FIRST, phase, false);
            }
            scene.draw_actor(dst, Input::default(), &p, dt, 0, 0);
            return 255;
        }
        if free {
            let k = if fish {
                2.35 * zoom
            } else {
                4.2 * zoom.min(1.15)
            };
            let mut pose = sample(0, t, k, w, h);
            if mesh {
                pose.x = w * 0.5;
                pose.y = h * 0.46;
            }
            if let Some((index, phase)) = leisure_preview(scene, args, t) {
                leisure::perform(
                    &mut pose,
                    index,
                    phase,
                    scene.skin.clip_duration(index).is_some(),
                );
            }
            self.transition.last = Some(pose);
            let f = Input {
                x: (w * 0.7) as i32,
                y: (h * 0.45) as i32,
                dpi: k,
                ..Default::default()
            };
            scene.draw_actor(dst, f, &pose, dt, 0, 0);
            return 255;
        }
        if args.action == -1 {
            // The gallery and the compact personal-library cache share one
            // camera. Leave clearance for high tails and a fully extended run.
            let unit = ((w / 186.).min(h / 126.) as f32).min(3.);
            let k = if fish {
                1.2
            } else if demo {
                1.12
            } else if model {
                1.68
            } else {
                1.43
            } * unit;
            let mut pose = sample(if demo { 2 } else { 0 }, t, k, w, h);
            pose.y += if model { 5. } else { 11. } * unit as f64;
            if mesh {
                pose.x = w * 0.5;
                pose.y = h * 0.5;
                pose.scale = 1.46 * unit;
            }
            if demo {
                pose.x = w * 0.60;
                pose.y = h * 0.52;
                pose.face = -0.12;
            }
            let f = Input {
                x: (w * 0.88) as i32,
                y: (h * 0.4) as i32,
                dpi: k,
                bounds: Bounds {
                    right: w,
                    bottom: h,
                    ..Default::default()
                },
                ..Default::default()
            };
            scene.draw_actor(dst, f, &pose, dt, 0, 0);
            if demo {
                scene
                    .play
                    .display
                    .pointer(dst, &scene.play.pointer, f, &pose, 0, 0, dt);
            }
            return 255;
        }
        if !live && !demo && !pursuit {
            let cat = scene.skin.is_cat();
            let k = if cat && matches!(args.action, 1 | 2) {
                // Full extension needs extra tail clearance, including the
                // small square canvases used by the thumbnail/reel tools.
                scale.min((w / 134.) as f32).min((h / 82.) as f32)
            } else if cat && matches!(args.action, 3 | 5 | 21) {
                scale.min(4.15)
            } else {
                scale
            };
            let mut pose = sample(args.action, t, k, w, h);
            if cat {
                feline::audition(&mut pose, args.action, None);
            }
            if mesh {
                pose.x = w * 0.5;
                pose.y = h * 0.46;
                pose.scale = 4.9 * zoom.min(1.1);
            }
            self.transition.apply(&mut pose, changed, dt);
            scene.draw_actor(dst, Input::default(), &pose, dt, 0, 0);
            return 255;
        }

        // Two continuous arcs with a short pause at each end for the pounce.
        let (x, y) = if live {
            (args.x, args.y)
        } else if pursuit {
            chase_target(if scripted { t % 3.8 + 0.85 } else { t }, w, h)
        } else {
            let u = if fish {
                (t + 0.32) * TAU / 4.6
            } else {
                let phase = (t + 0.64) / 1.9;
                let s = (phase.fract() / 0.69).min(1.);
                PI * (phase.floor() + s * s * (3. - 2. * s)) - PI / 2.
            };
            (
                (w * (0.5 + 0.265 * u.sin())).round() as i32,
                (h * (0.50 + 0.124 * (u * 2.).sin())).round() as i32,
            )
        };
        // Keep room for the tail and the hint even if a manual target reaches
        // the edge. This is a viewport inset, never a clamp on the drawn pose.
        let inset = if pursuit { 56. * scale as f64 } else { 0. };
        let mx = inset.min(w * 0.2);
        let my = (inset * 1.2).min(h * 0.28);
        let f = Input {
            dpi: scale * 100. / size as f32,
            x,
            y,
            bounds: Bounds {
                left: mx,
                top: my,
                right: w - mx,
                bottom: h - my,
            },
            clicks: args.clicks,
            wheel: args.wheel,
            down: args.down != 0,
        };
        if demo && live {
            if args.clicks != 0 {
                scene.play.action = Action::Click;
                scene.play.age = 0.;
            }
            if args.wheel != 0 {
                scene.play.action = Action::Roll;
                scene.play.sign = args.wheel.signum() as f64;
                scene.play.age = 0.;
            }
        }
        let mut event = ChaseEvent::None;
        if live && (pursuit || demo) && !scene.play.effects.crossing() {
            if let Some(rules) = chase::rules(&scene.opt) {
                if scene.motion.chasing() || scene.play.last.is_some_and(|p| p.speed > 120.) {
                    for _ in 0..args.releases.clamp(0, 6) {
                        let signal = self.taps.click((t * 1000.) as u32, f.x, f.y, rules);
                        if signal != ChaseEvent::None {
                            event = signal;
                        }
                    }
                } else {
                    self.taps.clear();
                }
            }
        } else if !live && scripted {
            // Preview a chosen clip even when its desktop trigger is disabled.
            let trigger = if args.action == 9 { 0.31 } else { 0.46 };
            if t % 3.8 >= trigger
                && (before % 3.8 < trigger || (before / 3.8).floor() != (t / 3.8).floor())
            {
                event = if args.action == 9 {
                    ChaseEvent::Boost
                } else {
                    ChaseEvent::Portal
                };
            }
            if args.action == 9 && scene.opt.boost_percent == 0 {
                scene.opt.boost_percent = 35;
            }
        }
        if event != ChaseEvent::None {
            let a = &mut scene.play;
            a.effects.start(event, a.last);
            a.action = Action::None;
            a.pounce = None;
            a.chase = 0.;
        }
        let mut pose = scene.pose(f, dt);
        self.transition.apply(&mut pose, changed, dt);
        if props {
            let prop = match args.prop {
                1 => "laser",
                2 => "bait",
                3 => "wand",
                _ => "none",
            };
            scene.draw_actor(dst, f, &pose, dt, 0, 0);
            scene.play.display.pointer(dst, prop, f, &pose, 0, 0, dt);
            return 255;
        }
        if !live && (demo || pursuit) {
            pose.nap = 0.;
            scene.draw_actor(dst, f, &pose, dt, 0, 0);
            if pursuit {
                draw_target(dst, f);
                return 255;
            }
        } else {
            let alpha = scene.draw(dst, f, &pose, dt, 0, 0);
            if !demo {
                return alpha;
            }
        }
        scene
            .play
            .display
            .pointer(dst, &scene.play.pointer, f, &pose, 0, 0, dt);
        255
    }
}

#[no_mangle]
pub unsafe extern "C" fn mf_preview_frame_v4(
    ptr: *mut Preview,
    pixels: *mut u8,
    w: i32,
    h: i32,
    stride: i32,
    args: *const Frame,
) -> i32 {
    // A v4 caller passes only 124 field bytes (plus ABI padding). Never
    // form a reference to a v5 Frame or consume padding on the old buffer.
    if args.is_null() {
        return -1;
    }
    let mut frame = Frame::default();
    std::ptr::copy_nonoverlapping(
        args.cast::<u8>(),
        std::ptr::addr_of_mut!(frame).cast::<u8>(),
        std::mem::offset_of!(Frame, arch_weight),
    );
    mf_preview_frame_v5(ptr, pixels, w, h, stride, &frame)
}

#[no_mangle]
pub unsafe extern "C" fn mf_preview_frame_v5(
    ptr: *mut Preview,
    pixels: *mut u8,
    w: i32,
    h: i32,
    stride: i32,
    args: *const Frame,
) -> i32 {
    let (Some(view), Some(input)) = (ptr.as_mut(), args.as_ref()) else {
        return -1;
    };
    if pixels.is_null()
        || !(1..=2048).contains(&w)
        || !(1..=2048).contains(&h)
        || stride != 4 * w
        || !input.time.is_finite()
        || !input.delta.is_finite()
    {
        return -1;
    }
    let bytes = std::slice::from_raw_parts_mut(pixels, (stride * h) as usize);
    let Some(mut dst) = PixmapMut::from_bytes(bytes, w as u32, h as u32) else {
        return -1;
    };
    let alpha = view.render(&mut dst, input);
    for pixel in bytes.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    alpha as i32
}
