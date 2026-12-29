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
  for (const cmd of [1, 2, 3, 4, 5, 6, 9, 10, 11, 12]) {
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
console.log("PASS Wasm memory, imports, three coats, gestures, motion, sleep and wake");
