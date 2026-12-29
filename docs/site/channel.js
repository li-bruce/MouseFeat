import { renderer } from "./renderer.js?v=steady2";

// Each actor has its own Wasm state and a single consumer of its canvas.
// Playback and page input decide when to send the next frame independently.
const transferred = new WeakSet();

export function connect(canvas, { ready, pose, fail }) {
  let live = true, worker;
  function disconnect() {
    live = false;
    worker?.terminate();
    worker = null;
  }
  function failed(error) {
    if (!live) return;
    disconnect();
    fail(error);
  }
  function restore() {
    // A transferred canvas can never regain a local context, even if
    // the worker failed to initialize or a previous attempt was cancelled.
    if (!transferred.has(canvas)) return;
    const next = canvas.cloneNode(false);
    canvas.replaceWith(next);
    canvas = next;
  }
  async function local() {
    worker?.terminate();
    worker = null;
    restore();
    let draw;
    try { draw = await renderer(canvas); }
    catch (error) { failed(error); return; }
    if (!live) return;
    ready(job => {
      if (!live) return;
      let frame;
      try { frame = draw(job); }
      catch (error) { failed(error); return; }
      pose(frame);
    }, canvas);
  }

  restore();
  if (canvas.transferControlToOffscreen && typeof Worker === "function") {
    try {
      worker = new Worker(new URL("./worker.js?v=steady2", import.meta.url), { type:"module" });
      worker.onmessage = ({data}) => {
        if (!worker) return;
        if (data.ready) ready(job => {
          try { worker?.postMessage(job); }
          catch { local(); }
        }, canvas);
        else if (data.failed) local();
        else pose(data);
      };
      worker.onerror = event => {
        event.preventDefault();
        if (worker) local();
      };
      const drawing = canvas.transferControlToOffscreen();
      transferred.add(canvas);
      worker.postMessage({canvas:drawing}, [drawing]);
      return disconnect;
    } catch { /* Start locally if module workers or transfer are disabled. */ }
  }
  local();
  return disconnect;
}
