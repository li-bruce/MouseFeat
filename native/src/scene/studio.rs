//! WPF owns the Pbgra32 buffer and calls us on its UI thread. There is no
//! background timer, screen capture, file access or global input in this path.
use super::*;
use crate::control::{ChaseClicks, Config, Edge};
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
    arrival_pounce_weight: i32,
    arrival_spin_weight: i32,
    arrival_probe_weight: i32,
}

/// Coordinates in the same raster as the pet. A zero radius means that
/// this frame is a clip, with no simulated pointer for the editor to track.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Guide {
    x: f64,
    y: f64,
    inner: f64,
    outer: f64,
}

pub struct Preview {
    scene: Scene,
    folder: Option<Box<roam::hide::Rehearsal>>,
    guide: Guide,
    live: bool,
    pursuit: bool,
    transition: Handoff,
    flat: Option<Appearance>,
    coat: Option<Pet>,
    taps: ChaseClicks,
    input: Option<Controls>,
    last_action: i32,
    last_time: f64,
}

#[path = "handoff.rs"]
mod handoff;
use handoff::Handoff;

#[no_mangle]
pub unsafe extern "C" fn mf_preview_new(json: *const u8, len: i32, mode: i32) -> *mut Preview {
    let empty = std::ptr::null_mut();
    // Bit 2 marks the built-in full cat. A custom cat with the same name
    // must still render with its own coat and proportions.
    let full_cat = mode & 4 != 0;
    let mode = mode & !4;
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
        if bytes.len() <= 512 * 1024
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
    (*view).scene.opt.full_cat = full_cat;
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
        folder: None,
        guide: Guide::default(),
        live: false,
        pursuit: false,
        transition: Handoff::default(),
        flat: None,
        coat: None,
        last_action: -1,
        last_time: 0.,
        taps: ChaseClicks::default(),
        input: None,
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
pub unsafe extern "C" fn mf_preview_bindings_v1(
    ptr: *mut Preview,
    json: *const u8,
    size: i32,
    global: *const u8,
    bytes: i32,
    prop: i32,
) -> i32 {
    let Some(view) = ptr.as_mut() else {
        return 0;
    };
    if !(0..=1024).contains(&size)
        || !(0..=8192).contains(&bytes)
        || (size > 0 && json.is_null())
        || (bytes > 0 && global.is_null())
    {
        return 0;
    }
    let mode = match view.scene.play.mode {
        Mode::Laser => Mode::Laser,
        Mode::Fish => Mode::Fish,
        _ if size == 0 => Mode::Off,
        _ => Mode::Pet,
    };
    let mut c = Controls::default();
    if size > 0 {
        let Ok(map) = std::str::from_utf8(std::slice::from_raw_parts(json, size as usize)) else {
            return 0;
        };
        if bytes > 0 {
            c.config = Config::decode(std::slice::from_raw_parts(global, bytes as usize));
        }
        // The preview is self-contained. A global custom pointer must not
        // cause any file access from the renderer or on a "next" gesture.
        if c.config.pointer.starts_with("png:") {
            // Unavailable here, unlike an explicit global "none" which must
            // suppress even a built-in prop saved in the current scene.
            c.config.pointer.clear();
        }
        c.bind_project(
            match mode {
                Mode::Laser => "laser",
                Mode::Fish => "fish",
                _ => "",
            },
            map,
            match prop {
                1 => "laser",
                2 => "bait",
                3 => "wand",
                4 => "none",
                _ => "",
            },
        );
    }
    c.switch(mode);
    // Never let a pending single-click, held key or pin escape into a
    // different clip inspector. Reuse the current skin and movement phase.
    view.scene.play.mode = mode;
    view.scene.play.action = Action::None;
    view.scene.control(&mut c, true);
    view.input = (size > 0).then_some(c);
    1
}

// Fixed-size WPF event batch in logical pixels. Tick even on empty batches:
// the recognizer needs to disambiguate clicks, double-clicks and holds.
#[no_mangle]
pub unsafe extern "C" fn mf_preview_input_v1(
    ptr: *mut Preview,
    edges: *const Edge,
    count: i32,
    now: u32,
    x: i32,
    y: i32,
    wheel: i32,
) -> i32 {
    let Some(view) = ptr.as_mut() else {
        return 0;
    };
    let Some(c) = &mut view.input else { return 0 };
    if !(0..=32).contains(&count) || (count > 0 && edges.is_null()) {
        return 0;
    }
    let events = if count == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(edges, count as usize)
    };
    let rules = view.scene.chase_rules();
    c.update_with_chase(events, now, x, y, wheel, rules, |_| true);
    view.scene.control(c, true);
    1
}

#[no_mangle]
pub unsafe extern "C" fn mf_preview_free(ptr: *mut Preview) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr));
    }
}

#[cfg(test)]
mod input_tests {
    use super::*;
    use std::ptr::null;

    #[test]
    fn full_cat_gestures_render_separately_in_the_workshop() {
        let mut pixels = tiny_skia::Pixmap::new(780,470).unwrap();
        let mut seen = std::collections::HashSet::new();
        unsafe {
            let view = mf_preview_new(CAT.as_ptr(), CAT.len() as i32, 4);
            assert!(!view.is_null());
            assert!((*view).scene.opt.full_cat);
            for id in [0,22,23,26,27,28,29,30] {
                let mut fingerprint = 0_u64;
                for phase in [0.25,0.49,0.72] {
                    pixels.fill(tiny_skia::Color::TRANSPARENT);
                    let frame = Frame{action:id,cat_3d:1,size:100,rig_phase:5.+phase,
                        time:phase,delta:1./60.,prop:4,..Default::default()};
                    (*view).render(&mut pixels.as_mut(),&frame,false);
                    assert!((*view).folder.is_none());
                    let mut visible=0;
                    for (i,px) in pixels.pixels().iter().enumerate(){
                        if px.alpha()==0 {continue;}
                        assert!((1..779).contains(&(i%780)) && (1..469).contains(&(i/780)), "clip {id}");
                        visible+=1;
                        fingerprint=fingerprint.wrapping_mul(31).wrapping_add(i as u64 + px.red() as u64);
                    }
                    assert!(visible>1000);
                }
                assert!(seen.insert(fingerprint),"duplicate motion {id}");
            }
            mf_preview_free(view);
        }
    }

    #[test]
    fn guide_tracks_native_anchor_limits_and_legacy_callers() {
        assert_eq!(std::mem::size_of::<Frame>(), 152);
        assert_eq!(std::mem::size_of::<Guide>(), 32);
        let (w, h) = (620, 400);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        for mode in [0, 1, 2] {
            let mut args = Frame {
                size: 100,
                distance: 12,
                response: 70,
                live: 1,
                x: 365,
                y: 205,
                delta: 1. / 60.,
                prop: 4,
                ..Frame::default()
            };
            let mut guide = Guide::default();
            let mut bounds = [0; 4];
            let scale = if mode == 0 { 3.25 } else { 2.35 };
            unsafe {
                let view = mf_preview_new(CAT.as_ptr(), CAT.len() as i32, mode);
                assert!(!view.is_null());
                // Enter live mode before waiting for the anchor. Entering
                // the simulation deliberately clears the previous clip.
                let mut tick = |radius, dx| {
                    args.x = 365 + dx;
                    args.time += args.delta;
                    assert!(
                        mf_preview_frame_v8(
                            view,
                            pixels.as_mut_ptr(),
                            w,
                            h,
                            w * 4,
                            &args,
                            &mut bounds,
                            radius,
                            &mut guide
                        ) >= 0
                    );
                    guide
                };
                for _ in 0..48 {
                    tick(8, 0);
                }
                let guide = tick(8, 5);
                assert_eq!((guide.x, guide.y), (365., 205.));
                assert!((guide.inner - 8. * scale as f64).abs() < 0.001);
                assert!((guide.outer - 11. * scale as f64).abs() < 0.001);
                let mut guide = tick(48, 5);
                assert!((guide.inner - 23.5 * scale as f64).abs() < 0.001);
                assert!(
                    mf_preview_frame_v7(view, pixels.as_mut_ptr(), w, h, w * 4, &args, &mut bounds)
                        >= 0
                );
                assert_eq!((*view).scene.opt.quiet_radius, 18);
                assert_eq!((*view).scene.opt.focus_weight, 0);
                args.action = 25;
                args.time = 0.65;
                assert!(
                    mf_preview_frame_v9(
                        view,
                        pixels.as_mut_ptr(),
                        w,
                        h,
                        4 * w,
                        &args,
                        &mut bounds,
                        12,
                        &mut guide,
                        8
                    ) >= 0
                );
                assert_eq!((*view).scene.opt.focus_weight, 8);
                if mode != 2 {
                    let p = (*view).transition.last.unwrap();
                    assert_eq!(p.state, "focus");
                    assert!(p.attention.head.0 > 0.);
                }
                mf_preview_free(view);
            }
        }
    }

    #[test]
    fn arrival_buttons_show_distinct_clips_in_both_workshops_even_over_a_laser_scene() {
        for mode in [0, 1] {
            for cat_3d in [0, 1] {
                let mut samples = Vec::new();
                for action in 22..=24 {
                    let mut pixels = tiny_skia::Pixmap::new(484, 294).unwrap();
                    let frame = Frame {
                        action,
                        cat_3d,
                        time: 0.38,
                        delta: 1. / 60.,
                        live: 1,
                        x: 0,
                        y: 0,
                        size: 100,
                        prop: 4,
                        ..Default::default()
                    };
                    unsafe {
                        let view = mf_preview_new(CAT.as_ptr(), CAT.len() as i32, mode);
                        assert!(!view.is_null());
                        (*view).render(&mut pixels.as_mut(), &frame, false);
                        mf_preview_free(view);
                    }
                    let w = pixels.width() as usize;
                    let h = pixels.height() as usize;
                    let mut ink = 0;
                    for (i, px) in pixels.pixels().iter().enumerate() {
                        if px.alpha() == 0 {
                            continue;
                        }
                        ink += 1;
                        assert!(
                            i % w > 0 && i % w < w - 1 && i / w > 0 && i / w < h - 1,
                            "clipped action {action}, model {cat_3d}"
                        );
                    }
                    assert!(ink > 600);
                    for prior in &samples {
                        assert_ne!(prior, &pixels);
                    }
                    samples.push(pixels);
                }
            }
        }
    }

    #[test]
    fn cursor_only_omits_props_and_scripted_targets_but_still_draws_the_actor() {
        fn preview(mode: i32, action: i32, prop: i32) -> tiny_skia::Pixmap {
            let mut pixels = tiny_skia::Pixmap::new(640, 400).unwrap();
            let frame = Frame {
                action,
                prop,
                time: 0.2,
                delta: 1. / 60.,
                size: 100,
                ..Default::default()
            };
            unsafe {
                let view = mf_preview_new(CAT.as_ptr(), CAT.len() as i32, mode);
                assert!(!view.is_null());
                (*view).render(&mut pixels.as_mut(), &frame, false);
                mf_preview_free(view);
            }
            pixels
        }
        for (mode, action) in [(1, -1), (2, -1), (1, 0), (2, 0), (0, PURSUIT), (1, 9)] {
            let shown = preview(mode, action, 1);
            let hidden = preview(mode, action, 4);
            let covered =
                |image: &tiny_skia::Pixmap| image.pixels().iter().filter(|p| p.alpha() > 0).count();
            assert!(covered(&hidden) > 0);
            assert!(covered(&shown) > covered(&hidden), "{mode}/{action}");
        }
    }

    #[test]
    fn live_cursor_only_respects_project_and_global_preferences() {
        for mode in [0, 1, 2] {
            for (global, prop) in [(r#"{"Pointer":"none"}"#, 1), ("{}", 4)] {
                unsafe {
                    let view = mf_preview_new(CAT.as_ptr(), CAT.len() as i32, mode);
                    assert!(!view.is_null());
                    assert_eq!(
                        mf_preview_bindings_v1(
                            view,
                            b"{}".as_ptr(),
                            2,
                            global.as_ptr(),
                            global.len() as i32,
                            prop
                        ),
                        1
                    );
                    assert!(!(*view).scene.has_pointer());
                    mf_preview_input_v1(view, null(), 0, 10, 0, 0, 1);
                    assert_eq!((*view).scene.play.action, Action::Roll);
                    mf_preview_free(view);
                }
            }
        }
    }

    #[test]
    fn preview_gestures_use_local_overrides_and_stop_on_clip_selection() {
        let global = br#"{"WheelDown":"sleep","WheelVersion":2}"#;
        let map = br#"{"Single":"play","WheelUp":"none","Right":"groom"}"#;
        for mode in [0, 1, 2] {
            unsafe {
                let view = mf_preview_new(CAT.as_ptr(), CAT.len() as i32, mode);
                assert!(!view.is_null());
                assert_eq!(
                    mf_preview_bindings_v1(
                        view,
                        map.as_ptr(),
                        map.len() as i32,
                        global.as_ptr(),
                        global.len() as i32,
                        1
                    ),
                    1
                );
                let edges = [
                    Edge {
                        time: 10,
                        flags: 1,
                        ..Default::default()
                    },
                    Edge {
                        time: 25,
                        flags: 2,
                        ..Default::default()
                    },
                ];
                assert_eq!(mf_preview_input_v1(view, edges.as_ptr(), 2, 30, 0, 0, 0), 1);
                assert_eq!((*view).scene.play.action, Action::None);
                assert_eq!(mf_preview_input_v1(view, null(), 0, 400, 0, 0, 0), 1);
                assert_eq!((*view).scene.play.action, Action::Play);
                mf_preview_input_v1(view, null(), 0, 410, 0, 0, 1);
                assert_eq!((*view).scene.play.action, Action::Play);
                mf_preview_input_v1(view, null(), 0, 420, 0, 0, -1);
                assert_eq!((*view).scene.play.action, Action::Sleep);
                let right = Edge {
                    time: 440,
                    flags: 4,
                    ..Default::default()
                };
                mf_preview_input_v1(view, &right, 1, 445, 0, 0, 0);
                assert_eq!((*view).scene.play.action, Action::Groom);
                assert_eq!(mf_preview_bindings_v1(view, null(), 0, null(), 0, 0), 1);
                assert_eq!((*view).scene.play.action, Action::None);
                assert_eq!(mf_preview_input_v1(view, null(), 0, 500, 0, 0, 1), 0);
                mf_preview_free(view);
            }
        }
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

// Frozen keys and playing previews must select the same cat posture. The
// preview ABI reserves IDs 15, 16 and 17 for random, sequence and prop tests.
fn leisure_index(action: i32, cat: bool) -> Option<usize> {
    match action {
        11..=14 => Some(action as usize - leisure::FIRST),
        18..=20 if cat => Some(action as usize - 18 + leisure::DURATIONS.len()),
        25 if cat => Some(leisure::FOCUS),
        _ => None,
    }
}

// A solo clip loops at the author's FPS. The guided playlist demonstrates
// all available slots in order, while the sandbox exercises the real sampler.
fn leisure_preview(scene: &mut Scene, args: &Frame, t: f64) -> Option<(usize, f64)> {
    if args.action == 15 {
        let mut rules = Rules::from_options(&scene.opt, args.free_mode == 2, scene.skin.is_cat());
        // Only shorten the pauses. Keep the authored movement rate intact.
        rules.delay = (rules.delay * 0.10).clamp(0.16, 1.5);
        rules.interval = (rules.interval * 0.10).clamp(0.35, 2.);
        scene
            .leisure
            .sample(t, rules, true, |i| scene.skin.free_length(i))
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
        let index = leisure_index(args.action, scene.skin.is_cat())?;
        Some((index, (t / scene.skin.free_length(index)).fract()))
    }
}

// Sample a fixed frame once for both the shaded model and its control cage.
fn key_pose(action: i32, phase: f64, scale: f32, w: f64, h: f64) -> Pose {
    let base = match action {
        8 | 9 => 2,
        10 => 0,
        action => action,
    };
    let mut p = sample(base, phase * 0.78, scale, w, h);
    p.step = phase * TAU;
    p.rig_phase = 1. + phase;
    p.state = crate::model::STATES
        .get(action as usize)
        .copied()
        .unwrap_or("idle");
    feline::audition(&mut p, action, Some(phase));
    p.boost = if action == 9 { 1. } else { 0. };
    if let Some(index) = leisure_index(action, true) {
        leisure::perform(&mut p, index, phase, false);
    }
    p
}

/// Return 42 model-space landmarks, before camera projection. The editor
/// samples its selected key directly without a scene, texture or frame timer.
/// Safety: values and points must be separate, valid buffers of the given sizes.
#[no_mangle]
pub unsafe extern "C" fn mf_preview_skeleton_v1(
    action: i32,
    phase: f64,
    values: *const f32,
    count: i32,
    points: *mut f32,
    capacity: i32,
) -> i32 {
    if !matches!(action, 0..=14 | 18..=21 | 25)
        || !(0.0..1.0).contains(&phase)
        || count != 8
        || capacity != 42 * 3
        || values.is_null()
        || points.is_null()
    {
        return 0;
    }
    let data = std::slice::from_raw_parts(values, 8);
    let limits = [30., 20., 40., 40., 60.];
    if !data[..3].iter().all(|x| (0.75..=1.25).contains(x))
        || !data[3..].iter().zip(limits).all(|(x, cap)| x.abs() <= cap)
    {
        return 0;
    }
    let out = std::slice::from_raw_parts_mut(points.cast::<[f32; 3]>(), 42);
    let p = key_pose(action, phase, 1., 1., 1.);
    crate::volume::Volume::skeleton(&p, data, out);
    1
}

impl Preview {
    fn render(&mut self, dst: &mut PixmapMut<'_>, args: &Frame, smooth: bool) -> u8 {
        self.guide = Guide::default();
        // A prop-free preview still runs the full movement simulation.
        // Suppress the scripted target too, not just the interactive cursor.
        let hide_prop = args.prop == 4
            || self
                .input
                .as_ref()
                .is_some_and(|c| c.config.pointer == "none");
        let scene = &mut self.scene;
        let (w, h) = (dst.width() as f64, dst.height() as f64);
        let t = args.time.max(0.);
        let dt = args.delta.clamp(0.0001, 0.1);
        let free = matches!(args.action, 11..=16 | 18..=20 | 25);
        let props = args.action == 17;
        let arrival = matches!(args.action, 22..=24);
        let live = args.live != 0 && !free && !arrival;
        let demo = matches!(scene.play.mode, Mode::Laser | Mode::Fish);
        let scripted = matches!(args.action, 9 | 10);
        let pursuit = (!demo && args.action == PURSUIT) || scripted || props;
        let switch_clip = smooth
            && self.last_action != args.action
            && self.last_action >= 0
            && scene.skin.is_cat();
        let reset = self.last_action != args.action || t < self.last_time || (self.live != live);
        let before = if reset { 0. } else { self.last_time };
        self.last_time = t;
        self.last_action = args.action;
        if reset {
            self.taps.clear();
            scene.leisure.cancel();
            scene.tracking = Default::default();
            scene.cat = Default::default();
            scene.play.arrival.clear();
            scene.release = Default::default();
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
        opt.arrival_pounce_weight = args.arrival_pounce_weight;
        opt.arrival_spin_weight = args.arrival_spin_weight;
        opt.arrival_probe_weight = args.arrival_probe_weight;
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
            if self.input.is_none() && scene.play.pointer != pointer {
                scene.play.pointer.clear();
                scene.play.pointer.push_str(pointer);
            }
            tuned.distance = opt.distance;
            tuned.quiet_radius = opt.quiet_radius;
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
            scene.guard = Guard::default();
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
        if model && args.action == 26 && args.rig_phase < 5. && dst.width() == 780 && dst.height() == 470 {
            if reset || self.folder.is_none() {
                self.folder = roam::hide::Rehearsal::new().map(Box::new);
            }
            if let Some(folder) = &mut self.folder {
                folder.advance(t);
                scene.draw_actor(dst, Input::default(), &folder.pose, dt, 0, 0);
                folder.mask(dst);
                return 255;
            }
        }
        // The edited duration changes the rate, never the fraction of the
        // action shown. This ABI range is reserved for a behavior step.
        if model && (5.0..6.0).contains(&args.rig_phase) {
            let mut p = sample(0, t, 4.2 * zoom.min(1.15), w, h);
            behavior::sample_pose(&mut p, args.action, args.rig_phase - 5.);
            scene.draw_actor(dst, Input::default(), &p, dt, 0, 0);
            return 255;
        }
        if model && (1.0..2.0).contains(&args.rig_phase) {
            let p = key_pose(args.action, args.rig_phase - 1., 4.3 * zoom.min(1.14), w, h);
            scene.draw_actor(dst, Input::default(), &p, dt, 0, 0);
            return 255;
        }
        if arrival && scene.skin.is_cat() {
            let k = (4.1 * zoom).min((w / 146.) as f32).min((h / 125.) as f32);
            let mut pose = sample(0, t, k, w, h);
            pose.x = w * 0.51;
            pose.y = h * 0.49;
            pose.face = 0.18;
            feline::audition(&mut pose, args.action, None);
            self.transition.apply(&mut pose, changed || switch_clip, dt);
            scene.draw_actor(dst, Input::default(), &pose, dt, 0, 0);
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
            self.transition.apply(&mut pose, changed || switch_clip, dt);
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
            if demo && !hide_prop {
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
            self.transition.apply(&mut pose, changed || switch_clip, dt);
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
        if demo && live && self.input.is_none() {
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
        if live && self.input.is_none() && (pursuit || demo) && !scene.play.effects.crossing() {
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
            a.arrival.clear();
        }
        let mut pose = if scene.play.parked || live {
            // Follow the desktop's clocks, including the pause after a catch.
            scene.resident_pose(f, dt, t, f.down || f.clicks != 0 || f.wheel != 0)
        } else {
            scene.pose(f, dt)
        };
        if !scene.play.parked {
            self.guide = if let Some((x, y)) = scene.motion.quiet_center() {
                Guide {
                    x,
                    y,
                    inner: scene.motion.quiet_radius(),
                    outer: scene.motion.quiet_outer_radius(),
                }
            } else {
                let (inner, outer) = crate::motion::quiet_radii(
                    scene.play.tuned.as_ref().unwrap_or(&scene.opt),
                    scale,
                );
                Guide {
                    x: x as f64,
                    y: y as f64,
                    inner,
                    outer,
                }
            };
        }
        self.transition.apply(&mut pose, changed || switch_clip, dt);
        if props {
            let prop = match args.prop {
                1 => "laser",
                2 => "bait",
                3 => "wand",
                _ => "none",
            };
            scene.draw_actor(dst, f, &pose, dt, 0, 0);
            if !hide_prop {
                scene.play.display.pointer(dst, prop, f, &pose, 0, 0, dt);
            }
            return 255;
        }
        let alpha = if !live && (demo || pursuit) {
            pose.nap = 0.;
            scene.draw_actor(dst, f, &pose, dt, 0, 0);
            if pursuit {
                if !hide_prop {
                    draw_target(dst, f);
                }
                return 255;
            }
            255
        } else {
            let alpha = scene.draw(dst, f, &pose, dt, 0, 0);
            if scene.play.parked || (!demo && self.input.is_none()) {
                return alpha;
            }
            if demo {
                255
            } else {
                alpha
            }
        };
        if !hide_prop {
            scene
                .play
                .display
                .pointer(dst, &scene.play.pointer, f, &pose, 0, 0, dt);
        }
        alpha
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
    mf_preview_frame_v6(ptr, pixels, w, h, stride, args, std::ptr::null_mut())
}

/// Optional output bounds are in pixels, relative to the locked buffer.
/// v4/v5 callers still receive exactly the same fully cleared BGRA image.
#[no_mangle]
pub unsafe extern "C" fn mf_preview_frame_v6(
    ptr: *mut Preview,
    pixels: *mut u8,
    w: i32,
    h: i32,
    stride: i32,
    args: *const Frame,
    bounds: *mut [i32; 4],
) -> i32 {
    if args.is_null() {
        return -1;
    }
    // Accept v5/v6 callers with only the original 136 bytes. Never read
    // the three arrival weights past the caller's buffer.
    let mut frame = Frame::default();
    std::ptr::copy_nonoverlapping(
        args.cast::<u8>(),
        std::ptr::addr_of_mut!(frame).cast::<u8>(),
        std::mem::offset_of!(Frame, arrival_pounce_weight),
    );
    mf_preview_frame_v7(ptr, pixels, w, h, stride, &frame, bounds)
}

#[no_mangle]
pub unsafe extern "C" fn mf_preview_frame_v7(
    ptr: *mut Preview,
    pixels: *mut u8,
    w: i32,
    h: i32,
    stride: i32,
    args: *const Frame,
    bounds: *mut [i32; 4],
) -> i32 {
    mf_preview_frame_v8(
        ptr,
        pixels,
        w,
        h,
        stride,
        args,
        bounds,
        18,
        std::ptr::null_mut(),
    )
}

/// Keep v7's Frame (including its alignment padding) unchanged. The guide
/// is drawn separately by the editor and never baked into a pet or export.
#[no_mangle]
pub unsafe extern "C" fn mf_preview_frame_v8(
    ptr: *mut Preview,
    pixels: *mut u8,
    w: i32,
    h: i32,
    stride: i32,
    args: *const Frame,
    bounds: *mut [i32; 4],
    radius: i32,
    guide: *mut Guide,
) -> i32 {
    mf_preview_frame_v9(ptr, pixels, w, h, stride, args, bounds, radius, guide, 0)
}

/// v8 and earlier know nothing about focus. Pass the new weight separately
/// so those callers retain exactly the old frame layout and random pool.
#[no_mangle]
pub unsafe extern "C" fn mf_preview_frame_v9(
    ptr: *mut Preview,
    pixels: *mut u8,
    w: i32,
    h: i32,
    stride: i32,
    args: *const Frame,
    bounds: *mut [i32; 4],
    radius: i32,
    guide: *mut Guide,
    focus_weight: i32,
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
    view.scene.opt.quiet_radius = radius.clamp(4, 48);
    view.scene.opt.focus_weight = focus_weight.clamp(0, 10);
    let alpha = view.render(&mut dst, input, !bounds.is_null());
    if !guide.is_null() {
        guide.write(view.guide);
    }
    let ink = crate::surface::windows_pixels(bytes, w as usize);
    if !bounds.is_null() {
        bounds.write(ink.map(|v| v as i32));
    }
    alpha as i32
}
