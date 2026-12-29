// Rebuild the static first frame without a browser, using Node 20.15+.
// Keep the same anchor as the live cat, so WebAssembly startup never flashes.
import { readFile, writeFile } from "node:fs/promises";
import { crc32, deflateSync } from "node:zlib";
const site = new URL("../docs/site/", import.meta.url);
const { instance } = await WebAssembly.instantiate(await readFile(new URL("ink.wasm", site)));
const pet = instance.exports;
const scale = 8, width = 92 * scale, height = 64 * scale;
const src = 172 * scale;
const ptr = pet.draw(1 / 60, 0, 0, scale, src, src, -2, 0);
const pixels = Buffer.from(pet.memory.buffer);
const stride = 4 * width + 1;
const rows = Buffer.alloc(stride * height);
for (let i = 0; i < height; i++) {
  const offset = ptr + ((src / 2 - 36 * scale + i) * src + src / 2 - 61 * scale) * 4;
  pixels.copy(rows, i * stride + 1, offset, offset + 4 * width);
}
function uint(v) {
  const out = Buffer.alloc(4);
  out.writeUInt32BE(v);
  return out;
}
function chunk(code, data) {
  const part = Buffer.concat([Buffer.from(code), data]);
  return Buffer.concat([uint(data.length), part, uint(crc32(part))]);
}
const format = Buffer.concat([uint(width), uint(height), Buffer.from([8, 6, 0, 0, 0])]);
await writeFile(new URL("ink.png", site), Buffer.concat([
  Buffer.from("89504e470d0a1a0a", "hex"), chunk("IHDR", format),
  chunk("IDAT", deflateSync(rows, { level: 9 })), chunk("IEND", Buffer.alloc(0))
]));
