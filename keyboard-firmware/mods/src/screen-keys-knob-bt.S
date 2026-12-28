# ND104 keyboard firmware V3.0.14 - "screen bridge" (configurator commands from the screen).
# The screen sends   A5 3C 00 len <VIA packet (<= 32 bytes)> chk   over the internal link (UART1).
# The keyboard runs it through its own VIA/configurator handler (0x22BF0 with "don't send" = 0), exactly as if
# it had come over USB, and answers the screen with   A5 3D 00 20 <32-byte reply> chk.
# (A different command byte for answers: the screen acknowledges every frame with the same command byte, so an
# answer sent as 0x3C would come back as a new request and loop forever. 0x3D acks fall to the default path.)
# Hooked into the screen-frame handler at 0x24200 (j bridge_entry). Only the official routines are called.
# Refuses command 0x0B (jump to update mode) so the screen can never put the keyboard into update mode.
# v2 (screen-keys): request F1 holds key combinations virtually (matrix_get_row hook), so every Fn function can be a
# Settings row; factory reset (matrix_is_on) and the update-mode combo are not reachable that way by design (checked in tests).
    .option norelax
    .text
    .globl bridge_entry
bridge_entry:                   # a5 = frame cmd, s0 = frame (A5 cmd 00 len ...), dispatcher's frame intact
    li    a4, 0xb0              # what the replaced instructions did: 0xB0 -> 0xBA forward, else default
    bne   a5, a4, 1f
    j     ret_b0
1:  li    a4, 0x3c
    beq   a5, a4, bridge
    j     ret_default
bridge:
    addi  sp, sp, -64
    sw    ra, 60(sp)
    li    a4, 0xa5              # reply header at sp+0: A5 3D 00 20
    sb    a4, 0(sp)
    li    a4, 0x3d
    sb    a4, 1(sp)
    sb    zero, 2(sp)
    li    a4, 32
    sb    a4, 3(sp)
    addi  a0, sp, 4             # 32-byte packet at sp+4, zeroed
    li    a1, 0
    li    a2, 32
    call  fw_memset
    lbu   a2, 3(s0)             # copy min(len, 32) bytes of the screen's packet
    li    a4, 32
    bleu  a2, a4, 2f
    li    a2, 32
2:  addi  a0, sp, 4
    addi  a1, s0, 4
    call  fw_memcpy
    lbu   a4, 4(sp)             # F1 n (row,col)*n hold: hold these keys for hold x 100 ms (virtual key presses)
    li    a5, 0xf1
    bne   a4, a5, 5f
    call  vk_request
    j     4f                    # answer = the request echoed back
5:  lbu   a4, 4(sp)             # never "jump to bootloader" from the screen
    li    a5, 0x0b
    bne   a4, a5, 3f
    li    a4, 0xff              # answer like an unknown command
    sb    a4, 4(sp)
    j     4f
3:  addi  a0, sp, 4             # via_command(packet, 32, 0): handled in place, nothing sent to the computer
    li    a1, 32
    li    a2, 0
    call  fw_via
4:  addi  a0, sp, 1             # checksum over cmd, 00, len, 32 bytes (the official routine: ~sum)
    li    a1, 35
    call  fw_cksum
    sb    a0, 36(sp)
    mv    a0, sp                # to the screen through the keyboard's normal screen-frame path
    li    a1, 37
    call  fw_send
    lw    ra, 60(sp)
    addi  sp, sp, 64
    j     ret_default

# ---- virtual keys (screen-keys): the screen "presses" key combinations, so every Fn function can be a Settings row.
# State at VK = 0x2001F000: RAM above the RAM-resident code (which ends 0x20018F6C) that no section of this build and no
# instruction ever addresses (checked: literal words and every auipc/lui-computed address), and that stays zero in
# emulated use incl. Bluetooth. (The area after bss is NOT free: newlib's heap lives there.) RAM isn't cleared at
# power-on, so nothing counts without the magic word, and a hold is only valid between its start and end times
# (<= 10 s), so a restart can't leave keys held.
#   +0 magic 'VKEY'   +4 rows[8] (u16)   +20 start ms   +24 end ms   +28 first key's row   +30 first key's bit mask
    .equ  VK, 0x2001F000
    .equ  VKMAGIC, 0x59454B56
vk_request:                     # packet at sp+20 (our caller's sp+4): F1 n r0 c0 r1 c1 ... hold
    addi  sp, sp, -16
    sw    ra, 12(sp)
    li    t0, VK
    sw    zero, 0(t0)           # invalid while being filled
    sw    zero, 4(t0)
    sw    zero, 8(t0)
    sw    zero, 12(t0)
    sw    zero, 16(t0)
    sw    zero, 28(t0)
    lbu   t1, 21(sp)            # n
    li    t2, 6
    bleu  t1, t2, 1f
    li    t1, 6                 # at most 6 keys
1:  addi  t3, sp, 22            # first (row, col)
    li    t4, 0
2:  beq   t4, t1, 3f
    lbu   a4, 0(t3)             # row
    lbu   a5, 1(t3)             # col
    li    t2, 8
    bgeu  a4, t2, 6f
    li    t2, 16
    bgeu  a5, t2, 6f
    li    t5, 1
    sll   t5, t5, a5            # bit
    bnez  t4, 9f
    sb    a4, 28(t0)            # the first key: alone for the first 60 ms (Fn before the key, like a hand)
    sh    t5, 30(t0)
9:  slli  a4, a4, 1
    add   a4, a4, t0
    lhu   t2, 4(a4)
    or    t2, t2, t5
    sh    t2, 4(a4)
6:  addi  t3, t3, 2
    addi  t4, t4, 1
    j     2b
3:  lbu   t6, 0(t3)             # hold, in 100 ms (1..100)
    bnez  t6, 7f
    li    t6, 1
7:  li    t2, 100
    bleu  t6, t2, 8f
    li    t6, 100
8:  li    t2, 100
    mul   t6, t6, t2
    sw    t6, 8(sp)
    call  fw_now                # ms
    li    t0, VK
    sw    a0, 20(t0)            # start
    lw    t6, 8(sp)
    add   a0, a0, t6
    sw    a0, 24(t0)            # end
    li    t1, VKMAGIC
    sw    t1, 0(t0)             # valid now
    lw    ra, 12(sp)
    addi  sp, sp, 16
    ret

    .globl getrow
getrow:                         # matrix_get_row(row): the real row OR the virtual keys while a hold is valid
    addi  sp, sp, -16
    sw    ra, 12(sp)
    sw    a0, 8(sp)
    sw    zero, 4(sp)           # virtual bits for this row
    li    t0, VK
    lw    t1, 0(t0)
    li    t2, VKMAGIC
    bne   t1, t2, 1f
    call  fw_now
    li    t0, VK
    lw    t1, 20(t0)            # start
    lw    t2, 24(t0)            # end
    sub   t3, a0, t1            # elapsed
    bltz  t3, 2f                # clock went back (restart): drop it
    sub   t4, t2, t1
    li    t5, 10000
    bgtu  t4, t5, 2f            # longer than allowed: drop it
    bgeu  t3, t4, 2f            # over: release
    lw    a0, 8(sp)
    andi  a0, a0, 7
    li    t5, 60
    bgeu  t3, t5, 3f
    lbu   t5, 28(t0)            # first 60 ms: only the first key
    bne   a0, t5, 1f
    lhu   t5, 30(t0)
    sw    t5, 4(sp)
    j     1f
3:  slli  a4, a0, 1
    add   a4, a4, t0
    lhu   t5, 4(a4)
    sw    t5, 4(sp)
    j     1f
2:  sw    zero, 0(t0)           # invalidate
1:  lw    a0, 8(sp)
    andi  a0, a0, 7
    slli  a4, a0, 1
    li    a5, 0x20005cc8        # QMK's matrix (as the original 0x21C3A reads it)
    add   a5, a5, a4
    lhu   a0, 0(a5)
    lw    t1, 4(sp)
    or    a0, a0, t1
    lw    ra, 12(sp)
    addi  sp, sp, 16
    ret

# ---- v3 (screen-keys-knob): who gets the knob and Calc. Two modes, flipped by pressing Calc and the knob together:
#   computer mode: knob turn = volume, knob press = mute, Calc = Calculator, to the computer only (the original
#                  behaviour, incl. its Fn+Enter calculator mode); the screen gets none of them.
#   screen mode:   they go to the screen only (its menus); nothing reaches the computer.
# The mode is kept in the keymap, layer 5 row 7 col 0 (not a physical key; empty on every layer): 0 = screen mode
# (the default, and what a factory reset gives), anything else = computer mode. The keyboard's own configurator code
# (via_command 04 / 05) reads and saves it, so it survives power-off and the screen can read / set it over the bridge.
# Knob press and Calc act when released (a tap), so pressing both for the switch sends neither.
# State at KN = 0x2001F020 (next to the virtual-key state, same never-addressed RAM): +0 magic 'KNOB', +4 held bits,
# +5 swallow bits (bit 0 Calc, bit 1 knob press).
    .equ  KN, 0x2001F020
    .equ  KNMAGIC, 0x424F4E4B
    .globl kn_hook
kn_hook:                        # replaces `andi s1,s1,0x3ff` at 0x1f01a (consumer keys); s1 = usage, s5 = pressed
    andi  s1, s1, 0x3ff
    addi  s0, gp, -0x2f7        # the next original instruction, needed by the original path
    li    t0, 0xe9              # volume up / down (knob turn)
    beq   s1, t0, kn_turn
    li    t0, 0xea
    beq   s1, t0, kn_turn
    li    t0, 0xe2              # mute (knob press)
    beq   s1, t0, kn_tap
    li    t0, 0x192             # Calc
    beq   s1, t0, kn_tap
    j     ret_kn_cont           # every other consumer key: unchanged

kn_turn:
    call  kn_mode
    beqz  a0, 2f
    li    a0, 0                 # computer: press = the usage, release = nothing pressed
    beqz  s5, 1f
    mv    a0, s1
1:  call  fw_host
    j     ret_kn_done
2:  beqz  s5, 3f                # screen: press is forwarded, release only clears the forward state
    mv    a0, s1
    call  kn_fwd
    j     ret_kn_done
3:  call  fw_fwdrel
    j     ret_kn_done

kn_tap:
    li    t0, KN
    lw    t1, 0(t0)
    li    t2, KNMAGIC
    beq   t1, t2, 1f
    sw    t2, 0(t0)             # first use since power-on: nothing held
    sh    zero, 4(t0)
1:  li    t3, 1                 # t3 = this key's bit, t4 = the other's
    li    t4, 2
    li    t1, 0x192
    beq   s1, t1, 2f
    li    t3, 2
    li    t4, 1
2:  lbu   t5, 4(t0)             # held
    lbu   t6, 5(t0)             # swallow
    beqz  s5, kn_release
    or    t5, t5, t3            # press: now held
    sb    t5, 4(t0)
    and   t1, t5, t4
    beqz  t1, ret_kn_done       # the other isn't held: wait for the release (a tap)
    ori   t6, t6, 3             # both held: switch, and neither key does anything when released
    sb    t6, 5(t0)
    call  kn_mode
    seqz  a0, a0                # flip
    call  kn_set
    j     ret_kn_done
kn_release:
    not   t1, t3
    and   t5, t5, t1
    sb    t5, 4(t0)
    and   t1, t6, t3
    beqz  t1, 3f
    not   t1, t3                # this release ends a switch: swallow it
    and   t6, t6, t1
    sb    t6, 5(t0)
    j     ret_kn_done
3:  call  kn_mode
    beqz  a0, 5f
    li    t1, 0x192             # computer: a tap; the official calculator mode keeps Calc off the computer as before
    bne   s1, t1, 4f
    lbu   t1, 0(s0)             # s0 = gp-0x2f7, the official "calculator on the screen" flag
    bnez  t1, ret_kn_done
4:  mv    a0, s1
    call  fw_host
    li    a0, 12                # 12 ms between press and release, so the computer sees both
    call  fw_delay
    li    a0, 0
    call  fw_host
    j     ret_kn_done
5:  mv    a0, s1                # screen: the press frame now, then clear
    call  kn_fwd
    call  fw_fwdrel
    j     ret_kn_done

# kn_mode: a0 = 1 in computer mode, 0 in screen mode (keymap layer 5, row 7, col 0)
kn_mode:
    addi  sp, sp, -48
    sw    ra, 44(sp)
    mv    a0, sp
    li    a1, 0
    li    a2, 32
    call  fw_memset
    li    t0, 0x04              # dynamic keymap get keycode: 04 layer row col -> ... hi lo
    sb    t0, 0(sp)
    li    t0, 5
    sb    t0, 1(sp)
    li    t0, 7
    sb    t0, 2(sp)
    sb    zero, 3(sp)
    mv    a0, sp
    li    a1, 32
    li    a2, 0
    call  fw_via
    lbu   t0, 4(sp)
    lbu   t1, 5(sp)
    or    a0, t0, t1
    snez  a0, a0
    lw    ra, 44(sp)
    addi  sp, sp, 48
    ret

# kn_set: a0 = 1 computer mode (keycode 0x0001), 0 screen mode (0x0000); saved by the keyboard's keymap code
kn_set:
    addi  sp, sp, -48
    sw    ra, 44(sp)
    sw    a0, 40(sp)
    mv    a0, sp
    li    a1, 0
    li    a2, 32
    call  fw_memset
    li    t0, 0x05              # dynamic keymap set keycode: 05 layer row col hi lo
    sb    t0, 0(sp)
    li    t0, 5
    sb    t0, 1(sp)
    li    t0, 7
    sb    t0, 2(sp)
    sb    zero, 3(sp)
    sb    zero, 4(sp)
    lw    t0, 40(sp)
    sb    t0, 5(sp)
    mv    a0, sp
    li    a1, 32
    li    a2, 0
    call  fw_via
    lw    ra, 44(sp)
    addi  sp, sp, 48
    ret

# kn_fwd: a0 = consumer usage -> the screen, as 0x24952 would send it but WITHOUT its "send keys to the screen" gate
# (gp-0x230 bit 0x100 = the official typed-keys setting): in screen mode the knob and Calc always reach the screen.
# Same encoding (kept at gp-0x25c for 0x249c4's release mark), same value builder 0x24874, same sender 0x247aa(0x3a, v).
kn_fwd:
    addi  sp, sp, -16
    sw    ra, 12(sp)
    slli  t0, a0, 2
    li    t1, 0xc00
    and   t0, t0, t1
    andi  t1, a0, 0xff
    or    t0, t0, t1
    ori   t0, t0, 0x100
    slli  t0, t0, 16
    srli  t0, t0, 16
    sh    t0, -0x25c(gp)
    mv    a0, t0
    call  fw_fwdval
    mv    a1, a0
    li    a0, 0x3a
    call  fw_scrtx
    lw    ra, 12(sp)
    addi  sp, sp, 16
    ret

# ---- v4 (screen-keys-knob-bt): keep searching on Bluetooth.
# When the radio's advertising time runs out, the keyboard's GAP callback (0x27e36, state "waiting", opcode 4 "end
# discoverable") calls 0x27c28(1) at 0x28042 to advertise again. For a PAIRED slot that works and it searches forever;
# for a slot with NO pairing yet (pairing mode, waiting for a new computer) 0x27c28 refuses ("disable adv") and the
# keyboard goes quiet until someone presses Fn + Z / X / C again. bt_retry replaces that `jal 0x27c28`: it does the
# original call, then, only in Bluetooth mode on slot 1-3 with no pairing, presses Fn + Z / X / C for 300 ms through
# the virtual keys above - the same tap a hand gives (short tap on an unpaired slot = pairing mode again). Never more
# than once per 5 s. Nothing else changes: paired slots, USB and 2.4G keep the official behaviour.
# State at BTS = 0x2001F030 (same never-addressed RAM as VK / KN): +0 magic 'BTRY', +4 time of the last tap (ms).
    .equ  BTS, 0x2001F030
    .equ  BTMAGIC, 0x59525442
    .globl bt_retry
bt_retry:                       # a0 = 1 (advertise), from 0x28042
    addi  sp, sp, -32
    sw    ra, 28(sp)
    call  fw_advset             # what 0x28042 did: 0x27c28(1)
    li    t0, 0x20001110        # work mode: 3 = Bluetooth
    lbu   t1, 0(t0)
    li    t2, 3
    bne   t1, t2, 9f
    li    t0, 0x20007b3c        # the GAP code's current slot (1-6; this keyboard has 1-3)
    lw    t1, 0(t0)
    addi  t2, t1, -1
    li    t3, 3
    bgeu  t2, t3, 9f
    li    t0, 0x2000226a        # bond bits, bit n-1 = slot n paired (what 0x27bba reads)
    lbu   t3, 0(t0)
    srl   t3, t3, t2
    andi  t3, t3, 1
    bnez  t3, 9f                # paired: the keyboard already searches again by itself
    sw    t1, 24(sp)
    call  fw_now
    li    t0, BTS
    lw    t1, 0(t0)
    li    t2, BTMAGIC
    bne   t1, t2, 1f
    lw    t1, 4(t0)
    sub   t1, a0, t1
    li    t2, 5000
    bltu  t1, t2, 9f            # tapped less than 5 s ago
1:  sw    a0, 4(t0)
    li    t1, BTMAGIC
    sw    t1, 0(t0)
    li    t1, 0xf1              # vk_request packet at sp+4: F1 2 (5,10) (4,slot) 3  = Fn + Z/X/C for 300 ms
    sb    t1, 4(sp)
    li    t1, 2
    sb    t1, 5(sp)
    li    t1, 5
    sb    t1, 6(sp)
    li    t1, 10
    sb    t1, 7(sp)
    li    t1, 4
    sb    t1, 8(sp)
    lw    t1, 24(sp)
    sb    t1, 9(sp)
    li    t1, 3
    sb    t1, 10(sp)
    call  vk_request
9:  lw    ra, 28(sp)
    addi  sp, sp, 32
    ret
