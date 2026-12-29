"""Compare actual 3D workshop renders from two builds, on 64-bit Windows.

Example: python -B tools/motion_compare.py --base path/to/unpacked-v0.8.0
Use a trusted local release folder containing mousefeat_preview.dll, pets/
and examples/. The candidate defaults to build/mousefeat_preview.dll and
the current checkout's assets. No playback, input injection or screen capture.

The motion controller always receives 60 ticks per second. MP4 keeps all
ticks; GIF samples every other tick. Install Pillow and either FFmpeg on PATH
or imageio-ffmpeg. Use --sheet-only if an encoder is unavailable.
"""
import argparse
from contextlib import contextmanager, ExitStack
import ctypes as ct
from dataclasses import dataclass
from functools import lru_cache
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont

from free_preview import FONTS, ROOT, Frame
from dog_preview import NAMES

WORK = ROOT / "build/art-compare"
FPS = 60
SIZE = 896, 456
VIEW = 420, 300
INK, GREEN, MUTED = "#19372f", "#086a50", "#57716a"
PAPER, STAGE = "#fcfaf6", "#e8f2ed"


@dataclass(frozen=True)
class Shot:
    title: str
    slot: int
    ticks: int
    sample: int
    size: int
    source: tuple = (686, 490)
    dog_yaw: int = 0


# Each cut is a new workshop scene, avoiding accidental carryover of the
# last shot's simulated steering or animation clocks into the next shot.
# Slot 8 is the built-in pursuit: target moves at .92 s and reverses at 1.67 s.
SHOTS = (
    Shot("行走", 1, 120, 41, 85),
    # Side profile for the dog. The walk and stretch use the stock 3/4 view.
    Shot("奔跑", 2, 96, 39, 85, dog_yaw=14),
    Shot("追赶与转身", 8, 228, 114, 100, (504, 360)),
    Shot("伸展", 12, 120, 60, 130, (798, 570)),
)
TOTAL = sum(s.ticks for s in SHOTS)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def asset(root, relative):
    # Also accept the compact baseline folder made by copying just these
    # three files from a known release before rebuilding the workshop.
    file = root / relative
    return (file if file.is_file() else root / file.name).read_bytes()


def open_library(path):
    # Unique basenames prevent Windows from aliasing two releases. Work
    # from copies so a developer can rebuild either original during a run.
    raw = path.read_bytes()
    key = digest(raw)
    private = WORK / ("preview-" + key[:16] + ".dll")
    if not private.exists():
        private.write_bytes(raw)
    if digest(private.read_bytes()) != key:
        raise RuntimeError(f"Invalid private preview copy: {private}")
    dll = ct.CDLL(str(private))
    i, p, buf = ct.c_int32, ct.c_void_p, ct.c_char_p
    dll.mf_preview_new.argtypes = [buf, i, i]
    dll.mf_preview_new.restype = p
    dll.mf_preview_free.argtypes = [p]
    dll.mf_preview_free.restype = None
    dll.mf_glb_open_v1.argtypes = [buf, i, p, i]
    dll.mf_glb_open_v1.restype = p
    dll.mf_glb_map_v1.argtypes = [p, buf, i]
    dll.mf_preview_frame_v4.argtypes = [p, p, i, i, i, ct.POINTER(Frame)]
    return dll, key


@contextmanager
def player(dll, raw, dog, shot, outline):
    if dog:
        report = ct.create_string_buffer(256 * 1024)
        handle = dll.mf_glb_open_v1(raw, len(raw), report, len(report))
        if not handle:
            raise ValueError(report.value.decode("utf-8"))
    else:
        # The resident's default procedural cat, without a custom .rig.json.
        handle = dll.mf_preview_new(raw, len(raw), 0)
        if not handle:
            raise ValueError("Failed to open ink cat")
    try:
        if dog:
            mapping = json.dumps(dict(Version=1, Clips=NAMES, Yaw=shot.dog_yaw)).encode()
            if not dll.mf_glb_map_v1(handle, mapping, len(mapping)):
                raise ValueError("Dog requires all fifteen named actions")
        w, h = shot.source
        buffer = ct.create_string_buffer(w*h*4)

        def sample(tick):
            frame = Frame(time=tick/FPS, delta=1/FPS, action=shot.slot,
                          cat_3d=int(not dog), outline=int(outline), size=shot.size,
                          sleep=12, distance=12, response=70, gestures=1)
            alpha = dll.mf_preview_frame_v4(handle, buffer, w, h, 4*w, ct.byref(frame))
            if alpha != 255:
                raise RuntimeError(f"Unexpected scene opacity {alpha}")
            pixels = Image.frombytes("RGBa", (w, h), buffer.raw, "raw", "BGRa")
            bounds = pixels.getbbox()
            if not bounds or 0 in bounds[:2] or bounds[2] == w or bounds[3] == h:
                raise RuntimeError(f"{shot.title} tick {tick} clipped at {bounds}")
            return pixels

        yield sample
    finally:
        dll.mf_preview_free(handle)


@lru_cache(maxsize=8)
def font(point, bold=False):
    return ImageFont.truetype(str(FONTS / ("msyhbd.ttc" if bold else "msyh.ttc")), point*2)


def layout(dog, shot, check):
    # The backdrop, scale and tint are deliberately identical on both sides.
    image = Image.new("RGB", (SIZE[0]*2, SIZE[1]*2), PAPER)
    draw = ImageDraw.Draw(image)
    name = "麦芽" if dog else "墨团"
    draw.text((46, 30), name + "    /    3D 动作对照", font=font(22, True), fill=INK)
    draw.text((1744, 46), "MouseFeat", anchor="rm", font=font(17, True), fill=GREEN)
    for side, label in enumerate(("基准 A", "基准 B") if check else ("之前", "现在")):
        x = (20 + side * 436) * 2
        draw.rounded_rectangle((x, 116, x+840, 804), radius=34, fill=STAGE)
        draw.text((x+30, 139), label, font=font(17, True), fill=INK if not side else GREEN)
        draw.text((x+805, 145), "B" if side else "A", font=font(14, True),
                  anchor="ra", fill=MUTED)
    for i, item in enumerate(SHOTS):
        x = 48 + i*436
        draw.text((x, 819), "0" + str(i+1) + "    " + item.title,
                  font=font(15, shot == item), fill=GREEN if shot == item else MUTED)
        draw.rounded_rectangle((x, 877, x+391, 884), 3, fill="#dce6e0")
    return image.resize(SIZE, Image.Resampling.LANCZOS)


def compose(layout_image, frames, shot_index, tick):
    page = layout_image.copy()
    for side, pixels in enumerate(frames):
        # Downsample premultiplied pixels once. There is no interpolation
        # between frames, centering per pose or warping of the silhouettes.
        layer = pixels.resize(VIEW, Image.Resampling.LANCZOS).convert("RGBA")
        page.paste(layer, (20 + side*436, 96), layer)
    draw = ImageDraw.Draw(page)
    for i in range(shot_index+1):
        x = 24 + 218*i
        fraction = 1 if i < shot_index else (tick+1)/SHOTS[i].ticks
        draw.rounded_rectangle((x, 438, x+round(195*fraction), 441), radius=1, fill=GREEN)
    return page


def ffmpeg():
    if path := shutil.which("ffmpeg"):
        return path
    sys.path.insert(0, str(WORK / "deps"))
    import imageio_ffmpeg
    return imageio_ffmpeg.get_ffmpeg_exe()


@contextmanager
def encoder(file):
    if file is None:
        yield lambda image: None
        return
    binary = ffmpeg()
    cmd = [binary, "-hide_banner", "-loglevel", "error", "-y",
           "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "%dx%d"%SIZE,
           "-r", str(FPS), "-i", "pipe:0", "-an"]
    if file.suffix == ".gif":
        # Generate one palette per frame and keep the dither pattern stationary.
        cmd += ["-filter_complex", "fps=30,split[a][b];[a]palettegen=stats_mode=single[p];"
                "[b][p]paletteuse=new=1:dither=bayer:bayer_scale=4", "-loop", "0"]
    else:
        cmd += ["-vcodec", "libx264", "-threads", "3", "-pix_fmt", "yuv420p",
                "-crf", "16", "-movflags", "+faststart"]
    process = subprocess.Popen(cmd + [str(file)], stdin=subprocess.PIPE)
    try:
        yield lambda image: process.stdin.write(image.tobytes())
    finally:
        process.stdin.close()
        code = process.wait()
    if code:
        raise RuntimeError(f"FFmpeg exited with code {code}")
    result = subprocess.run([binary, "-v", "error", "-xerror", "-progress", "pipe:1",
                             "-i", str(file), "-fps_mode", "passthrough", "-f", "null", "-"],
                            stdout=subprocess.PIPE, text=True, check=True)
    counts = [int(line[6:]) for line in result.stdout.splitlines() if line.startswith("frame=")]
    expected = TOTAL // 2 if file.suffix == ".gif" else TOTAL
    if not counts or counts[-1] != expected:
        raise RuntimeError(f"Expected {expected} frames in {file}, received {counts[-1:]}")


def render(opts, libs, dog):
    model = "dog" if dog else "cat"
    file = "examples/dog/dog.glb" if dog else "pets/cat.pet.json"
    old = asset(opts.base, file)
    new = old if opts.self_check else asset(opts.assets, file)
    scenes = [(libs[0][0], old), (libs[1][0], new)]
    report = {"assets": [digest(old), digest(new)], "dlls": [item[1] for item in libs],
              "native_fps": FPS, "self_check": opts.self_check, "shots": []}
    if not opts.self_check and old == new and libs[0][1] == libs[1][1]:
        raise RuntimeError(f"Identical {model} inputs. Rebuild or specify --self-check.")
    sheet = Image.new("RGB", (SIZE[0], SIZE[1]*len(SHOTS)), PAPER)
    # Publish only complete, validated runs. A clipped frame or failed encode
    # must not overwrite the last good video on a developer's machine.
    with TemporaryDirectory(dir=opts.out) as staging:
        video = None if opts.sheet_only else Path(staging) / (model + "-motion." + opts.format)
        with encoder(video) as emit:
            sample_shots(opts, scenes, dog, report, sheet, emit)
        if not opts.self_check and not any(shot["changed"] for shot in report["shots"]):
            raise RuntimeError("No frames changed. Check the build or specify --self-check.")
        sheet.save(Path(staging) / (model+"-sheet.png"))
        (Path(staging) / (model+"-check.json")).write_text(json.dumps(report, indent=2)+"\n")
        for output in Path(staging).iterdir():
            output.replace(opts.out / output.name)


def sample_shots(opts, scenes, dog, report, sheet, emit):
    model = "dog" if dog else "cat"
    for index, shot in enumerate(SHOTS):
        template = layout(dog, shot, opts.self_check)
        changed = 0
        with ExitStack() as stack:
            pair = [stack.enter_context(player(lib, raw, dog, shot, opts.outline))
                    for lib, raw in scenes]
            # The sheet still runs every preceding physics tick.
            count = shot.sample+1 if opts.sheet_only else shot.ticks
            for tick in range(count):
                frames = [fn(tick) for fn in pair]
                changed += frames[0] != frames[1]
                if tick == shot.sample or not opts.sheet_only:
                    image = compose(template, frames, index, tick)
                    if tick == shot.sample:
                        sheet.paste(image, (0, SIZE[1]*index))
                    emit(image)
            report["shots"].append(dict(slot=shot.slot, ticks=count, changed=changed,
                                        dog_yaw=shot.dog_yaw if dog else None))
            print(f"{model} slot {shot.slot}: {changed}/{count} distinct", flush=True)
            if opts.self_check and changed:
                raise RuntimeError("Baseline split test must be pixel-identical")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", type=Path, default=WORK / "base")
    parser.add_argument("--dll", type=Path, default=ROOT / "build/mousefeat_preview.dll")
    parser.add_argument("--assets", type=Path, default=ROOT)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--format", choices=("mp4", "gif"), default="mp4")
    parser.add_argument("--pet", choices=("cat", "dog", "both"), default="both")
    parser.add_argument("--self-check", action="store_true", help="Compare the baseline to itself")
    parser.add_argument("--sheet-only", action="store_true", help="Render selected frames only")
    parser.add_argument("--outline", action=argparse.BooleanOptionalAction, default=True)
    opts = parser.parse_args()
    opts.out = opts.out or WORK / ("control" if opts.self_check else "comparison")
    opts.out.mkdir(parents=True, exist_ok=True)
    base = open_library(opts.base / "mousefeat_preview.dll")
    libs = (base, base if opts.self_check else open_library(opts.dll))
    for dog in (False, True):
        if opts.pet == "both" or opts.pet == ("dog" if dog else "cat"):
            render(opts, libs, dog)


if __name__ == "__main__":
    main()
