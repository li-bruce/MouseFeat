import { connect } from "./channel.js?v=v0144";
import { showcase } from "./showcase.js?v=v0144";
import { gestures } from "./gestures.js?v=v0144";
import { reader } from "./reading.js?v=v0144";

const room = document.querySelector("#playground");
const get = selector => room.querySelector(selector);
const field = get(".field");
const radius = get("#radius");
const guide = get("#guide");
const ring = get(".quiet-ring");
const panel = get(".controller");
const summon = get(".summon");
const target = get(".target");
const shade = get(".shade");
const expand = get(".expand");
const orbit = get(".orbit");
const status = get(".play-status");
const dialog = document.querySelector("#preview");
const reduce = matchMedia("(prefers-reduced-motion: reduce)");
const pauseShow = showcase(document.querySelector("#showcase"));
const reading = reader();
const clamp = (n, min, max) => Math.max(min, Math.min(n, max));
const ease = (a, b, speed, dt) => Math.abs(a - b) < .001 ? b : b + (a - b) * Math.exp(-speed * dt);
const labels = ["", "探爪", "向左追尾", "向右追尾", "伸懒腰", "洗脸", "扑玩", "蜷睡", "醒来", "弓背", "玩球", "舔毛", "张望", "加速追赶", "传送门", "固定休息", "恢复跟随"];
const focus = 20;
labels[focus] = "注视指针";
const leisure = [4,5,6,9,10,11,12,focus];
let canvas = get("canvas");
let showPaused = reduce.matches, paused = reduce.matches, expanded = false;
let pinned = false, sleeping = false, dragging = false, avoid = true, playing = false;
let orbiting = false, yaw = 0, angle = 0, pivot = 0;
let w, h, unit, zoom, alpha = 1, pose, advice, coat = 0, toy = "laser";
let px, py, tx, ty, vx = 0, vy = 0;
let send, disconnect, pending = false, redraw = false, raf = 0, timer = 0;
let lastFrame = 0, lastTick = 0, interval = 1000/60, quality = 3, cost = 0, samples = 0;
let lastLeisure, idleTimer, tipTimer, scrollTimer, lastInput = 0;
let overLink = false, selecting = false, readingLock = 0, pressed = false, frameTime = 0;
// A pointer is a sample, never a queue. Only button/command edges need
// ordering, e.g. a very short drag must always leave the grab state.
const edges = [];
const available = () => !!send && !document.hidden && !dialog.open;
const active = () => available() && !paused;
const chasing = () => !!pose && !pose.reaction && (pose.speed > 68 ||
  (!advice && Math.hypot(pose.x - px / unit, pose.y - py / unit + 9) > 90));
// Use Rust's planted aim, never the previous DOM event. Slow intentional
// movement has to escape the same circle as one large movement.
const offsetFromAim = () => Math.hypot(px / unit - pose.quietX, py / unit - 9 - pose.quietY);
const quiet = () => !advice && !pressed && !dragging && !selecting && pose?.quietRadius > 0 &&
  offsetFromAim() <= pose.quietOuter;
const maxQuality = () => clamp(Math.ceil(zoom * Math.min(devicePixelRatio * 1.18, 1.6)), 2, 8);

function message(text, duration = 1550) {
  clearTimeout(tipTimer);
  status.textContent = text;
  if (duration) tipTimer = setTimeout(() => { status.textContent = ""; }, duration);
}

function resize() {
  const width = field.clientWidth, height = field.clientHeight;
  if (!width || !height) return;
  const size = expanded ? Math.min(width / (width < height ? 142 : 184), height / 121, 6)
    : clamp(width / 810, 1.2, 1.95);
  const scale = Math.max(size, Math.max(width, height) / 1900);
  if (width === w && height === h && scale === unit) return;
  // Mobile browser chrome changes the viewport height during ordinary
  // scrolling. Do not reset the pursuit, nap, or pin on those resizes.
  const heightOnly = width === w && scale === unit && playing;
  w = width; h = height;
  unit = zoom = scale;
  px = clamp(px ?? w * .56, 6, w - 6);
  py = clamp(py ?? h * .51, 6, h - 6);
  tx = px; ty = py; vx = vy = 0;
  quality = maxQuality();
  samples = cost = 0;
  if (heightOnly) scroll();
  else reading.clear();
  ask(true);
}

function idle() {
  lastInput = performance.now();
  if (idleTimer || !playing || !active() || sleeping || orbiting) return;
  idleTimer = setTimeout(function rest() {
    idleTimer = 0;
    if (!active() || !playing || sleeping || orbiting) return;
    const wait = lastInput + 5000 - performance.now();
    if (wait > 0 || pose?.busy || (!pinned &&
        (dragging || pressed || selecting || scrollTimer || advice?.lift || advice?.fade < .9))) {
      idleTimer = setTimeout(rest, Math.max(400, wait));
      return;
    }
    const canFocus = !pinned && quiet() && !pose.quietPending && pose.nap === 0;
    const list = leisure.filter(n => n !== lastLeisure && (n !== focus || canFocus));
    lastLeisure = list[Math.floor(Math.random() * list.length)];
    idleTimer = setTimeout(rest, 9000 + Math.random() * 3000);
    action(lastLeisure, false);
  }, 5000);
}

function stop() {
  cancelAnimationFrame(raf);
  clearTimeout(timer);
  clearTimeout(idleTimer);
  clearTimeout(scrollTimer);
  raf = timer = idleTimer = scrollTimer = lastFrame = lastTick = 0;
}
function ask(now = false) {
  if (now) {
    redraw = true;
    clearTimeout(timer);
    timer = 0;
  }
  if (!playing || !active() || pending || raf || timer) return;
  raf = requestAnimationFrame(frame);
}
function appear() {
  if (!playing) {
    playing = true;
    room.classList.add("playing");
    idle();
  }
  ask(true);
}

function advanceToy(dt) {
  if (toy === "laser") { tx = px; ty = py; }
  else {
    // An underdamped spring makes the ball roll past the pointer. A
    // lighter wand has a shorter tether and settles sooner.
    const omega = toy === "ball" ? 14 : 23;
    const steps = Math.max(1, Math.ceil(dt * 120));
    const tick = dt / steps;
    for (let i = 0; i < steps; i++) {
      vx += ((px - tx) * omega * omega - vx * 1.15 * omega) * tick;
      vy += ((py - ty) * omega * omega - vy * 1.15 * omega) * tick;
      tx = clamp(tx + vx * tick, 6, w - 6);
      ty = clamp(ty + vy * tick, 6, h - 6);
    }
  }
  target.style.transform = "translate(" + tx + "px," + ty + "px)";
  if (toy === "ball") get(".yarn").style.transform = "translate(-39%,-51%) rotate(" + (tx * 1.5) + "deg)";
  if (toy === "wand") get(".wand").style.transform = "translate(-12%,-84%) rotate(" + clamp(vx * .025 - Math.max(0, tx / w - .78) * 355, -90, 32) + "deg)";
}

function frame(now) {
  raf = 0;
  if (!active() || pending) return;
  const dt = lastFrame ? clamp((now - lastFrame) / 1000, .001, .08) : 1 / 60;
  lastFrame = now;
  if (lastTick && now - lastTick < 32) interval = ease(interval, now - lastTick, 12, .016);
  lastTick = now;
  zoom = ease(zoom, orbiting ? Math.min(w / 133, h / 108, 8.3) : unit, 6, dt);
  pivot = ease(pivot, Number(orbiting), 9, dt);
  yaw = ease(yaw, angle, 17, dt);
  advanceToy(dt);
  // A wheel command or a brief click inside prose must not briefly pull
  // the actor off its perch. A committed drag takes over right away.
  const read = avoid && !expanded && !dragging && !selecting && !pinned && !sleeping &&
    (advice?.reading || (!pressed && now >= readingLock));
  advice = read && pose ? reading.frame(now, {
    x:pose.x * unit, y:pose.y * unit, px:tx, py:ty, w, h, unit, scrolling:!!scrollTimer
  }) : null;
  room.classList.toggle("reading", !!advice?.reading);
  room.classList.toggle("vaulting", advice?.lift > 0);
  const command = edges.shift() || 0;
  // In the quiet area the toy may still wobble. Feed the pointer to
  // Motion directly so a spring overshoot can't restart the pursuit.
  const local = quiet();
  const x = (advice?.x ?? (local ? px : tx)) / unit;
  const y = (advice?.y ?? (local ? py : ty) - 9 * unit) / unit;
  redraw = false;
  frameTime = dt;
  pending = true;
  send({dt, x, y, command, coat, yaw, resolution:quality, interactive:true, radius:radius.valueAsNumber,
    gestures:!orbiting && !advice && !pinned && (!pressed || dragging),
    selecting:selecting && !dragging && !orbiting && !pinned,
    lift:advice?.lift, tilt:advice?.tilt});
}

// A guide is a preview only. It shares the native anchor even when the
// live toy moves or oscillates around that point.
function drawGuide() {
  ring.hidden = !guide.checked || !pose || !playing || !!advice || pinned || orbiting || dragging;
  if (ring.hidden) return;
  const locked = pose.quietRadius > 0;
  const r = locked ? pose.quietRadius : radius.valueAsNumber;
  const outer = locked ? pose.quietOuter : r + Math.max(3, .30 * r);
  const x = locked ? pose.quietX * unit : tx;
  const y = locked ? (pose.quietY + 9) * unit : ty;
  ring.style.width = ring.style.height = 2 * r * unit + "px";
  ring.style.setProperty("--edge", ((r - outer) * unit - 1) + "px");
  ring.style.transform = "translate(" + (x - r * unit) + "px," + (y - r * unit) + "px)";
}
radius.addEventListener("input", () => {
  get(".radius-control output").value = radius.value;
  ask(true);
});
guide.addEventListener("change", drawGuide);

function showPose(next) {
  pending = false;
  const confirmed = pose?.quietPending && !next.quietRadius;
  // Give a real rest between the end of an arrival and the first idle.
  if (pose?.busy && !next.busy) lastInput = performance.now();
  pose = next;
  if (!playing || !active()) return;
  if (confirmed && !pinned && !pressed && !dragging && !selecting && !advice && !edges.length) {
    // A single pointer event can be the last one before the timer fires.
    if (sleeping) action(8, false);
    else idle();
  }
  if (guide.checked) drawGuide();
  const z = zoom, dir = Math.cos(pose.spine), depth = Math.sin(pose.spine);
  // Reserve room for either facing. A glance must never change the
  // viewport limits under planted feet. Only the orbit camera recentres.
  const side = Math.min(w / 2, 56 * unit);
  const vertical = Math.min(unit, h / (58 + 40));
  const x = clamp(pose.x * unit, side, w - side) * (1 - pivot) +
    (w * .5 + 14 * dir * z) * pivot;
  const floor = clamp(pose.y * unit, 58 * vertical, h - 40 * vertical) * (1 - pivot) +
    (h * .5 + (8 + 11 * depth) * z) * pivot;
  const y = Math.max(z * 37, floor - (advice?.height || 0));
  const lift = Math.max(pose.lift, advice?.lift || 0);
  const size = z * 172;
  if (!pose.busy && !edges.length) room.classList.remove("with-ball");
  // Dim just the small sprite, never the document. A link, a text
  // selection or crossing the head should leave the destination readable.
  // Opacity follows the same aim as the head. Otherwise a stationary
  // actor can still flicker on every sample near the fade threshold.
  const distance = (quiet() ? Math.hypot(x - pose.quietX * unit, y - (pose.quietY + 9) * unit)
    : Math.hypot(x - px, y - py)) / z;
  // A parked cat already clears the paragraph. A link inside that text
  // must not flicker the sprite as the pointer skims its hit box.
  const linkFade = overLink && !advice?.reading ? .33 + .67 * clamp((distance - 52) / 22, 0, 1) : 1;
  // Keep a continuous drag at one visibility, even as the pointer
  // repeatedly crosses the head, a link or a selection boundary.
  const opacity = orbiting || pinned ? 1 : selecting ? .14 : dragging ? .78 :
    Math.min(advice?.fade ?? 1, linkFade,
      1 - .64 * pose.pass, clamp((distance - 4) / 13, .22, 1));
  alpha = ease(alpha, opacity, 20, frameTime);
  canvas.style.opacity = alpha.toFixed(3);
  canvas.style.width = size + "px";
  canvas.style.transform = "translate3d(" + (x - size / 2) + "px," + (y - size / 2) + "px,0)";
  const shadowW = (50 + 21 * Math.abs(dir) - 8 * pose.nap - 14 * lift) * z;
  shade.style.width = shadowW + "px";
  shade.style.height = 9 * z + "px";
  shade.style.opacity = (.56 - lift * .33) * alpha * (1 - pose.portal);
  shade.style.transform = "translate(" + (x - 12 * dir * z - shadowW / 2) + "px," +
    (floor + z * (17.5 - 10 * depth + pose.lift * 5 - 5 * pose.nap)) + "px)";

  cost = cost ? cost * .88 + pose.cost * .12 : pose.cost;
  if (++samples >= 45) {
    const max = maxQuality();
    if (quality > 2 && (cost > interval * .76 || quality > max + 1)) quality--;
    else if (cost < interval * .4 && quality < max) quality++;
    samples = 0;
  }
  const shifting = pivot !== Number(orbiting) || angle !== yaw || (!orbiting && z !== unit);
  // Briefly draw the eyes at the active cadence without postponing rest.
  const moving = pose.busy || pose.tracking || shifting || Math.abs(px - tx) + Math.abs(py - ty) > .3;
  if (redraw || moving || edges.length || advice?.lift) ask();
  else if (pose.nap < .999 || pose.quietPending) {
    timer = setTimeout(() => { timer = 0; ask(); }, Math.max(0, (pose.quietPending ? 30 : 46) - pose.cost));
  }
}

function sync() {
  pauseShow(showPaused || expanded || dialog.open);
  if (!active()) {
    releaseSelection();
    cancel();
    stop();
    reading.clear();
  } else {
    resize();
    ask(true);
    idle();
  }
}
function pauseButton(button, value, off, on) {
  button.title = value ? on : off;
  button.setAttribute("aria-label", button.title);
  button.querySelector("use").setAttribute("href", value ? "#play" : "#pause");
}
function pauseHero(value) {
  showPaused = value;
  const button = document.querySelector(".pause-show");
  button.setAttribute("aria-pressed", String(value));
  pauseButton(button, value, "暂停展示", "继续展示");
  pauseShow(value || expanded || dialog.open);
}
function setPaused(value) {
  paused = value;
  room.classList.toggle("paused", value);
  pauseButton(get(".mute"), value, "隐藏桌宠", "显示桌宠");
  pauseButton(get(".pause-cat"), value, "暂停动画", "继续动画");
  if (!value && send) appear();
  sync();
}

function showSleep(value) {
  sleeping = value;
  room.classList.toggle("resting", value);
  const toggle = get("[data-action='7']");
  toggle.textContent = sleeping ? "唤醒" : "蜷睡";
  toggle.classList.toggle("active", value);
}
function action(code, notify = true) {
  if (!available()) return;
  if (paused) setPaused(false);
  if (code === 7 && orbiting) setOrbit(false);
  showSleep(code === 7);
  room.classList.toggle("with-ball", code === 10);
  if (notify) {
    message(labels[code]);
    readingLock = performance.now() + (code === 2 || code === 3 ? 1280 : 800);
  }
  edges.push(code);
  appear();
  idle();
}
function pin(point) {
  cancel();
  reading.clear();
  pinned = !pinned;
  room.classList.toggle("pinned", pinned);
  get('[data-action="20"]').disabled = pinned;
  get(".pin").setAttribute("aria-pressed", String(pinned));
  get(".pin").textContent = pinned ? "恢复跟随" : "固定休息";
  get(".pin").title = pinned ? "解除固定" : "固定在当前位置";
  if (!pinned && point) move(point.x, point.y);
  action(pinned ? 15 : 16);
}
function move(x, y, element, link = false) {
  if (pinned || !active()) return;
  px = clamp(x, 6, w - 6);
  py = clamp(y, 6, h - 6);
  overLink = link && !dragging;
  room.classList.toggle("is-link", overLink || selecting);
  if (quiet()) {
    // Keep showing the live toy. A sleeping cat needs no redraw.
    if (pose.quietPending || offsetFromAim() > pose.quietRadius) ask(true);
    else if (!sleeping) ask();
    return;
  }
  if (avoid && !scrollTimer && !expanded && !pressed && !dragging) reading.point(element, px, py);
  if (advice?.reading && !sleeping && !pressed && !dragging && !selecting) {
    // Still update the paragraph owner. Moving within that paragraph
    // is reading, not another request to leave the resting spot.
    ask();
    return;
  }
  if (sleeping) action(8, false);
  room.classList.remove("with-ball");
  appear();
  idle();
}
const cancel = gestures({
  enabled:active, playing:() => playing, pinned:() => pinned, orbiting:() => orbiting,
  move, action, pin, chasing,
  single() {
    if (toy === "ball") { tx = px; ty = py; vx = vy = 0; }
    action(toy === "ball" ? 10 : toy === "wand" ? 6 : 1);
  },
  drag(down) {
    dragging = down;
    // Command 17 already wakes the actor. An additional wake edge would
    // immediately release the new grip after a stationary long press.
    if (down && sleeping) showSleep(false);
    reading.clear();
    edges.push(down ? 17 : 19);
    ask(true);
  },
  turn(dx) { angle += dx / w * 2 * Math.PI; ask(true); }
});

// Scroll moves the document under the pointer, never the pet. Re-measure
// only the element underneath once the page has actually settled.
function refreshPoint() {
  if (!active() || !playing || expanded || pinned || sleeping || pressed || dragging) return;
  const element = document.elementFromPoint(px, py);
  if (avoid) reading.point(element, px, py);
  overLink = !!element?.closest("a,button,summary,input,select,textarea");
  room.classList.toggle("is-link", overLink || selecting);
  ask(true);
}
function scroll() {
  if (!active() || expanded || pinned || sleeping) return;
  if (!playing) appear();
  reading.scroll();
  clearTimeout(scrollTimer);
  scrollTimer = setTimeout(() => {
    scrollTimer = 0;
    refreshPoint();
  }, 150);
}
window.addEventListener("scroll", scroll, {passive:true});
// Multi-click can leave a native selection in the document. Only fade
// during the actual drag, never while a saved selection simply exists.
function updateSelection() {
  const value = pressed && (selecting || !document.getSelection()?.isCollapsed);
  if (selecting === value) return;
  selecting = value;
  room.classList.toggle("is-link", overLink || selecting);
  ask(true);
}
document.addEventListener("selectionchange", updateSelection);
function releaseSelection() {
  const wasPressed = pressed;
  pressed = false;
  updateSelection();
  if (wasPressed) refreshPoint();
}
window.addEventListener("pointerup", releaseSelection, true);
window.addEventListener("pointercancel", releaseSelection, true);
window.addEventListener("pointermove", e => {
  if (pressed && e.isPrimary && !(e.buttons & 1)) releaseSelection();
}, {passive:true, capture:true});
window.addEventListener("blur", releaseSelection);

function menu(open) {
  panel.hidden = !open;
  summon.setAttribute("aria-expanded", String(open));
  if (!open || !available()) return;
  if (paused) setPaused(false);
  if (pinned || sleeping || expanded) return;
  // Make the actor visible beside the controls, even if a touch opened
  // them directly on top of its previous position.
  const box = panel.getBoundingClientRect();
  reading.clear();
  if (!playing || overLink || advice?.reading || (px > box.left - 80 && py > box.top - 80))
    move(box.left > 200 ? box.left - 90 : w / 2,
      box.left > 200 ? box.top + box.height / 2 : Math.max(55, box.top - 88));
}
summon.addEventListener("click", () => menu(panel.hidden));
document.querySelectorAll("a[href='#playground']").forEach(link => link.addEventListener("click", e => {
  if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
  e.preventDefault();
  menu(true);
  get(".pin").focus({preventScroll:true});
}));
document.addEventListener("pointerdown", e => {
  if (e.isPrimary && e.button === 0) pressed = active() && !expanded && !pinned;
  if (!panel.hidden && !expanded && !room.contains(e.target)) menu(false);
}, {passive:true});
get(".read").addEventListener("click", () => {
  avoid = !avoid;
  get(".read").setAttribute("aria-pressed", String(avoid));
  reading.clear();
  refreshPoint();
  message(avoid ? "已开启阅读避让" : "已关闭阅读避让");
});
document.documentElement.addEventListener("pointerleave", () => {
  if (!expanded) room.classList.add("is-link");
});
get(".pin").addEventListener("click", () => pin());
get(".mute").addEventListener("click", () => {
  menu(false);
  setPaused(!paused);
});
get(".pause-cat").addEventListener("click", () => setPaused(!paused));
document.querySelector(".pause-show").addEventListener("click", () => pauseHero(!showPaused));
reduce.addEventListener("change", () => { pauseHero(reduce.matches); setPaused(reduce.matches); });

room.querySelectorAll("[data-tool],[data-coat]").forEach(button => {
  button.addEventListener("click", () => {
    const prop = button.hasAttribute("data-tool");
    if (prop) {
      if (orbiting) setOrbit(false);
      toy = target.dataset.toy = button.dataset.tool;
      tx = px; ty = py; vx = vy = 0;
      if (!pinned) action(toy === "ball" ? 10 : toy === "wand" ? 6 : 1, false);
    } else {
      coat = Number(button.dataset.coat);
      message(button.title);
      ask(true);
    }
    button.parentElement.querySelectorAll("button").forEach(b => b.setAttribute("aria-pressed", String(button === b)));
  });
});
room.querySelectorAll("[data-action]").forEach(button => button.addEventListener("click", () => {
  const code = Number(button.dataset.action);
  action(code === 7 && sleeping ? 8 : code);
}));

function setOrbit(value) {
  orbiting = value;
  room.classList.toggle("orbiting", value);
  orbit.setAttribute("aria-pressed", String(value));
  if (value) {
    if (paused) setPaused(false);
    if (sleeping) action(8, false);
    angle = Math.PI / 4;
    message("左右拖动或使用方向键旋转", 2600);
  } else {
    // Take the shortest return after any number of complete turns.
    yaw = Math.atan2(Math.sin(yaw), Math.cos(yaw));
    angle = 0;
    message("");
  }
  cancel();
  idle();
  ask(true);
}
orbit.addEventListener("click", () => {
  setOrbit(!orbiting);
  field.focus({preventScroll:true});
});

function expandView(on) {
  if (on === expanded) return;
  cancel();
  if (orbiting) setOrbit(false);
  pivot = angle = yaw = 0;
  expanded = on;
  room.classList.toggle("expanded", on);
  for (const node of document.querySelectorAll("header, main, footer, .skip")) node.inert = on;
  expand.title = on ? "退出全屏" : "全屏试玩";
  expand.setAttribute("aria-label", expand.title);
  field.tabIndex = on ? 0 : -1;
  reading.clear();
  if (pinned) pin();
  if (sleeping) showSleep(false);
  if (paused) setPaused(false);
  // Fullscreen uses a separate camera scale. Reframe once on entry and
  // exit, never in response to normal page scroll or browser chrome.
  edges.length = 0;
  edges.push(-1);
  pose = null;
  resize();
  move(w * .58, h * .55);
  sync();
  message(on ? "移动追逐 · 单击探爪 · 双击扑玩 · 滚轮追尾" : "", 4000);
  (on ? field : expand).focus({preventScroll:true});
}
function shrink() {
  if (document.fullscreenElement === room) document.exitFullscreen().catch(() => {});
  expandView(false);
}
expand.addEventListener("click", () => {
  if (expanded) return shrink();
  expandView(true);
  // A fixed in-page theatre also works on mobile browsers without fullscreen.
  if (document.fullscreenEnabled && room.requestFullscreen) room.requestFullscreen().catch(() => {});
});
document.addEventListener("fullscreenchange", () => {
  if (expanded && !document.fullscreenElement) expandView(false);
});

document.addEventListener("keydown", e => {
  if (!available() || e.isComposing || e.target.closest("input,textarea,select,[contenteditable]")) return;
  if (e.key === "Escape") {
    if (expanded) shrink();
    else if (!panel.hidden) { menu(false); summon.focus({preventScroll:true}); }
  }
  if (!e.ctrlKey || !e.altKey || e.metaKey || e.repeat || e.getModifierState("AltGraph")) return;
  switch (e.code) {
    case "KeyP": setPaused(!paused); break;
    case "KeyK": case "KeyF": pin(); break;
    case "KeyR": get(".read").click(); break;
    case "KeyT": {
      const buttons = Array.from(get(".tools").children);
      buttons[(buttons.indexOf(get(".tools [aria-pressed=true]")) + 1) % buttons.length].click();
      break;
    }
  }
});
field.addEventListener("keydown", ev => {
  if (!expanded || pinned) return;
  const dir = { ArrowLeft:[-1,0], ArrowRight:[1,0], ArrowUp:[0,-1], ArrowDown:[0,1] }[ev.key];
  if (dir) {
    ev.preventDefault();
    if (paused) setPaused(false);
    if (orbiting) {
      angle += (dir[0] || dir[1]) * Math.PI / 8;
      ask(true);
      return;
    }
    move(px + dir[0] * w * .09, py + dir[1] * h * .11);
  } else if (ev.key === " " || ev.key === "Enter") {
    ev.preventDefault();
    if (!ev.repeat) action(ev.key === " " ? 1 : 6);
  }
});

new ResizeObserver(resize).observe(field);
new ResizeObserver(() => {
  if (expanded && panel.offsetParent) room.style.setProperty("--tray", room.clientHeight - panel.offsetParent.offsetTop + 5 + "px");
}).observe(panel);
new MutationObserver(sync).observe(dialog, {attributes:true, attributeFilter:["open"]});
document.addEventListener("visibilitychange", sync);

function start() {
  disconnect?.();
  get(".fallback").hidden = true;
  room.dataset.state = "loading";
  disconnect = connect(get("canvas"), {
    ready(draw, surface) {
      canvas = surface;
      send = draw;
      pending = false;
      pose = null;
      if (pinned) edges.push(15);
      if (sleeping) edges.push(7);
      room.dataset.state = "ready";
      resize();
      if (scrollY || location.hash === "#playground") appear();
      if (location.hash === "#playground") menu(true);
      ask(true);
    },
    pose:showPose,
    fail() {
      if (expanded) shrink();
      send = null;
      pending = false;
      stop();
      room.dataset.state = "failed";
      get(".fallback").hidden = false;
    }
  });
}
get(".fallback button").addEventListener("click", () => { start(); sync(); });
pauseHero(showPaused);
setPaused(paused);
resize();
start();
