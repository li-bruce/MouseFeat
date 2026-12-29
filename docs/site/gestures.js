// Inline play only observes input. The browser keeps its own selection,
// scrolling, link activation, pointer capture and system cursor.
const controls = "a,button,input,textarea,select,label,summary,dialog,[contenteditable],[role=button]";
const text = "h1,h2,h3,p,li,code,td,th,.edition,.legend";
const modified = e => e.metaKey || e.ctrlKey || e.altKey || e.shiftKey;
const close = (a, b, gap) => a && b.t - a.t < 315 &&
  Math.hypot(a.x - b.x, a.y - b.y) <= gap;

export function gestures(api) {
  let press, hold, taps, delay, middle, lastMiddle = -Infinity, lastWheel = -Infinity;
  const ui = e => !!e.target.closest(".dock,.orbit,.pause-cat,.fallback");
  const blank = e => !e.target.closest(controls + "," + text);
  const here = e => ({x:e.clientX, y:e.clientY, t:performance.now()});
  const passive = {passive:true, capture:true};

  function clearTaps() {
    clearTimeout(delay);
    taps = null;
  }
  function release() {
    clearTimeout(hold);
    if (press?.drag) api.drag(false);
    press = null;
  }
  function cancel() {
    clearTaps();
    release();
    middle = null;
  }
  function tap(point, gap) {
    const chain = close(taps, point, gap);
    const count = chain ? taps.count + 1 : 1;
    const chasing = chain ? taps.chasing : api.chasing();
    clearTaps();
    if (count === 4) {
      if (!api.pinned()) api.action(14);
      return;
    }
    taps = { ...point, count, chasing };
    // Let the fourth tap override the third without briefly pinning the cat.
    if (count === 2 && !api.pinned()) api.action(chasing || api.chasing() ? 13 : 6);
    delay = setTimeout(() => {
      taps = null;
      if (!api.enabled()) return;
      if (count === 3) api.pin(point);
      else if (count === 1 && !api.pinned()) api.single();
    }, 320);
  }
  function move(e) {
    if (api.pinned()) return;
    api.move(e.clientX, e.clientY, e.target, !!e.target.closest(controls));
  }
  window.addEventListener("pointerdown", e => {
    if (!e.isPrimary || ui(e) || modified(e) || !api.enabled()) return;
    if (api.orbiting()) {
      if (e.button === 0) press = {id:e.pointerId, orbit:true, ...here(e)};
      return;
    }
    if (e.button !== 0) return;
    move(e);
    if (!blank(e)) { clearTaps(); return; }
    release();
    const p = press = {id:e.pointerId, gap:e.pointerType === "touch" ? 16 : 7, ...here(e)};
    if (api.pinned()) return;
    hold = setTimeout(() => {
      if (press !== p || p.drag || !api.enabled() || api.pinned()) return;
      clearTaps();
      p.held = true;
      api.action(7);
    }, 500);
  }, passive);

  window.addEventListener("pointermove", e => {
    if (!e.isPrimary || !api.enabled() || (api.pinned() && !api.orbiting())) return;
    if (press && press.id !== e.pointerId) return;
    // A release outside the window is not always delivered. Reconcile
    // before another move, even if the pointer re-enters over the dock.
    if (press && !(e.buttons & 1)) cancel();
    if (!press && ui(e)) return;
    if (api.orbiting()) {
      if (press?.orbit) {
        api.turn(e.clientX - press.x);
        press.x = e.clientX;
      }
      return;
    }
    if (press && !press.drag) {
      if (Math.hypot(press.x - e.clientX, press.y - e.clientY) <= press.gap) return;
      clearTimeout(hold);
      clearTaps();
      press.drag = true;
      api.drag(true);
    }
    if (e.pointerType !== "mouse" || e.movementX || e.movementY || !api.playing()) move(e);
  }, passive);
  window.addEventListener("pointerup", e => {
    // Windows autoscroll may consume the second middle-button down.
    // Observe releases so the browser can keep its normal middle click.
    if (e.button === 1 && e.isPrimary && api.enabled() && !api.orbiting() && !modified(e) && blank(e)) {
      const p = here(e);
      if (close(middle, p, 7) && p.t - lastMiddle > 600) {
        cancel();
        lastMiddle = p.t;
        api.pin(p);
      } else middle = p;
      return;
    }
    if (!press || e.pointerId !== press.id || e.button !== 0) return;
    const p = press;
    release();
    if (p.orbit || p.held || p.drag || !api.enabled() || modified(e) || !blank(e)) return;
    const end = here(e);
    if (Math.hypot(p.x - end.x, p.y - end.y) <= p.gap && end.t - p.t < 500) tap(end, p.gap);
  }, passive);
  window.addEventListener("wheel", e => {
    if (!api.enabled() || api.pinned() || api.orbiting() || press || ui(e) ||
        modified(e) || !e.deltaY || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    const now = performance.now();
    if (now - lastWheel < 1250 || api.chasing()) return;
    lastWheel = now;
    api.action(e.deltaY < 0 ? 2 : 3);
  }, passive);
  window.addEventListener("pointercancel", cancel, passive);
  window.addEventListener("blur", cancel);
  return cancel;
}
