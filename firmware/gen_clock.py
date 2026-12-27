#!/usr/bin/env python3
"""Clock styles: digit shapes for the clock page's styles, written into assets.h between the CLOCK markers.

Each font is the digits 0-9 and ':' drawn once (Pillow), cut to one cell size, kept as 4-bit coverage
(2 pixels a byte, high nibble first) and run-length packed with compress_assets.rle. The screen draws the
style itself (tubes, cards, glow) from these shapes. A font goes into the firmware only when a style that
uses it is built in (NW_CLK_MASK), so unused styles cost no space.

    gen_clock.py            rewrite the CLOCK section of assets.h
Fonts: Fira Sans (SIL OFL 1.1); see NOTICE.md.
"""
import re
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from compress_assets import rle  # noqa: E402

FONT_DIR = Path("/usr/share/fonts/TTF")
GLYPHS = "0123456789:"
# Styles (bit n of NW_CLK_MASK): 0 Classic, 1 Nixie, 2 Flip, 3 Retro LCD, 4 Pixel, 5 Candy, 6 (removed), 7 Doodle,
# 8 Binary, 9 (removed), 10 (removed), 11 Dot matrix, 12 60s, 13 70s, 14 80s, 15 90s,
# 16 Psychedelic melt, 17 Kaleidoscope, 18 Op-art, 19 3D blocks, 20 Lava lamp, 21 Seasons, 22 Space, 23 Angel numbers.
# id, how it's drawn, styles that use it
FONTS = [
    (0, ("font", "FiraSans-Light.ttf", 58), (1,)),            # Nixie tubes
    (1, ("font", "fonts/BebasNeue-Regular.ttf", 58), (2,)),             # Flip clock
    (2, ("lcd",), (6,)),   # (the old Retro LCD segments: the face now draws its own; kept so the font numbers stay put)                                      # Retro LCD: seven segments (index 8 = all lit, the ghost)
    (3, ("pixel",), (4,)),                                    # Pixel: 5x7 blocks
    (4, ("font", "FiraSans-Heavy.ttf", 54), (5,)),            # Candy: the fill
    (5, ("ring", "FiraSans-Heavy.ttf", 54, 3), (5,)),         # Candy: its outline
    (6, ("ring", "FantasqueSansMNerdFont-Bold.ttf", 58, 2), (6,)),   # (Neon, removed: kept so the font numbers stay put)
    (7, ("font", "fonts/PermanentMarker-Regular.ttf", 50), (7,)),    # Doodle: a felt marker (Permanent Marker, Apache 2.0)
    # am / pm in each style, small (glyphs a p m)
    (8, ("font", "FiraSans-Light.ttf", 24, 0, "apm"), (1,)),
    (9, ("font", "fonts/BebasNeue-Regular.ttf", 24, 0, "apm"), (2,)),
    (10, ("font", "FiraSans-Medium.ttf", 20, 0, "apm"), (3,)),
    (11, ("pixel3",), (4,)),
    (12, ("font", "FiraSans-Heavy.ttf", 22, 0, "apm"), (5,)),
    (13, ("ring", "FiraSans-Heavy.ttf", 22, 2, "apm"), (5,)),
    (14, ("ring", "FantasqueSansMNerdFont-Bold.ttf", 24, 1, "apm"), (6,)),   # (Neon, removed)
    (15, ("font", "fonts/PermanentMarker-Regular.ttf", 22, 0, "apm"), (7,)),
    (16, ("font", "../noto/NotoSerif-Bold.ttf", 26, 0, "IVXL"), (10,)),     # (Roman, removed)
    (17, ("font", "fonts/Shrikhand-Regular.ttf", 46), (12,)),        # 60s: groovy poster swash
    (18, ("font", "fonts/BagelFatOne-Regular.ttf", 46), (13,)),      # 70s sunset: fat and round (Bagel Fat One, SIL OFL)
    (19, ("font", "fonts/Kanit-BlackItalic.ttf", 48), (14,)),        # 80s synthwave: heavy italic for the chrome (Kanit, SIL OFL)
    (20, ("font", "fonts/Bangers-Regular.ttf", 54), (15,)),          # 90s: loud cartoon
    (21, ("font", "fonts/Shrikhand-Regular.ttf", 20, 0, "apm"), (12,)),
    (22, ("font", "fonts/Kanit-BlackItalic.ttf", 20, 0, "apm"), (14,)),
    (23, ("font", "fonts/Bangers-Regular.ttf", 24, 0, "apm"), (15,)),
    (24, ("neon", "tube"), (25,)),                                  # Neon sign: the glass tubes (':' = the heart)
    (25, ("neon", "core"), (25,)),                                  #   their hot centre lines
    (26, ("neon", "block"), (25,)),                                 #   the painted-out jumps
    # Round 2 (Dec 13 2026): every face its own font (SIL OFL / Apache 2.0, fonts/LICENSE-*), each with a matching am / pm
    (27, ("font", "fonts/BowlbyOne-Regular.ttf", 42), (16,)),   # Psychedelic melt: dripping paint
    (28, ("font", "fonts/BowlbyOne-Regular.ttf", 20, 0, "apm"), (16,)),   #   its am / pm
    (29, ("font", "fonts/ArchivoBlack-Regular.ttf", 50), (17,)),   # Kaleidoscope
    (30, ("font", "fonts/ArchivoBlack-Regular.ttf", 22, 0, "apm"), (17,)),   #   its am / pm
    (31, ("font", "fonts/Righteous-Regular.ttf", 50), (18,)),   # Op-art: round geometric digits
    (32, ("font", "fonts/Righteous-Regular.ttf", 20, 0, "apm"), (18,)),   #   its am / pm
    (33, ("font", "fonts/Bungee-Regular.ttf", 42), (19,)),   # 3D blocks
    (34, ("font", "fonts/Bungee-Regular.ttf", 16, 0, "apm"), (19,)),   #   its am / pm
    (35, ("font", "fonts/Sniglet-ExtraBold.ttf", 30), (20,)),   # Lava lamp wax
    (36, ("font", "fonts/Sniglet-ExtraBold.ttf", 19, 0, "apm"), (20,)),   #   its am / pm
    (37, ("font", "fonts/LilitaOne-Regular.ttf", 48), (21,)),   # Seasons
    (38, ("font", "fonts/LilitaOne-Regular.ttf", 19, 0, "apm"), (21,)),   #   its am / pm
    (39, ("font", "fonts/Michroma-Regular.ttf", 34), (22,)),   # Space
    (40, ("font", "fonts/Michroma-Regular.ttf", 16, 0, "apm"), (22,)),   #   its am / pm
    (41, ("font", "fonts/CinzelDecorative-Black.ttf", 42), (23,)),   # Angel numbers
    (42, ("font", "fonts/CinzelDecorative-Black.ttf", 16, 0, "apm"), (23,)),   #   its am / pm
    (43, ("font", "fonts/TitanOne-Regular.ttf", 46), (24,)),   # Balloons
    (44, ("font", "fonts/TitanOne-Regular.ttf", 18, 0, "apm"), (24,)),   #   its am / pm
    (45, ("font", "fonts/AbrilFatface-Regular.ttf", 50), (26,)),   # Stained glass
    (46, ("font", "fonts/AbrilFatface-Regular.ttf", 26, 0, "apm"), (26,)),   #   its am / pm
    (47, ("font", "fonts/MochiyPopOne-Regular.ttf", 40), (27,)),   # Kawaii gamer
    (48, ("font", "fonts/MochiyPopOne-Regular.ttf", 16, 0, "apm"), (27,)),   #   its am / pm
    (49, ("font", "fonts/Lobster-Regular.ttf", 52), (28,)),   # Cat clock: 50s diner script
    (50, ("font", "fonts/Lobster-Regular.ttf", 20, 0, "apm"), (28,)),   #   its am / pm
    (51, ("font", "fonts/Rajdhani-Bold.ttf", 56), (29,)),   # Circuit board: silkscreen
    (52, ("font", "fonts/Rajdhani-Bold.ttf", 24, 0, "apm"), (29,)),   #   its am / pm
    (53, ("font", "fonts/LuckiestGuy-Regular.ttf", 48), (9,)),   # UFO abduction
    (54, ("font", "fonts/LuckiestGuy-Regular.ttf", 19, 0, "apm"), (9,)),   #   its am / pm
    (55, ("font", "fonts/BagelFatOne-Regular.ttf", 22, 0, "apm"), (13,)),   # 70s sunset's am / pm, in its own font
    (56, ("font", "fonts/Monoton-Regular.ttf", 24, 0, "apm"), (25,)),       # Neon sign's am / pm: multi-line letters, like tubes
    (57, ("font", "fonts/Yellowtail-Regular.ttf", 26, 0, "apm"), (30,)),    # Sky writer's am / pm: a smoky script
]


def cells_for(kind):
    glyphs = kind[4] if len(kind) > 4 else GLYPHS
    base = HERE if len(kind) > 1 and str(kind[1]).startswith("fonts/") else FONT_DIR   # the era display fonts (SIL OFL) live in fonts/
    if kind[0] == "font": return cells(base / kind[1], kind[2], glyphs=glyphs)
    if kind[0] == "ring": return cells(base / kind[1], kind[2], ring=kind[3], glyphs=glyphs)
    if kind[0] == "lcd": return lcd_cells()
    if kind[0] == "neon":
        import gen_neon
        return gen_neon.neon_cells(kind[1])
    if kind[0] == "pixel3": return pixel_cells(3, "apm")
    return pixel_cells()


SEG = {"0": "abcdef", "1": "bc", "2": "abged", "3": "abgcd", "4": "fgbc", "5": "afgcd", "6": "afgedc", "7": "abc",
       "8": "abcdefg", "9": "abcdfg"}


def lcd_cells():
    w, h, t, sl = 34, 56, 6, 3            # a slanted seven-segment digit
    out = []
    for g in GLYPHS:
        S4 = 4                                # drawn 4x as big, then shrunk: smooth slanted edges
        im = Image.new("L", ((w + 8) * S4, (h + 2) * S4), 0)
        d = ImageDraw.Draw(im)
        if g == ":":
            d.rectangle((18 * S4, 14 * S4, 25 * S4 - 1, 21 * S4 - 1), fill=255); d.rectangle((16 * S4, 36 * S4, 23 * S4 - 1, 43 * S4 - 1), fill=255)
        else:
            x, y, W, H = 2, 1, w - 4, h - 1
            P = {"a": [(x + t + sl * 2, y), (x + W + sl * 2, y), (x + W - t + sl * 2, y + t), (x + t * 2 + sl * 2, y + t)],
                 "g": [(x + t + sl, y + H / 2 - t / 2), (x + W - t + sl, y + H / 2 - t / 2), (x + W + sl, y + H / 2),
                       (x + W - t + sl, y + H / 2 + t / 2), (x + t + sl, y + H / 2 + t / 2), (x + sl, y + H / 2)],
                 "d": [(x + t, y + H - t), (x + W - t * 2, y + H - t), (x + W - t, y + H), (x, y + H)],
                 "f": [(x + sl * 2, y + 1), (x + t + sl * 2, y + t), (x + t + sl, y + H / 2 - t / 2), (x + sl, y + H / 2 - 1)],
                 "b": [(x + W + sl * 2, y + 1), (x + W + sl, y + H / 2 - 1), (x + W - t + sl, y + H / 2 - t / 2), (x + W - t + sl * 2, y + t)],
                 "e": [(x + sl, y + H / 2 + 1), (x + t + sl, y + H / 2 + t / 2), (x + t, y + H - t), (x, y + H - 1)],
                 "c": [(x + W + sl, y + H / 2 + 1), (x + W, y + H - 1), (x + W - t, y + H - t), (x + W - t + sl, y + H / 2 + t / 2)]}
            for seg in SEG[g]: d.polygon([(px * S4, py * S4) for px, py in P[seg]], fill=255)
        out.append(im.resize((w + 8, h + 2), Image.BOX))
    return w + 8, h + 2, out


PIX = {"0": ["01110", "10001", "10001", "10001", "10001", "10001", "01110"], "1": ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
       "2": ["01110", "10001", "00001", "00110", "01000", "10000", "11111"], "3": ["11110", "00001", "00001", "01110", "00001", "00001", "11110"],
       "4": ["00010", "00110", "01010", "10010", "11111", "00010", "00010"], "5": ["11111", "10000", "11110", "00001", "00001", "10001", "01110"],
       "6": ["00110", "01000", "10000", "11110", "10001", "10001", "01110"], "7": ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
       "8": ["01110", "10001", "10001", "01110", "10001", "10001", "01110"], "9": ["01110", "10001", "10001", "01111", "00001", "00010", "01100"],
       ":": ["00000", "01100", "01100", "00000", "01100", "01100", "00000"],
       "a": ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
       "p": ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
       "m": ["10001", "11011", "10101", "10101", "10001", "10001", "10001"]}


def pixel_cells(s=7, glyphs=GLYPHS):
    out = []
    for g in glyphs:
        im = Image.new("L", (5 * s, 7 * s), 0)
        d = ImageDraw.Draw(im)
        for r, row in enumerate(PIX[g]):
            for c, v in enumerate(row):
                if v == "1": d.rectangle((c * s, r * s, c * s + s - 1, r * s + s - 1), fill=255)
        out.append(im)
    return 5 * s, 7 * s, out


def cells(path: Path, size: int, ring: int = 0, glyphs: str = GLYPHS):
    f = ImageFont.truetype(str(path), size)
    boxes = {g: f.getbbox(g) for g in glyphs}
    top = min(b[1] for g, b in boxes.items() if g != ":")
    bottom = max(b[3] for g, b in boxes.items() if g != ":")
    w = max(b[2] - b[0] for b in boxes.values()) + 2 + 2 * ring
    h = bottom - top + 2 + 2 * ring
    out = []
    for g in glyphs:
        im = Image.new("L", (w, h), 0)
        l, _, r, _ = boxes[g]
        at = ((w - (r - l)) / 2 - l, 1 + ring - top)
        if ring:                                           # an outline: the glyph grown by `ring`, minus the glyph
            grown = Image.new("L", (w, h), 0)
            ImageDraw.Draw(grown).text(at, g, font=f, fill=255, stroke_width=ring, stroke_fill=255)
            inner = Image.new("L", (w, h), 0)
            ImageDraw.Draw(inner).text(at, g, font=f, fill=255)
            from PIL import ImageChops
            im = ImageChops.subtract(grown, inner)
        else:
            ImageDraw.Draw(im).text(at, g, font=f, fill=255)
        out.append(im)
    return w, h, out


def pack4(im: Image.Image) -> bytes:
    px = list(im.getdata()) if not hasattr(im, "get_flattened_data") else list(im.get_flattened_data())
    if len(px) % 2: px.append(0)
    q = [0 if (v >> 4) <= 1 else 15 if (v >> 4) >= 14 else v >> 4 for v in px]   # the faintest edge pixels empty, the almost-solid ones solid (packs smaller)
    return bytes(q[i] << 4 | q[i + 1] for i in range(0, len(px), 2))


def nib_pack(nib: list) -> bytes:
    """Coverage nibbles, run-length: 00LLLLLL = L+1 empty pixels, 01LLLLLL = L+1 full pixels, 1LLLLLLL = L+1 nibbles
    follow (2 a byte, high first, padded). ck_glyph decodes it; a font uses it when smaller than rle (CLK_NIB_MASK)."""
    out, i, n = bytearray(), 0, len(nib)
    while i < n:
        v = nib[i]
        if v in (0, 15):
            r = 1
            while i + r < n and r < 64 and nib[i + r] == v: r += 1
            if r >= 2:
                out.append((0x40 if v else 0) | (r - 1)); i += r; continue
        lit = 1
        while i + lit < n and lit < 128:
            v2 = nib[i + lit]
            if v2 in (0, 15) and i + lit + 1 < n and nib[i + lit + 1] == v2: break
            lit += 1
        L = nib[i:i + lit] + ([0] if lit % 2 else [])
        out.append(0x80 | (lit - 1)); out += bytes(L[k] << 4 | L[k + 1] for k in range(0, len(L), 2))
        i += lit
    return bytes(out)


def nib_unpack(z: bytes, n: int) -> list:
    out, i = [], 0
    while len(out) < n:
        c = z[i]; i += 1
        if c < 0x80: out += [15 if c & 0x40 else 0] * ((c & 0x3F) + 1)
        else:
            L = (c & 0x7F) + 1
            for j in range(L): out.append(z[i + j // 2] >> 4 if j % 2 == 0 else z[i + j // 2] & 15)
            i += (L + 1) // 2
    return out[:n]


def up_pack(nib: list, w: int) -> bytes:
    """Coverage nibbles: 00LLLLLL = L+1 empty, 01LLLLLL = L+1 full, 10LLLLLL = L+1 the same as the row above,
    11LLLLLL = L+1 nibbles follow (2 a byte, high first, padded). Shortest encoding (dynamic programming).
    A font uses it when smallest (CLK_UP_MASK); ck_glyph decodes it."""
    n = len(nib); INF = 1 << 30
    cost = [INF] * (n + 1); how = [None] * (n + 1); cost[n] = 0
    for i in range(n - 1, -1, -1):
        best, bh = INF, None
        for kind in (0, 1, 2):
            L = 0
            while L < 64 and i + L < n:
                v = nib[i + L]
                if not ((v == 0) if kind == 0 else (v == 15) if kind == 1 else (i + L >= w and nib[i + L - w] == v)): break
                L += 1
                if 1 + cost[i + L] < best: best, bh = 1 + cost[i + L], (kind, L)
        for L in range(1, min(64, n - i) + 1):
            c = 1 + (L + 1) // 2 + cost[i + L]
            if c < best: best, bh = c, (3, L)
        cost[i], how[i] = best, bh
    out, i = bytearray(), 0
    while i < n:
        kind, L = how[i]; out.append(kind << 6 | (L - 1))
        if kind == 3:
            q = nib[i:i + L] + ([0] if L % 2 else [])
            out += bytes(q[k] << 4 | q[k + 1] for k in range(0, len(q), 2))
        i += L
    return bytes(out)


def up_unpack(z: bytes, n: int, w: int) -> list:
    out, i = [], 0
    while len(out) < n:
        c = z[i]; i += 1; k, L = c >> 6, (c & 63) + 1
        if k == 0: out += [0] * L
        elif k == 1: out += [15] * L
        elif k == 2:
            for _ in range(L): out.append(out[len(out) - w])
        else:
            for j in range(L): out.append(z[i + j // 2] >> 4 if j % 2 == 0 else z[i + j // 2] & 15)
            i += (L + 1) // 2
    return out[:n]


def section() -> str:
    lines = ["/* CLOCK BEGIN: digit shapes for the clock styles (gen_clock.py; Fira Sans and Fantasque Sans Mono, SIL OFL 1.1) */"]
    ws, hs, nib_mask, up_mask = [], [], 0, 0
    for fid, kind, styles in FONTS:
        w, h, ims = cells_for(kind)
        name = " ".join(map(str, kind))
        ws.append(w); hs.append(h)
        need = " | ".join(f"(1u << {s})" for s in styles)
        packed = [pack4(im) for im in ims]
        old = [rle([bytes([b]) for b in p4]) for p4 in packed]
        nibs = [[x for b in p4 for x in (b >> 4, b & 15)] for p4 in packed]
        new = [nib_pack(nb) for nb in nibs]
        assert all(nib_unpack(z, len(nb)) == nb for z, nb in zip(new, nibs)), fid
        up = [up_pack(nb, w) for nb in nibs]
        assert all(up_unpack(z, len(nb), w) == nb for z, nb in zip(up, nibs)), fid
        sizes = [sum(map(len, old)), sum(map(len, new)), sum(map(len, up))]
        pick = sizes.index(min(sizes))
        if pick == 1: nib_mask |= 1 << fid
        if pick == 2: up_mask |= 1 << fid
        blobs, offs, at = [], [], 0
        for z in (old, new, up)[pick]:
            offs.append(at); at += len(z); blobs.append(z)
        data = b"".join(blobs)
        lines.append(f"#if NW_CLK_MASK & ({need})")
        lines.append(f"#define CLK_F{fid} 1")
        lines.append(f"static const u16 CLK_F{fid}_OFF[{len(offs)}] = {{{', '.join(map(str, offs))}}};")
        if fid == 16:                                     # Roman: the ink width of each glyph
            adv = [(im.getbbox() or (0, 0, w, 0))[2] - (im.getbbox() or (0, 0, 0, 0))[0] for im in ims]
            lines.append(f"static const u8 CLK_F16_ADV[{len(adv)}] = {{{', '.join(map(str, adv))}}};")
        nums = [str(b) for b in data]
        wrapped = ",\n".join(",".join(nums[i:i + 28]) for i in range(0, len(nums), 28))
        lines.append(f"static const u8 CLK_F{fid}_Z[{len(data)}] = {{\n{wrapped}}};   /* {name}, {w}x{h} cells */")
        lines.append("#endif")
    lines.append(f"static const u8 CLK_FW[{len(ws)}] = {{{', '.join(map(str, ws))}}};")
    lines.append(f"static const u8 CLK_FH[{len(hs)}] = {{{', '.join(map(str, hs))}}};")
    lines.append(f"#define CLK_NIB_MASK 0x{nib_mask:x}ull   /* fonts packed with nib_pack */")
    lines.append(f"#define CLK_UP_MASK 0x{up_mask:x}ull    /* fonts packed with up_pack (the rest with rle) */")
    nf = max(fid for fid, _, _ in FONTS) + 1
    lines.append(f"#define CLK_NFONTS {nf}")
    for kind, suf in (("u8", "Z"), ("u16", "OFF")):     # each font's data, by id (0 = not built in)
        lines.append(f"static const {kind} *const CLK_F{suf}[{nf}] = {{")
        for fid in range(nf):
            lines.append(f"#ifdef CLK_F{fid}\n    CLK_F{fid}_{suf},\n#else\n    0,\n#endif")
        lines.append("};")
    lines.append(f"#define CLK_MAXW {max(ws)}")
    lines.append(f"#define CLK_MAXH {max(hs)}")
    lines.append("/* CLOCK END */")
    return "\n".join(lines) + "\n"


def main():
    p = HERE / "assets.h"
    s = p.read_text()
    new = section()
    if "/* CLOCK BEGIN" in s:
        s = re.sub(r"/\* CLOCK BEGIN.*?/\* CLOCK END \*/\n", lambda _: new, s, flags=re.S)
    else:
        s = s.rstrip("\n") + "\n\n" + new
    p.write_text(s)
    for fid, kind, _ in FONTS:
        m = re.search(rf"CLK_F{fid}_Z\[(\d+)\]", s)
        print(f"font {fid} {kind}: {m.group(1)} bytes")


if __name__ == "__main__":
    main()
