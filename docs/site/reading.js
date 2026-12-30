// All distances are in CSS pixels. The pointer handler only identifies a
// possible text node. Measure that one run after a dwell, never on every move.
const prose = "p,h1,h2,h3,li,td,th";
const controls = "a,button,input,textarea,select,summary,dialog,[contenteditable],.stage,.sr-only,#playground";
const clamp = (n, a, b) => Math.max(a, Math.min(b, n));
function smooth(t) {
  t = clamp(t, 0, 1);
  return t * t * (3 - 2 * t);
}

function outsideBy(r, x, y) {
  return Math.max(r.left - x, x - r.right, r.top - y, y - r.bottom);
}

function margin(node, {x, y, w, h, unit:s}, previous) {
  const range = document.createRange();
  range.selectNodeContents(node);
  const b = range.getBoundingClientRect();
  if (!b.width || !b.height || b.top >= h || b.bottom <= 0) return null;
  // Compare with the last committed box so many small scrolls still add
  // up. A few pixels cannot flip the choice of side at a viewport edge.
  if (node === previous?.node && ["left", "right", "top", "bottom"].every(
    key => Math.abs(b[key] - previous.b[key]) < 5*s)) return previous;

  // Prefer an outside corner, then the space over or below the paragraph.
  // On a narrow screen with text on every side, fade near a corner.
  // The renderer anchors at the head. Leave room for a raised tail on
  // the text side even if the actor approached facing away from the block.
  const left = b.left - 58 * s, right = b.right + 58 * s;
  const top = b.top - 12 * s;
  const corner = clamp(x < (b.left + b.right) / 2 ? b.left : b.right, 54*s, w - 54*s);
  let best = null;
  for (const [cx, cy, penalty] of [
    [left, top, 0], [right, top, 0],
    [corner, b.top - 47 * s, 400], [corner, b.bottom + 50 * s, 480]
  ]) {
    if (cx < 50*s || cx > w - 50*s || cy < 45*s || cy > h - 41*s) continue;
    const occupied = document.elementFromPoint(cx, cy)?.closest(prose + "," + controls);
    const distance = Math.hypot(cx - x, cy - y);
    const cost = distance + s * (penalty + (occupied ? 800 : 0));
    if (best && cost >= best.cost) continue;
    best = { b, cost, cx, cy, fade:occupied ? .18 : 1 };
  }
  if (!best) return { b, x:corner, y:clamp(top, 0, h), fade:.12 };

  // The gait stops one snout length short of its target. Recomputing this
  // direction from a settled actor magnifies subpixel layout noise into a
  // full turn. Carry the last approach direction for small layout changes.
  const {cx, cy} = best;
  const shift = previous?.cx != null ? Math.hypot(cx - previous.cx, cy - previous.cy) : Infinity;
  if (shift < 28*s) {
    best.x = previous.x + (cx - previous.cx);
    best.y = previous.y + (cy - previous.cy);
  } else {
    const extra = 22 * s / Math.max(1, Math.hypot(cx - x, cy - y));
    best.x = cx + (cx - x) * extra;
    best.y = cy + (cy - y) * extra;
  }
  return best;
}

// Project the existing walk onto a leap, as in native/src/scene/vault.rs.
// Ground travel stays with Rust. Only consider a clear crossing between
// opposite sides with enough room for take-off, the crest and the landing.
function crossing(now, {x, y, unit:s}, tx, ty, b) {
  const dx = tx - x, dy = ty - y, length = Math.hypot(dx, dy);
  if (length < 84*s || length > 460*s) return null;
  const ax = dx / length, ay = dy / length;
  const span = length - 22*s;
  const room = Math.min(y, y + span * ay) - 44*s;
  if (room < 34*s) return null;
  let enter = 0, exit = span;
  for (const [a, p, lo, hi] of [[ax, x, b.left, b.right], [ay, y, b.top, b.bottom]]) {
    if (Math.abs(a) < 1e-5) {
      if (p < lo || p > hi) return null;
      continue;
    }
    const start = (lo - p) / a, end = (hi - p) / a;
    enter = Math.max(enter, Math.min(start, end));
    exit = Math.min(exit, Math.max(start, end));
  }
  if (enter < 9*s || exit - enter < 26*s || span - exit < 9*s) return null;
  const clearance = y + ay * span / 2 - b.top + 29*s;
  const height = Math.min(room, 134*s, Math.max(.34 * span + 25*s, clearance));
  if (height < clearance) return null;
  return { x, y, ax, ay, span, height, phase:0, start:now, last:now, stalled:0,
    until:now + 1100 + span * 6 / s };
}

export function reader() {
  let node, startX, startY, since, measured, perch, leaving, leap, outside, stale;
  function clear() {
    node = since = perch = leaving = leap = outside = null;
    measured = stale = false;
  }
  clear();

  // Scroll changes the document under the mouse, not the player's aim.
  // Retain the last screen-space target until the debounced hit test.
  function scroll() {
    stale = true;
    node = since = outside = leaving = null;
    measured = false;
  }

  function point(el, px, py) {
    let next = el?.closest(controls) ? null : el?.closest(prose);
    if (perch && !stale) {
      // A paragraph may contain links, and its line box is larger than
      // the ink. Keep one owner across the boundary until a clear exit.
      if (outsideBy(perch.bounds, px, py) <= 9) next = perch.node;
      if (next === perch.node) {
        node = next;
        measured = true;
        since = outside = null;
        return;
      }
    }
    if (next !== node || (!measured && Math.hypot(px - startX, py - startY) > 9)) {
      node = next;
      startX = px;
      startY = py;
      since = null;
      measured = false;
    }
  }

  function frame(now, view) {
    const {x, y, px, py, unit:s} = view;
    if (!view.scrolling && stale && !node && perch && outside == null) {
      // A scroll can end on a link or a few pixels outside the same line.
      // Recheck its box once, after the scroll debounce, never per move.
      const r = perch.node.getBoundingClientRect();
      if (r.width && r.height && outsideBy(r, px, py) <= 9) node = perch.node;
    }
    if (!view.scrolling && node && !measured && !leap) {
      since ??= now;
      if (now - since >= (stale ? 90 : 220)) {
        measured = true;
        perch = margin(node, view, perch);
        if (perch) {
          perch.node = node;
          perch.bounds = node.getBoundingClientRect();
          outside = leaving = null;
          if (!stale && perch.fade === 1) leap = crossing(now, view, perch.x, perch.y, perch.b);
        }
      }
    }
    if (!view.scrolling && perch && !measured) {
      // Keep the old corner through line gaps and the next paragraph's
      // dwell. A deliberate pull into open space still leaves immediately.
      outside ??= now;
      const distance = outsideBy(perch.bounds, px, py);
      if ((!stale && distance > (node ? 120 : 44)*s) ||
          now - outside >= (node ? 340 : 130)) {
        if (!stale && perch.fade === 1) leaving = { b:perch.b, until:now + 450 };
        perch = outside = null;
      }
    }
    if (!view.scrolling && (measured || (!node && !perch))) stale = false;
    const tx = perch ? perch.x : px, ty = perch ? perch.y : py - 9*s;
    if (leaving && !leap) {
      if (now > leaving.until) leaving = null;
      else leap = crossing(now, view, tx, ty, leaving.b);
    }
    if (!perch && !leaving && !leap) return null;

    let lift = 0, height = 0, tilt = 0;
    if (leap) {
      const {ax, ay, span} = leap;
      const dx = x - leap.x, dy = y - leap.y;
      const t = (dx * ax + dy * ay) / span;
      // Motion can meet a quiet target before reaching the end of a
      // projected leap. As on desktop, finish a stalled arc on the spot.
      const dt = clamp((now - leap.last) / 1000, 0, 1/24);
      leap.last = now;
      const launched = leap.phase > .04 || now - leap.start > 340;
      leap.stalled = launched && (t - leap.phase)*span < 12*s*dt ? leap.stalled + dt : 0;
      if (t < leap.phase - .01 || Math.abs(dx*ay - dy*ax) > 28*s ||
          leap.stalled >= .08 || now > leap.until) {
        leap.landing ??= now;
      }
      if (leap.landing == null) leap.phase = clamp(t, leap.phase, 1);
      const u = clamp((leap.phase - .04) / .89, 0, 1);
      const arc = 4 * u * (1 - u);
      const settle = leap.landing == null ? 0 : smooth((now - leap.landing) / (160 + 2.6 * leap.height / s));
      lift = arc * arc * (1.4 - .4 * arc) * (1 - settle);
      height = Math.min(leap.height * lift, Math.max(0, y - 38*s));
      tilt = 1 - 2 * leap.phase;
      // The walking integrator approaches the goal asymptotically. Drop the
      // arc as soon as the paws touch down instead of waiting for t == 1.
      if (leap.phase >= .93 || settle === 1) leap = leaving = null;
    }
    const b = perch?.b || leaving?.b;
    let fade = perch?.fade ?? 1;
    if (b) {
      const overlap = Math.min(x - b.left, b.right - x, y - height - b.top, b.bottom - y + height);
      fade = Math.min(fade, 1 - .8 * smooth((overlap / s + 30) / 34));
    }
    return { x:tx, y:ty, fade, reading:!!perch, lift, height, tilt };
  }
  return { point, clear, scroll, frame };
}
