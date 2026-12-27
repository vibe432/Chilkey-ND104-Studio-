#!/usr/bin/env python3
"""Neon-sign digits: each digit as single-stroke tube paths (like a sign-maker bends glass), as points relative to the
digit's centre (x right, y down, about +-12 x +-20). Strokes are separated by (127, 127); the jump between them is the
painted-out tube. Written into assets.h between the NEON markers.
    gen_neon.py"""
import math, re
from pathlib import Path
HERE = Path(__file__).resolve().parent

def arc(cx, cy, rx, ry, a0, a1, n):
    return [(cx + rx * math.cos(math.radians(a0 + (a1 - a0) * k / n)), cy + ry * math.sin(math.radians(a0 + (a1 - a0) * k / n))) for k in range(n + 1)]
def line(a, b, n=4):
    return [(a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n) for k in range(n + 1)]

def bez(p0, p1, p2, n=16):
    return [((1-t)**2*p0[0] + 2*(1-t)*t*p1[0] + t*t*p2[0], (1-t)**2*p0[1] + 2*(1-t)*t*p1[1] + t*t*p2[1]) for t in (k / n for k in range(n + 1))]

SIX = bez((9, -19), (-11, -14), (-10, 6), 18) + arc(0, 9, 10, 10, 180, 540, 40)[1:]
D = {
 0: [arc(0, 0, 10.5, 19.5, -90, 270, 64)],
 1: [line((-6, -13), (2, -19.5), 6) + line((2, -19.5), (2, 19.5), 12)[1:]],
 2: [arc(0, -9, 9.5, 10, 180, 360, 24) + arc(0, -9, 9.5, 10, 0, 50, 8)[1:] + line((6.1, -1.3), (-10.5, 19.5), 12)[1:] + line((-10.5, 19.5), (10.5, 19.5), 8)[1:]],
 3: [arc(0, -10, 8.5, 9.5, 200, 450, 36), arc(0, 9, 10, 10.5, 270, 500, 36)],
 4: [line((6, 19.5), (6, -19.5), 12) + line((6, -19.5), (-10.5, 8), 10)[1:] + line((-10.5, 8), (11, 8), 8)[1:]],
 5: [line((9.5, -19.5), (-7.5, -19.5), 8) + line((-7.5, -19.5), (-8.5, -2), 8)[1:] + arc(0, 8, 10.5, 11, -125, 145, 40)[1:]],
 6: [SIX],
 7: [line((-10.5, -19.5), (10.5, -19.5), 8) + line((10.5, -19.5), (-3, 19.5), 14)[1:]],
 8: [arc(0, -10, 8, 9.5, 90, 450, 44), arc(0, 9, 10, 10.5, -90, 270, 48)],
 9: [[(-x, -y) for x, y in SIX]],
}
HEART = [arc(-4, -3, 4, 4, 160, 360, 8) + arc(4, -3, 4, 4, 180, 380, 8) + line((8, -2), (0, 8), 4) + line((0, 8), (-8, -2), 4)]

CW, CH, SS = 30, 46, 6          # cell size; supersampling for smooth tubes

def neon_cells(part):
    """smooth anti-aliased tube images (0-9, ':' = the heart): part 'tube' the glass, 'core' its hot centre line,
    'block' the painted-out jumps between strokes"""
    from PIL import Image, ImageDraw
    out = []
    for g in list(range(10)) + ["heart"]:
        strokes = D[g] if g != "heart" else [[(x * 1.4, y * 1.4) for x, y in HEART[0]]]
        big = Image.new("L", (CW * SS, CH * SS), 0); dr = ImageDraw.Draw(big)
        P = lambda q: ((q[0] + CW / 2) * SS, (q[1] + CH / 2) * SS)
        width = {"tube": 4.0, "core": 1.5, "block": 2.8}[part]
        if part == "block":
            for a, b in zip(strokes, strokes[1:]):
                dr.line([P(a[-1]), P(b[0])], fill=255, width=round(width * SS))
        else:
            for st in strokes:
                pts = [P(q) for q in st]
                dr.line(pts, fill=255, width=round(width * SS), joint="curve")
                r = width * SS / 2
                for q in (pts[0], pts[-1]): dr.ellipse([q[0] - r, q[1] - r, q[0] + r, q[1] + r], fill=255)
        out.append(big.resize((CW, CH), Image.LANCZOS))
    return CW, CH, out

def flat(strokes):
    out = []
    for i, st in enumerate(strokes):
        if i: out += [127, 127]
        for x, y in st: out += [max(-120, min(120, round(x))), max(-120, min(120, round(y)))]
    return out

def section():
    lines = ["/* NEON BEGIN: single-stroke tube paths for the neon-sign clock (gen_neon.py) */"]
    offs, data = [], []
    for d in range(10):
        offs.append(len(data)); data += flat(D[d])
    offs.append(len(data)); data += flat(HEART)
    offs.append(len(data))
    lines.append(f"static const u16 NEON_OFF[{len(offs)}] = {{{', '.join(map(str, offs))}}};   /* 0-9, heart, end */")
    lines.append(f"static const signed char NEON_PTS[{len(data)}] = {{{', '.join(map(str, data))}}};")
    lines.append("/* NEON END */")
    return "\n".join(lines) + "\n"

if __name__ == "__main__":
    p = HERE / "assets.h"; s = p.read_text(); sec = section()
    s = re.sub(r"/\* NEON BEGIN.*?/\* NEON END \*/\n", lambda _: sec, s, flags=re.S) if "/* NEON BEGIN" in s else s.rstrip("\n") + "\n\n" + sec
    p.write_text(s); print("neon paths written")
