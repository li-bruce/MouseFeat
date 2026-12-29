import { renderer } from "./renderer.js?v=steady2";

let draw;
self.onmessage = async ({ data }) => {
  try {
    if (data.canvas) {
      draw = await renderer(data.canvas);
      self.postMessage({ ready:true });
    } else {
      self.postMessage(draw(data));
    }
  } catch {
    self.postMessage({ failed:true });
  }
};
