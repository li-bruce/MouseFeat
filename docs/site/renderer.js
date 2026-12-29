// One Rust instance, one reusable pixel buffer and one canvas. The same
// code runs on the UI thread when the browser lacks transferable canvases.
let compiled;
async function compile() {
  const url = new URL("ink.wasm?v=steady2", import.meta.url);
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
  let data;
  return ({dt, x, y, resolution, command, coat, yaw, gestures=false, selecting=false, lift=0, tilt=0}) => {
    const start = performance.now();
    const side = Math.round(172 * resolution);
    if (canvas.width !== side) canvas.width = canvas.height = side;
    model.orbit(yaw);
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
      busy:model.busy() !== 0, cost:performance.now() - start };
  };
}
