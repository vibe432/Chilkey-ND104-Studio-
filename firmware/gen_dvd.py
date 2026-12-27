#!/usr/bin/env python3
"""Make the bouncing-logo screen's picture (NW_DVD) from a logo file and put it into nowplaying_patch.c.

    ~/nd104/.venv/bin/python3 gen_dvd.py <logo.png|logo.svg> [--size 76x40]
    ~/nd104/.venv/bin/python3 gen_dvd.py --placeholder

The logo becomes a 16-level coverage mask (4 bits a pixel): the firmware tints it with the current rainbow colour
every time it bounces, like the old DVD players. Shape = the logo's alpha if it has transparency, otherwise how far
each pixel is from the background colour (the corner pixel). Rewrites the block between the DVD-LOGO markers.
"""
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
SRC = HERE / "nowplaying_patch.c"
BEGIN, END = "/* DVD-LOGO BEGIN (gen_dvd.py) */", "/* DVD-LOGO END */"


def load(path: str) -> Image.Image:
    if path.lower().endswith(".svg"):
        out = Path(tempfile.mkdtemp()) / "logo.png"
        subprocess.run(["rsvg-convert", "-w", "1200", "-o", str(out), path], check=True)
        path = str(out)
    return Image.open(path).convert("RGBA")


def coverage(im: Image.Image) -> Image.Image:
    """A grey image: 255 = logo, 0 = background."""
    a = im.getchannel("A")
    if a.getextrema()[0] < 200:                      # it has transparency: that's the shape
        return a
    rgb = im.convert("RGB")
    bg = Image.new("RGB", rgb.size, rgb.getpixel((0, 0)))
    d = ImageChops.difference(rgb, bg).convert("L")
    return d.point(lambda v: min(255, v * 2))


def placeholder() -> Image.Image:
    """Stand-in until the real logo file is given: slanted heavy letters over a flat disc."""
    W, H = 760, 400
    im = Image.new("L", (W, H), 0)
    d = ImageDraw.Draw(im)
    f = ImageFont.truetype(str(HERE / "fonts" / "Kanit-BlackItalic.ttf"), 300)
    d.text((W // 2, 150), "DVD", font=f, fill=255, anchor="mm")
    d.ellipse((60, 285, W - 60, 385), fill=255)
    f2 = ImageFont.truetype(str(HERE / "fonts" / "ArchivoBlack-Regular.ttf"), 62)
    d.text((W // 2, 336), "VIDEO", font=f2, fill=0, anchor="mm")
    return im


def main() -> None:
    args = sys.argv[1:]
    size = (76, 40)
    if "--size" in args:
        i = args.index("--size")
        size = tuple(int(v) for v in args[i + 1].split("x"))
        del args[i:i + 2]
    if not args:
        sys.exit(__doc__)
    cov = placeholder() if args[0] == "--placeholder" else coverage(load(args[0]))
    box = cov.point(lambda v: 255 if v > 24 else 0).getbbox()
    if not box:
        sys.exit("the picture looks empty")
    cov = cov.crop(box)
    s = min(size[0] / cov.width, size[1] / cov.height)
    w, h = max(1, round(cov.width * s)), max(1, round(cov.height * s))
    cov = cov.resize((w, h), Image.LANCZOS)
    w += w & 1                                       # whole bytes a row
    px = list(cov.getdata())
    nib = []
    for y in range(h):
        row = [px[y * cov.width + x] if x < cov.width else 0 for x in range(w)]
        nib += [min(15, (v + 8) // 17) for v in row]
    data = bytes((nib[i] << 4) | nib[i + 1] for i in range(0, len(nib), 2))
    lines = [f"#define DVD_W {w}", f"#define DVD_H {h}",
             f"static const u8 DVD_MASK[{len(data)}] = {{  /* {w} x {h}, 4-bit coverage, high nibble first */"]
    for i in range(0, len(data), 24):
        lines.append("    " + ", ".join(f"0x{b:02X}" for b in data[i:i + 24]) + ",")
    lines.append("};")
    block = BEGIN + "\n" + "\n".join(lines) + "\n" + END
    src = SRC.read_text()
    new = re.sub(re.escape(BEGIN) + r".*?" + re.escape(END), lambda _: block, src, flags=re.S)
    if new == src and BEGIN not in src:
        sys.exit(f"no {BEGIN} block in {SRC.name}")
    SRC.write_text(new)
    preview = HERE / "build" / "dvd_logo_preview.png"
    preview.parent.mkdir(exist_ok=True)
    Image.frombytes("L", (w, h), bytes(v * 17 for v in nib)).resize((w * 4, h * 4), Image.NEAREST).save(preview)
    print(f"logo {w}x{h}, {len(data)} bytes -> {SRC.name}; preview {preview}")


if __name__ == "__main__":
    main()
