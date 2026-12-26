@ Entry points named in the header: set r9 (the game's GOT copy in RAM, kept in the first word of its state) and go on.
    .syntax unified
    .thumb
    .text
    .global tg_init_e, tg_frame_e, tg_key_e
    .thumb_func
tg_init_e:                      @ (svc, st)
    push {r4, r5, r6, r7, r8, r9, r10, r11, ip, lr}
    mov r4, r0
    mov r5, r1
    bl tg_setup                 @ copies .rd into RAM, returns the GOT address (also stored at st[0])
    cbz r0, 1f
    mov r9, r0
    mov r0, r4
    mov r1, r5
    bl game_init
1:  pop {r4, r5, r6, r7, r8, r9, r10, r11, ip, pc}
    .thumb_func
tg_frame_e:                     @ (svc, st, px, dt)
    push {r4, r5, r6, r7, r8, r9, r10, r11, ip, lr}
    ldr r4, [r1]
    cbz r4, 1f
    mov r9, r4
    bl game_frame
1:  pop {r4, r5, r6, r7, r8, r9, r10, r11, ip, pc}
    .thumb_func
tg_key_e:                       @ (svc, st, code)
    push {r4, r5, r6, r7, r8, r9, r10, r11, ip, lr}
    ldr r4, [r1]
    cbz r4, 1f
    mov r9, r4
    bl game_key
1:  pop {r4, r5, r6, r7, r8, r9, r10, r11, ip, pc}
