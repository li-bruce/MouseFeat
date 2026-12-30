//! Exercise both raw mouse gestures and configurable interaction commands
//! against the production follower, with no window or system input.
use super::*;

fn settled(model: bool, mapped: bool) -> (Scene, Controls, Input) {
    let mut ctl = Controls::default();
    let mut scene = Scene::restore(
        Path::new("."),
        Options {
            cat_3d: model,
            chase_play: mapped,
            ..Default::default()
        },
        &mut ctl,
        false,
    );
    scene.play.reading = false;
    let input = Input {
        x: 305,
        y: 420,
        dpi: 1.,
        bounds: Bounds {
            right: 1920.,
            bottom: 1080.,
            ..Default::default()
        },
        ..Default::default()
    };
    for _ in 0..120 {
        scene.pose(input, 1. / 60.);
    }
    (scene, ctl, input)
}

#[test]
fn dragging_wakes_the_cat_and_leaves_its_stride_free_until_it_stops() {
    let dt = 1. / 60.;
    for model in [false, true] {
        let (mut s, mut c, mut f) = settled(model, false);
        f.down = true;
        c.action = Action::Sleep;
        s.control(&mut c, true);
        for _ in 0..30 {
            s.pose(f, dt);
        }
        assert!(s.pose(f, dt).nap > 0.9);
        f.x = 920;
        for _ in 0..55 {
            s.pose(f, dt);
        }
        let moving = s.pose(f, dt);
        assert!(moving.grip > 0.95 && moving.speed > 150. && moving.nap < 0.01);
        let mut drawn = moving;
        feline::follow_drag(&mut drawn, s.motion.chasing());
        assert_eq!((drawn.grip, drawn.hit, drawn.cat.probe), (0., 0., 0.));
        assert_eq!(drawn.state, "chase");
        assert_eq!((drawn.step, drawn.run), (moving.step, moving.run));

        for _ in 0..240 {
            s.pose(f, dt);
        }
        let mut stopped = s.pose(f, dt);
        assert!(stopped.grip > 0.95 && stopped.speed < 1.);
        feline::follow_drag(&mut stopped, s.motion.chasing());
        assert_eq!(stopped.grip, 0.);
        assert!(stopped.hit > 0.65 && stopped.cat.probe > 0.6);
        f.down = false;
        for _ in 0..20 {
            s.pose(f, dt);
        }
        let mut released = s.pose(f, dt);
        feline::follow_drag(&mut released, s.motion.chasing());
        assert!(released.hit < 0.01 && released.cat.probe < 0.01);
    }
}

#[test]
fn dragging_just_after_a_hold_does_not_flash_a_fully_curled_pose() {
    let (mut s, mut c, mut f) = settled(true, true);
    let dt = 1. / 60.;
    f.down = true;
    s.pose(f, dt);
    c.action = Action::Sleep;
    s.control(&mut c, true);
    f.x += 5;
    s.pose(f, dt);
    let entering = s.pose(f, dt).nap;
    assert!(entering > 0. && entering < 0.1);
    f.x += 8;
    let exiting = s.pose(f, dt).nap;
    assert!((entering - exiting).abs() < 0.1);
    for _ in 0..4 {
        s.pose(f, dt);
    }
    assert_eq!(s.pose(f, dt).nap, 0.);
}

#[test]
fn wheel_is_a_grounded_signed_lap_and_cannot_drag_the_anchor() {
    for (model, mapped) in [(false, false), (true, true), (true, false), (false, true)] {
        for sign in [1, -1] {
            let (mut s, mut c, f) = settled(model, mapped);
            let start = s.play.last.unwrap();
            if mapped {
                c.action = Action::Roll;
                c.sign = sign as f64;
                s.control(&mut c, true);
            }
            let mut peak = 0_f32;
            let mut previous = start;
            let mut turn = 0.;
            for tick in 0..110 {
                let p = s.pose(
                    Input {
                        wheel: if tick == 0 { sign } else { 0 },
                        ..f
                    },
                    1. / 60.,
                );
                let delta = p.spine - previous.spine;
                let yaw = delta.sin().atan2(delta.cos());
                assert!(yaw.abs() < 0.17);
                turn += yaw;
                assert_eq!((p.roll, p.tuck, p.lift), (0., 0., 0.));
                assert!(p.cat.turn * sign as f32 <= 0.);
                peak = peak.max(p.cat.coil);
                assert_eq!(s.play.last.unwrap().cat.coil, 0.);
                previous = p;
            }
            assert!(peak > 0.99);
            assert!((turn + sign as f64 * std::f64::consts::TAU).abs() < 0.03);
            assert!(!s.cat.active());
            assert!((previous.x - start.x).hypot(previous.y - start.y) < 0.5);
        }
    }
}

#[test]
fn chasing_cancels_a_lap_and_drops_raw_and_mapped_wheel_bursts() {
    for (model, mapped) in [(false, false), (true, true)] {
        let (mut s, mut c, mut f) = settled(model, mapped);
        for tick in 0..250 {
            if tick == 31 {
                f.x = 1650;
            }
            if tick == 63 {
                f.x = 405;
                f.y = 120;
            }
            let wheel = if tick < 85 {
                if tick % 3 == 0 {
                    1
                } else {
                    -1
                }
            } else {
                0
            };
            if mapped && wheel != 0 {
                c.action = Action::Roll;
                c.sign = wheel as f64;
                s.control(&mut c, true);
            }
            let p = s.pose(Input { wheel, ..f }, 1. / 60.);
            assert_eq!(p.roll, 0.);
            if tick == 30 {
                assert!(p.cat.coil > 0.99);
            }
            if tick == 31 {
                assert!(
                    p.run > 0.68,
                    "no one-frame stop between turning and running"
                );
            }
            if tick >= 31 {
                assert_ne!(p.state, "roll");
            }
            if tick > 46 {
                assert_eq!(p.cat.turn, 0.);
                assert!(!s.cat.active());
            }
        }
    }
}

#[test]
fn stationary_tap_recoils_before_reaching_and_pin_cancels_it() {
    let (mut s, mut ctl, f) = settled(true, true);
    ctl.action = Action::Click;
    s.control(&mut ctl, true);
    for tick in 0..36 {
        let p = s.pose(f, 1. / 60.);
        if tick == 10 {
            assert!(p.cat.back > 0.84 && p.cat.probe < 0.36);
        }
        if tick == 32 {
            assert!(p.cat.back > 0.96 && p.cat.probe > 0.98 && p.hit > 0.98);
        }
    }
    ctl.toggle_pin();
    s.control(&mut ctl, true);
    let p = s.pose(
        Input {
            wheel: 1,
            clicks: 1,
            ..f
        },
        1. / 60.,
    );
    // The command cancels immediately. The extended paw must come back
    // smoothly instead of snapping to the floor in a single refresh.
    assert!(!s.cat.active());
    assert!(p.cat.probe > 0.90 && p.cat.turn == 0.);
    let mut reach = p.cat.probe;
    for _ in 0..16 {
        let p = s.pose(f, 1. / 60.);
        assert!((0.0..0.11).contains(&(reach - p.cat.probe)));
        assert_eq!(p.cat.turn, 0.);
        reach = p.cat.probe;
    }
    assert_eq!(reach, 0.);
}

#[test]
fn cat_only_weights_are_independent_and_old_empty_pools_stay_empty() {
    let mut opt =
        Options::read(br#"{"LookWeight":0,"StretchWeight":0,"GroomWeight":0,"PlayWeight":0}"#)
            .unwrap();
    assert_eq!(
        (
            opt.arch_weight,
            opt.ball_weight,
            opt.lick_weight,
            opt.focus_weight
        ),
        (0, 0, 0, 0)
    );
    opt.ball_weight = 8;
    let mut sched = Schedule::default();
    let rules = Rules::from_options(&opt, true, false);
    assert!(sched.sample(0., rules, true, leisure::duration).is_none());
    assert!(sched.deadline().is_none());
    let rules = Rules::from_options(&opt, true, true);
    sched.sample(0., rules, true, leisure::duration);
    assert_eq!(
        sched.sample(0.5, rules, true, leisure::duration),
        Some((5, 0.))
    );
    for i in 0..4 {
        let mut p = Pose::default();
        leisure::perform(&mut p, 5, 0.17 + 0.22 * i as f64, false);
        assert!(p.cat.bat > 0.99 && p.cat.ball_x.abs() > 17.8);
        assert_eq!(p.cat.ball_x > 0., i % 2 == 0);
        let mut fade = leisure::Release::default();
        fade.remember(5, p.free_phase, 0.);
        let mut q = Pose::default();
        fade.settle(&mut q, 0.075);
        assert!(q.cat.ball > 0. && q.cat.ball < 0.51);
    }
}

#[test]
fn the_same_3d_rig_keeps_a_personal_coat_after_reload() {
    let dir = std::env::temp_dir().join(format!("mf-coat-check-{}", std::process::id()));
    let pets = dir.join("Pets");
    std::fs::create_dir_all(&pets).unwrap();
    let raw = std::str::from_utf8(CAT)
        .unwrap()
        .replace("墨团", "金猫")
        .replace("#242431", "#D88A43");
    let file = pets.join("pet-金猫.pet.json");
    std::fs::write(&file, raw.as_bytes()).unwrap();
    let opt = Options {
        cat_3d: true,
        cat_rig: r#"{"version":1}"#.into(),
        selected: "金猫".into(),
        ..Default::default()
    };
    let image = |skin: Appearance| {
        let mut pixels = tiny_skia::Pixmap::new(240, 240).unwrap();
        let mut scene = Scene::new(opt.clone(), skin);
        let mut p = Pose {
            x: 120.,
            y: 120.,
            scale: 1.,
            state: "idle",
            ..Default::default()
        };
        leisure::perform(&mut p, 5, 0.39, false);
        scene.draw_actor(&mut pixels.as_mut(), Input::default(), &p, 1. / 60., 0, 0);
        pixels
    };
    let a = image(Appearance::selected(&dir, &opt));
    let b = image(Appearance::model(&opt.cat_rig));
    assert!(a.data() != b.data());
    assert!(a
        .pixels()
        .iter()
        .zip(b.pixels())
        .all(|(x, y)| x.alpha() == y.alpha()));
    std::fs::remove_file(file).unwrap();
    let _ = std::fs::remove_dir(&pets);
    let _ = std::fs::remove_dir(&dir);
}
