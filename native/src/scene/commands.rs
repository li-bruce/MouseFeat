use super::*;
use crate::control::{ChaseClicks, ChaseEvent};
use tiny_skia::Pixmap;

#[test]
fn chase_launch_preserves_the_selected_pet_and_partial_rig() {
    let mut controls = Controls::default();
    let settings:Options=serde_json::from_str(r#"{"Selected":"墨团","Cat3D":true,"ChasePlay":true,"BoostPercent":50,"PortalClicks":5,"CatRig":"{\"version\":1,\"clips\":{\"run\":[{\"head\":6}]}}"}"#).unwrap();
    let mut scene = Scene::restore(Path::new("."), settings, &mut controls, false);
    assert_eq!(controls.mode, Mode::Pet);
    assert!(matches!(scene.skin, Appearance::Model(_)));
    assert_eq!(scene.chase_rules(), None);
    scene.play.reading = false;
    let mut f = input();
    scene.pose(f, 1. / 60.);
    f.x = 1620;
    for _ in 0..25 {
        scene.pose(f, 1. / 60.);
    }
    assert_eq!(scene.chase_rules(), Some((true, 5)));
    controls.switch(Mode::Off);
    scene.control(&mut controls, true);
    assert!(!scene.play.effects.busy() && scene.chase_rules().is_none());
    let bird = Scene::restore(
        Path::new("."),
        Options {
            selected: "蓝羽".into(),
            chase_play: true,
            ..Default::default()
        },
        &mut controls,
        false,
    );
    assert!(matches!(bird.skin, Appearance::Frames(_)));
}

fn input() -> Input {
    Input {
        x: 210,
        y: 410,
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

#[test]
fn settling_ends_chase_input_even_if_the_speed_curve_has_time_left() {
    let mut controls = Controls::default();
    let mut scene = Scene::restore(
        Path::new("."),
        Options {
            chase_play: true,
            ..Default::default()
        },
        &mut controls,
        false,
    );
    scene.play.reading = false;
    assert_eq!(controls.mode, Mode::Pet);
    let f = input();
    scene.pose(f, 1. / 60.);
    scene.play.effects.start(ChaseEvent::Boost, scene.play.last);
    for _ in 0..30 {
        let p = scene.pose(f, 1. / 60.);
        assert!(scene.play.effects.busy());
        assert_ne!(p.state, "boost");
        assert_eq!(scene.chase_rules(), None);
    }
}

#[test]
fn optional_rules_never_teleport_by_distance_alone() {
    let mut controls = Controls::default();
    let mut scene = Scene::restore(
        Path::new("."),
        Options {
            chase_play: true,
            boost_percent: 0,
            portal_clicks: 0,
            ..Default::default()
        },
        &mut controls,
        false,
    );
    scene.play.reading = false;
    let mut f = input();
    let mut last = scene.pose(f, 1. / 60.);
    f.x = 1900;
    for _ in 0..400 {
        let p = scene.pose(f, 1. / 60.);
        assert_eq!(scene.chase_rules(), None);
        assert_eq!((p.boost, p.portal, p.gate), (0., 0., 0.));
        assert!((p.x - last.x).hypot(p.y - last.y) < 6.);
        last = p;
    }
}

#[test]
fn overlay_crosses_only_while_hidden_and_protects_the_click() {
    for mode in [Mode::Pet, Mode::Laser, Mode::Fish] {
        for hz in [30, 60, 144, 240] {
            let mut controls = Controls::default();
            let mut scene = Scene::restore(Path::new("."), Options::default(), &mut controls, true);
            controls.switch(mode);
            scene.control(&mut controls, true);
            let mut f = input();
            let dt = 1. / hz as f64;
            let mut last = scene.pose(f, dt);
            let mut taps = ChaseClicks::default();
            let mut transferred = 0;
            let mut top = 0.0_f64;
            let side = scene.extent(1.);
            let mut px = Pixmap::new(side as u32, side as u32).unwrap();
            f.x = 1700;
            for i in 0..hz * 3 {
                for at in [300, 400, 900, 1000, 1100, 1200] {
                    if i == at * hz / 1000 {
                        controls.chase_event =
                            taps.click(at as u32, f.x, f.y, scene.chase_rules().unwrap());
                        if at == 1200 {
                            assert_eq!(controls.chase_event, ChaseEvent::Portal);
                        }
                    }
                }
                scene.control(&mut controls, true);
                let p = scene.pose(f, dt);
                let moved = (p.x - last.x).hypot(p.y - last.y);
                if moved > 100. {
                    assert!(p.portal >= 0.96 && p.state == "portal");
                    transferred += 1;
                }
                if p.gate > 0. {
                    let left = p.x.round() as i32 - side / 2;
                    let y = p.y.round() as i32 - side / 2;
                    scene.draw(&mut px.as_mut(), f, &p, dt, left, y);
                    if let Some(pixel) = px.pixel((f.x - left) as u32, (f.y - y) as u32) {
                        assert_eq!(pixel.alpha(), 0);
                    }
                }
                if i < hz {
                    top = top.max(p.speed);
                }
                last = p;
            }
            let default_top = match mode {
                Mode::Pet => 336.6,
                Mode::Laser => 254.44,
                _ => 244.96,
            };
            assert!(
                top > default_top * 1.23 && top < default_top * 1.36,
                "{mode:?} {hz} speed={top}"
            );
            assert_eq!(transferred, 1);
            assert!(!scene.play.effects.busy() && (last.x - 1700.).abs() < 80.);
        }
    }
}
