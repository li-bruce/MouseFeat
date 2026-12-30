//! Scripted pointer and insertion-point traces. Never sample the desktop.
use super::*;

fn paragraph() -> (Input, Pose, reading::Advice) {
    let f = Input {
        x: 320,
        y: 200,
        dpi: 1.,
        bounds: Bounds {
            right: 1280.,
            bottom: 720.,
            ..Default::default()
        },
        ..Default::default()
    };
    let p = Pose {
        x: 273.,
        y: 200.,
        scale: 1.,
        ..Default::default()
    };
    let to = reading::Advice {
        x: 164.,
        y: 200.,
        alpha: 1.,
        face: 0.18,
        block: Some(reading::Block {
            left: 200.,
            right: 500.,
            top: 197.,
            bottom: 315.,
            ink: true,
        }),
    };
    (f, p, to)
}

#[test]
fn brushing_the_corner_and_line_edges_neither_restarts_chase_nor_resamples() {
    for hz in [30, 60, 144, 240] {
        let (mut f, mut p, to) = paragraph();
        let dt = 1. / hz as f64;
        let mut rest = Rest::default();
        let mut reads = 0;
        for i in 0..6 * hz {
            if i >= 2 * hz {
                // Cross the old pointer exclusion radius, then hover just
                // outside the last line with short trips into the gutter.
                f.x = if i < 4 * hz { 196 + i % 8 } else { 420 };
                f.y = if i < 4 * hz {
                    200
                } else if i % hz < hz / 12 {
                    338
                } else {
                    326
                };
                p.tail_load = 1.;
                p.tail_sway = -1.;
            }
            assert!(!rest.apply(f, &mut p, dt, true, false, 9., |_, _, _| {
                reads += 1;
                Some(to)
            }));
            rest.draw_leap(&mut p, f, dt);
            if i >= 2 * hz {
                assert_eq!((p.x, p.y, p.run, p.speed), (to.x, to.y, 0., 0.));
                assert!(p.tail_load.abs() + p.tail_sway.abs() < 0.001);
            }
        }
        assert_eq!(reads, 1);
        assert!(!rest.animating());
        // A real departure through the same narrow gutter still releases.
        f.y = 338;
        let mut exit = 0.;
        while exit < 0.3 {
            exit += dt;
            if rest.apply(f, &mut p, dt, true, false, 9., |_, _, _| unreachable!()) {
                break;
            }
            assert!(rest.animating());
        }
        assert!((0.13..0.18).contains(&exit));
        assert!(rest.target.is_none());
    }
}

#[test]
fn typing_with_the_cursor_on_the_perch_fades_once_even_if_the_caret_flickers() {
    let (mut f, mut p, to) = paragraph();
    let mut rest = Rest::default();
    f.x = to.x as i32;
    let mut reads = 0;
    let mut opacity = 1.;
    for i in 0..360 {
        match i % 60 {
            0 => rest.caret(Some((320, 210))),
            56 => rest.caret(None),
            _ => {}
        }
        assert!(
            !rest.apply(f, &mut p, 1. / 60., true, false, 9., |input, _, typing| {
                assert!(typing);
                assert_eq!(input.x, 320);
                reads += 1;
                Some(to)
            })
        );
        assert!(rest.opacity() <= opacity);
        opacity = rest.opacity();
        assert_eq!((p.x, p.y), (273., 200.));
    }
    assert_eq!(reads, 1);
    assert!((opacity - 0.22).abs() < 0.001);
}

#[test]
fn first_steps_already_face_the_walk_instead_of_the_final_rest_direction() {
    let (f, mut p, to) = paragraph();
    let mut rest = Rest::default();
    rest.caret(Some((f.x, f.y)));
    p.face = std::f64::consts::PI;
    for _ in 0..24 {
        rest.apply(f, &mut p, 1. / 60., true, false, 9., |_, _, _| Some(to));
        assert!((p.face - std::f64::consts::PI).abs() < 0.001);
    }
    assert!(p.speed > 50.);
}

#[test]
fn the_final_turn_finishes_before_the_perch_can_idle() {
    for hz in [30, 60, 120, 144, 240, 360] {
        for typing in [false, true] {
            let (f, from, to) = paragraph();
            let dt = 1. / hz as f64;
            let mut rest = Rest::default();
            if typing {
                rest.caret(Some((f.x, f.y)));
            }
            let mut previous = from;
            let mut settled = false;
            let mut lifted = false;
            let angle = |x: f64| x.sin().atan2(x.cos());
            for _ in 0..3 * hz {
                let mut p = from;
                rest.apply(f, &mut p, dt, true, false, 9., |_, _, _| Some(to));
                rest.draw_leap(&mut p, f, dt);
                lifted |= p.lift > 0.8;
                if rest.target.is_some() && !rest.animating() {
                    for heading in [p.face, p.spine, p.tail] {
                        assert!(
                            angle(heading - to.face).abs() < 1e-6,
                            "{hz} Hz, typing={typing}, idle with {:.2} rad left to turn",
                            angle(heading - to.face)
                        );
                    }
                    assert_eq!(
                        (p.x, p.y, p.lift, p.squash, p.run, p.speed),
                        (to.x, to.y, 0., 0., 0., 0.)
                    );
                    if settled {
                        assert_eq!(
                            (p.face, p.spine, p.tail, p.step),
                            (previous.face, previous.spine, previous.tail, previous.step)
                        );
                    }
                    settled = true;
                }
                previous = p;
            }
            assert!(settled && lifted != typing);
        }
    }
}

#[test]
fn leaving_text_cannot_reveal_a_hidden_gesture_for_one_frame() {
    let (mut f, mut p, to) = paragraph();
    let mut rest = Rest::default();
    for _ in 0..240 {
        rest.apply(f, &mut p, 1. / 60., true, false, 9., |_, _, _| Some(to));
        rest.draw_leap(&mut p, f, 1. / 60.);
    }
    let mut hidden = Pose {
        time: 4.1,
        pass_age: 0.16,
        lift: 0.9,
        tuck: 0.7,
        dizzy: 0.35,
        blink: 0.9,
        ..p
    };
    f.x = 90;
    assert!(
        rest.apply(f, &mut hidden, 1. / 60., true, true, 9., |_, _, _| {
            unreachable!()
        })
    );
    assert_eq!((hidden.x, hidden.y, hidden.time), (to.x, to.y, 4.1));
    assert_eq!(
        (hidden.lift, hidden.tuck, hidden.dizzy, hidden.blink),
        (0., 0., 0., p.blink)
    );
}

#[test]
fn registering_and_leaving_an_already_safe_margin_does_not_recalibrate() {
    let (mut f, _, mut to) = paragraph();
    let mut scene = Scene::new(Options::default(), Appearance::model(""));
    let dt = 1. / 60.;
    scene.opt.sleep = 3;
    for _ in 0..360 {
        scene.pose(f, dt);
    }
    let mut p = scene.play.last.unwrap();
    assert!(scene.motion.settled() && p.nap == 1.);
    let base = (p.x, p.y, p.face, p.spine, p.tail);
    let centre = scene.motion.quiet_center();
    (to.x, to.y, to.face) = (p.x, p.y, p.face);
    let rest = &mut scene.play.rest;
    rest.anchor = Some((f.x, f.y));
    rest.quiet = 1.;
    for _ in 0..60 {
        rest.apply(f, &mut p, dt, true, false, 3., |_, _, _| Some(to));
        assert_eq!((p.x, p.y, p.face, p.spine, p.tail), base);
        assert_eq!(p.nap, 1.);
    }
    assert!(rest.resting_at_margin());
    f.x += 9;
    for tick in 0..120 {
        f.down = tick < 5;
        let q = scene.pose(f, dt);
        assert_eq!(scene.motion.quiet_center(), centre);
        assert_eq!((q.x, q.y, q.face, q.spine, q.tail), base);
    }
}

#[test]
fn a_caret_wakes_a_sleeping_cat_without_a_pose_jump() {
    for hz in [30, 60, 120, 144, 240, 360] {
        let (f, mut p, to) = paragraph();
        let mut rest = Rest::default();
        rest.caret(Some((f.x, f.y)));
        p.nap = 1.;
        let dt = 1. / hz as f64;
        for _ in 0..hz / 2 {
            let last = p.nap;
            rest.apply(f, &mut p, dt, true, false, 9., |_, _, _| Some(to));
            assert!((0.0..=7. * dt).contains(&(last - p.nap)));
        }
        assert_eq!(p.nap, 0.);
    }
}

#[test]
fn a_faded_pet_without_a_clear_margin_never_starts_a_random_action() {
    let (mut f, _, to) = paragraph();
    f.x = to.x as i32;
    let dt = 1. / 60.;
    let mut scene = Scene::new(Options::default(), Appearance::model(""));
    let mut p = scene.pose(f, dt);
    let anchor = (p.x, p.y);
    scene.play.reading = true;
    let rest = &mut scene.play.rest;
    rest.anchor = Some((f.x, f.y));
    rest.quiet = 1.;
    rest.apply(f, &mut p, dt, true, false, 12., |_, _, _| Some(to));
    assert!(rest.target.unwrap().alpha < 1.);
    for tick in 1..15 * 60 {
        let p = scene.resident_pose(f, dt, tick as f64 * dt, false);
        assert_eq!((p.x, p.y), anchor);
        assert!(scene.next_free_action().is_none());
        assert!(!scene.leisure.playing() && !scene.cat.active());
    }
}
