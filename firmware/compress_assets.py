"""Turn assets.h (raw RGB565+alpha pictures) into compressed pictures the patch unpacks on first use.
Run after gen_assets.py; reads the raw arrays and writes assets.h again (keeps a copy in build/)."""
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent

def rle(units: list) -> bytes:
    """Byte t < 0x80: t+1 copies of the next unit; t >= 0x80: t-0x7F literal units follow."""
    out, i, n = bytearray(), 0, len(units)
    while i < n:
        r = 1
        while i + r < n and r < 128 and units[i + r] == units[i]:
            r += 1
        if r >= 2:
            out += bytes([r - 1]) + units[i]; i += r; continue
        lit = 1
        while i + lit < n and lit < 128 and not (i + lit + 1 < n and units[i + lit] == units[i + lit + 1]):
            lit += 1
        out += bytes([0x7F + lit]) + b"".join(units[i:i + lit]); i += lit
    return bytes(out)

def unrle(z: bytes, count: int, unit: int, pos=0):
    out = []
    while len(out) < count:
        t = z[pos]; pos += 1
        if t < 0x80: out += [z[pos:pos + unit]] * (t + 1); pos += unit
        else:
            for _ in range(t - 0x7F): out.append(z[pos:pos + unit]); pos += unit
    return out, pos

def pack(raw: bytes) -> bytes:
    """Two planes: colours (2 bytes a pixel; colour under fully transparent pixels doesn't matter) then alpha."""
    n = len(raw) // 3
    alpha = [raw[i * 3 + 2:i * 3 + 3] for i in range(n)]
    colour, last = [], b"\x00\x00"
    for i in range(n):
        c = raw[i * 3:i * 3 + 2]
        if alpha[i] == b"\x00": c = last          # invisible: repeat the neighbour so runs stay long
        colour.append(c); last = c
    return rle(colour) + rle(alpha)

def unpack(z: bytes, size: int) -> bytes:
    n = size // 3
    colour, pos = unrle(z, n, 2)
    alpha, _ = unrle(z, n, 1, pos)
    return b"".join(colour[i] + alpha[i] for i in range(n))

def nib_pack(nib: list) -> bytes:
    """Coverage nibbles, run-length: 00LLLLLL = L+1 empty, 01LLLLLL = L+1 full, 1LLLLLLL = L+1 nibbles follow (high first)."""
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

def white_nibbles(raw: bytes):
    """A picture that's only white with soft edges: its coverage as 16 levels, nibble-run packed (else None)."""
    n = len(raw) // 3
    if any(raw[i * 3 + 2] and raw[i * 3:i * 3 + 2] != b"\xff\xff" for i in range(n)): return None
    return nib_pack([(raw[i * 3 + 2] + 8) // 17 for i in range(n)])

def main(src=HERE / "build" / "assets_uncompressed.h", dst=HERE / "assets.h"):
    text = Path(src).read_text()
    pics = []
    for m in re.finditer(r"static const u8 (\w+)_px\[(\d+)\] = \{([^}]*)\};\nstatic const u32 \1\[3\] = \{([^,]*),", text):
        name, size, body, hdr = m.group(1), int(m.group(2)), m.group(3), m.group(4)
        raw = bytes(int(x, 16) for x in re.findall(r"0x[0-9a-f]{2}", body))
        assert len(raw) == size
        if name.startswith("dg_") and white_nibbles(raw) is not None:   # Pomodoro digits: white, 16 shades of edge
            pics.append((name, hdr.strip(), size, white_nibbles(raw))); continue
        z = pack(raw)
        back = unpack(z, size)
        assert all(back[i * 3 + 2] == raw[i * 3 + 2] and (raw[i * 3 + 2] == 0 or back[i * 3:i * 3 + 2] == raw[i * 3:i * 3 + 2]) for i in range(size // 3)), name
        pics.append((name, hdr.strip(), size, z))
    # Spotify buttons (not DJ): a circle with an icon. Stored as the icon's ink share (16 levels, nibble runs) plus one
    # shared circle per size; the screen paints circle colour -> ink colour by that share. Highlighted = the same icon
    # in a green circle with dark ink (shuffle_on_hl is shuffle_hl; both heart highlights are the filled heart).
    TRACK, WHITE, INK, GREEN = (42, 42, 42), (255, 255, 255), (1, 1, 1), (30, 215, 96)
    c565 = lambda c: (c[0] >> 3) << 11 | (c[1] >> 2) << 5 | (c[2] >> 3)
    g6 = lambda c: c[1] >> 2
    KIND = {"prev": (TRACK, WHITE), "next": (TRACK, WHITE), "volume": (TRACK, WHITE), "list": (TRACK, WHITE), "shuffle": (TRACK, WHITE),
            "shuffle_on": (TRACK, GREEN), "play": (WHITE, INK), "pause": (WHITE, INK), "heart": (TRACK, WHITE), "heart_on": (TRACK, GREEN)}
    HL_BASE = {"shuffle_on": "shuffle", "heart": "heart_on"}
    raws = {}
    for m in re.finditer(r"static const u8 (\w+)_px\[(\d+)\] = \{([^}]*)\};", text):
        raws[m.group(1)] = bytes(int(x, 16) for x in re.findall(r"0x[0-9a-f]{2}", m.group(3)))
    BTN, discs = {}, {}
    for k, (cc, ci) in KIND.items():
        raw = raws["btn_" + k]; n = len(raw) // 3
        alpha = bytes(raw[i * 3 + 2] for i in range(n))
        assert discs.setdefault(n, alpha) == alpha, k            # every button's outline is the plain circle
        share = [max(0, min(15, round((((raw[i * 3] | raw[i * 3 + 1] << 8) >> 5 & 63) - g6(cc)) * 15 / (g6(ci) - g6(cc))))) for i in range(n)]
        BTN["btn_" + k] = (nib_pack(share), n, c565(cc), c565(ci))
    for k in KIND:
        z, n, _, _ = BTN["btn_" + HL_BASE.get(k, k)]
        BTN[f"btn_{k}_hl"] = (z, n, c565(GREEN), c565(INK))
    DISC = {n: nib_pack([(v + 8) // 17 for v in a]) for n, a in discs.items()}
    ids = {n: i for i, (n, *_) in enumerate(pics)}
    out = ["/* generated by compress_assets.py from gen_assets.py's pictures: do not edit */",
           "/* compressed (run-length colour plane, then alpha plane); asset(id) unpacks one into graphics memory on first use */\n"]
    first = {}                                            # identical pictures are stored once
    for name, hdr, size, z in pics:
        if name not in BTN: first.setdefault((hdr, z), name)
    SAME = {name: first[(hdr, z)] for name, hdr, size, z in pics if name not in BTN and first[(hdr, z)] != name}
    for name, hdr, size, z in pics:
        if name in BTN or name in SAME: continue
        rows = ",\n".join("    " + ", ".join(f"0x{b:02x}" for b in z[i:i + 24]) for i in range(0, len(z), 24))
        out.append(f"static const u8 Z_{name}[{len(z)}] = {{\n{rows}\n}};")
    out.append("enum {" + ", ".join(f"A_{n}" for n, *_ in pics) + ", A_COUNT};")
    # each picture group only when its feature is built in (AZ_* in nowplaying_patch.c): an unreferenced picture is
    # dropped by the linker, so a build without Now Playing / Pomodoro / Notes / Forecast doesn't carry their pictures
    grp = lambda n: 'AZ_NP' if n.startswith('btn_') else 'AZ_PM' if n.startswith('dg_') else 'AZ_NT' if n.startswith('chk_') else 'AZ_WX' if n.startswith('wx_') else ''
    for n, z in DISC.items():
        out.append(f"static const u8 Z_disc{n}[{len(z)}] = {{" + ", ".join(f"0x{b:02x}" for b in z) + "};")
    for name in BTN:
        if name.endswith("_hl"): continue
        z = BTN[name][0]
        out.append(f"static const u8 Z_{name}[{len(z)}] = {{" + ", ".join(f"0x{b:02x}" for b in z) + "};")
    base = lambda n: n[:-3] if n.endswith("_hl") and n[4:-3] not in HL_BASE else ("btn_" + HL_BASE[n[4:-3]] if n.endswith("_hl") else n)
    zref = lambda n: "RC_MARK" if n in BTN else f"Z_{SAME.get(n, n)}"
    out.append("#define RC_MARK ((const u8 *)1)   /* made on the screen (ASSET_RC, BTN_*) */")
    out.append("static const u8 *const ASSET_Z[A_COUNT] = {" + ", ".join(f"{grp(n)}({zref(n)})" if grp(n) else zref(n) for n, *_ in pics) + "};")
    out.append("/* 0x80000000: white, coverage in nibble runs; 0x40000000: a Spotify button (BTN_*) */")
    out.append("static const u32 ASSET_RC[A_COUNT] = {" + ", ".join(
        "0x40000000u" if n in BTN else "0x80000000u" if n.startswith("dg_") else "0" for n, *_ in pics) + "};")
    out.append("/* buttons: icon ink share, circle coverage (16 levels each, nibble runs), circle colour | ink colour << 16 (RGB565) */")
    out.append("static const u8 *const BTN_T[A_COUNT] = {" + ", ".join(f"AZ_NP(Z_{base(n)})" if n in BTN else "0" for n, *_ in pics) + "};")
    out.append("static const u8 *const BTN_D[A_COUNT] = {" + ", ".join(f"AZ_NP(Z_disc{BTN[n][1]})" if n in BTN else "0" for n, *_ in pics) + "};")
    out.append("static const u32 BTN_C[A_COUNT] = {" + ", ".join(f"0x{BTN[n][2] | BTN[n][3] << 16:08x}u" if n in BTN else "0" for n, *_ in pics) + "};")
    out.append("static const u32 ASSET_HDR[A_COUNT] = {" + ", ".join(h for _, h, *_ in pics) + "};")
    for name, *_ in pics:
        out.append(f"#define {name} asset(A_{name})")
    out.append("#define wx_icon(i) asset(A_wx_0 + (i))")
    out.append("#define big_digit(i) asset(A_dg_0 + (i))")
    Path(dst).write_text("\n".join(out) + "\n")
    raw_total = sum(p[2] for p in pics)
    z_total = sum(len(p[3]) for p in pics if p[0] not in BTN and p[0] not in SAME) + sum(len(BTN[n][0]) for n in BTN if not n.endswith("_hl")) + sum(len(z) for z in DISC.values())
    print(f"{len(pics)} pictures: {raw_total} -> {z_total} bytes ({100 * z_total // raw_total}%)")

if __name__ == "__main__":
    main()
