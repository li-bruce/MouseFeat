//! Interactive ink cat. The web player links the same software renderer,
//! pursuits and gesture curves as the desktop build. Each Wasm instance
//! owns one actor and one scratch surface. No OS input, filesystem or clock.
// The desktop modules also expose operations that need Windows and
// are never reached by this player. LTO drops those unused functions.
#![allow(dead_code)]

#[path = "../../native/src"]
mod shared {
    pub mod art;
    pub mod volume;
}
use shared::{art, volume};
#[path = "../../native/src/scene/feline.rs"]
mod feline;
#[path = "../../native/src/scene/handoff.rs"]
mod handoff;
#[path = "../../native/src/leisure.rs"]
mod leisure;
#[path = "../../native/src/model.rs"]
mod model;
#[path = "../../native/src/motion.rs"]
mod motion;
#[path = "../../native/src/rig.rs"]
mod rig;
#[path = "../../native/src/surface.rs"]
mod surface;

use model::{Bounds, Options, Pet, Pose};
use std::cell::RefCell;
use tiny_skia::PixmapMut;

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Click,
    Roll,
}

const ANGLE: f64 = 0.37;
const GAP: i32 = 22;
const WORLD: Bounds = Bounds {
    left: -2200.,
    top: -2200.,
    right: 2200.,
    bottom: 2200.,
};

struct Player {
    actor: volume::Volume,
    options: Options,
    motion: motion::Motion,
    gesture: feline::Performance,
    transition: handoff::Handoff,
    action: Option<(usize, f64)>,
    sleeping: bool,
    ready: bool,
    orbit: f64,
    coat: i32,
    command_target: (f64, f64),
    pose: Pose,
    pixels: Vec<u8>,
}

impl Player {
    fn new() -> Self {
        let mut actor = volume::Volume::default();
        assert!(actor.set_rig(include_str!("../../examples/ink-cat.rig.json")));
        Self {
            actor,
            options: Options {
                // The web playfield is much smaller than the desktop.
                // Keep its logical units independent of the raster DPI.
                distance: GAP - 35,
                response: 18,
                sleep: i32::MAX,
                gestures: false,
                ..Options::default()
            },
            motion: motion::Motion::new(),
            gesture: Default::default(),
            transition: Default::default(),
            action: None,
            sleeping: false,
            ready: false,
            orbit: 0.,
            coat: 0,
            command_target: (0., 0.),
            pose: Pose::default(),
            pixels: Vec::new(),
        }
    }

    fn change_coat(&mut self, coat: i32) {
        if self.coat == coat {
            return;
        }
        let mut pet: Pet = serde_json::from_str(include_str!("../../pets/cat.pet.json")).unwrap();
        if coat == 1 {
            pet = serde_json::from_str(include_str!("../../examples/cat-3d.pet.json")).unwrap();
        } else if coat == 2 {
            pet.body = "#EFEDE3".into();
            pet.inner = "#EBAFBA".into();
            pet.iris = "#75BDEC".into();
        }
        self.actor.set_coat(&pet);
        self.coat = coat;
    }

    fn step(&mut self, dt: f64, x: f64, y: f64, command: i32) {
        if matches!(command, -2 | -1) || self.pose.scale == 0. {
            self.motion.resume_from(Pose {
                // Open on the curled phase of the existing idle loop.
                time: if command == -2 { 7.12 } else { 0. },
                x: x - f64::from(GAP) * ANGLE.cos(),
                y: y - f64::from(GAP) * ANGLE.sin(),
                face: ANGLE,
                spine: ANGLE,
                tail: ANGLE,
                scale: 1.,
                state: "idle",
                paw: 1,
                ..Pose::default()
            });
            self.transition = Default::default();
            self.gesture = Default::default();
            self.sleeping = false;
            self.ready = command == -2;
            self.command_target = (x, y);
            self.action = None;
        }
        let mut request = None;
        let trigger = (1..=12).contains(&command);
        let moved = (self.command_target.0 - x).hypot(self.command_target.1 - y) > 2.5;
        let interrupted =
            (trigger || moved) && (self.ready || self.action.is_some() || self.gesture.active());
        if trigger || interrupted || (self.sleeping && moved) {
            self.command_target = (x, y);
            self.ready = false;
            if self.gesture.active() {
                self.gesture = Default::default();
            }
            self.sleeping = command == 7;
            self.action = match command {
                1..=3 => {
                    request = Some(match command {
                        1 => (Action::Click, 1.),
                        2 => (Action::Roll, 1.),
                        _ => (Action::Roll, -1.),
                    });
                    None
                }
                4..=6 => Some(((command - 3) as usize, 0.)),
                9..=11 => Some(((command - 5) as usize, 0.)),
                12 => Some((0, 0.)),
                _ => None,
            };
        }
        let mut pose = self.motion.advance(
            x,
            y,
            WORLD,
            dt,
            1.,
            &self.options,
            0,
            0,
            false,
            self.sleeping,
        );
        pose.state = if pose.nap > 0.5 {
            "sleep"
        } else if pose.speed > 145. {
            "run"
        } else if pose.speed > 6. {
            "walk"
        } else {
            "idle"
        };
        if self.ready {
            // Watch the toy from a low crouch. The idle rig still supplies
            // breathing and tail motion. Leave the physics anchor unmodified
            // so the first pointer gesture takes over without a jump.
            pose.spine = 0.08;
            pose.face = 0.56 + 0.036 * (1.38 * pose.time).sin();
            // Take a fraction of a planted stride to separate the feet,
            // then shift just the paw without covering the collar.
            pose.run = 0.32;
            pose.step = 4.70;
            pose.lean = -0.16;
            pose.squash = 0.08;
            pose.stretch = 0.085;
            pose.cat.probe = 0.24;
            pose.paw = 1;
            pose.hit = 0.34 + 0.07 * (1.95 * pose.time).cos();
            // Counter the tip wave at the root. The raised tail curls
            // towards the body and avoids extending straight up.
            let (bend, drift) = (2.37 * pose.time).sin_cos();
            pose.tail = 0.02 - 0.38 * bend - 0.04 * drift;
            pose.tail_load = -0.82;
            pose.tail_sway = -0.08;
        } else if let Some((i, elapsed)) = self.action {
            let elapsed = elapsed + dt;
            let phase = elapsed / leisure::duration(i);
            leisure::perform(&mut pose, i, phase.min(1.), false);
            self.action = (phase < 1.).then_some((i, elapsed));
        } else {
            self.gesture.advance(&mut pose, request, false, dt);
        }
        self.transition.apply(&mut pose, interrupted, dt);
        self.pose = pose;
    }

    fn render(&mut self, w: u32, h: u32, scale: f32) -> *const u8 {
        let size = (w * h * 4) as usize;
        if size > self.pixels.capacity() {
            self.pixels.reserve_exact(size - self.pixels.len());
        }
        self.pixels.resize(size, 0);
        self.pixels.fill(0);
        let mut dst = PixmapMut::from_bytes(&mut self.pixels, w, h).unwrap();
        let mut p = self.pose;
        p.scale = scale;
        // A gallery turntable rotates only the rendered copy. The pointer,
        // gesture clock, limb phase and follow trajectory remain in world space.
        p.face += self.orbit;
        p.spine += self.orbit;
        p.tail += self.orbit;
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        self.actor.draw(&mut dst, &p, cx, cy, false);
        if p.cat.ball > 0. {
            feline::draw_ball(&mut dst, &p, cx, cy);
        }
        // Canvas ImageData expects straight RGBA. Solid single-sample
        // surfaces are binary coverage; only AA and the ball have fringes.
        if scale < 2.2 || p.cat.ball > 0. {
            for rgba in self.pixels.chunks_exact_mut(4) {
                let a = u32::from(rgba[3]);
                if a > 0 && a < 255 {
                    for c in &mut rgba[..3] {
                        *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                    }
                }
            }
        }
        self.pixels.as_ptr()
    }
}

thread_local! {
    static PLAYER: RefCell<Player> = RefCell::new(Player::new());
}

/// Set the horizontal inspection angle in radians. Supply zero to return
/// to the live camera. The value persists across draws and pose resets.
#[no_mangle]
pub extern "C" fn orbit(radians: f64) {
    PLAYER.with_borrow_mut(|p| {
        p.orbit = if radians.is_finite() {
            radians % std::f64::consts::TAU
        } else {
            0.
        };
    });
}

/// Coordinates and elapsed seconds are independent of pixel resolution.
/// A command is an edge: send it once, then 0 on subsequent ticks.
/// -2 crouches by the toy, -1 resets to standing. 1 probes, 2/3 circle,
/// 4 stretches, 5 washes, 6 leaps, 7 sleeps, 8 wakes, 9 arches, 10 bats,
/// 11 licks, 12 looks. Coats are 0 ink, 1 ginger, 2 snow.
/// The RGBA pointer is valid until the next draw. Zero means invalid input.
#[no_mangle]
pub extern "C" fn draw(
    dt: f64,
    x: f64,
    y: f64,
    scale: f64,
    w: u32,
    h: u32,
    command: i32,
    coat: i32,
) -> *const u8 {
    if !(1..=1536).contains(&w)
        || !(1..=1536).contains(&h)
        || !(1.0..=8.0).contains(&scale)
        || !dt.is_finite()
        || !x.is_finite()
        || !y.is_finite()
    {
        return std::ptr::null();
    }
    PLAYER.with_borrow_mut(|p| {
        p.change_coat(coat.clamp(0, 2));
        let dt = dt.clamp(0.0001, 0.084);
        let n = (dt * 30.).ceil() as i32;
        for i in 0..n {
            p.step(
                dt / f64::from(n),
                x.clamp(-2000., 2000.),
                y.clamp(-2000., 2000.),
                if i == 0 { command } else { 0 },
            );
        }
        p.render(w, h, scale as f32)
    })
}

macro_rules! getter {
    ($name:ident, $field:ident) => {
        #[no_mangle]
        pub extern "C" fn $name() -> f64 {
            PLAYER.with_borrow(|p| p.pose.$field)
        }
    };
}
getter!(anchor_x, x);
getter!(anchor_y, y);
getter!(speed, speed);
getter!(facing, face);
getter!(spine, spine);
getter!(nap, nap);
getter!(lift, lift);

#[no_mangle]
pub extern "C" fn busy() -> i32 {
    PLAYER.with_borrow(|p| {
        i32::from(
            p.gesture.active()
                || p.action.is_some()
                || p.motion.chasing()
                || p.pose.speed > 2.
                || (0.0 < p.pose.nap && p.pose.nap < 1.),
        )
    })
}
