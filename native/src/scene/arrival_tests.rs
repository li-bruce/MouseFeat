//! Cross-group checks on the production scene. Use single-weight choices
//! to make the animation traces reproducible without seeding the desktop.
use super::*;

fn pointer(x: i32) -> Input {
    Input {
        x,
        y: 400,
        dpi: 1.,
        bounds: Bounds {
            right: 1920.,
            bottom: 1080.,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn cat(model: bool, laser: bool, weights: [i32; 3]) -> Scene {
    let mut scene = Scene::restore(
        Path::new("."),
        Options {
            cat_3d: model,
            scene: if laser { "laser".into() } else { String::new() },
            free_mode: 0,
            arrival_pounce_weight: weights[0],
            arrival_spin_weight: weights[1],
            arrival_probe_weight: weights[2],
            ..Default::default()
        },
        &mut Controls::default(),
        false,
    );
    scene.play.reading = false;
    scene
}

#[test]
fn small_pointer_noise_cannot_restart_idle_but_an_intentional_pull_can() {
    let mut s = cat(true, false, [4, 2, 4]);
    s.opt.free_mode = 1;
    s.opt.free_delay = 2;
    let dt = 1. / 144.;
    for tick in 0..(144 * 3) {
        let x = if tick < 144 { 500 } else { 500 + tick % 5 - 2 };
        s.resident_pose(pointer(x), dt, tick as f64 * dt, false);
        if tick > 144 * 2 {
            assert!(s.leisure.playing() && !s.cat.active());
        }
    }
    s.resident_pose(pointer(690), dt, 3., false);
    assert!(!s.leisure.playing() && s.motion.chasing());
}

#[test]
fn one_trick_per_chase_on_both_cats_and_no_motion_feedback() {
    for hz in [30, 60, 120, 144, 240, 360] {
        let dt = 1. / hz as f64;
        for (model, laser, dpi) in [
            (false, false, 1.),
            (true, false, 1.5),
            (true, true, 1.),
            (false, true, 1.25),
        ] {
            for (weights, expected) in [
                ([1, 0, 0], "play"),
                ([0, 1, 0], "roll"),
                ([0, 0, 1], "click"),
                ([0, 0, 0], ""),
            ] {
                let mut s = cat(model, laser, weights);
                let mut count = 0;
                let mut last = false;
                let mut peak = 0.0_f32;
                let mut anchor = None;
                for i in -hz..(hz * 12) {
                    let mut f = pointer(if i < 0 || i >= 6 * hz { 330 } else { 1030 });
                    f.dpi = dpi;
                    // Sub-threshold wobble after landing cannot start a new chase.
                    if i >= 0 && i % (hz * 6) > 4 * hz {
                        f.x += i % 5 - 2;
                    }
                    let p = s.resident_pose(f, dt, i as f64 * dt, false);
                    let ground = s.play.last.unwrap();
                    let playing = p.cue.is_some();
                    if playing {
                        assert_eq!(p.cue, Some(expected));
                        assert!(s.motion.settled() && !s.motion.chasing() && i > 0);
                        assert_eq!(s.hz(&p, 5., 144), 144);
                        if !last {
                            count += 1;
                            anchor = Some((ground.x, ground.y));
                        }
                        assert_eq!(anchor, Some((ground.x, ground.y)));
                        assert!((p.x - ground.x).hypot(p.y - ground.y) < 17. * dpi as f64);
                        peak = peak.max(match expected {
                            "play" => p.lift as f32,
                            "click" => p.cat.probe,
                            _ => p.cat.turn.abs(),
                        });
                    } else if last {
                        assert_eq!(anchor, Some((p.x, p.y)));
                    }
                    last = playing;
                }
                assert_eq!(
                    count,
                    if expected.is_empty() { 0 } else { 2 },
                    "{hz}Hz model {model} laser {laser} trick {expected}"
                );
                assert!(expected.is_empty() || peak > 0.50);
                assert!(!s.cat.active() && s.next_free_action().is_none());
            }
        }
    }
}

#[test]
fn a_drag_cannot_queue_a_trick_and_a_new_chase_can_interrupt_a_spin() {
    let mut s = cat(true, true, [0, 1, 0]);
    let dt = 1. / 60.;
    s.pose(pointer(300), dt);
    for i in 0..390 {
        let p = s.pose(
            Input {
                down: i < 45,
                ..pointer(1020)
            },
            dt,
        );
        assert_eq!(p.cat.turn, 0.);
    }
    let mut turning = false;
    for _ in 0..360 {
        let p = s.pose(pointer(300), dt);
        if p.cat.turn.abs() > 0.96 {
            turning = true;
            let next = s.pose(pointer(1600), dt);
            assert!(s.motion.chasing() && next.cat.turn.abs() > 0.90);
            assert!((next.x - p.x).hypot(next.y - p.y) < 1.);
            break;
        }
    }
    assert!(turning);
    for _ in 0..20 {
        s.pose(pointer(1600), dt);
    }
    assert!(!s.cat.active());
}

#[test]
fn after_catching_the_pointer_the_idle_clock_starts_from_the_end_of_the_trick() {
    let mut s = cat(true, false, [0, 0, 1]);
    s.opt.free_mode = 1;
    s.opt.free_delay = 2;
    let dt = 1. / 60.;
    s.resident_pose(pointer(325), dt, 0., true);
    let mut end = None;
    let mut idle = None;
    for tick in 1..540 {
        let now = tick as f64 * dt;
        let p = s.resident_pose(pointer(954), dt, now, tick == 1);
        if p.cue == Some("click") {
            end = Some(now);
            assert!(!s.leisure.playing());
        }
        if s.leisure.playing() {
            idle.get_or_insert(now);
        }
    }
    assert!((2. - dt..2. + 3. * dt).contains(&(idle.unwrap() - end.unwrap())));
}

#[test]
fn a_real_text_landing_uses_only_the_idle_pool_even_while_typing() {
    for hz in [30, 60, 144, 240] {
        let dt = 1. / hz as f64;
        let mut s = cat(true, true, [0, 1, 0]);
        s.opt.free_mode = 1;
        s.opt.free_delay = 2;
        s.opt.free_interval = 3;
        s.opt.stretch_weight = 0;
        s.opt.play_weight = 0;
        s.opt.groom_weight = 0;
        s.opt.arch_weight = 0;
        s.opt.ball_weight = 0;
        s.opt.lick_weight = 0;
        let mut f = pointer(466);
        f.y = 286;
        let mut p = s.pose(f, dt);
        let to = reading::Advice {
            x: 269.,
            y: 231.,
            alpha: 1.,
            face: 0.18,
            block: Some(reading::Block {
                left: 305.,
                top: 228.,
                right: 545.,
                bottom: 365.,
                ink: true,
            }),
        };
        // Supply the screen sample once. The rest of the trace uses the
        // normal resident controller and must not request another read.
        s.play.reading = true;
        s.play.rest.anchor = Some((f.x, f.y));
        s.play.rest.quiet = 1.;
        s.play
            .rest
            .apply(f, &mut p, dt, true, false, 12., |_, _, _| Some(to));
        assert!(s.play.rest.leap.is_some());
        let mut stopped = None;
        let mut events = 0;
        let mut was_playing = false;
        for i in 1..12 * hz {
            let now = i as f64 * dt;
            if i > 3 * hz {
                f.x = 330 + (i * 220 / hz) % 190;
                // Briefly brush the exit band during each idle clip.
                f.y = if i % hz < hz / 20 { 386 } else { 286 };
                s.caret(Some((f.x, f.y)), false);
            }
            let p = s.resident_pose(f, dt, now, true);
            assert!(s.play.rest.target.is_some());
            assert_eq!(p.cat.turn, 0.);
            if !s.play.rest.animating() {
                stopped.get_or_insert(now);
                let ground = s.play.last.unwrap();
                assert_eq!((ground.x, ground.y, ground.speed), (to.x, to.y, 0.));
            }
            if s.leisure.playing() {
                assert_eq!(p.state, "look");
                assert!(now >= stopped.unwrap() + 2. - 1e-6);
                if !was_playing {
                    events += 1;
                }
            }
            was_playing = s.leisure.playing();
        }
        assert_eq!(events, 2);
    }
}
