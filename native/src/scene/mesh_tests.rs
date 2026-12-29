use super::*;
use crate::model::STATES;
use tiny_skia::Pixmap;

#[test]
fn portable_mesh_respects_pin_and_refresh_budget() {
    let dog = include_bytes!("../../../examples/dog/dog.glb");
    let mut pack: serde_json::Value = serde_json::from_slice(CAT).unwrap();
    let names = STATES.map(|s| format!("Dog_{}{}", s[..1].to_uppercase(), &s[1..]));
    pack["Mesh"] = serde_json::Value::String(STANDARD.encode(dog));
    pack["Name"] = "dog".into();
    pack["Mapping"] = serde_json::json!({"Version":1,"Yaw":0,"Clips":names})
        .to_string()
        .into();
    let bytes = serde_json::to_vec(&pack).unwrap();
    let skin = Appearance::from_pet(&bytes, "dog").expect("load a portable GLB");
    let mut scene = Scene::new(Options::default(), skin);
    assert!(scene.uses_mesh());
    assert_eq!(scene.hz(&Pose::default(), 0., 240), 240);
    assert_eq!(scene.hz(&Pose::default(), 0., 30), 30);
    scene.opt.economy = false;
    assert_eq!(scene.hz(&Pose::default(), 0., 144), 144);
    scene.opt.economy = true;
    scene.opt.look_weight = 0;
    scene.opt.groom_weight = 0;
    scene.opt.play_weight = 0;
    let mut c = Controls::default();
    let mut input = Input {
        x: 500,
        y: 320,
        dpi: 1.,
        bounds: Bounds {
            left: 0.,
            top: 0.,
            right: 1920.,
            bottom: 1080.,
        },
        ..Default::default()
    };
    let first = scene.resident_pose(input, 1. / 60., 0., true);
    c.toggle_pin();
    scene.control(&mut c, true);
    scene.resident_pose(input, 1. / 60., 0.1, true);
    input.x = 1100;
    input.clicks = 3;
    let resting = scene.resident_pose(input, 1. / 60., 1., true);
    assert_eq!(resting.state, "stretch");
    assert_eq!(resting.x, first.x);
    let mut frame = Pixmap::new(188, 188).unwrap();
    scene.draw(
        &mut frame.as_mut(),
        input,
        &resting,
        1. / 60.,
        first.x.round() as i32 - 94,
        first.y.round() as i32 - 94,
    );
    assert!(frame.pixels().iter().filter(|px| px.alpha() > 0).count() > 500);
    c.toggle_pin();
    scene.control(&mut c, true);
    input.clicks = 0;
    let awake = scene.resident_pose(input, 1. / 60., 2., true);
    assert!(scene.motion.chasing());
    assert!((awake.x - first.x).abs() < 4.);
    assert_eq!(scene.hz(&awake, 0., 240), 240);

    pack["Mapping"] = serde_json::json!({"Version":1,"Yaw":0,"Clips":["invalid"]})
        .to_string()
        .into();
    assert!(Appearance::from_pet(&serde_json::to_vec(&pack).unwrap(), "dog").is_none());
}
