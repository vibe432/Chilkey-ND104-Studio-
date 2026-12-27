#!/usr/bin/env python3
"""OS logos for the clock page's Windows-key icon (Settings: Windows, Linux or Apple): 26x26 like the stock icons,
light grey on see-through, plus a dimmed 'locked' version with a small padlock. Written into assets.h between the
OS markers (RGB565 + alpha, as gen_assets.c_array).

    gen_os_icons.py [preview.png]
"""
import re, sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageChops

HERE = Path(__file__).resolve().parent
S = 26
SS = 8                                   # supersampling
GREY = (205, 205, 205)
DIM = (95, 95, 95)


def big():
    im = Image.new("L", (S * SS, S * SS), 0)
    return im, ImageDraw.Draw(im)


def apple():
    m, d = big()
    u = SS
    d.ellipse((3 * u, 8 * u, 15 * u, 24 * u), fill=255)         # two lobes
    d.ellipse((11 * u, 8 * u, 23 * u, 24 * u), fill=255)
    d.ellipse((7 * u, 7 * u, 19 * u, 14 * u), fill=255)
    cut, dc = big()
    dc.ellipse((19 * u, 11 * u, 26 * u, 18 * u), fill=255)       # the bite
    dc.ellipse((10 * u, 4 * u, 16 * u, 9 * u), fill=255)         # the dip at the top
    m = ImageChops.subtract(m, cut)
    d = ImageDraw.Draw(m)
    d.polygon([(12 * u, 6 * u), (14 * u, 1 * u), (19 * u, 0 * u), (17 * u, 4 * u)], fill=255)   # the leaf, slanted
    return m


def tux():
    """Tux: body and head solid, the belly and face a softer tone, eyes dark, a beak and two feet."""
    m, d = big()
    u = SS
    d.ellipse((8 * u, 0 * u, 18 * u, 11 * u), fill=255)                         # head
    d.ellipse((5 * u, 7 * u, 21 * u, 25 * u), fill=255)                         # body
    d.polygon([(5 * u, 14 * u), (2 * u, 20 * u), (6 * u, 19 * u)], fill=255)    # flippers
    d.polygon([(21 * u, 14 * u), (24 * u, 20 * u), (20 * u, 19 * u)], fill=255)
    d.ellipse((8 * u, 11 * u, 18 * u, 24 * u), fill=110)                        # belly: half tone
    d.ellipse((9 * u, 3 * u, 17 * u, 10 * u), fill=110)                         # face
    d.ellipse((10 * u, 4 * u, 12 * u, 7 * u), fill=0)                           # eyes
    d.ellipse((14 * u, 4 * u, 16 * u, 7 * u), fill=0)
    d.polygon([(10 * u, 7 * u), (16 * u, 7 * u), (13 * u, 10 * u)], fill=255)   # beak
    d.ellipse((4 * u, 22 * u, 12 * u, 26 * u), fill=255)                        # feet
    d.ellipse((14 * u, 22 * u, 22 * u, 26 * u), fill=255)
    return m


def icon(mask, locked):
    m = mask.resize((S, S), Image.LANCZOS)
    col = DIM if locked else GREY
    im = Image.new("RGBA", (S, S), col + (0,))
    im.putalpha(m)
    if locked:                                                  # a small padlock, bottom right
        d = ImageDraw.Draw(im)
        d.rectangle((17, 18, 25, 25), fill=(230, 230, 230, 255))
        d.arc((18, 13, 24, 21), 180, 360, fill=(230, 230, 230, 255), width=2)
        d.point((21, 21), fill=(40, 40, 40, 255)); d.point((21, 22), fill=(40, 40, 40, 255))
    return im


def raw565(im):
    data = bytearray()
    px = im.get_flattened_data() if hasattr(im, "get_flattened_data") else im.getdata()
    for r, g, b, a in px:
        v = (r >> 3) << 11 | (g >> 2) << 5 | (b >> 3)
        data += bytes((v & 0xFF, v >> 8, a))
    return bytes(data)


def c_array(name, im):
    """Compressed like every other picture (compress_assets.pack); os_pic() in the patch unpacks one when shown."""
    from compress_assets import pack
    z = pack(raw565(im))
    rows = ",\n".join("    " + ", ".join(f"0x{x:02x}" for x in z[i:i + 24]) for i in range(0, len(z), 24))
    return f"static const u8 Z_{name}[{len(z)}] = {{\n{rows}\n}};\n"


def main():
    icons = {"os_linux": icon(tux(), False), "os_linux_l": icon(tux(), True), "os_apple": icon(apple(), False), "os_apple_l": icon(apple(), True)}
    sec = "/* OS BEGIN: Linux and Apple logos for the clock page (gen_os_icons.py; 26x26, compressed) */\n" + "".join(c_array(n, im) for n, im in icons.items()) + "/* OS END */\n"
    p = HERE / "assets.h"
    s = p.read_text()
    if "/* OS BEGIN" in s: s = re.sub(r"/\* OS BEGIN.*?/\* OS END \*/\n", lambda _: sec, s, flags=re.S)
    else: s = s.rstrip("\n") + "\n\n" + sec
    p.write_text(s)
    if len(sys.argv) > 1:
        sheet = Image.new("RGBA", (4 * 30 * 4, 30 * 4), (14, 17, 24, 255))
        for k, im in enumerate(icons.values()):
            b = im.resize((S * 4, S * 4), Image.NEAREST)
            sheet.paste(b, (k * 120 + 8, 8), b)
        sheet.save(sys.argv[1])
    print("os icons:", ", ".join(icons))


if __name__ == "__main__":
    main()
