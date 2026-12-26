#!/bin/sh
# Print the screen firmware's nw_t field offsets that the emulator tests read (nd104-kbemu src/nwoff.rs).
# usage: nwoff.sh [nowplaying_patch.c]
set -e
SRC=${1:-$(dirname "$0")/nowplaying_patch.c}
T=$(mktemp -d)
cp "$SRC" "$T/off.c"; cp "$(dirname "$SRC")/assets.h" "$T/" 2>/dev/null || cp "$(dirname "$0")/assets.h" "$T/"
F=${NWOFF_FIELDS:-"accent clk_style clk_layout clk_side clk_os ds_row ds_edit kb_sleep kb_knob br_ok"}
{ echo '#include <stddef.h>'; printf 'const unsigned OFFS[] __attribute__((section(".offs"))) = {'; for f in $F; do printf 'offsetof(nw_t, %s),' $f; done; echo '};'; } >> "$T/off.c"
(cd "$T" && arm-none-eabi-gcc -mcpu=cortex-m3 -mthumb -Os -ffreestanding -fno-builtin -c off.c -o off.o -w)
arm-none-eabi-objcopy -O binary -j .offs "$T/off.o" "$T/offs.bin"
i=0; for f in $F; do v=$(od -An -tu4 -j $((i*4)) -N4 "$T/offs.bin" | tr -d ' '); printf '%s 0x%x\n' $f $v; i=$((i+1)); done
rm -rf "$T"
