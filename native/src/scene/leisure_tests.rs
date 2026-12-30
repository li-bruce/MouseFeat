use super::*;
use tiny_skia::{Pixmap, Transform};

fn pointer() -> Input {
    Input {
        x: 480,
        y: 350,
        dpi: 1.,
        bounds: Bounds {
            left: 0.,
            top: 0.,
            right: 1920.,
            bottom: 1080.,
        },
        ..Default::default()
    }
}

fn cat() -> Appearance {
    Appearance::from_pet(CAT, "墨团").unwrap()
}

#[test]
fn outings_handoff_at_the_visible_pose_and_never_move_a_pinned_pet() {
    let mut c = Controls::default();
    let mut s = Scene::new(
        Options {
            free_delay: 2,
            free_interval: 3,
            ..Default::default()
        },
        cat(),
    );
    s.outings.enabled = true;
    let mut f = pointer();
    let dt = 1. / 120.;
    let mut old = s.resident_pose(f, dt, 0., false);
    let mut walked = false;
    for frame in 1..1800 {
        let p = s.resident_pose(f, dt, frame as f64 * dt, false);
        if s.roaming() && p.speed > 40. {
            assert!((old.x - p.x).hypot(old.y - p.y) < 5.);
            assert_eq!(s.hz(&p, 30., 144), 144);
            f.x += 2;
            let q = s.resident_pose(f, dt, (frame + 1) as f64 * dt, false);
            assert!(s.roaming());
            f.x += 800;
            let back = s.resident_pose(f, dt, (frame + 2) as f64 * dt, false);
            assert!(!s.roaming() && (q.x - back.x).hypot(q.y - back.y) < 6.);
            walked = true;
            break;
        }
        old = p;
    }
    assert!(walked);
    c.parked = true;
    s.control(&mut c, false);
    let fixed = s.resident_pose(f, dt, 20., true);
    s.new_dialog(Some(f.bounds), 21.);
    for i in 0..2400 {
        let p = s.resident_pose(f, dt, 20. + i as f64 * dt, false);
        assert!(!s.roaming());
        // Idle gestures can lift the body. Their support point stays fixed.
        let ground = s.play.last.unwrap();
        assert_eq!((fixed.x, fixed.y), (ground.x, ground.y));
        assert_eq!(fixed.x, p.x);
    }
}

#[test]
fn curiosity_is_independent_of_wandering_and_respects_the_dialog_margin() {
    let mut s = Scene::new(
        Options {
            wander_enabled: false,
            free_delay: 100,
            ..Default::default()
        },
        cat(),
    );
    s.outings.enabled = true;
    let f = pointer();
    let dt = 1. / 60.;
    let mut p = Pose::default();
    for i in 0..180 {
        p = s.resident_pose(f, dt, i as f64 * dt, false);
    }
    let start = p.x;
    let dialog = Bounds {
        left: 50.,
        top: 175.,
        right: 310.,
        bottom: 450.,
    };
    s.new_dialog(Some(dialog), 3.);
    let mut watched = false;
    for i in 180..780 {
        p = s.resident_pose(f, dt, i as f64 * dt, i == 180);
        assert!(p.x >= dialog.right + 34.);
        watched |= p.cat.head_tilt > 0.15;
    }
    assert!(watched && p.x < start - 40.);
    assert!(!s.outings.walking());
}

#[test]
fn full_2d_package_decodes_and_each_random_clip_obeys_its_own_fps() {
    let media = Media::clips(include_bytes!("../../../examples/ink-cat-2d.zip")).unwrap();
    let mut scene = Scene::new(Options::default(), Appearance::Frames(media));
    let side = scene.extent(1.) as u32;
    let mut image = Pixmap::new(side, side).unwrap();
    for (i, duration) in leisure::DURATIONS.into_iter().enumerate() {
        assert_eq!(scene.skin.clip_duration(i), Some(duration));
        for k in 0..24 {
            let mut pose = Pose {
                scale: 1.,
                x: side as f64 / 2.,
                y: side as f64 / 2.,
                ..Default::default()
            };
            leisure::perform(&mut pose, i, k as f64 / 24., true);
            scene.draw_actor(&mut image.as_mut(), Input::default(), &pose, 1. / 60., 0, 0);
            assert!(image.pixels().iter().any(|px| px.alpha() > 0));
            if let Appearance::Frames(m) = &scene.skin {
                assert!(m.playing_free_clip());
                assert_eq!(scene.hz(&pose, 8., 144), [10, 12, 10, 15][i]);
            }
        }
    }
}

#[test]
fn automatic_actions_wake_after_sleep_then_suspend_and_cancel_on_input() {
    let mut s = Scene::new(
        Options {
            arch_weight: 0,
            ball_weight: 0,
            lick_weight: 0,
            focus_weight: 0,
            free_delay: 20,
            free_interval: 45,
            sleep: 3,
            ..Default::default()
        },
        cat(),
    );
    let mut f = pointer();
    let mut pose = Pose::default();
    for t in 0..540 {
        pose = s.resident_pose(f, 1. / 60., t as f64 / 60., false);
    }
    assert_eq!(s.hz(&pose, 9., 144), 0, "can suspend before first deadline");
    assert_eq!(s.next_free_action(), Some(20.));
    let p = s.resident_pose(f, 1. / 60., 20., false);
    assert!(leisure::slot(p.state).is_some());
    assert_eq!(s.hz(&p, 20., 144), 144);
    assert!(s.next_free_action().is_none());
    let awake = s.resident_pose(f, 1. / 60., 20.7, false);
    assert!(awake.nap < 0.01);
    let asleep = s.resident_pose(f, 1. / 60., 22.5, false);
    assert_eq!(s.hz(&asleep, 22.5, 144), 0);
    assert_eq!(s.next_free_action(), Some(67.5));
    let second = s.resident_pose(f, 1. / 60., 67.5, false);
    assert!(leisure::slot(second.state).is_some() && second.state != p.state);
    f.x += 720;
    let moved = s.resident_pose(f, 1. / 60., 67.8, true);
    assert!(leisure::slot(moved.state).is_none());
    assert!(!s.leisure.playing() && s.next_free_action().is_none());
    assert!(s.motion.chasing());
}

#[test]
fn freestyle_ignores_mouse_then_returns_to_following_from_the_visible_anchor() {
    let mut ctl = Controls::default();
    let mut s = Scene::restore(
        Path::new("."),
        Options {
            free_mode: 2,
            chase_play: true,
            arch_weight: 0,
            ball_weight: 0,
            lick_weight: 0,
            focus_weight: 0,
            look_weight: 1,
            stretch_weight: 0,
            groom_weight: 0,
            play_weight: 0,
            ..Default::default()
        },
        &mut ctl,
        false,
    );
    assert!(ctl.freestyle && !s.has_pointer());
    let mut f = pointer();
    let start = s.resident_pose(f, 1. / 60., 0., true);
    f.x += 1000;
    f.down = true;
    f.wheel = 1;
    f.clicks = 1;
    let mut played = false;
    for tick in 1..150 {
        s.control(&mut ctl, false);
        let p = s.resident_pose(f, 1. / 60., tick as f64 / 60., true);
        assert_eq!(start.x, p.x);
        assert!(p.roll.abs() < 0.2);
        played |= p.state == "look";
    }
    assert!(played && s.chase_rules().is_none());
    ctl.toggle_free();
    s.control(&mut ctl, false);
    assert!(!s.play.parked && s.has_pointer());
    let f = Input {
        x: f.x,
        ..pointer()
    };
    let p = s.resident_pose(f, 1. / 60., 3., true);
    assert!(s.motion.chasing() && (p.x - start.x).abs() < 3.);
    let end = s.resident_pose(f, 1. / 60., 3.01, false);
    assert!(end.x >= p.x);
}

#[test]
fn manual_pin_runs_free_actions_even_with_automatic_mode_disabled() {
    let mut c = Controls::default();
    let mut s = Scene::restore(
        Path::new("."),
        Options {
            free_mode: 0,
            ..Default::default()
        },
        &mut c,
        false,
    );
    let p = s.resident_pose(pointer(), 1. / 60., 100., false);
    assert!(leisure::slot(p.state).is_none() && s.next_free_action().is_none());
    c.toggle_pin();
    s.control(&mut c, false);
    s.resident_pose(pointer(), 1. / 60., 100.1, false);
    assert!(s.next_free_action().is_some());
    let p = s.resident_pose(pointer(), 1. / 60., 100.6, false);
    assert!(leisure::slot(p.state).is_some() && !s.has_pointer());
    s.opt.look_weight = 0;
    s.opt.stretch_weight = 0;
    s.opt.groom_weight = 0;
    s.opt.play_weight = 0;
    s.opt.arch_weight = 0;
    s.opt.ball_weight = 0;
    s.opt.lick_weight = 0;
    s.opt.focus_weight = 0;
    let p = s.resident_pose(pointer(), 1. / 60., 102., false);
    assert!(leisure::slot(p.state).is_none() && s.next_free_action().is_none());
}

#[test]
fn pinned_fish_ignore_the_moving_cursor_and_mask_only_the_local_patch() {
    fn frame(f: Input) -> (Pose, Pixmap) {
        let mut c = Controls::default();
        let mut s = Scene::new(
            Options {
                stretch_weight: 0,
                groom_weight: 0,
                play_weight: 0,
                ..Default::default()
            },
            cat(),
        );
        c.switch(Mode::Fish);
        s.control(&mut c, true);
        let p = s.resident_pose(pointer(), 1. / 60., 1., false);
        let mut pixels = Pixmap::new(256, 256).unwrap();
        let (left, top) = (p.x.round() as i32 - 128, p.y.round() as i32 - 128);
        c.toggle_pin();
        s.control(&mut c, true);
        s.resident_pose(pointer(), 1. / 60., 1.01, false);
        let p = s.resident_pose(f, 1. / 60., 1.6, true);
        assert!(s.play.parked && !s.has_pointer() && s.chase_rules().is_none());
        assert_eq!(
            s.draw(&mut pixels.as_mut(), f, &p, 1. / 60., left, top),
            255
        );
        assert!(!s.pin_mask_changed(f.x, f.y));
        let overlap = Input {
            x: p.x.round() as i32,
            y: p.y.round() as i32,
            ..f
        };
        assert!(s.pin_mask_changed(overlap.x, overlap.y));
        let mut copy = pixels.clone();
        s.draw(&mut copy.as_mut(), overlap, &p, 1. / 60., left, top);
        assert_eq!(copy.pixel(128, 128).unwrap().alpha(), 0);
        assert!(
            !s.pin_mask_changed(overlap.x, overlap.y),
            "do not redraw for stationary clicks"
        );
        assert!(
            s.pin_mask_changed(f.x, f.y),
            "one last frame must clear the mask"
        );
        (p, pixels)
    }
    let a = frame(Input {
        x: 1500,
        y: 890,
        down: true,
        wheel: 1,
        clicks: 1,
        ..pointer()
    });
    let b = frame(Input {
        x: 100,
        y: 75,
        ..pointer()
    });
    assert_eq!((a.0.x, a.0.y), (b.0.x, b.0.y));
    assert!(a.1.data() == b.1.data());
}

#[test]
fn middle_double_pins_a_real_actor_and_the_next_burst_restores_pursuit() {
    use crate::control::Edge;
    use windows_sys::Win32::UI::WindowsAndMessaging::RI_MOUSE_MIDDLE_BUTTON_DOWN as MIDDLE;
    let mut ctl = Controls::default();
    let mut s = Scene::restore(
        Path::new("."),
        Options {
            chase_play: true,
            free_mode: 0,
            cat_3d: true,
            ..Default::default()
        },
        &mut ctl,
        false,
    );
    let mut f = pointer();
    let start = s.resident_pose(f, 1. / 60., 0., true);
    let burst = |ctl: &mut Controls, time: u32, f: Input| {
        let clicks = [time, time + 140].map(|time| Edge {
            time,
            x: f.x,
            y: f.y,
            flags: MIDDLE,
        });
        ctl.update_with_chase(&clicks, time + 140, f.x, f.y, 0, None, |_| {
            panic!("pin must not read pixels")
        });
    };
    burst(&mut ctl, 100, f);
    s.control(&mut ctl, false);
    s.resident_pose(f, 1. / 60., 0.24, true);
    f.x += 900;
    let p = s.resident_pose(f, 1. / 60., 0.76, true);
    assert!(ctl.fixed() && !s.has_pointer() && leisure::slot(p.state).is_some());
    assert_eq!(p.x, start.x);
    burst(&mut ctl, 1000, f);
    s.control(&mut ctl, false);
    let release = s.resident_pose(f, 1. / 60., 1.14, true);
    assert!(!ctl.fixed() && s.has_pointer() && s.motion.chasing());
    assert!((start.x - release.x).abs() < 3.);
}

#[test]
fn personal_3d_and_pointer_survive_reentry_but_do_not_override_live_cycling() {
    let mut c = Controls::default();
    for prop in ["wand", "laser", "bait", "none"] {
        let mut s = Scene::restore(
            Path::new("."),
            Options {
                selected: "墨团 · 改".into(),
                cat_3d: true,
                cat_rig: include_str!("../../../examples/ink-cat.rig.json").into(),
                scene_pointer: prop.into(),
                ..Default::default()
            },
            &mut c,
            false,
        );
        assert!(matches!(s.skin, Appearance::Model(_)));
        assert_eq!(c.mode, Mode::Off);
        c.switch(Mode::Pet);
        s.control(&mut c, false);
        assert_eq!(s.has_pointer(), prop != "none");
        assert_eq!(s.play.pointer, prop);
        c.cycle();
        s.control(&mut c, false);
        assert_ne!(s.play.pointer, prop);
        c.switch(Mode::Off);
        c.switch(Mode::Pet);
        assert_eq!(c.pointer, prop);
    }
}

// Optional compact contact sheet. Uses the exact actor compositor and art
// shipped in the resident. Set MOUSEFEAT_LEISURE_SHEET to the desired PNG.
#[test]
fn four_gestures_have_visible_silhouettes_and_stay_in_the_window() {
    let mut sheet = Pixmap::new(4 * 236, 2 * 204).unwrap();
    sheet.fill(tiny_skia::Color::from_rgba8(212, 238, 229, 255));
    for (row, skin) in [
        cat(),
        Appearance::model(include_str!("../../../examples/ink-cat.rig.json")),
    ]
    .into_iter()
    .enumerate()
    {
        let mut s = Scene::new(Options::default(), skin);
        let side = s.extent(2.) as u32;
        let mut image = Pixmap::new(side, side).unwrap();
        let mut counts = Vec::new();
        for i in 0..4 {
            for k in 0..14 {
                let phase = (k as f64) / 14.;
                let mut p = Pose {
                    time: 3. * i as f64 + phase * 2.,
                    scale: 2.,
                    x: side as f64 / 2.,
                    y: side as f64 / 2.,
                    spine: 0.24,
                    tail: 0.42,
                    face: 0.55,
                    ..Default::default()
                };
                leisure::perform(&mut p, i, phase, false);
                s.draw_actor(&mut image.as_mut(), Input::default(), &p, 0.08, 0, 0);
                let mut ink = 0;
                for (n, c) in image.pixels().iter().enumerate() {
                    if c.alpha() == 0 {
                        continue;
                    }
                    ink += 1;
                    let x = n as u32 % side;
                    let y = n as u32 / side;
                    assert!(x > 0 && y > 0 && x + 1 < side && y + 1 < side);
                }
                assert!(ink > 500);
                if k == [4, 7, 5, 8][i] {
                    counts.push(ink);
                    let tr =
                        Transform::from_translate(i as f32 * 236. + 149., row as f32 * 204. + 136.);
                    sheet.draw_pixmap(
                        -(side as i32) / 2,
                        -(side as i32) / 2,
                        image.as_ref(),
                        &tiny_skia::PixmapPaint::default(),
                        tr,
                        None,
                    );
                }
            }
        }
        counts.sort_unstable();
        counts.dedup();
        assert!(counts.len() >= 3);
    }
    if let Some(file) = std::env::var_os("MOUSEFEAT_LEISURE_SHEET") {
        let mut png = png::Encoder::new(
            std::io::BufWriter::new(File::create(file).unwrap()),
            sheet.width(),
            sheet.height(),
        );
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header()
            .unwrap()
            .write_image_data(sheet.data())
            .unwrap();
    }
}
