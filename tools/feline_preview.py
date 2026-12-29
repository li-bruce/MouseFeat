"""Record the procedural cat showcase with the real Studio DLL, without touching the desktop.

Windows x64, Pillow. Run after build.ps1 -Test. The v4 compatibility interface
shares v5's renderer for explicit single-action previews.
"""
from contextlib import ExitStack, contextmanager
import ctypes as ct
import json
import sys
from PIL import Image, ImageDraw, ImageFont
from free_preview import ROOT, FONTS, Frame, load_preview

# Each duration includes the end of one gesture or an integral number of strides.
SHOTS = (
    (1, "小步慢跑", 1.33, .34),
    (2, "大步狂奔", 1.33, .27),
    (3, "单击探爪", 1.14, .54),
    (5, "上滚 · 向左追尾", 1.49, .36),
    (21, "下滚 · 向右追尾", 1.49, .36),
    (18, "弓背吼叫", 2.25, 1.02),
    (19, "玩球", 3.20, .54),
    (12, "伸懒腰", 2., 1.12),
    (20, "舔毛", 2.8, .76),
    (13, "洗脸", 2.4, .78),
    (7, "蜷睡", 1.44, .88),
)
SIZE = 704
STEP = .04
FONT = ImageFont.truetype(str(FONTS / "msyhbd.ttc"), 20)
SMALL = ImageFont.truetype(str(FONTS / "msyh.ttc"), 15)
PAPER = "#EFF6F3"
INK = "#183B36"
TEAL = "#107E67"


@contextmanager
def cat(dll, mode):
    data = json.loads((ROOT / "pets/cat.pet.json").read_text(encoding="utf-8-sig"))
    if mode == 2:
        data.update(Body="#D88A43", Inner="#F5B29A", Iris="#6FCFB0")
    raw = json.dumps(data).encode()
    handle = dll.mf_preview_new(raw, len(raw), 0)
    if not handle:
        raise RuntimeError("Cannot load the cat")
    try:
        pixels = ct.create_string_buffer(SIZE * SIZE * 4)

        def frame(action, t):
            args = Frame(time=t, delta=STEP, action=action, size=85,
                         cat_3d=int(mode > 0), outline=1, gestures=1)
            result = dll.mf_preview_frame_v4(handle, pixels, SIZE, SIZE, SIZE * 4,
                                             ct.byref(args))
            if result != 255:
                raise ValueError("Preview render failed")
            rgba = Image.frombytes("RGBa", (SIZE, SIZE), pixels.raw, "raw", "BGRa").convert("RGBA")
            x0, y0, x1, y1 = rgba.getbbox()
            if min(x0, y0, SIZE-x1, SIZE-y1) <= 0:
                raise ValueError(f"Clipped frame {mode=} {action=} {t=} {rgba.getbbox()}")
            return rgba
        yield frame
    finally:
        dll.mf_preview_free(handle)


def place(sheet, frame, x, y, size):
    art = frame.resize((size, size), Image.Resampling.LANCZOS)
    sheet.paste(art, (x-size//2, y-size//2), art)


def sheet(render, out):
    # A film strip lets reviewers inspect footfalls and the point of contact.
    canvas = Image.new("RGB", (1152, 132*len(SHOTS)), PAPER)
    pen = ImageDraw.Draw(canvas)
    for row, (slot, title, duration, _) in enumerate(SHOTS):
        y = row*132+66
        pen.text((12, y), title, INK, font=SMALL, anchor="lm")
        for col in range(7):
            span = {1:2/3,2:1/3}.get(slot, duration)
            place(canvas, render(slot, (col+.40)*span/7), 204+146*col, y, 183)
    canvas.save(ROOT / "build" / out)


def reel(actors):
    for idx, (slot, title, duration, _) in enumerate(SHOTS):
        base = Image.new("RGB", (720, 278), PAPER)
        pen = ImageDraw.Draw(base)
        pen.text((23, 26), title, INK, font=FONT, anchor="lm")
        pen.text((697, 26), f"MouseFeat    /    {idx+1:02d}    /    {len(SHOTS)}", TEAL, font=SMALL, anchor="rm")
        for i, name in enumerate(("2D   墨团", "3D   墨团", "3D   蜜橘")):
            pen.text((120+i*240, 250), name, INK, font=SMALL, anchor="mm")
        steps = round(duration/STEP)
        for j in range(steps):
            frame = base.copy()
            for i, render in enumerate(actors):
                place(frame, render(slot, j*duration/steps), 120+i*240, 140, 295)
            pen = ImageDraw.Draw(frame)
            pen.rectangle((0,274,round(720*(idx+(j+1)/steps)/len(SHOTS)),277), TEAL)
            yield frame.quantize(160, dither=Image.Dither.NONE)


if __name__ == "__main__":
    lib = load_preview()
    with ExitStack() as stack:
        actors = [stack.enter_context(cat(lib, i)) for i in range(3)]
        for i in range(2):
            sheet(actors[i], f"feline-{i+2}d.png")
        if "--sheet" not in sys.argv:
            frames = reel(actors)
            path = ROOT / "docs/feline.gif"
            next(frames).save(path, save_all=True, append_images=frames, loop=0,
                              duration=40, optimize=True, disposal=1)
            print(path, path.stat().st_size)
