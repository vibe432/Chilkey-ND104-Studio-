#!/usr/bin/env python3
"""Build Tiny Town for the screen (Cortex-M3, runs from the external flash at 0x70410000) -> build/town.bin.

The real chip garbles byte/halfword data reads from the external flash, so tables, strings and writable data live in
.rd, which tg_setup copies into RAM at start (the game reaches it through r9). This script lists every word in .rd
that holds a pointer into .rd/.bss (the GOT entries and pointer tables), appends the list to the file, and fills in
the header: size, checksum, reloc_at, reloc_n. setup.c and entry.S are built without -fPIC (they run before r9)."""
import pathlib, struct, subprocess, sys, zlib
ROOT = pathlib.Path(__file__).resolve().parent.parent
B = ROOT / "build"; B.mkdir(exist_ok=True)
BASE = 0x70410000
common = ["-mcpu=cortex-m3", "-mthumb", "-Os", "-ffreestanding", "-fno-builtin", "-nostdlib", "-ffunction-sections",
          "-fdata-sections", "-Wall", "-Wextra", "-Wno-unused-parameter", "-Wno-misleading-indentation", "-fno-common", "-fno-jump-tables",
          "-I", str(ROOT / "src")]
pic = ["-fPIC", "-mno-pic-data-is-text-relative", "-msingle-pic-base", "-mpic-register=r9"]
NO_PIC = {"setup.c", "entry.S"}
objs = []
for src in sorted((ROOT / "src").iterdir()):
    if src.suffix not in (".c", ".S"):
        continue
    o = B / (src.stem + ".o")
    flags = common + ([] if src.name in NO_PIC else pic)
    if subprocess.run(["arm-none-eabi-gcc", *flags, "-c", str(src), "-o", str(o)]).returncode:
        sys.exit(1)
    objs.append(str(o))
elf = B / "town.elf"
r = subprocess.run(["arm-none-eabi-gcc", *common, *objs, "-T", str(ROOT / "town.ld"), "-Wl,--gc-sections",
                    f"-Wl,-Map={B/'town.map'}", "-o", str(elf), "-lgcc"])
if r.returncode:
    sys.exit(r.returncode)
syms = {}
for line in subprocess.check_output(["arm-none-eabi-nm", str(elf)], text=True).splitlines():
    parts = line.split()
    if len(parts) == 3:
        syms[parts[2]] = int(parts[0], 16)
subprocess.run(["arm-none-eabi-objcopy", "-O", "binary", "-R", ".bss", str(elf), str(B / "town.bin")], check=True)
b = bytearray((B / "town.bin").read_bytes())
assert struct.unpack_from("<I", b, 0)[0] == 0x4E574F54, "header not first"
rd0, rd1, bss1 = syms["__rd_start"], syms["__rd_end"], syms["__bss_end"]
assert len(b) == rd1 - BASE, (hex(len(b)), hex(rd1 - BASE))
# words in .rd that point into .rd/.bss (the copy moves them). Words pointing at code or .assets stay as they are.
rel = [off - rd0 for off in range(rd0, rd1, 4) if rd0 <= struct.unpack_from("<I", b, off - BASE)[0] < bss1]
# narrow reads of the flash in the code would be garbled on the real chip: .rodata must not end up outside .rd
for sec in subprocess.check_output(["arm-none-eabi-objdump", "-h", str(elf)], text=True).splitlines():
    p = sec.split()
    if len(p) > 6 and p[1].startswith((".rodata", ".data")):
        sys.exit(f"section {p[1]} is outside .rd")
reloc_at = len(b)
b += b"".join(struct.pack("<I", x) for x in rel)
# header: magic api size sum state_size init frame key reloc_at reloc_n
struct.pack_into("<I", b, 32, reloc_at)
struct.pack_into("<I", b, 36, len(rel))
struct.pack_into("<I", b, 8, len(b))
struct.pack_into("<I", b, 12, zlib.crc32(bytes(b[20:])))
(B / "town.bin").write_bytes(b)
st = struct.unpack_from("<I", b, 16)[0]
print(f"town.bin {len(b)} bytes ({len(b)/1024:.1f} KB): code {(rd0-BASE)/1024:.1f} KB, tables {(rd1-rd0)/1024:.1f} KB "
      f"(+{(bss1-rd1)} B zeroed) copied to RAM, {len(rel)} pointers; state {st} bytes")
