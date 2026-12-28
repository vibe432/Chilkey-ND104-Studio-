# ND104 keyboard firmware V3.0.14 - "screen bridge" (configurator commands from the screen).
# The screen sends   A5 3C 00 len <VIA packet (<= 32 bytes)> chk   over the internal link (UART1).
# The keyboard runs it through its own VIA/configurator handler (0x22BF0 with "don't send" = 0), exactly as if
# it had come over USB, and answers the screen with   A5 3D 00 20 <32-byte reply> chk.
# (A different command byte for answers: the screen acknowledges every frame with the same command byte, so an
# answer sent as 0x3C would come back as a new request and loop forever. 0x3D acks fall to the default path.)
# Hooked into the screen-frame handler at 0x24200 (j bridge_entry). Only the official routines are called.
# Refuses command 0x0B (jump to update mode) so the screen can never put the keyboard into update mode.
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
    lbu   a4, 4(sp)             # never "jump to bootloader" from the screen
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
