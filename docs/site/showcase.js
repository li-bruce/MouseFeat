import { connect } from "./channel.js?v=steady2";

// The short film and the page companion never share a pointer, clock or rig.
// The camera opens wide for the run, then closes in as the cat stretches.
// Only the toy has keyframes. The actor runs the normal pursuit simulation.
const DURATION = 12;
const cues = [[2.1, 1], [5.9, 1], [9.2, 4]];
const ease = t => t <= 0 ? 0 : t >= 1 ? 1 : t * t * (3 - 2 * t);

function chase(t) {
  const wide = ease((t - 3.05) / 1.45) - ease((t - 8) / 1.5);
  const west = ease((t - 4.35) / .6), east = ease((t - 6.92) / .59);
  const feint = ease((t - 3.6) / .4) - west;
  const x = 20.51 + feint * 11 - (west - east) * 100;
  const y = 7.96 + (west - east) * 4 + feint * 5 +
    Math.sin(Math.PI * west) * 12 - Math.sin(Math.PI * east) * 39;
  return { wide, x, y, side:west - east };
}

export function showcase(room) {
  const stage = room.querySelector(".stage");
  const target = stage.querySelector(".target");
  const shade = stage.querySelector(".shade");
  const poster = stage.querySelector(".poster");
  let canvas = stage.querySelector("canvas.cat");
  let visible = false, paused = matchMedia("(prefers-reduced-motion: reduce)").matches;
  let connected = false, send, pending = false, lastFrame = 0, timer = 0, raf = 0;
  let width, height, zoom, quality, lastPose, elapsed = 0, shot = chase(0), meanCost = 0;

  function paint(pose) {
    // Camera motion is independent of world coordinates and viewport size.
    // Pull back just once after the opening crouch to allow for the tail.
    const {wide, side} = shot;
    const open = ease((elapsed - 1.9) / 1.5);
    const z = zoom * 117 / (117 + 17 * open + (91 - 17 * open) * wide);
    const originX = (.5 + .065 * wide) * width - (1 - open) * 2.41 * z;
    const originY = (.83 * height - 22 * z) * (1 - wide) + .5 * height * wide + open * .75 * z;
    const tx = originX + (shot.x + 13.49 - side * 22) * z;
    const ty = originY + (shot.y + 14.04) * z;
    target.style.transform = "translate(" + tx + "px," + ty + "px)";
    if (!pose) {
      poster.style.cssText = "left:" + (originX - 61 * z) + "px;top:" + (originY - 36 * z) +
        "px;width:" + 92 * z + "px;transform:none";
      return;
    }
    const x = originX + pose.x * z, y = originY + pose.y * z;
    const dir = Math.cos(pose.spine), depth = Math.sin(pose.spine);
    const size = 172 * z;
    canvas.style.width = size + "px";
    canvas.style.transform = "translate3d(" + (x - size / 2) + "px," + (y - size / 2) + "px,0)";
    const w = (50 + 21 * Math.abs(dir)) * z;
    shade.style.width = w + "px";
    shade.style.height = 9 * z + "px";
    shade.style.transform = "translate(" + (x - 12 * dir * z - w / 2) + "px," +
      (y + z * (17.5 - 10 * depth)) + "px)";
    // Keep the dashed trail clear of both the run and the low stretch.
    const t = elapsed % DURATION;
    stage.classList.toggle("animating", t > 3.1 && t < 11.35);
    stage.classList.add("running");
  }

  function resize() {
    width = stage.clientWidth;
    height = stage.clientHeight;
    zoom = Math.min(width / 117, height / 72);
    quality = Math.min(6, Math.max(3, Math.ceil(zoom * Math.min(1.2, devicePixelRatio))));
    paint(lastPose);
  }

  function frame(now) {
    raf = 0;
    const dt = lastFrame ? Math.max(.001, Math.min((now - lastFrame) / 1000, .075)) : 1 / 60;
    lastFrame = now;
    const before = elapsed % DURATION;
    elapsed += dt;
    const t = elapsed % DURATION;
    const command = lastPose ? (cues.find(([at]) => before < at && at <= t)?.[1] || 0) : -2;
    // Never reset the cat on a loop boundary. Both ends of the path hold
    // the same target so the idle breathing and tail stay in phase.
    shot = chase(t);
    pending = true;
    // Only switch raster size twice per lap. During the wide shot the
    // projected cat is smaller, so a 4x surface can replace the 6x close-up.
    const resolution = shot.wide > .72 ? Math.max(3, Math.round(quality * .67)) : quality;
    send({dt, x:shot.x, y:shot.y, resolution, command, coat:0, yaw:0});
  }

  function active() {
    return visible && !paused && !document.hidden;
  }
  function schedule() {
    timer = 0;
    if (active() && send && !pending && !raf) raf = requestAnimationFrame(frame);
  }
  function update() {
    clearTimeout(timer);
    cancelAnimationFrame(raf);
    timer = raf = lastFrame = 0;
    if (!active()) return;
    if (!connected) {
      connected = true;
      connect(stage.querySelector("canvas.cat"), {
        ready(draw, surface) {
          canvas = surface;
          send = draw;
          lastPose = null;
          elapsed = 0;
          pending = false;
          schedule();
        },
        pose(pose) {
          pending = false;
          lastPose = pose;
          paint(pose);
          if (!active()) return;
          // Keep one frame in flight. Spend less CPU on quiet holds and
          // leave headroom for the independent, interactive page actor.
          const hold = !pose.busy && (shot.wide === 0 || shot.wide === 1);
          meanCost = meanCost * .9 + pose.cost * .1;
          if (meanCost > 12 && quality > 3) {
            quality--;
            meanCost = 0;
          }
          if (hold) timer = setTimeout(schedule, Math.max(0, 35 - pose.cost));
          else schedule();
        },
        fail() {
          connected = pending = false;
          send = lastPose = null;
          shade.removeAttribute("style");
          stage.classList.remove("running", "animating");
          elapsed = 0;
          shot = chase(0);
          resize();
        }
      });
    } else schedule();
  }
  new ResizeObserver(resize).observe(stage);
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    update();
  }).observe(stage);
  document.addEventListener("visibilitychange", update);
  resize();
  return value => {
    paused = value;
    update();
  };
}
