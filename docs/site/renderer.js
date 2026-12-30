// One Rust instance, one reusable pixel buffer and one canvas. The same
// code runs on the UI thread when the browser lacks transferable canvases.
let compiled;
async function compile() {
  const url = new URL("ink.wasm?v=v0142", import.meta.url);
  const response = await fetch(url);
  if (!response.ok) throw new Error("Missing ink.wasm");
  return WebAssembly.compile(await response.arrayBuffer());
}

export async function renderer(canvas) {
  // Main-thread fallback can share compiled code, never actor memory.
  compiled ??= compile().catch(error => { compiled = null; throw error; });
  const instance = await WebAssembly.instantiate(await compiled);
  const model = instance.exports;
  const context = canvas.getContext("2d", { alpha:true });
  if (!context) throw new Error("No canvas context");
  let data, reactions = false;
  return ({dt, x, y, resolution, command, coat, yaw, interactive=false, gestures=false, selecting=false, lift=0, tilt=0, radius=11}) => {
    const start = performance.now();
    const side = Math.round(172 * resolution);
    if (canvas.width !== side) canvas.width = canvas.height = side;
    // Seed once per live companion. The scripted hero has its own cues.
    if (interactive && !reactions) {
      model.reactions(Math.floor(Math.random() * 0x100000000));
      reactions = true;
    }
    model.orbit(yaw);
    if (interactive) model.set_quiet_radius(radius);
    model.gestures(selecting ? -1 : Number(gestures));
    model.vault(lift, tilt);
    const ptr = model.draw(dt, x, y, resolution, side, side, command, coat);
    if (!ptr) throw new Error("Invalid stage");
    const buffer = model.memory.buffer;
    if (!data || data.width !== side || data.data.buffer !== buffer || data.data.byteOffset !== ptr) {
      data = new ImageData(new Uint8ClampedArray(buffer, ptr, 4 * side * side), side, side);
    }
    context.putImageData(data, 0, 0);
    return { x:model.anchor_x(), y:model.anchor_y(), spine:model.spine() + yaw,
      nap:model.nap(), lift:model.lift(), pass:model.pass(), speed:model.speed(),
      boost:model.boost(), portal:model.portal(), grip:model.grip(), dizzy:model.dizzy(),
      quietX:model.quiet_x(), quietY:model.quiet_y(), quietRadius:model.quiet_radius(),
      quietOuter:model.quiet_outer_radius(), quietPending:model.quiet_pending() !== 0,
      reaction:model.reaction(), tracking:model.tracking() !== 0,
      busy:model.busy() !== 0, cost:performance.now() - start };
  };
}
