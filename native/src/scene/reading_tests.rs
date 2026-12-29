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
