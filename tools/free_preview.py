"""Render the 2D/3D example reel, using the same v4 DLL as Studio.

Run after build.ps1 -Demo with 64-bit Python and Pillow on Windows.
No desktop input, resident process or per-user settings are involved.
"""
import base64
from bisect import bisect_right
from contextlib import contextmanager
import ctypes as c
import json
import os
from pathlib import Path
from shutil import copyfile

from PIL import Image, ImageDraw, ImageFont


ROOT = Path(__file__).resolve().parents[1]
FONTS = Path(os.environ["WINDIR"]) / "Fonts"
TITLES = ("张望", "伸懒腰", "洗脸", "扑玩")
END_MS = (2400, 4400, 6800, 8400)
STEP_MS = 30
SIZE = (720, 340)
SIDE = 512


class Frame(c.Structure):
    # Preserve the ABI order from native/src/scene/studio.rs.
    _fields_ = [(key, c.c_double) for key in ("time", "delta", "rig_phase")]
    _fields_ += [(key, c.c_int32) for key in (
        "x y live action size distance response sleep outline gestures clicks wheel "
        "down prop cat_3d boost_percent portal_clicks releases free_mode free_delay "
        "free_interval look_weight stretch_weight groom_weight play_weight"
    ).split()]


def load_preview():
    # Use a private DLL copy, allowing the main build to update its preview.
    path = ROOT / "build/reel/mousefeat_preview.dll"
    path.parent.mkdir(parents=True, exist_ok=True)
    copyfile(ROOT / "build/mousefeat_preview.dll", path)
    dll = c.CDLL(str(path))
    ptr, num = c.c_void_p, c.c_int32
    dll.mf_preview_new.restype = ptr
    dll.mf_preview_new.argtypes = [c.c_char_p, num, num]
    dll.mf_preview_free.argtypes = [ptr]
    dll.mf_preview_free.restype = None
    dll.mf_preview_rig_v1.argtypes = [ptr, c.c_char_p, num]
    dll.mf_preview_frame_v4.argtypes = [ptr, ptr, num, num, num, c.POINTER(Frame)]
    return dll


@contextmanager
def actor(dll, model):
    pet = json.loads((ROOT / "pets/cat.pet.json").read_text(encoding="utf-8-sig"))
    if not model:
        sheets = (ROOT / "examples/ink-cat-2d.zip").read_bytes()
        pet["Animation"] = base64.b64encode(sheets).decode("ascii")
    data = json.dumps(pet).encode("utf-8")
    handle = dll.mf_preview_new(data, len(data), 0)
    if not handle:
        raise ValueError("Failed to load cat")
    try:
        if model:
            rig = (ROOT / "examples/ink-cat.rig.json").read_bytes()
            if not dll.mf_preview_rig_v1(handle, rig, len(rig)):
                raise ValueError("Failed to load rig")
        pixels = c.create_string_buffer(SIDE * SIDE * 4)

        def render(ms):
            # Action 16 is Studio's four-clip playlist. Both clocks stay in sync.
            frame = Frame(time=ms * .001, delta=STEP_MS * .001, action=16,
                          size=100, outline=1, cat_3d=int(model))
            result = dll.mf_preview_frame_v4(handle, pixels, SIDE, SIDE, SIDE * 4,
                                             c.byref(frame))
            if result != 255:
                raise ValueError(f"Unexpected alpha {result}")
            image = Image.frombytes("RGBa", (SIDE, SIDE), pixels.raw, "raw", "BGRa")
            return image.convert("RGBA")

        yield render
    finally:
        dll.mf_preview_free(handle)


def background(active):
    # Supersample only the static interface. The cat art comes from the DLL.
    w, h = SIZE
    image = Image.new("RGB", (2 * w, 2 * h), "#FBFAF6")
    draw = ImageDraw.Draw(image)
    green = "#146C59"
    for index, (label, count, fill) in enumerate((
            ("2D  逐帧", "PNG", "#D8F0E6"),
            ("3D  关节", "RIG", "#EBE8F7"))):
        x = 24 + index * 710
        draw.rounded_rectangle((x, 24, x + 680, 544), 36, fill)
        for a in range(x + 40, x + 680, 40):
            for b in range(136, 528, 40):
                draw.ellipse((a - 2, b - 2, a + 2, b + 2), "#BDDCD0" if not index else "#DCD6EB")
        bold = ImageFont.truetype(str(FONTS / "msyhbd.ttc"), 36)
        draw.text((x + 38, 80), label, fill="#20493F" if not index else "#453E6B",
                  font=bold, anchor="lm")
        draw.text((x + 644, 80), count, font=ImageFont.truetype(str(FONTS / "consola.ttf"), 29),
                  fill="#52786B" if not index else "#716A93", anchor="rm")
    for i, label in enumerate(TITLES):
        x = 202 + i * 346
        font = ImageFont.truetype(str(FONTS / ("msyhbd.ttc" if i == active else "msyh.ttc")), 32)
        draw.text((x, 595), label, font=font, anchor="mm",
                  fill=green if i == active else "#63706D")
        draw.rounded_rectangle((x - 162, 640, x + 162, 649), 4,
                               green if i < active else "#E0E7E3")
    return image.resize(SIZE, Image.Resampling.LANCZOS)


def frames(dll):
    tabs = [background(i) for i in range(4)]
    with actor(dll, False) as flat, actor(dll, True) as solid:
        crops = []
        for ms in range(0, END_MS[-1], STEP_MS):
            action = bisect_right(END_MS, ms)
            start = END_MS[action - 1] if action else 0
            progress = (ms - start) / (END_MS[action] - start)
            image = tabs[action].copy()
            for i, cat in enumerate((flat(ms), solid(ms))):
                l, t, r, b = cat.getbbox()
                if min(l, t, SIDE - r, SIDE - b) < 2:
                    raise ValueError(f"Native clipping at {ms} ms, model {i}")
                if ms == 0:
                    # Fix the pivot once, keeping all later leaps and head motion.
                    zoom = min(215 / (r - l), (129 if i else 139) / (b - t))
                    side = round(SIDE * zoom)
                    x = round(182 + 355 * i - (l + r) / 2 * side / SIDE)
                    y = round((184 if i else 174) - (t + b) / 2 * side / SIDE)
                    crops.append((x, y, side))
                x, y, side = crops[i]
                # Resize the fixed surface so a changing bounding box never
                # rounds a paw to another pixel or changes the projection.
                art = cat.resize((side, side), Image.Resampling.LANCZOS)
                l, t, r, b = art.getbbox()
                if not (18 <= x + l - i * 355 and x + r - i * 355 <= 346 and
                        56 <= y + t and y + b <= 264):
                    raise ValueError(f"Panel clipping at {ms} ms, model {i}")
                image.paste(art, (x, y), art)
            x = 20 + 173 * action
            ImageDraw.Draw(image).rounded_rectangle((x, 320, x + max(4, round(162 * progress)), 324),
                                                    2, "#146C59")
            yield image


def main():
    dll = load_preview()
    # A shared palette avoids frame-to-frame colour changes on the coat.
    sample = Image.new("RGB", (SIZE[0], 4 * SIZE[1]))
    for i, frame in enumerate(frames(dll)):
        if i in (24, 110, 176, 251):
            action = bisect_right(END_MS, i * STEP_MS)
            sample.paste(frame, (0, action * SIZE[1]))
    sample.save(ROOT / "build/free-samples.png")
    palette = sample.quantize(colors=144)
    reel = [img.quantize(palette=palette, dither=Image.Dither.NONE) for img in frames(dll)]
    output = ROOT / "docs/free-actions.gif"
    reel[0].save(output, save_all=True, append_images=reel[1:], duration=STEP_MS,
                 loop=0, disposal=1, optimize=True)
    with Image.open(output) as video:
        duration = 0
        for i in range(video.n_frames):
            video.seek(i)
            video.load()
            duration += video.info["duration"]
        assert video.size == SIZE and duration == END_MS[-1]
        print(f"{video.n_frames} frames, {duration} ms, {output.stat().st_size} bytes")


if __name__ == "__main__":
    main()
