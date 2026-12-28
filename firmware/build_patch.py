#!/usr/bin/env python3
"""Build custom ND104 screen firmware from the official V1.2.2 file.

    build_patch.py <official MCU .bin> [-o out.bin] [--theme dark|light]
                   [--units F|C] [--clock 12|24] [--no-spotify] [--no-forecast]

Also importable: build(official, options, output, log=print) -> dict.
Refuses any input other than the exact official file, checks every original
instruction before changing it, pads to a 256-byte boundary and writes a new
DFU suffix (CRC) at the end.
"""
import argparse
import hashlib
import json
import struct
import subprocess
import sys
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
BUILD = HERE / "build"
OFFICIAL_SHA256 = "76f555d65e3f9604112684eebf3df564e6ca4f00df8a55af3c2ad8ee32282000"
OFFICIAL_NAME = "ND104_SCREEN_MCU_CF_320_172_V1.0.0_20260305.bin"
BASE = 0x8000            # flash address of file offset 0
PATCH_ADDR = 0x56000     # where the patch code goes (stock image ends at 0x55FF0)
SETTINGS_SECTOR = 0x7F000
JT_BASE = 0x41066        # TBH table of the command dispatcher (cmd 0x31 + index)

ORDER_CODES = {'clock': 16, 'weather': 17, 'image': 18, 'gif': 19, 'nowplaying': 1, 'system': 2, 'pomodoro': 3, 'wifi': 4, 'notes': 5, 'drives': 6, 'pet': 7, 'settings': 8, 'tank': 12, 'radar': 13, 'dvd': 14, 'app_moon': 32, 'app_crypto': 33, 'app_agenda': 34, 'app_typing': 35, 'app_clipboard': 36, 'app_dice': 37, 'app_visualizer': 38, 'app_notify': 39}
DEFAULT_ORDER = ["clock", "weather", "radar", "nowplaying", "system", "drives", "wifi", "pomodoro", "notes", "pet", "tank",
                 "app_moon", "app_crypto", "app_agenda", "app_typing", "app_clipboard", "app_dice", "app_visualizer",
                 "app_notify", "dvd", "image", "gif", "settings"]


# Clock page styles: bit n of NW_CLK_MASK = CLOCK_STYLES[n]; Classic is always there. Option "clock_<name>": built in.
CLOCK_STYLES = ["classic", "nixie", "flip", "lcd", "pixel", "candy", "neon", "doodle", "binary", "ufo", "roman", "dots", "sixties", "seventies", "eighties", "nineties", "melt", "kaleido", "opart", "blocks3d", "lava", "seasons", "space", "angel", "balloon", "neonsign", "stained", "kawaii", "catclock", "circuit", "skywriter"]


REMOVED_STYLES = ("neon", "roman")   # taken out: never built in (their numbers stay, so saved choices still line up)


def clock_mask(opts) -> int:
    return 1 | sum(1 << i for i, k in enumerate(CLOCK_STYLES) if i and k not in REMOVED_STYLES and opts.get(f"clock_{k}", False))


def order_define(order) -> str:
    """Knob cycle order for the firmware: every screen exactly once (unknown names dropped, missing ones appended)."""
    seen = [k for k in (order or []) if k in ORDER_CODES]
    seen += [k for k in DEFAULT_ORDER if k not in seen]
    return ",".join(str(ORDER_CODES[k]) for k in dict.fromkeys(seen))


# Keyboard key code -> what the keyboard reports to the screen (same as frame_code in nd104-core/src/controls.rs).
CTL_MEDIA = {0xA8: 0xE2, 0xA9: 0xE9, 0xAA: 0xEA, 0xAB: 0xB5, 0xAC: 0xB6, 0xAD: 0xB7, 0xAE: 0xCD, 0xB2: 0x192,
             0xBB: 0xB3, 0xBC: 0xB4, 0xBD: 0x6F, 0xBE: 0x70}


def ctl_code(k: int) -> int:
    if k in CTL_MEDIA:
        u = CTL_MEDIA[k]
        return (u << 2 & 0xC00) | 0x100 | (u & 0xFF)
    return k if 0 < k < 0xA5 else 0


DEFAULTS = {"controls": [0] * 6,
            "theme": "dark", "units": "F", "clock": "12", "spotify": True, "forecast": True,
            "system": True, "storage": False, "hide_volume": True,
            "clock_page": True, "weather_page": True, "image_page": True, "gif_page": True,
            "pomodoro": True, "wifi": True, "notes": True, "drives": True, "pet": True, "settings": True, "apps": True, "visualizer": True}

# The 8 identical copies of lv_color_hex; each starts with "mov.w r1, #0xf800".
COLOR_HEX_COPIES = (0x245DC, 0x245F8, 0x24614, 0x24630, 0x2464C, 0x24668, 0x24684, 0x246A0)
MOVW_R1_F800 = bytes.fromhex("4ff47841")

# Start-up writes of the unit (0x2000382E, 1 = °F) and clock (0x2000382F, 1 = 12 h) flags.
FLAGS_AT = 0x11126
FLAGS_STOCK = bytes.fromhex("43f62e00c2f20000012101 70".replace(" ", "")) + bytes.fromhex("43f62f00c2f200000170")


class BuildError(Exception):
    pass


def thumb_bl(src: int, dst: int) -> bytes:
    off = dst - (src + 4)
    if not -(1 << 24) <= off < (1 << 24) or off & 1:
        raise ValueError("BL out of range")
    s = (off >> 24) & 1
    i1, i2 = (off >> 23) & 1, (off >> 22) & 1
    j1, j2 = (~i1 ^ s) & 1, (~i2 ^ s) & 1
    hw1 = 0xF000 | (s << 10) | ((off >> 12) & 0x3FF)
    hw2 = 0xD000 | (j1 << 13) | (j2 << 11) | ((off >> 1) & 0x7FF)
    return struct.pack("<HH", hw1, hw2)


def thumb_b_w(src: int, dst: int) -> bytes:
    """Thumb-2 B.W (encoding T4): unconditional branch, lr untouched."""
    off = dst - (src + 4)
    if not -(1 << 24) <= off < (1 << 24) or off & 1:
        raise ValueError("B.W out of range")
    s = (off >> 24) & 1
    i1, i2 = (off >> 23) & 1, (off >> 22) & 1
    j1, j2 = (~i1 ^ s) & 1, (~i2 ^ s) & 1
    hw1 = 0xF000 | (s << 10) | ((off >> 12) & 0x3FF)
    hw2 = 0x9000 | (j1 << 13) | (j2 << 11) | ((off >> 1) & 0x7FF)
    return struct.pack("<HH", hw1, hw2)


def flags_code(unit_f: bool, clock_12: bool) -> bytes:
    """22 bytes replacing FLAGS_STOCK: writes both flags, leaves r1 = 1 like the original."""
    return (bytes.fromhex("43f62e00c2f20000")          # movw r0,#0x382E ; movt r0,#0x2000
            + bytes([int(unit_f), 0x21]) + bytes.fromhex("0170")    # movs r1,#unit ; strb r1,[r0]
            + bytes.fromhex("0130")                    # adds r0,#1
            + bytes([int(clock_12), 0x21]) + bytes.fromhex("0170")  # movs r1,#clock ; strb r1,[r0]
            + bytes.fromhex("0121")                    # movs r1,#1
            + bytes.fromhex("00bf"))                   # nop


def is_official(path) -> bool:
    try:
        return hashlib.sha256(Path(path).read_bytes()).hexdigest() == OFFICIAL_SHA256
    except OSError:
        return False


def compile_patch(defines: dict) -> tuple[bytes, dict]:
    """Compile in a private temporary folder: two builds at once (app + command line) never share files."""
    import tempfile
    BUILD.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=BUILD, prefix="tmp-") as td:
        return _compile_in(Path(td), defines)


def _compile_in(work: Path, defines: dict) -> tuple[bytes, dict]:
    elf = work / "patch.elf"
    cmd = ["arm-none-eabi-gcc", "-mcpu=cortex-m3", "-mthumb", "-Os", "-ffreestanding", "-fno-builtin",
           "-fno-tree-loop-distribute-patterns", "-nostdlib", "-Wall", "-Wextra",
           "-ffunction-sections", "-fdata-sections", "-Wl,--gc-sections", "-Wl,-e,nw_cmd_stub",
           "-Wl,-u,nw_key", "-Wl,-u,nw_color", "-Wl,-u,nw_resume", "-Wl,-u,nw_boot_page", "-Wl,-u,nw_setup_hook", "-Wl,-u,nw_tick", "-Wl,-u,nw_key3a_stub",
           "-Wl,-u,nw_fault_hard", "-Wl,-u,nw_fault_mem", "-Wl,-u,nw_fault_bus", "-Wl,-u,nw_fault_usage", "-Wl,-u,nw_wdog", "-Wl,-u,nw_br3d_stub", "-Wl,-u,nw_idle", "-Wl,-u,nw_power_cmd"]
    cmd += [f"-D{k}={v}" for k, v in defines.items()]
    cmd += ["-T", "patch.ld", "-o", str(elf), "nowplaying_patch.c"]
    r = subprocess.run(cmd, cwd=HERE, capture_output=True, text=True)
    if r.returncode:
        raise BuildError("compiler failed:\n" + r.stderr[-2000:])
    subprocess.run(["arm-none-eabi-objcopy", "-O", "binary", str(elf), str(work / "patch.bin")], check=True, cwd=HERE)
    syms = {}
    out = subprocess.run(["arm-none-eabi-nm", str(elf)], capture_output=True, text=True, check=True).stdout
    for line in out.splitlines():
        parts = line.split()
        if len(parts) == 3:
            syms[parts[2]] = int(parts[0], 16)
        if len(parts) == 2 and parts[0] == "U":
            raise BuildError(f"unresolved symbol {parts[1]}")
    return (work / "patch.bin").read_bytes(), syms


def build(official, options: dict | None = None, output=None, log=print) -> dict:
    """Build firmware. A lock file makes builds from different programs wait for each other."""
    import fcntl
    BUILD.mkdir(exist_ok=True)
    with open(BUILD / ".build.lock", "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        return _build(official, options, output, log)


def _build(official, options: dict | None = None, output=None, log=print) -> dict:
    opts = dict(DEFAULTS, **(options or {}))
    opts["units"] = str(opts["units"]).upper()
    opts["clock"] = str(opts["clock"])
    if opts["theme"] not in ("dark", "light") or opts["units"] not in ("F", "C") or opts["clock"] not in ("12", "24"):
        raise BuildError(f"bad options {opts}")
    output = Path(output or BUILD / "ND104_SCREEN_custom.bin")

    raw = Path(official).read_bytes()
    if hashlib.sha256(raw).hexdigest() != OFFICIAL_SHA256:
        raise BuildError(f"not the supported firmware: expected the official {OFFICIAL_NAME} "
                         "(screen V1.2.2, 12-hour/°F download). Other versions need their own address map.")
    if raw[-8:-5] != b"UFD":
        raise BuildError("file has no DFU suffix")
    suffix = raw[-16:-4]
    img = bytearray(raw[:-16])  # program bytes only, from 0x8000

    log("compiling patch...")
    src_text = (HERE / "nowplaying_patch.c").read_text() if "HERE" in globals() else Path(__file__).with_name("nowplaying_patch.c").read_text()
    import re as _re
    _magic = _re.search(r"#define NW_MAGIC\s+(0x[0-9A-Fa-f]+)u", src_text).group(1).lower()
    if f'"ldr r3, ={_magic}' not in src_text.lower():
        raise BuildError("the 0x3A stub's NW_MAGIC copy is out of date (update the ldr r3 in nw_key3a_stub)")
    blob, syms = compile_patch({"NW_SPOTIFY": int(bool(opts["spotify"])), "NW_FORECAST": int(bool(opts["forecast"])),
                                "NW_SYSTEM": int(bool(opts["system"])), "NW_STORAGE": int(bool(opts["storage"])),
                                "NW_UNIT_F": int(opts["units"] == "F"),
                                "NW_HIDE_VOLUME": int(bool(opts.get("hide_volume", True))),
                                "NW_POMODORO": int(bool(opts.get("pomodoro", True))),
                                "NW_WIFI": int(bool(opts.get("wifi", True))),
                                "NW_NOTES": int(bool(opts.get("notes", True))),
                                "NW_DRIVES": int(bool(opts.get("drives", True))),
                                "NW_PET": int(bool(opts.get("pet", True))),
                                "NW_TANK": int(bool(opts.get("tank", True))),
                                "NW_RADAR": int(bool(opts.get("radar", True))),
                                "NW_CLK_MASK": clock_mask(opts),
                                "NW_CLK_DEFAULT": CLOCK_STYLES.index(opts.get("clock_style", "classic"))
                                                  if opts.get("clock_style", "classic") in CLOCK_STYLES and opts.get("clock_style") not in REMOVED_STYLES else 0,
                                "NW_SETTINGS": int(bool(opts.get("settings", True))),
                                "NW_DVD": int(bool(opts.get("dvd", True))),
                                "NW_APP_MASK": sum(int(bool(opts.get(k, True))) << i for i, k in enumerate(
                                    ("app_moon", "app_crypto", "app_agenda", "app_typing", "app_clipboard", "app_dice",
                                     "app_visualizer", "app_notify"))),
                                "NW_VIZ": int(bool(opts.get("app_visualizer", True))),
                                "NW_LIGHT": int(opts["theme"] == "light"),
                                "NW_ORDER": order_define(opts.get("order")),
                                "NW_CTL": ",".join(str(ctl_code(k)) for k in opts["controls"]),
                                "NW_STOCK": (int(bool(opts["clock_page"])) | int(bool(opts["weather_page"])) << 1
                                             | int(bool(opts["image_page"])) << 2 | int(bool(opts["gif_page"])) << 3)})
    for need in ("nw_cmd_stub", "nw_key", "nw_tick", "nw_cmd", "nw_color", "nw_resume", "nw_boot_page", "nw_setup_hook", "nw_idle", "nw_power_cmd"):
        if need not in syms:
            raise BuildError(f"symbol {need} missing")
    if syms["nw_cmd_stub"] != PATCH_ADDR:
        raise BuildError("nw_cmd_stub must be first")
    if PATCH_ADDR + len(blob) > SETTINGS_SECTOR - 0x1000:
        raise BuildError("patch too big")

    def at(addr, n):
        return bytes(img[addr - BASE: addr - BASE + n])

    def put(addr, old: bytes, new: bytes, what: str):
        cur = at(addr, len(old))
        if cur != old:
            raise BuildError(f"{what}: expected {old.hex()} at {addr:#x}, found {cur.hex()}")
        img[addr - BASE: addr - BASE + len(new)] = new
        log(f"  {addr:#07x} {what}")

    if thumb_bl(0x20D9A, 0x20C14) != at(0x20D9A, 4) or thumb_bl(0x4026E, 0x3FC34) != at(0x4026E, 4):
        raise BuildError("BL encoder self-test failed")

    # place the code, padded to a 256-byte boundary (the bootloader fails on a ragged last block)
    img.extend(b"\xff" * (PATCH_ADDR - BASE - len(img)))
    img.extend(blob)
    img.extend(b"\xff" * (-len(img) % 256))

    log("patching:")
    put(0x20D9A, thumb_bl(0x20D9A, 0x20C14), thumb_bl(0x20D9A, syms["nw_key"]), "page keys -> nw_key")
    put(0x4026E, thumb_bl(0x4026E, 0x3FC34), thumb_bl(0x4026E, syms["nw_tick"]), "10 ms GUI timer -> nw_tick")
    idx = 0x3B - 0x31
    put(JT_BASE + 2 * idx, struct.pack("<H", (0x41446 - JT_BASE) // 2),
        struct.pack("<H", (syms["nw_cmd_stub"] - JT_BASE) // 2), "command 0x3B -> nw_cmd_stub")
    put(0x440B0, thumb_bl(0x440B0, 0x1494C), thumb_bl(0x440B0, syms["nw_setup_hook"]), "weather setup -> nw_setup_hook")
    if opts.get("hide_volume", True) and "nw_key3a_stub" in syms:
        idx3a = 0x3A - 0x31
        put(JT_BASE + 2 * idx3a, struct.pack("<H", (0x410D2 - JT_BASE) // 2),
            struct.pack("<H", (syms["nw_key3a_stub"] - JT_BASE) // 2), "key report 0x3A -> drop volume keys")
    if "nw_br3d_stub" in syms:          # keyboard bridge answers (Settings on the screen)
        idx3d = 0x3D - 0x31
        put(JT_BASE + 2 * idx3d, struct.pack("<H", (0x41446 - JT_BASE) // 2),
            struct.pack("<H", (syms["nw_br3d_stub"] - JT_BASE) // 2), "command 0x3D (keyboard bridge answer) -> nw_br3d_stub")
    for site in (0x4804E, 0x45676):
        put(site, thumb_bl(site, 0x480F4), thumb_bl(site, syms["nw_resume"]), f"return-to-page {site:#x} -> nw_resume")
    put(0x11144, thumb_bl(0x11144, 0x1A8DC), thumb_bl(0x11144, syms["nw_boot_page"]), "start-up page -> nw_boot_page")
    put(0x41144, thumb_bl(0x41144, 0x49164), thumb_bl(0x41144, syms["nw_power_cmd"]), "screen on / off command -> nw_power_cmd (wait for start-up)")
    # movw r0, #0xBF10 in the RTOS idle thread: sleep until the next interrupt instead of spinning (saves battery)
    put(0x3CF74, bytes.fromhex("4bf61070"), thumb_bl(0x3CF74, syms["nw_idle"]), "idle thread -> nw_idle (wait for interrupt)")
    # crash recorder: fault vectors and the task-watchdog restart call
    if "nw_fault_hard" in syms:     # optional crash recorder
        for vec, orig, sym in ((3, 0x9B31, "nw_fault_hard"), (4, 0xA74D, "nw_fault_mem"),
                               (5, 0x8EC5, "nw_fault_bus"), (6, 0xCFDD, "nw_fault_usage")):
            put(BASE + 4 * vec, struct.pack("<I", orig), struct.pack("<I", syms[sym] | 1), f"vector {vec} -> {sym}")
        put(0x113C0, thumb_bl(0x113C0, 0x112F8), thumb_bl(0x113C0, syms["nw_wdog"]), "task watchdog restart -> nw_wdog")
        # the debug console task (priority 32, below LVGL's 33) gets no CPU while a page draws; its watchdog allowance
        # of 3 checks (~3 s) restarted the screen during long drawings: give it 15
        put(0x4AAB4, b"\x03\x21", b"\x0f\x21", "console task watchdog 3 s -> 15 s")
    # LVGL was built with LV_USE_ASSERT_OBJ: every lv_obj_* call first runs lv_obj_is_valid (0x33190), which searches
    # the whole object tree of every screen (0x3AEC0) - measured 44-54% of the screen's CPU on a still page. All 103
    # callers are asserts (fail = log + endless loop), so answering "valid" at once is LVGL's normal release setting.
    put(0x33190, b"\xf0\xb5\x81\xb0", b"\x01\x20\x70\x47", "lv_obj_is_valid -> always valid (LV_USE_ASSERT_OBJ off)")
    # ... and with LV_USE_ASSERT_MEM_INTEGRITY: lv_mem_test (0x2DD14) walks every block of the graphics heap
    # (tlsf_check + tlsf_walk_pool) after every LVGL timer callback, object event and delete - most of what was left.
    # All 5 callers are asserts (fail = log + endless loop): answer LV_RES_OK (1) at once, LVGL's release setting.
    put(0x2DD14, b"\x10\xb5\x82\xb0", b"\x01\x20\x70\x47", "lv_mem_test -> OK (LV_USE_ASSERT_MEM_INTEGRITY off)")
    if opts["theme"] == "dark":
        for c in COLOR_HEX_COPIES:
            put(c, MOVW_R1_F800, thumb_b_w(c, syms["nw_color"]), f"colour converter {c:#x} -> dark theme")
    put(FLAGS_AT, FLAGS_STOCK, flags_code(opts["units"] == "F", opts["clock"] == "12"),
        f"start-up flags: °{opts['units']}, {opts['clock']}-hour")

    out = bytes(img) + suffix
    out += struct.pack("<I", (~zlib.crc32(out)) & 0xFFFFFFFF)
    output.parent.mkdir(parents=True, exist_ok=True)
    tmp_out = output.with_suffix(".part")
    tmp_out.write_bytes(out)
    tmp_out.replace(output)                     # never a half-written file
    info = {"options": opts, "file": str(output), "size": len(out),
            "sha256": hashlib.sha256(out).hexdigest(), "patch_bytes": len(blob)}
    output.with_suffix(".json").write_text(json.dumps(info, indent=2))
    log(f"built {output.name}: {len(blob)} bytes of patch code, {len(out)} bytes total")
    return info


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("official")
    ap.add_argument("-o", "--output", default=str(BUILD / "ND104_SCREEN_MCU_CF_V1.2.2_nowplaying.bin"))
    ap.add_argument("--theme", choices=("dark", "light"), default="dark")
    ap.add_argument("--units", choices=("F", "C"), default="F")
    ap.add_argument("--clock", choices=("12", "24"), default="12")
    ap.add_argument("--no-spotify", action="store_true")
    ap.add_argument("--no-forecast", action="store_true")
    ap.add_argument("--no-system", action="store_true")
    ap.add_argument("--no-storage", action="store_true")
    a = ap.parse_args()
    try:
        build(a.official, {"theme": a.theme, "units": a.units, "clock": a.clock,
                           "spotify": not a.no_spotify, "forecast": not a.no_forecast,
                           "system": not a.no_system, "storage": not a.no_storage}, a.output)
    except BuildError as e:
        sys.exit(f"error: {e}")


if __name__ == "__main__":
    main()
