//! Synthetic physical-pixel traces. The global pointer and reading sampler
//! are never touched, and every trace is replayed at the same wall times.
use super::*;
use crate::control::Edge;
use windows_sys::Win32::UI::WindowsAndMessaging::RI_MOUSE_MIDDLE_BUTTON_DOWN as MIDDLE;
const RATES: [i32; 5] = [30, 60, 120, 144, 240];
fn pointer(x: i32, y: i32) -> Input {
    Input {
        x,
        y,
        dpi: 1.,
        bounds: Bounds {
            right: 1920.,
            bottom: 1080.,
            ..Default::default()
        },
        ..Default::default()
    }
}
fn scene() -> (Scene, Controls) {
    let mut c = Controls::default();
    let s = Scene::restore(
        Path::new("."),
        Options {
            chase_play: true,
            cat_3d: true,
            free_mode: 0,
            arrival_pounce_weight: 0,
            arrival_spin_weight: 0,
            arrival_probe_weight: 0,
            ..Default::default()
        },
        &mut c,
        false,
    );
    (s, c)
}
fn toggle(s: &mut Scene, c: &mut Controls, t: u32, f: Input) {
    let edges = [t, t + 120].map(|time| Edge {
        flags: MIDDLE,
        time,
        x: f.x,
        y: f.y,
    });
    c.update_with_chase(&edges, t + 120, f.x, f.y, 0, None, |_| {
        panic!("pin cannot sample the display")
    });
    s.control(c, false);
}
fn angular(a: f64, b: f64) -> f64 {
    (a - b).sin().atan2((a - b).cos()).abs()
}

#[test]
fn repeated_wake_groom_and_look_cycles_keep_the_same_support() {
    // The problem appears well after the initial arrival. Alternate the
    // two multi-stroke gestures deterministically, including timer wakes.
    for hz in RATES {
        for mode in ["", "laser", "parked"] {
            let mut s = Scene::restore(
                Path::new("."),
                Options {
                    cat_3d: true,
                    scene: if mode == "laser" {
                        mode.into()
                    } else {
                        String::new()
                    },
                    distance: 12,
                    scene_distance: 15,
                    free_mode: if mode == "parked" { 2 } else { 1 },
                    sleep: 12,
                    free_delay: 5,
                    free_interval: 9,
                    look_weight: 1,
                    groom_weight: 1,
                    stretch_weight: 0,
                    play_weight: 0,
                    arch_weight: 0,
                    ball_weight: 0,
                    lick_weight: 0,
                    focus_weight: 0,
                    economy: true,
                    ..Default::default()
                },
                &mut Controls::default(),
                false,
            );
            s.play.reading = false;
            let f = pointer(960, 540);
            let mut anchor = None;
            let mut now = 0.;
            let mut rate = hz as u32;
            let mut sleeps = 0;
            let mut gestures = [0; 2];
            while now < 180. {
                let dt = 1. / f64::from(rate);
                let p = s.resident_pose(f, dt, now, false);
                let base = s.play.last.unwrap();
                assert!(base.x < 960. && base.y < 540.);
                let support = (p.x, base.y, p.spine, p.tail, p.step, p.roll);
                assert_eq!(support, *anchor.get_or_insert(support), "{hz} {mode} {now}");
                assert_eq!((p.run, p.speed), (0., 0.));
                if p.cat.head_tilt.abs() > 0.01 && p.cat.tail_sweep.abs() > 0.01 {
                    gestures[usize::from(p.state == "groom")] += 1;
                }
                rate = s.hz(&p, now, hz as u32);
                if rate == 0 {
                    assert_eq!(p.nap, 1.);
                    sleeps += 1;
                    now = s.next_free_action().unwrap();
                    rate = hz as u32;
                } else {
                    now += 1. / f64::from(rate);
                }
            }
            assert!(sleeps >= 12 && gestures.iter().all(|n| *n > 10));
        }
    }
}

#[test]
fn taps_and_small_selections_do_not_rebase_the_quiet_circle() {
    for hz in RATES {
        for dpi in [1., 1.25, 1.5, 2.] {
            let (mut s, _) = scene();
            s.play.reading = false;
            let dt = 1. / hz as f64;
            let point = |dx: f32, down| Input {
                dpi,
                down,
                ..pointer(960 + (dx * dpi).round() as i32, 540)
            };
            for _ in 0..2 * hz {
                s.pose(point(0., false), dt);
            }
            let base = s.play.last.unwrap();
            let step = |s: &mut Scene, dx, down| {
                let p = s.pose(point(dx, down), dt);
                assert_eq!(s.motion.quiet_center(), Some((960., 540.)));
                assert!(s.motion.settled() && !s.motion.chasing());
                assert_eq!((p.x, p.y, p.step), (base.x, base.y, base.step));
                p
            };
            for sign in [1., -1., 1.] {
                for _ in 0..hz / 3 {
                    assert!(step(&mut s, sign * 12., true).grip < 0.01);
                }
                for _ in 0..hz {
                    step(&mut s, sign * 12., false);
                }
            }
            step(&mut s, 12., true);
            // Gesture recognition still measures travel from the real
            // press, independently of the circle's frozen centre.
            for _ in 0..hz / 3 {
                step(&mut s, 3., true);
            }
            assert!(step(&mut s, 3., true).grip > 0.9);
            for _ in 0..hz {
                step(&mut s, 3., false);
            }
            s.pose(point(3., true), dt);
            for _ in 0..hz / 2 {
                s.pose(point(180., true), dt);
            }
            assert!(!s.motion.settled() && s.play.last.unwrap().x > base.x + 10.);
        }
    }
}

#[test]
fn quiet_gaze_leads_the_skull_and_settles_without_moving_the_body() {
    for hz in RATES {
        for dpi in [1., 1.25, 1.5, 2.] {
            let dt = 1. / hz as f64;
            let (mut s, _) = scene();
            let (mut baseline, _) = scene();
            s.play.reading = false;
            baseline.play.reading = false;
            let mut now = 0.;
            let mut tick = |s: &mut Scene, x: f32, y: f32| {
                now += dt;
                let f = Input {
                    dpi,
                    ..pointer(
                        810 + (x * dpi).round() as i32,
                        400 + (y * dpi).round() as i32,
                    )
                };
                let q = s.resident_pose(f, dt, now, false);
                // Compare at identical times, down to the last bit.
                let r = baseline.resident_pose(
                    Input {
                        x: 810,
                        y: 400,
                        ..f
                    },
                    dt,
                    now,
                    false,
                );
                assert_eq!(
                    (q.spine, q.tail, q.run, q.blink),
                    (r.spine, r.tail, r.run, r.blink)
                );
                q
            };
            let mut p = Pose::default();
            for _ in 0..2 * hz {
                p = tick(&mut s, 0., 0.);
            }
            assert!(s.motion.settled());
            let ground = |q: Pose| (q.x, q.y, q.face, q.step);
            let start = ground(p);
            for i in 0..hz {
                p = tick(&mut s, if i % 2 == 0 { 1. } else { -1. }, 0.);
                assert_eq!(p.attention, Default::default());
                assert_eq!(ground(p), start);
            }
            let mut peak = 0f32;
            for i in 0..2 * hz {
                let before = p.attention;
                p = tick(&mut s, 12., -8.);
                assert_eq!(ground(p), start);
                assert!(p.attention.head.0 >= before.head.0 - 1e-6);
                assert!(p.attention.head.1 <= before.head.1 + 1e-6);
                if i == hz / 10 {
                    assert!(p.attention.eyes.0 > p.attention.head.0 + 0.08);
                    assert_eq!(s.hz(&p, 6., 144), 144);
                }
                peak = peak.max(p.attention.tip.abs());
            }
            assert!(peak > 0.20 && p.attention.tip.abs() < 0.003);
            assert!(p.attention.head.0 > 0.48 && p.attention.head.1 < -0.24);
            assert_eq!(s.hz(&p, 6., 144), 18);
            assert_eq!(s.play.last.unwrap().attention, Default::default());
            let still = p.attention;
            // One pixel of jitter far from the centre also stays quiet.
            for i in 0..hz {
                p = tick(&mut s, if i % 2 == 0 { 11. } else { 13. }, -8.);
                assert!((p.attention.head.0 - still.head.0).abs() < 0.002);
                assert_eq!(ground(p), start);
            }
            for i in 0..2 * hz {
                let before = p.attention;
                p = tick(&mut s, if i % 2 == 0 { 17. } else { 19. }, 0.);
                assert_eq!(ground(p), start);
                assert!(!s.motion.chasing());
                if i > hz {
                    assert!((p.attention.eyes.0 - before.eyes.0).abs() < 0.001);
                    assert!(p.attention.tip.abs() < 0.015);
                }
            }
        }
    }
}

#[test]
fn moving_inside_the_circle_keeps_each_random_clip_and_its_deadline() {
    for model in [false, true] {
        for index in 0..leisure::COUNT {
            let (mut s, _) = scene();
            s.play.reading = false;
            if !model {
                s.skin = Appearance::from_pet(CAT, "墨团").unwrap();
            }
            let o = &mut s.opt;
            o.free_mode = 1;
            o.free_delay = 2;
            o.free_interval = 6;
            for (i, weight) in [
                &mut o.look_weight,
                &mut o.stretch_weight,
                &mut o.groom_weight,
                &mut o.play_weight,
                &mut o.arch_weight,
                &mut o.ball_weight,
                &mut o.lick_weight,
                &mut o.focus_weight,
            ]
            .into_iter()
            .enumerate()
            {
                *weight = i32::from(i == index);
            }
            let mut started = None;
            let mut last_phase = 0.;
            let mut ended = false;
            for tick in 0..400 {
                let t = tick as f64 / 60.;
                let dx = if t < 1. {
                    0
                } else if tick % 60 < 30 || t >= 4. {
                    12
                } else {
                    -12
                };
                let p = s.resident_pose(pointer(810 + dx, 400), 1. / 60., t, false);
                if s.leisure.playing() {
                    assert_eq!(leisure::slot(p.state), Some(leisure::FIRST + index));
                    let first = *started.get_or_insert(t);
                    assert!((first - 2.).abs() < 0.02);
                    assert!(p.free_phase >= last_phase);
                    last_phase = p.free_phase;
                    if t - first > 0.25 && index != leisure::FOCUS {
                        assert_eq!(p.attention, Default::default());
                    }
                    if index == leisure::FOCUS && (0.2..0.7).contains(&p.free_phase) {
                        assert!(s.motion.settled() && !s.motion.chasing());
                        assert_eq!(
                            (p.x, p.y, p.face),
                            s.play.last.map(|v| (v.x, v.y, v.face)).unwrap()
                        );
                        assert!(p.attention.head.0.abs() + p.attention.head.1.abs() > 0.01);
                    }
                } else if let Some(first) = started {
                    let due = s.next_free_action().unwrap();
                    assert!((due - first - leisure::duration(index) - 6.).abs() < 0.02);
                    if index == leisure::FOCUS {
                        // Finishing the clip must hand back the still-held
                        // gaze instead of looking away and reacquiring it.
                        assert!(p.attention.head.0 > 0.54);
                    }
                    ended = true;
                }
            }
            assert!(ended && last_phase > 0.98, "2D/3D {model}, clip {index}");
        }
    }
}

#[test]
fn tremor_does_not_move_or_wake_a_sleeping_pet() {
    for hz in RATES {
        for dpi in [1., 1.25, 1.5, 2.] {
            let dt = 1. / hz as f64;
            let (mut s, _) = scene();
            s.play.reading = false;
            s.opt.sleep = 3;
            let point = |x: i32| {
                let mut f = pointer((x as f32 * dpi).round() as i32, 400);
                f.dpi = dpi;
                f
            };
            s.pose(point(320), dt);
            let mut anchor = None;
            let mut p = Pose::default();
            for i in 0..10 * hz {
                // This hand tremor is large enough to trigger both the
                // old dodging predictor and repeated shake reversals.
                let wobble = if i < 3 * hz {
                    0
                } else {
                    [-16, 14, -14, 16][i as usize % 4]
                };
                p = s.resident_pose(point(810 + wobble), dt, i as f64 * dt, false);
                if i >= 3 * hz {
                    let ground = (p.x, p.y, p.face, p.step);
                    assert_eq!(ground, *anchor.get_or_insert(ground), "{hz} Hz at {dpi}x");
                    assert_eq!((p.dizzy, p.lift), (0., 0.));
                    assert!(!s.motion.chasing());
                }
            }
            assert_eq!((p.nap, s.hz(&p, 9., 240)), (1., 0));
            assert_eq!(p.attention, Default::default());
            let q = s.pose(point(116), dt);
            assert!(s.motion.chasing() && q.nap > 0.9);
        }
    }
}

#[test]
fn the_stationary_aim_preserves_caret_sampling_and_actual_cursor_protection() {
    let (mut s, _) = scene();
    let f = pointer(810, 400);
    let dt = 1. / 120.;
    s.play.reading = false;
    for _ in 0..240 {
        s.pose(f, dt);
    }
    assert_eq!(s.motion.quiet_radius(), 18.);
    s.play.pointer.clear();
    s.play.reading = true;
    s.play.rest.mouse = Some((f.x, f.y));
    s.play.rest.anchor = Some((f.x, f.y));
    s.play.rest.caret = Some((f.x, f.y));
    s.play.rest.cooldown = 100.;
    s.play.rest.checked = true;
    let mut canvas = tiny_skia::Pixmap::new(240, 240).unwrap();
    for dx in [0, -16, 14, -13, 18] {
        let q = pointer(f.x + dx, f.y);
        assert!(s.quiet_pointer(q));
        let p = s.pose(q, dt);
        assert!(s.play.rest.checked);
        assert_eq!(s.play.rest.caret, Some((f.x, f.y)));
        assert_eq!(s.play.rest.mouse, Some((f.x, f.y)));
        assert_eq!(s.draw(&mut canvas.as_mut(), q, &p, dt, 690, 280), 255);
        assert_eq!(s.guard.prev, Some((q.x, q.y)));
        assert_eq!(s.guard.projection, (0., 0.));
        assert!(!s.guard.settling);
        assert!(s.can_hold_frame(pointer(q.x - dx.signum() * 5, q.y)));
        assert!(!s.can_hold_frame(pointer(q.x - 15, q.y)));
    }
    // The last mask covers the adjacent pixel. We still need an update
    // there to start timing a possible exit from the core.
    assert!(!s.can_hold_frame(pointer(f.x + 19, f.y)));
    s.play.pointer = "laser".into();
    assert!(!s.can_hold_frame(pointer(f.x + 16, f.y)));
    for event in [
        Input { clicks: 1, ..f },
        Input { wheel: -1, ..f },
        Input { down: true, ..f },
    ] {
        assert!(!s.quiet_pointer(event));
    }
    // The circle is fixed at the original aim, even after a sample on
    // its circumference. A diagonal enters the band before either axis
    // reaches 18 and must stay there before it can disturb the caret.
    let moved = pointer(f.x + 13, f.y + 13);
    for _ in 0..18 {
        assert!(s.quiet_pointer(moved));
        s.pose(moved, dt);
        assert!(s.resolving_boundary());
        assert_eq!(s.play.rest.caret, Some((f.x, f.y)));
        assert!(s.play.rest.checked);
    }
    s.pose(moved, dt);
    assert!(!s.resolving_boundary());
    assert!(s.play.rest.caret.is_none());
    assert!(!s.play.rest.checked);
}

#[test]
fn core_edge_noise_keeps_sleep_and_a_confirmed_exit_wakes_without_more_input() {
    for hz in RATES {
        let dt = 1. / hz as f64;
        for dpi in [1., 1.25, 1.5, 2.] {
            let (mut s, _) = scene();
            s.play.reading = false;
            s.opt.sleep = 3;
            let point = |dx: i32| Input {
                dpi,
                ..pointer(810 + (dx as f32 * dpi).round() as i32, 400)
            };
            for _ in 0..6 * hz {
                s.pose(point(0), dt);
            }
            let planted = s.pose(point(0), dt);
            assert_eq!(planted.nap, 1.);
            for i in 0..3 * hz {
                let drift = if i % (hz / 8) == 0 { 16 } else { 20 };
                let f = point(drift);
                assert!(s.quiet_pointer(f));
                let p = s.pose(f, dt);
                assert_eq!(s.resolving_boundary(), drift == 20);
                assert_eq!(
                    (p.nap, p.x, p.y, p.face),
                    (1., planted.x, planted.y, planted.face)
                );
                assert_eq!((p.lift, p.dizzy), (0., 0.));
            }
            s.pose(point(0), dt);
            let before = s.pose(point(20), 2.);
            assert!(s.resolving_boundary() && before.nap == 1.);
            for _ in 0..hz {
                s.pose(point(20), dt);
            }
            let after = s.pose(point(20), dt);
            assert_eq!(after.nap, 0.);
            assert!((after.x - planted.x).hypot(after.y - planted.y) > 4. * dpi as f64);
        }
    }
}

#[test]
fn tremor_on_the_final_stride_still_allows_one_arrival_and_idle_clips() {
    for hz in RATES {
        let dt = 1. / hz as f64;
        let (mut s, _) = scene();
        s.play.reading = false;
        s.opt.free_mode = 1;
        s.opt.free_delay = 2;
        s.opt.arrival_probe_weight = 1;
        s.pose(pointer(230, 400), dt);
        let mut arrival = false;
        let mut idle = false;
        let mut count = 0;
        let mut planted = None;
        for i in 0..hz * 10 {
            let t = i as f64 * dt;
            let dx = if t < 1.8 {
                0
            } else {
                (12. * (t * 23.).sin()).round() as i32
            };
            let p = s.resident_pose(pointer(871 + dx, 400), dt, t, false);
            if p.cue == Some("click") && !arrival {
                count += 1;
            }
            arrival = p.cue == Some("click");
            idle |= s.leisure.playing();
            if t > 4. {
                let ground = s.play.last.unwrap();
                assert_eq!(
                    (ground.x, ground.y),
                    *planted.get_or_insert((ground.x, ground.y))
                );
            }
        }
        assert_eq!(count, 1, "{hz} Hz");
        assert!(idle);
    }
}
#[test]
fn near_reverse_and_edge_landings_do_not_linger_or_relaunch() {
    for hz in RATES {
        let dt = 1. / hz as f64;
        for (name, dx, dy) in [
            ("x", 640, 0),
            ("back", -310, -12),
            ("leftedge", -428, 240),
            ("diag", 440, 340),
            ("under", -40, -25),
            ("near", -64, -40),
            ("short", -105, -65),
        ] {
            let (mut s, _) = scene();
            let mut p = Pose::default();
            let mut change = 0.;
            let mut path = 0.;
            let mut peak = 0.0_f64;
            let mut chasing = 0.;
            let mut last = 0.;
            for i in -hz..=6 * hz {
                let t = i as f64 * dt;
                let mut f = pointer(
                    480 + if i > 0 { dx } else { 0 },
                    400 + if i > 0 { dy } else { 0 },
                );
                if t > 3. {
                    f.y += [0, 2, -2, 1, -1][(i * 60 / hz % 5) as usize];
                    f.x += [0, -2, 2, -1, 1][(i * 60 / hz % 5) as usize];
                }
                let q = s.pose(f, dt);
                if s.motion.chasing() {
                    chasing = t;
                }
                if q.speed > 2. || q.run > 0.01 || angular(q.face, p.face) > 0.15 * dt {
                    last = t;
                }
                if t > 3. {
                    change += angular(q.face, p.face);
                    path += (q.x - p.x).hypot(q.y - p.y);
                    peak = peak.max(q.speed);
                }
                p = q;
            }
            assert!(
                path < 0.02 && change < 0.001 && peak < 0.12,
                "{hz}/{name}: path {path:.3}, yaw {change:.3}, peak {peak:.2}"
            );
            assert!(
                chasing < 2.6 && last < 2.85,
                "{hz}/{name}: {chasing:.2}s chasing, {last:.2}s moving"
            );
            if name == "near" {
                assert!(
                    chasing < 1.05 && last < 1.4,
                    "{hz}: chase {chasing:.2}, active {last:.2}"
                );
            }
        }
    }
}
#[test]
fn edge_arrivals_plant_the_feet_at_every_scale_and_release_on_purposeful_motion() {
    // Just inside the edge bias, even a stationary cursor used to steer
    // the cat around it for several seconds after the last stride.
    for hz in RATES {
        let dt = 1. / hz as f64;
        for dpi in [1., 1.25, 1.5, 2.] {
            let (mut s, _) = scene();
            s.play.reading = false;
            let point = |x: f32, y: f32| {
                let mut f = pointer((x * dpi).round() as i32, (y * dpi).round() as i32);
                f.dpi = dpi;
                f.bounds.right *= dpi as f64;
                f.bounds.bottom *= dpi as f64;
                f
            };
            s.pose(point(480., 400.), dt);
            let mut anchor = None;
            for i in 1..=6 * hz {
                let (dx, dy) = if i > 3 * hz {
                    // Slow pen drift and a sensor resting between pixels.
                    let t = i as f32 / hz as f32;
                    (4. * (t * 3.).sin(), 3. * (t * 6.).cos())
                } else {
                    (0., 0.)
                };
                let p = s.pose(point(78. + dx, 720. + dy), dt);
                if s.motion.settled() {
                    let pose = (p.x, p.y, p.face, p.step);
                    assert_eq!(pose, *anchor.get_or_insert(pose));
                    assert!(!s.motion.chasing() && p.state == "idle");
                } else {
                    assert!(anchor.is_none() && i < 3 * hz, "{hz}Hz {dpi}x frame {i}");
                }
            }
            let q = s.pose(point(458., 600.), dt);
            let (x, y, _, _) = anchor.unwrap();
            assert!(!s.motion.settled() && s.motion.chasing());
            assert!((q.x - x).hypot(q.y - y) < 0.1);
        }
    }
}

#[test]
fn mid_stride_pin_stops_steering_and_unpins_from_the_visible_position() {
    for hz in RATES {
        let dt = 1. / hz as f64;
        let (mut s, mut c) = scene();
        let start = pointer(410, 415);
        s.pose(start, dt);
        let f = pointer(1440, 540);
        let mut p = Pose::default();
        for _ in 0..hz / 2 {
            p = s.pose(f, dt);
        }
        toggle(&mut s, &mut c, 1000, f);
        assert!(c.fixed() && p.speed > 200.);
        let anchor = p;
        for i in 1..=4 * hz {
            let t = i as f64 * dt;
            let mut f = pointer(if i % 2 == 0 { 50 } else { 1850 }, 500);
            f.down = i % 2 == 0;
            f.clicks = 1;
            f.wheel = 1;
            f.dpi = if i % 2 == 0 { 1.5 } else { 1. };
            let q = s.pose(f, dt);
            assert_eq!(
                (q.x, q.y, q.face, q.scale),
                (anchor.x, anchor.y, anchor.face, anchor.scale)
            );
            assert!(!s.motion.chasing() && !s.has_pointer());
            assert!(q.time > p.time && q.run <= p.run && q.speed <= p.speed);
            assert!(f64::from((q.tail_load - p.tail_load).abs()) < 6. * dt);
            if t > 0.3 {
                assert_eq!(
                    (q.tail_load, q.tail_sway, q.run, q.speed, q.bank),
                    (0., 0., 0., 0., 0.)
                );
                assert_eq!((q.state, q.step, q.cue), ("idle", p.step, None));
            }
            p = q;
        }
        let target = pointer(120, 260);
        toggle(&mut s, &mut c, 6000, target);
        assert!(!c.fixed() && s.has_pointer());
        for i in 0..3 * hz {
            let q = s.pose(target, dt);
            let step = (q.x - p.x).hypot(q.y - p.y);
            if i == 0 {
                assert!(step < 0.1 && s.motion.chasing());
            }
            if i == hz / 2 {
                assert!(q.speed > 90.);
            }
            assert!(step <= 337. * dt, "{hz}: jump of {step}");
            p = q;
        }
        assert!(!s.motion.chasing() && p.speed < 1.);
    }
}

#[test]
fn a_four_pixel_wobble_at_the_end_of_a_chase_does_not_move_the_feet() {
    for hz in RATES {
        let dt = 1. / hz as f64;
        for (dx, dy) in [(640, 0), (-64, -40), (-34, -22), (105, 0)] {
            let (mut s, _) = scene();
            let mut p = Pose::default();
            let (mut path, mut angle, mut transitions, mut chasing, mut peak) =
                (0., 0., 0, 0., 0.0_f64);
            for i in -hz..=7 * hz {
                let t = i as f64 * dt;
                let mut f = pointer(
                    480 + if i > 0 { dx } else { 0 },
                    400 + if i > 0 { dy } else { 0 },
                );
                if t > 0.6 {
                    f.x += (4. * (t * 34.).cos()).round() as i32;
                    f.y += (4. * (t * 26.).sin()).round() as i32;
                }
                let q = s.pose(f, dt);
                if s.motion.chasing() {
                    chasing = t;
                }
                if t > 3. {
                    path += (q.x - p.x).hypot(q.y - p.y);
                    angle += angular(q.face, p.face);
                    if q.state != p.state {
                        transitions += 1;
                    }
                    peak = peak.max(q.speed);
                }
                p = q;
            }
            assert!(path<0.01 && angle<0.001 && peak<0.1 && transitions==0 && chasing<2.6,
                "{hz}/{dx}: path={path:.3} yaw={angle:.3} peak={peak:.2} changes={transitions} chase={chasing:.2}");
        }
    }
}

#[test]
fn pin_halfway_through_a_circle_keeps_the_last_visible_anchor() {
    for hz in RATES {
        let dt = 1. / hz as f64;
        let (mut s, mut c) = scene();
        let f = pointer(960, 540);
        for _ in 0..hz {
            s.pose(f, dt);
        }
        c.action = Action::Roll;
        s.control(&mut c, false);
        let mut p = Pose::default();
        for _ in 0..hz / 2 {
            p = s.pose(f, dt);
        }
        assert!(p.cat.turn.abs() > 0.95);
        toggle(&mut s, &mut c, 2000, f);
        let pinned = s.pose(f, dt);
        assert_eq!((pinned.x, pinned.y), (p.x, p.y));
        assert!(angular(p.face, pinned.face) < 0.01 && pinned.cat.turn.abs() > 0.94);
        for _ in 0..hz {
            let q = s.pose(f, dt);
            assert_eq!((q.x, q.y), (p.x, p.y));
        }
        assert!(!s.cat.active() && s.play.last.unwrap().cat.turn == 0.);
    }
}

#[test]
fn pinned_overlay_protects_the_hotspot_and_recovers_opacity_without_a_flash() {
    let (mut s, mut c) = scene();
    let f = pointer(850, 550);
    let dt = 1. / 60.;
    let anchor = s.pose(f, dt);
    toggle(&mut s, &mut c, 500, f);
    let mut canvas = tiny_skia::Pixmap::new(224, 224).unwrap();
    let x = anchor.x.round() as i32;
    let y = anchor.y.round() as i32;
    let mut alpha = 255u8;
    for i in 0..36 {
        let cursor = if i < 12 {
            pointer(x, y)
        } else {
            pointer(1400, 150)
        };
        let p = s.pose(cursor, dt);
        let next = s.draw(&mut canvas.as_mut(), cursor, &p, dt, x - 112, y - 112);
        assert!(alpha.abs_diff(next) <= 30);
        if i < 12 {
            assert_eq!(canvas.pixel(112, 112).unwrap().alpha(), 0);
        }
        if i == 11 {
            assert!(next < 190);
        }
        alpha = next;
    }
    assert_eq!(alpha, 255);
    assert!(!s.guard.settling);
}
