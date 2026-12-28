# ND104 keyboard firmware V3.0.14 - "custom-fx": your own lighting effects for the keys and the underglow (light bar +
# the two bottom strips), designed in ND104 Studio. Goes on top of screen-keys-knob (code continues at 0x53CCC).
#
# The effects are DATA appended right after this code (label cfx_data), written by Studio; this code only plays them,
# so new effects never need new code. They sit after the official ones in the keyboard's lists:
#   keys:      effect 51, 52, ...  (Fn + ], VIA channel 3, the screen's Settings)   - stock 0-50 unchanged
#   underglow: effect 44, 45, ...  (Fn + RShift + ..., VIA channel 2)               - stock 0-43 unchanged
# (Studio raises the official "last effect" limits to match: 0x1C28E/0x1C32A/0x1C34C keys, 0x19866/0x19904/0x19928/0x18B90 bar.)
#
# Hooks (spans in Studio's builder, nd104-kbemu src/customfx.rs):
#   keys: rgb_task_render (runs from RAM, copied from flash 0x91E4 = RAM 0x2000E7F8) calls 0x1A740 "unknown effect ->
#         back to the default" for effect > 50. That call -> cfx_keys, which plays our effect, or does exactly what the
#         original did for a number we don't have (e.g. after installing fewer effects).
#   bar:  the rgb task's flush `jal 0x1A88A` at 0x1C14E -> cfx_flush: paint the 15 underglow LEDs (115-129) if a custom
#         underglow effect is chosen, then the original flush. (QMK's rgblight shows modes > 43 as plain colour, which
#         this overwrites every frame.)
# Colours go through the official rgb_matrix_set_color (0x2000C57E), so the keyboard's battery / USB dimming applies;
# the keyboard's brightness, speed and colour (hue) settings for each light apply too.
#
# Data (all little endian), at cfx_data:
#   +0 'CFX1'  +4 n_keys  +5 n_bar  +6 0,0  +8 u32 offset (from cfx_data) of each effect: keys first, then bar
# Effect:
#   +0 s16 colour speed  +2 s16 brightness speed  (palette steps per 256 ms at speed setting 128; negative = backwards)
#   +4 flags (bit 0: the keyboard's colour setting turns the palette)  +5 n LEDs  +6 0,0
#   +8 colour palette 256 x (r,g,b)  +776 brightness curve 256 x u8  +1032 colour place[n]  +1032+n brightness place[n]
# Per LED j (LED first+j), at time T:   c = palette[(cplace[j] + T*cspeed/256 [+ hue]) & 255]
#                                       b = curve[(bplace[j] + T*bspeed/256) & 255]
#                                       colour = c * b * keyboard brightness / 65536
# T = ms * ((speed+32)*205/128) / 256  (speed 128 -> ~1x real time, 0 -> 0.2x, 255 -> 1.8x).
    .option norelax
    .text
    .equ  KCFG, 0x200010a8      # rgb_matrix_config (gp-0x368): +0 enable +1 mode +2 hue +3 sat +4 brightness +5 speed
    .equ  BCFG, 0x20001080      # rgblight_config (gp-0x390): +0 enable | mode << 1, +1 hue +2 sat +3 brightness +4 speed
    .equ  SETC, 0x2000c57e      # rgb_matrix_set_color(index, r, g, b): the official one, divides for battery / USB
    .equ  KDEF, 0x1a740         # eeconfig_update_rgb_matrix_default (what an unknown key effect did)
    .equ  FLUSH, 0x1a88a        # the rgb task's flush (what 0x1C14E called)
    .equ  MAGIC, 0x31584643     # 'CFX1'

    .globl cfx_keys
cfx_keys:
    addi  sp, sp, -16
    sw    ra, 12(sp)
    li    t0, KCFG
    lbu   a0, 1(t0)
    addi  a0, a0, -51           # our number (unsigned compare below also catches < 51)
    la    t1, cfx_data
    lw    t2, 0(t1)
    li    t3, MAGIC
    bne   t2, t3, 9f
    lbu   t2, 4(t1)             # how many key effects
    bgeu  a0, t2, 9f
    slli  t2, a0, 2
    add   t2, t2, t1
    lw    a2, 8(t2)
    add   a2, a2, t1            # the effect
    li    a0, 0                 # LEDs 0..
    lbu   a3, 4(t0)             # brightness
    lbu   a4, 5(t0)             # speed
    lbu   a5, 2(t0)             # hue
    call  cfx_render
    lw    ra, 12(sp)
    addi  sp, sp, 16
    ret
9:  lw    ra, 12(sp)            # not one of ours: the original "back to the default effect"
    addi  sp, sp, 16
    li    t0, KDEF
    jr    t0

    .globl cfx_flush
cfx_flush:
    addi  sp, sp, -48
    sw    ra, 44(sp)
    sw    a0, 0(sp)
    sw    a1, 4(sp)
    sw    a2, 8(sp)
    sw    a3, 12(sp)
    sw    a4, 16(sp)
    sw    a5, 20(sp)
    li    t0, BCFG
    lbu   t1, 0(t0)
    andi  t2, t1, 1             # underglow off: leave it to QMK
    beqz  t2, 8f
    srli  t1, t1, 1
    addi  t1, t1, -44           # our number
    la    t3, cfx_data
    lw    t4, 0(t3)
    li    t5, MAGIC
    bne   t4, t5, 8f
    lbu   t4, 5(t3)             # how many underglow effects
    bgeu  t1, t4, 8f
    lbu   t4, 4(t3)             # they come after the key effects
    add   t1, t1, t4
    slli  t1, t1, 2
    add   t1, t1, t3
    lw    a2, 8(t1)
    add   a2, a2, t3
    li    a0, 115               # LEDs 115..129
    lbu   a3, 3(t0)
    lbu   a4, 4(t0)
    lbu   a5, 1(t0)
    call  cfx_render
8:  lw    a0, 0(sp)
    lw    a1, 4(sp)
    lw    a2, 8(sp)
    lw    a3, 12(sp)
    lw    a4, 16(sp)
    lw    a5, 20(sp)
    lw    ra, 44(sp)
    addi  sp, sp, 48
    li    t0, FLUSH
    jr    t0

# cfx_render(a0 first LED, a2 effect, a3 brightness 0-255, a4 speed 0-255, a5 hue 0-255)
cfx_render:
    addi  sp, sp, -48
    sw    ra, 44(sp)
    sw    s0, 40(sp)
    sw    s1, 36(sp)
    sw    s2, 32(sp)
    sw    s3, 28(sp)
    sw    s4, 24(sp)
    sw    s5, 20(sp)
    sw    s6, 16(sp)
    sw    s7, 12(sp)
    sw    s8, 8(sp)
    mv    s0, a0
    mv    s1, a2
    mv    s2, a3
    mv    s3, a5
    mv    s4, a4
    li    t0, 0x2000fa8a        # ms since start (the official timer_read32)
    jalr  t0
    addi  t0, s4, 32            # speed factor f = (speed + 32) * 205 / 128   (/256 units)
    li    t1, 205
    mul   t0, t0, t1
    srli  t0, t0, 7
    mul   t1, a0, t0            # T = ms * f / 256, all 32 bits (mulhu: no jump when ms * f passes 2^32)
    mulhu t2, a0, t0
    srli  t1, t1, 8
    slli  t2, t2, 24
    or    s5, t1, t2
    lh    t0, 0(s1)             # colour offset = T * cspeed / 256 (only its low 8 bits matter)
    mul   t0, t0, s5
    srai  s6, t0, 8
    lh    t0, 2(s1)
    mul   t0, t0, s5
    srai  s7, t0, 8
    lbu   t0, 4(s1)
    andi  t0, t0, 1
    beqz  t0, 1f
    add   s6, s6, s3            # the keyboard's colour setting turns the palette
1:  lbu   s8, 5(s1)             # n LEDs
    addi  s4, s1, 1032          # colour places
    li    s5, 0
2:  bgeu  s5, s8, 3f
    add   t0, s4, s5
    lbu   t1, 0(t0)             # colour place
    add   t2, t0, s8
    lbu   t3, 0(t2)             # brightness place
    add   t1, t1, s6
    andi  t1, t1, 255
    add   t3, t3, s7
    andi  t3, t3, 255
    add   t4, s1, t3
    lbu   t4, 776(t4)           # curve
    mul   t4, t4, s2            # x keyboard brightness
    slli  t5, t1, 1
    add   t5, t5, t1
    add   t5, t5, s1
    lbu   a1, 8(t5)
    lbu   a2, 9(t5)
    lbu   a3, 10(t5)
    mul   a1, a1, t4
    srli  a1, a1, 16
    mul   a2, a2, t4
    srli  a2, a2, 16
    mul   a3, a3, t4
    srli  a3, a3, 16
    add   a0, s0, s5
    li    t6, SETC
    jalr  t6
    addi  s5, s5, 1
    j     2b
3:  lw    ra, 44(sp)
    lw    s0, 40(sp)
    lw    s1, 36(sp)
    lw    s2, 32(sp)
    lw    s3, 28(sp)
    lw    s4, 24(sp)
    lw    s5, 20(sp)
    lw    s6, 16(sp)
    lw    s7, 12(sp)
    lw    s8, 8(sp)
    addi  sp, sp, 48
    ret

    .balign 4
    .globl cfx_data
cfx_data:                       # Studio appends the effects here
