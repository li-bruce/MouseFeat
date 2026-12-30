// Run against the actual shipped WebAssembly file. Node 18+, no npm install.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const binary = await readFile(new URL("../docs/site/ink.wasm", import.meta.url));
assert.doesNotMatch(binary.toString("latin1"), /[A-Z]:[\\/]|\/(?:Users|home)\//i);
const module = new WebAssembly.Module(binary);
assert.deepEqual(WebAssembly.Module.imports(module), []);
const cat = new WebAssembly.Instance(module).exports;

// The camera rotates a copy of the pose. Walking, acceleration and the
// per-frame action clock must agree with a second instance at zero yaw.
const reference = new WebAssembly.Instance(module).exports;
for (let degrees = 0; degrees <= 360; degrees++) {
  const args = [1/60, 42 * Math.sin(degrees / 46), 20, 1, 172, 172, degrees ? 0 : -1, 0];
  cat.orbit(degrees * Math.PI / 180);
  const a = cat.draw(...args);
  const b = reference.draw(...args);
  for (const key of ["anchor_x","anchor_y","speed","facing","spine","busy"]) {
    assert.equal(cat[key](), reference[key]());
  }
  if (degrees === 180 || degrees === 360) {
    const view = new Uint8Array(cat.memory.buffer, a, 172 * 172 * 4);
    const control = new Uint8Array(reference.memory.buffer, b, view.length);
    if (degrees === 180) assert.notDeepEqual(view, control);
    else assert.deepEqual(view, control);
  }
}
cat.orbit(0);

function frame(cmd = 0, x = 0, y = 0, rate = 60, scale = 1, coat = 0) {
  const side = Math.round(scale * 172);
  const address = cat.draw(1 / rate, x, y, scale, side, side, cmd, coat);
  assert.ok(address);
  for (const read of [cat.anchor_x, cat.anchor_y, cat.facing, cat.spine, cat.lift, cat.speed, cat.nap]) {
    assert.ok(Number.isFinite(read()));
  }
  return new Uint8Array(cat.memory.buffer, address, side * side * 4);
}

function visible(pixels) {
  const side = Math.sqrt(pixels.length / 4);
  let covered = 0;
  for (let i = 0; i < pixels.length; i += 4) {
    if (!pixels[i + 3]) continue;
    const x = i / 4 % side, y = Math.floor(i / 4 / side);
    assert.ok(x > 0 && x < side - 1 && y > 0 && y < side - 1, "canvas clips the cat");
    covered++;
  }
  assert.ok(covered > side * side * 0.015);
}

assert.equal(cat.draw(1 / 60, 0, 0, 4, 0, 128, -1, 0), 0);
assert.equal(cat.draw(1 / 60, 0, 0, 4, 4096, 4096, -1, 0), 0);
assert.equal(cat.draw(NaN, 0, 0, 4, 128, 128, 0, 0), 0);
const poster = frame(-2, 0, 0, 60, 6).slice();
visible(poster);
assert.ok(Math.abs(Math.hypot(cat.anchor_x(), cat.anchor_y()) - 22) < 1e-8);
for (let i = 0; i < 240; i++) frame();
assert.equal(cat.spine(), 0.08, "web greeting should hold until interaction");
frame(0, 60, 0);
assert.ok(Math.abs(cat.spine() - 0.08) < 0.02, "handoff must not snap");
for (let i = 0; i < 120; i++) frame(0, 60, 0);
assert.equal(cat.busy(), 0);

const silhouettes = [];
for (const coat of [0, 1, 2]) {
  const image = frame(-1, 0, 0, 60, 2, coat).slice();
  visible(image);
  silhouettes.push(image);
}
for (const image of silhouettes.slice(1)) {
  assert.notDeepEqual(image, silhouettes[0]);
  for (let i = 3; i < image.length; i += 4) assert.equal(image[i], silhouettes[0][i]);
}

// Elapsed seconds, not draw count or raster scale, set the pace.
for (const hz of [24, 30, 60, 120, 144, 240]) {
  frame(-1, 0, 0, hz);
  let peak = 0;
  for (let i = 0; i < hz * 2; i++) {
    const x = cat.anchor_x(), y = cat.anchor_y();
    frame(0, 100, -20, hz);
    peak = Math.max(peak, cat.speed());
    assert.ok(Math.hypot(cat.anchor_x() - x, cat.anchor_y() - y) < 260 / hz);
  }
  assert.ok(peak > 200 && peak < 230);
  assert.ok(Math.abs(cat.anchor_x() - 78.11) < 0.1);
  assert.ok(Math.abs(cat.anchor_y() + 17.82) < 0.1);
  assert.equal(cat.busy(), 0);
}

function gestures() {
  for (const cmd of [1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 20]) {
    frame(-1);
    frame(cmd);
    assert.equal(cat.busy(), 1);
    for (let i = 0; i < 100; i++) {
      const pixels = frame(0, 0, 0, 30);
      if (i % 9 === 0) visible(pixels);
      if (i === 13 && cmd === 2) assert.ok(cat.spine() < 0);
      if (i === 13 && cmd === 3) assert.ok(cat.spine() > 1);
      if (i === 21 && cmd === 6) assert.ok(cat.lift() > 0.5);
    }
    assert.equal(cat.busy(), 0);
  }
  for (const wake of [0, 8]) {
    frame(-1);
    frame(7);
    for (let i = 0; i < 90; i++) frame();
    assert.equal(cat.nap(), 1);
    for (let i = 0; i < 30; i++) frame(i === 0 ? wake : 0, wake ? 0 : 15);
    assert.equal(cat.nap(), 0);
  }
}
gestures();
const before = cat.memory.buffer.byteLength;
gestures();
assert.equal(cat.memory.buffer.byteLength, before, "memory grew repeating the same actions");

// The page owns the jump arc. Limb tucking and tail pitch are render-only,
// so the physical anchor and sidestep feedback must remain unchanged.
const onGround = frame(-1).slice();
const head = [cat.anchor_x(), cat.anchor_y()];
cat.vault(.9, 1);
const rising = frame(-1).slice();
cat.vault(.9, -1);
const falling = frame(-1).slice();
assert.notDeepEqual(rising, onGround);
assert.notDeepEqual(falling, rising);
assert.deepEqual([cat.anchor_x(), cat.anchor_y()], head);
assert.equal(cat.pass(), 0);
assert.equal(cat.lift(), 0);
cat.vault(0, 0);
assert.deepEqual(frame(-1), onGround);

// Compare a stationary pointer with noisy samples, including samples
// between braking and touchdown. The animation itself is allowed to move.
// Use two independent live players so no static reference pose is needed.
function arrival(hz, seed, expected) {
  const pair = [0, 1].map(() => new WebAssembly.Instance(module).exports);
  const [live, still] = pair;
  // Crop the raster for long physics checks. Full silhouettes are covered
  // by the existing drawing tests above.
  const sample = (actor, x, y, command = 0) =>
    actor.draw(1/hz, x, y, 1, 16, 16, command, 0);
  for (const actor of pair) {
    actor.reactions(seed);
    actor.gestures(1);
    sample(actor, 0, 0, -1);
  }
  const outputs = ["anchor_x", "anchor_y", "speed", "spine", "facing", "pass",
    "dizzy", "reaction", "busy", "nap", "quiet_x", "quiet_y", "quiet_radius"];
  const starts = [];
  let locked = false, previous = 0;
  for (let i = 0; i < 10 * hz; i++) {
    const cmd = i === 5 * hz ? 4 : i === 8 * hz ? 7 : 0;
    const r = locked ? 8 : 0;
    sample(live, 350 + r*Math.sin(i), 90 + r*Math.cos(i), cmd);
    sample(still, 350, 90, cmd);
    for (const key of outputs) assert.equal(live[key](), still[key](), key);
    locked ||= live.quiet_radius() > 0 && live.quiet_x() === 350;
    if (locked) {
      assert.ok(live.quiet_radius() >= 8 && live.quiet_radius() < 22);
      assert.equal(live.quiet_x(), 350);
      assert.equal(live.quiet_y(), 90);
    }
    if (live.reaction() && !previous) {
      assert.ok(locked && live.speed() < 6, "reaction before stopping");
      starts.push(live.reaction());
    }
    if (i === 6*hz) assert.equal(live.busy(), 1, "local jitter cancelled stretch");
    previous = live.reaction();
  }
  assert.deepEqual(starts, [expected], "one gesture per arrival");
  assert.equal(live.nap(), 1);
  assert.equal(live.busy(), 0);
  // Deliberate subpixel steps must eventually escape the original circle.
  for (let i = 1; i <= 70; i++) sample(live, 350 + .5*i, 90);
  for (let i = 0; i < 2*hz; i++) sample(live, 385, 90);
  assert.equal(live.nap(), 0);
  assert.ok(live.anchor_x() > 360);

  // A reading perch uses a synthetic aim. Landing there offers the idle
  // library without playing a second, pointer-specific arrival.
  live.gestures(0);
  const bytes = live.memory.buffer.byteLength;
  for (let i = 0; i < 7 * hz; i++) {
    live.vault(i < hz ? .8 : 0, 0);
    sample(live, 630, 20, i === 4 * hz ? 12 : 0);
    assert.equal(live.reaction(), 0);
    if (i === 4*hz + 4) assert.equal(live.busy(), 1);
  }
  assert.equal(live.busy(), 0);
  assert.equal(live.memory.buffer.byteLength, bytes);
}
// Fixed seeds exercise all three choices without a probabilistic test.
arrival(30, 1, 22);
arrival(60, 8192, 23);
arrival(144, 16383, 24);
arrival(240, 2, 22);

// Compare real pixels at identical animation times. The two instances have
// the same idle breathing and tail wave, but only one receives local motion.
{
  const a = new WebAssembly.Instance(module).exports;
  const b = new WebAssembly.Instance(module).exports;
  const side = 344;
  const pixels = (m, x, cmd) => {
    const offset = m.draw(1 / 60, x, 120, 2, side, side, cmd, 0);
    return new Uint8Array(m.memory.buffer, offset, side * side * 4);
  };
  const tick = (dx, cmd = 0) => {
    const left = pixels(a, 300 + dx, cmd);
    const right = pixels(b, 300, cmd);
    for (const key of ["anchor_x","anchor_y","facing","spine","speed","busy","nap","reaction"]) {
      assert.equal(a[key](), b[key](), key);
    }
    return [left, right];
  };
  for (let i = 0; i < 90; i++) tick(0);
  const bytes = a.memory.buffer.byteLength;
  assert.deepEqual(...tick(1));
  for (let i = 0; i < 12; i++) tick(8);
  assert.notDeepEqual(...tick(8));
  assert.equal(a.tracking(), 1);
  assert.equal(a.busy(), 0);
  for (let i = 0; i < 110; i++) tick(8);
  assert.equal(a.tracking(), 0);
  for (let i = 0; i < 144; i++) {
    const pair = tick(i % 2 ? 8 : -8, i === 0 ? 10 : 0);
    assert.equal(a.busy(), 1);
    if (i > 15 && i % 10 === 0) assert.deepEqual(...pair);
  }
  for (let i = 0; i < 60; i++) tick(0);
  tick(0, 20);
  for (let i = 0; i < 70; i++) tick(-9);
  assert.notDeepEqual(...tick(-9));
  assert.equal(a.busy(), 1);
  for (let i = 0; i < 90; i++) tick(-9);
  assert.equal(a.busy(), 0);
  tick(-9, 15);
  for (let i = 0; i < 40; i++) tick(i % 2 ? -9 : 9);
  assert.deepEqual(...tick(9));
  assert.equal(a.memory.buffer.byteLength, bytes);
}

// Test a user-adjusted radius against the shipped player's real timer.
// Crossing the edge several times must not accumulate a release.
{
  const actor = new WebAssembly.Instance(module).exports;
  const tick = x => actor.draw(1 / 60, x, 120, 1, 16, 16, 0, 0);
  for (let i = 0; i < 90; i++) tick(300);
  actor.set_quiet_radius(6);
  tick(300);
  assert.equal(actor.quiet_radius(), 6);
  assert.equal(actor.quiet_outer_radius(), 9);
  const foot = actor.anchor_x();
  for (let cycle = 0; cycle < 16; cycle++) {
    for (let j = 0; j < 6; j++) tick(307);
    assert.equal(actor.quiet_pending(), 1);
    tick(305);
    assert.equal(actor.quiet_pending(), 0);
    assert.equal(actor.quiet_x(), 300);
    assert.ok(Math.abs(actor.anchor_x() - foot) < .01);
  }
  for (let j = 0; j < 11; j++) tick(307);
  assert.equal(actor.quiet_pending(), 0);
  assert.notEqual(actor.quiet_x(), 300);
  actor.set_quiet_radius(48);
  for (let j = 0; j < 120; j++) tick(307);
  assert.equal(actor.quiet_radius(), 11);
  tick(325);
  assert.equal(actor.quiet_radius(), 0);
}

function roam() {
  // A sprint is a bounded speed increase, not a position shortcut.
  frame(-1);
  let fastest = 0;
  for (let i = 0; i < 132; i++) {
    const prev = cat.anchor_x();
    const pixels = frame(i ? 0 : 13, 900);
    if (i % 13 === 0) visible(pixels);
    assert.ok(cat.anchor_x() - prev < 345 / 60);
    fastest = Math.max(fastest, cat.speed());
  }
  assert.ok(fastest > 335 && fastest < 345);
  assert.equal(cat.boost(), 0);
  assert.ok(cat.speed() < 260);

  // One transfer in half a second. The cat must fit completely inside
  // the ring during the only permitted discontinuity in the trajectory.
  for (const hz of [30, 60, 144]) {
    frame(-1);
    let crossings = 0;
    for (let i = 0; i < hz; i++) {
      const prev = cat.anchor_x();
      const pixels = frame(i ? 0 : 14, 640, 80, hz);
      if (i % 6 === 0) visible(pixels);
      if (cat.anchor_x() - prev > 100) {
        crossings++;
        assert.ok(cat.portal() >= .96);
        assert.ok(cat.gate() >= .5 && cat.gate() < .58);
      }
    }
    assert.equal(crossings, 1);
    assert.equal(cat.gate(), 0);
    assert.equal(cat.portal(), 0);
    assert.ok(Math.abs(cat.anchor_x() - 618) < 2);
  }

  // Pin while running and send unrelated pointer traffic, including
  // attempted boosts and portals. Explicit idle actions must still play.
  frame(-1);
  for (let i = 0; i < 35; i++) frame(i ? 0 : 13, 900);
  const x = cat.anchor_x(), y = cat.anchor_y();
  for (let i = 0; i < 60; i++) {
    frame([15,13,14,17,18,19][i] || 0, Math.sin(i) * 800, 20 * i);
    assert.equal(cat.pinned(), 1);
    assert.ok(Math.hypot(cat.anchor_x() - x, cat.anchor_y() - y) < 1e-6);
    assert.equal(cat.boost() + cat.portal() + cat.dizzy() + cat.grip(), 0);
  }
  assert.equal(cat.busy(), 0);
  frame(4);
  for (let i = 0; i < 75; i++) frame(0, i * 20);
  assert.equal(cat.busy(), 1);
  assert.ok(cat.anchor_y() > y + 2);
  for (let i = 0; i < 75; i++) frame(0, -i * 20);
  assert.equal(cat.busy(), 0);
  assert.ok(Math.hypot(cat.anchor_x() - x, cat.anchor_y() - y) < 1e-6);
  frame(16, -900);
  assert.equal(cat.pinned(), 0);
  assert.ok(Math.abs(cat.anchor_x() - x) < 1);
  for (let i = 0; i < 60; i++) frame(0, -900);
  assert.ok(cat.anchor_x() < x - 120);

  for (const enabled of [0, 1]) {
    cat.gestures(enabled);
    frame(-1);
    let dodge = 0, shake = 0;
    for (let i = 0; i < 70; i++) {
      frame(0, 90 * Math.cos(i * Math.PI / 8));
      dodge = Math.max(dodge, cat.pass());
      shake = Math.max(shake, cat.dizzy());
    }
    assert.equal(dodge > .9, !!enabled);
    assert.equal(shake > .9, !!enabled);
  }
  // A two-unit approach on a high-refresh screen used to cause a full
  // sidestep. Stay planted through noise and yield to a genuine pass.
  for (const hz of [30, 60, 144, 240]) {
    frame(-1);
    const x = cat.anchor_x(), y = cat.anchor_y();
    const gap = Math.hypot(x, y);
    for (let i = 0; i < hz; i++) {
      const inward = 2 * (i % 2) / gap;
      frame(0, x * inward, y * inward, hz);
      assert.equal(cat.pass(), 0);
      assert.ok(Math.hypot(cat.anchor_x() - x, cat.anchor_y() - y) < .01);
    }
    let peak = 0;
    for (let i = 0; i < hz / 2; i++) {
      const inward = Math.min(140, 550 * i / hz) / gap;
      frame(0, x * inward, y * inward, hz);
      peak = Math.max(peak, cat.pass());
    }
    assert.ok(peak > .9, `missing dodge at ${hz} Hz`);
  }
  // A held pointer can cross the cat many times during one selection.
  // Measure total body rotation, including turns that cancel each other.
  for (const hz of [30, 60, 144, 240]) {
    frame(-1);
    let previous = cat.spine(), turn = 0;
    for (let i = 0; i < 3 * hz; i++) {
      frame(i ? 0 : 17, 48 * Math.sin(4 * Math.PI * i / hz), 0, hz);
      const delta = cat.spine() - previous;
      if (i > hz / 4) turn += Math.abs(Math.atan2(Math.sin(delta), Math.cos(delta)));
      previous = cat.spine();
      assert.equal(cat.dizzy() + cat.pass(), 0);
    }
    assert.ok(turn < 1, `${hz} Hz: dragged body rotated ${turn} radians`);
    assert.ok(cat.grip() > .95);
    frame(19);
  }
  cat.gestures(-1);
  frame(-1);
  for (let i = 0; i < 90; i++) {
    frame(0, 90 * Math.cos(i * Math.PI / 8));
    assert.equal(cat.grip() + cat.dizzy() + cat.pass(), 0);
  }
  cat.gestures(1);
  frame(-1);
  for (let i = 0; i < 20; i++) frame(i ? 0 : 17, i * 4);
  assert.ok(cat.grip() > .95);
  for (let i = 0; i < 20; i++) frame(i ? 0 : 19, 80);
  assert.ok(cat.grip() < .01);
  frame(-1);
  frame(18);
  for (let i = 0; i < 10; i++) frame();
  assert.ok(cat.dizzy() > .95);
  for (let i = 0; i < 90; i++) frame();
  assert.equal(cat.dizzy(), 0);
  assert.equal(cat.busy(), 0);
}
roam();
const warmed = cat.memory.buffer.byteLength;
roam();
assert.equal(cat.memory.buffer.byteLength, warmed, "memory grew repeating the full-page interactions");
console.log("PASS Wasm memory, imports, coats, gestures, motion, quiet area, arrivals, rest, sleep, vault, boost, portal, pin, drag, dodge and shake");
