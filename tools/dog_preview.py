"""Render the dog from its GLB through the same native preview as the workshop.
Run from the checkout with 64-bit Python, Pillow and a freshly built preview DLL.
"""
import ctypes as ct
import json
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
from free_preview import Frame, load_preview, ROOT, FONTS

SLOTS = "Idle Walk Run Click Drag Roll Dizzy Sleep Chase Boost Portal Look Stretch Groom Play".split()
NAMES = ["Dog_" + slot for slot in SLOTS]
SEQUENCE = [(0, "待机"), (1, "行走"), (2, "奔跑"), (11, "张望"), (12, "伸展"), (14, "扑玩")]


def render():
    lib = load_preview()
    p, i = ct.c_void_p, ct.c_int32
    lib.mf_glb_open_v1.restype = p
    lib.mf_glb_open_v1.argtypes = [ct.c_char_p, i, p, i]
    lib.mf_glb_map_v1.argtypes = [p, ct.c_char_p, i]
    raw = (ROOT / "examples/dog/dog.glb").read_bytes()
    result = ct.create_string_buffer(256 * 1024)
    scene = lib.mf_glb_open_v1(raw, len(raw), result, len(result))
    report = json.loads(result.value)
    if not scene:
        raise ValueError(report)
    try:
        clips = dict(report["clips"])
        print(clips)
        assert len(clips) == 15 and set(clips) == set(NAMES)
        w, h = 652, 574
        pixels = ct.create_string_buffer(w * h * 4)
        def picture(slot, phase, yaw=0):
            bind = json.dumps(dict(Version=1, Clips=NAMES, Yaw=yaw)).encode()
            if lib.mf_glb_map_v1(scene, bind, len(bind)) != 1:
                raise ValueError("Invalid bindings")
            frame = Frame(time=phase*clips[NAMES[slot]], delta=.04, action=slot,
                          size=140, rig_phase=3+phase, outline=0)
            assert lib.mf_preview_frame_v4(scene, pixels, w, h, w*4, ct.byref(frame)) == 255
            img = Image.frombytes("RGBa", (w, h), pixels.raw, "raw", "BGRa").convert("RGBA")
            box = img.getbbox()
            assert box and box[0]>0 and box[1]>0 and box[2]<w and box[3]<h, (box, slot, phase)
            return img

        hero = picture(0, .24, -12)
        hero.crop(hero.getbbox()).save(ROOT / "docs/dog.png")
        board = Image.new("RGB", (1000, 540), "#f5f1e9")
        for index in range(15):
            img = picture(index, .38).resize((210, 185), Image.Resampling.LANCZOS)
            board.paste(img, (200*(index%5)-5, 180*(index//5)+4), img)
        board.save(ROOT / "build/dog-contact.png")
        frames = []
        font = ImageFont.truetype(str(FONTS / "msyhbd.ttc"), 20)
        mono = ImageFont.truetype(str(FONTS / "consola.ttf"), 17)
        for s, label in SEQUENCE:
            count = max(10, round(clips[NAMES[s]] * 25))
            for k in range(count):
                img = picture(s, k/count).resize((391,344), Image.Resampling.LANCZOS)
                bg = Image.new("RGB", (500, 365), "#f7f5ee")
                bg.paste(img, (54, -5), img)
                d = ImageDraw.Draw(bg)
                d.line((24, 306, 476, 306), fill="#d1d7cd")
                d.text((26, 321), "麦芽   /   "+label, font=font, fill="#154c41")
                d.text((471, 335), NAMES[s], anchor="rm", font=mono, fill="#196f59")
                frames.append(bg.convert("P", palette=Image.Palette.ADAPTIVE, colors=128))
        reel = ROOT / "docs/dog-demo.gif"
        frames[0].save(reel, save_all=True, append_images=frames[1:], duration=40, loop=0)
        print("GLB reel", len(frames), reel.stat().st_size)
    finally:
        lib.mf_preview_free(scene)


if __name__ == "__main__":
    render()
