// The server owns motion in a normalized yard. Clients only animate the space
// between snapshots. No pointer coordinates or screen data leave the page.
const $ = selector => document.querySelector(selector);
const lobby = $("#lobby"), room = $("#room"), code = $("#code");
const yard = $("#actors"), people = $("#people"), status = $("#connection");
const actors = new Map();
const actions = {idle:"休息", look:"张望", walk:"散步", run:"奔跑", jump:"跳跃"};
const buttons = document.querySelectorAll("[data-action]");
let session, polling, lock, moving = !matchMedia("(prefers-reduced-motion: reduce)").matches;
let width = 1, height = 1, frameId, restTimer, model;

// Compile the existing 3D model once. Each live cat gets an independent rig
// clock and pixel buffer. A missing Wasm file still permits a lightweight demo.
async function loadModel() {
  try {
    const file = await fetch("/ink.wasm");
    if (!file.ok) throw new Error();
    model = await WebAssembly.compile(await file.arrayBuffer());
  } catch {
    $("#fallback").hidden = false;
  }
  for (const a of actors.values()) a.painted = false;
  repaint();
}

function createActor(person) {
  const root = document.createElement("div");
  root.className = "actor";
  root.innerHTML = '<svg aria-hidden="true"><use href="#cat"/></svg><canvas hidden></canvas>';
  const canvas = root.querySelector("canvas");
  const a = {root, canvas, x:person.x, y:person.y, angle:.37, lastDraw:0, look:-1};
  yard.append(root);
  if (session) {
    const row = document.createElement("li");
    row.innerHTML = "<i></i><b></b><span></span>";
    row.querySelector("b").textContent = person.name;
    row.dataset.pet = person.pet;
    a.label = row.lastElementChild;
    a.row = row;
    people.append(row);
    root.append(row.querySelector("b").cloneNode(true));
    if (person.id === session.id) {
      root.classList.add("me");
      row.classList.add("me");
    }
  }
  actors.set(person.id, a);
  return a;
}

function clearActors() {
  actors.clear();
  yard.replaceChildren();
  people.replaceChildren();
}

function lobbyCat() {
  const pet = Number(lobby.elements.pet.value);
  const a = actors.get("preview") || createActor({id:"preview", x:.5, y:.62});
  a.root.dataset.pet = pet;
  a.pose = {x:.5, y:.62, action:"idle", pet, vx:0, vy:0};
  a.lastDraw = 0;
  a.painted = false;
  repaint();
}

function snapshot(state) {
  if (state.tick < session.tick) return;
  const nextTick = session.tick !== state.tick;
  if (nextTick) {
    session.received = performance.now();
    session.tick = state.tick;
  }
  session.hz = state.hz;
  for (const [id, a] of actors) {
    if (!state.members.some(person => person.id === id)) {
      a.root.remove();
      a.row.remove();
      actors.delete(id);
    }
  }
  for (const p of state.members) {
    const a = actors.get(p.id) || createActor(p);
    if (nextTick || !a.pose) {
      a.fromX = a.x;
      a.fromY = a.y;
    }
    if (a.pose?.action !== p.action) a.label.textContent = actions[p.action];
    a.pose = p;
    a.root.dataset.pet = p.pet;
  }
  $("#count").textContent = actors.size + " / " + state.limit;
  repaint();
}

function drawRig(a, time, lift, pitch, z) {
  if (!a.rig) {
    a.rig = new WebAssembly.Instance(model).exports;
    a.rig.gestures(0);
    a.rig.set_quiet_radius(4);
    a.ctx = a.canvas.getContext("2d");
  }
  const rig = a.rig, p = a.pose;
  // Rasterize less often than positioning. Resolution and total rig work
  // are bounded as the room fills, with no per-frame canvas allocations.
  const active = p.action !== "idle";
  const interval = active ? 1000 / (actors.size > 4 ? 24 : 36) : 80;
  const elapsed = time - a.lastDraw;
  if (a.lastDraw && elapsed < interval - 1) return;
  const scale = session ? (actors.size > 4 ? 1 : 1.5) : Math.min(5, Math.ceil(z * 1.2));
  const side = 172 * scale;
  if (a.canvas.width !== side) a.canvas.width = a.canvas.height = side;
  const bearing = session ? a.angle : .56;
  const dx = Math.cos(bearing), dy = Math.sin(bearing);
  // Feed a local walking target into MouseFeat's existing stride controller.
  // Its pursuit never changes the shared position or the room's clock.
  let cmd = a.lastDraw ? 0 : session ? -1 : -2;
  if (p.action === "look" && a.look !== p.actionTick && a.lastDraw) {
    a.look = p.actionTick;
    cmd = 12;
  }
  if (p.action !== "look" || !a.lastDraw) {
    a.targetX = (p.x - .5) * 1100 + 22 * dx;
    a.targetY = (p.y - .5) * 687.5 + 22 * dy;
  }
  rig.orbit(session ? bearing - (a.lastDraw ? rig.spine() : .37) : 0);
  rig.vault(lift, pitch);
  const ptr = rig.draw(a.lastDraw ? elapsed / 1000 : 1/30,
    a.targetX, a.targetY, scale, side, side, cmd, p.pet);
  if (!a.image || a.image.width !== side || a.image.data.buffer !== rig.memory.buffer ||
      a.image.data.byteOffset !== ptr) {
    a.image = new ImageData(new Uint8ClampedArray(rig.memory.buffer, ptr, 4 * side * side), side, side);
  }
  a.ctx.putImageData(a.image, 0, 0);
  a.canvas.hidden = false;
  a.root.firstElementChild.setAttribute("hidden", "");
  a.lastDraw = time;
}

function paint(time) {
  frameId = 0;
  if (document.hidden) return;
  const dt = session ? Math.max(0, Math.min(.25, (time - session.lastFrame) / 1000)) : 0;
  if (session) session.lastFrame = time;
  // One tick behind live motion. Correct small differences in network timing
  // gently instead of jumping forward when a packet arrives late.
  const phase = session ? Math.max(0, (time - session.received) * session.hz / 1000) : 1;
  const t = moving ? Math.min(1, phase) : 1;
  const z = session ? Math.min(2.2, width / 285, height / 176) * Math.min(1, 2 / Math.sqrt(actors.size))
                    : Math.min(width / 125, height / 92);
  const edge = Math.max(42, 40 * z), top = 65 * z;
  let resting = true;
  for (const a of actors.values()) {
    // Keep polling membership while paused, but leave existing sprites still.
    if (!moving && a.painted) continue;
    const p = a.pose;
    if (p.action !== "idle" || (session && t < 1 && (p.x !== a.fromX || p.y !== a.fromY))) resting = false;
    let x = width * .5, y = height * .69, lift = 0, pitch = 0;
    if (session) {
      a.x = a.fromX + (p.x - a.fromX) * t;
      a.y = a.fromY + (p.y - a.fromY) * t;
      x = edge + a.x * (width - edge * 2);
      y = top + a.y * (height - top - 42);
      if (Math.hypot(p.vx, p.vy) > .01) {
        const delta = Math.atan2(p.vy * .625, p.vx) - a.angle;
        a.angle += Math.atan2(Math.sin(delta), Math.cos(delta)) * (1 - Math.exp(-11 * dt));
      }
      if (p.action === "jump" && moving) {
        const u = Math.min(1, (session.tick - p.actionTick + phase) / session.hz);
        lift = Math.sin(u * Math.PI);
        pitch = 1 - 2 * u;
      }
    }
    a.root.style.transform = "translate3d(" + x + "px," + y + "px,0)";
    a.root.style.zIndex = Math.round(y);
    if (z !== a.scale) {
      a.scale = z;
      a.root.style.setProperty("--size", 172 * z + "px");
    }
    a.root.style.setProperty("--shadow", 1 - .46 * lift);
    if (model && !a.fallback) {
      try { drawRig(a, time, lift, pitch, z); }
      catch {
        a.fallback = true;
        a.canvas.hidden = true;
        a.root.firstElementChild.removeAttribute("hidden");
        $("#fallback").hidden = false;
      }
    }
    const graphic = a.canvas.hidden ? a.root.firstElementChild : a.canvas;
    graphic.style.left = (a.canvas.hidden ? 0 : Math.cos(a.angle) * 12 * z) + "px";
    graphic.style.top = (Math.sin(a.angle) * 9 - 25 - lift * 23) * z + "px";
    a.painted = true;
  }
  if (moving && resting) restTimer = setTimeout(repaint, 80);
  else if (moving) repaint();
}

function repaint() {
  clearTimeout(restTimer);
  if (!document.hidden && !frameId) frameId = requestAnimationFrame(paint);
}

new ResizeObserver(([{contentRect}]) => {
  width = contentRect.width;
  height = contentRect.height;
  for (const a of actors.values()) a.painted = false;
  repaint();
}).observe(yard);

function setMotion(value) {
  moving = value;
  const label = moving ? "暂停动画" : "继续动画";
  $("#pause").setAttribute("aria-label", label);
  $("#pause").title = label;
  $("#pause path").setAttribute("d", moving ? "M8 5v14M16 5v14" : "M7 4L19 12 7 20Z");
  repaint();
}
$("#pause").onclick = () => setMotion(!moving);

async function request(path, data, member) {
  const headers = {};
  if (data) headers["Content-Type"] = "application/json";
  if (member) headers.Authorization = "Bearer " + member.token;
  const response = await fetch("/api/rooms" + path, {
    method:data ? "POST" : "GET", headers, body:JSON.stringify(data),
    signal:AbortSignal.timeout(6000), keepalive:path.endsWith("/leave")
  });
  const result = await response.json();
  if (!response.ok) throw Object.assign(new Error(result.error), {status:response.status});
  return result;
}

function connected(ok) {
  status.textContent = ok ? "已连接" : "重连中";
  status.classList.toggle("retry", !ok);
  for (const b of buttons) b.disabled = !ok || !!lock;
}

function showRoom(joined) {
  lobby.hidden = joined;
  room.hidden = status.hidden = $("#leave").hidden = !joined;
  document.body.classList.toggle("joined", joined);
  $("#message").textContent = "";
  clearActors();
}

function toggleJoin(yes) {
  code.required = yes;
  $("#invite").hidden = !yes;
  $("#enter span").textContent = yes ? "加入房间" : "创建房间";
  $("#switch").textContent = yes ? "改为创建" : "加入房间";
  $("#error").textContent = "";
}

function leave(reason = "") {
  const old = session;
  session = null;
  clearTimeout(polling);
  clearTimeout(lock);
  lock = null;
  if (!reason) request("/" + old.code + "/leave", {}, old).catch(() => {});
  showRoom(false);
  toggleJoin(!!reason);
  $("#error").textContent = reason;
  lobbyCat();
}

// Only one poll at a time. Session identity protects a new room from delayed
// results belonging to the last room. Tokens stay in this tab's memory.
async function poll() {
  const s = session;
  if (!s || s.pending) return;
  s.pending = true;
  const sequence = s.cue;
  const start = performance.now();
  try {
    const state = await request("/" + s.code, undefined, s);
    if (s !== session) return;
    if (s.cue === sequence) snapshot(state);
    s.backoff = 0;
    connected(true);
  } catch (err) {
    if (s !== session) return;
    if (err.status === 404 || err.status === 401) return leave(err.message);
    s.backoff = Math.min(5000, s.backoff * 2 || 500);
    connected(false);
  } finally {
    s.pending = false;
    if (s === session) {
      polling = setTimeout(poll, document.hidden ? 10000 :
        s.backoff || Math.max(40, 1000 / s.hz - (performance.now() - start)));
    }
  }
}

$("#switch").onclick = () => {
  toggleJoin(!code.required);
  (code.required ? code : $("#name")).focus();
};
lobby.onchange = e => { if (e.target.name === "pet") lobbyCat(); };
lobby.onsubmit = async e => {
  e.preventDefault();
  if ($("#enter").disabled) return;
  const path = code.required ? "/" + code.value.toUpperCase() + "/join" : "";
  $("#switch").disabled = $("#enter").disabled = true;
  $("#error").textContent = "";
  try {
    const {id, token, code:roomCode, state} = await request(path, {
      name:$("#name").value.trim(), pet:Number(lobby.elements.pet.value)
    });
    session = {id, token, code:roomCode, lastFrame:performance.now(), cue:0};
    showRoom(true);
    $("#number").textContent = code.value = roomCode;
    connected(true);
    snapshot(state);
    polling = setTimeout(poll, 1000 / state.hz);
  } catch (err) {
    $("#error").textContent = err.status ? err.message : "连接失败，请检查房间服务。";
  } finally {
    $("#switch").disabled = $("#enter").disabled = false;
  }
};

$("#leave").onclick = () => leave();
$("#share").onclick = async () => {
  const s = session;
  try {
    await navigator.clipboard.writeText(s.code);
    if (session === s) $("#message").textContent = "已复制，朋友可在同一服务上加入。";
  } catch {
    if (session !== s) return;
    const range = document.createRange();
    range.selectNodeContents($("#number"));
    getSelection().removeAllRanges();
    getSelection().addRange(range);
    $("#message").textContent = "已选中房间码，请手动复制。";
  }
};
for (const button of buttons) button.onclick = async () => {
  const s = session;
  if (!s || lock) return;
  if (!moving) setMotion(true);
  lock = true;
  connected(true);
  $("#message").textContent = "";
  try {
    const state = await request("/" + s.code + "/action", {action:button.dataset.action}, s);
    if (session !== s) return;
    s.cue++;
    snapshot(state);
    lock = setTimeout(() => { lock = null; connected(!s.backoff); }, 2000);
  } catch (err) {
    if (session !== s) return;
    lock = null;
    connected(!s.backoff);
    $("#message").textContent = err.status ? err.message : "动作发送失败，请稍后再试。";
  }
};
document.addEventListener("visibilitychange", () => {
  clearTimeout(polling);
  if (session) poll();
  repaint();
});
addEventListener("pagehide", e => {
  if (session && !e.persisted) request("/" + session.code + "/leave", {}, session).catch(() => {});
});
setMotion(moving);
lobbyCat();
loadModel();
