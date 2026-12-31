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
#[path = "../../native/src/scene/arrival.rs"]
mod arrival;
#[path = "../../native/src/scene/attention.rs"]
mod attention;
#[path = "../../native/src/chase.rs"]
mod chase;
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

use control::ChaseEvent;
use model::{Bounds, Options, Pet, Pose};
use motion::Motion;
use scene::Input;
use std::cell::RefCell;
use tiny_skia::PixmapMut;

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Click,
    Roll,
}

// The native chase effects only read these input fields. Keep the platform
// adapter here so that loading them never brings Windows hooks into the page.
mod control {
    pub enum ChaseEvent {
        None,
        Boost,
        Portal,
    }
}
mod scene {
    pub struct Input {
        pub x: f64,
        pub y: f64,
        pub dpi: f32,
        pub bounds: super::Bounds,
    }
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
    effects: chase::Effects,
    pinned: Option<(f64, f64)>,
    gestures: bool,
    selecting: bool,
    passing: f64,
    vault: (f64, f64),
    down: bool,
    shake_age: Option<f64>,
    gesture: feline::Performance,
    tracking: attention::Tracker,
    arrival: Option<arrival::Arrival>,
    quiet_aim: Option<(f64, f64)>,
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
                gestures: true,
                ..Options::default()
            },
            motion: motion::Motion::new(),
            effects: Default::default(),
            pinned: None,
            gestures: true,
            selecting: false,
            passing: 0.,
            vault: (0., 0.),
            down: false,
            shake_age: None,
            gesture: Default::default(),
            tracking: Default::default(),
            arrival: None,
            quiet_aim: None,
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

    // Stop at the last visible anchor, even if a sprint was in progress.
    // A stationary target one head-to-toy gap ahead gives the simulation
    // a neutral pose. Idle clips may offset the rendered copy independently.
    fn pin(&mut self) {
        let p = self.pose;
        self.effects = Default::default();
        self.shake_age = None;
        self.pinned = Some((
            p.x + f64::from(GAP) * p.face.cos(),
            p.y + f64::from(GAP) * p.face.sin(),
        ));
        self.motion.resume_from(Pose {
            x: p.x,
            y: p.y,
            face: p.face,
            spine: p.spine,
            tail: p.tail,
            time: p.time,
            step: p.step,
            scale: 1.,
            paw: p.paw,
            nap: p.nap,
            ..Pose::default()
        });
    }

    fn step(&mut self, dt: f64, x: f64, y: f64, command: i32) {
        if matches!(command, -2 | -1) || self.pose.scale == 0. {
            self.pose = Pose {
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
            };
            self.motion.resume_from(self.pose);
            self.effects = Default::default();
            self.pinned = None;
            self.down = false;
            self.shake_age = None;
            self.transition = Default::default();
            self.gesture = Default::default();
            self.tracking = Default::default();
            self.quiet_aim = None;
            if let Some(catch) = &mut self.arrival {
                catch.clear();
            }
            self.sleeping = false;
            self.ready = command == -2;
            self.command_target = (x, y);
            self.action = None;
        }
        let was_pinned = self.pinned.is_some();
        match command {
            15 if !was_pinned => self.pin(),
            16 => self.pinned = None,
            _ => {}
        }
        let pin_changed = was_pinned != self.pinned.is_some();
        let (x, y) = self.pinned.unwrap_or((x, y));
        let command = if (self.pinned.is_some() && matches!(command, 13 | 14 | 17 | 18 | 20))
            || self.effects.crossing()
        {
            0
        } else {
            command
        };
        if (1..=20).contains(&command) {
            self.down = command == 17;
        }
        match command {
            13 => self.effects.start(ChaseEvent::Boost, Some(self.pose)),
            14 => self.effects.start(ChaseEvent::Portal, Some(self.pose)),
            18 => self.shake_age = Some(0.),
            _ => {}
        }
        let mut request = None;
        let trigger = matches!(command, 1..=18 | 20);
        let moved = self.motion.quiet_target(x, y).is_none()
            && (self.command_target.0 - x).hypot(self.command_target.1 - y) > 2.5;
        let interrupted = pin_changed
            || (trigger || moved) && (self.ready || self.action.is_some() || self.gesture.active());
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
                20 => Some((leisure::FOCUS, 0.)),
                _ => None,
            };
        }
        let boost = self.effects.speed(dt);
        self.motion
            .set_boost(boost * self.options.boost_percent as f64 / 100.);
        // The switch from a frozen aim to the live pointer is not a swipe.
        self.options.gestures = self.gestures && self.pinned.is_none() && !pin_changed;
        let mut pose = self.motion.advance(
            x,
            y,
            WORLD,
            dt,
            1.,
            &self.options,
            0,
            0,
            self.down || self.selecting,
            self.sleeping,
        );
        pose.boost = boost;
        self.quiet_aim = self.motion.quiet_target(x, y);
        if let Some(catch) = &mut self.arrival {
            if !self.gestures
                || self.pinned.is_some()
                || self.effects.crossing()
                || self.vault.0 > 0.
                || pose.lift > 0.
                || self.sleeping
                || self.ready
            {
                catch.clear();
            } else if self.down
                || self.selecting
                || pose.grip > 0.02
                || self.action.is_some()
                || self.shake_age.is_some()
                || pose.dizzy > 0.
                || matches!(command, 1..=12 | 17..=19)
            {
                catch.interrupt(self.motion.chasing());
            } else if !self.motion.chasing() && (self.gesture.active() || self.effects.busy()) {
                catch.clear();
            } else if let Some(trick) = catch.sample(&self.motion, &pose, &self.options, dt) {
                let (x, y) = self.quiet_aim.unwrap_or((x, y));
                self.command_target = (x, y);
                self.gesture.arrive(
                    trick,
                    &pose,
                    Input {
                        x,
                        y,
                        bounds: WORLD,
                        dpi: 1.,
                    },
                );
            }
        }
        // Sample before overlaying leisure poses. Only the controller's
        // own sidestep should trigger the extra cursor-opacity response.
        self.passing = pose.lift;
        if self.effects.crossing() {
            self.passing = 0.;
            let input = scene::Input {
                x,
                y,
                bounds: WORLD,
                // The desktop portal uses a 20-unit body radius and a
                // 15-DIP pointer margin. Match the smaller web margin so
                // the cat lands on its normal gap without a second pursuit.
                dpi: (GAP - 20) as f32 / 15.,
            };
            self.effects
                .warp(&mut pose, input, &self.options, dt, &mut self.motion);
            self.transition = Default::default();
            self.tracking = Default::default();
            self.transition.apply(&mut pose, false, dt);
            self.pose = pose;
            return;
        }
        if let Some(age) = self.shake_age {
            let t = age + dt;
            self.shake_age = (t < 1.43).then_some(t);
            let ramp = |v: f64| {
                let u = v.clamp(0., 1.);
                u * u * (3. - 2. * u)
            };
            pose.dizzy = pose.dizzy.max(ramp(t * 9.) * ramp((1.43 - t) / 0.68));
        }
        pose.state = chase::state(&pose, self.motion.chasing());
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
        let local = self.gestures
            && self.pinned.is_none()
            && !self.ready
            && !self.sleeping
            && !self.down
            && !self.selecting
            && self.vault.0 == 0.
            && !self.effects.busy()
            && !self.gesture.active()
            && self.shake_age.is_none();
        self.tracking
            .apply(&mut pose, &self.motion, (x, y), 1., local, dt);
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
        // Switching coats preserves Heitan's silhouette, anchor and gait.
        // The pose copy keeps the change local to this renderer.
        let mut p = self.pose.heitan();
        feline::follow_drag(&mut p, self.motion.chasing());
        p.scale = scale;
        // A gallery turntable rotates only the rendered copy. The pointer,
        // gesture clock, limb phase and follow trajectory remain in world space.
        p.face += self.orbit;
        p.spine += self.orbit;
        p.tail += self.orbit;
        // Tuck the paws in flight. As on the desktop, the tail bends in
        // opposition to the lean and leads the recovery before touchdown.
        let (lift, pitch) = self.vault;
        let tilt = -p.spine.cos() * pitch * lift;
        p.lift = p.lift.max(lift);
        p.lean = (p.lean + tilt).clamp(-1., 1.);
        p.tail -= 0.46 * tilt;
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        chase::draw(&mut dst, &p, cx, cy);
        if p.portal < 0.96 {
            p.scale *= 1. - p.portal as f32;
            self.actor.draw(&mut dst, &p, cx, cy, false);
            if p.cat.ball > 0. {
                feline::draw_ball(&mut dst, &p, cx, cy);
            }
        }
        // Canvas ImageData expects straight RGBA. Solid single-sample
        // surfaces are binary coverage. AA, toys and effects have fringes.
        if p.scale < 2.2 || p.cat.ball > 0. || p.gate > 0. || (p.boost > 0.03 && p.run > 0.18) {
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

/// Opt into one-shot arrivals for the interactive actor. The scripted
/// showcase, camera tests and poster keep their own deterministic timeline.
#[no_mangle]
pub extern "C" fn reactions(seed: u32) {
    PLAYER.with_borrow_mut(|p| p.arrival = Some(arrival::Arrival::seeded(seed)));
}

/// The web actor keeps a smaller gap than the Windows companion.
#[no_mangle]
pub extern "C" fn set_quiet_radius(value: i32) {
    PLAYER.with_borrow_mut(|p| p.options.quiet_radius = value.clamp(4, GAP / 2));
}

#[no_mangle]
pub extern "C" fn quiet_outer_radius() -> f64 {
    PLAYER.with_borrow(|p| p.motion.quiet_outer_radius())
}

#[no_mangle]
pub extern "C" fn quiet_pending() -> i32 {
    PLAYER.with_borrow(|p| p.motion.quiet_pending() as i32)
}

/// Drawing a brief eye/head movement must not reset the page's idle timer.
#[no_mangle]
pub extern "C" fn tracking() -> i32 {
    PLAYER.with_borrow(|p| p.tracking.moving() as i32)
}

/// The same fixed circle controls the page idle clock and the native gait.
#[no_mangle]
pub extern "C" fn quiet_radius() -> f64 {
    PLAYER.with_borrow(|p| {
        if p.quiet_aim.is_some() {
            p.motion.quiet_radius()
        } else {
            0.
        }
    })
}

#[no_mangle]
pub extern "C" fn quiet_x() -> f64 {
    PLAYER.with_borrow(|p| p.quiet_aim.map_or(0., |v| v.0))
}

#[no_mangle]
pub extern "C" fn quiet_y() -> f64 {
    PLAYER.with_borrow(|p| p.quiet_aim.map_or(0., |v| v.1))
}

#[no_mangle]
pub extern "C" fn reaction() -> i32 {
    PLAYER.with_borrow(|p| {
        if p.gesture.automatic() {
            match p.pose.state {
                "play" => 22,
                "roll" => 23,
                "click" => 24,
                _ => 0,
            }
        } else {
            0
        }
    })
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

/// 1 enables gestures, 0 disables them for synthetic camera targets.
/// -1 follows a native selection like a drag, without grabbing a toy.
#[no_mangle]
pub extern "C" fn gestures(mode: i32) {
    PLAYER.with_borrow_mut(|p| {
        p.gestures = mode > 0;
        p.selecting = mode < 0;
    });
}

/// Visual offset for the page's text jump. The DOM moves the canvas up,
/// while this pose copy folds the limbs without moving the ground anchor.
/// Tilt runs from +1 at launch to -1 on landing. Pass (0, 0) on the ground.
#[no_mangle]
pub extern "C" fn vault(lift: f64, tilt: f64) {
    PLAYER.with_borrow_mut(|p| {
        p.vault = if lift.is_finite() && tilt.is_finite() {
            (lift.clamp(0., 1.), tilt.clamp(-1., 1.))
        } else {
            (0., 0.)
        };
    });
}

/// Coordinates and elapsed seconds are independent of pixel resolution.
/// A command is an edge: send it once, then 0 on subsequent ticks.
/// -2 crouches by the toy, -1 resets to standing. 1 probes, 2/3 circle,
/// 4 stretches, 5 washes, 6 leaps, 7 sleeps, 8 wakes, 9 arches, 10 bats,
/// 11 licks, 12 looks. 13 boosts, 14 opens a portal, 15 pins, 16 releases.
/// 17 presses for a drag, 18 shakes, 19 lifts the button, 20 focuses on
/// the pointer without moving the feet. Any other action
/// also ends dragging. Coats are 0 ink, 1 ginger, 2 snow.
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
getter!(boost, boost);
getter!(gate, gate);
getter!(portal, portal);
getter!(grip, grip);
getter!(dizzy, dizzy);

#[no_mangle]
pub extern "C" fn pinned() -> i32 {
    PLAYER.with_borrow(|p| i32::from(p.pinned.is_some()))
}

/// A sidestep, unlike a playful leap, should clear the pointer hotspot.
#[no_mangle]
pub extern "C" fn pass() -> f64 {
    PLAYER.with_borrow(|p| p.passing)
}

#[no_mangle]
pub extern "C" fn busy() -> i32 {
    PLAYER.with_borrow(|p| {
        i32::from(
            p.gesture.active()
                || p.arrival.as_ref().is_some_and(arrival::Arrival::pending)
                || p.effects.busy()
                || p.pose.grip > 0.01
                || p.pose.dizzy > 0.
                || p.pose.lift > 0.
                || p.action.is_some()
                || p.motion.chasing()
                || p.pose.speed > 2.
                || (0.0 < p.pose.nap && p.pose.nap < 1.),
        )
    })
}
