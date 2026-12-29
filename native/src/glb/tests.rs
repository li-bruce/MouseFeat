use super::*;
use crate::model::STATES;
use tiny_skia::Pixmap;

fn dog() -> Model {
    let bytes = include_bytes!("../../../examples/dog/dog.glb");
    let names = STATES.map(|s| format!("Dog_{}{}", &s[..1].to_uppercase(), &s[1..]));
    Model::load(bytes, &names, 0.).expect("Blender example should import")
}
#[test]
fn dog_mesh_all_fifteen_clips_change_the_image() {
    let mut dog = dog();
    assert_eq!(dog.clips().len(), 15);
    let mut pix = Pixmap::new(320, 320).unwrap();
    for key in STATES {
        let mut samples = std::collections::HashSet::new();
        for frame in 0..5 {
            pix.fill(tiny_skia::Color::TRANSPARENT);
            let p = Pose {
                state: key,
                scale: 2.,
                rig_phase: 1. + frame as f64 / 5.,
                face: 0.29,
                ..Default::default()
            };
            dog.draw(&mut pix.as_mut(), &p, 160., 160., true);
            assert!(
                pix.pixels().iter().filter(|p| p.alpha() > 0).count() > 1000,
                "{key}"
            );
            let hash = pix.data().chunks_exact(8).step_by(7).fold(0u64, |s, p| {
                s.wrapping_mul(31)
                    .wrapping_add(u64::from_le_bytes(p.try_into().unwrap()))
            });
            samples.insert(hash);
            if std::env::var_os("MF_DOG_SHOTS").is_some() && frame == 2 {
                let file = std::fs::File::create(format!("../build/glb-dog-{key}.png")).unwrap();
                let mut png = png::Encoder::new(file, pix.width(), pix.height());
                png.set_color(png::ColorType::Rgba);
                png.write_header()
                    .unwrap()
                    .write_image_data(pix.data())
                    .unwrap();
            }
        }
        assert!(samples.len() >= 2, "static action {key}");
    }
}

#[test]
#[ignore = "release build draw timings"]
fn dog_draw_cost() {
    let mut dog = dog();
    let mut pix = Pixmap::new(200, 200).unwrap();
    let mut costs = Vec::new();
    for i in 0..1210 {
        let p = Pose {
            state: STATES[(i / 80) % 15],
            scale: 1.25,
            time: i as f64 / 60.,
            face: (i as f64 / 80.).sin() * 2.6,
            ..Default::default()
        };
        let start = std::time::Instant::now();
        pix.fill(tiny_skia::Color::TRANSPARENT);
        dog.draw(&mut pix.as_mut(), &p, 100., 100., true);
        if i >= 10 {
            costs.push(start.elapsed().as_micros())
        }
    }
    costs.sort_unstable();
    println!(
        "GLB dog 1200 draws (125%): median {} us, P95 {} us",
        costs[600], costs[1140]
    );
}

// A rigid triangle with no armature exercises the independent node-animation
// path. No fixture from a specific DCC or on-disk texture is required.
fn triangle() -> (serde_json::Value, Vec<u8>) {
    let mut bytes: Vec<u8> = [
        -1f32, -1., 0., 1., -1., 0., 0., 1., 0., // positions
        0., 0., 1., 0., 0.5, 1., // UVs
        0., 1., // input
        0., 0., 0., 1., 0., 0., // translations
    ]
    .into_iter()
    .flat_map(f32::to_le_bytes)
    .collect();
    let mut image = Vec::new();
    {
        let mut png = png::Encoder::new(&mut image, 1, 1);
        png.set_color(png::ColorType::Rgba);
        png.write_header()
            .unwrap()
            .write_image_data(&[10, 155, 203, 255])
            .unwrap();
    }
    bytes.extend(&image);
    let doc = serde_json::json!({
        "asset":{"version":"2.0"},
        "scene":0,"scenes":[{"nodes":[0]}],
        "nodes":[{"mesh":0}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"material":0}]}],
        "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}],
        "images":[{"mimeType":"image/png","bufferView":4}],
        "textures":[{"source":0}],
        "animations":[{"samplers":[{"input":2,"output":3}],
            "channels":[{"sampler":0,"target":{"node":0,"path":"translation"}}]}],
        "accessors":[
            {"type":"VEC3","componentType":5126,"bufferView":0,"count":3},
            {"type":"VEC2","componentType":5126,"bufferView":1,"count":3},
            {"type":"SCALAR","componentType":5126,"bufferView":2,"count":2},
            {"type":"VEC3","componentType":5126,"bufferView":3,"count":2}
        ],
        "bufferViews":[
            {"buffer":0,"byteLength":36},
            {"buffer":0,"byteLength":24,"byteOffset":36},
            {"buffer":0,"byteLength":8,"byteOffset":60},
            {"buffer":0,"byteLength":24,"byteOffset":68},
            {"buffer":0,"byteLength":image.len(),"byteOffset":92}
        ],
        "buffers":[{"byteLength":bytes.len()}]
    });
    (doc, bytes)
}
fn pack(doc: &serde_json::Value, bytes: &[u8]) -> Vec<u8> {
    let mut glb = b"glTF\x02\0\0\0\0\0\0\0".to_vec();
    for (tag, data, padding) in [
        (b"JSON", doc.to_string().as_bytes(), b' '),
        (b"BIN\0", bytes, 0),
    ] {
        let n = data.len().next_multiple_of(4);
        glb.extend((n as u32).to_le_bytes());
        glb.extend(tag);
        glb.extend(data);
        glb.resize(glb.len() + n - data.len(), padding);
    }
    let n = glb.len() as u32;
    glb[8..12].copy_from_slice(&n.to_le_bytes());
    glb
}

#[test]
fn rigid_textured_mesh_rebinding_fallback_and_exact_scrub() {
    let (mut doc, bytes) = triangle();
    let mut duplicate = doc["animations"][0].clone();
    duplicate["name"] = "Clip 1".into();
    doc["animations"].as_array_mut().unwrap().push(duplicate);
    let mut m = Model::load(&pack(&doc, &bytes), &[], 0.).unwrap();
    assert_eq!(
        m.clips(),
        vec![("Clip 1".into(), 1.), ("Clip 1 (2)".into(), 1.)]
    );
    let mut names = [const { String::new() }; 15];
    names[1] = "Clip 1".into();
    m.rebind(&names, 0.).unwrap();
    assert_eq!(m.duration("walk"), Some(1.));
    assert_eq!(m.duration("run"), None);
    names[1] = "Missing".into();
    assert!(m.rebind(&names, 0.).is_err());
    assert_eq!(m.duration("walk"), Some(1.));
    assert!(m.rebind(&[], 181.).is_err());
    for (key, phase, x) in [
        ("idle", 0.7, 0.),
        ("walk", 0.2, 0.2),
        ("run", 0.5, 0.5),
        ("boost", 1., 1.),
        ("look", 1., 0.),
    ] {
        let pose = Pose {
            state: key,
            rig_phase: 1. + phase,
            scale: 1.,
            ..Default::default()
        };
        m.rig.update(&pose);
        assert!((m.rig.palette[0].w_axis.x - x).abs() < 0.001);
    }
    let mut pic = Pixmap::new(160, 160).unwrap();
    let pose = Pose {
        state: "idle",
        scale: 1.,
        ..Default::default()
    };
    m.draw(&mut pic.as_mut(), &pose, 80., 80., false);
    let c = pic.pixel(80, 80).unwrap();
    assert!(c.red() < 24 && c.green() > 90 && c.blue() > c.green() && c.alpha() == 255);
}

#[test]
fn switching_clips_blends_from_the_already_displayed_pose() {
    let (doc, bytes) = triangle();
    let mut names = [const { String::new() }; 15];
    names[3] = "Clip 1".into();
    let mut m = Model::load(&pack(&doc, &bytes), &names, 0.).unwrap();
    let mut pose = Pose {
        state: "click",
        time: 0.5,
        ..Default::default()
    };
    m.rig.update(&pose);
    let displayed = m.rig.palette[0];
    pose.state = "sleep";
    pose.time = 0.7;
    m.rig.update(&pose);
    assert_eq!(displayed, m.rig.palette[0]);
    pose.time = 0.76;
    m.rig.update(&pose);
    assert!((m.rig.palette[0].w_axis.x - 0.25).abs() < 0.001);
    pose.time = 0.9;
    m.rig.update(&pose);
    assert_eq!(m.rig.palette[0], glam::Mat4::IDENTITY);
}

#[test]
fn changing_cadence_keeps_one_continuous_stride_until_the_stop() {
    // The root translates by exactly one unit per cycle, so X measures phase.
    let (mut doc, mut bytes) = triangle();
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    doc["bufferViews"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!(
            {"buffer":0,"byteLength":8,"byteOffset":bytes.len()}
        ));
    bytes.extend([0f32, 0.5].into_iter().flat_map(f32::to_le_bytes));
    doc["buffers"][0]["byteLength"] = bytes.len().into();
    doc["accessors"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!(
            {"type":"SCALAR","componentType":5126,"bufferView":5,"count":2}
        ));
    let mut run = doc["animations"][0].clone();
    run["name"] = "Run".into();
    run["samplers"][0]["input"] = 4.into();
    doc["animations"].as_array_mut().unwrap().push(run);
    let mut names = [const { String::new() }; 15];
    names[1] = "Clip 1".into();
    names[2] = "Run".into();
    let mut m = Model::load(&pack(&doc, &bytes), &names, 0.).unwrap();
    let mut sample = |state, time, rig_phase| {
        m.rig.update(&Pose {
            state,
            time,
            rig_phase,
            ..Default::default()
        });
        m.rig.palette[0].w_axis.x
    };
    assert!((sample("walk", 0.25, 0.) - 0.25).abs() < 1e-5);
    assert!((sample("run", 0.26, 0.) - 0.25).abs() < 1e-5);
    assert!((sample("run", 0.34, 0.) - 0.345).abs() < 1e-5);
    // The mean cadence during the 160 ms transition was 1.5 cycles/s.
    assert!((sample("run", 0.42, 0.) - 0.49).abs() < 1e-5);
    assert!((sample("run", 0.43, 0.) - 0.51).abs() < 1e-5);
    let before = sample("idle", 0.44, 0.);
    assert!(sample("idle", 0.45, 0.) > before);
    let interrupted = sample("idle", 0.54, 0.);
    assert!((sample("walk", 0.55, 0.) - interrupted).abs() < 1e-5);
    // Scrubbing back to the start cannot reuse a transition from the future.
    assert!((sample("walk", 0., 1.9) - 0.9).abs() < 1e-5);
    sample("run", 0.6, 0.);
    sample("idle", 0.61, 0.);
    assert_eq!(sample("idle", 0.82, 0.), 0.);
}

#[test]
fn corrupted_or_external_models_fail_before_playback() {
    use serde_json::json;
    let (doc, bytes) = triangle();
    for (path, value) in [
        ("/nodes/0", json!({"children":[0],"mesh":0})),
        ("/nodes/0/mesh", json!(99)),
        ("/images/0", json!({"uri":"external.png"})),
        ("/textures/0/source", json!(83)),
        (
            "/buffers/0",
            json!({"uri":"other.bin","byteLength":bytes.len()}),
        ),
        ("/bufferViews/0/byteLength", json!(u64::MAX)),
        ("/accessors/0/count", json!(u64::MAX)),
        ("/accessors/1/count", json!(2)),
        ("/animations/0/channels/0/target/node", json!(4)),
        ("/animations/0/channels/0/target/path", json!("weights")),
        ("/animations/0/samplers/0/output", json!(0)),
        ("/meshes/0/primitives/0/attributes/POSITION", json!(11)),
    ] {
        let mut altered = doc.clone();
        *altered.pointer_mut(path).unwrap() = value;
        assert!(
            Model::load(&pack(&altered, &bytes), &[], 0.).is_err(),
            "{path}"
        );
    }
    let mut broken = bytes.clone();
    broken[..4].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(Model::load(&pack(&doc, &broken), &[], 0.).is_err());
    let glb = pack(&doc, &bytes);
    for n in 0..glb.len() {
        assert!(Model::load(&glb[..n], &[], 0.).is_err());
    }
}
