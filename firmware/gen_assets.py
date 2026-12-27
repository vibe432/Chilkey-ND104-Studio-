#!/usr/bin/env python3
"""Render the patch's built-in pictures and write them as C data (assets.h).

LVGL v8 CF_TRUE_COLOR_ALPHA with 16-bit colour: 3 bytes per pixel
(RGB565 little-endian + 8-bit alpha). Pictures are drawn 4x larger and scaled
down for anti-aliasing. Buttons: prev/play/pause/next, normal and highlighted.
Weather: the 10 forecast icons used by the screen's icon numbers.
"""
from pathlib import Path

from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent / "build" / "assets_uncompressed.h"   # then: python compress_assets.py -> assets.h
SS = 4  # supersampling

GREEN, TRACK, WHITE, INK = (30, 215, 96), (42, 42, 42), (255, 255, 255), (1, 1, 1)
SUN, CLOUD, CLOUD_D, CLOUD_T = (255, 200, 61), (213, 218, 225), (154, 163, 176), (138, 147, 160)
RAIN, BOLT = (79, 163, 255), (255, 210, 63)


def canvas(w, h):
    im = Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))
    return im, ImageDraw.Draw(im)


def done(im, w, h):
    return im.resize((w, h), Image.LANCZOS)


def button(kind: str, highlight: bool, size: int = 30) -> Image.Image:
    im, d = canvas(size, size)
    S = size * SS
    if highlight:
        circle, ink = GREEN, INK
    elif kind in ("play", "pause"):
        circle, ink = WHITE, INK
    else:
        circle, ink = TRACK, WHITE
    d.ellipse((0, 0, S - 1, S - 1), fill=circle + (255,))
    c = S / 2
    u = S / 30  # design units on a 30 px button
    def tri(x0, x1, h):  # triangle pointing from x0 towards x1, height h, centred
        d.polygon([(x0, c - h / 2), (x1, c), (x0, c + h / 2)], fill=ink + (255,))
    if kind == "play":
        tri(c - 4 * u, c + 6 * u, 13 * u)
    elif kind == "pause":
        d.rectangle((c - 5 * u, c - 6 * u, c - 2 * u, c + 6 * u), fill=ink + (255,))
        d.rectangle((c + 2 * u, c - 6 * u, c + 5 * u, c + 6 * u), fill=ink + (255,))
    elif kind == "next":
        tri(c - 5 * u, c + 4 * u, 12 * u)
        d.rectangle((c + 4 * u, c - 6 * u, c + 6 * u, c + 6 * u), fill=ink + (255,))
    elif kind == "prev":
        tri(c + 5 * u, c - 4 * u, 12 * u)
        d.rectangle((c - 6 * u, c - 6 * u, c - 4 * u, c + 6 * u), fill=ink + (255,))
    elif kind in ("shuffle", "shuffle_on"):
        col = (GREEN if kind == "shuffle_on" and not highlight else ink) + (255,)
        w = max(1, int(1.6 * u))
        d.line((c - 7 * u, c - 4 * u, c - 3 * u, c - 4 * u, c + 3 * u, c + 4 * u, c + 6 * u, c + 4 * u), fill=col, width=w, joint="curve")
        d.line((c - 7 * u, c + 4 * u, c - 3 * u, c + 4 * u, c + 3 * u, c - 4 * u, c + 6 * u, c - 4 * u), fill=col, width=w, joint="curve")
        for yy in (-4, 4):  # arrow heads
            d.polygon([(c + 8 * u, c + yy * u), (c + 5 * u, c + (yy - 3) * u), (c + 5 * u, c + (yy + 3) * u)], fill=col)
        if kind == "shuffle_on" and not highlight:
            d.ellipse((c - 1.2 * u, c + 8 * u, c + 1.2 * u, c + 10.4 * u), fill=col)   # "on" dot
    elif kind == "volume":
        col = ink + (255,)
        d.rectangle((c - 7 * u, c - 2.5 * u, c - 3.5 * u, c + 2.5 * u), fill=col)
        d.polygon([(c - 3.5 * u, c - 2.5 * u), (c + 1 * u, c - 6.5 * u), (c + 1 * u, c + 6.5 * u), (c - 3.5 * u, c + 2.5 * u)], fill=col)
        w = max(1, int(1.4 * u))
        d.arc((c - 1 * u, c - 4 * u, c + 6 * u, c + 4 * u), -55, 55, fill=col, width=w)
        d.arc((c - 2 * u, c - 7.5 * u, c + 9.5 * u, c + 7.5 * u), -55, 55, fill=col, width=w)
    elif kind in ("heart", "heart_on"):
        col = (GREEN if kind == "heart_on" and not highlight else ink) + (255,)
        r = 3.6 * u
        pts = [(c - 7.2 * u, c - 1.6 * u), (c, c + 7 * u), (c + 7.2 * u, c - 1.6 * u)]
        if kind == "heart_on" or highlight:
            d.ellipse((c - 7.2 * u, c - 6 * u, c, c + 1.2 * u), fill=col)
            d.ellipse((c, c - 6 * u, c + 7.2 * u, c + 1.2 * u), fill=col)
            d.polygon(pts, fill=col)
        else:
            w = max(1, int(1.5 * u))
            d.arc((c - 7.2 * u, c - 6 * u, c + 0.4 * u, c + 1.2 * u), 135, 360, fill=col, width=w)
            d.arc((c - 0.4 * u, c - 6 * u, c + 7.2 * u, c + 1.2 * u), 180, 405, fill=col, width=w)
            d.line((c - 6.3 * u, c + 0.4 * u, c, c + 7 * u, c + 6.3 * u, c + 0.4 * u), fill=col, width=w, joint="curve")
    elif kind == "dj":                       # Spotify DJ: the icon from art/dj_button.png (selected: white ring)
        src = Image.open(Path(__file__).resolve().parent / "art" / "dj_button.png").convert("RGBA")
        src = src.crop(src.getchannel("A").point(lambda a: 255 if a > 40 else 0).getbbox()).resize((S, S), Image.LANCZOS)
        im.paste(src, (0, 0))
        if highlight:
            w = max(2, int(1.4 * u))
            d.ellipse((w // 2, w // 2, S - 1 - w // 2, S - 1 - w // 2), outline=(255, 255, 255, 255), width=w)
    elif kind == "list":
        col = ink + (255,)
        for k in range(3):
            y = c - 5 * u + k * 5 * u
            d.rounded_rectangle((c - 7 * u, y - 1 * u, c + 7 * u, y + 1 * u), radius=1 * u, fill=col)
    return done(im, size, size)


def weather(icon: int, size: int = 18) -> Image.Image:
    """Same designs as the old shape-built icons, on a 26-unit grid."""
    im, d = canvas(size, size)
    u = size * SS / 26
    def circ(x, y, dia, col): d.ellipse((x * u, y * u, (x + dia) * u, (y + dia) * u), fill=col + (255,))
    def rrect(x, y, w, h, col, r): d.rounded_rectangle((x * u, y * u, (x + w) * u, (y + h) * u), radius=r * u, fill=col + (255,))
    if icon in (0, 6):
        circ(4, 4, 18, SUN)
    elif icon == 8:
        for yy, xx, ww in ((6, 1, 24), (12, 4, 18), (18, 1, 24)):
            rrect(xx, yy, ww, 3, CLOUD_D, 1.5)
    elif icon == 2:
        circ(11, 1, 14, SUN); circ(4, 7, 13, CLOUD); rrect(1, 13, 23, 10, CLOUD, 5)
    elif icon in (1, 3, 7):
        if icon == 1:
            circ(15, 2, 10, SUN)
        circ(5, 4, 15, CLOUD); rrect(1, 11, 24, 11, CLOUD, 5)
    else:  # 4 rain, 5 snow, 9 thunder
        cloud = CLOUD_T if icon == 9 else CLOUD_D
        circ(5, 1, 13, cloud); rrect(1, 7, 24, 10, cloud, 5)
        for k in range(3):
            x, y = 5 + k * 6, 19 + (k & 1)
            if icon == 5:
                circ(x, y, 4, WHITE)
            elif icon == 9:
                d.polygon([((x + 2) * u, y * u), (x * u, (y + 4) * u), ((x + 2) * u, (y + 4) * u),
                           (x * u, (y + 8) * u), ((x + 4) * u, (y + 3) * u), ((x + 2) * u, (y + 3) * u)],
                          fill=BOLT + (255,))
            else:
                rrect(x, y, 2.5, 6, RAIN, 1.2)
    return done(im, size, size)


DIGIT_W, COLON_W, DIGIT_H = 40, 18, 60
DIGIT_FONT = "/usr/share/fonts/noto/NotoSans-Medium.ttf"


def digit(ch: str) -> Image.Image:
    """Big white Pomodoro clock character, anti-aliased, transparent background."""
    from PIL import ImageFont
    w = COLON_W if ch == ":" else DIGIT_W
    im, d = canvas(w, DIGIT_H)
    f = ImageFont.truetype(DIGIT_FONT, 78 * SS)
    box = d.textbbox((0, 0), "0", font=f)                 # centre every digit on the 0's box
    x0 = (w * SS - (d.textbbox((0, 0), ch, font=f)[2] - d.textbbox((0, 0), ch, font=f)[0])) / 2 - d.textbbox((0, 0), ch, font=f)[0]
    y0 = (DIGIT_H * SS - (box[3] - box[1])) / 2 - box[1]
    d.text((x0, y0), ch, font=f, fill=WHITE + (255,))
    return done(im, w, DIGIT_H)


def checkbox(checked: bool, size: int = 14) -> Image.Image:
    im, d = canvas(size, size)
    S = size * SS
    if checked:
        d.rounded_rectangle((0, 0, S - 1, S - 1), radius=3 * SS, fill=GREEN + (255,))
        w = int(2.2 * SS)
        d.line((S * 0.22, S * 0.52, S * 0.43, S * 0.72, S * 0.78, S * 0.3), fill=INK + (255,), width=w, joint="curve")
    else:
        d.rounded_rectangle((SS, SS, S - 1 - SS, S - 1 - SS), radius=3 * SS, outline=(150, 150, 150, 255), width=int(1.6 * SS))
    return done(im, size, size)


def c_array(name: str, im: Image.Image) -> str:
    w, h = im.size
    data = bytearray()
    for r, g, b, a in im.convert("RGBA").get_flattened_data() if hasattr(im, "get_flattened_data") else im.convert("RGBA").getdata():
        v = (r >> 3) << 11 | (g >> 2) << 5 | (b >> 3)
        data += bytes((v & 0xFF, v >> 8, a))
    rows = ",\n".join("    " + ", ".join(f"0x{x:02x}" for x in data[i:i + 24]) for i in range(0, len(data), 24))
    return (f"static const u8 {name}_px[{len(data)}] = {{\n{rows}\n}};\n"
            f"static const u32 {name}[3] = {{5u | ({w}u << 10) | ({h}u << 21), {len(data)}u, (u32){name}_px}};\n")


def main():
    parts = ["/* generated by gen_assets.py: do not edit */\n"]
    names = []
    for kind in ("prev", "play", "pause", "next", "shuffle", "shuffle_on", "volume"):
        for hl in (False, True):
            n = f"btn_{kind}{'_hl' if hl else ''}"
            parts.append(c_array(n, button(kind, hl)))
            names.append(n)
    for kind in ("heart", "heart_on", "list", "dj"):
        for hl in (False, True):
            n = f"btn_{kind}{'_hl' if hl else ''}"
            parts.append(c_array(n, button(kind, hl, 22)))
    for i in range(10):
        parts.append(c_array(f"wx_{i}", weather(i)))
    parts.append("static const u32 *const wx_icons[10] = {" + ", ".join(f"wx_{i}" for i in range(10)) + "};\n")
    parts.append(c_array("chk_off", checkbox(False)))
    parts.append(c_array("chk_on", checkbox(True)))
    for i in range(10):
        parts.append(c_array(f"dg_{i}", digit(str(i))))
    parts.append(c_array("dg_colon", digit(":")))
    parts.append("static const u32 *const big_digits[10] = {" + ", ".join(f"dg_{i}" for i in range(10)) + "};\n")
    OUT.write_text("\n".join(parts))
    sheet = Image.new("RGBA", (len(names) * 34, 34 + 22), (18, 18, 18, 255))
    for i, n in enumerate(names):
        kind, hl = (n[4:-3] if n.endswith("_hl") else n[4:]), n.endswith("_hl")
        sheet.paste(button(kind, hl), (2 + i * 34, 2), button(kind, hl))
    for i in range(10):
        sheet.paste(weather(i), (2 + i * 22, 36), weather(i))
    big = Image.new("RGBA", (5 * DIGIT_W, DIGIT_H), (18, 18, 18, 255))
    x = 0
    for ch in "25:00":
        im = digit(ch); big.paste(im, (x, 0), im); x += im.width
    big.save(OUT.with_name("assets_digits.png"))
    cb = Image.new("RGBA", (40, 20), (18, 18, 18, 255))
    for i, c in enumerate((False, True)):
        im = checkbox(c); cb.paste(im, (3 + i * 20, 3), im)
    cb.resize((160, 80), Image.NEAREST).save(OUT.with_name("assets_checkbox.png"))
    sheet.save(OUT.with_name("assets_preview.png"))
    print(f"wrote {OUT} ({OUT.stat().st_size // 1024} KB source)")


if __name__ == "__main__":
    main()
