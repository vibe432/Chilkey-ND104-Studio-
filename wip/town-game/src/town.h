/* Tiny Town <-> screen firmware contract (must match the copy in firmware-wip/nowplaying_patch.c, TG_API). */
#ifndef TOWN_H
#define TOWN_H
typedef unsigned char u8; typedef signed char s8; typedef unsigned short u16; typedef short s16;
typedef unsigned int u32; typedef int s32;
#define TG_MAGIC 0x4E574F54u            /* "TOWN" */
#define TG_API   1
#define SW 320
#define SH 172
typedef struct { u32 api; u32 (*now)(void); void *(*alloc)(u32); void (*free)(void *); u32 accent; } tg_svc_t;
typedef struct {
    u32 magic, api, size, sum, state_size;       /* size + sum filled in by tools/build.py */
    void (*init)(const tg_svc_t *, void *st);
    void (*frame)(const tg_svc_t *, void *st, u16 *px, u32 dt_ms);
    void (*key)(const tg_svc_t *, void *st, u32 code);
    u32 reloc_at, reloc_n;                       /* (game-private) the .rd pointer list: offset from the header, count */
} tg_head_t;
/* key codes as the firmware forwards them */
#define K_TYPED   0x40000u
#define K_RIGHT   (K_TYPED | 0x4F)
#define K_LEFT    (K_TYPED | 0x50)
#define K_DOWN    (K_TYPED | 0x51)
#define K_UP      (K_TYPED | 0x52)
#define K_ENTER   (K_TYPED | 0x28)
#define K_KNOB_R  0xE9
#define K_KNOB_L  0xEA
#define K_PRESS   0xE2
#define K_CALC    0x92
#endif
