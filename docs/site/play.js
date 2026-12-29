import { renderer } from "./renderer.js?v=3d1";

const room = document.querySelector("#playground");
const get = selector => room.querySelector(selector);
const stage = get(".stage");
const target = get(".target");
const shade = get(".shade");
const poster = get(".poster");
const expand = get(".expand");
const pause = get(".pause-cat");
const orbit = get(".orbit");
const status = get(".play-status");
const reduceMotion = matchMedia("(prefers-reduced-motion: reduce)");
const clamp = (value, min, max) => Math.max(min, Math.min(value, max));
const ease = (from, to, speed, dt) => to + (from - to) * Math.exp(-speed * dt);
const labels = ["", "探爪", "向左追尾", "向右追尾", "伸懒腰", "洗脸", "扑玩", "蜷睡", "醒来", "弓背", "玩球", "舔毛", "张望"];
const leisure = [4, 5, 9, 10, 11, 12];
let canvas = get("canvas");
let width, height, startZoom, unit, zoom, eyeX, eyeY;
let ready = false, visible = false, frozen = reduceMotion.matches, expanded = false;
let playing = false, sleeping = false, pending = false, redraw = true;
let orbiting = false, angle = 0, yaw = 0, pivot = 0;
let worker, send, epoch = 0, lastFrame = 0, timer = 0, raf = 0;
let sizeChanged = false, intro = true, command = -2, coat = 0, toy = "laser";
let px = 0, py = 0, tx = 0, ty = 0, vx = 0, vy = 0;
let tipTimer, idleTimer, lastLeisure, lastTap = 0, press, lastWheel = -1000;
let quality = 5, average = 0, costCount = 0, interval = 1000 / 60, lastTick = 0;
const home = () => ({ x:width * .77, y:height * .83 });

function message(text, duration = 1600) {
  clearTimeout(tipTimer);
  status.textContent = text;
  if (duration) tipTimer = setTimeout(() => { status.textContent = ""; }, duration);
}

function resize() {
  const w = stage.clientWidth, h = stage.clientHeight;
  if (!w || !h || (w === width && h === height && !sizeChanged)) return;
  width = w; height = h;
  // A close-up on first visit, then zoom out for a wider chase. Keep
  // tracking in a fixed coordinate system so zoom cannot steer the cat.
  startZoom = Math.min(w / 117, h / 72);
  unit = Math.min(w / (expanded && w < h ? 142 : 184), h / (expanded ? 121 : 105), 6);
  zoom = expanded ? unit : startZoom;
  const p = home();
  px = tx = expanded ? w * .59 : p.x;
  py = ty = expanded ? h * .53 : p.y;
  vx = vy = 0;
  eyeX = (px - zoom * 34) / unit;
  eyeY = Math.max(py - zoom * 22, zoom * 37) / unit;
  poster.style.cssText = "left:" + (eyeX * unit - 61 * zoom) + "px;top:" + (eyeY * unit - 36 * zoom) +
    "px;width:" + 92 * zoom + "px;transform:none";
  target.style.transform = "translate(" + px + "px," + py + "px)";
  playing = expanded; intro = !expanded;
  showSleep(false);
  room.classList.remove("with-ball");
  room.classList.toggle("playing", playing);
  command = expanded ? -1 : -2;
  quality = clamp(Math.ceil(zoom * Math.min(1.18 * devicePixelRatio, 1.45)), 3, 8);
  costCount = average = 0;
  sizeChanged = false;
  ask(true);
}

function idle() {
  clearTimeout(idleTimer);
  if (!playing || sleeping || orbiting || frozen || !visible || document.hidden || press) return;
  idleTimer = setTimeout(() => {
    let list = leisure.filter(n => n !== lastLeisure);
    lastLeisure = list[Math.floor(Math.random() * list.length)];
    action(lastLeisure, false);
  }, 8200 + Math.random() * 3800);
}
function stopFrames() {
  if (raf) cancelAnimationFrame(raf);
  clearTimeout(timer);
  clearTimeout(idleTimer);
  raf = timer = lastFrame = lastTick = 0;
}
function ask(immediate = false) {
  if (immediate) {
    redraw = true;
    clearTimeout(timer);
    timer = 0;
  }
  if (!visible || document.hidden || !ready || pending || raf || timer || (frozen && !redraw)) return;
  raf = requestAnimationFrame(frame);
}
function updateVisibility() {
  if (visible && !document.hidden) {
    ask(true);
    idle();
  } else stopFrames();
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
      tx = clamp(tx + vx * tick, 10, width - 10);
      ty = clamp(ty + vy * tick, 10, height - 10);
    }
  }
  target.style.transform = "translate(" + tx + "px," + ty + "px)";
  if (toy === "ball") get(".yarn").style.transform = "translate(-39%,-51%) rotate(" + (tx * 1.5) + "deg)";
  if (toy === "wand") get(".wand").style.transform = "translate(-12%,-84%) rotate(" + clamp(vx * .025 - Math.max(0, tx / width - .78) * 355, -90, 32) + "deg)";
}

function frame(now) {
  raf = 0;
  if (!ready || !visible || document.hidden || pending) return;
  const elapsed = now - lastFrame;
  if (lastTick && now - lastTick < 32) interval = ease(interval, now - lastTick, 12, .016);
  lastTick = now;
  // One frame in flight. Under load a slower render can never queue up
  // pointer messages, and the newest pointer always wins.
  const dt = lastFrame ? clamp(elapsed / 1000, .001, .08) : 1 / 60;
  lastFrame = now;
  if (!frozen) {
    if (playing) {
      const view = orbiting ? Math.min(width / 133, height / 108, 8.3) : unit;
      zoom = Math.abs(zoom - view) < .003 ? view : ease(zoom, view, 6, dt);
    }
    pivot = ease(pivot, orbiting ? 1 : 0, 9, dt);
    yaw = Math.abs(yaw - angle) < .001 ? angle : ease(yaw, angle, 17, dt);
  }
  advanceToy(dt);
  const x = intro ? eyeX + 20.51 : tx / unit;
  const y = intro ? eyeY + 7.96 : (ty - 9 * unit) / unit;
  const edge = command;
  command = 0;
  redraw = false;
  pending = true;
  try { send({ dt:frozen ? .0001 : dt, x, y, command:edge, coat, yaw, resolution:quality }); }
  catch { fail(); }
}

function showPose(pose) {
  pending = false;
  if (!ready) return;
  if (command < 0) { ask(true); return; }
  const z = zoom;
  const dir = Math.cos(pose.spine);
  // Allow for the back half of the body when the toy touches an edge.
  const left = z * (26 + Math.max(0, dir) * 30);
  const right = z * (26 + Math.max(0, -dir) * 30);
  const anchorX = pose.x * unit, anchorY = pose.y * unit;
  const depth = Math.sin(pose.spine);
  const orbitX = width * .5 + 14 * dir * z;
  const orbitY = height * .5 + (8 + 11 * depth) * z;
  const x = clamp(anchorX + (orbitX - anchorX) * pivot, left, width - right);
  const y = clamp(anchorY + (orbitY - anchorY) * pivot, z * (intro ? 37 : 44), height - z * (intro ? 26 : 30 + 10 * Math.max(0, -depth)));
  if (!pose.busy && !command) room.classList.remove("with-ball");
  const size = z * 172;
  if (Math.abs((parseFloat(canvas.style.width) || 0) - size) > .02) canvas.style.width = size + "px";
  canvas.style.transform = "translate3d(" + (x - size / 2) + "px," + (y - size / 2) + "px,0)";
  const shadowW = (50 + 21 * Math.abs(dir) - 8 * pose.nap - 14 * pose.lift) * z;
  const shadowH = 9 * z;
  shade.style.width = shadowW + "px";
  shade.style.height = shadowH + "px";
  shade.style.opacity = .56 - pose.lift * .33;
  shade.style.transform = "translate(" + (x - 12 * dir * z - shadowW / 2) + "px," +
    (y + z * (22 - 10 * depth + pose.lift * 5 - 5 * pose.nap) - shadowH / 2) + "px)";
  if (room.dataset.state !== "ready") room.dataset.state = "ready";
  if (!visible || document.hidden || (frozen && !redraw)) return;

  average = average ? average * .88 + pose.cost * .12 : pose.cost;
  if (++costCount >= 45) {
    const max = clamp(Math.ceil(z * Math.min(devicePixelRatio * 1.18, 1.55)), 3, 8);
    if (quality > 3 && (average > interval * .76 || quality > max + 1)) quality--;
    else if (average < interval * .4 && quality < max) quality++;
    costCount = 0;
  }
  const shifting = Math.abs(pivot - Number(orbiting)) > .001 || angle !== yaw;
  const moving = pose.busy || shifting || (playing && !orbiting && z !== unit) ||
    Math.abs(px - tx) + Math.abs(py - ty) > .3;
  if (redraw || moving) ask();
  else if (pose.nap < .999) {
    // Let tiny idle motions breathe. A sleeping cat needs no timer.
    timer = setTimeout(() => { timer = 0; ask(); }, Math.max(0, 43 - pose.cost));
  }
}

function setPaused(value) {
  frozen = value;
  room.classList.toggle("paused", value);
  pause.title = value ? "继续动画" : "暂停动画";
  pause.setAttribute("aria-label", pause.title);
  get(".pause-cat use").setAttribute("href", value ? "#play" : "#pause");
  if (value) stopFrames();
  else { ask(true); idle(); }
}
function showSleep(value) {
  sleeping = value;
  room.classList.toggle("resting", value);
  const toggle = get("[data-action='7']");
  toggle.textContent = sleeping ? "唤醒" : "蜷睡";
  toggle.classList.toggle("active", value);
}
function action(code, notify = true) {
  if (!ready) return;
  if (frozen) setPaused(false);
  if (intro) move(px, py);
  if (code === 7 && orbiting) setOrbit(false);
  showSleep(code === 7);
  room.classList.toggle("with-ball", code === 10);
  command = code;
  if (notify) message(labels[code]);
  ask(true);
  idle();
}

function move(x, y) {
  if (frozen || !ready) return;
  px = clamp(x, 9, width - 9);
  py = clamp(y, 9, height - 9);
  if (sleeping) action(8, false);
  if (playing && !press) room.classList.remove("with-ball");
  playing = true;
  intro = false;
  room.classList.add("playing");
  ask(true);
  idle();
}

function point(ev) {
  if (orbiting) {
    if (press) {
      angle = press.origin + (ev.clientX - press.x) / width * 2 * Math.PI;
      ask(true);
    }
    return;
  }
  const r = stage.getBoundingClientRect();
  move(ev.clientX - r.left, ev.clientY - r.top);
}
stage.addEventListener("pointerdown", ev => {
  if (!ev.isPrimary || ev.button !== 0) return;
  if (frozen) setPaused(false);
  stage.setPointerCapture(ev.pointerId);
  press = { x:ev.clientX, y:ev.clientY, time:performance.now(), origin:angle };
  point(ev);
});
stage.addEventListener("pointermove", ev => {
  if (ev.isPrimary && (press || ev.pointerType === "mouse") && (ev.movementX || ev.movementY || ev.pointerType !== "mouse")) point(ev);
});
stage.addEventListener("pointerup", ev => {
  if (!press || !ev.isPrimary) return;
  const now = performance.now();
  const tap = Math.hypot(press.x - ev.clientX, press.y - ev.clientY) < 10 && now - press.time < 500;
  press = null;
  if (tap && !orbiting) {
    const twice = now - lastTap < 320;
    lastTap = twice ? 0 : now;
    if (toy === "ball") {
      tx = px; ty = py; vx = vy = 0;
    }
    action(twice || toy === "wand" ? 6 : toy === "ball" ? 10 : 1);
  } else idle();
});
stage.addEventListener("pointercancel", () => { press = null; idle(); });
stage.addEventListener("wheel", ev => {
  // Page scrolling is never captured unless the user explicitly expands.
  if (!expanded || ev.ctrlKey) return;
  ev.preventDefault();
  if (performance.now() - lastWheel > 1000) {
    lastWheel = performance.now();
    action(ev.deltaY < 0 ? 2 : 3);
  }
}, { passive:false });
stage.addEventListener("keydown", ev => {
  const dir = { ArrowLeft:[-1,0], ArrowRight:[1,0], ArrowUp:[0,-1], ArrowDown:[0,1] }[ev.key];
  if (dir) {
    ev.preventDefault();
    if (frozen) setPaused(false);
    if (orbiting) {
      angle += (dir[0] || dir[1]) * Math.PI / 8;
      ask(true);
      return;
    }
    move(px + dir[0] * width * .09, py + dir[1] * height * .11);
  } else if (ev.key === " " || ev.key === "Enter") {
    ev.preventDefault();
    if (!ev.repeat) action(ev.key === " " ? 1 : 6);
  }
});

room.querySelectorAll("[data-tool],[data-coat]").forEach(button => {
  button.addEventListener("click", () => {
    const prop = button.hasAttribute("data-tool");
    if (prop) {
      if (orbiting) setOrbit(false);
      toy = target.dataset.toy = button.dataset.tool;
      tx = px; ty = py; vx = vy = 0;
      action(toy === "ball" ? 10 : toy === "wand" ? 6 : 1, false);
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
pause.addEventListener("click", () => setPaused(!frozen));
reduceMotion.addEventListener("change", () => setPaused(reduceMotion.matches));

function setOrbit(value) {
  orbiting = value;
  room.classList.toggle("orbiting", value);
  orbit.setAttribute("aria-pressed", String(value));
  if (value) {
    if (frozen) setPaused(false);
    if (sleeping) action(8, false);
    angle = Math.PI / 4;
    message("左右拖动或使用方向键旋转", 2600);
  } else {
    // Take the shortest return after any number of complete turns.
    yaw = Math.atan2(Math.sin(yaw), Math.cos(yaw));
    angle = 0;
    message("");
  }
  press = null;
  idle();
  ask(true);
}
orbit.addEventListener("click", () => {
  setOrbit(!orbiting);
  stage.focus({preventScroll:true});
});

function expandView(on) {
  if (on === expanded) return;
  expanded = on;
  if (!on) {
    if (orbiting) setOrbit(false);
    pivot = angle = yaw = 0;
    press = null;
  }
  room.classList.toggle("expanded", on);
  for (const node of document.querySelectorAll("nav, .pitch, main, footer, .skip")) node.inert = on;
  expand.title = on ? "退出全屏" : "全屏试玩";
  expand.setAttribute("aria-label", expand.title);
  sizeChanged = true;
  resize();
  idle();
  message(on ? "移动追逐 · 单击探爪 · 双击扑玩 · 滚轮追尾" : "", 4000);
  (on ? stage : expand).focus({preventScroll:true});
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
document.addEventListener("keydown", ev => { if (expanded && ev.key === "Escape") shrink(); });
document.addEventListener("visibilitychange", updateVisibility);
new ResizeObserver(resize).observe(stage);
new IntersectionObserver(([entry]) => {
  visible = entry.isIntersecting;
  updateVisibility();
}).observe(stage);

function fail() {
  stopFrames();
  worker?.terminate();
  ready = pending = false;
  if (expanded) shrink();
  room.dataset.state = "failed";
  get(".fallback").hidden = false;
}

function start() {
  const id = ++epoch;
  get(".fallback").hidden = true;
  room.dataset.state = "loading";
  function boot(render) {
    if (id !== epoch) return;
    send = render;
    pending = false;
    ready = true;
    sizeChanged = true;
    resize();
    updateVisibility();
  }
  async function local() {
    worker?.terminate();
    worker = null;
    pending = false;
    ready = false;
    // A transferred canvas cannot be rebound after a worker error.
    const fresh = document.createElement("canvas");
    fresh.className = "cat";
    fresh.setAttribute("aria-hidden", "true");
    canvas.replaceWith(fresh);
    canvas = fresh;
    try {
      const render = await renderer(canvas);
      boot(job => showPose(render(job)));
    } catch { fail(); }
  }
  if (canvas.transferControlToOffscreen && typeof Worker === "function") {
    try {
      worker = new Worker(new URL("worker.js?v=3d1", import.meta.url), { type:"module" });
      const remote = worker;
      remote.onmessage = ({data}) => {
        if (id !== epoch || remote !== worker) return;
        if (data.ready) boot(job => remote.postMessage(job));
        else if (data.failed) local();
        else showPose(data);
      };
      remote.onerror = ev => { ev.preventDefault(); if (remote === worker) local(); };
      const drawing = canvas.transferControlToOffscreen();
      remote.postMessage({ canvas:drawing }, [drawing]);
      return;
    } catch { /* Fall through to the same Wasm module on the main thread. */ }
  }
  local();
}
get(".fallback button").addEventListener("click", start);
setPaused(frozen);
resize();
start();
