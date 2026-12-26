/*
 * ND104 screen firmware patch: dark mode, 7-day forecast on the weather page,
 * Spotify-style "now playing" page with album art.
 *
 * Target: ND104_SCREEN_MCU_CF_320_172_V1.0.0_20260305.bin (screen V1.2.2, 12h/°F).
 * Every address below was read from that exact build; build_patch.py refuses
 * any other input file. Notes: ~/nd104/docs/screen-firmware-notes.md
 *
 * nw_color swaps the stock colours for a dark theme. The weather page is
 * re-laid-out (nw_setup_hook) to make room for a 7-day forecast strip.
 * One extra LVGL screen sits between weather and image in the page cycle:
 *   clock(0) -> weather(1) -> NOW PLAYING -> image(2) -> gif(3) -> clock
 * The stock page counter (0x200036AD) never leaves 0..3; we keep our own state.
 *
 * Protocol (keyboard frame A5 3B 00 len payload chk, payload <= 19 bytes):
 *   01 field offset data...   write text into the staging buffer
 *                             (field 0 = title, 1 = artist, 2 = forecast location)
 *   02                        commit text (title/artist/location)
 *   03                        clear now playing (nothing playing)
 *   04 playing pos_hi pos_lo dur_hi dur_lo
 *                             playback state; position/duration in seconds
 *   05 day icon hi_hi hi_lo lo_hi lo_lo precip name...
 *                             one forecast day (0..6); temps signed 16-bit, already
 *                             in display units; precip %; name up to 5 chars
 *   06                        commit forecast
 *   07 w h                    album art: start a w x h (<= 120) RGB565 image
 *   08 off2 off1 off0 data... album art: bytes at offset (big payloads: screen USB)
 *   09                        album art: show it
 *   0A                        album art: hide it
 *   0B what                   query: 0 -> E0|page (0 stock, 1 now playing),
 *                             1 -> last key code, 2 -> key counter
 *   0C sel                    control highlight: 0 prev, 1 play/pause, 2 next, FF none
 * Reply status: FE ok, FD bad request.
 * Forecast icons: 0 sun, 1 mostly cloudy, 2 partly cloudy, 3 cloudy, 4 rain,
 *                 5 snow, 6 clear night, 7 cloudy night, 8 fog, 9 thunder.
 *
 * Threading: nw_cmd runs in the command task and only writes nw_t data;
 * LVGL is only touched from nw_key (page key handler) and nw_tick (10 ms GUI timer).
 */
/* Build options (set by build_patch.py) */
#ifndef NW_SPOTIFY
#define NW_SPOTIFY 1      /* now playing page in the page cycle */
#endif
#ifndef NW_POMODORO
#define NW_POMODORO 1
#endif
#ifndef NW_WIFI
#define NW_WIFI 1
#endif
#ifndef NW_NOTES
#define NW_NOTES 1
#endif
#ifndef NW_DRIVES
#define NW_DRIVES 1
#endif
#ifndef NW_PET
#define NW_PET 1
#endif
#ifndef NW_CLK_MASK
#define NW_CLK_MASK 1     /* clock styles built in: bit 0 Classic (always), 1 Nixie, 2 Flip, 3 Retro LCD, 4 Pixel, 5 Candy, 6 (removed), 7 Doodle, 8 Binary, 9 (removed), 10 (removed), 11 Dot matrix, 12 60s, 13 70s, 14 80s, 15 90s, 16 Melt, 17 Kaleidoscope, 18 Op-art, 19 3D blocks, 20 Lava lamp, 21 Seasons, 22 Space, 23 Angel numbers, 24 Balloons, 25 Neon sign, 26 Stained glass, 27 Kawaii gamer, 28 Cat clock, 29 Circuit board, 30 Sky writer */
#endif
#define CK_NOW (NW->clk_still ? NW->clk_still_t : UPTIME_MS)   /* the faces' own clock: held still when motion is off */
#define CLK_ON(n) ((NW_CLK_MASK >> (n)) & 1)   /* style n built in (a constant, so unticked styles' code drops out) */
#ifndef NW_CLK_DEFAULT
#define NW_CLK_DEFAULT 0  /* the style the clock starts in (until the PC sets another) */
#endif
#ifndef NW_RADAR
#define NW_RADAR 1
#endif
#ifndef NW_TANK
#define NW_TANK 1
#endif
#ifndef NW_SETTINGS
#define NW_SETTINGS 1
#endif
#ifndef NW_TOWN
#define NW_TOWN 1          /* Tiny Town: the life-sim game, its program + pictures in the external flash (GIF space) */
#endif
#ifndef NW_DVD
#define NW_DVD 1           /* the bouncing DVD logo: a screensaver, and a game (press the knob as it hits a corner) */
#endif
#ifndef NW_BREAKOUT
#define NW_BREAKOUT NW_PET
#endif
#ifndef NW_APP_MASK
#define NW_APP_MASK 0xFF   /* one bit per app screen: moon, crypto, agenda, typing, clipboard, dice, visualizer, notifications */
#endif
#ifndef NW_APPS
#define NW_APPS (NW_APP_MASK != 0)   /* the app screens share their drawing code */
#define NW_DICE ((NW_APP_MASK >> 5) & 1)   /* the dice run on the screen itself (no PC) */
#define APP_DICE 5
#define NW_TYPING ((NW_APP_MASK >> 3) & 1)   /* typing stats counted and drawn by the screen itself */
#define APP_TYPING 3
#endif
#ifndef NW_VIZ
#define NW_VIZ 1           /* music visualizer inside the Apps page */
#endif
#ifndef NW_LIGHT
#define NW_LIGHT 0         /* light theme for ND104's own pages (the stock pages follow the theme too) */
#endif
#ifndef NW_ORDER           /* knob cycle order, set in ND104 Studio (codes: see CYCLE below) */
#define NW_ORDER 0x10, 0x11, 1, 2, 6, 4, 3, 5, 7, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x12, 0x13, 8
#endif
#ifndef NW_STOCK
#define NW_STOCK 0xF      /* stock pages in the cycle: bit0 clock, bit1 weather, bit2 image, bit3 gif */
#endif
#ifndef NW_HIDE_VOLUME
#define NW_HIDE_VOLUME 1  /* don't pop up the typing visualiser for the volume knob */
#endif
#ifndef NW_SYSTEM
#define NW_SYSTEM 1       /* CPU / RAM page after Now playing */
#endif
#ifndef NW_UNIT_F
#define NW_UNIT_F 1       /* temperature unit shown on our pages */
#endif
#ifndef NW_FORECAST
#define NW_FORECAST 1     /* 7-day strip on the weather page (0 = original layout) */
#endif

typedef unsigned char u8;
typedef signed short s16;
typedef unsigned short u16;
typedef unsigned int u32;
typedef signed int s32;
typedef short lv_coord_t;
typedef void lv_obj_t;

/* picture groups are only linked in when their feature is: Now Playing buttons, Pomodoro digits, Notes checkboxes,
   Forecast weather icons (asset() never unpacks a missing one) */
#define AZ_NP(x) (NW_SPOTIFY ? (x) : 0)
#define AZ_PM(x) 0           /* the old Pomodoro digit pictures: the page is a scene now (2026-12-21) */
#define AZ_NT(x) (NW_NOTES ? (x) : 0)
#define AZ_WX(x) (NW_FORECAST ? (x) : 0)
#include "assets.h"   /* pre-rendered buttons, weather icons, digits (gen_assets.py, compressed by compress_assets.py) */
static const u32 *asset(u32 id);

#define FN(addr, ret, args) ((ret(*) args)((addr) | 1))

/* LVGL 8.3 functions inside the stock firmware */
#define lv_obj_create          FN(0x2F408, lv_obj_t *, (lv_obj_t *))
#define lv_scr_act             FN(0x35898, lv_obj_t *, (void))
#define lv_scr_load            FN(0x358A4, void, (lv_obj_t *))
#define lv_label_create        FN(0x2BDD0, lv_obj_t *, (lv_obj_t *))
#define lv_label_set_text      FN(0x2D460, void, (lv_obj_t *, const char *))
#define lv_label_set_text_fmt  FN(0x2D614, void, (lv_obj_t *, const char *, ...))
#define lv_label_set_long_mode FN(0x2D324, void, (lv_obj_t *, u8))
#define lv_obj_set_pos         FN(0x34800, void, (lv_obj_t *, lv_coord_t, lv_coord_t))
#define lv_obj_set_size        FN(0x34A20, void, (lv_obj_t *, lv_coord_t, lv_coord_t))
/* our pages pick colours through col(): dark palette as written, or its light twin (NW_LIGHT) */
#define lv_color_hex(c)        nw_col(c)
#define style_bg_color         FN(0x34E34, void, (lv_obj_t *, u16, u32))
#define style_bg_opa           FN(0x34E54, void, (lv_obj_t *, u32, u32))
#define style_border_width     FN(0x34E64, void, (lv_obj_t *, u32, u32))
#define style_radius           FN(0x34EE4, void, (lv_obj_t *, u32, u32))
#define style_pad_top          FN(0x34ED4, void, (lv_obj_t *, u32, u32))
#define style_pad_bottom       FN(0x34EA4, void, (lv_obj_t *, u32, u32))
#define style_pad_left         FN(0x34EB4, void, (lv_obj_t *, u32, u32))
#define style_pad_right        FN(0x34EC4, void, (lv_obj_t *, u32, u32))
#define style_shadow_width     FN(0x34EF4, void, (lv_obj_t *, u32, u32))
#define style_text_color       FN(0x34F14, void, (lv_obj_t *, u16, u32))
#define style_text_font        FN(0x34F24, void, (lv_obj_t *, const void *, u32))
#define style_text_align       FN(0x34F04, void, (lv_obj_t *, u32, u32))
#define style_text_opa         FN(0x34F54, void, (lv_obj_t *, u32, u32))

/* Stock functions whose call sites we take over */
#define orig_page_key          FN(0x20C14, void, (u32))
#define orig_weather_tick      FN(0x3FC34, void, (void *))
#define orig_page_switch       FN(0x480F4, void, (u32))
#define orig_setup_tail        FN(0x1494C, void, (void *))
#define lv_img_create          FN(0x2A34C, lv_obj_t *, (lv_obj_t *))
#define lv_img_set_src         FN(0x2B588, void, (lv_obj_t *, const void *))
#define lv_mem_alloc           FN(0x2D960, void *, (u32))
#define lv_obj_invalidate      FN(0x32F08, void, (lv_obj_t *))
#define lv_obj_invalidate_area FN(0x33028, void, (lv_obj_t *, const s16 *))   /* (obj, x1 y1 x2 y2 on the screen) */
/* lv_obj_set_local_style_prop(obj, prop, value, selector): the stock setters all call it; for props it has no setter
   for (LVGL 8.3: 71 image recolour, 72 its opacity) */
#define lv_set_style_prop      FN(0x347D8, void, (lv_obj_t *, u32, u32, u32))
#define STYLE_IMG_RECOLOR      71
#define STYLE_IMG_RECOLOR_OPA  72
#define lv_mem_free_fn         FN(0x2DC24, void, (void *))
#define send_reply             FN(0x40F80, u32, (u32, const void *, u32))   /* A5 cmd len data.. chk, to the asking link */

/* lv_ui fields of the stock weather screen */
#define UI_OBJ(ui, off)        (*(lv_obj_t **)((u8 *)(ui) + (off)))
#define W_SCREEN   0x48
#define W_TEMP     0x50
#define W_DOTS     0x58
#define W_MINMAX   0x5C
#define W_DATE     0x60
#define W_ICON     0x64

#define PAGE_COUNTER (*(volatile u8 *)0x200036AD)
#define PAGE_WEATHER 1
#define KEY_PREV(k)  ((k) == 0x11 || (k) == 0x14)
#define KEY_NEXT(k)  ((k) == 0x12 || (k) == 0x13)

#define FONT_BOLD_12    ((const void *)0x50D04)
#define FONT_REGULAR_17 ((const void *)0x50DAC)
#define FONT_REGULAR_21 ((const void *)0x50DC4)

/* LVGL 8.3 constants */
#define LONG_DOT              1
#define LONG_SCROLL_CIRCULAR  3
#define LONG_CLIP             4
#define ALIGN_LEFT            1
#define ALIGN_CENTER          2
#define ALIGN_RIGHT           3

/* Palette */
#define C_BG      0x121212
#define C_TILE    0x282828
#define C_WHITE   0xFFFFFF
#define C_GREY    0xB3B3B3
#define C_DIM     0x6A6A6A
#define C_GREEN   0x1ED760
/* the master accent (keyboard Settings / Studio; the PC sends it with command 29): buttons, selections, highlights.
   Spotify keeps its own green; colours that mean something (levels, health) don't change. */
#define C_ACCENT  (NW->accent ? NW->accent : C_GREEN)
#define C_SPOTIFY C_GREEN   /* the Spotify page keeps Spotify's own green, whatever the accent */
#define C_TRACK   0x4D4D4D
#define C_SUN     0xFFC83D
#define C_RAIN    0x4FA3FF
#define C_RTRACK  0x2A2A2A
#define C_ORANGE  0xFF9F43
#define C_RED     0xFF4D4F

/* Pages we add */
#define VP_NONE      0
#define VP_NOWPLAY   1
#define VP_SYSTEM    2
#define VP_POMO      3
#define VP_WIFI      4
#define VP_NOTES     5
#define VP_DRIVES    6
#define VP_PET       7
#define VP_SETTINGS  8
#define VP_BREAK     9      /* block breaker: opened from the Pet page, not in the knob cycle */
#define VP_APPS      10     /* shared page for PC-fed apps */
#define VP_GAME      11     /* pet games' screen (opened from the Pet page, not in the knob cycle) */
#define VP_TANK      12     /* the fish tank */
#define VP_RADAR     13     /* weather radar (drawn by the PC as a scene) */
#define VP_DVD       14     /* the bouncing DVD logo (screensaver + corner game), run by the screen itself */
#define VP_TOWN      15     /* Tiny Town (the game runs from the external flash; was the retired car stereo number) */
#define VP_COUNT     15
#define VZ_W   ((s32)NW->vz_pw)         /* full screen 320x172 when memory allows, else the 300x100 strip */
#define VZ_H   ((s32)NW->vz_ph)
#define BK_W   300
#define BK_H   140
#define BK_COLS 10
#define BK_ROWS 5
#define TX_PAGES     8      /* text pages: wifi, notes, storage, pet, settings, apps, game, tank */
#define ST_ROWS      6
#define PET_SLOTS    48     /* pictures uploaded by the PC: 0-7 pet, 8-9 apps (moon, dice), 10-15 game pictures, 16-47 fish tank */
#define PET_BIG      10     /* slots 0-9 hold up to 80x80, 10-15 up to 40x40 */
#define PET_MAXPX    (80 * 80)
#define PET_SMALLPX  (40 * 40)
#define SLOT_MAX(sl) ((sl) == 9 ? 320 * 172 : (sl) < PET_BIG || (sl) >= 16 ? PET_MAXPX : PET_SMALLPX)   /* slot 9: a full-screen picture (radar map), sent small and shown bigger */
#define TX_FIELDS    13
#define DR_ROWS      3
#define TX_LEN       40
#define NT_LINES     6

/* System page: CPU history is one picture we draw into (one object, not 37) */
#define HIST_N   37
#define HIST_W   296
#define HIST_H   58

/* Now playing layout */
#define ART_X   14
#define ART_Y   26
#define ART_S   120
#define EQ_N    5
#define EQ_W    10
#define EQ_GAP  6
#define EQ_BASE (ART_Y + 96)
#define RX      146
#define RW      160
#define BAR_Y   102
#define BAR_H   4

/* Forecast strip on the weather page */
#define F_DAYS   7
#define F_COLW   45
#define F_X0     2
#define F_LINE_Y 120
#define F_NAME_Y 123
#define F_ICON_Y 137
#define F_ICON_S 18
#define F_TEMP_Y 156
#define F_SW     (F_DAYS * F_COLW)                         /* the strip picture */
#define F_SH     (F_TEMP_Y + 15 - F_NAME_Y)

/* Album art */
#define ART_MAX  120

/* Transport controls (prev, play/pause, next) */
#define CTL_N    8          /* shuffle, prev, play/pause, next, volume; DJ, like, playlists (top right) */
#define PL_VIS   3          /* rows on screen */
#define PL_ROWS  6          /* staged texts: 0-2 titles, 3-5 subtitles */
#define PL_LEN   40
#define PL_SLOTS 12         /* playlist covers kept on the screen */
#define PL_CS    40         /* cover size */
#define CTL_Y    131
#define C_ICON   0x010101   /* near black: 0x000000 is remapped to white by nw_color */

#define NW_MAGIC  0x4E574839u /* "NWH9": fresh boots detected from the display driver */
#define EQ_FRAME_MS 1000     /* equaliser step: every frame is a full-page redraw on this screen */
#define PROGRESS_MS 2000     /* progress bar + times update interval */
/* stopwatch / flight recorder in external RAM (survives restarts), read by `nd104.py crashlog`:
 * [0] 'DIAG' [1] starts [5] heartbeat [8] uptime at last key [9] key -> next tick (ms)
 * [10] longest stall since that key [11] longest stall overall [13] longest time in our tick code */
#define DIAG ((volatile u32 *)0x801FFF00)
#define DIAG_MAGIC 0x47414944u
/* crash record (48 bytes after DIAG, external RAM: survives the restart that follows a crash), read by
   `nd104.py crashlog` (query 11, codes 0xC8..0xF7): 'FLT1' pc lr xpsr sp CFSR HFSR MMFAR BFAR exception count,
   or 'WDG1' ... count task-name-pointer for a task-watchdog restart */
#define CRASH ((volatile u32 *)0x801FFF50)
/* where the GUI thread is (crash log "last step"); after the first minute also the longest stretch between two steps
   (DIAG[4] ms, query 0x80+16) and the step it started at (DIAG[7], query 0x80+28): 9 -> 90 = LVGL drawing the screen */
#define CRUMB(n) do { u32 t_ = UPTIME_MS; if (t_ > 60000 && t_ - DIAG[3] > DIAG[4] && t_ - DIAG[3] < 60000) { DIAG[4] = t_ - DIAG[3]; DIAG[7] = DIAG[2]; } \
                      DIAG[3] = t_; DIAG[6] = DIAG[2]; DIAG[2] = (n); } while (0)
#define NW_LEN    48
#define NW_FIELDS 3
#define TICK_MS   10          /* nw_tick runs from a 10 ms LVGL timer */

typedef struct {
    s16 hi, lo;
    u8 icon, precip, valid, pad;
    char name[8];
} fday_t;

typedef struct { void *l; u32 key[2]; char txt[40]; } sc_lbl_t;

/* Lives in RAM the stock firmware never touches (0x20001130-0x20001FFF). */
typedef struct {
    u32 magic;
    volatile u32 seq;        /* bumped by every text commit/clear */
    u32 shown;
    u32 active;              /* VP_* page on display */
    volatile u32 kq_w;       /* knob/Calc queue, written by the 0x3A stub (fixed offsets 16/20): count of codes put in */
    volatile u32 kq[8];      /* consumer codes 0x01E9 right, 0x01EA left, 0x01E2 press, 0x0592 Calc */
    u32 home;                /* VP_* page the user chose; survives pop-ups (volume etc.) */
    u32 layout;              /* sizeof(nw_t) when this memory was set up: a different firmware layout = start fresh */
    u16 build_ms[16];        /* how long each page took to build (query 0x60 + page, in 16 ms steps) */
    lv_obj_t *scr[VP_COUNT + 1];

    /* now playing */
    lv_obj_t *label[2], *np, *fill, *t_pos, *t_dur, *eq[EQ_N];
    volatile u32 pstate_seq;
    u32 pstate_shown;
    volatile u32 playing;
    volatile u32 pos_ms;     /* advanced locally while playing */
    volatile u32 dur_ms;
    u32 last_sec;
    u32 eq_ms;

    /* forecast strip (lives on the stock weather screen) */
    volatile u32 fseq;
    u32 fshown;
    lv_obj_t *f_screen;      /* weather screen the strip belongs to */
    lv_obj_t *f_img;         /* the strip: one picture (29 objects took ~1 s to make on each visit) */
    u8 *f_px;                /* its pixels, 3 bytes each (colour + alpha); kept between visits */
    u32 f_dsc[3], f_acc;

    /* album art: two RGB565 buffers in the LVGL heap, written by commands, shown by the GUI */
    u8 *art_buf[2];
    u32 art_dsc[2][3];       /* lv_img_dsc_t: header, data_size, data */
    volatile u32 art_w, art_h, art_back, art_front, art_on;
    volatile u32 art_seq;
    u32 art_shown;
    lv_obj_t *art;
    u32 art_tried;

    /* diagnostics */
    volatile u32 last_key, key_count;
    volatile u32 seen_uptime;    /* uptime at the last tick: much lower now = the screen restarted */

    /* transport controls */
    lv_obj_t *ctl[CTL_N];
    const void *ctl_src[CTL_N];   /* picture shown on each button */
    volatile u32 shuffle, volmode, volume;   /* op 0E: Spotify shuffle, knob volume mode, volume % */
    volatile u32 liked, vol_locked;
    /* playlist picker (op 13): an overlay on the Now playing page, rows written by the PC */
    char pl_stage[PL_ROWS][PL_LEN];
    char pl_live[PL_ROWS][PL_LEN];
    volatile u32 pl_sel, pl_on, pl_seq;
    u32 pl_shown, pl_was_on;
    lv_obj_t *pl_box, *pl_hl, *pl_row[PL_VIS], *pl_sub[PL_VIS], *pl_img[PL_VIS], *pl_ph[PL_VIS];
    volatile u8 pl_slot[PL_VIS];          /* cover slot per visible row, 0xFF = none */
    u8 *pl_buf;                           /* PL_SLOTS covers, allocated in the GUI thread on first use */
    volatile u32 pl_want_buf, pl_cover_seq;
    u32 pl_cover_shown;
    u32 pl_dsc[PL_SLOTS][3];

    /* pet games' screen (text page 6): title/score/lives, countdown bar, 3 pictures, big line, 4 choice tiles, pick bar */
    lv_obj_t *gm_title, *gm_score, *gm_lives, *gm_track, *gm_fill, *gm_pic[3], *gm_big, *gm_msg, *gm_tile[4], *gm_tlab[4];
    lv_obj_t *gm_bar, *gm_zone, *gm_mark, *gm_dial;
    u16 *gm_dial_px;                      /* safe dial, drawn here and turned with the knob */
    u32 gm_dial_dsc[3], gm_dial_pos;
    const void *gm_src[3];
    volatile u32 gm_open, gm_quit, gm_t_total, gm_t_start, gm_t_on;
    u32 gm_t_drawn, gm_fill_col;

    /* system page */
    volatile u8 cpu, ram;
    volatile s16 temp;
    volatile u16 ram_used, ram_total;   /* 0.1 GB */
    u8 hist[HIST_N];
    volatile u32 hist_head;
    u32 hist_drawn;
    volatile u32 sys_seq;
    u32 sys_shown, sys_force, cpu_col, ram_col;
    lv_obj_t *cpu_val, *cpu_tmp, *cpu_bar, *ram_val, *ram_txt, *ram_bar, *hist_img;
    u16 *hist_px;
    u32 hist_dsc[3];
    u32 prebuilt;
    volatile u32 sel;        /* highlighted control, 0xFF = none */
    volatile u32 ctl_seq;
    u32 ctl_shown;
    u32 ctl_playing;         /* play/pause icon state last drawn */
    fday_t fstage[F_DAYS];
    fday_t flive[F_DAYS];

    /* pomodoro: runs here on the screen, so it keeps going without the PC */
    volatile u32 pm_phase;       /* 0 ready, 1 focus, 2 short break, 3 long break */
    volatile u32 pm_running;
    volatile u32 pm_left;        /* ms left in the phase */
    volatile u32 pm_len;         /* ms the phase started with */
    volatile u32 pm_min[4];      /* minutes: [1] focus, [2] short break, [3] long break */
    volatile u32 pm_done;        /* focus sessions finished */
    volatile u32 pm_seq;         /* bumped by commands */
    u32 pm_shown, pm_last, pm_sec, pm_flash_end, pm_flash_col, pm_flash_on, pm_bg;
    lv_obj_t *pm_title, *pm_hint, *pm_fill, *pm_dig[5], *pm_dot[4];
    char pm_name[24];                     /* preset name shown while choosing (op 12/4) */

    /* text pages written by the PC (op 14): 0 = wifi, 1 = notes */
    char tx_stage[TX_PAGES][TX_FIELDS][TX_LEN];
    char tx_live[TX_PAGES][TX_FIELDS][TX_LEN];
    volatile u8 tx_num[TX_PAGES][8];
    volatile u32 tx_seq[TX_PAGES];
    u32 tx_shown[TX_PAGES];
    /* pet: sprites live in the LVGL heap, uploaded by the PC (op 15) */
    u8 *slot_mem[PET_SLOTS];              /* each picture at its real size, allocated when it's uploaded */
    u32 slot_cap[PET_SLOTS], slot_ver[PET_SLOTS];
    volatile u32 pet_seq;
    u32 pet_dsc[PET_SLOTS][3];
    volatile u8 pet_w[PET_SLOTS], pet_h[PET_SLOTS], pet_ok[PET_SLOTS], pet_k[PET_SLOTS];   /* k = shown k times bigger */
    u16 *view_px[3];                      /* enlarged copies of the pictures on screen right now (pixel art x2/x4) */
    u32 view_slot[3], view_ver[3], view_use[3], view_dsc[3][3], view_tick;
    u32 pet_shown, pet_frame, pet_ms;
    const void *pet_cur, *mess_cur;
    lv_obj_t *pet_img, *pet_mess, *pet_name, *pet_stage, *pet_msg, *pet_bar[4], *pet_tile[4], *pet_act[4];
    u32 pet_sel_drawn;
    /* block breaker: drawn into one picture so a frame costs a single redraw */
    u16 *bk_px;
    u32 bk_dsc[3];
    lv_obj_t *bk_img, *bk_score, *bk_msg;
    u8 bk_brick[BK_COLS * BK_ROWS];
    volatile s32 bk_move;              /* paddle steps from the knob (PC, op 16/1) */
    volatile u32 bk_launch, bk_quit, bk_start;
    u32 bk_state, bk_score_n, bk_lives, bk_left, bk_ms, bk_shown_score, bk_last;
    s32 bk_bx, bk_by, bk_vx, bk_vy, bk_px_x;   /* ball in 1/16 px, paddle x in px */
    /* apps page */
    lv_obj_t *ap_title, *ap_head, *ap_big, *ap_line[5], *ap_hl, *ap_foot, *ap_img, *vz_img;
    const void *ap_src;
    u32 ap_text_x, ap_hl_row;
    volatile u32 app_cur;                 /* which app screen is up (0-7); the PC asks with query 6 */
    u16 *vz_px;
    u32 vz_dsc[3];
    volatile u8 vz_h[16];
    volatile u32 vz_seq, vz_effect;
    u32 vz_shown, vz_on;
    u8 vz_peak[16];
    u32 vz_t, vz_last_e, vz_pw, vz_ph, vz_last_draw;
    lv_obj_t *vz_name;                    /* effect name, shown for 2 s after a change */
    u32 vz_name_until, vz_name_e, vz_loud_at, vz_quiet_shown;   /* silence: "Waiting for music" */
    /* fish tank: a full-screen picture the screen animates itself (only while it's showing) */
    lv_obj_t *tk_img, *tk_coins, *tk_food, *tk_msg, *tk_name, *tk_row[5], *tk_price[5], *tk_title, *tk_count;
    u8 tk_row_mode[5];
    lv_obj_t *tk_sign, *tk_bubble;                        /* the shop: its sign, the picked customer's speech bubble */
    s16 tk_cux[3]; u8 tk_cun;                             /* the shop: customers walking in from the door */
    u16 *tk_px;
    u32 tk_dsc[3], tk_last, tk_t, tk_rng, tk_menu_drawn, tk_dim;
    u8 tk_nfish, tk_fslot[12], tk_fspd[12], tk_fdepth[12], tk_fdir[12];
    s32 tk_fx[12], tk_fy[12], tk_fvx[12], tk_fty[12];
    u8 tk_nfood; s32 tk_foodx[10], tk_foody[10]; u32 tk_foodt[10];
    u8 tk_ndrop, tk_dslot[8], tk_dx[8];
    u8 tk_ndec, tk_cslot[14], tk_cx[14], tk_bubbler;
    s16 tk_bx[14], tk_by[14];
    u32 asset_dsc[A_COUNT][3];            /* built-in pictures, unpacked into graphics memory on first use */
    u32 dj, dj_shown;
    u32 accent;                           /* RGB of the master accent, 0 = not set yet (green) */
    u32 remote;                           /* remote control from the PC: 0x100|entry = go there, 0x201 next, 0x202 previous */                     /* Spotify DJ is playing: its button shows next to the heart */
    u32 guard_at;
    /* scenes: the PC sends a drawing list for the app screens; the screen draws it into a full-screen picture */
    lv_obj_t *sc_img, *sc_lbl[12];        /* the scene objects of the page showing it now (one of scv_*) */
    lv_obj_t *scv_img[VP_COUNT + 1], *scv_lbl[VP_COUNT + 1][12];   /* each page that can show a scene has its own */
    u32 sc_host;                          /* which page's objects sc_img / sc_lbl are */
    u16 *sc_px;                           /* pixels: inside sc_blk, right after its image descriptor */
    u8 clk_style, clk_hidden, clk_drawn;  /* clock page style (0 Classic), stock time text hidden, style last drawn */
    u8 clk_layout, clk_side, clk_os;      /* clock layout (0 Classic, 1 Big, 2 Banner), its side (0 left, 1 right), OS icon (0 Windows, 1 Linux, 2 Apple) */
    u8 clk_was_on, clk_os_shown;          /* the clock page was showing last tick; which OS picture is up */
    u32 clk_applied;                      /* the layout key last put on the page */
    u32 clk_anim_at, clk_phase;           /* the animated styles (psychedelic, op-art) redraw about once a second */
    u8 *clk_lava; char clk_lava_t[6];
    u8 clk_south;                         /* the seasons run the other way round (southern hemisphere) */
    lv_obj_t *clk_cap, *clk_caphost;      /* the Angel numbers face: its caption ("222 - balance") on the clock page */
    char clk_capt[24];                    /* the caption the last frame wanted ("" = none) */
    u8 bal_d[4], bal_old[4];              /* Balloons: the digit (+1) each balloon shows, and the one floating away */
    u32 bal_at[4];                        /*   when it changed */
    u8 neo_d[4], neo_old[4];              /* Neon sign: the same for the tubes */
    u8 nix_d[4]; u32 nix_at[4];           /* Nixie: the digit (+1) each tube shows, when it changed (the roll) */
    char flp_cur[2][2], flp_old[2][2];    /* Flip clock: each card's two digits now and before the flip */
    u32 flp_at[2];                        /*   when each card started flipping */
    char sky_t[4]; u32 sky_at, sky_seen;  /* Sky writer: the digits being written, when the plane started, last drawn */
    u8 sky_new;                           /*   which digits it is (re)writing (bit per digit) */
    u32 neo_at[4], neo_on, neo_seen;      /*   when each changed; when the sign was switched on; when last drawn */     /* the lava lamp: the time's digits as a soft 180x64 field, and which time it is */
    char clk_ampm[3];                     /* "am"/"pm" last drawn into the style picture */
    lv_obj_t *clk_line, *clk_bullet, *clk_osimg;   /* our own bits on the stock clock page */
    u8 clk_prev, clk_pdrawn;              /* Settings: preview of style clk_prev-1 (0 = none); the one drawn */
    char clk_ptime[6];
    lv_obj_t *clk_pimg, *clk_phost;       /* the preview picture and the Settings screen it is on */
    char clk_time[6];                     /* the time last drawn ("08:36") */
    u32 *clk_blk;                         /* descriptor + 180x64 RGB565+A8 pixels, only while a style shows */
    u8 *clk_tmp;                          /* one digit's coverage + its blur */
    u8 trip_font;                         /* the font ck_trip draws with (0 = the heavy one, 4) */
    lv_obj_t *clk_img;
    u32 map_at;                           /* radar map picture (slot 9): last time a piece of it arrived */
    u32 *sc_blk;                          /* one block: descriptor (16 bytes) + pixels. LVGL remembers pictures by the
                                             descriptor's address, so a new block must never reuse an old descriptor */
    u32 sc_stage_len, sc_live_len, sc_seq, sc_shown, sc_app, sc_esc;
    u32 sc_rowsum[172];
    u32 dbg_t[4], dbg_op[14];
    sc_lbl_t sc_lm[12];                   /* what each scene label shows now (only changes go to LVGL) */                         /* (measuring: slowest scene draw ms, most rows repainted, slowest se_compose ms) */
    lv_obj_t *sc_src_set; u32 *sc_src_blk; u32 sc_full;   /* the picture the scene image shows now (0 = blank) */                   /* each scene row's fingerprint: only rows that changed are sent to the panel */
    u8 sc_stage[3000], sc_live[3000], sc_work[3000];   /* work: the GUI's own copy, so a frame arriving mid-draw can't tear it */
    u32 sc_work_len, sc_last_commit, sc_has_stars;      /* sc_last_commit: uptime of the last frame (curtains stay up while scenes arrive) */
    lv_obj_t *scv_curtain[VP_COUNT + 1];  /* a dark cover over the plain layout while the PC draws the page */
    u8 scv_curtain_on[VP_COUNT + 1];
    /* live view: the next finished frame, compressed, read by the computer in pieces */
    u8 *cap_buf;
    u32 cap_size, cap_len, cap_req, cap_ready, cap_w, cap_h, cap_last;                  /* abstract effects: frame counter, last effect drawn */
    u16 vz_pal[256];                      /* colour palette rebuilt every frame (hue cycles) */
    s16 st_x[48], st_y[48];               /* warp stars, 1/16 px from the centre */
    u8 st_s[48];
    lv_obj_t *st_hl, *st_lab[ST_ROWS], *st_val[ST_ROWS], *st_hint, *st_head;
    u32 st_hl_row;
    lv_obj_t *dr_name[DR_ROWS], *dr_free[DR_ROWS], *dr_health[DR_ROWS], *dr_track[DR_ROWS], *dr_fill[DR_ROWS], *dr_total;
    lv_obj_t *wf_state, *wf_ssid, *wf_bar[4], *wf_val[3], *wf_det[2];
    lv_obj_t *nt_tag, *nt_count, *nt_hl, *nt_line[NT_LINES], *nt_dot[NT_LINES];
    const void *nt_src[NT_LINES];
    u8 nt_mode[NT_LINES], nt_col[NT_LINES];
    const void *pm_src[5];

    char stage[NW_FIELDS][NW_LEN];
    char live[NW_FIELDS][NW_LEN];
    u32 se_seq, se_at, se_flip_at, se_tick;   /* Settings: text page drawn, last redraw, last front/back flip, light animation step */
    u8 se_back, se_drawn, se_prev;            /* showing the underside, scene up to date, clock preview it was drawn with */
    /* on-device Settings (knob + Calc, no PC): picked row, editing, "SAVED" shown since, Studio change to save at */
    u32 kq_r;
    u8 ds_row, ds_edit, ds_pad[2];
    u32 ds_hint_at, ds_dirty_at;
    /* keyboard bridge (keyboard firmware patch screen-bridge): VIA requests to the keyboard as A5 3C, answers A5 3D */
    u8 br_rx[32];                 /* last answer (written by the 0x3D stub, parser thread) */
    volatile u32 br_rx_seq;
    u32 br_seen, br_at;
    u8 br_tx[40];                 /* our own frame buffer (the stock one at 0x20006A8C is shared with replies) */
    u8 br_q6_unused[6][8], br_qn; /* (the old 6-slot queue's place, kept so the fields after it stay where tests look) */
    u8 br_busy, br_try, br_ok;    /* br_ok: 0 not known yet, 1 the keyboard answers, 2 it doesn't (stock firmware) */
    u8 kl[5];                     /* keyboard lighting: bright, effect, speed, hue, sat */
    u8 kl_known, br_was_on;
    char ds_pct[6];               /* "100%" text */
    u8 ds_opt, kb_sleep, kb_done; /* option picked on a keyboard row, keyboard sleep minutes (0 unknown), last action row done */
    u8 kb_knob;                   /* who gets the knob and Calc (screen-keys-knob keyboard): 0 unknown, 1 screen, 2 computer */
    u8 kb_bar[5], kb_bar_known;   /* light bar + side strips (VIA channel 2): bright, effect, speed, hue, sat; read from the keyboard */
    u32 kb_clr_at;                /* the borrowed key slot (kb_code) is emptied ~1 s after its press (0 = nothing to do) */
    u32 btn_acc;                  /* the accent the Spotify buttons were last painted with */
    u32 pm_acc;                   /* ... and the Pomodoro page */
    u32 acc_base;                 /* "Match clock" accent: the accent chosen before (used by faces without a colour of their own) */
    u8 acc_follow, acc_for;       /* accent follows the clock face; the face (+1) it was last set for (0 = set it again) */
    u8 acc_pick, acc_pad;         /* "Match colour": which of the face's colours (0 = its main one; Settings > Match colour steps it) */
    char acc_txt[8];              /* its value as shown ("2 of 4") */
    u8 clk_still, clk_still_pad[3]; /* the faces hold still (Settings > Clock motion, Studio's tick box; saved with the clock) */
    u32 clk_still_t;              /* the moment they hold at */
    u8 dd_d[4];                   /* Doodle: the digits drawn (+1), to scribble a new one in */
    u32 dd_at[4];
    u8 br_q[16][8];               /* bridge requests waiting (<= 8 bytes each; Settings asks for ~11 when it opens) */
    char ds_name[20];             /* the light-bar effect's name with its number ("Rainbow swirl 6"); ds_pct is only 6 */
    u32 os_dsc[4][3];             /* the clock's Linux / Apple icons (normal, Win-locked), unpacked when first shown */
    u8 kp[16];                    /* knob / Calc for the PC's pages (query 0x54): 1 right, 2 left, 3 press, 4 Calc */
    u32 kp_w, kp_r;
    u32 calc_acc;                 /* the accent Chilkey's calculator keys were last tinted with */
    u32 type_acc;                 /* the accent Chilkey's typed-keys pop-up was last tinted with (0 = not yet) */
    /* (a retired screen's state: kept so the layout of this memory, and what it holds across an update, stays the same) */
    lv_obj_t *cs_img, *cs_name;
    u16 *cs_px;
    u8 *cs_fb, *cs_buf;
    u32 cs_dsc[3], cs_data, cs_at, cs_clip_at, cs_name_until, cs_pos, cs_loops;
    u16 cs_n, cs_clip, cs_frame, cs_w, cs_h, cs_frames, cs_ms, cs_oh, cs_pal[4];
    u8 cs_state, cs_paused;
    u32 cs_dbg[6];                /* (checking) area start, area size, header bytes 0-3, 4-7, frames, where CSV1 was looked for */
    /* the DVD page: logo picture + where it is (1/256 px), speed (1/256 px per ms), mode 0 menu 1 game 2 watch 3 over */
    lv_obj_t *dv_img, *dv_hud, *dv_msg, *dv_box, *dv_row[2], *dv_title;
    u32 dv_acc;                   /* the accent the page's text was last coloured with */
    u8 *dv_px;
    u32 dv_dsc[3];
    s32 dv_x, dv_y, dv_vx, dv_vy;
    u32 dv_t, dv_corner_at, dv_press_at, dv_msg_until, dv_speed;
    u16 dv_score, dv_best, dv_corners, dv_px_x, dv_px_y;
    u8 dv_mode, dv_sel, dv_lives, dv_hue, dv_since, dv_shown_hue, dv_drawn;
    /* the "syncing" card shown on a PC-drawn page until its first drawing arrives (instead of a dark screen) */
    lv_obj_t *sy_title[VP_COUNT + 1], *sy_sub[VP_COUNT + 1], *sy_hint[VP_COUNT + 1], *sy_track[VP_COUNT + 1], *sy_bar[VP_COUNT + 1];
    u32 sy_at;
    u8 sy_on[VP_COUNT + 1], sy_step, sy_app;
    u32 pc_at;                    /* uptime of the last command from the PC (any link): it's there, drawings will come */
    /* pages the screen runs itself (no PC): Pomodoro's timer list, the dice, typing stats */
    u8 pm_pick, sb_pad[3];
    u32 sb_at;                    /* scene being composed: bytes so far */
    u32 dc_at, dc_drawn, dc_seed; /* dice: roll started (ms, 0 = none yet), last frame drawn, random state */
    u8 dc_mode, dc_res, dc_fresh, ty_hour;
    u32 ty_last, ty_at, ty_today, ty_drawn, ty_key_at;
    u32 br_poll_at;               /* Settings: last time the keyboard's lighting was read again (Fn-key changes show up) */
    /* dice lists typed on the keyboard, saved in the screen's flash (DS_ADDR + 0x100) exactly as laid out here */
    u32 dc_magic;                 /* DC_MAGIC once the lists are set up */
    u8 dc_n[2], dc_len, dc_q;     /* entries in each list (saved); letters typed, an 8-ball question is shown (not used saved) */
    char dc_list[2][8][16];       /* [0] picker choices, [1] bottle players */
    char dc_line[24];             /* the line being typed (picker / bottle entry, or the 8-ball question) */   /* typing: key counter last seen (DIAG[18]), last sample, keys today, last frame */
    u8 ty_sec[60], ty_best, ty_pos, ty_mpos, ty_secs;   /* keys each second (last minute), best WPM today, ring positions, seconds this minute */
    u16 ty_min[12], ty_macc;      /* keys in each of the last 12 minutes, this minute so far */
    /* Tiny Town: page objects, the picture block (descriptor + 320x172 pixels), the game's own memory */
    lv_obj_t *tg_img, *tg_msg;
    u32 tg_svc[5];                /* the services handed to the game (a tg_svc_t) */
    u32 *tg_blk;
    void *tg_st;
    u32 tg_t, tg_rowsum[172];
    u8 tg_state, tg_full, tg_pad[2];   /* 0 not checked, 1 running, 2 no game in the flash, 3 out of memory */
   /* mode 0 d6 1 d20 2 coin 3 8-ball 4 bottle 5 picker; result; nothing rolled yet */
} nw_t;

/* External RAM (PSRAM) above everything the firmware uses (its zero-init ends at 0x801EA9A4).
 * Internal RAM 0x20001130-0x20001FFF looked unused but is not safe (shared with the firmware). */
#define NW ((nw_t *)0x801F0000)
#if NW_SETTINGS
static void ds_load(void);
#endif
static void clk_still_set(u32 on)                     /* faces animated (0) or held still (1): held at a moment where every face looks finished (always built: the PC sets it too) */
{
    if (on && !NW->clk_still) NW->clk_still_t = 20000;
    if ((u32)NW->clk_still != (on & 1)) NW->clk_drawn = 0xFF;   /* redraw */
    NW->clk_still = (u8)(on & 1);
}
/* the accent colours (same list and order as Studio's Look -> Accent and the engine's ACCENTS) */
static const u32 DS_ACCENTS[8] = {0xA78BFA, 0x22C55E, 0x38BDF8, 0xF472B6, 0xFB923C, 0x2DD4BF, 0xF87171, 0xFACC15};
#define UPTIME_MS (*(volatile u32 *)0x20002B0C)   /* firmware millisecond counter */
_Static_assert(__builtin_offsetof(nw_t, magic) == 0 && __builtin_offsetof(nw_t, active) == 12, "the assembly stubs read these at fixed offsets");
_Static_assert(__builtin_offsetof(nw_t, kq_w) == 16 && __builtin_offsetof(nw_t, kq) == 20, "the 0x3A stub queues knob codes here");
_Static_assert(sizeof(nw_t) <= 0xF000, "nw_t must fit in 0x801F0000-0x801FEFFF");

static u32 page_enabled(u32 vp)
{
    return (vp == VP_NOWPLAY && NW_SPOTIFY) || (vp == VP_SYSTEM && NW_SYSTEM) || (vp == VP_POMO && NW_POMODORO)
        || (vp == VP_WIFI && NW_WIFI) || (vp == VP_NOTES && NW_NOTES) || (vp == VP_DRIVES && NW_DRIVES)
        || (vp == VP_PET && NW_PET) || (vp == VP_SETTINGS && NW_SETTINGS) || (vp == VP_APPS && NW_APPS)
        || (vp == VP_TANK && NW_TANK) || (vp == VP_RADAR && NW_RADAR) || (vp == VP_DVD && NW_DVD) || (vp == VP_TOWN && NW_TOWN);
}

static u32 next_page(u32 vp)   /* next enabled page after vp, 0 = none (back to stock) */
{
    for (vp++; vp <= VP_COUNT; vp++)
        if (page_enabled(vp)) return vp;
    return VP_NONE;
}

static u32 prev_page(u32 vp)   /* previous enabled page before vp, 0 = none */
{
    while (vp-- > 1)
        if (page_enabled(vp)) return vp;
    return VP_NONE;
}

/* The whole cycle in order. Entries: 0x10|n = stock page n, otherwise one of ours. */
/* Entries: 0x10|n stock page n, 0x20|k app screen k (all drawn by the Apps page), otherwise one of ours. */
static const u8 CYCLE[] = {NW_ORDER};

#define CYCLE_N (sizeof(CYCLE))

static void scene_host(lv_obj_t *s, u32 vp);

/* the tile colour with pct % of the accent mixed in: a highlight that matches the accent */
static u32 accent_tint(u32 pct)
{
    u32 a = C_ACCENT, t = C_TILE, out = 0, sh;
    for (sh = 0; sh < 24; sh += 8) {
        u32 x = (a >> sh) & 255, y = (t >> sh) & 255;
        out |= ((y * (100 - pct) + x * pct) / 100) << sh;
    }
    return out;
}

static u32 cycle_enabled(u32 e)
{
    if ((e & 0xF0) == 0x20) return (NW_APP_MASK >> (e & 7)) & 1;
    return e & 0x10 ? (NW_STOCK >> (e & 0x0F)) & 1 : page_enabled(e);
}

static void nw_copy(void *dst, const void *src, u32 n)
{
    volatile u8 *d = (volatile u8 *)dst;
    const volatile u8 *s = (const volatile u8 *)src;
    while (n--) *d++ = *s++;
}

static void nw_zero(void *p, u32 n)
{
    volatile u8 *b = (volatile u8 *)p;
    while (n--) *b++ = 0;
}

static void nw_flush(void *drv, const s16 *area, const u16 *px);
#define DRV_WORD0   (*(volatile u32 *)0x20002168)        /* display driver (internal RAM: set up afresh at every boot) */
#define DRV_FLUSH   (*(volatile u32 *)(0x20002168 + 0x14))
#define DRV_STOCK   0x15A5Du                              /* its stock flush routine; we put ours there once per boot */

static void nw_init(void)
{
    /* External RAM keeps its contents across restarts: if the uptime went back by
       more than 2 s, this is a new boot and every stored object pointer is stale. */
    u32 seen = NW->seen_uptime;              /* read first: anything read later is newer */
    u32 now = UPTIME_MS;
    if (NW->magic == NW_MAGIC && now + 2000 < seen)
        NW->magic = 0;
    /* the surest sign of a new boot: the display driver still has its stock flush routine (it is rebuilt at every
       boot, and we swap ours in right below). The uptime test above misses it when the last run froze early. */
    if (NW->magic == NW_MAGIC && DRV_WORD0 == 0x00AC0140u && DRV_FLUSH == DRV_STOCK)
        NW->magic = 0;
    /* a firmware with a different memory layout left this RAM behind: nothing in it can be trusted */
    if (NW->magic == NW_MAGIC && NW->layout != sizeof(nw_t))
        NW->magic = 0;
    if (NW->magic != NW_MAGIC) {
        if (DIAG[0] != DIAG_MAGIC) { nw_zero((void *)DIAG, 72); DIAG[0] = DIAG_MAGIC; }
        DIAG[1]++;
        nw_zero(NW, sizeof(nw_t));
        NW->sel = 0xFF;
        NW->pm_min[1] = 25; NW->pm_min[2] = 5; NW->pm_min[3] = 15;
        NW->pm_left = NW->pm_len = 25 * 60000u;
        NW->clk_style = (NW_CLK_MASK >> NW_CLK_DEFAULT) & 1 ? NW_CLK_DEFAULT : 0;
#if NW_SETTINGS
        ds_load();                                        /* what was chosen on the screen (or sent by Studio) last time */
#endif
        NW->seen_uptime = now;
        NW->layout = sizeof(nw_t);
        NW->magic = NW_MAGIC;
        if (DRV_WORD0 == 0x00AC0140u && DRV_FLUSH == DRV_STOCK) DRV_FLUSH = (u32)nw_flush;   /* marks this boot as seen */
    }
}

/* A big buffer only if 64 KB of graphics memory stays free afterwards: when LVGL itself runs out of
   memory it stops dead (the screen "freezes"), so our optional pictures must never take its last bytes. */
#define GFX_RESERVE (64 * 1024)
/* Largest graphics-memory block that could be handed out now, in 4 KB steps (binary search, freed again). */
static u32 gfx_free_4k(void)
{
    u32 lo = 0, hi = 249;                                 /* up to 996 KB; 0xFA+ are status codes */
    while (lo < hi) {
        u32 mid = (lo + hi + 1) / 2;
        void *t = lv_mem_alloc(mid * 4096);
        if (t) { lv_mem_free_fn(t); lo = mid; } else hi = mid - 1;
    }
    return lo;
}

/* Unpack built-in picture `id` (colour plane, then alpha plane, both run-length) on first use. */
static const u8 *unrle(const u8 *z, u8 *dst, u32 count, u32 unit)
{
    u32 done = 0, k;
    while (done < count) {
        u32 t = *z++;
        if (t < 0x80) {
            for (; t + 1 && done < count; t--, done++) for (k = 0; k < unit; k++) dst[done * 3 + k] = z[k];
            z += unit;
        } else {
            for (t -= 0x7F; t && done < count; t--, done++, z += unit) for (k = 0; k < unit; k++) dst[done * 3 + k] = z[k];
        }
    }
    return z;
}

/* 16-level values packed as nibble runs (00LLLLLL L+1 zeros, 01LLLLLL L+1 fifteens, 1LLLLLLL L+1 nibbles follow)
   into every third byte of dst */
static void nib_dec(const u8 *z, u8 *dst, u32 m)
{
    u32 done = 0, i, t;
    while (done < m) {
        t = *z++;
        if (t < 0x80) { u8 v = t & 0x40 ? 15 : 0; for (t = (t & 0x3F) + 1; t && done < m; t--) dst[3 * done++] = v; }
        else { for (i = 0, t = (t & 0x7F) + 1; i < t; i++) if (done < m) dst[3 * done++] = (u8)(i & 1 ? z[i >> 1] & 15 : z[i >> 1] >> 4);
               z += (t + 1) >> 1; }
    }
}

static u16 nw_col(u32 c);
/* a Spotify button into buf (m pixels): circle colour -> ink colour by the icon's share; Spotify's green parts stay
   Spotify green (the user's choice: the Spotify page doesn't follow the accent) */
static void btn_paint(u32 id, u8 *buf, u32 m)
{
    u32 cc = BTN_C[id] & 0xFFFF, ci = BTN_C[id] >> 16, i, a = nw_col(C_SPOTIFY);
    if (cc == 0x1EAC) cc = a;
    if (ci == 0x1EAC) ci = a;
    nib_dec(BTN_T[id], buf + 2, m);
    for (i = 0; i < m; i++) {
        u32 t = buf[i * 3 + 2], v;
        v = (((cc >> 11) * (15 - t) + (ci >> 11) * t + 7) / 15) << 11
          | ((((cc >> 5) & 63) * (15 - t) + ((ci >> 5) & 63) * t + 7) / 15) << 5
          | (((cc & 31) * (15 - t) + (ci & 31) * t + 7) / 15);
        buf[i * 3] = (u8)v; buf[i * 3 + 1] = (u8)(v >> 8);
    }
    nib_dec(BTN_D[id], buf + 2, m);                       /* the circle's outline */
    for (i = 0; i < m; i++) buf[i * 3 + 2] *= 17;
}
static const u32 *asset(u32 id)
{
    static const u32 none[3] = {5u | (1u << 10) | (1u << 21), 3u, 0u};
    u32 *d = NW->asset_dsc[id];
    if (!ASSET_Z[id]) return none;                        /* its feature isn't built in */
    if (!d[2] && (ASSET_RC[id] >> 30)) {                  /* drawn from 16-level shapes (compress_assets.py) */
        u32 hdr = ASSET_HDR[id], m = ((hdr >> 10) & 0x7FF) * (hdr >> 21), i;
        u8 *buf = lv_mem_alloc(m * 3);
        if (!buf) return none;
        if (ASSET_RC[id] >> 31) {                         /* white with soft edges */
            nib_dec(ASSET_Z[id], buf + 2, m);
            for (i = 0; i < m; i++) { buf[i * 3] = buf[i * 3 + 1] = 0xFF; buf[i * 3 + 2] *= 17; }
        } else btn_paint(id, buf, m);                     /* a Spotify button */
        d[0] = hdr; d[1] = m * 3; d[2] = (u32)buf;
        return d;
    }
    if (!d[2]) {
        u32 hdr = ASSET_HDR[id], n = ((hdr >> 10) & 0x7FF) * (hdr >> 21);
        u8 *buf = lv_mem_alloc(n * 3);
        const u8 *z;
        if (!buf) return none;
        z = unrle(ASSET_Z[id], buf, n, 2);                /* colours into bytes 0-1 of each pixel */
        unrle(z, buf + 2, n, 1);                          /* alpha into byte 2 */
        d[0] = hdr; d[1] = n * 3; d[2] = (u32)buf;
    }
    return d;
}

static void *safe_alloc(u32 n)
{
    void *probe = lv_mem_alloc(n + GFX_RESERVE);
    if (!probe) return 0;
    lv_mem_free_fn(probe);
    return lv_mem_alloc(n);
}

/* ---- live view -------------------------------------------------------------------------------
 * The display driver (lv_disp_drv_t at 0x20002168, full_refresh with two full-screen buffers) hands
 * every finished 320x172 frame to flush_cb (0x15A5D, field +0x14). We sit in front of it: when the
 * computer asks for a picture, the next frame is run-length compressed into cap_buf (or every second
 * pixel when it doesn't fit), then the stock flush goes on. Format: byte t < 0x80 = run of t+1 copies
 * of the next pixel; t >= 0x80 = t-0x7F literal pixels follow (pixels 2 bytes, as in the frame).
 */
#define DISP_DRV      ((volatile u32 *)0x20002168)
#define STOCK_FLUSH   0x15A5Du
typedef void (*flush_fn)(void *, const s16 *, const u16 *);

static inline u16 cap_px(const u16 *src, u32 k, u32 w, u32 step)
{
    return step == 1 ? src[k] : src[(k / w) * step * 320 + (k % w) * step];
}

static u32 cap_rle(const u16 *src, u32 w, u32 h, u32 step, u8 *dst, u32 max)
{
    u32 o = 0, n = w * h, i = 0, r, l;
    while (i < n) {
        u16 c = cap_px(src, i, w, step);
        r = 1;
        while (i + r < n && r < 128 && cap_px(src, i + r, w, step) == c) r++;
        if (r >= 2) {                                     /* run */
            if (o + 3 > max) return 0;
            dst[o++] = (u8)(r - 1); dst[o++] = (u8)c; dst[o++] = (u8)(c >> 8);
            i += r;
            continue;
        }
        l = 1;                                            /* literals until the next run starts */
        while (i + l < n && l < 128 && !(i + l + 1 < n && cap_px(src, i + l, w, step) == cap_px(src, i + l + 1, w, step))) l++;
        if (o + 1 + l * 2 > max) return 0;
        dst[o++] = (u8)(0x7F + l);
        for (r = 0; r < l; r++) { u16 v = cap_px(src, i + r, w, step); dst[o++] = (u8)v; dst[o++] = (u8)(v >> 8); }
        i += l;
    }
    return o;
}

static void nw_flush(void *drv, const s16 *area, const u16 *px)
{
    if (NW->magic == NW_MAGIC && NW->cap_req && NW->cap_buf && area[0] == 0 && area[1] == 0 && area[2] == 319 && area[3] == 171) {
        u32 len = cap_rle(px, 320, 172, 1, NW->cap_buf, NW->cap_size);
        NW->cap_w = 320; NW->cap_h = 172;
        if (!len) { len = cap_rle(px, 160, 86, 2, NW->cap_buf, NW->cap_size); NW->cap_w = 160; NW->cap_h = 86; }
        NW->cap_len = len;
        NW->cap_req = 0;
        NW->cap_ready = 1;
    }
    ((flush_fn)STOCK_FLUSH)(drv, area, px);
}

static void cap_hook(void)                                /* (re)install after every boot; internal RAM is wiped */
{
    if (DISP_DRV[0] == 0x00AC0140u && DISP_DRV[5] == STOCK_FLUSH) DISP_DRV[5] = (u32)nw_flush;
    if (NW->cap_buf && (u32)(UPTIME_MS - NW->cap_last) > 15000) {   /* live view closed: memory back */
        lv_mem_free_fn(NW->cap_buf);
        NW->cap_buf = 0; NW->cap_req = 0; NW->cap_ready = 0;
    }
}

static u32 cap_cmd(const u8 *p, u32 len)
{
    NW->cap_last = UPTIME_MS;
    if (len < 2) return 0xFD;
    if (p[1] == 0) {                                      /* take the next frame */
        if (DISP_DRV[5] != (u32)nw_flush) return 0xFB;    /* driver not as expected: no live view */
        if (!NW->cap_buf) {
            NW->cap_size = 72 * 1024;
            NW->cap_buf = safe_alloc(NW->cap_size);
            if (!NW->cap_buf) { NW->cap_size = 36 * 1024; NW->cap_buf = safe_alloc(NW->cap_size); }
            if (!NW->cap_buf) return 0xFA;                /* no memory right now */
        }
        NW->cap_ready = 0; NW->cap_req = 1;
        lv_obj_invalidate(lv_scr_act());                  /* draw a frame now, even on a still screen */
        return 0xFE;
    }
    if (p[1] == 1) return NW->cap_ready ? 1 : 0;          /* ready? */
    if (p[1] == 2) {                                      /* info: len(4) w(2) h(2) */
        u8 r[8];
        r[0] = (u8)NW->cap_len; r[1] = (u8)(NW->cap_len >> 8); r[2] = (u8)(NW->cap_len >> 16); r[3] = 1;   /* 1 = pieces with their offset (6) */
        r[4] = (u8)NW->cap_w; r[5] = (u8)(NW->cap_w >> 8); r[6] = (u8)NW->cap_h; r[7] = 0;
        send_reply(0x7B, r, 8);
        return 0x1FF;                                     /* our reply is the only one (see nw_cmd_stub) */
    }
    if ((p[1] == 3 || p[1] == 5) && len >= 5 && NW->cap_ready && NW->cap_buf) {   /* piece at offset: 3 = 8-bit bytes, 5 = 7-bit (never A5) */
        u32 off = p[1] == 5 ? (u32)p[2] << 14 | (u32)p[3] << 7 | p[4] : (u32)p[2] << 16 | (u32)p[3] << 8 | p[4], n;
        if (off >= NW->cap_len) return 0xFD;
        n = NW->cap_len - off; if (n > 56) n = 56;        /* one USB packet: the screen doesn't queue them */
        send_reply(0x7B, NW->cap_buf + off, n);
        return 0x1FF;
    }
    if (p[1] == 6 && len >= 5 && NW->cap_ready && NW->cap_buf) {   /* like 5, but the reply starts with the offset: a late reply can't be mistaken */
        u8 r[56];
        u32 off = (u32)p[2] << 14 | (u32)p[3] << 7 | p[4], n, k;
        if (off >= NW->cap_len) return 0xFD;
        n = NW->cap_len - off; if (n > 53) n = 53;
        r[0] = p[2]; r[1] = p[3]; r[2] = p[4];
        for (k = 0; k < n; k++) r[3 + k] = NW->cap_buf[off + k];
        send_reply(0x7B, r, n + 3);
        return 0x1FF;
    }
    if (p[1] == 4 && NW->cap_buf) { lv_mem_free_fn(NW->cap_buf); NW->cap_buf = 0; NW->cap_ready = 0; NW->cap_req = 0; return 0xFE; }
    return 0xFD;
}

#if NW_SETTINGS
static void kb_link(u32 v);
#endif
/* Called from the command dispatcher (via nw_cmd_stub). Returns the reply status. */
u32 nw_cmd(const u8 *p, u32 len)
{
    u32 i;
    /* just after start-up, before the display is up, the fresh-boot check can't run yet; anything stored now would
       be wiped when it does (the PC thinks it was sent: e.g. the song title went missing). "Busy": send it again. */
    if (DRV_WORD0 != 0x00AC0140u && UPTIME_MS < 15000) return 0xFA;
    nw_init();
    NW->pc_at = UPTIME_MS | 1;
    if (len < 1) return 0xFD;
    switch (p[0]) {
    case 1: { /* 01 field offset data... */
        u32 field, off;
        if (len < 3) return 0xFD;
        field = p[1];
        off = p[2];
        if (field >= NW_FIELDS || off >= NW_LEN - 1) return 0xFD;
        for (i = 3; i < len && off < NW_LEN - 1; i++, off++)
            NW->stage[field][off] = (char)p[i];
        NW->stage[field][off] = 0;
        return 0xFE;
    }
    case 2: /* commit text */
        nw_copy(NW->live, NW->stage, sizeof(NW->live));
        NW->seq++;
        return 0xFE;
    case 3: /* clear now playing (keeps the forecast location) */
        nw_zero(NW->stage, 2 * NW_LEN);
        nw_zero(NW->live, 2 * NW_LEN);
        NW->playing = 0;
        NW->pos_ms = 0;
        NW->dur_ms = 0;
        NW->seq++;
        NW->pstate_seq++;
        return 0xFE;
    case 4: /* 04 playing pos_hi pos_lo dur_hi dur_lo */
        if (len < 6) return 0xFD;
        NW->playing = p[1] ? 1 : 0;
        NW->pos_ms = ((u32)p[2] << 8 | p[3]) * 1000u;
        NW->dur_ms = ((u32)p[4] << 8 | p[5]) * 1000u;
        NW->pstate_seq++;
        return 0xFE;
    case 5: { /* 05 day icon hi_hi hi_lo lo_hi lo_lo precip name... */
        fday_t *d;
        if (len < 8 || p[1] >= F_DAYS) return 0xFD;
        d = &NW->fstage[p[1]];
        d->icon = p[2] <= 9 ? p[2] : 0;
        d->hi = (s16)((u16)p[3] << 8 | p[4]);
        d->lo = (s16)((u16)p[5] << 8 | p[6]);
        d->precip = p[7] <= 100 ? p[7] : 100;
        for (i = 0; i < sizeof(d->name) - 1 && 8 + i < len; i++)
            d->name[i] = (char)p[8 + i];
        d->name[i] = 0;
        d->valid = 1;
        return 0xFE;
    }
    case 6: /* commit forecast */
        nw_copy(NW->flive, NW->fstage, sizeof(NW->flive));
        NW->fseq++;
        return 0xFE;
    case 7: /* 07 w h: start album art */
        if (len < 3 || !p[1] || !p[2] || p[1] > ART_MAX || p[2] > ART_MAX) return 0xFD;
        if (!NW->art_buf[0] || !NW->art_buf[1]) return 0xFD;     /* buffers not ready yet */
        NW->art_back = NW->art_front ^ 1;
        NW->art_w = p[1];
        NW->art_h = p[2];
        return 0xFE;
    case 8: { /* 08 off2 off1 off0 data... */
        u32 off, n = NW->art_w * NW->art_h * 2;
        u8 *dst = NW->art_buf[NW->art_back & 1];
        if (len < 5 || !dst) return 0xFD;
        off = (u32)p[1] << 16 | (u32)p[2] << 8 | p[3];
        if (off > n || len - 4 > n - off) return 0xFD;
        for (i = 4; i < len; i++) dst[off + i - 4] = p[i];
        return 0xFE;
    }
    case 9: { /* show album art */
        u32 b = NW->art_back & 1;
        if (!NW->art_w || !NW->art_buf[b]) return 0xFD;
        NW->art_dsc[b][0] = 4u | (NW->art_w << 10) | (NW->art_h << 21);   /* CF_TRUE_COLOR */
        NW->art_dsc[b][1] = NW->art_w * NW->art_h * 2;
        NW->art_dsc[b][2] = (u32)NW->art_buf[b];
        NW->art_front = b;
        NW->art_on = 1;
        NW->art_seq++;
        return 0xFE;
    }
    case 10: /* hide album art */
        NW->art_on = 0;
        NW->art_seq++;
        return 0xFE;
    case 14: /* 0E flags volume: bit0 shuffle on, bit1 knob in volume mode, bit2 liked, bit3 volume locked, bit4 Spotify DJ; volume 0..100 */
        if (len < 3) return 0xFD;
        NW->shuffle = p[1] & 1;
        NW->volmode = (p[1] >> 1) & 1;
        NW->liked = (p[1] >> 2) & 1;
        NW->vol_locked = (p[1] >> 3) & 1;
        NW->dj = (p[1] >> 4) & 1;
        NW->volume = p[2] <= 100 ? p[2] : 100;
        NW->ctl_seq++;
        NW->pstate_seq++;            /* refresh the label and the bar */
        return 0xFE;
    case 23: /* 17 visualizer frame: effect h0..h15 (0-100) */
        if (len < 18) return 0xFD;
        {
            u32 k;
            u32 loud = 0;
            NW->vz_effect = p[1];
            for (k = 0; k < 16; k++) { NW->vz_h[k] = p[2 + k] > 100 ? 100 : p[2 + k]; if (NW->vz_h[k] > 3) loud = 1; }
            if (loud) NW->vz_loud_at = UPTIME_MS;
            NW->vz_seq++;
        }
        return 0xFE;
    case 26: /* 1A fish tank: 1 n (slot speed depth)*n fish | 2 n food | 3 n (slot x/2)*n finds | 4 n (slot x/2)*n decor (back to front) | 5 bubbler_x/2 */
        if (!NW_TANK || len < 3) return 0xFD;
        {
            u32 n = p[2], i;
            if (p[1] == 1) {
                if (n > 12 || len < 3 + n * 3) return 0xFD;
                for (i = 0; i < n; i++) {
                    if (i >= NW->tk_nfish || NW->tk_fslot[i] != p[3 + i * 3]) {   /* new fish: somewhere in the tank */
                        NW->tk_rng = NW->tk_rng * 1103515245u + 12345u + i;
                        NW->tk_fx[i] = (s32)(30 + (NW->tk_rng >> 8) % 250) << 4;
                        NW->tk_fy[i] = NW->tk_fty[i] = (s32)(40 + (NW->tk_rng >> 4) % 80) << 4;
                        NW->tk_fvx[i] = (NW->tk_rng & 1) ? 8 : -8;
                    }
                    NW->tk_fslot[i] = p[3 + i * 3]; NW->tk_fspd[i] = p[4 + i * 3]; NW->tk_fdepth[i] = p[5 + i * 3];
                }
                NW->tk_nfish = (u8)n;
                return 0xFE;
            }
            if (p[1] == 2) {
                for (i = 0; i < n && NW->tk_nfood < 10; i++) {
                    NW->tk_rng = NW->tk_rng * 1103515245u + 12345u;
                    NW->tk_foodx[NW->tk_nfood] = (s32)(50 + (NW->tk_rng >> 8) % 220) << 4;
                    NW->tk_foody[NW->tk_nfood] = (s32)(4 + i * 3) << 4;
                    NW->tk_foodt[NW->tk_nfood] = 0;
                    NW->tk_nfood++;
                }
                return 0xFE;
            }
            if (p[1] == 3 || p[1] == 4) {
                u8 *sl = p[1] == 3 ? NW->tk_dslot : NW->tk_cslot, *xs = p[1] == 3 ? NW->tk_dx : NW->tk_cx;
                if (n > (p[1] == 3 ? 8u : 14u) || len < 3 + n * 2) return 0xFD;
                for (i = 0; i < n; i++) { sl[i] = p[3 + i * 2]; xs[i] = p[4 + i * 2]; }
                if (p[1] == 3) NW->tk_ndrop = (u8)n; else NW->tk_ndec = (u8)n;
                return 0xFE;
            }
            if (p[1] == 5) { NW->tk_bubbler = p[2]; return 0xFE; }
        }
        return 0xFD;
    case 33: /* 21 knob / Calc code as if from the keyboard (lo hi), for the PC's remote control: 01E9 right, 01EA left,
                01E2 press, 0592 Calc. Marked (bit 16) so Settings knows it didn't come through the keyboard. */
        if (len < 3) return 0xFD;
        NW->kq[NW->kq_w & 7] = (u32)p[1] | (u32)p[2] << 8 | 0x10000u;
        NW->kq_w++;
        return 0xFE;
#if NW_SETTINGS
    case 34: /* 22 keyboard connection, for the PC (Studio "Pair over Bluetooth"): 0-3 pair Bluetooth 1-3 / 2.4G (held),
                0x10 + n switch to USB, Bluetooth 1-3, 2.4G. Needs the screen-keys keyboard firmware (the bridge). */
        if (len < 2 || (p[1] & 15) > 4 || NW->br_ok != 1) return 0xFD;
        kb_link(p[1]);
        return 0xFE;
#endif
    case 32: /* 20 Settings: preview clock style n at the top of the Settings screen (FF = none) */
        if (len < 2) return 0xFD;
        NW->clk_prev = p[1] <= 30 ? (u8)(p[1] + 1) : 0;
        return 0xFE;
    case 30: /* 1E clock style: n (0 Classic, 1 Nixie, 2 Flip ...) [layout side os]; a style that isn't built in shows Classic */
        if (len < 2 || p[1] > 30) return 0xFD;
        NW->clk_style = p[1];
        if (len >= 5) { NW->clk_layout = p[2] < 3 ? p[2] : 0; NW->clk_side = p[3] & 1; NW->clk_os = p[4] < 3 ? p[4] : 0; }
        if (len >= 6) { NW->clk_south = p[5] & 1; clk_still_set((p[5] >> 1) & 1); }   /* southern hemisphere (Seasons flips the year); bit 1: faces hold still */
        NW->ds_dirty_at = UPTIME_MS | 1;                  /* keep it in the screen's flash (saved when things are quiet) */
        return (NW_CLK_MASK >> p[1]) & 1 ? 0xFE : 0xFC;
    case 29: /* 1D master accent: r g b (buttons, selections, highlights everywhere but Spotify) */
        if (len < 4) return 0xFD;
        {
            u32 c = (u32)p[1] << 16 | (u32)p[2] << 8 | p[3];
            if (NW->acc_follow) { NW->acc_base = c; NW->acc_for = 0; }   /* "Match clock" on: the face keeps the colour */
            else if (c != NW->accent) {
                NW->accent = c;
                NW->tx_shown[1]--; NW->tx_shown[4]--;     /* Notes and Settings redraw with it */
                NW->ds_dirty_at = UPTIME_MS | 1;
            }
        }
        return 0xFE;
    case 28: /* 1C remote control: 0 entry (go to that page, if it is on) | 1 next page | 2 previous page */
        if (len < 2) return 0xFD;
        if (p[1] == 0 && len >= 3) { if (!cycle_enabled(p[2])) return 0xFC; NW->remote = 0x100 | p[2]; return 0xFE; }
        if (p[1] == 1 || p[1] == 2) { NW->remote = 0x200 | p[1]; return 0xFE; }
        return 0xFD;
    case 27: /* 1B scene: 0 begin | 1 len bytes.. (A4 00 = A4, A4 01 = A5) | 2 app (commit: show it) */
        if (len < 2) return 0xFD;
        if (p[1] == 0) { NW->sc_stage_len = 0; NW->sc_esc = 0; return 0xFE; }
        if (p[1] == 1 && len >= 3) {
            u32 k, n = p[2];
            if (len < 3 + n) return 0xFD;
            for (k = 0; k < n; k++) {
                u8 b = p[3 + k];
                if (NW->sc_esc) { b = b ? 0xA5 : 0xA4; NW->sc_esc = 0; }
                else if (b == 0xA4) { NW->sc_esc = 1; continue; }
                if (NW->sc_stage_len >= sizeof(NW->sc_stage)) return 0xFD;
                NW->sc_stage[NW->sc_stage_len++] = b;
            }
            return 0xFE;
        }
        if (p[1] == 2 && len >= 3) {
            if (NW_SETTINGS && p[2] == (0x80 | VP_SETTINGS)) return 0xFE;   /* the screen draws Settings itself */
            if (NW_POMODORO && p[2] == (0x80 | VP_POMO)) return 0xFE;        /* ... and Pomodoro */
            if (NW_DICE && p[2] == APP_DICE) return 0xFE;                    /* ... and the dice */
            if (NW_TYPING && p[2] == APP_TYPING) return 0xFE;                /* ... and typing stats */
            nw_copy(NW->sc_live, NW->sc_stage, NW->sc_stage_len);
            NW->sc_live_len = NW->sc_stage_len;
            NW->sc_app = p[2];
            NW->sc_last_commit = UPTIME_MS;
            NW->sc_seq++;
            return 0xFE;
        }
        return 0xFD;
    case 25: /* 19 live view: 0 take | 1 ready? | 2 info | 3 off(3) piece | 4 done | 5 off(3 x 7 bits) piece */
        return cap_cmd(p, len);
    case 24: /* 18 game screen: 0 open | 1 back to the pet | 2 countdown ms_hi ms_lo | 3 countdown off | 4 query open */
        if (len < 2) return 0xFD;
        if (p[1] == 0) { NW->gm_open = 1; return 0xFE; }
        if (p[1] == 1) { NW->gm_quit = 1; return 0xFE; }
        if (p[1] == 2 && len >= 4) { NW->gm_t_total = (u32)p[2] << 8 | p[3]; NW->gm_t_start = UPTIME_MS; NW->gm_t_on = 1; return 0xFE; }
        if (p[1] == 3) { NW->gm_t_on = 0; return 0xFE; }
        if (p[1] == 4) return NW->active == VP_GAME;
        return 0xFD;
    case 22: /* 16 block breaker: 0 start | 1 move (s8) | 2 quit | 3 launch | 4 query state | 5 query score */
        if (len < 2) return 0xFD;
        if (p[1] == 0) { NW->bk_start = 1; return 0xFE; }
        if (p[1] == 1 && len >= 3) { NW->bk_move += (s32)(signed char)p[2]; return 0xFE; }
        if (p[1] == 2) { NW->bk_quit = 1; return 0xFE; }
        if (p[1] == 3) { NW->bk_launch = 1; return 0xFE; }
        if (p[1] == 4) return NW->bk_state | NW->bk_lives << 2 | (NW->active == VP_BREAK) << 4;
        if (p[1] == 5) return NW->bk_score_n;
        return 0xFD;
    case 21: /* 15 pictures: 0 slot w h [k] (begin; shown k times bigger) | 1 slot off_hi off_lo data | 2 slot (done) */
        if (len < 3 || p[2] >= PET_SLOTS) return 0xFD;
        if (p[2] == 9) NW->map_at = UPTIME_MS | 1;       /* the radar map is arriving: not to be freed now */
        if (p[1] == 0 && len >= 5 && p[3] && p[4]) {
            u32 sl = p[2], k = len >= 6 && p[5] >= 1 && p[5] <= 4 ? p[5] : 1, need = (u32)p[3] * p[4] * 2;
            if ((u32)p[3] * k * p[4] * k > SLOT_MAX(sl)) return 0xFD;
            NW->pet_ok[sl] = 0;
            if (NW->slot_cap[sl] < need) {                /* memory for exactly this picture */
                if (NW->slot_mem[sl]) lv_mem_free_fn(NW->slot_mem[sl]);
                NW->slot_mem[sl] = lv_mem_alloc(need);
                NW->slot_cap[sl] = NW->slot_mem[sl] ? need : 0;
                if (!NW->slot_mem[sl]) return 0xFA;
            }
            NW->pet_w[sl] = p[3];
            NW->pet_h[sl] = p[4];
            NW->pet_k[sl] = (u8)k;
            return 0xFE;
        }
        if (p[1] == 1 && len >= 6) {
            u32 off = (u32)p[3] << 8 | p[4], k;
            u8 *dst = NW->slot_mem[p[2]];
            if (!dst || off + (len - 5) > (u32)NW->pet_w[p[2]] * NW->pet_h[p[2]] * 2) return 0xFD;
            for (k = 5; k < len; k++) dst[off + k - 5] = p[k];
            return 0xFE;
        }
        if (p[1] == 2) {
            u32 sl = p[2];
            if (!NW->slot_mem[sl]) return 0xFD;
            NW->pet_dsc[sl][0] = 4u | ((u32)NW->pet_w[sl] << 10) | ((u32)NW->pet_h[sl] << 21);
            NW->pet_dsc[sl][1] = (u32)NW->pet_w[sl] * NW->pet_h[sl] * 2;
            NW->pet_dsc[sl][2] = (u32)NW->slot_mem[sl];
            NW->slot_ver[sl]++;
            NW->pet_ok[sl] = 1;
            NW->pet_seq++;
            return 0xFE;
        }
        return 0xFD;
    case 20: /* 14 text pages: page field off data (stage) | page FF n0 n1 n2 n3 (commit) */
        if (len < 3 || p[1] >= TX_PAGES) return 0xFD;
        if (p[2] == 0xFF) {
            u32 k;
            nw_copy(NW->tx_live[p[1]], NW->tx_stage[p[1]], sizeof(NW->tx_live[0]));
            for (k = 0; k < 8; k++) NW->tx_num[p[1]][k] = len > 3 + k ? p[3 + k] : 0;
            NW->tx_seq[p[1]]++;
            return 0xFE;
        }
        if (len >= 4 && p[2] < TX_FIELDS) {
            u32 off = p[3], k;
            char *d = NW->tx_stage[p[1]][p[2]];
            for (k = 4; k < len && off < TX_LEN - 1; k++, off++) d[off] = (char)p[k];
            if (off < TX_LEN) d[off] = 0;
            return 0xFE;
        }
        return 0xFD;
    case 19: /* 13 playlists: 0 row off text (stage) | 1 sel show (commit) */
        if (len >= 4 && p[1] == 0 && p[2] < PL_ROWS) {
            u32 row = p[2], off = p[3], k;
            for (k = 4; k < len && off < PL_LEN - 1; k++, off++)
                NW->pl_stage[row][off] = (char)p[k];
            if (off < PL_LEN) NW->pl_stage[row][off] = 0;
            return 0xFE;
        }
        if (len >= 4 && p[1] == 1) {        /* 1 sel show slot0 slot1 slot2 */
            u32 k;
            nw_copy(NW->pl_live, NW->pl_stage, sizeof(NW->pl_live));
            NW->pl_sel = p[2] < PL_VIS ? p[2] : 0;
            NW->pl_on = p[3] & 1;
            for (k = 0; k < PL_VIS; k++)
                NW->pl_slot[k] = len > 4 + k && p[4 + k] < PL_SLOTS ? p[4 + k] : 0xFF;
            if (NW->pl_on) NW->pl_want_buf = 1;
            NW->pl_seq++;
            return 0xFE;
        }
        if (len >= 6 && p[1] == 2 && p[2] < PL_SLOTS) {   /* 2 slot off_hi off_lo data: cover pixels */
            u32 off = (u32)p[3] << 8 | p[4], k;
            u8 *dst;
            NW->pl_want_buf = 1;
            if (!NW->pl_buf) return 0xFD;              /* not allocated yet: the PC retries */
            if (off + (len - 5) > PL_CS * PL_CS * 2) return 0xFD;
            dst = NW->pl_buf + p[2] * (PL_CS * PL_CS * 2) + off;
            for (k = 5; k < len; k++) *dst++ = p[k];
            return 0xFE;
        }
        if (len >= 3 && p[1] == 3 && p[2] < PL_SLOTS) {   /* 3 slot: cover complete */
            if (!NW->pl_buf) return 0xFD;
            /* format 6 = true colour with a see-through key (pure green): the PC's icons sit on any row colour
               with one picture each (album covers never hit that exact green) */
            NW->pl_dsc[p[2]][0] = 6u | ((u32)PL_CS << 10) | ((u32)PL_CS << 21);
            NW->pl_dsc[p[2]][1] = PL_CS * PL_CS * 2;
            NW->pl_dsc[p[2]][2] = (u32)(NW->pl_buf + p[2] * (PL_CS * PL_CS * 2));
            NW->pl_cover_seq++;
            return 0xFE;
        }
        return 0xFD;
    case 18: /* 12 pomodoro: 0 start/pause, 1 reset, 2 skip phase, 3 minutes focus short long */
        if (len < 2) return 0xFD;
        if (p[1] == 0) {
            if (NW->pm_phase == 0) { NW->pm_phase = 1; NW->pm_left = NW->pm_len = NW->pm_min[1] * 60000u; }
            NW->pm_running = !NW->pm_running;
        } else if (p[1] == 1) {
            NW->pm_phase = 0; NW->pm_running = 0; NW->pm_done = 0;
            NW->pm_left = NW->pm_len = NW->pm_min[1] * 60000u;
        } else if (p[1] == 2) {
            NW->pm_left = 0;
            if (NW->pm_phase == 0) NW->pm_phase = 1;
            NW->pm_running = 1;
        } else if (p[1] == 4) {                 /* 4 name...: preset name */
            u32 k;
            for (k = 0; k + 2 < len && k < sizeof(NW->pm_name) - 1; k++) NW->pm_name[k] = (char)p[k + 2];
            NW->pm_name[k] = 0;
        } else if (p[1] == 3 && len >= 5) {
            u32 k;
            for (k = 1; k <= 3; k++) NW->pm_min[k] = p[k + 1] ? (p[k + 1] < 100 ? p[k + 1] : 99) : 1;
            if (NW->pm_phase == 0) NW->pm_left = NW->pm_len = NW->pm_min[1] * 60000u;
        } else {
            return 0xFD;
        }
        NW->pm_seq++;
        return 0xFE;
    case 12: /* 0C sel: control highlight */
        if (len < 2) return 0xFD;
        NW->sel = p[1] < CTL_N ? p[1] : 0xFF;
        NW->ctl_seq++;
        return 0xFE;
    case 17: /* clear the stopwatch */
        nw_zero((void *)DIAG, 72);
        DIAG[0] = DIAG_MAGIC;
        { u32 k; for (k = 0; k < 12; k++) CRASH[k] = 0; }
        return 0xFE;
    case 13: /* 0D cpu% ram% temp used_hi used_lo total_hi total_lo */
        if (len < 8) return 0xFD;
        NW->cpu = p[1] <= 100 ? p[1] : 100;
        NW->ram = p[2] <= 100 ? p[2] : 100;
        NW->temp = (s16)(signed char)p[3];
        NW->ram_used = (u16)(p[4] << 8 | p[5]);
        NW->ram_total = (u16)(p[6] << 8 | p[7]);
        NW->hist[NW->hist_head % HIST_N] = NW->cpu;
        NW->hist_head++;
        NW->sys_seq++;
        return 0xFE;
#if NW_DICE
    case 51: /* 33 dice list from Studio: l (0 picker, 1 bottle), i (0-7, or 0xFF: n = how many), name (<= 15 letters) */
        if (len < 4) return 0xFD;
        {
            u32 l = p[1] & 1, i = p[2], k;
            if (i == 0xFF) NW->dc_n[l] = (u8)(p[3] > 8 ? 8 : p[3]);
            else if (i < 8) { for (k = 0; k < 15 && k + 3 < len; k++) NW->dc_list[l][i][k] = (char)p[k + 3]; NW->dc_list[l][i][k] = 0; }
            if (NW_SETTINGS) NW->ds_dirty_at = UPTIME_MS | 1;   /* saved with the Settings once quiet */
            NW->dc_drawn = 0;
            return 0xFE;
        }
#endif
    case 31: /* 1F debug peek (read only): a3 a2 a1 a0 n -> nibble n (0 low .. 7) of the 32-bit word at a (RAM, PSRAM, external flash) */
        if (len < 6) return 0xFD;
        {
            u32 a = (u32)p[1] << 24 | (u32)p[2] << 16 | (u32)p[3] << 8 | p[4];
            if (!((a >= 0x20000000u && a < 0x20080000u) || (a >= 0x80000000u && a < 0x80800000u) || (a >= 0x70000000u && a < 0x71000000u))) return 0xFC;   /* RAM, PSRAM, the external flash (pictures) */
            return (*(volatile u32 *)(a & ~3u) >> ((p[5] & 7) * 4)) & 15;
        }
    case 11: /* query */
        if (len < 2) return 0xFD;
        if (p[1] == 0) return 0xE0 | (NW->active & 0x0F);
        if (p[1] == 3) return NW->pm_phase | NW->pm_running << 2 | (NW->pm_done & 3) << 3;
        if (p[1] == 6) return NW->app_cur;
        if (p[1] == 7) return PAGE_COUNTER;
        if (p[1] == 8) return 1 | NW_RADAR << 1 | 1 << 2 | 1 << 3 | NW_POMODORO << 4 | NW_DICE << 5 | NW_TYPING << 6;   /* bit 4 = Pomodoro runs on the screen (knob too), 5 = the dice, 6 = typing stats */  /* scenes on pages (System, Storage, Radar); bit 1 = radar built in; bit 2 = Wi-Fi, Pomodoro too; bit 3 = Notes too */
        if (p[1] >= 9 && p[1] <= 12) {                     /* pomodoro seconds in 7-bit halves: 9/10 left, 11/12 phase length */
            u32 v = (p[1] <= 10 ? NW->pm_left : NW->pm_len) / 1000;
            return p[1] & 1 ? (v >> 7) & 0x7F : v & 0x7F;
        }               /* which built-in page (0 clock, 1 weather, 2 image, 3 gif) */
        if (p[1] == 0x42) return NW->clk_style;                   /* clock style now */
        if (p[1] == 0x43) return (NW_CLK_MASK >> 1) & 0x7F;       /* clock styles built in: bit n-1 = style n (Classic always) */
        if (p[1] == 0x44) return 1;                               /* clock layouts, sides and the OS icon: understood */
        if (p[1] == 0x54) { u32 k; if (NW->kp_r == NW->kp_w) return 0; k = NW->kp[NW->kp_r & 15]; NW->kp_r++; return k; }   /* next knob / Calc for the PC (0 = none) */
        if (p[1] == 0x55) return 1;                               /* query 0x54 understood */
        if (p[1] == 0x49) return NW_SETTINGS ? 1 : 0;             /* Settings runs on the screen itself (knob + Calc, saved on the screen) */
        if (p[1] == 0x4A) { u32 i; for (i = 0; i < 8; i++) if (DS_ACCENTS[i] == NW->accent) return i; return 0x7F; }  /* accent: index in the 8 colours, 7F other */
        if (p[1] >= 0x4C && p[1] <= 0x4F) { u32 c = C_ACCENT; return p[1] == 0x4F ? 1 : ((c >> (8 * (0x4E - p[1]))) & 0xFF) >> 1; }   /* the accent in use now, 7 bits a channel (answers stay clear of the status codes): 4C red, 4D green, 4E blue; 4F: understood */
        if (p[1] == 0x4B) return (NW->clk_layout < 3 ? NW->clk_layout : 0) | (NW->clk_side & 1) << 2 | (NW->clk_os < 3 ? NW->clk_os : 0) << 3 | (NW->clk_still & 1) << 5;
        if (p[1] == 0x45) return (NW_CLK_MASK >> 8) & 0x7F;       /* clock styles 8-14 built in (bit n = style 8 + n) */
        if (p[1] == 0x46) return (NW_CLK_MASK >> 15) & 0x7F;      /* clock styles 15-21 built in */
        if (p[1] == 0x47) return (NW_CLK_MASK >> 22) & 0x7F;      /* clock styles 22-28 built in */
        if (p[1] == 0x48) return (NW_CLK_MASK >> 29) & 0x07;      /* clock styles 29-31 built in */
        if (p[1] == 0x40) return gfx_free_4k();           /* free graphics memory, KB / 4 */
        if (p[1] == 0x41) return 1;
        if (p[1] >= 0x60 && p[1] < 0x6E) { u32 v = NW->dbg_op[p[1] - 0x60]; NW->dbg_op[p[1] - 0x60] = 0; return v / 4 > 249 ? 249 : v / 4; }   /* (measuring) */
        if (p[1] >= 0x50 && p[1] < 0x54) { u32 v = NW->dbg_t[p[1] - 0x50]; NW->dbg_t[p[1] - 0x50] = 0; return v / 4 > 249 ? 249 : v / 4; }   /* (measuring) */                       /* pictures can be sent small and shown bigger (op 21 k) */
        if (p[1] == 1) return NW->last_key & 0xFF;
        if (p[1] == 2) return NW->key_count & 0xFF;
        if (p[1] == 0x80 + 29) { u32 v = (DIAG[7] >> 8) & 0xFF; DIAG[4] = 0; DIAG[7] = 0; return v; }   /* longest stretch read: start over */
        if (p[1] >= 0x80 && p[1] < 0x80 + 72) return ((volatile u8 *)DIAG)[p[1] - 0x80];
        if (p[1] >= 0xC8 && p[1] < 0xC8 + 48) return ((volatile u8 *)CRASH)[p[1] - 0xC8];
        if (p[1] >= 0x60 && p[1] < 0x70) { u32 v = NW->build_ms[p[1] - 0x60] / 16; return v > 0xEF ? 0xEF : v; }
        return 0xFD;
    }
    return 0xFD;
}

/*
 * Dark mode for the stock pages. All 8 copies of the firmware's lv_color_hex
 * (0x245DC .. 0x246A0, one per UI source file, 30 call sites in total) are
 * redirected here. Known light-theme colours are swapped for dark ones, then
 * converted to RGB565 exactly like the original. Everything else (accents,
 * already-dark colours, our own palette) passes through unchanged.
 */
/* light twin of ND104's dark palette (accents stay) */
static u32 theme(u32 c)
{
    if (!NW_LIGHT) return c;
    switch (c & 0xFFFFFF) {
    case 0x121212: return 0xF6F6F1;   /* page background */
    case 0x181818: return 0xEFEFE9;   /* game / visualizer background */
    case 0x282828: return 0xE3E3DC;   /* tiles */
    case 0x2A2A2A: return 0xDADAD3;   /* bar tracks */
    case 0x4D4D4D: return 0xC6C6BF;   /* tracks, inactive */
    case 0xFFFFFF: return 0x1B1B1B;   /* main text */
    case 0xB3B3B3: return 0x555555;   /* secondary text */
    case 0x6A6A6A: return 0x8C8C86;   /* dim text */
    case 0x1ED760: return 0x12A146;   /* green, a little deeper for contrast */
    case 0x1E3A28: return 0xCDEBD6;   /* settings edit tint */
    }
    return c;
}

static u16 nw_col(u32 c)
{
    c = theme(c);
    return (u16)(((c >> 8) & 0xF800) + ((c >> 5) & 0x07E0) + ((c >> 3) & 0x1F));
}

u32 nw_color(u32 c)
{
    switch (c & 0xFFFFFF) {
    case 0xFFFFD0: c = 0x121212; break; /* cream background      */
    case 0x5C5C5C: c = 0xF5F5F5; break; /* primary text           */
    case 0x626161: c = 0xE8E8E8; break; /* primary text           */
    case 0x787777: c = 0xA7A7A7; break; /* secondary text         */
    case 0x000000: c = 0xFFFFFF; break; /* small black text       */
    case 0x0B0B0B: c = 0xF0F0F0; break; /* near-black text        */
    case 0xC0C0C0: c = 0x4A4A4A; break; /* faint / inactive       */
    }
    return ((c >> 8) & 0xF800) + ((c >> 5) & 0x07E0) + ((c >> 3) & 0x1F);
}

/* ---- drawing helpers (LVGL thread only) ---- */

static lv_obj_t *new_label(lv_obj_t *parent, lv_coord_t x, lv_coord_t y, lv_coord_t w, lv_coord_t h,
                           const void *font, u32 color, u32 align, u8 long_mode)
{
    lv_obj_t *l = lv_label_create(parent);
    lv_label_set_text(l, "");
    lv_label_set_long_mode(l, long_mode);
    lv_obj_set_pos(l, x, y);
    lv_obj_set_size(l, w, h);
    style_text_font(l, font, 0);
    style_text_color(l, lv_color_hex(color), 0);
    style_text_align(l, align, 0);
    return l;
}

static void flat_style(lv_obj_t *o, u32 color, u32 radius)
{
    style_bg_color(o, lv_color_hex(color), 0);
    style_bg_opa(o, 255, 0);
    style_border_width(o, 0, 0);
    style_radius(o, radius, 0);
    style_shadow_width(o, 0, 0);
    style_pad_top(o, 0, 0);
    style_pad_bottom(o, 0, 0);
    style_pad_left(o, 0, 0);
    style_pad_right(o, 0, 0);
}

static lv_obj_t *new_rect(lv_obj_t *parent, lv_coord_t x, lv_coord_t y, lv_coord_t w, lv_coord_t h,
                          u32 color, u32 radius)
{
    lv_obj_t *r = lv_obj_create(parent);
    lv_obj_set_pos(r, x, y);
    lv_obj_set_size(r, w, h);
    flat_style(r, color, radius);
    return r;
}

static lv_obj_t *new_screen(void)
{
    lv_obj_t *s = lv_obj_create(0);
    lv_obj_set_size(s, 320, 172);
    flat_style(s, C_BG, 0);
    return s;
}

/* ---- now playing page ---- */

static void build_nowplaying(void)
{
    lv_obj_t *s = new_screen();
    u32 i;

    new_rect(s, ART_X, ART_Y, ART_S, ART_S, C_TILE, 8);
    for (i = 0; i < EQ_N; i++)
        NW->eq[i] = new_rect(s, ART_X + 23 + i * (EQ_W + EQ_GAP), EQ_BASE - 8, EQ_W, 8, C_SPOTIFY, 3);

    NW->art = lv_img_create(s);            /* covers the eq tile once art arrives */
    lv_obj_set_pos(NW->art, ART_X, ART_Y);
    lv_obj_set_size(NW->art, 0, 0);
    NW->art_shown = NW->art_seq - 1;

    NW->np = new_label(s, RX, ART_Y, RW - 52, 16, FONT_BOLD_12, C_SPOTIFY, ALIGN_LEFT, LONG_DOT);
    NW->label[0] = new_label(s, RX, ART_Y + 18, RW, 26, FONT_REGULAR_21, C_WHITE, ALIGN_LEFT, LONG_DOT);
    NW->label[1] = new_label(s, RX, ART_Y + 46, RW, 22, FONT_REGULAR_17, C_GREY, ALIGN_LEFT, LONG_DOT);
    new_rect(s, RX, BAR_Y, RW, BAR_H, C_TRACK, 2);
    NW->fill = new_rect(s, RX, BAR_Y, 4, BAR_H, C_SPOTIFY, 2);
    NW->t_pos = new_label(s, RX, BAR_Y + 8, 60, 16, FONT_BOLD_12, C_GREY, ALIGN_LEFT, LONG_DOT);
    NW->t_dur = new_label(s, RX + RW - 60, BAR_Y + 8, 60, 16, FONT_BOLD_12, C_GREY, ALIGN_RIGHT, LONG_DOT);

    for (i = 0; i < CTL_N; i++) {               /* one pre-rendered picture per button */
        NW->ctl[i] = lv_img_create(s);
        if (i < 5) lv_obj_set_pos(NW->ctl[i], RX + i * 32, CTL_Y);
        else lv_obj_set_pos(NW->ctl[i], RX + RW - 74 + (i - 5) * 26, ART_Y - 5);
        NW->ctl_src[i] = 0;
    }
    lv_obj_set_size(NW->ctl[5], 0, 0);           /* the DJ button: hidden until Spotify DJ plays */
    NW->dj_shown = 0;
    /* playlist picker, collapsed until the PC opens it */
    NW->pl_box = new_rect(s, 0, 0, 0, 0, C_BG, 0);   /* size 0 = hidden (an off-screen child would make the page scroll) */
    {
        lv_obj_t *h = new_label(NW->pl_box, 14, 4, 220, 26, FONT_REGULAR_21, C_WHITE, ALIGN_LEFT, LONG_DOT);
        lv_label_set_text(h, "Your Library");
    }
    NW->pl_hl = new_rect(NW->pl_box, 6, 32, 308, 44, C_TILE, 6);
    for (i = 0; i < PL_VIS; i++) {
        lv_coord_t y = 34 + i * 45;
        NW->pl_ph[i] = new_rect(NW->pl_box, 12, y, PL_CS, PL_CS, C_TRACK, 4);   /* placeholder until the picture arrives */
        NW->pl_img[i] = lv_img_create(NW->pl_box);
        lv_obj_set_pos(NW->pl_img[i], 12, y);
        lv_obj_set_size(NW->pl_img[i], 0, 0);
        NW->pl_row[i] = new_label(NW->pl_box, 62, y + 1, 246, 22, FONT_REGULAR_17, C_WHITE, ALIGN_LEFT, LONG_DOT);
        NW->pl_sub[i] = new_label(NW->pl_box, 62, y + 23, 246, 16, FONT_BOLD_12, C_GREY, ALIGN_LEFT, LONG_DOT);
    }
    NW->pl_shown = NW->pl_seq - 1;
    NW->pl_was_on = 0;
    NW->ctl_shown = NW->ctl_seq - 1;

    NW->shown = NW->seq - 1;
    NW->pstate_shown = NW->pstate_seq - 1;
    NW->last_sec = 0xFFFFFFFFu;
    NW->scr[VP_NOWPLAY] = s;
}

static void draw_eq(u32 playing)
{
    static const u8 frames[4][EQ_N] = {
        {44, 70, 30, 58, 22}, {26, 48, 66, 34, 52}, {60, 30, 46, 70, 36}, {34, 62, 24, 44, 64}};
    u32 f = (NW->eq_ms / EQ_FRAME_MS) & 3, i, h;
    for (i = 0; i < EQ_N; i++) {
        h = playing ? frames[f][i] : 8;
        lv_obj_set_pos(NW->eq[i], ART_X + 23 + i * (EQ_W + EQ_GAP), EQ_BASE - h);
        lv_obj_set_size(NW->eq[i], EQ_W, h);
    }
}

static void draw_progress(void)
{
    u32 pos = NW->pos_ms, dur = NW->dur_ms, w = 4;
    if (NW->volmode) {                        /* the bar shows Spotify's volume while the knob sets it */
        w = NW->volume * RW / 100;
        if (w < 4) w = 4;
        lv_label_set_text(NW->t_pos, "");
        lv_label_set_text(NW->t_dur, "");
        lv_obj_set_size(NW->fill, (lv_coord_t)w, BAR_H);
        return;
    }
    if (dur) {
        if (pos > dur) pos = dur;
        w = (pos / 100) * RW / (dur / 100 ? dur / 100 : 1);
        if (w < 4) w = 4;
        lv_label_set_text_fmt(NW->t_pos, "%d:%02d", (int)(pos / 60000), (int)(pos / 1000 % 60));
        lv_label_set_text_fmt(NW->t_dur, "%d:%02d", (int)(dur / 60000), (int)(dur / 1000 % 60));
    } else {
        lv_label_set_text(NW->t_pos, "");
        lv_label_set_text(NW->t_dur, "");
    }
    lv_obj_set_size(NW->fill, (lv_coord_t)w, BAR_H);
}

/* Spotify's page follows the accent: a new accent repaints the buttons' green parts where they are, the progress bar
   and the little bars (checked every tick: cheap; nothing to do until it changes) */
static void np_accent_tick(void)
{
    u32 i;
    if (!NW->fill) return;
    if (NW->btn_acc != C_SPOTIFY) {                       /* Spotify green, painted once (the page no longer follows the accent) */
        NW->btn_acc = C_SPOTIFY;
        for (i = 0; i < A_COUNT; i++) {
            u32 *d = NW->asset_dsc[i];
            if (d[2] && (ASSET_RC[i] >> 30) == 1 && ((BTN_C[i] & 0xFFFF) == 0x1EAC || (BTN_C[i] >> 16) == 0x1EAC)) btn_paint(i, (u8 *)d[2], ((d[0] >> 10) & 0x7FF) * (d[0] >> 21));
        }
        for (i = 0; i < CTL_N; i++) if (NW->ctl[i]) lv_obj_invalidate(NW->ctl[i]);
        style_bg_color(NW->fill, lv_color_hex(C_SPOTIFY), 0);
        for (i = 0; i < EQ_N; i++) if (NW->eq[i]) style_bg_color(NW->eq[i], lv_color_hex(C_SPOTIFY), 0);
    }
}

static void draw_controls(u32 playing)
{
    static const u8 pics[11][2] = {
        {A_btn_shuffle, A_btn_shuffle_hl}, {A_btn_shuffle_on, A_btn_shuffle_on_hl}, {A_btn_prev, A_btn_prev_hl},
        {A_btn_play, A_btn_play_hl}, {A_btn_pause, A_btn_pause_hl}, {A_btn_next, A_btn_next_hl}, {A_btn_volume, A_btn_volume_hl},
        {A_btn_heart, A_btn_heart_hl}, {A_btn_heart_on, A_btn_heart_on_hl}, {A_btn_list, A_btn_list_hl}, {A_btn_dj, A_btn_dj_hl}};
    u32 i, kind;
    const void *src;
    for (i = 0; i < CTL_N; i++) {
        kind = i == 0 ? (NW->shuffle ? 1 : 0) : i == 1 ? 2 : i == 2 ? (playing ? 4 : 3) : i == 3 ? 5
             : i == 4 ? 6 : i == 5 ? 10 : i == 6 ? (NW->liked ? 8 : 7) : 9;
        src = asset(pics[kind][NW->sel == i || (i == 4 && NW->volmode)]);
        if (i == 5 && NW->dj != NW->dj_shown) {   /* the DJ button only while Spotify DJ plays */
            NW->dj_shown = NW->dj;
            NW->ctl_src[i] = 0;
            lv_obj_set_size(NW->np, NW->dj ? RW - 76 : RW - 52, 16);   /* room for the DJ button only while it shows */
            if (!NW->dj) { lv_obj_set_size(NW->ctl[i], 0, 0); continue; }
        }
        if (i == 5 && !NW->dj) continue;
        if (src != NW->ctl_src[i]) {             /* swap only what changed */
            NW->ctl_src[i] = src;
            lv_img_set_src(NW->ctl[i], src);
            if (i == 5) lv_obj_set_size(NW->ctl[i], 22, 22);
        }
    }
}

static void tick_nowplaying(void)
{
    u32 seq, sec, playing, old_frame, fresh = 0;

    if (!NW->scr[VP_NOWPLAY]) return;
    playing = NW->playing && NW->live[0][0];
    if (NW->pstate_seq != NW->pstate_shown) {
        NW->pstate_shown = NW->pstate_seq;
        fresh = 1;
    } else if (playing && NW->pos_ms < NW->dur_ms) {
        NW->pos_ms += TICK_MS;             /* clock runs even while hidden */
    }

    seq = NW->seq;
    if (seq != NW->shown || fresh) {
        NW->shown = seq;
        lv_label_set_text(NW->label[0], NW->live[0]);
        lv_label_set_text(NW->label[1], NW->live[1]);
        style_text_color(NW->np, lv_color_hex(playing || NW->volmode ? C_SPOTIFY : C_GREY), 0);
        if (NW->volmode) {
            char vb[16], *e = vb;
            const char *t = NW->vol_locked ? "VOLUME LOCKED" : "VOLUME ";
            u32 v = NW->volume;
            while (*t) *e++ = *t++;
            if (NW->vol_locked) { *e = 0; lv_label_set_text(NW->np, vb); goto vol_done; }
            if (v >= 100) *e++ = '1';
            if (v >= 10) *e++ = (char)('0' + v / 10 % 10);
            *e++ = (char)('0' + v % 10);
            *e++ = '%'; *e = 0;
            lv_label_set_text(NW->np, vb);
          vol_done:;
        } else {
            lv_label_set_text(NW->np, !NW->live[0][0] ? "NOTHING PLAYING" : playing ? "NOW PLAYING" : "PAUSED");
        }
        draw_eq(playing);
        NW->last_sec = 0xFFFFFFFFu;
    }

    if (NW->ctl_seq != NW->ctl_shown || NW->ctl_playing != playing) {
        NW->ctl_shown = NW->ctl_seq;
        NW->ctl_playing = playing;
        draw_controls(playing);
    }

    if (NW->active != VP_NOWPLAY) return; /* animate only while visible */
    if (playing) {
        old_frame = NW->eq_ms / EQ_FRAME_MS;
        NW->eq_ms += TICK_MS;
        if (NW->eq_ms / EQ_FRAME_MS != old_frame) draw_eq(1);
    }
    sec = NW->pos_ms / PROGRESS_MS;
    if (sec != NW->last_sec) {
        NW->last_sec = sec;
        draw_progress();
    }
}

/* ---- forecast strip on the weather page ---- */

static void place(lv_obj_t *o, s16 x, s16 y)
{
    if (o) lv_obj_set_pos(o, x, y);
}

/* Replaces "bl 0x1494C" at the end of the weather screen setup (0x440B0). */
void nw_setup_hook(void *ui)
{
    lv_obj_t *scr;
    u32 d, x;

    orig_setup_tail(ui);
    if (!NW_FORECAST) return;
    nw_init();
    scr = UI_OBJ(ui, W_SCREEN);
    if (!scr) return;
    NW->f_screen = 0;

    /* compact the stock layout into the top 120 px */
    place(UI_OBJ(ui, W_DATE), 112, 14);
    place(UI_OBJ(ui, W_ICON), 6, 16);
    place(UI_OBJ(ui, W_TEMP), 102, 38);
    place(UI_OBJ(ui, W_MINMAX), 112, 96);
    place(UI_OBJ(ui, W_DOTS), 141, 4);

    new_rect(scr, 8, F_LINE_Y, 304, 1, C_RTRACK, 0);
    if (!NW->f_px) NW->f_px = safe_alloc(F_SW * F_SH * 3);
    NW->f_img = NW->f_px ? lv_img_create(scr) : 0;
    if (NW->f_img) { lv_obj_set_pos(NW->f_img, F_X0, F_NAME_Y); lv_obj_set_size(NW->f_img, 0, 0); }
    (void)d; (void)x;
    NW->fshown = NW->fseq - 1;
    NW->f_screen = scr;                    /* last: marks the strip as valid */
}

static char *put_int(char *b, int v);
/* text in a stock font into a colour + alpha picture, placed as an LVGL label would place it (align 0 left,
   1 centre, 2 right inside x..x+w) */
typedef struct { const void *font; u16 adv_w, box_w, box_h; s16 ofs_x, ofs_y; u8 bpp, pad; } ft_glyph_t;
static u32 ft_glyph(const void *font, u32 ch, ft_glyph_t *g)
{
    const u32 *f = (const u32 *)font;
    return ((u32 (*)(const void *, void *, u32, u32))f[0])(font, g, ch, 0) & 0xFF;
}
static void ft_text(u8 *px, u32 pw, u32 ph, s32 x, s32 y, s32 w, u32 align, const void *font, u32 col, const char *t)
{
    const u32 *f = (const u32 *)font;
    s32 lh = (s16)(f[2] & 0xFFFF), bl = (s16)(f[2] >> 16), tw = 0, cx;
    u16 c = nw_col(col);
    const char *q;
    ft_glyph_t g;
    for (q = t; *q; q++) if (ft_glyph(font, (u8)*q, &g)) tw += g.adv_w;
    cx = align == 1 ? x + (w - tw) / 2 : align == 2 ? x + w - tw : x;
    for (q = t; *q; q++) {
        const u8 *bm;
        u32 bpp, i, j, bit = 0, mx;
        if (!ft_glyph(font, (u8)*q, &g)) continue;
        bpp = g.bpp & 15; mx = (1u << bpp) - 1;
        bm = ((const u8 *(*)(const void *, u32))f[1])(font, (u8)*q);
        if (bm && bpp) for (j = 0; j < g.box_h; j++) for (i = 0; i < g.box_w; i++, bit += bpp) {
            s32 X = cx + g.ofs_x + (s32)i, Y = y + (lh - bl) - (s32)g.box_h - g.ofs_y + (s32)j;
            u32 v = (bm[bit >> 3] >> (8 - bpp - (bit & 7))) & mx, a = v * 255 / mx;
            u8 *p;
            if (!v || X < 0 || Y < 0 || X >= (s32)pw || Y >= (s32)ph) continue;
            p = px + (Y * pw + X) * 3;
            if (a > p[2]) { p[0] = (u8)c; p[1] = (u8)(c >> 8); p[2] = (u8)a; }
        }
        cx += g.adv_w;
    }
}

static void draw_forecast(void)
{
    u32 d, i, j;
    fday_t *f;
    u8 *px = NW->f_px;
    if (!px || !NW->f_img) return;
    for (i = 0; i < F_SW * F_SH * 3; i++) px[i] = 0;
    NW->f_acc = C_ACCENT;
    for (d = 0; d < F_DAYS; d++) {
        s32 x = d * F_COLW;
        char num[8];
        f = &NW->flive[d];
        if (!f->valid) continue;
        ft_text(px, F_SW, F_SH, x, 0, F_COLW - 1, 1, FONT_BOLD_12, d ? C_GREY : C_ACCENT, f->name);
        put_int(num, (int)f->hi);
        ft_text(px, F_SW, F_SH, x, F_TEMP_Y - F_NAME_Y, F_COLW / 2 - 1, 2, FONT_BOLD_12, C_WHITE, num);
        put_int(num, (int)f->lo);
        ft_text(px, F_SW, F_SH, x + F_COLW / 2 + 2, F_TEMP_Y - F_NAME_Y, F_COLW / 2 - 2, 0, FONT_BOLD_12, C_DIM, num);
        {
            const u32 *ic = (const u32 *)wx_icon(f->icon % 10);
            const u8 *src = (const u8 *)ic[2];
            u32 iw = (ic[0] >> 10) & 0x7FF, ih = ic[0] >> 21;
            s32 ox = x + (F_COLW - F_ICON_S) / 2, oy = F_ICON_Y - F_NAME_Y;
            if (src) for (j = 0; j < ih && j < F_ICON_S; j++) for (i = 0; i < iw && i < F_ICON_S; i++) {
                const u8 *s3 = src + (j * iw + i) * 3;
                u8 *p = px + ((oy + (s32)j) * F_SW + ox + (s32)i) * 3;
                if (s3[2]) { p[0] = s3[0]; p[1] = s3[1]; p[2] = s3[2]; }
            }
        }
    }
    NW->f_dsc[0] = 5u | (F_SW << 10) | (F_SH << 21);      /* CF_TRUE_COLOR_ALPHA */
    NW->f_dsc[1] = F_SW * F_SH * 3;
    NW->f_dsc[2] = (u32)px;
    lv_img_set_src(NW->f_img, NW->f_dsc);
    lv_obj_set_size(NW->f_img, F_SW, F_SH);
    lv_obj_invalidate(NW->f_img);
}

static void tick_forecast(void *ui)
{
    if (!NW->f_screen || NW->f_screen != UI_OBJ(ui, W_SCREEN)) return;
    if (NW->fseq != NW->fshown || NW->f_acc != C_ACCENT) {
        NW->fshown = NW->fseq;
        draw_forecast();
    }
}

/* ---- system page ---- */

static char *put_str(char *b, const char *t) { while (*t) *b++ = *t++; *b = 0; return b; }

static char *put_int(char *b, int v)
{
    char t[12];
    u32 n = 0, u = v < 0 ? (u32)(-v) : (u32)v;
    if (v < 0) *b++ = '-';
    do { t[n++] = (char)('0' + u % 10); u /= 10; } while (u);
    while (n) *b++ = t[--n];
    *b = 0;
    return b;
}


static u16 to565(u32 c) { return nw_col(c); }   /* pictures drawn by the patch follow the theme too */

static void build_system(void)
{
    /* drawn by the PC as a scene: no plain layout (without the PC there'd be no data for it anyway). Fewer objects
       = faster page builds: every object slows the next allocation down a little, across all pages. */
    lv_obj_t *s = new_screen();
    scene_host(s, VP_SYSTEM);                     /* without the PC: the themed "waiting for your computer" card */
    NW->scr[VP_SYSTEM] = s;
}


/* Paint one 6-px column of the chart picture: value v (0..100), or empty if v > 100. */

/* full = page just shown (redraw everything); otherwise only what changed */
/* (old LVGL System drawer removed Dec 12: the System page is a scene the PC draws; its objects were never created) */

/* ---- page cycle ---- */

/* ---- scenes the screen composes itself (Pomodoro, Dice, Typing): the same drawing steps the PC sends, so these
 * pages look the same with the PC on or off, and run with no PC at all. Written straight into sc_live like the
 * Settings page does; tick_scene draws them. ---- */
#define sb_at (NW->sb_at)                                 /* (no variables of our own outside nw_t) */
static u16 sb565(u32 c) { return (u16)(((c >> 19) & 31) << 11 | ((c >> 10) & 63) << 5 | ((c >> 3) & 31)); }
static void sb_put(const u8 *b, u32 n) { u32 i; if (sb_at + n > sizeof(NW->sc_live)) return; for (i = 0; i < n; i++) NW->sc_live[sb_at + i] = b[i]; sb_at += n; }
static void sb_box(u32 op, s32 x, s32 y, s32 w, s32 h, s32 r, u32 col)      /* op 1 fill, 2 rounded */
{
    u16 c = sb565(col);
    u8 b[10] = {(u8)op, (u8)x, (u8)(x >> 8), (u8)y, (u8)w, (u8)(w >> 8), (u8)h, (u8)r, (u8)c, (u8)(c >> 8)};
    if (op == 1) { b[7] = (u8)c; b[8] = (u8)(c >> 8); sb_put(b, 9); } else sb_put(b, 10);
}
static void sb_grad(s32 x, s32 y, s32 w, s32 h, u32 top, u32 bot)
{
    u16 a = sb565(top), z = sb565(bot);
    u8 b[11] = {3, (u8)x, (u8)(x >> 8), (u8)y, (u8)w, (u8)(w >> 8), (u8)h, (u8)a, (u8)(a >> 8), (u8)z, (u8)(z >> 8)};
    sb_put(b, 11);
}
static void sb_circle(s32 cx, s32 cy, s32 r, u32 col)
{
    u16 c = sb565(col);
    u8 b[7] = {4, (u8)cx, (u8)(cx >> 8), (u8)cy, (u8)r, (u8)c, (u8)(c >> 8)};
    sb_put(b, 7);
}
static void sb_arc(s32 cx, s32 cy, s32 r, s32 t, u32 a0, u32 a1, u32 col)  /* angles 0..255 clockwise from 12 o'clock */
{
    u16 c = sb565(col);
    u8 b[10] = {5, (u8)cx, (u8)(cx >> 8), (u8)cy, (u8)r, (u8)t, (u8)a0, (u8)a1, (u8)c, (u8)(c >> 8)};
    sb_put(b, 10);
}
static void sb_text(s32 x, s32 y, s32 w, u32 font, u32 align, u32 col, const char *t)   /* font 0 bold 12, 1 17, 2 21 */
{
    u8 h[11]; u32 n = 0; u16 c = sb565(col);
    while (t[n] && n < 39) n++;
    h[0] = 8; h[1] = (u8)x; h[2] = (u8)(x >> 8); h[3] = (u8)y; h[4] = (u8)w; h[5] = (u8)(w >> 8); h[6] = (u8)font; h[7] = (u8)align;
    h[8] = (u8)c; h[9] = (u8)(c >> 8); h[10] = (u8)n;
    sb_put(h, 11); sb_put((const u8 *)t, n);
}
static void sb_ellipse(s32 cx, s32 cy, s32 rx, s32 ry, u32 col)
{
    u16 c = sb565(col);
    u8 b[8] = {9, (u8)cx, (u8)(cx >> 8), (u8)cy, (u8)rx, (u8)ry, (u8)c, (u8)(c >> 8)};
    sb_put(b, 8);
}
static void sb_tri(s32 x0, s32 y0, s32 x1, s32 y1, s32 x2, s32 y2, u32 col)
{
    u16 c = sb565(col);
    u8 b[12] = {12, (u8)x0, (u8)(x0 >> 8), (u8)y0, (u8)x1, (u8)(x1 >> 8), (u8)y1, (u8)x2, (u8)(x2 >> 8), (u8)y2, (u8)c, (u8)(c >> 8)};
    sb_put(b, 12);
}
static void sb_line(s32 x0, s32 y0, s32 x1, s32 y1, s32 t, u32 col)
{
    u16 c = sb565(col);
    u8 b[11] = {6, (u8)x0, (u8)(x0 >> 8), (u8)y0, (u8)x1, (u8)(x1 >> 8), (u8)y1, (u8)t, (u8)c, (u8)(c >> 8)};
    sb_put(b, 10);
}
static u32 sb_mix(u32 a, u32 b, u32 t)                     /* t 0..255 from a to b */
{
    u32 r = (((a >> 16) & 255) * (255 - t) + ((b >> 16) & 255) * t) / 255, g = (((a >> 8) & 255) * (255 - t) + ((b >> 8) & 255) * t) / 255;
    return r << 16 | g << 8 | ((a & 255) * (255 - t) + (b & 255) * t) / 255;
}
static u32 sb_lum(u32 c) { return (((c >> 16) & 255) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114) / 1000; }
static u32 se_isqrt_sb(u32 v) { u32 r = 0, b = 1u << 30; while (b > v) b >>= 2; while (b) { if (v >= r + b) { v -= r + b; r = (r >> 1) + b; } else r >>= 1; b >>= 2; } return r; }
static const signed char SIN[256];
static s32 sb_sin(u32 a, s32 r) { return (s32)SIN[a & 255] * r / 127; }   /* a: 0..255 round the circle */
static void sb_backdrop(const char *title)                 /* the PC's page look: dark gradient, accent dot, title */
{
    sb_at = 0;
    sb_grad(0, 0, 320, 172, 0x121826, 0x07090E);
    sb_circle(14, 11, 4, C_ACCENT);
    sb_text(24, 3, 160, 0, 0, 0xFFFFFF, title);
}
static void sb_commit(u32 app)
{
    NW->sc_live_len = sb_at;
    NW->sc_app = app;
    NW->sc_last_commit = UPTIME_MS;
    NW->sc_seq++;
}

/* ---- pomodoro page ---- */

#define PM_DX   71          /* (320 - 4*40 - 18) / 2 */
#define PM_DY   34
#define PM_BX   40
#define PM_BW   240
#define PM_BY   110
#define C_FOCUS 0xF2545B
#define C_BREAK 0x1ED760

static void build_pomodoro(void)
{
    lv_obj_t *s = new_screen();
    NW->pm_shown = NW->pm_seq - 1;
    NW->pm_sec = 0xFFFFFFFFu;
    scene_host(s, VP_POMO);                       /* the screen draws the page as a scene itself (pm_compose) */
    NW->scr[VP_POMO] = s;
}

/* The timers to pick from (the knob, while it isn't running): the same list as the PC's. */
static const struct { char n[20]; u8 f, s, l; } PM_PRE[5] = {
    {"CLASSIC 25 / 5", 25, 5, 15}, {"QUICK 15 / 3", 15, 3, 10}, {"DEEP WORK 50 / 10", 50, 10, 20},
    {"LONG FOCUS 90 / 20", 90, 20, 30}, {"SPRINT 10 / 2", 10, 2, 5}};
#define PM_N 5

static void pm_flash(void)                         /* the end-of-phase flash: the whole page tinted every other 0.5 s */
{
    u16 c = sb565(NW->pm_flash_col);
    u8 b[10] = {10, 0, 0, 0, 64, 1, 172, (u8)c, (u8)(c >> 8), 110};
    if (NW->pm_flash_on == 2) sb_put(b, 10);
}
/* The Pomodoro page, drawn by the screen (the PC's design): ring with the time gone by, countdown in the middle;
 * ready = the timer list, running / paused = which round, the four rounds, what comes next. */
static void pm_compose(void)
{
    char b[40], *q;
    u32 acc = C_ACCENT, light = sb_mix(acc, 0xFFFFFF, 128), bg = 0x0E131D, ph = NW->pm_phase & 3, k;
    u32 col = ph >= 2 ? light : acc, paused = ph && !NW->pm_running, ring = paused ? sb_mix(col, bg, 140) : col;
    u32 left = (NW->pm_left + 999) / 1000, len = NW->pm_len / 1000, pick = NW->pm_pick % PM_N, done = NW->pm_done;
    u32 frac = ph && len ? (len - (left < len ? left : len)) * 255 / len : 0;   /* 0..255 */
    s32 cx = 84, cy = 98, r = 64, t = 12, x = 168, rr = r - t - 7, rm = r - t / 2;
    static const char *const NAME[4] = {"READY", "FOCUS", "SHORT BREAK", "LONG BREAK"};
    sb_backdrop("POMODORO");
    if (ph) sb_text(150, 3, 162, 0, 2, paused ? 0x8A93A3 : sb_mix(acc, 0xFFFFFF, 102), paused ? "Paused" : "Running");
    sb_circle(cx, cy, r + 3, 0x0B0F17);
    sb_arc(cx, cy, r, t, 0, 0, 0x1D2433);
    if (frac > 0) sb_arc(cx, cy, r, t, 0, frac, ring);
    for (k = 0; k < 12; k++) {
        u32 a = k * 256 / 12;
        sb_circle(cx + sb_sin(a, rr), cy - sb_sin(a + 64, rr), k % 3 ? 1 : 2, k % 3 ? 0x2A3242 : 0x3A4252);
    }
    sb_circle(cx + sb_sin(frac, rm), cy - sb_sin(frac + 64, rm), t / 2 + 3, bg);
    sb_circle(cx + sb_sin(frac, rm), cy - sb_sin(frac + 64, rm), t / 2 + 1, ph ? 0xFFFFFF : 0x3A4252);
    if (left / 60 > 99) left = 99 * 60 + 59;
    q = b; *q++ = (char)('0' + left / 600); *q++ = (char)('0' + left / 60 % 10); *q++ = ':'; *q++ = (char)('0' + left % 60 / 10); *q++ = (char)('0' + left % 10); *q = 0;
    sb_text(cx - 50, cy - 20, 100, 2, 1, paused ? 0x8A93A3 : 0xFFFFFF, b);
    if (ph && !paused) { q = put_str(b, "of "); q = put_int(q, (int)((len + 59) / 60)); put_str(q, " min"); }
    sb_text(cx - 50, cy + 8, 100, 0, 1, paused ? 0x8A93A3 : col, ph == 0 ? "READY" : paused ? "PAUSED" : b);
    if (ph == 0) {                                   /* ready: the timers as a short list, the picked one lit */
        sb_text(x, 24, 144, 0, 0, 0x6B7484, "PICK A TIMER");
        for (k = 0; k < 3; k++) {
            u32 i = (pick + PM_N - 1 + k) % PM_N; s32 y = 44 + (s32)k * 26;
            if (k == 1) { sb_box(2, x - 4, y - 2, 148, 24, 12, acc); sb_text(x + 6, y + 2, 132, 0, 0, sb_lum(acc) > 150 ? 0x0B0E14 : 0xFFFFFF, PM_PRE[i].n); }
            else sb_text(x + 6, y + 2, 132, 0, 0, 0x6B7484, PM_PRE[i].n);
        }
        q = put_str(b, "Long break "); q = put_int(q, PM_PRE[pick].l); put_str(q, " min");
        sb_text(x, 124, 144, 0, 0, 0x9AA3B2, b);
        sb_text(x, 150, 144, 0, 2, 0x6B7484, "Turn: pick   Press: start");
        pm_flash();
        sb_commit(0x80 | VP_POMO);
        return;
    }
    sb_text(x, 24, 144, 1, 0, col, NAME[ph]);
    sb_text(x, 46, 144, 0, 0, 0x8A93A3, NW->pm_name[0] ? NW->pm_name : PM_PRE[pick].n);
    k = done + (ph == 1); if (k < 1) k = 1; if (k > 4) k = 4;
    q = put_str(b, "Round "); q = put_int(q, (int)k); put_str(q, " of 4");
    sb_text(x, 66, 144, 0, 0, 0xD7DEE8, b);
    for (k = 0; k < 4; k++) {
        s32 px = x + (s32)k * 36, fill = k < done % 4 || (done && done % 4 == 0 && ph != 1) ? 32 : k == done % 4 && ph == 1 ? (s32)(32 * frac / 255) : 0;
        sb_box(2, px, 84, 32, 6, 3, 0x1D2433);
        if (fill > 0) sb_box(2, px, 84, fill < 6 ? 6 : fill, 6, 3, k < done % 4 ? acc : ring);
    }
    sb_box(2, x - 4, 100, 148, 40, 8, 0x151B28);
    sb_box(1, x + 4, 106, 3, 28, 0, light);
    sb_text(x + 12, 103, 128, 0, 0, 0x6B7484, "UP NEXT");
    q = put_str(b, ph != 1 ? "Focus" : (done + 1) % 4 == 0 ? "Long break" : "Short break"); q = put_str(q, "  -  ");
    q = put_int(q, (int)NW->pm_min[ph != 1 ? 1 : (done + 1) % 4 == 0 ? 3 : 2]); put_str(q, " min");
    sb_text(x + 12, 119, 128, 0, 0, 0xFFFFFF, b);
    sb_text(x, 150, 144, 0, 2, 0x6B7484, NW->pm_running ? "Press: pause  Calc: reset" : "Press: resume  Calc: reset");
    pm_flash();
    sb_commit(0x80 | VP_POMO);
}

/* the knob on the Pomodoro page (no PC): press = start / pause, turn = pick a timer (while not running), Calc = reset */
static void pm_key(u32 code)
{
    u32 lo = code & 0xFF;
    if (lo == 0xE2) {
        if (NW->pm_phase == 0) { NW->pm_phase = 1; NW->pm_left = NW->pm_len = NW->pm_min[1] * 60000u; }
        NW->pm_running = !NW->pm_running;
    } else if (lo == 0x92) {
        NW->pm_phase = 0; NW->pm_running = 0; NW->pm_done = 0;
        NW->pm_left = NW->pm_len = NW->pm_min[1] * 60000u;
    } else if ((lo == 0xE9 || lo == 0xEA) && !NW->pm_running) {
        u32 i = (NW->pm_pick + (lo == 0xE9 ? 1 : PM_N - 1)) % PM_N;
        NW->pm_pick = (u8)i;
        NW->pm_min[1] = PM_PRE[i].f; NW->pm_min[2] = PM_PRE[i].s; NW->pm_min[3] = PM_PRE[i].l;
        NW->pm_phase = 0; NW->pm_done = 0;
        NW->pm_left = NW->pm_len = NW->pm_min[1] * 60000u;
        put_str(NW->pm_name, PM_PRE[i].n);
    } else return;
    NW->pm_seq++;
}

static void show_page(u32 vp);

static void tick_pomodoro(void)
{
    u32 now = UPTIME_MS, dt = now - NW->pm_last, full = 0;
    NW->pm_last = now;
    if (dt > 1000) dt = 0;                       /* first tick, or a stall */
    if (NW->pm_running && NW->pm_phase) {
        if (NW->pm_left > dt) {
            NW->pm_left -= dt;
        } else {                                  /* phase over: next one starts, screen flashes */
            if (NW->pm_phase == 1) {
                NW->pm_done++;
                NW->pm_phase = NW->pm_done % 4 ? 2 : 3;
            } else {
                NW->pm_phase = 1;
            }
            NW->pm_left = NW->pm_len = NW->pm_min[NW->pm_phase] * 60000u;
            NW->pm_flash_end = now + 5000;
            NW->pm_flash_col = NW->pm_phase == 1 ? C_FOCUS : C_ACCENT;
            full = 1;
            if (NW->active == VP_NONE && PAGE_COUNTER <= 3) {   /* bring the timer up from a stock page */
                PAGE_COUNTER = PAGE_WEATHER;
                show_page(VP_POMO);
            } else if (NW->active != VP_POMO && NW->active != VP_NONE) {
                show_page(VP_POMO);
            }
        }
    }
    if (!NW->scr[VP_POMO] || NW->active != VP_POMO) return;
    if (NW->pm_seq != NW->pm_shown) { NW->pm_shown = NW->pm_seq; full = 1; }
    if (NW->pm_acc != C_ACCENT) { NW->pm_acc = C_ACCENT; full = 1; }   /* a new accent: repaint in it */
    {   /* a phase just ended: the page flashes in the new phase's colour for 5 s */
        u32 on = (int)(NW->pm_flash_end - now) > 0 ? 1 + (((NW->pm_flash_end - now) / 500) & 1) : 0;
        if (on != NW->pm_flash_on) { NW->pm_flash_on = on; full = 1; }
    }
    if (full || NW->pm_sec != (NW->pm_left + 999) / 1000) {
        NW->pm_sec = (NW->pm_left + 999) / 1000;
        pm_compose();                                    /* the screen draws the page itself (the PC's scene is ignored) */
    }
}

/* ---- wifi page ---- */

static void build_wifi(void)
{
    /* drawn by the PC as a scene: no plain layout (without the PC there'd be no data for it anyway). Fewer objects
       = faster page builds: every object slows the next allocation down a little, across all pages. */
    lv_obj_t *s = new_screen();
    scene_host(s, VP_WIFI);                     /* without the PC: the themed "waiting for your computer" card */
    NW->scr[VP_WIFI] = s;
}

/* (old LVGL Wi-Fi drawer removed Dec 12: scene-only page) */

/* ---- notes page ---- */

static void build_notes(void)
{
    lv_obj_t *s = new_screen(), *t;
    u32 i;
    t = new_label(s, 12, 6, 80, 16, FONT_BOLD_12, C_GREY, ALIGN_LEFT, LONG_DOT);
    lv_label_set_text(t, "NOTES");
    NW->nt_count = new_label(s, 64, 6, 80, 16, FONT_BOLD_12, C_DIM, ALIGN_LEFT, LONG_DOT);
    NW->nt_tag = new_label(s, 140, 6, 168, 16, FONT_BOLD_12, C_DIM, ALIGN_RIGHT, LONG_DOT);
    NW->nt_hl = new_rect(s, 6, 25, 0, 0, C_TILE, 6);
    for (i = 0; i < NT_LINES; i++) {
        lv_coord_t y = 26 + i * 24;
        NW->nt_dot[i] = lv_img_create(s);          /* checkbox */
        lv_obj_set_pos(NW->nt_dot[i], 12, y + 4);
        NW->nt_src[i] = 0;
        NW->nt_line[i] = new_label(s, 34, y, 274, 22, FONT_REGULAR_17, C_WHITE, ALIGN_LEFT, LONG_CLIP);
        NW->nt_mode[i] = LONG_CLIP;
        NW->nt_col[i] = 0;
    }
    NW->tx_shown[1] = NW->tx_seq[1] - 1;
    scene_host(s, VP_NOTES);     /* the PC draws it as a scene (accent colours); this plain layout is the fallback */
    NW->scr[VP_NOTES] = s;
}

static void draw_notes(void)
{
    char (*f)[TX_LEN] = NW->tx_live[1];
    u32 cur = NW->tx_num[1][0], typing = NW->tx_num[1][1] & 1, done = NW->tx_num[1][2], used = NW->tx_num[1][3], i;
    for (i = 0; i < NT_LINES; i++) {
        /* the line being typed is clipped (the PC sends its end); the others scroll to show everything */
        u8 mode = typing && i == cur ? LONG_CLIP : LONG_SCROLL_CIRCULAR;
        u8 col = (done >> i) & 1;
        const void *src = !((used >> i) & 1) ? 0 : col ? (const void *)chk_on : (const void *)chk_off;
        if (mode != NW->nt_mode[i]) { NW->nt_mode[i] = mode; lv_label_set_long_mode(NW->nt_line[i], mode); }
        lv_label_set_text(NW->nt_line[i], f[i]);
        if (col != NW->nt_col[i]) {
            NW->nt_col[i] = col;
            style_text_color(NW->nt_line[i], lv_color_hex(col ? C_DIM : C_WHITE), 0);
        }
        if (src != NW->nt_src[i]) {
            NW->nt_src[i] = src;
            if (src) { lv_img_set_src(NW->nt_dot[i], src); lv_obj_set_size(NW->nt_dot[i], 14, 14); }
            else lv_obj_set_size(NW->nt_dot[i], 0, 0);
        }
    }
    lv_label_set_text(NW->nt_tag, f[6]);
    style_text_color(NW->nt_tag, lv_color_hex(typing ? C_ACCENT : C_DIM), 0);
    lv_label_set_text(NW->nt_count, f[7]);
    if (typing && cur < NT_LINES) {
        lv_obj_set_pos(NW->nt_hl, 6, 25 + cur * 24);
        lv_obj_set_size(NW->nt_hl, 308, 24);
        style_bg_color(NW->nt_hl, lv_color_hex(accent_tint(18)), 0);
    } else {
        lv_obj_set_size(NW->nt_hl, 0, 0);
    }
}

/* ---- storage page: up to 3 drives, written by the PC (text page 2) ---- */

static void build_drives(void)
{
    /* drawn by the PC as a scene: no plain layout (without the PC there'd be no data for it anyway). Fewer objects
       = faster page builds: every object slows the next allocation down a little, across all pages. */
    lv_obj_t *s = new_screen();
    scene_host(s, VP_DRIVES);                     /* without the PC: the themed "waiting for your computer" card */
    NW->scr[VP_DRIVES] = s;
}

/* (old LVGL Drives drawer removed Dec 12: scene-only page) */

/* ---- pet page (text page 3): fields 0 name, 1 stage, 2 message, 3-6 actions;
 *      nums 0-3 stats %, 4 selected action, 5/6 frame slots (6 = 0xFF: no animation), 7 mess slot or 0xFF */

static void build_pet(void)
{
    /* the pet's room is drawn by the PC as a scene (the pet, its stats and menu included): no plain layout. Fewer
       objects = faster builds, and without the PC the pet couldn't live anyway. */
    lv_obj_t *s = new_screen();
    scene_host(s, VP_PET);                     /* without the PC: the themed "waiting for your computer" card */
    NW->scr[VP_PET] = s;
}

/* A picture slot ready to show: real-size pictures straight from their memory, enlarged pixel art
   through a 3-entry cache of display copies (only what's on screen is ever full size). */
static u32 slot_w(u32 sl) { return (u32)NW->pet_w[sl] * (NW->pet_k[sl] ? NW->pet_k[sl] : 1); }
static u32 slot_h(u32 sl) { return (u32)NW->pet_h[sl] * (NW->pet_k[sl] ? NW->pet_k[sl] : 1); }

static const void *slot_src(u32 sl)
{
    u32 k, i, best = 0, w, h, W, x, y, dx, dy;
    const u16 *src;
    u16 *dst;
    if (sl >= PET_SLOTS || !NW->pet_ok[sl] || !NW->slot_mem[sl]) return 0;
    k = NW->pet_k[sl] ? NW->pet_k[sl] : 1;
    if (k == 1) return (const void *)NW->pet_dsc[sl];
    NW->view_tick++;
    for (i = 0; i < 3; i++)
        if (NW->view_px[i] && NW->view_slot[i] == sl + 1 && NW->view_ver[i] == NW->slot_ver[sl]) { NW->view_use[i] = NW->view_tick; return NW->view_dsc[i]; }
    for (i = 1; i < 3; i++) if (NW->view_use[i] < NW->view_use[best]) best = i;   /* least recently used */
    if (!NW->view_px[best]) NW->view_px[best] = lv_mem_alloc(80 * 80 * 2);
    if (!NW->view_px[best]) return 0;
    w = NW->pet_w[sl]; h = NW->pet_h[sl]; W = w * k;
    src = (const u16 *)NW->slot_mem[sl]; dst = NW->view_px[best];
    for (y = 0; y < h; y++)
        for (x = 0; x < w; x++) {
            u16 c = src[y * w + x];
            for (dy = 0; dy < k; dy++) for (dx = 0; dx < k; dx++) dst[(y * k + dy) * W + x * k + dx] = c;
        }
    NW->view_dsc[best][0] = 4u | (W << 10) | ((h * k) << 21);
    NW->view_dsc[best][1] = W * h * k * 2;
    NW->view_dsc[best][2] = (u32)dst;
    NW->view_slot[best] = sl + 1; NW->view_ver[best] = NW->slot_ver[sl]; NW->view_use[best] = NW->view_tick;
    return NW->view_dsc[best];
}


/* (old LVGL pet drawer removed Dec 12: the pet page is a scene the PC draws) */

/* (old pet tick removed Dec 12: it returned at once - pet_name was never created) */

/* ---- settings page (text page 4): fields 0-5 names, 6-11 values, 12 hint;
 *      nums 0 highlighted row, 1 editing (value turns green) ---- */

static void build_settings(void)
{
    /* drawn on the screen itself as a scene (se_compose: a picture of the keyboard and the list), PC or not */
    lv_obj_t *s = new_screen();
    scene_host(s, VP_SETTINGS);
    NW->scr[VP_SETTINGS] = s;
}

/* (the old LVGL list drawer for Settings was removed: Settings has been a scene drawn by se_compose since Dec 10) */

/* ---- block breaker ---- */
#define BK_PW 46
#define BK_PY (BK_H - 8)
#define BK_BALL 5

static void bk_fill(s32 x, s32 y, s32 w, s32 h, u16 c)
{
    s32 i, j;
    if (x < 0) { w += x; x = 0; }
    if (y < 0) { h += y; y = 0; }
    if (x + w > BK_W) w = BK_W - x;
    if (y + h > BK_H) h = BK_H - y;
    for (j = 0; j < h; j++) {
        u16 *row = NW->bk_px + (y + j) * BK_W + x;
        for (i = 0; i < w; i++) row[i] = c;
    }
}

static void bk_brick_rect(u32 k, s32 *x, s32 *y)
{
    *x = (k % BK_COLS) * 30 + 1;
    *y = 6 + (k / BK_COLS) * 10;
}

static void bk_reset_ball(void)
{
    NW->bk_bx = (NW->bk_px_x + BK_PW / 2 - BK_BALL / 2) << 4;
    NW->bk_by = (BK_PY - BK_BALL - 1) << 4;
    NW->bk_vx = 12; NW->bk_vy = -16;                    /* 1/16 px per 5 ms: ~200 px/s up */
    NW->bk_state = 0;                                   /* waiting for a knob press */
}

static void bk_status(void)
{
    char b[40], *e = b;
    u32 i;
    e = put_str(e, "BLOCKS   SCORE ");
    e = put_int(e, (int)NW->bk_score_n);
    e = put_str(e, "   LIVES ");
    for (i = 0; i < NW->bk_lives; i++) *e++ = '*';
    *e = 0;
    lv_label_set_text(NW->bk_score, b);
    lv_label_set_text(NW->bk_msg, NW->bk_state == 0 ? "Turn to move - press to launch"
                                  : NW->bk_state == 2 ? (NW->bk_left ? "Game over - press to leave" : "You cleared it! Press to leave")
                                  : "");
}

static void bk_new_game(void)
{
    static const u32 rowc[BK_ROWS] = {C_RED, C_ORANGE, C_SUN, C_GREEN, C_RAIN};
    u32 k;
    s32 x, y;
    bk_fill(0, 0, BK_W, BK_H, to565(0x181818));
    for (k = 0; k < BK_COLS * BK_ROWS; k++) {
        NW->bk_brick[k] = 1;
        bk_brick_rect(k, &x, &y);
        bk_fill(x, y, 28, 8, to565(rowc[k / BK_COLS]));
    }
    NW->bk_left = BK_COLS * BK_ROWS;
    NW->bk_score_n = 0;
    NW->bk_lives = 3;
    NW->bk_px_x = (BK_W - BK_PW) / 2;
    bk_fill(NW->bk_px_x, BK_PY, BK_PW, 5, to565(C_WHITE));
    bk_reset_ball();
    bk_fill(NW->bk_bx >> 4, NW->bk_by >> 4, BK_BALL, BK_BALL, to565(C_WHITE));
}

static void build_breakout(void)
{
    lv_obj_t *s = new_screen();
    NW->bk_img = lv_img_create(s);                     /* first, so the texts draw on top of it */
    lv_obj_set_pos(NW->bk_img, 10, 24);
    lv_obj_set_size(NW->bk_img, 0, 0);
    NW->bk_score = new_label(s, 10, 5, 300, 16, FONT_BOLD_12, C_GREY, ALIGN_LEFT, LONG_DOT);
    NW->bk_msg = new_label(s, 0, 110, 320, 16, FONT_BOLD_12, C_WHITE, ALIGN_CENTER, LONG_DOT);
    NW->scr[VP_BREAK] = s;
}

static void tick_breakout(void)
{
    s32 nx, ny, cx, cy, k, old_x, old_y;
    u32 changed = 0;
    if (NW->bk_start) {
        NW->bk_start = 0;
        if (!NW->bk_px) {
            NW->bk_px = safe_alloc(BK_W * BK_H * 2);
            if (!NW->bk_px) return;
            NW->bk_dsc[0] = 4u | ((u32)BK_W << 10) | ((u32)BK_H << 21);
            NW->bk_dsc[1] = BK_W * BK_H * 2;
            NW->bk_dsc[2] = (u32)NW->bk_px;
        }
        if (!NW->scr[VP_BREAK]) build_breakout();
        bk_new_game();
        NW->bk_move = 0; NW->bk_launch = 0; NW->bk_quit = 0;
        PAGE_COUNTER = PAGE_WEATHER;
        show_page(VP_BREAK);
        lv_img_set_src(NW->bk_img, NW->bk_dsc);
        lv_obj_set_size(NW->bk_img, BK_W, BK_H);
        bk_status();
        NW->bk_shown_score = 0;
        return;
    }
    if (NW->active != VP_BREAK || !NW->bk_px) return;
    if (NW->bk_quit) {                                    /* back to the pet, memory handed back */
        NW->bk_quit = 0;
        show_page(VP_PET);
        lv_obj_set_size(NW->bk_img, 0, 0);
        lv_mem_free_fn(NW->bk_px);
        NW->bk_px = 0;
        return;
    }
    {
        u32 now = UPTIME_MS;
        NW->bk_ms = now - NW->bk_last;                    /* real time since the last frame */
        if (NW->bk_ms < 30) return;                       /* at most ~33 frames a second */
        NW->bk_last = now;
        if (NW->bk_ms > 200) NW->bk_ms = 200;             /* after a stall don't jump across the board */
    }
    if (NW->bk_move) {                                    /* paddle */
        s32 px = NW->bk_px_x + NW->bk_move * 20;
        NW->bk_move = 0;
        if (px < 0) px = 0;
        if (px > BK_W - BK_PW) px = BK_W - BK_PW;
        if (px != NW->bk_px_x) {
            bk_fill(NW->bk_px_x, BK_PY, BK_PW, 5, to565(0x181818));
            NW->bk_px_x = px;
            bk_fill(px, BK_PY, BK_PW, 5, to565(C_WHITE));
            changed = 1;
        }
    }
    if (NW->bk_launch) {
        NW->bk_launch = 0;
        if (NW->bk_state == 0) { NW->bk_state = 1; bk_status(); }
        else if (NW->bk_state == 2) { NW->bk_quit = 1; return; }
    }
    old_x = NW->bk_bx >> 4; old_y = NW->bk_by >> 4;
    if (NW->bk_state == 0) {                              /* ball rides on the paddle */
        NW->bk_bx = (NW->bk_px_x + BK_PW / 2 - BK_BALL / 2) << 4;
    } else if (NW->bk_state == 1) {
        u32 step, steps = NW->bk_ms / 10;                 /* one sub-step per 10 ms of real time (~100 px/s to start) */
        for (step = 0; step < steps && NW->bk_state == 1; step++) {
            nx = NW->bk_bx + NW->bk_vx;
            ny = NW->bk_by + NW->bk_vy;
            if (nx < 0) { nx = -nx; NW->bk_vx = -NW->bk_vx; }
            if (nx > (BK_W - BK_BALL) << 4) { nx = 2 * ((BK_W - BK_BALL) << 4) - nx; NW->bk_vx = -NW->bk_vx; }
            if (ny < 0) { ny = -ny; NW->bk_vy = -NW->bk_vy; }
            cx = (nx >> 4) + BK_BALL / 2; cy = (ny >> 4) + BK_BALL / 2;
            if (NW->bk_vy > 0 && cy + BK_BALL / 2 >= BK_PY && cy < BK_PY + 5 &&
                cx >= NW->bk_px_x - 2 && cx <= NW->bk_px_x + BK_PW + 2) {
                s32 hit = cx - (NW->bk_px_x + BK_PW / 2);    /* steer by where it lands */
                NW->bk_vy = -NW->bk_vy;
                NW->bk_vx = hit * 2 / 3;                          /* gentler steering */
                if (NW->bk_vx > -4 && NW->bk_vx < 4) NW->bk_vx = NW->bk_vx < 0 ? -4 : 4;
                ny = (BK_PY - BK_BALL - 1) << 4;
            }
            if (cy >= 6 && cy < 6 + BK_ROWS * 10) {
                k = ((cy - 6) / 10) * BK_COLS + cx / 30;
                if (k >= 0 && k < BK_COLS * BK_ROWS && NW->bk_brick[k]) {
                    s32 bx, by;
                    NW->bk_brick[k] = 0;
                    bk_brick_rect((u32)k, &bx, &by);
                    bk_fill(bx, by, 28, 8, to565(0x181818));
                    NW->bk_vy = -NW->bk_vy;
                    NW->bk_score_n++;
                    NW->bk_left--;
                    if (NW->bk_score_n % 3 == 0) {                 /* a little faster every 3 bricks */
                        if (NW->bk_vy < 0 && NW->bk_vy > -28) NW->bk_vy--;
                        if (NW->bk_vy > 0 && NW->bk_vy < 28) NW->bk_vy++;
                    }
                    if (!NW->bk_left) NW->bk_state = 2;
                }
            }
            NW->bk_bx = nx; NW->bk_by = ny;
            if ((ny >> 4) > BK_H) {                       /* missed */
                NW->bk_lives--;
                if (NW->bk_lives) bk_reset_ball(); else NW->bk_state = 2;
                bk_status();
            }
        }
    }
    if ((NW->bk_bx >> 4) != old_x || (NW->bk_by >> 4) != old_y || changed) {
        bk_fill(old_x, old_y, BK_BALL, BK_BALL, to565(0x181818));
        bk_fill(NW->bk_px_x, BK_PY, BK_PW, 5, to565(C_WHITE));      /* ball may have overlapped it */
        if (NW->bk_state != 2 || NW->bk_lives)
            bk_fill(NW->bk_bx >> 4, NW->bk_by >> 4, BK_BALL, BK_BALL, to565(C_WHITE));
        lv_obj_invalidate(NW->bk_img);
    }
    if (NW->bk_score_n != NW->bk_shown_score || NW->bk_state == 2) {
        if (NW->bk_score_n != NW->bk_shown_score || NW->bk_lives == 0 || NW->bk_left == 0) {
            NW->bk_shown_score = NW->bk_score_n;
            bk_status();
        }
    }
}

static const signed char SIN[256];
static u32 vz_dist(s32 dx, s32 dy);
static u32 vz_angle(s32 dx, s32 dy);

/* safe dial: 80x80, numbers 0-99 around the rim (ticks every 2, long ticks every 10), red pointer on top */
#define DL 80
static void draw_dial(u32 pos)
{
    s32 x, y;
    u32 rot = pos * 256 / 100;
    u16 face = nw_col(0x3A3A3A), rim = nw_col(0x5A5A5A), tick = nw_col(0xE6E6E6), bg = nw_col(C_BG), red = nw_col(0xFF4D4F), knob = nw_col(0x202020);
    for (y = 0; y < DL; y++) {
        u16 *row = NW->gm_dial_px + y * DL;
        for (x = 0; x < DL; x++) {
            s32 dx = x - DL / 2, dy = y - DL / 2;
            u32 d = vz_dist(dx, dy), a = (vz_angle(dx, -dy) + 64 + rot) & 255;   /* 0 at the top, turns with pos */
            u16 c = bg;
            if (d <= 38) {
                c = d >= 36 ? rim : face;
                if (d >= 28 && d < 35) {
                    u32 n = a * 100 / 256;                       /* which number this spoke points at */
                    u32 frac = (a * 100) % 256;
                    if (frac < 40 && (n % 10 == 0 || (d >= 31 && n % 2 == 0))) c = tick;
                }
                if (d < 14) c = d < 12 ? knob : rim;            /* centre spindle */
            }
            if (dy < -34 && dy > -40 && dx * dx < 9 - (dy + 40) / 2) c = red;   /* fixed pointer */
            row[x] = c;
        }
    }
}

/* ---- pet games' screen (text page 6): fields 0 title, 1 score, 2 lives, 3 big line, 4-7 choice tiles, 8 message;
 *      nums 0/1/2 picture slots left/centre/right (0xFF none), 3 highlighted tile (0xFF none),
 *      4 pick-bar marker 0-100 (0xFF = no bar), 5 zone start, 6 zone width (0 = hidden), 7 tile colours (1 = Echo pads) ---- */

static void build_game(void)
{
    lv_obj_t *s = new_screen();
    u32 i;
    static const lv_coord_t px[3] = {24, 120, 256}, py[3] = {50, 28, 50};
    NW->gm_title = new_label(s, 12, 4, 140, 16, FONT_BOLD_12, C_ACCENT, ALIGN_LEFT, LONG_DOT);
    NW->gm_score = new_label(s, 110, 4, 100, 16, FONT_BOLD_12, C_WHITE, ALIGN_CENTER, LONG_DOT);
    NW->gm_lives = new_label(s, 210, 4, 98, 16, FONT_BOLD_12, C_RED, ALIGN_RIGHT, LONG_DOT);
    NW->gm_track = new_rect(s, 12, 22, 0, 0, C_TRACK, 2);
    NW->gm_fill = new_rect(s, 12, 22, 0, 0, C_ACCENT, 2);
    for (i = 0; i < 3; i++) {
        NW->gm_pic[i] = lv_img_create(s);
        lv_obj_set_pos(NW->gm_pic[i], px[i], py[i]);
        lv_obj_set_size(NW->gm_pic[i], 0, 0);
        NW->gm_src[i] = 0;
    }
    NW->gm_bar = new_rect(s, 40, 98, 0, 0, C_RTRACK, 5);
    NW->gm_zone = new_rect(s, 40, 98, 0, 0, 0x2E6B45, 5);
    NW->gm_mark = new_rect(s, 40, 95, 0, 0, C_WHITE, 3);
    NW->gm_big = new_label(s, 0, 110, 320, 26, FONT_REGULAR_21, C_WHITE, ALIGN_CENTER, LONG_DOT);
    for (i = 0; i < 4; i++) {
        NW->gm_tile[i] = new_rect(s, 8 + i * 77, 140, 0, 0, C_TILE, 8);
        NW->gm_tlab[i] = new_label(NW->gm_tile[i], 0, 6, 73, 16, FONT_BOLD_12, C_WHITE, ALIGN_CENTER, LONG_DOT);
    }
    NW->gm_msg = new_label(s, 0, 146, 320, 16, FONT_BOLD_12, C_GREY, ALIGN_CENTER, LONG_DOT);
    NW->gm_dial = lv_img_create(s);
    lv_obj_set_pos(NW->gm_dial, 120, 26);
    lv_obj_set_size(NW->gm_dial, 0, 0);
    NW->gm_dial_pos = 0xFFFFFFFFu;
    NW->gm_t_drawn = 0xFFFFFFFFu; NW->gm_fill_col = 0;
    NW->tx_shown[6] = NW->tx_seq[6] - 1;
    NW->scr[VP_GAME] = s;
}

static void draw_game(void)
{
    static const u32 pad[4] = {0xFF4D4F, 0xFFC83D, 0x1ED760, 0x4FA3FF}, pad_dim[4] = {0x5A2224, 0x5A4A1E, 0x1E4A2E, 0x22405E};
    char (*f)[TX_LEN] = NW->tx_live[6];
    volatile u8 *n = NW->tx_num[6];
    u32 i, any_tile = 0;
    lv_label_set_text(NW->gm_title, f[0]);
    lv_label_set_text(NW->gm_score, f[1]);
    lv_label_set_text(NW->gm_lives, f[2]);
    lv_label_set_text(NW->gm_big, f[3]);
    for (i = 0; i < 3; i++) {
        u32 sl = n[i];
        const void *src = slot_src(sl);
        if (src != NW->gm_src[i]) {
            NW->gm_src[i] = src;
            if (src) { lv_img_set_src(NW->gm_pic[i], src); lv_obj_set_size(NW->gm_pic[i], slot_w(sl), slot_h(sl)); }
            else lv_obj_set_size(NW->gm_pic[i], 0, 0);
        }
    }
    for (i = 0; i < 4; i++) {
        u32 on = f[4 + i][0] != 0, hl = n[3] == i;
        if (on) any_tile = 1;
        lv_obj_set_size(NW->gm_tile[i], on ? 73 : 0, on ? 28 : 0);
        lv_label_set_text(NW->gm_tlab[i], f[4 + i]);
        if (n[7] == 1) style_bg_color(NW->gm_tile[i], lv_color_hex(hl ? pad[i] : pad_dim[i]), 0);
        else style_bg_color(NW->gm_tile[i], lv_color_hex(hl ? C_ACCENT : C_TILE), 0);
        style_text_color(NW->gm_tlab[i], lv_color_hex(hl ? C_ICON : C_WHITE), 0);
    }
    lv_label_set_text(NW->gm_msg, any_tile ? "" : f[8]);
    if (n[7] == 2 && n[4] <= 100) {                       /* safe dial in the middle, turned by the knob */
        if (!NW->gm_dial_px) {
            NW->gm_dial_px = safe_alloc(DL * DL * 2);
            NW->gm_dial_dsc[0] = 4u | ((u32)DL << 10) | ((u32)DL << 21);
            NW->gm_dial_dsc[1] = DL * DL * 2;
            NW->gm_dial_dsc[2] = (u32)NW->gm_dial_px;
            NW->gm_dial_pos = 0xFFFFFFFFu;
        }
        if (NW->gm_dial_px && n[4] != NW->gm_dial_pos) {
            NW->gm_dial_pos = n[4];
            draw_dial(n[4]);
            lv_img_set_src(NW->gm_dial, NW->gm_dial_dsc);
            lv_obj_set_size(NW->gm_dial, DL, DL);
            lv_obj_invalidate(NW->gm_dial);
        }
        lv_obj_set_size(NW->gm_bar, 0, 0); lv_obj_set_size(NW->gm_zone, 0, 0); lv_obj_set_size(NW->gm_mark, 0, 0);
        return;
    }
    if (NW->gm_dial_px) {                                 /* leaving the safe: dial memory back */
        lv_obj_set_size(NW->gm_dial, 0, 0);
        lv_mem_free_fn(NW->gm_dial_px);
        NW->gm_dial_px = 0;
    }
    if (n[4] <= 100) {                                    /* lock-pick bar */
        u32 zx = 40 + n[5] * 240 / 100, zw = n[6] * 240 / 100;
        lv_obj_set_size(NW->gm_bar, 240, 10);
        lv_obj_set_pos(NW->gm_zone, (lv_coord_t)zx, 98);
        lv_obj_set_size(NW->gm_zone, (lv_coord_t)zw, zw ? 10 : 0);
        lv_obj_set_pos(NW->gm_mark, (lv_coord_t)(40 + n[4] * 240 / 100 - 3), 94);
        lv_obj_set_size(NW->gm_mark, 6, 18);
    } else {
        lv_obj_set_size(NW->gm_bar, 0, 0); lv_obj_set_size(NW->gm_zone, 0, 0); lv_obj_set_size(NW->gm_mark, 0, 0);
    }
}

static void tick_game(void)
{
    if (NW->gm_open) {
        NW->gm_open = 0;
        if (!NW->scr[VP_GAME]) build_game();
        PAGE_COUNTER = PAGE_WEATHER;
        show_page(VP_GAME);
        return;
    }
    if (NW->active != VP_GAME || !NW->scr[VP_GAME]) return;
    if (NW->gm_quit) { NW->gm_quit = 0; NW->gm_t_on = 0; show_page(VP_PET); return; }
    if (NW->tx_seq[6] != NW->tx_shown[6]) { NW->tx_shown[6] = NW->tx_seq[6]; draw_game(); }
    {                                                     /* countdown bar, animated here */
        u32 w = 0, c = C_ACCENT;
        if (NW->gm_t_on && NW->gm_t_total) {
            u32 el = UPTIME_MS - NW->gm_t_start;
            w = el >= NW->gm_t_total ? 0 : 296 - el * 296 / NW->gm_t_total;
            c = w > 197 ? C_ACCENT : w > 98 ? 0xFFC83D : C_RED;   /* plenty of time: the accent; then amber, red */
            w = (w + 3) / 4 * 4;                          /* redraw in 4 px steps */
        }
        if (w != NW->gm_t_drawn) {
            NW->gm_t_drawn = w;
            lv_obj_set_size(NW->gm_track, NW->gm_t_on ? 296 : 0, NW->gm_t_on ? 5 : 0);
            lv_obj_set_size(NW->gm_fill, (lv_coord_t)w, w ? 5 : 0);
            if (c != NW->gm_fill_col) { NW->gm_fill_col = c; style_bg_color(NW->gm_fill, lv_color_hex(c), 0); }
        }
    }
}

/* ---- apps page (text page 5): fields 0 title, 1 header right, 2 big line, 3-7 lines, 8 footer;
 *      nums 0 picture slot (0xFF none), 1 mode (1 = visualizer), 2 -, 3 -, 4 highlighted line (0xFF none) ---- */

/* A scene canvas (picture + 12 labels) on page vp, above what the page already has. */
static void scene_host(lv_obj_t *s, u32 vp)
{
    u32 i;
    NW->scv_curtain[vp] = new_rect(s, 0, 0, 0, 0, 0x0D111A, 0);   /* hidden until scenes arrive */
    /* the syncing card on the curtain (empty until needed; the scene's picture covers it when it lands) */
    NW->sy_title[vp] = new_label(s, 0, 56, 320, 28, FONT_REGULAR_21, C_ACCENT, ALIGN_CENTER, LONG_DOT);
    NW->sy_sub[vp] = new_label(s, 0, 88, 320, 20, FONT_REGULAR_17, C_GREY, ALIGN_CENTER, LONG_DOT);
    NW->sy_hint[vp] = new_label(s, 0, 134, 320, 16, FONT_BOLD_12, C_DIM, ALIGN_CENTER, LONG_DOT);
    NW->sy_track[vp] = new_rect(s, 100, 120, 0, 0, 0x1E2633, 2);
    NW->sy_bar[vp] = new_rect(s, 100, 120, 0, 0, C_ACCENT, 2);
    NW->scv_img[vp] = lv_img_create(s);
    lv_obj_set_pos(NW->scv_img[vp], 0, 0);
    lv_obj_set_size(NW->scv_img[vp], 0, 0);
    for (i = 0; i < 12; i++) NW->scv_lbl[vp][i] = new_label(s, 0, 0, 0, 0, FONT_BOLD_12, C_WHITE, ALIGN_LEFT, LONG_DOT);
}

static void build_radar(void)
{
    lv_obj_t *s = new_screen();
    scene_host(s, VP_RADAR);
    NW->scr[VP_RADAR] = s;
}


#if NW_DICE
/* ---- dice, run by the screen (no PC): d6, d20, coin, 8-ball, spin the bottle, picker. Turn = roll, press = next
 * mode. The same drawing as the PC's dice page, in whole numbers (angles 0..255 round the circle). ---- */
static const u16 DC_DUR[6] = {1100, 1100, 1100, 1700, 2800, 1100};      /* ms a roll animates */
static const char *const DC_NAME[6] = {"D6", "D20", "COIN FLIP", "8-BALL", "SPIN THE BOTTLE", "PICKER"};
static const char *const DC_8[20] = {"Absolutely", "Without a doubt", "Count on it", "Looking good", "Yes!", "The stars say yes",
    "Most likely", "Go for it", "Probably", "Ask again later", "Hmm... unclear", "Can't say right now", "Focus and ask again",
    "Maybe tomorrow", "Not likely", "Doubtful", "No way", "Don't bet on it", "The stars say no", "Nope"};
static const char *const DC_PICK[4] = {"Pizza", "Tacos", "Sushi", "Burgers"};
static u32 dc_rand(u32 n) { NW->dc_seed = NW->dc_seed * 1664525u + 1013904223u + UPTIME_MS; return (NW->dc_seed >> 16) % n; }
static u32 dc_abs(s32 v) { return (u32)(v < 0 ? -v : v); }

static void dc_compose(void)
{
    char b[40];
    u32 mode = NW->dc_mode % 6, acc = C_ACCENT, k, shadow = 0x100D1E;
    u32 t = NW->dc_at ? UPTIME_MS - NW->dc_at : 99999, dur = DC_DUR[mode], rolling = t < dur, p = rolling ? t * 256 / dur : 256;
    s32 bounce = rolling ? (s32)(dc_abs(SIN[(p * 384 / 256) & 255]) * 26 * (256 - p) / (127 * 256)) : 0;
    const char *msg = 0;
    sb_at = 0;
    sb_grad(0, 0, 320, 172, 0x17142A, 0x09080F);
    sb_ellipse(160, 92, 112, 66, 0x14112A); sb_ellipse(160, 92, 86, 54, 0x18142F); sb_ellipse(160, 92, 60, 40, 0x1B1735);
    { u8 tb[10] = {10, 0, 0, 0, 64, 1, 18, 0, 0, 110}; sb_put(tb, 10); }    /* darker title strip */
    sb_circle(14, 11, 4, acc);
    sb_text(24, 3, 160, 0, 0, 0xFFFFFF, DC_NAME[mode]);
    if (mode == 0) {                                     /* d6 */
        static const u8 PIP[6][13] = {{1, 32, 32}, {2, 18, 18, 46, 46}, {3, 18, 18, 32, 32, 46, 46}, {4, 18, 18, 46, 18, 18, 46, 46, 46},
            {5, 18, 18, 46, 18, 32, 32, 18, 46, 46, 46}, {6, 18, 16, 46, 16, 18, 32, 46, 32, 18, 48, 46, 48}};
        u32 face = rolling ? 1 + dc_rand(6) : NW->dc_fresh ? 6 : NW->dc_res, i;
        s32 size = rolling ? 58 + SIN[(t / 4) & 255] * 7 / 127 : 64;
        s32 cx = 160 + (rolling ? SIN[(p * 1263 / 256) & 255] * 34 * (s32)(256 - p) / (127 * 256) : 0), cy = 80 - bounce, x, y, r = size / 10 + 1;
        sb_ellipse(cx, 132, size / 2 - bounce / 4, 6, shadow);
        x = cx - size / 2; y = cy - size / 2;
        sb_box(2, x + 3, y + 4, size, size, 12, 0x05040A);
        sb_box(2, x, y, size, size, 12, 0xD9D4E8);
        sb_box(2, x + 3, y + 3, size - 6, size - 8, 10, 0xF7F5FC);
        for (i = 0; i < PIP[face - 1][0]; i++)
            sb_circle(x + PIP[face - 1][1 + i * 2] * size / 64, y + PIP[face - 1][2 + i * 2] * size / 64, r, face == 1 ? 0xE5484D : 0x221F2E);
        if (!rolling) { char *q = put_str(b, "You rolled "); put_int(q, (int)face); msg = NW->dc_fresh ? "Turn the knob to roll!" : b; }
    } else if (mode == 1) {                              /* d20 */
        u32 n = rolling ? 1 + dc_rand(20) : NW->dc_fresh ? 0 : NW->dc_res;
        s32 cx = 160, cy = 78 - bounce, wob = rolling ? SIN[(t / 4) & 255] * 20 * (s32)(256 - p) / (127 * 256) : 0, rr;
        sb_ellipse(160, 132, 34 - bounce / 4, 6, shadow);
        for (k = 0; k < 6; k++) {
            u32 a0 = (u32)(wob + (s32)(k * 256 / 6)), a1 = (u32)(wob + (s32)((k + 1) * 256 / 6));
            sb_tri(cx, cy, cx + sb_sin(a0, 40), cy - sb_sin(a0 + 64, 40), cx + sb_sin(a1, 40), cy - sb_sin(a1 + 64, 40), k & 1 ? 0x5A2FB8 : 0x6D3FD1);
        }
        for (rr = 24; rr >= 14; rr -= 10)
            sb_tri(cx + sb_sin((u32)wob, rr), cy - sb_sin((u32)wob + 64, rr), cx + sb_sin((u32)wob + 85, rr), cy - sb_sin((u32)wob + 149, rr),
                   cx + sb_sin((u32)wob + 171, rr), cy - sb_sin((u32)wob + 235, rr), rr == 24 ? 0x8B5CF6 : 0x9F77FA);
        put_int(b, n ? (int)n : 20);
        sb_text(cx - 30, cy - 13, 60, 2, 1, 0xFFFFFF, b);
        if (!rolling) { char *q = put_str(b, "You rolled "); put_int(q, (int)n);
            msg = !n ? "Turn the knob to roll!" : n == 20 ? "Natural 20!" : n == 1 ? "Critical miss..." : b; }
    } else if (mode == 2) {                              /* coin */
        u32 heads = NW->dc_res == 0, spin = rolling ? p * 896 / 256 : heads ? 0 : 128;
        s32 w = (s32)dc_abs(SIN[(spin + 64) & 255]) * 34 / 127, front = SIN[(spin + 64) & 255] >= 0, cy = 80 - (rolling ? SIN[(p / 2) & 255] * 22 / 127 : 0);
        if (w < 3) w = 3;
        sb_ellipse(160, 132, 30 - (s32)dc_abs(cy - 80) / 3, 6, shadow);
        sb_ellipse(160, cy + 3, w, 34, 0x8A6A16);
        sb_ellipse(160, cy, w, 34, front ? 0xF5C542 : 0xD9DDE3);
        if (w > 14) {
            sb_ellipse(160, cy, w * 4 / 5, 27, front ? 0xE0A82E : 0xB9BFC8);
            sb_text(130, cy - 13, 60, 2, 1, front ? 0x7A5410 : 0x5A6270, front ? "H" : "T");
            sb_ellipse(160 - w / 3, cy - 18, w / 6 > 2 ? w / 6 : 2, 5, 0xFFF4C2);
        }
        if (!rolling) msg = NW->dc_fresh ? "Turn the knob to flip!" : heads ? "HEADS" : "TAILS";
    } else if (mode == 3) {                              /* 8-ball: shake, the window clouds, the answer floats up */
        u32 shaking = rolling && p < 166, fade = shaking ? 166 - p : 0;
        s32 shake = shaking ? SIN[(t * 6 / 10) & 255] * 15 * (s32)fade / (127 * 166) : 0, lift = shaking ? (s32)dc_abs(SIN[(t * 4 / 10 + 64) & 255]) * 6 * (s32)fade / (127 * 166) : 0;
        s32 cx = 160 + shake, cy = 82 - lift;
        if (NW->dc_len || NW->dc_q) { sb_box(2, 60, 20, 200, 18, 9, 0x1E1932); sb_text(60, 21, 200, 0, 1, 0xFFFFFF, NW->dc_line); }   /* the typed question */
        sb_ellipse(160, 140, 44 - lift, 6, shadow);
        sb_circle(cx, cy, 54, 0x2C2840); sb_circle(cx, cy, 52, 0x0C0B12);
        sb_ellipse(cx - 18, cy - 26, 18, 9, 0x1B1A26); sb_ellipse(cx - 20, cy - 29, 8, 3, 0x34324A);
        if (NW->dc_fresh && !rolling) {
            sb_circle(cx, cy, 24, 0xF3F1F8);
            sb_text(cx - 24, cy - 14, 48, 2, 1, 0x0B0A10, "8");
            sb_text(0, 140, 320, 0, 1, sb_mix(acc, 0xFFFFFF, 115), "Ask a question, then turn the knob");
        } else {
            sb_circle(cx, cy, 33, 0x1E1C33); sb_circle(cx, cy, 31, 0x081032);
            if (shaking) { for (k = 0; k < 6; k++) { u32 a = t * 13 / 100 + k * 43; sb_circle(cx + sb_sin(a, 15), cy + sb_sin(a + 64, 15), 5, 0x142573); } }
            else {
                s32 tr = rolling ? 27 * (s32)((p - 166) * 256 / 90 < 38 ? 38 : (p - 166) * 256 / 90) / 256 : 27;
                sb_tri(cx - tr, cy - tr * 6 / 10, cx + tr, cy - tr * 6 / 10, cx, cy + tr * 95 / 100, 0x1F3BB8);
                if (!rolling) {                          /* the answer in up to 3 short lines inside the window */
                    const char *a = DC_8[NW->dc_res % 20]; char ln[3][16]; u32 nl = 1, i = 0, j, len = 0;
                    ln[0][0] = 0;
                    while (a[i]) {
                        u32 w = 0; while (a[i + w] && a[i + w] != ' ') w++;
                        if (len && len + 1 + w > 10 && nl < 3) { nl++; len = 0; }
                        if (len) ln[nl - 1][len++] = ' ';
                        for (j = 0; j < w && len < 15; j++) ln[nl - 1][len++] = a[i + j];
                        ln[nl - 1][len] = 0;
                        i += w; while (a[i] == ' ') i++;
                    }
                    for (j = 0; j < nl; j++) sb_text(cx - 34, cy - 7 * (s32)nl - 1 + (s32)j * 14, 68, 0, 1, 0xFFFFFF, ln[j]);
                }
            }
        }
    } else if (mode == 4) {                              /* spin the bottle: fast, slows down, points at one of 12 */
        u32 nn = NW->dc_n[1] ? NW->dc_n[1] : 12, rest = NW->dc_res % nn * 256 / nn, q3 = (256 - p) * (256 - p) / 256 * (256 - p) / 256;
        u32 ang = rolling ? rest - q3 * 5 : rest;        /* 0 = 12 o'clock */
        s32 cx = 160, cy = 92, dx = sb_sin(ang, 118), dy = -sb_sin(ang + 64, 54), len, ux, uy;
        for (k = 0; k < nn; k++) {
            u32 a = k * 256 / nn, hit = !rolling && !NW->dc_fresh && k == NW->dc_res % nn;
            s32 x = cx + sb_sin(a, 118), y = cy - sb_sin(a + 64, 54);
            if (NW->dc_n[1]) {                           /* the players typed on the keyboard */
                sb_box(2, x - 40, y - 9, 80, 18, 9, hit ? acc : sb_mix(acc, 0x0B0A10, 209));
                sb_text(x - 40, y - 8, 80, 0, 1, hit ? 0x0B0A10 : sb_mix(acc, 0xFFFFFF, 115), NW->dc_list[1][k]);
            } else sb_circle(x, y, hit ? 6 : 3, hit ? acc : sb_mix(acc, 0x0B0A10, 178));
        }
        sb_ellipse(cx, cy + 4, 46, 8, shadow);
        len = (s32)se_isqrt_sb((u32)(dx * dx + dy * dy)); if (len < 1) len = 1;
        ux = dx * 256 / len; uy = dy * 256 / len;
#define AT(d) cx + ux * (d) / 256, cy + uy * (d) / 256
        sb_line(AT(-26), AT(16), 18, 0x1F6B45);
        sb_line(AT(-26), AT(16), 12, 0x2E8B57);
        sb_line(AT(16), AT(40), 7, 0x2E8B57);
        sb_circle(AT(43), 4, 0xC9A227);
#undef AT
        if (!rolling) { char *q = put_str(b, "It's "); q = NW->dc_n[1] ? put_str(q, NW->dc_list[1][NW->dc_res % nn]) : put_int(put_str(q, "number "), (int)NW->dc_res + 1); put_str(q, "!");
                        msg = NW->dc_fresh ? "Type names, or turn to spin" : b; }
    } else {                                             /* picker */
        u32 pn = NW->dc_n[0] ? NW->dc_n[0] : 4;
#define PICK(i) (NW->dc_n[0] ? (const char *)NW->dc_list[0][(i) % pn] : DC_PICK[(i) % 4])
        const char *shown = rolling ? PICK(dc_rand(pn)) : NW->dc_fresh ? "Turn to pick" : PICK(NW->dc_res);
        for (k = 0; k < 2; k++) {
            s32 y = 72 + (k ? 34 : -34) - 12;
            sb_box(2, 40, y, 240, 24, 8, 0x1E1932);
            if (rolling) sb_text(40, y + 3, 240, 0, 1, 0x6E6496, PICK(dc_rand(pn)));
        }
        sb_box(2, 33, 56, 260, 40, 12, 0x0A0812);
        sb_box(2, 30, 52, 260, 40, 12, 0x2A2342);
        sb_box(2, 30, 52, 8, 40, 4, acc);
        sb_text(42, 59, 240, 2, 1, 0xFFFFFF, shown);
#undef PICK
    }
    if (msg) sb_text(0, mode == 4 ? 155 : 128, 320, mode == 4 ? 0 : 1, 1, mode == 1 && NW->dc_res == 20 && !NW->dc_fresh ? 0xF5C542 : 0xFFFFFF, msg);
    if ((mode == 4 || mode == 5) && NW->dc_len) {       /* a choice / name being typed */
        char *q = put_str(b, mode == 4 ? "Name: " : "Add: "); q = put_str(q, NW->dc_line); put_str(q, "_  (Enter)");
        sb_box(2, 50, 150, 220, 18, 9, 0x2A2342);
        sb_text(50, 151, 220, 0, 1, 0xFFFFFF, b);
    } else if (mode != 4) {
        static const char *const VERB[6] = {"roll", "roll", "flip", "shake", "spin", "pick"}, *const NX[6] = {"D20", "COIN", "8-BALL", "BOTTLE", "PICKER", "D6"};
        char *q = put_str(b, "Turn: "); q = put_str(q, VERB[mode]); q = put_str(q, "   Press: "); put_str(q, NX[mode]);
        sb_text(0, 155, 320, 0, 1, 0x8A93A3, b);
    }
    sb_commit(APP_DICE);
}
static void dc_key(u32 code)
{
    u32 lo = code & 0xFF, mode = NW->dc_mode % 6;
    if (NW->dc_at && UPTIME_MS - NW->dc_at < DC_DUR[mode] + 150u) return;   /* still rolling */
    if (lo == 0xE9 || lo == 0xEA) {                      /* roll */
        static const u8 N[6] = {6, 20, 2, 20, 12, 4};
        u32 n = mode == 4 && NW->dc_n[1] ? NW->dc_n[1] : mode == 5 && NW->dc_n[0] ? NW->dc_n[0] : N[mode];
        NW->dc_res = (u8)(dc_rand(n) + (mode < 2));
        NW->dc_fresh = 0;
        NW->dc_at = UPTIME_MS | 1;
    } else if (lo == 0xE2) {                             /* next mode */
        NW->dc_mode = (u8)((mode + 1) % 6); NW->dc_fresh = 1; NW->dc_at = 0;
    } else return;
    NW->dc_drawn = 0;
}
/* typing on the dice page (keys straight from the keyboard, HID codes): picker -> a new choice, bottle -> a player's
 * name, 8-ball -> the question; Enter adds / rolls, Backspace deletes (on an empty line: the last entry), Esc clears */
#if NW_SETTINGS
#define DC_DIRTY() (NW->ds_dirty_at = UPTIME_MS | 1)     /* saved with the Settings once quiet (3 s) */
#else
#define DC_DIRTY() ((void)0)
#endif
static void dc_type(u32 k)
{
    u32 mode = NW->dc_mode % 6, l = mode == 4, list = mode == 4 || mode == 5;
    char ch = k >= 4 && k <= 29 ? (char)((NW->dc_len ? 'a' : 'A') + k - 4) : k >= 30 && k <= 38 ? (char)('1' + k - 30) : k == 39 ? '0'
            : k == 44 ? ' ' : k == 45 ? '-' : k == 52 ? '\'' : k == 56 ? '?' : 0;
    if (ch && NW->dc_len < (list ? 15 : 22)) { NW->dc_line[NW->dc_len++] = ch; NW->dc_line[NW->dc_len] = 0; NW->dc_q = 0; }
    else if (k == 42) {                                  /* backspace */
        if (NW->dc_len) NW->dc_line[--NW->dc_len] = 0;
        else if (list && NW->dc_n[l]) { NW->dc_n[l]--; DC_DIRTY(); }
    } else if (k == 41) {                                /* esc: clear the line, or the whole list */
        if (NW->dc_len) NW->dc_len = 0; else if (list) { NW->dc_n[l] = 0; DC_DIRTY(); }
        NW->dc_line[0] = 0;
    } else if (k == 40 || k == 88) {                     /* enter */
        if (list && NW->dc_len) {
            u32 n = NW->dc_n[l] < 8 ? NW->dc_n[l]++ : 7;
            put_str(NW->dc_list[l][n], NW->dc_line);
            NW->dc_len = 0; NW->dc_line[0] = 0;
            DC_DIRTY();
        } else {
            if (mode == 3 && NW->dc_len) NW->dc_q = 1;   /* the question stays up while it shakes */
            dc_key(0xE9);                                /* roll */
            if (mode == 3) { NW->dc_len = 0; }
        }
    } else return;
    NW->dc_drawn = 0;
}
static void dc_tick(void)                                /* on the dice page: a frame every 50 ms while rolling */
{
    if (NW->active != VP_APPS || NW->app_cur != APP_DICE) return;
    if (NW->sc_app != APP_DICE) NW->dc_drawn = 0;        /* the page just came up (another app's scene was showing) */
    if (NW->dc_at && UPTIME_MS - NW->dc_at < DC_DUR[NW->dc_mode % 6] + 100u) { if (UPTIME_MS - NW->dc_drawn < 50) return; }
    else if (NW->dc_drawn) return;
    NW->dc_drawn = UPTIME_MS | 1;
    if (!NW->dc_at && !NW->dc_res) NW->dc_fresh = 1;
    dc_compose();
}
#endif

#if NW_TYPING
/* ---- typing stats, counted by the screen: every key the keyboard reports (0x3A, the stub counts them in DIAG[18]),
 * never which key. WPM = keys in the last minute / 5. "Today" starts again after 4 hours with no typing. ---- */
static void ty_sample(void)                              /* always, once a second, on every page */
{
    u32 now = UPTIME_MS, n = DIAG[18], d, i, w, h = 0;
    if (now - NW->ty_at < 1000) return;
    NW->ty_at = now;
    d = n - NW->ty_last; NW->ty_last = n;
    if (d > 60) d = 0;                                   /* first sample / garbage after power-on */
    if (d) {                                             /* a new day: the first key after 4 h without any */
        if (now - NW->ty_key_at > 4u * 3600000u && NW->ty_key_at) { NW->ty_today = 0; NW->ty_best = 0; }
        NW->ty_key_at = now | 1;
    }
    NW->ty_pos = (u8)((NW->ty_pos + 1) % 60); NW->ty_sec[NW->ty_pos] = (u8)d;
    NW->ty_today += d; NW->ty_macc = (u16)(NW->ty_macc + d);
    if (++NW->ty_secs >= 60) { NW->ty_secs = 0; NW->ty_mpos = (u8)((NW->ty_mpos + 1) % 12); NW->ty_min[NW->ty_mpos] = NW->ty_macc; NW->ty_macc = 0; }
    for (i = w = 0; i < 60; i++) w += NW->ty_sec[i];
    w /= 5; if (w > 255) w = 255;
    if (w > NW->ty_best) NW->ty_best = (u8)w;
    (void)h;
}
static void ty_compose(void)
{
    char b[16];
    u32 acc = C_ACCENT, i, w = 0, top = 1, a1, col;
    s32 cx = 86, cy = 98, r = 60;
    for (i = 0; i < 60; i++) w += NW->ty_sec[i];
    w /= 5;
    col = w < 40 ? 0x22D3EE : w < 80 ? acc : 0xF43F5E;
    a1 = (160 + (w > 150 ? 150 : w) * 192 / 150) & 255;
    sb_at = 0;
    sb_grad(0, 0, 320, 172, 0x1A1030, 0x0B0818);
    sb_circle(14, 11, 4, acc);
    sb_text(24, 3, 160, 0, 0, 0xFFFFFF, "TYPING");
    sb_text(170, 3, 142, 0, 2, 0xB8C0CC, "never what you type");
    sb_arc(cx, cy, r, 10, 160, 96, 0x2B2140);
    if (w) sb_arc(cx, cy, r, 10, 160, a1, col);
    for (i = 0; i <= 6; i++) { u32 a = 160 + i * 32; sb_line(cx + sb_sin(a, r - 16), cy - sb_sin(a + 64, r - 16), cx + sb_sin(a, r - 22), cy - sb_sin(a + 64, r - 22), 2, 0x6B5B8A); }
    sb_line(cx, cy, cx + sb_sin(a1, r - 14), cy - sb_sin(a1 + 64, r - 14), 3, 0xFFFFFF);
    sb_circle(cx, cy, 7, 0xFFFFFF); sb_circle(cx, cy, 4, col);
    put_int(b, (int)w); sb_text(cx - 40, cy + 16, 80, 2, 1, 0xFFFFFF, b);
    sb_text(cx - 40, cy + 42, 80, 0, 1, 0xB9A8D8, "WPM");
    for (i = 0; i < 2; i++) {
        s32 y = 26 + (s32)i * 36;
        char *q = put_int(b, (int)(i ? NW->ty_best : NW->ty_today)); if (i) put_str(q, " WPM");
        sb_box(2, 170, y, 140, 32, 10, 0x24183A);
        sb_text(180, y + 1, 120, 0, 0, 0x9C8BC0, i ? "BEST TODAY" : "KEYS TODAY");
        sb_text(180, y + 14, 120, 0, 0, 0xFFFFFF, b);
    }
    for (i = 0; i < 12; i++) if (NW->ty_min[i] > top) top = NW->ty_min[i];
    for (i = 0; i < 12; i++) {                           /* last 12 minutes, oldest first */
        u32 v = NW->ty_min[(NW->ty_mpos + 1 + i) % 12]; s32 h = (s32)(v * 36 / top); if (h < 2) h = 2;
        sb_box(2, 172 + (s32)i * 11, 140 - h, 8, h, 2, sb_mix(sb_mix(acc, 0xFFFFFF, 90), acc, i * 255 / 11));
    }
    sb_box(1, 170, 141, 136, 1, 0, 0x3A2D55);
    if (!DIAG[18]) sb_text(0, 155, 320, 0, 1, 0x8A93A3, "Start typing - keys are counted here");
    sb_commit(APP_TYPING);
}
static void ty_tick(void)
{
    ty_sample();
    if (NW->active != VP_APPS || NW->app_cur != APP_TYPING) return;
    if (NW->sc_app != APP_TYPING || NW->ty_drawn != NW->ty_at) { NW->ty_drawn = NW->ty_at; ty_compose(); }
}
#endif

static void build_apps(void)
{
    lv_obj_t *s = new_screen();
    u32 i;
    NW->ap_img = lv_img_create(s);
    lv_obj_set_pos(NW->ap_img, 12, 30);
    lv_obj_set_size(NW->ap_img, 0, 0);
    NW->ap_title = new_label(s, 12, 5, 180, 16, FONT_BOLD_12, C_ACCENT, ALIGN_LEFT, LONG_DOT);
    NW->ap_head = new_label(s, 150, 5, 158, 16, FONT_BOLD_12, C_DIM, ALIGN_RIGHT, LONG_DOT);
    NW->ap_hl = new_rect(s, 6, 52, 0, 0, C_TILE, 6);
    NW->ap_big = new_label(s, 12, 24, 296, 26, FONT_REGULAR_21, C_WHITE, ALIGN_LEFT, LONG_DOT);
    for (i = 0; i < 5; i++)
        NW->ap_line[i] = new_label(s, 12, 54 + i * 20, 296, 20, FONT_REGULAR_17, C_GREY, ALIGN_LEFT, LONG_DOT);
    NW->ap_foot = new_label(s, 12, 154, 296, 16, FONT_BOLD_12, C_DIM, ALIGN_LEFT, LONG_DOT);
    scene_host(s, VP_APPS);                               /* the scene covers the plain layout when the PC sends one */
    NW->vz_img = lv_img_create(s);
    lv_obj_set_pos(NW->vz_img, 0, 0);
    lv_obj_set_size(NW->vz_img, 0, 0);
    NW->vz_name = new_label(s, 0, 150, 320, 18, FONT_BOLD_12, C_WHITE, ALIGN_CENTER, LONG_DOT);
    NW->ap_src = 0; NW->ap_text_x = 12; NW->ap_hl_row = 0xFF; NW->vz_on = 0;
    NW->tx_shown[5] = NW->tx_seq[5] - 1;
    NW->scr[VP_APPS] = s;
}

static void draw_apps(void)
{
    char (*f)[TX_LEN] = NW->tx_live[5];
    volatile u8 *n = NW->tx_num[5];
    u32 i, slot = n[0], x, hl = n[4];
    const void *src = slot_src(slot);
    if (src != NW->ap_src) {
        NW->ap_src = src;
        if (src) { lv_img_set_src(NW->ap_img, src); lv_obj_set_size(NW->ap_img, slot_w(slot), slot_h(slot)); }
        else lv_obj_set_size(NW->ap_img, 0, 0);
    }
    x = src ? 12 + slot_w(slot) + 10 : 12;            /* text moves right of a picture */
    if (x != NW->ap_text_x) {
        NW->ap_text_x = x;
        lv_obj_set_pos(NW->ap_big, x, 24); lv_obj_set_size(NW->ap_big, 308 - x, 26);
        for (i = 0; i < 5; i++) { lv_obj_set_pos(NW->ap_line[i], x, 54 + i * 20); lv_obj_set_size(NW->ap_line[i], 308 - x, 20); }
    }
    lv_label_set_text(NW->ap_title, f[0]);
    style_text_color(NW->ap_title, lv_color_hex(C_ACCENT), 0);   /* the accent of the moment */
    lv_label_set_text(NW->ap_head, f[1]);
    lv_label_set_text(NW->ap_big, f[2]);
    for (i = 0; i < 5; i++) {
        lv_label_set_text(NW->ap_line[i], f[3 + i]);
        style_text_color(NW->ap_line[i], lv_color_hex(i == hl ? C_WHITE : C_GREY), 0);
    }
    lv_label_set_text(NW->ap_foot, f[8]);
    if (hl != NW->ap_hl_row) {
        NW->ap_hl_row = hl;
        if (hl < 5) { lv_obj_set_pos(NW->ap_hl, x - 6, 53 + hl * 20); lv_obj_set_size(NW->ap_hl, 314 - x, 22); }
        else lv_obj_set_size(NW->ap_hl, 0, 0);
    }
}

/* visualizer: 16 bars drawn into one picture (a frame costs a single redraw) */
static void vz_fill(s32 x, s32 y, s32 w, s32 h, u16 c)
{
    s32 i, j;
    if (x < 0) { w += x; x = 0; }
    if (y < 0) { h += y; y = 0; }
    if (x + w > VZ_W) w = VZ_W - x;
    if (y + h > VZ_H) h = VZ_H - y;
    for (j = 0; j < h; j++) { u16 *r = NW->vz_px + (y + j) * VZ_W + x; for (i = 0; i < w; i++) r[i] = c; }
}

/* ---- abstract visualizer effects (original, in the spirit of the old media-player visualizations) ---- */
static const signed char SIN[256] = {0, 3, 6, 9, 12, 16, 19, 22, 25, 28, 31, 34, 37, 40, 43, 46, 49, 51, 54, 57, 60, 63, 65, 68, 71, 73, 76, 78, 81, 83, 85, 88, 90, 92, 94, 96, 98, 100, 102, 104, 106, 107, 109, 111, 112, 113, 115, 116, 117, 118, 120, 121, 122, 122, 123, 124, 125, 125, 126, 126, 126, 127, 127, 127, 127, 127, 127, 127, 126, 126, 126, 125, 125, 124, 123, 122, 122, 121, 120, 118, 117, 116, 115, 113, 112, 111, 109, 107, 106, 104, 102, 100, 98, 96, 94, 92, 90, 88, 85, 83, 81, 78, 76, 73, 71, 68, 65, 63, 60, 57, 54, 51, 49, 46, 43, 40, 37, 34, 31, 28, 25, 22, 19, 16, 12, 9, 6, 3, 0, -3, -6, -9, -12, -16, -19, -22, -25, -28, -31, -34, -37, -40, -43, -46, -49, -51, -54, -57, -60, -63, -65, -68, -71, -73, -76, -78, -81, -83, -85, -88, -90, -92, -94, -96, -98, -100, -102, -104, -106, -107, -109, -111, -112, -113, -115, -116, -117, -118, -120, -121, -122, -122, -123, -124, -125, -125, -126, -126, -126, -127, -127, -127, -127, -127, -127, -127, -126, -126, -126, -125, -125, -124, -123, -122, -122, -121, -120, -118, -117, -116, -115, -113, -112, -111, -109, -107, -106, -104, -102, -100, -98, -96, -94, -92, -90, -88, -85, -83, -81, -78, -76, -73, -71, -68, -65, -63, -60, -57, -54, -51, -49, -46, -43, -40, -37, -34, -31, -28, -25, -22, -19, -16, -12, -9, -6, -3};
#define VZ_CX (VZ_W / 2)
#define VZ_CY (VZ_H / 2)

static u16 hsv565(u32 h, u32 v)               /* hue 0-255, full saturation, value 0-255 */
{
    u32 r, g, b, x = (h % 43) * 6, q = 255 - x;
    switch (h / 43) {
    case 0: r = 255; g = x; b = 0; break;  case 1: r = q; g = 255; b = 0; break;
    case 2: r = 0; g = 255; b = x; break;  case 3: r = 0; g = q; b = 255; break;
    case 4: r = x; g = 0; b = 255; break;  default: r = 255; g = 0; b = q; break;
    }
    r = r * v / 255; g = g * v / 255; b = b * v / 255;
    return (u16)(((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3));
}

static u32 vz_dist(s32 dx, s32 dy)            /* octagonal distance, no square root */
{
    u32 ax = dx < 0 ? -dx : dx, ay = dy < 0 ? -dy : dy;
    return ax > ay ? ax + ay / 2 : ay + ax / 2;
}

static u32 vz_angle(s32 dx, s32 dy)           /* 0-255 around the centre, cheap octant approximation */
{
    u32 ax = dx < 0 ? -dx : dx, ay = dy < 0 ? -dy : dy, a;
    if (ax == 0 && ay == 0) return 0;
    a = ax > ay ? 32 * ay / ax : 64 - 32 * ax / ay;   /* 0..64 in the first quadrant */
    if (dx < 0) a = 128 - a;
    if (dy < 0) a = 256 - a;
    return a & 255;
}

static void vz_fade(void)                     /* keep 3/4 of the last frame: trails */
{
    u32 i;
    u16 *p = NW->vz_px;
    for (i = 0; i < VZ_W * VZ_H; i++) { u16 c = p[i]; p[i] = (u16)(((c >> 1) & 0x7BEF) + ((c >> 2) & 0x39E7)); }
}

static void vz_dot(s32 x, s32 y, u16 c)
{
    if (x < 0 || y < 0 || x >= VZ_W - 1 || y >= VZ_H - 1) return;
    NW->vz_px[y * VZ_W + x] = c; NW->vz_px[y * VZ_W + x + 1] = c;
    NW->vz_px[(y + 1) * VZ_W + x] = c; NW->vz_px[(y + 1) * VZ_W + x + 1] = c;
}

static void vz_abstract(u32 e)
{
    u32 k, level = 0, bass = 0, t;
    s32 x, y;
    for (k = 0; k < 16; k++) level += NW->vz_h[k];
    level /= 16;
    bass = (NW->vz_h[0] + NW->vz_h[1] + NW->vz_h[2] + NW->vz_h[3]) / 4;
    NW->vz_t += 1 + bass / 25;                     /* the beat pushes everything along */
    t = NW->vz_t;
    for (k = 0; k < 256; k++) NW->vz_pal[k] = hsv565((k + t * 2) & 255, 90 + (level * 165) / 100);
    if (e != NW->vz_last_e) {                      /* new effect: start from black */
        NW->vz_last_e = e;
        for (k = 0; k < VZ_W * VZ_H; k++) NW->vz_px[k] = 0;
    }
    switch (e) {
    case 4: /* Plasma */
        for (y = 0; y < VZ_H - 1; y += 2) {               /* 2x2 blocks: a quarter of the work */
            u16 *row = NW->vz_px + y * VZ_W, *row2 = row + VZ_W;
            s32 sy = SIN[(y * 5 - t * 2) & 255];
            for (x = 0; x < VZ_W - 1; x += 2) {
                s32 v = SIN[(x * 3 + t) & 255] + sy + SIN[((x + y) * 2 + t * 3) & 255]
                      + SIN[(vz_dist(x - VZ_CX, y - VZ_CY) * 4 - t * 4) & 255];
                u16 c = NW->vz_pal[(v / 4 + 128) & 255];
                row[x] = c; row[x + 1] = c; row2[x] = c; row2[x + 1] = c;
            }
        }
        break;
    case 5: /* Tunnel: rings rushing outwards, the spectrum around the rim */
        for (y = 0; y < VZ_H - 1; y += 2) {
            u16 *row = NW->vz_px + y * VZ_W, *row2 = row + VZ_W;
            for (x = 0; x < VZ_W - 1; x += 2) {
                s32 dx = x - VZ_CX, dy = (y - VZ_CY) * 2;
                u32 d = vz_dist(dx, dy), a = vz_angle(dx, dy), band = a >> 4;
                u32 ring = ((d * 2 - t * 4) >> 4) & 1;
                u32 reach = 20 + NW->vz_h[band] * VZ_H * 13 / 1000;
                u16 c = d < reach ? NW->vz_pal[(a + t * 3) & 255] : ring ? NW->vz_pal[(d + t * 4) & 255] & 0x39E7 : 0;
                row[x] = c; row[x + 1] = c; row2[x] = c; row2[x + 1] = c;
            }
        }
        break;
    case 6: /* Warp: a starfield that speeds up with the volume */
        vz_fade();
        for (k = 0; k < 48; k++) {
            s32 sp = 1 + NW->st_s[k] / 64 + (s32)level / 12;
            if (NW->st_s[k] == 0 || NW->st_x[k] / 16 > VZ_CX || NW->st_x[k] / 16 < -VZ_CX || NW->st_y[k] / 16 > VZ_CY || NW->st_y[k] / 16 < -VZ_CY) {
                u32 a = (k * 97 + t * 13) & 255;
                NW->st_x[k] = (s16)(SIN[(a + 64) & 255] / 4); NW->st_y[k] = (s16)(SIN[a] / 8);
                NW->st_s[k] = (u8)(40 + (k * 37 + t) % 200);
            }
            NW->st_x[k] += (s16)(NW->st_x[k] * sp / 24 + (NW->st_x[k] > 0 ? sp : -sp));
            NW->st_y[k] += (s16)(NW->st_y[k] * sp / 24 + (NW->st_y[k] > 0 ? sp / 2 : -sp / 2));
            vz_dot(VZ_CX + NW->st_x[k] / 16, VZ_CY + NW->st_y[k] / 16, NW->vz_pal[(k * 5 + t) & 255] | 0x8410);
        }
        break;
    case 7: /* Ribbons: three glowing loops that twist and grow with the music */
        vz_fade();
        for (k = 0; k < 3; k++) {
            u32 i, amp = (30 + NW->vz_h[k * 5] / 2) * VZ_H / 100, fa = 2 + k, fb = 3 + (t / 200 + k) % 3;
            for (i = 0; i < 160; i++) {
                x = VZ_CX + SIN[(i * fa + t * (k + 1)) & 255] * (s32)(amp * 3 / 2 * 100 / VZ_H * VZ_W / 300) / 127;
                y = VZ_CY + SIN[(i * fb + t * 2 + 64 + k * 40) & 255] * (s32)(amp * 2 / 3) / 127;
                vz_dot(x, y, NW->vz_pal[(i + k * 85 + t) & 255]);
            }
        }
        break;
    case 8: /* Bloom: a mirrored flower, one petal per band */
        vz_fade();
        for (k = 0; k < 16; k++) {
            u32 r, len = (6 + NW->vz_h[k] * 9 / 20) * VZ_H / 100;
            u32 a1 = (k * 8 + t) & 255, a2 = (256 - k * 8 + t) & 255;
            for (r = 4; r < len; r += 2) {
                vz_dot(VZ_CX + SIN[(a1 + 64) & 255] * (s32)r * 2 / 127, VZ_CY + SIN[a1] * (s32)r / 127, NW->vz_pal[(k * 16 + r * 2) & 255]);
                vz_dot(VZ_CX + SIN[(a2 + 64) & 255] * (s32)r * 2 / 127, VZ_CY + SIN[a2] * (s32)r / 127, NW->vz_pal[(k * 16 + r * 2) & 255]);
            }
        }
        break;
    default: /* 9 Scope: a glowing waveform */
        vz_fade();
        for (x = 0; x < VZ_W; x += 2) {
            u32 b = x * 16 / VZ_W;
            s32 amp = NW->vz_h[b] * (VZ_H * 45 / 100) / 100 + 3;
            y = VZ_CY + SIN[(x * 4 + t * 5) & 255] * amp / 127 + SIN[(x * 9 - t * 3) & 255] * amp / 400;
            vz_dot(x, y - 1, NW->vz_pal[(x + t) & 255]);
            vz_dot(x, y + 1, NW->vz_pal[(x + t) & 255] | 0x8410);
        }
        break;
    }
}

static void vz_draw(void)
{
    if ((NW->vz_effect % 10) >= 4) { vz_abstract(NW->vz_effect % 10); return; }
    NW->vz_last_e = 0xFF;
    static const u32 hue[6] = {0x1ED760, 0x7BE34A, 0xC6E23A, 0xFFC83D, 0xFF9F43, 0xFF4D4F};
    u32 k, e = NW->vz_effect % 10;
    vz_fill(0, 0, VZ_W, VZ_H, to565(C_BG));
    for (k = 0; k < 16; k++) {
        s32 bw = VZ_W / 16, h = NW->vz_h[k] * (VZ_H - 4) / 100, x = (VZ_W - 16 * bw) / 2 + k * bw + (bw - 14) / 2;
        u32 col = hue[h * 6 / VZ_H > 5 ? 5 : h * 6 / VZ_H];
        if (NW->vz_peak[k] < h) NW->vz_peak[k] = (u8)h; else if (NW->vz_peak[k] > 1) NW->vz_peak[k] -= 2;
        if (e == 0) {                                     /* bars with falling peaks */
            vz_fill(x, VZ_H - h, 14, h, to565(col));
            vz_fill(x, VZ_H - NW->vz_peak[k] - 3, 14, 2, to565(C_WHITE));
        } else if (e == 1) {                              /* mirrored from the middle */
            vz_fill(x, VZ_H / 2 - h / 2, 14, h, to565(k & 1 ? 0x4FA3FF : 0xB57BFF));
        } else if (e == 2) {                              /* LED dots */
            s32 d;
            for (d = 0; d < h; d += 7) vz_fill(x + 2, VZ_H - d - 5, 10, 5, to565(hue[d * 6 / VZ_H > 5 ? 5 : d * 6 / VZ_H]));
        } else {                                          /* thin glowing wave */
            vz_fill(x + 5, VZ_H - h, 4, h, to565(0x4FA3FF));
            vz_fill(x + 3, VZ_H - h - 2, 8, 3, to565(C_WHITE));
        }
    }
}

/* ---- fish tank ---------------------------------------------------------------------------------
 * Text page 7: f0 coins, f1 message, f2-f5 menu tiles, f6 tank name, f7 food; slots 46 coin icon, 47 food icon; n0 water (0 fresh, 1 salt),
 * n1 clean %, n2 light %, n3 menu open, n4 selected tile. Fish, food, finds and decorations come by op 26;
 * the screen moves everything itself at 20 frames a second. */
#define TK_W 320
#define TK_H 172
#define TK_BAR  20                                        /* the dark top bar with coins, food and name */
#define TK_L    7                                         /* the tank: a rectangle standing in the room */
#define TK_R    313
#define TK_TOP  27                                        /* under the lid */
#define TK_SURF 32                                        /* the water line */
#define TK_SAND 144                                       /* gravel starts here */
#define TK_BOT  158                                       /* gravel ends, the base trim starts */
#define TK_KEY 0xF81F                                     /* transparent colour in the PC's pictures (magenta) */
#define TK_PX   168                                       /* the menu panel: left, top, width, row height */
#define TK_PY   24
#define TK_PW   146
#define TK_RH   19
#define TK_SHOPX(i) (206 - (s32)(i) * 46)                 /* where customer i stands in the queue (feet, centre) */
#define TK_FLOOR 150
#define TK_ABS(v) ((v) < 0 ? -(v) : (v))

static void build_tank(void)
{
    lv_obj_t *s = new_screen();
    u32 i;
    NW->tk_img = lv_img_create(s);
    lv_obj_set_pos(NW->tk_img, 0, 0);
    lv_obj_set_size(NW->tk_img, 0, 0);
    NW->tk_coins = new_label(s, 22, 3, 58, 17, FONT_BOLD_12, C_WHITE, ALIGN_LEFT, LONG_DOT);
    NW->tk_food = new_label(s, 100, 3, 80, 17, FONT_BOLD_12, C_WHITE, ALIGN_LEFT, LONG_DOT);
    NW->tk_name = new_label(s, 180, 3, 132, 17, FONT_BOLD_12, C_WHITE, ALIGN_RIGHT, LONG_DOT);
    NW->tk_msg = new_label(s, 0, 124, 320, 18, FONT_BOLD_12, C_WHITE, ALIGN_CENTER, LONG_SCROLL_CIRCULAR);
    /* the menu: a panel on the right (drawn into the tank picture by tk_draw) with a title, "3/20" and 5 rows;
       the highlighted row's name scrolls when it's too long */
    NW->tk_title = new_label(s, TK_PX + 8, TK_PY + 3, 96, 16, FONT_BOLD_12, C_WHITE, ALIGN_LEFT, LONG_DOT);
    NW->tk_count = new_label(s, TK_PX + 104, TK_PY + 3, 36, 16, FONT_BOLD_12, C_GREY, ALIGN_RIGHT, LONG_DOT);
    NW->tk_sign = new_label(s, 58, 23, 204, 16, FONT_BOLD_12, 0xFFF3D6, ALIGN_CENTER, LONG_DOT);
    NW->tk_bubble = new_label(s, 0, 0, 0, 0, FONT_BOLD_12, 0x1E1B2E, ALIGN_CENTER, LONG_SCROLL_CIRCULAR);
    for (i = 0; i < 5; i++) {
        NW->tk_row[i] = new_label(s, TK_PX + 8, TK_PY + 23 + i * TK_RH, 90, 16, FONT_BOLD_12, C_WHITE, ALIGN_LEFT, LONG_DOT);
        NW->tk_price[i] = new_label(s, TK_PX + 98, TK_PY + 23 + i * TK_RH, 42, 16, FONT_BOLD_12, C_GREY, ALIGN_RIGHT, LONG_DOT);
        NW->tk_row_mode[i] = LONG_DOT;
    }
    NW->tk_menu_drawn = 0xFFFF;
    NW->tx_shown[7] = NW->tx_seq[7] - 1;
    NW->scr[VP_TANK] = s;
}

static void draw_tank_text(void)
{
    char (*f)[TX_LEN] = NW->tx_live[7];
    volatile u8 *n = NW->tx_num[7];
    u32 i, menu = n[3], sel = n[4], key = menu << 8 | sel | (u32)n[6] << 16;
    lv_label_set_text(NW->tk_coins, f[0]);
    lv_label_set_text(NW->tk_msg, f[1]);
    {   /* the shop (n6): the sign, and a bubble over the picked customer saying what they want */
        u32 shop = n[6], cn = n[5] > 3 ? 3 : n[5];
        lv_label_set_text(NW->tk_sign, shop ? f[9] : "");
        if (shop && cn && sel < cn) {
            const char *r = f[2 + sel];
            char b[TX_LEN];
            u32 k = 0, o = 0, bars = 0;
            while (r[k] && r[k] != '|') k++;              /* skip the name */
            if (r[k]) k++;
            while (r[k] && o < TX_LEN - 1) {              /* "wanted|pay" -> "wanted  pay" */
                if (r[k] == '|') { if (++bars > 1) break; b[o++] = ' '; if (o < TX_LEN - 1) b[o++] = ' '; }
                else b[o++] = r[k];
                k++;
            }
            b[o] = 0;
            {
                s32 cx = TK_SHOPX(sel), bx = cx - 58;
                if (bx < 4) bx = 4; if (bx > 316 - 116) bx = 316 - 116;
                lv_obj_set_pos(NW->tk_bubble, bx + 4, 88);
                lv_obj_set_size(NW->tk_bubble, 108, 16);
                lv_label_set_text(NW->tk_bubble, b);
            }
        } else { lv_obj_set_size(NW->tk_bubble, 0, 0); lv_label_set_text(NW->tk_bubble, ""); }
    }
    lv_label_set_text(NW->tk_title, menu ? f[9] : "");
    lv_label_set_text(NW->tk_count, menu ? f[10] : "");
    for (i = 0; i < 5; i++) {                             /* rows: "name|right" (fields 2-5, then 8) */
        const char *r = f[i < 4 ? 2 + i : 8];
        char nm[TX_LEN];
        u32 k = 0, bar = 0;
        while (r[k] && r[k] != '|' && k < TX_LEN - 1) { nm[k] = r[k]; k++; }
        nm[k] = 0;
        if (r[k] == '|') bar = k + 1;
        lv_label_set_text(NW->tk_row[i], menu ? nm : "");
        lv_label_set_text(NW->tk_price[i], menu && bar ? r + bar : "");
        {
            u8 mode = menu && i == sel ? LONG_SCROLL_CIRCULAR : LONG_DOT;   /* the highlighted name scrolls if it's long */
            if (mode != NW->tk_row_mode[i]) { NW->tk_row_mode[i] = mode; lv_label_set_long_mode(NW->tk_row[i], mode); }
        }
    }
    lv_label_set_text(NW->tk_name, f[6]);
    {   /* the tank's name in a light shade of the accent */
        u32 a = C_ACCENT, r = (a >> 16 & 255), g = (a >> 8 & 255), b = a & 255;
        style_text_color(NW->tk_name, lv_color_hex((r + (255 - r) * 2 / 5) << 16 | (g + (255 - g) * 2 / 5) << 8 | (b + (255 - b) * 2 / 5)), 0);
    }
    lv_label_set_text(NW->tk_food, f[7]);
    if (key != NW->tk_menu_drawn) {
        NW->tk_menu_drawn = key;
        for (i = 0; i < 5; i++) {
            style_text_color(NW->tk_row[i], lv_color_hex(i == sel ? C_WHITE : 0xB8C0CC), 0);
            style_text_color(NW->tk_price[i], lv_color_hex(i == sel ? C_WHITE : 0x8A93A3), 0);
        }
        /* the message: across the tank when the menu is closed; in the free space left of the panel when it's open */
        lv_obj_set_pos(NW->tk_msg, menu ? 8 : 0, n[6] ? 154 : menu ? 138 : 124);
        lv_obj_set_size(NW->tk_msg, menu ? TK_PX - 14 : 320, 18);
    }
}

static u16 tk_mix(u32 a, u32 b, u32 t)                    /* RGB888 a..b, t 0..255, to RGB565 */
{
    u32 r = ((a >> 16 & 255) * (255 - t) + (b >> 16 & 255) * t) / 255;
    u32 g = ((a >> 8 & 255) * (255 - t) + (b >> 8 & 255) * t) / 255;
    u32 bl = ((a & 255) * (255 - t) + (b & 255) * t) / 255;
    return (u16)((r >> 3) << 11 | (g >> 2) << 5 | bl >> 3);
}

static void tk_dot(s32 x, s32 y, s32 w, s32 h, u16 c)
{
    s32 i, j;
    for (j = y; j < y + h; j++) {
        if (j < 0 || j >= TK_H) continue;
        for (i = x; i < x + w; i++) if (i >= 0 && i < TK_W) NW->tk_px[j * TK_W + i] = c;
    }
}

static u16 tk_dark(u16 c, u32 k);
static void tk_sprite(u32 sl, s32 x, s32 y, u32 mirror)   /* a PC picture, enlarged k times, magenta = see-through */
{
    u32 w, h, k, sx, sy;
    const u16 *src;
    if (sl >= PET_SLOTS || !NW->pet_ok[sl] || !NW->slot_mem[sl]) return;
    w = NW->pet_w[sl]; h = NW->pet_h[sl]; k = NW->pet_k[sl] ? NW->pet_k[sl] : 1;
    src = (const u16 *)NW->slot_mem[sl];
    for (sy = 0; sy < h; sy++)
        for (sx = 0; sx < w; sx++) {
            u16 c = src[sy * w + (mirror ? w - 1 - sx : sx)];
            if (c != TK_KEY) tk_dot(x + (s32)(sx * k), y + (s32)(sy * k), (s32)k, (s32)k, NW->tk_dim ? tk_dark(c, NW->tk_dim) : c);
        }
}

static u32 tk_spr_w(u32 sl) { return sl < PET_SLOTS ? slot_w(sl) : 0; }
static u32 tk_spr_h(u32 sl) { return sl < PET_SLOTS ? slot_h(sl) : 0; }

static u16 tk_light(u16 c, u32 k)                         /* towards white by k/8 */
{
    u32 r = c >> 11, g = (c >> 5) & 63, b = c & 31;
    r += (31 - r) * k / 8; g += (63 - g) * k / 8; b += (31 - b) * k / 8;
    return (u16)(r << 11 | g << 5 | b);
}

static u16 tk_dark(u16 c, u32 k)                          /* towards black by k/8 */
{
    u32 r = c >> 11, g = (c >> 5) & 63, b = c & 31;
    r -= r * k / 8; g -= g * k / 8; b -= b * k / 8;
    return (u16)(r << 11 | g << 5 | b);
}

/* ---- the shop: a little pixel-art store (wall, sign, door, shelf of display tanks, counter, customers) ---- */
static void tk_sprite_half(u32 sl, s32 x, s32 y, u32 mirror)   /* a fish at half size, for the display tanks */
{
    u32 w, h, sx, sy;
    const u16 *src;
    if (sl >= PET_SLOTS || !NW->pet_ok[sl] || !NW->slot_mem[sl]) return;
    w = NW->pet_w[sl]; h = NW->pet_h[sl];
    src = (const u16 *)NW->slot_mem[sl];
    for (sy = 0; sy + 1 < h; sy += 2)
        for (sx = 0; sx + 1 < w; sx += 2) {
            u16 c = src[sy * w + (mirror ? w - 2 - sx : sx)];
            if (c != TK_KEY) tk_dot(x + (s32)sx / 2, y + (s32)sy / 2, 1, 1, c);
        }
}

/* A shopper, 16 wide and 38 tall, feet at (cx, by). `seed` picks skin, hair, style and clothes. */
static void tk_person(s32 cx, s32 by, u32 seed, u32 step)
{
    static const u32 SKIN[5] = {0xF6D3B3, 0xE8B48A, 0xC68A5E, 0x8D5A3B, 0x5E3A26};
    static const u32 HAIR[6] = {0x2A1C14, 0x6B3F1E, 0xD9A441, 0xB5432C, 0x1E2433, 0xE8E2D8};
    static const u32 SHIRT[8] = {0xE5484D, 0x3E8ED0, 0x46A758, 0xF5A524, 0x8E4EC6, 0xE93D82, 0x12A594, 0xF2F2F2};
    static const u32 PANTS[4] = {0x2B3A55, 0x3B2F2F, 0x55606E, 0x6B4E2E};
    u16 skin = tk_mix(SKIN[seed % 5], SKIN[seed % 5], 0), hair = tk_mix(HAIR[(seed / 5) % 6], HAIR[(seed / 5) % 6], 0);
    u16 shirt = tk_mix(SHIRT[(seed / 30) % 8], SHIRT[(seed / 30) % 8], 0), pants = tk_mix(PANTS[(seed / 7) % 4], PANTS[(seed / 7) % 4], 0);
    u16 out = 0x10A2, shoe = 0x2104;
    u32 style = (seed / 11) % 4;                         /* 0 short, 1 long, 2 bun, 3 cap */
    s32 x = cx - 8, y = by - 38, leg = (s32)(step & 1);
    tk_dot(x + 3, y + 37, 10, 1, 0x0841);                 /* shadow */
    tk_dot(x + 4, y + 26, 3, 10 - leg, pants); tk_dot(x + 9, y + 26, 3, 10 - (1 - leg), pants);   /* legs */
    tk_dot(x + 3, y + 35 - leg, 4, 2, shoe); tk_dot(x + 9, y + 35 - (1 - leg), 4, 2, shoe);
    tk_dot(x + 2, y + 14, 12, 13, shirt);                 /* body, shaded on the right, outlined */
    tk_dot(x + 11, y + 15, 3, 11, tk_dark(shirt, 2));
    tk_dot(x + 1, y + 14, 1, 13, out); tk_dot(x + 14, y + 14, 1, 13, out);
    tk_dot(x + 0, y + 15, 2, 9, shirt); tk_dot(x + 14, y + 15, 2, 9, tk_dark(shirt, 2));          /* arms */
    tk_dot(x + 0, y + 24, 2, 2, skin); tk_dot(x + 14, y + 24, 2, 2, skin);                         /* hands */
    tk_dot(x + 3, y + 2, 10, 11, skin);                   /* head with an outline */
    tk_dot(x + 2, y + 3, 1, 9, out); tk_dot(x + 13, y + 3, 1, 9, out); tk_dot(x + 3, y + 13, 10, 1, out);
    tk_dot(x + 5, y + 7, 1, 2, 0x2104); tk_dot(x + 10, y + 7, 1, 2, 0x2104);                      /* eyes */
    tk_dot(x + 4, y + 9, 1, 1, tk_mix(0xF28B8B, 0xF28B8B, 0)); tk_dot(x + 11, y + 9, 1, 1, tk_mix(0xF28B8B, 0xF28B8B, 0));   /* cheeks */
    tk_dot(x + 7, y + 10, 2, 1, tk_dark(skin, 3));        /* smile */
    tk_dot(x + 3, y + 1, 10, 3, hair); tk_dot(x + 2, y + 2, 2, 4, hair); tk_dot(x + 12, y + 2, 2, 4, hair);   /* hair */
    if (style == 1) { tk_dot(x + 1, y + 4, 2, 12, hair); tk_dot(x + 13, y + 4, 2, 12, hair); }
    if (style == 2) { tk_dot(x + 6, y - 2, 4, 3, hair); }
    if (style == 3) { tk_dot(x + 2, y + 0, 12, 3, shirt); tk_dot(x + 8, y + 2, 7, 2, tk_dark(shirt, 2)); }
    tk_dot(x + 3, y + 0, 10, 1, out);
}

static void tk_shop(volatile u8 *n)
{
    u32 t = NW->tk_t, acc = C_ACCENT, cn = n[5] > 3 ? 3 : n[5], sel = n[4], i;
    s32 x, y;
    /* wall: warm wallpaper with a stripe, a wooden rail, wainscot below */
    for (y = TK_BAR; y < 118; y++) {
        u16 c = tk_mix(0xF1E3C8, 0xE2CFAC, (u32)(y - TK_BAR) * 255 / (118 - TK_BAR));
        for (x = 0; x < TK_W; x++) NW->tk_px[y * TK_W + x] = ((x / 12) & 1) ? c : tk_dark(c, 1);
    }
    tk_dot(0, 92, TK_W, 3, tk_mix(0x8A5A36, 0x8A5A36, 0)); tk_dot(0, 92, TK_W, 1, tk_mix(0xB07A4E, 0xB07A4E, 0));
    for (y = 95; y < 118; y++) tk_dot(0, y, TK_W, 1, tk_mix(acc, 0x2A2A2A, 150 + (u32)(y - 95) * 2));   /* wainscot in the accent */
    for (x = 8; x < TK_W; x += 24) tk_dot(x, 96, 1, 22, tk_mix(acc, 0x101010, 190));
    /* the sign board */
    tk_dot(56, 21, 208, 18, tk_mix(0x6B4226, 0x6B4226, 0)); tk_dot(56, 21, 208, 1, tk_mix(0x9A6A42, 0x9A6A42, 0));
    tk_dot(56, 38, 208, 1, 0x2104); tk_dot(60, 39, 2, 3, 0x2104); tk_dot(258, 39, 2, 3, 0x2104);
    /* the door, with a window, a bell and an OPEN sign */
    tk_dot(8, 50, 38, 68, tk_mix(0x5A3820, 0x5A3820, 0)); tk_dot(11, 53, 32, 65, tk_mix(0x8A5A36, 0x8A5A36, 0));
    tk_dot(15, 57, 24, 20, tk_mix(0xBFE3F7, 0x9CCBEA, 0)); tk_dot(26, 57, 1, 20, tk_mix(0x8A5A36, 0x8A5A36, 0));
    tk_dot(38, 86, 3, 3, tk_mix(0xE8C66A, 0xE8C66A, 0)); tk_dot(25, 44, 6, 6, tk_mix(0xE8C66A, 0xE8C66A, 0));
    tk_dot(14, 80, 26, 8, tk_mix(0xD7263D, 0xD7263D, 0)); tk_dot(17, 83, 20, 2, 0xFFFF);
    /* the shelf of display tanks, each with some of your fish swimming at half size */
    tk_dot(56, 76, 208, 4, tk_mix(0x8A5A36, 0x8A5A36, 0)); tk_dot(56, 76, 208, 1, tk_mix(0xB07A4E, 0xB07A4E, 0));
    for (i = 0; i < 3; i++) {
        s32 tx = 62 + (s32)i * 66, w = 58, h = 30, ty = 46, k;
        tk_dot(tx - 1, ty - 2, w + 2, 2, 0x2124);
        for (y = 0; y < h; y++) tk_dot(tx, ty + y, w, 1, tk_mix(n[0] ? 0x63B4E2 : 0x7ED6D2, n[0] ? 0x1A4F86 : 0x237E80, (u32)y * 255 / h));
        tk_dot(tx, ty + h - 4, w, 4, tk_mix(0xD8C291, 0xA9875A, 80));
        tk_dot(tx + 4 + (s32)i * 9, ty + h - 10, 3, 6, tk_mix(0x2F7D3A, 0x2F7D3A, 0)); tk_dot(tx + 44 - (s32)i * 5, ty + h - 8, 3, 4, tk_mix(0x3E9A4A, 0x3E9A4A, 0));
        for (k = (s32)i; k < NW->tk_nfish; k += 3) {      /* fish i, i+3, i+6...: back and forth */
            u32 sl = NW->tk_fslot[k], fw = tk_spr_w(sl) / 2, span = (u32)w - fw - 4, ph = (t * (2 + NW->tk_fspd[k] % 3) + (u32)k * 53) % (span * 2);
            s32 fx = tx + 2 + (s32)(ph < span ? ph : span * 2 - ph), fy = ty + 4 + (k * 7) % (h - 16);
            tk_sprite_half(sl, fx, fy, ph >= span);
        }
        tk_dot(tx + 3, ty + 1, 2, h - 6, tk_light(tk_mix(0x7ED6D2, 0x7ED6D2, 0), 5));   /* glare */
        tk_dot(tx - 1, ty, 1, h, 0x9EFB); tk_dot(tx + w, ty, 1, h, 0x9EFB);
    }
    /* supply boxes on the floor by the door, a plant */
    tk_dot(50, 104, 14, 14, tk_mix(0xF5A524, 0xF5A524, 0)); tk_dot(52, 107, 10, 3, 0xFFFF);
    tk_dot(64, 108, 12, 10, tk_mix(0x3E8ED0, 0x3E8ED0, 0)); tk_dot(66, 111, 8, 2, 0xFFFF);
    tk_dot(272, 66, 10, 10, tk_mix(0xC2410C, 0xC2410C, 0)); tk_dot(268, 56, 8, 8, tk_mix(0x2F7D3A, 0x2F7D3A, 0)); tk_dot(276, 54, 8, 8, tk_mix(0x3E9A4A, 0x3E9A4A, 0));
    /* the floor: checker tiles */
    for (y = 118; y < TK_H; y++)
        for (x = 0; x < TK_W; x++) {
            u32 ck = ((u32)(x + (y - 118) / 2 * 0) / 16 + (u32)(y - 118) / 10) & 1;
            NW->tk_px[y * TK_W + x] = ck ? tk_mix(0xE8DCC4, 0xE8DCC4, 0) : tk_mix(0xC9B48E, 0xC9B48E, 0);
        }
    tk_dot(0, 118, TK_W, 1, tk_mix(0x8A5A36, 0x8A5A36, 0));
    /* the counter with the cash register */
    tk_dot(236, 100, 80, 50, tk_mix(0x8A5A36, 0x8A5A36, 0)); tk_dot(236, 100, 80, 4, tk_mix(0xB07A4E, 0xB07A4E, 0));
    tk_dot(236, 104, 80, 1, 0x2104); tk_dot(240, 112, 72, 30, tk_mix(acc, 0x6B4226, 170));
    tk_dot(272, 84, 30, 16, tk_mix(0x55606E, 0x55606E, 0)); tk_dot(275, 87, 24, 6, tk_mix(0x9BE38A, 0x9BE38A, 0));
    tk_dot(276, 95, 5, 3, 0xFFFF); tk_dot(284, 95, 5, 3, 0xFFFF); tk_dot(292, 95, 5, 3, 0xFFFF);
    tk_sprite(46, 252, 90, 0);                           /* a coin on the counter */
    /* customers: walk in from the door to their place in the queue */
    if (cn != NW->tk_cun) {
        for (i = NW->tk_cun; i < cn && i < 3; i++) NW->tk_cux[i] = (s16)(27 - (s32)(i - NW->tk_cun) * 34);   /* new ones: at the door, one after another */
        NW->tk_cun = (u8)cn;
    }
    for (i = 0; i < cn; i++) {
        s32 goal = TK_SHOPX(i), cx = NW->tk_cux[i];
        const char *r = NW->tx_live[7][2 + i];
        u32 seed = (u32)(u8)r[0] * 31u + (u32)(u8)r[1] * 7u + (u32)(u8)r[2], walking = cx != goal, pat = 100, k = 0, bars = 0;
        if (walking) NW->tk_cux[i] = (s16)(cx + (cx < goal ? 2 : -2) * (TK_ABS(goal - cx) >= 2 ? 1 : 0)), cx = NW->tk_cux[i];
        if (TK_ABS(goal - cx) < 2) NW->tk_cux[i] = (s16)goal;
        tk_person(cx, TK_FLOOR, seed, walking ? t / 3 : 0);
        while (r[k] && bars < 3) { if (r[k] == '|') bars++; k++; }   /* the patience after the 3rd bar */
        if (bars == 3) { pat = 0; while (r[k] >= '0' && r[k] <= '9') pat = pat * 10 + (u32)(r[k++] - '0'); if (pat > 100) pat = 100; }
        tk_dot(cx - 9, TK_FLOOR + 3, 18, 3, 0x2104);       /* patience bar */
        tk_dot(cx - 9, TK_FLOOR + 3, (s32)(18 * pat / 100), 3, pat > 50 ? tk_mix(0x46A758, 0x46A758, 0) : pat > 25 ? tk_mix(0xF5A524, 0xF5A524, 0) : tk_mix(0xE5484D, 0xE5484D, 0));
        if (i == sel && !walking) {                       /* the picked one: an arrow over the head */
            s32 bob = (s32)((t / 6) & 1);
            tk_dot(cx - 3, 108 - 5 + bob, 7, 2, tk_mix(acc, acc, 0)); tk_dot(cx - 2, 108 - 3 + bob, 5, 1, tk_mix(acc, acc, 0)); tk_dot(cx - 1, 108 - 2 + bob, 3, 1, tk_mix(acc, acc, 0));
        }
    }
    if (sel < cn) {                                       /* the speech bubble, over the picked customer's place */
        s32 cx = TK_SHOPX(sel), bx = cx - 58;
        if (bx < 4) bx = 4; if (bx > 316 - 116) bx = 316 - 116;
        tk_dot(bx + 2, 86, 112, 20, 0x2104); tk_dot(bx, 87, 116, 18, 0x2104);
        tk_dot(bx + 2, 87, 112, 18, 0xFFFF); tk_dot(bx + 1, 88, 114, 16, 0xFFFF);
        tk_dot(cx - 2, 105, 5, 2, 0xFFFF); tk_dot(cx - 1, 107, 3, 1, 0xFFFF);
    }
}

static void tk_draw(void)
{
    static const u32 PEBBLES[6] = {0x8A8A8A, 0x6B5B4B, 0xB0703C, 0xE8E0C8, 0x4A4F55, 0xC9A27A};
    volatile u8 *n = NW->tx_num[7];
    u32 salt = n[0], clean = n[1] > 100 ? 100 : n[1], light = n[2] ? (n[2] > 100 ? 100 : n[2]) : 100, t = NW->tk_t;
    u32 top = salt ? 0x63B4E2 : 0x7ED6D2, bot = salt ? 0x1A4F86 : 0x237E80;
    s32 x, y, i;
    NW->tk_dim = 0;                                       /* the tank and frame: full brightness; dimmed below for the inside */
    if (n[6]) {                                           /* the shop instead of the tank */
        tk_shop(n);
        if (NW->tx_live[7][1][0]) for (y = 154; y < 170; y++) for (x = 4; x < 316; x++) { u16 *p = NW->tk_px + y * TK_W + x; *p = tk_dark(*p, 5); }
        for (y = 0; y < TK_BAR; y++) tk_dot(0, y, TK_W, 1, tk_mix(0x1C2028, 0x111318, (u32)y * 255 / TK_BAR));
        tk_dot(0, TK_BAR - 2, TK_W, 2, tk_mix(C_ACCENT, C_ACCENT, 0));
        tk_sprite(46, 5, 5, 0); tk_sprite(47, 82, 4, 0);
        return;
    }
    if (clean < 100) {                                    /* murky water drifts green-brown */
        u32 m = (100 - clean) * 150 / 100;
        top = (u32)(((top >> 16 & 255) * (255 - m) + 0x6A * m) / 255) << 16 | (u32)(((top >> 8 & 255) * (255 - m) + 0x78 * m) / 255) << 8 | (u32)(((top & 255) * (255 - m) + 0x30 * m) / 255);
        bot = (u32)(((bot >> 16 & 255) * (255 - m) + 0x30 * m) / 255) << 16 | (u32)(((bot >> 8 & 255) * (255 - m) + 0x38 * m) / 255) << 8 | (u32)(((bot & 255) * (255 - m) + 0x10 * m) / 255);
    }
    {   /* water in pixel-art style: 6 colour bands from top to bottom, blended with a 2x2 ordered dither (no smooth
           gradient), soft light rays, and shimmering caustics just under the surface */
        static const u8 BAYER[4] = {0, 128, 192, 64};
        u16 band_c[7], band_r[7];
        u32 dimk = light < 100 ? (100 - light) / 15 : 0;
        for (i = 0; i < 7; i++) {
            u16 c = tk_mix(top, bot, (u32)(i > 5 ? 5 : i) * 51);
            band_c[i] = dimk ? tk_dark(c, dimk) : c;
            band_r[i] = dimk ? tk_dark(tk_light(c, i < 3 ? 2 : 1), dimk) : tk_light(c, i < 3 ? 2 : 1);
        }
        for (y = TK_TOP; y < TK_SAND; y++) {
            u16 *row = NW->tk_px + y * TK_W;
            u32 dd = y < TK_SURF ? 0 : (u32)(y - TK_SURF) * 5 * 255 / (TK_SAND - TK_SURF), b0 = dd / 255, fr = dd % 255;
            u16 air = tk_light(tk_mix(top, top, 0), 4);
            for (x = TK_L; x < TK_R; x++) {
                u32 b = b0 + (fr > BAYER[(y & 1) * 2 + (x & 1)] ? 1 : 0), ray = ((u32)(x * 2 + y) + t / 2) % 110;
                if (y < TK_SURF) { row[x] = air; continue; }
                row[x] = (ray < 12 && b < 4 && light > 30) ? band_r[b] : band_c[b];
                if (y < TK_SURF + 12 && light > 30) {     /* caustics: a drifting net of light near the top */
                    s32 wob = SIN[(y * 9 + t * 2) & 255] / 40;
                    if ((((u32)(x + wob) + t / 3) % 14) < 2 && ((u32)(x / 2 + y + t / 5) & 3) == 0) row[x] = tk_light(row[x], 3);
                }
            }
        }
    }
    for (x = TK_L; x < TK_R; x++) {                       /* the water line with a little ripple */
        NW->tk_px[TK_SURF * TK_W + x] = tk_light(tk_mix(top, top, 0), 6);
        if (SIN[(x * 6 + t * 3) & 255] > 90) NW->tk_px[(TK_SURF + 1) * TK_W + x] = tk_light(tk_mix(top, top, 0), 3);
    }
    for (i = 0; i < 8; i++) {                             /* faded background: leaf blades (fresh) or rock mounds (salt) */
        s32 bx = 22 + i * 39 + (i * 13) % 17, h = 36 + (i * 23) % 38, k, b;
        u16 c = tk_dark(tk_mix(top, bot, 175 + (i & 1) * 25), 1 + (100 - light) / 15);   /* dims with the light, like the water */
        if (salt) { for (k = 0; k < h / 2; k++) tk_dot(bx - (h / 2 - k) - 4, TK_SAND - k, (h / 2 - k) * 2 + 14, 1, c); }
        else for (b = -1; b <= 1; b++) {                  /* three soft blades per clump, leaning out and swaying */
            s32 bh = h - (b ? 10 : 0);
            for (k = 0; k < bh; k++) {
                s32 sway = (s32)SIN[(t + k * 3 + i * 40 + b * 30) & 255] * k / 127 / 6;
                s32 lean = b * k * k / (bh * 3);
                s32 wdt = 5 - k * 4 / bh;
                tk_dot(bx + b * 4 + lean + sway - wdt / 2, TK_SAND - k, wdt, 1, c);
            }
        }
    }
    for (y = TK_SAND - 2; y < TK_BOT; y++) {              /* gravel: chunky colourful pebbles, bumpy top */
        u16 *row = NW->tk_px + y * TK_W;
        for (x = TK_L; x < TK_R; x++) {
            u32 h = (u32)(x / 2) * 0x9E3779B1u ^ (u32)(y / 2) * 0x85EBCA77u, e;
            h ^= h >> 15; h *= 0x2C1B3C6Du; h ^= h >> 12;
            e = (u32)(x / 3) * 0x27D4EB2Fu; e ^= e >> 15;
            if (y < TK_SAND + (s32)(e & 1) - 1) continue;   /* bumpy edge */
            {
                u16 c = tk_mix(salt ? 0xE9DDB8 : 0xD8C291, salt ? 0xCDBB8E : 0xA9875A, (u32)(y - TK_SAND + 2) * 14);
                u32 k = h & 15, lx = (u32)x & 1, ly = (u32)y & 1;
                if (k < 3) {                              /* a pebble: lit top-left, shaded bottom-right */
                    c = tk_mix(PEBBLES[(h >> 4) % 6], PEBBLES[(h >> 4) % 6], 0);
                    if (!lx && !ly) c = tk_light(c, 3); else if (lx && ly) c = tk_dark(c, 3);
                }
                else if (k < 5) c = tk_dark(c, 2);
                else if (k == 5) c = tk_light(c, 3);
                if (y == TK_SAND + (s32)(e & 1) - 1) c = tk_dark(c, 3);   /* the shadow line along the top */
                row[x] = light < 100 ? tk_dark(c, (100 - light) / 15) : c;
            }
        }
    }
    NW->tk_dim = light < 100 ? (100 - light) / 15 : 0;    /* plants, decorations and fish dim with the light */
    /* heater: black cap at the lid, glass tube, warm element, suction cups */
    tk_dot(TK_L + 7, TK_TOP, 6, 9, 0x2104);
    tk_dot(TK_L + 8, TK_SURF + 4, 4, 46, tk_light(tk_mix(top, bot, 80), 3));
    tk_dot(TK_L + 9, TK_SURF + 8, 2, 38, (NW->tk_t / 20) & 1 ? 0xC2A6 : 0xB265);
    tk_dot(TK_L + 8, TK_SURF + 50, 4, 3, 0x4208);
    tk_dot(TK_L + 5, TK_SURF + 14, 3, 3, 0x6B4D); tk_dot(TK_L + 5, TK_SURF + 38, 3, 3, 0x6B4D);
    /* airline from the lid down to the air stone */
    tk_dot(TK_R - 10, TK_TOP, 2, TK_SAND - TK_TOP, 0x6B6D);
    tk_dot(TK_R - 16, TK_SAND - 6, 9, 6, 0x528A); tk_dot(TK_R - 15, TK_SAND - 7, 7, 1, 0x7BEF);
    for (i = 0; i < NW->tk_ndec; i++) {                   /* plants, wood, rocks, decorations: back to front */
        u32 sl = NW->tk_cslot[i];
        tk_sprite(sl, (s32)NW->tk_cx[i] * 2 - (s32)tk_spr_w(sl) / 2, TK_SAND + 6 - (s32)tk_spr_h(sl), 0);
    }
    for (i = 0; i < NW->tk_ndrop; i++) {                  /* coins and pearls to collect, twinkling */
        u32 sl = NW->tk_dslot[i];
        s32 dx = (s32)NW->tk_dx[i] * 2, dy = TK_SAND + 9 - (s32)tk_spr_h(sl);
        tk_sprite(sl, dx, dy, 0);
        if (((t / 6) + i * 5) % 16 == 0) tk_dot(dx + 2, dy, 2, 2, 0xFFFF);
    }
    for (i = 0; i < NW->tk_nfood; i++)                    /* food pellets */
        tk_dot(NW->tk_foodx[i] >> 4, NW->tk_foody[i] >> 4, 4, 2, 0xDB09);
    for (i = 0; i < NW->tk_nfish; i++) {                  /* fish, bobbing */
        u32 sl = NW->tk_fslot[i];
        s32 bob = SIN[(t * 3 + i * 37) & 255] / 60;
        tk_sprite(sl, (NW->tk_fx[i] >> 4) - (s32)tk_spr_w(sl) / 2, (NW->tk_fy[i] >> 4) + bob - (s32)tk_spr_h(sl) / 2, NW->tk_fdir[i]);
    }
    for (i = 0; i < 14; i++) {                            /* bubbles */
        s32 bx = NW->tk_bx[i], by = NW->tk_by[i];
        u16 c = tk_light(tk_mix(top, top, 0), 6);
        if (by <= TK_SURF) continue;
        tk_dot(bx, by - 1, 3, 1, c); tk_dot(bx - 1, by, 1, 2, c); tk_dot(bx + 3, by, 1, 2, c); tk_dot(bx, by + 2, 3, 1, c);
    }
    if (clean < 50) {                                     /* algae spots on the glass */
        u32 spots = (50 - clean) / 2;
        for (i = 0; i < (s32)spots; i++) tk_dot(TK_L + 4 + (i * 97 + 13) % (TK_R - TK_L - 8), TK_SURF + 2 + (i * 53 + 29) % (TK_SAND - TK_SURF - 4), 3, 2, tk_mix(0x2E5A1C, 0x6B8E23, i * 20));
    }
    NW->tk_dim = 0;
    for (i = 0; i < 4; i++) {                             /* glare streaks on the front glass */
        s32 x0 = 44 + i * 80;
        for (y = TK_TOP + 1; y < TK_SURF + 30; y++)
            for (x = 0; x < 7; x++) {
                s32 px = x0 + x - (y - TK_TOP) / 2;
                if (px > TK_L + 2 && px < TK_R - 3) NW->tk_px[y * TK_W + px] = tk_light(NW->tk_px[y * TK_W + px], 3);
            }
    }
    /* the room around the tank, then the tank itself: lid, frame, glass edges, base */
    {
        u32 acc = C_ACCENT;
        u32 wall0 = (u32)tk_mix(0x1A1E24, acc, 30), wall1 = (u32)tk_mix(0x0E1014, acc, 14);
        for (y = TK_BAR; y < TK_H; y++) {                 /* the wall behind, a touch of the accent in it */
            u16 room = (u16)(y & 1 ? wall1 : wall0);
            if (y >= TK_BOT + 6) {                        /* the wooden stand: planks with grain, a lit top edge */
                u32 py = (u32)(y - TK_BOT - 6);
                room = py == 0 ? tk_mix(0x8A5A36, 0x8A5A36, 0) : py % 4 == 3 ? tk_mix(0x3A2416, 0x3A2416, 0) : tk_mix(0x6B4226, 0x5A3820, py * 20);
                tk_dot(0, y, TK_W, 1, room);
                for (x = (s32)((py / 4) * 37 % 23); x < TK_W; x += 41) if (py % 4 != 3) NW->tk_px[y * TK_W + x] = tk_mix(0x4A2E1A, 0x4A2E1A, 0);
                continue;
            }
            if (y < TK_TOP - 4) tk_dot(0, y, TK_W, 1, room);
            else { tk_dot(0, y, TK_L - 2, 1, room); tk_dot(TK_R + 2, y, TK_W - TK_R - 2, 1, room); }
        }
    }
    tk_dot(TK_L - 2, TK_TOP - 4, TK_R - TK_L + 4, 4, 0x2124);         /* the lid, its top edge in the accent */
    tk_dot(TK_L - 2, TK_TOP - 4, TK_R - TK_L + 4, 1, tk_mix(C_ACCENT, 0x2A2A2A, 60));
    tk_dot(TK_L + 40, TK_TOP - 1, TK_R - TK_L - 80, 1, tk_mix(C_ACCENT, 0xFFFFFF, 150));   /* the light strip under the lid, in the accent */
    for (y = TK_TOP; y < TK_BOT; y++) {                   /* side frames and glass edges */
        u16 *row = NW->tk_px + y * TK_W;
        row[TK_L - 2] = 0x2124; row[TK_L - 1] = 0x31A8; row[TK_L] = 0x9EFB; row[TK_L + 1] = tk_light(row[TK_L + 1], 3);
        row[TK_R + 1] = 0x2124; row[TK_R] = 0x31A8; row[TK_R - 1] = 0x9EFB; row[TK_R - 2] = tk_light(row[TK_R - 2], 3);
    }
    tk_dot(TK_L - 2, TK_BOT, TK_R - TK_L + 4, 6, 0x2124);             /* the base trim, accent along its top */
    tk_dot(TK_L - 2, TK_BOT, TK_R - TK_L + 4, 1, tk_mix(C_ACCENT, 0x2A2A2A, 60));
    tk_dot(TK_L + 4, TK_BOT + 6, TK_R - TK_L - 8, 2, 0x0841);         /* its shadow on the stand */
    if (NW->tx_live[7][1][0]) {                           /* a dark strip behind the message, so it reads over the gravel */
        s32 mx = n[3] ? 4 : 6, mw = n[3] ? TK_PX - 8 : TK_W - 12, my = n[3] ? 137 : 123;
        for (y = my; y < my + 17; y++) for (x = mx; x < mx + mw; x++) { u16 *p = NW->tk_px + y * TK_W + x; *p = tk_dark(*p, 5); }
    }
    if (n[3]) {                                           /* the menu panel: the tank dimmed behind it, accent edges */
        u32 rows = n[5] > 5 ? 5 : n[5], sel = n[4], h = 22 + rows * TK_RH + 3, acc = C_ACCENT;
        u16 edge = tk_mix(acc, acc, 0), hl = tk_mix(0x141820, acc, 110), line = tk_mix(0x141820, acc, 50);
        for (y = TK_PY; y < TK_PY + (s32)h; y++)
            for (x = TK_PX; x < TK_PX + TK_PW; x++) {
                u16 *p = NW->tk_px + y * TK_W + x;
                *p = tk_dark(*p, 6);
            }
        tk_dot(TK_PX, TK_PY, TK_PW, 1, edge); tk_dot(TK_PX, TK_PY + (s32)h - 1, TK_PW, 1, edge);
        tk_dot(TK_PX, TK_PY, 1, (s32)h, edge); tk_dot(TK_PX + TK_PW - 1, TK_PY, 1, (s32)h, edge);
        tk_dot(TK_PX + 4, TK_PY + 20, TK_PW - 8, 1, line);  /* under the title */
        if (sel < rows) {
            s32 ry = TK_PY + 21 + (s32)sel * TK_RH;
            tk_dot(TK_PX + 3, ry, TK_PW - 6, TK_RH, hl);
            tk_dot(TK_PX + 3, ry, 2, TK_RH, edge);        /* a bar on its left */
        }
    }
    for (y = 0; y < TK_BAR; y++) tk_dot(0, y, TK_W, 1, tk_mix(0x1C2028, 0x111318, (u32)y * 255 / TK_BAR));   /* top bar */
    tk_dot(0, TK_BAR - 2, TK_W, 2, tk_mix(C_ACCENT, C_ACCENT, 0));
    tk_sprite(46, 5, 5, 0);                               /* coin and food icons in the top bar */
    tk_sprite(47, 82, 4, 0);
}

static void tk_move(void)
{
    s32 i, j;
    NW->tk_t++;
    for (i = 0; i < NW->tk_nfood; i++) {                  /* food sinks with a little drift, then rests on the sand */
        if (NW->tk_foody[i] < (TK_SAND - 3) << 4) {
            NW->tk_foody[i] += 9;
            NW->tk_foodx[i] += SIN[(NW->tk_t * 4 + i * 60) & 255] / 32;
        } else if (++NW->tk_foodt[i] > 160) {             /* uneaten after 8 s: gone */
            NW->tk_foodx[i] = NW->tk_foodx[NW->tk_nfood - 1]; NW->tk_foody[i] = NW->tk_foody[NW->tk_nfood - 1];
            NW->tk_foodt[i] = NW->tk_foodt[NW->tk_nfood - 1]; NW->tk_nfood--; i--;
        }
    }
    for (i = 0; i < NW->tk_nfish; i++) {
        s32 spd = 6 + NW->tk_fspd[i], best = -1, bd = 1 << 30, w = (s32)tk_spr_w(NW->tk_fslot[i]);
        for (j = 0; j < NW->tk_nfood; j++) {              /* nearest food? */
            s32 dx = NW->tk_foodx[j] - NW->tk_fx[i], dy = NW->tk_foody[j] - NW->tk_fy[i];
            s32 d = (dx < 0 ? -dx : dx) + (dy < 0 ? -dy : dy);
            if (d < bd) { bd = d; best = j; }
        }
        if (best >= 0) {                                  /* dart over and eat it */
            s32 dx = NW->tk_foodx[best] - NW->tk_fx[i], dy = NW->tk_foody[best] - NW->tk_fy[i];
            NW->tk_fvx[i] = dx > 0 ? spd * 2 : -spd * 2;
            NW->tk_fty[i] = NW->tk_foody[best];
            NW->tk_fy[i] += dy > 0 ? (dy > 24 ? 24 : dy) : (dy < -24 ? -24 : dy);
            if (bd < 6 << 4) {
                NW->tk_foodx[best] = NW->tk_foodx[NW->tk_nfood - 1]; NW->tk_foody[best] = NW->tk_foody[NW->tk_nfood - 1];
                NW->tk_foodt[best] = NW->tk_foodt[NW->tk_nfood - 1]; NW->tk_nfood--;
            }
        } else {                                          /* cruise, turn at the glass, wander up and down */
            if (NW->tk_fvx[i] > spd) NW->tk_fvx[i] -= 1; else if (NW->tk_fvx[i] < -spd) NW->tk_fvx[i] += 1;
            NW->tk_rng = NW->tk_rng * 1103515245u + 12345u;
            if (((NW->tk_rng >> 16) & 511) == 0) NW->tk_fvx[i] = -NW->tk_fvx[i];
            if (((NW->tk_rng >> 8) & 127) == 0) {
                s32 lo = TK_SURF + 14 + NW->tk_fdepth[i] * 26, span = 36;
                NW->tk_fty[i] = (lo + (s32)((NW->tk_rng >> 4) % (u32)span)) << 4;
            }
            NW->tk_fy[i] += (NW->tk_fty[i] - NW->tk_fy[i]) / 24;
        }
        NW->tk_fx[i] += NW->tk_fvx[i];
        if (NW->tk_fx[i] < (TK_L + w / 2 + 6) << 4) { NW->tk_fx[i] = (TK_L + w / 2 + 6) << 4; NW->tk_fvx[i] = spd; }
        if (NW->tk_fx[i] > (TK_R - w / 2 - 6) << 4) { NW->tk_fx[i] = (TK_R - w / 2 - 6) << 4; NW->tk_fvx[i] = -spd; }
        if (NW->tk_fy[i] > (TK_SAND - 14) << 4) NW->tk_fy[i] = (TK_SAND - 14) << 4;
        if (NW->tk_fy[i] < (TK_SURF + 12) << 4) NW->tk_fy[i] = (TK_SURF + 12) << 4;
        NW->tk_fdir[i] = NW->tk_fvx[i] < 0;               /* pictures face right; mirrored when swimming left */
    }
    for (i = 0; i < 14; i++) {                            /* bubbles: from the bubbler, or now and then anywhere */
        if (NW->tk_by[i] > TK_SURF) { NW->tk_by[i] -= 2; NW->tk_bx[i] += SIN[(NW->tk_t * 6 + i * 40) & 255] / 100; continue; }
        NW->tk_rng = NW->tk_rng * 1103515245u + 12345u;
        if (((NW->tk_rng >> 12) & 7) == 0) {
            u32 from_stone = NW->tk_bubbler || (NW->tk_rng & 0x30000);   /* mostly from the air stone, now and then anywhere */
            NW->tk_bx[i] = from_stone ? (s16)((NW->tk_bubbler ? NW->tk_bubbler * 2 : TK_R - 13) + (s32)((NW->tk_rng >> 4) % 7) - 3) : (s16)(TK_L + 10 + (NW->tk_rng >> 4) % (TK_R - TK_L - 20));
            NW->tk_by[i] = (s16)(TK_SAND - 6 - (from_stone ? 0 : (NW->tk_rng >> 9) % 30));
        }
    }
}

static void tick_tank(void)
{
    if (NW->active != VP_TANK || !NW->scr[VP_TANK]) {
        if (NW->tk_px && NW->active != VP_TANK) {         /* left the tank: picture memory back */
            if (NW->scr[VP_TANK]) lv_obj_set_size(NW->tk_img, 0, 0);
            lv_mem_free_fn(NW->tk_px);
            NW->tk_px = 0;
        }
        return;
    }
    if (NW->tx_seq[7] != NW->tx_shown[7]) { NW->tx_shown[7] = NW->tx_seq[7]; draw_tank_text(); }
    if (!NW->tk_px) {
        NW->tk_px = safe_alloc(TK_W * TK_H * 2);
        if (!NW->tk_px) { lv_label_set_text(NW->tk_msg, "Not enough memory for the tank"); return; }
        NW->tk_dsc[0] = 4u | ((u32)TK_W << 10) | ((u32)TK_H << 21);
        NW->tk_dsc[1] = TK_W * TK_H * 2;
        NW->tk_dsc[2] = (u32)NW->tk_px;
        tk_draw();
        lv_img_set_src(NW->tk_img, NW->tk_dsc);
        lv_obj_set_size(NW->tk_img, TK_W, TK_H);
        NW->tk_last = UPTIME_MS;
    }
    if ((u32)(UPTIME_MS - NW->tk_last) >= 50) {           /* 20 frames a second */
        NW->tk_last = UPTIME_MS;
        tk_move();
        tk_draw();
        lv_obj_invalidate(NW->tk_img);
    }
}

/* ---- scenes ------------------------------------------------------------------------------------
 * A list of drawing steps (colours RGB565 little end first, x as 2 bytes, y and sizes 1 byte):
 *  01 fill x y w h c | 02 rounded x y w h r c | 03 gradient x y w h c1 c2 | 04 circle cx cy r c
 *  05 arc cx cy r thick a0 a1 c (angles 0-255 clockwise from 12 o'clock, a0 == a1 full ring)
 *  06 line x0 y0 x1 y1 thick c | 07 picture slot x y flags(1 mirror) | 08 text x y w(2) font(0 12b,1 17,2 21) align c n chars
 *  09 ellipse cx cy rx ry c | 0A tint x y w h c alpha | 0B half disc cx cy r side(0 left 1 right) c
 *  0C triangle x0 y0 x1 y1 x2 y2 c | 0D stars seed count c (twinkling) */
#define SC_W 320
#define SC_H 172
static void sc_rect(s32 x, s32 y, s32 w, s32 h, u16 c)
{
    s32 i, j;
    if (x < 0) { w += x; x = 0; } if (y < 0) { h += y; y = 0; }
    if (x + w > SC_W) w = SC_W - x; if (y + h > SC_H) h = SC_H - y;
    for (j = 0; j < h; j++) { u16 *r = NW->sc_px + (y + j) * SC_W + x; for (i = 0; i < w; i++) r[i] = c; }
}
static u16 sc_blend(u16 a, u16 b, u32 t)                  /* t 0..255 from a to b */
{
    u32 r = ((a >> 11) * (255 - t) + (b >> 11) * t) / 255, g = (((a >> 5) & 63) * (255 - t) + ((b >> 5) & 63) * t) / 255;
    u32 bl = ((a & 31) * (255 - t) + (b & 31) * t) / 255;
    return (u16)(r << 11 | g << 5 | bl);
}
static void sc_ellipse(s32 cx, s32 cy, s32 rx, s32 ry, u16 c, s32 side)   /* side: -1 left half, 1 right half, 0 whole */
{
    s32 y, x;
    if (rx <= 0 || ry <= 0) return;
    for (y = -ry; y <= ry; y++) {
        s32 w = 0;
        while (w <= rx && (w * w) * ry * ry + (y * y) * rx * rx <= rx * rx * ry * ry) w++;
        w--;
        if (w < 0) continue;
        x = side > 0 ? cx : cx - w;
        sc_rect(x, cy + y, side ? w + 1 : 2 * w + 1, 1, c);
    }
}
#if NW_SETTINGS
static void se_paint(void);
#endif
static void sc_scene(void)
{
    const u8 *d, *e;
    {   /* take a private copy; if a new frame came in while copying, take it again (at most 3 tries) */
        u32 tries, seq;
        for (tries = 0; tries < 3; tries++) {
            seq = NW->sc_seq;
            NW->sc_work_len = NW->sc_live_len > sizeof(NW->sc_work) ? sizeof(NW->sc_work) : NW->sc_live_len;
            nw_copy(NW->sc_work, NW->sc_live, NW->sc_work_len);
            if (seq == NW->sc_seq) break;
        }
        NW->sc_shown = seq;
    }
    d = NW->sc_work; e = NW->sc_work + NW->sc_work_len;
    NW->sc_has_stars = 0;
    u32 lbl = 0, i;
#define X2(o) ((s32)(d[o] | d[(o) + 1] << 8))
#define C(o) ((u16)(d[o] | d[(o) + 1] << 8))
    sc_rect(0, 0, SC_W, SC_H, 0x1082);
    u32 op_t[14], t_op = UPTIME_MS, last_op = 0;
    for (i = 0; i < 14; i++) op_t[i] = 0;
    while (d < e) {
        { u32 now = UPTIME_MS; if (last_op < 14) op_t[last_op] += now - t_op; t_op = now; last_op = d[0]; }
        switch (d[0]) {
        case 1: sc_rect(X2(1), d[3], X2(4), d[6], C(7)); d += 9; break;
        case 2: {                                         /* rounded box: middle, then the rounded rows */
            s32 x = X2(1), y = d[3], w = X2(4), h = d[6], r = d[7], k; u16 c = C(8);
            if (r * 2 > h) r = h / 2; if (r * 2 > w) r = w / 2;
            sc_rect(x, y + r, w, h - 2 * r, c);
            for (k = 0; k < r; k++) {
                s32 dy = r - k, in = 0;
                while (in < r && (r - in) * (r - in) + dy * dy > r * r) in++;
                sc_rect(x + in, y + k, w - 2 * in, 1, c); sc_rect(x + in, y + h - 1 - k, w - 2 * in, 1, c);
            }
            d += 10; break; }
        case 3: { s32 k, h = d[6]; for (k = 0; k < h; k++) sc_rect(X2(1), d[3] + k, X2(4), 1, sc_blend(C(7), C(9), h > 1 ? (u32)k * 255 / (h - 1) : 0)); d += 11; break; }
        case 4: sc_ellipse(X2(1), d[3], d[4], d[4], C(5), 0); d += 7; break;
        case 5: {                                         /* arc / ring */
            s32 cx = X2(1), cy = d[3], r = d[4], t = d[5], x, y; u32 a0 = d[6], a1 = d[7]; u16 c = C(8);
            for (y = -r; y <= r; y++) for (x = -r; x <= r; x++) {
                s32 q = x * x + y * y;
                if (q > r * r || q < (r - t) * (r - t)) continue;
                if (a0 != a1) {
                    u32 a = (vz_angle(x, -y) + 192) & 255;   /* 0 at 12 o'clock, clockwise */
                    a = (256 - a) & 255;
                    if (a0 < a1 ? (a < a0 || a > a1) : (a < a0 && a > a1)) continue;
                }
                sc_rect(cx + x, cy + y, 1, 1, c);
            }
            d += 10; break; }
        case 6: {                                         /* line */
            s32 x0 = X2(1), y0 = d[3], x1 = X2(4), y1 = d[6], t = d[7] ? d[7] : 1, dx = x1 - x0, dy = y1 - y0, n, k; u16 c = C(8);
            n = (dx < 0 ? -dx : dx) > (dy < 0 ? -dy : dy) ? (dx < 0 ? -dx : dx) : (dy < 0 ? -dy : dy);
            if (n > 640) n = 640; if (t > 24) t = 24;          /* never a stall, whatever the bytes say */
            for (k = 0; k <= n; k++) sc_rect(x0 + (n ? dx * k / n : 0) - t / 2, y0 + (n ? dy * k / n : 0) - t / 2, t, t, c);
            d += 10; break; }
        case 7: {                                         /* a PC picture (magenta = see-through) */
            u32 sl = d[1], w, h, k, sx, sy; s32 x = X2(2), y = d[4]; const u16 *src;
            if (sl < PET_SLOTS && NW->pet_ok[sl] && NW->slot_mem[sl]) {
                w = NW->pet_w[sl]; h = NW->pet_h[sl]; k = NW->pet_k[sl] ? NW->pet_k[sl] : 1; src = (const u16 *)NW->slot_mem[sl];
                for (sy = 0; sy < h; sy++) for (sx = 0; sx < w; sx++) {
                    u16 c = src[sy * w + ((d[5] & 1) ? w - 1 - sx : sx)];
                    if (c != 0xF81F) sc_rect(x + (s32)(sx * k), y + (s32)(sy * k), (s32)k, (s32)k, c);
                }
            }
            d += 6; break; }
        case 8: {                                         /* text: 08 x(2) y w(2) font align c(2) n chars, one of 12 labels */
            static const void *const fonts[3] = {FONT_BOLD_12, FONT_REGULAR_17, FONT_REGULAR_21};
            static const u8 lh[3] = {16, 21, 27};
            u32 n = d[10], f = d[6] > 2 ? 0 : d[6];
            if (lbl < 12) {
                char txt[40];
                lv_obj_t *l = NW->sc_lbl[lbl];
                sc_lbl_t *m = &NW->sc_lm[lbl++];
                u32 key[2], same = 1;
                for (i = 0; i < n && i < 39; i++) txt[i] = (char)d[11 + i];
                txt[i] = 0;
                /* only what changed goes to LVGL: each setter re-lays the label out, and a radar frame used to spend
                   ~0.4 s re-applying 12 labels that hadn't changed */
                key[0] = (u32)X2(1) | (u32)d[3] << 16 | (u32)f << 24 | (u32)(d[7] & 3) << 26;
                key[1] = (u32)X2(4) | (u32)C(8) << 16;
                if (m->l != l || m->key[0] == ~0u) { m->l = l; m->key[0] = ~key[0]; m->key[1] = ~key[1]; m->txt[0] = 1; m->txt[1] = 0; }   /* unknown: set everything */
                if (m->key[0] != key[0] || m->key[1] != key[1]) {
                    if ((m->key[0] & 0xFFFFFF) != (key[0] & 0xFFFFFF)) lv_obj_set_pos(l, (lv_coord_t)X2(1), d[3]);
                    if ((m->key[0] >> 24) != (key[0] >> 24) || (m->key[1] & 0xFFFF) != (key[1] & 0xFFFF)) {
                        lv_obj_set_size(l, (lv_coord_t)(X2(4) ? X2(4) : 1), lh[f]);
                        style_text_font(l, fonts[f], 0);
                        style_text_align(l, d[7] == 1 ? ALIGN_CENTER : d[7] == 2 ? ALIGN_RIGHT : ALIGN_LEFT, 0);
                    }
                    if ((m->key[1] >> 16) != (key[1] >> 16)) style_text_color(l, C(8), 0);
                    m->key[0] = key[0]; m->key[1] = key[1];
                }
                for (i = 0; txt[i] && txt[i] == m->txt[i]; i++) {}
                if (txt[i] != m->txt[i]) same = 0;
                if (!same) { lv_label_set_text(l, txt); for (i = 0; i <= n && i < 40; i++) m->txt[i] = txt[i]; }
            }
            d += 11 + n; break; }
        case 9: sc_ellipse(X2(1), d[3], d[4], d[5], C(6), 0); d += 8; break;
        case 10: {                                        /* tint a box towards a colour */
            s32 x = X2(1), y = d[3], w = X2(4), h = d[6], j, k; u16 c = C(7); u32 a = d[9];
            for (j = y; j < y + h && j < SC_H; j++) for (k = x; k < x + w && k < SC_W; k++)
                if (j >= 0 && k >= 0) NW->sc_px[j * SC_W + k] = sc_blend(NW->sc_px[j * SC_W + k], c, a);
            d += 10; break; }
        case 11: sc_ellipse(X2(1), d[3], d[4], d[4], C(6), d[5] ? 1 : -1); d += 8; break;
        case 12: {                                        /* triangle */
            s32 x0 = X2(1), y0 = d[3], x1 = X2(4), y1 = d[6], x2 = X2(7), y2 = d[9], y, x; u16 c = C(10);
            s32 lo = y0 < y1 ? (y0 < y2 ? y0 : y2) : (y1 < y2 ? y1 : y2), hi = y0 > y1 ? (y0 > y2 ? y0 : y2) : (y1 > y2 ? y1 : y2);
            for (y = lo; y <= hi; y++) {
                s32 xs[3], m = 0, k;
                s32 px[3] = {x0, x1, x2}, py[3] = {y0, y1, y2};
                for (k = 0; k < 3; k++) {
                    s32 a = k, b = (k + 1) % 3;
                    if ((py[a] <= y && py[b] > y) || (py[b] <= y && py[a] > y)) xs[m++] = px[a] + (y - py[a]) * (px[b] - px[a]) / (py[b] - py[a]);
                }
                if (m >= 2) { x = xs[0] < xs[1] ? xs[0] : xs[1]; sc_rect(x, y, (xs[0] < xs[1] ? xs[1] : xs[0]) - x + 1, 1, c); }
            }
            d += 12; break; }
        case 13: {                                        /* twinkling stars */
            NW->sc_has_stars = 1;
            u32 seed = d[1], n = d[2], k; u16 c = C(3);
            for (k = 0; k < n; k++) {
                u32 h = (seed * 2654435761u) ^ (k * 40503u * 977u);
                h ^= h >> 13; h *= 0x5bd1e995u; h ^= h >> 15;
                if (((h >> 24) + NW->tk_t / 4 + k) % 9) sc_rect((s32)(h % SC_W), (s32)((h >> 9) % SC_H), 1 + ((h >> 20) & 1), 1, c);
            }
            d += 5; break; }
        default: d = e; break;                            /* unknown step: stop */
        }
    }
    { u32 now = UPTIME_MS; if (last_op < 14) op_t[last_op] += now - t_op; t_op = now; }
    for (; lbl < 12; lbl++) {                             /* the labels this frame doesn't use: emptied once */
        sc_lbl_t *m = &NW->sc_lm[lbl];
        if (m->l != NW->sc_lbl[lbl] || m->txt[0]) { lv_label_set_text(NW->sc_lbl[lbl], ""); m->l = NW->sc_lbl[lbl]; m->txt[0] = 0; m->key[0] = ~0u; }
    }
    op_t[0] += UPTIME_MS - t_op;                          /* (0: clearing unused labels) */
    for (i = 0; i < 14; i++) if (op_t[i] > NW->dbg_op[i]) NW->dbg_op[i] = op_t[i];   /* (measuring: slowest frame's ms per step kind) */
#if NW_SETTINGS
    if (NW->sc_app == (0x80 | VP_SETTINGS)) se_paint();
#endif
#undef X2
#undef C
}
#if NW_SETTINGS

/* ---- Settings page, drawn here (works without the PC) ------------------------------------------------
 * The PC sends the rows as text page 4: fields 0-5 names, 6-11 values, 12 hint; nums 0 highlighted row,
 * 1 editing, 2 lighting effect, 3 hue/2, 4 saturation/2, 5 brightness/2, 6 speed/2, 7 = 1 when 2-6 are real.
 * The screen composes its own scene from that (the list) and paints a detailed ND104 into it: the top
 * (keycaps lit per key, light bar, side glow, screen, knob) and, every few seconds, the underside
 * (feet, centre panel, the two underglow light slots). Without the PC it shows the last values it had. */
#define SE_X 6
#define SE_Y 15
#define SE_W 308
#define SE_H 67
static u16 se565(u32 c) { return (u16)(((c >> 19) & 31) << 11 | ((c >> 10) & 63) << 5 | ((c >> 3) & 31)); }
static u32 se_hsv(u32 h, u32 s, u32 v)
{
    u32 i = h * 6 / 256, f = (h * 6) % 256, p = v * (255 - s) / 255, q = v * (255 - s * f / 255) / 255, t = v * (255 - s * (255 - f) / 255) / 255, r, g, b;
    switch (i) { case 0: r = v; g = t; b = p; break; case 1: r = q; g = v; b = p; break; case 2: r = p; g = v; b = t; break;
                 case 3: r = p; g = q; b = v; break; case 4: r = t; g = p; b = v; break; default: r = v; g = p; b = q; break; }
    return r << 16 | g << 8 | b;
}
static u32 se_mix(u32 a, u32 b, u32 t)                    /* t 0..255 from a to b */
{
    u32 out = 0, sh;
    for (sh = 0; sh < 24; sh += 8) out |= ((((a >> sh) & 255) * (255 - t) + ((b >> sh) & 255) * t) / 255) << sh;
    return out;
}
static u8 se_put(u8 *d, u32 at, const u8 *b, u32 n) { u32 i; if (at + n > sizeof(NW->sc_live)) return 0; for (i = 0; i < n; i++) d[at + i] = b[i]; return 1; }
static u32 se_text(u8 *d, u32 at, s32 x, s32 y, s32 w, u32 align, u32 col, const char *t)
{
    u8 h[11]; u32 n = 0; u16 c = se565(col);
    while (t[n] && n < 39) n++;
    h[0] = 8; h[1] = (u8)x; h[2] = (u8)(x >> 8); h[3] = (u8)y; h[4] = (u8)w; h[5] = (u8)(w >> 8); h[6] = 0; h[7] = (u8)align;
    h[8] = (u8)c; h[9] = (u8)(c >> 8); h[10] = (u8)n;
    if (!se_put(d, at, h, 11) || !se_put(d, at + 11, (const u8 *)t, n)) return at;
    return at + 11 + n;
}
static u32 se_box(u8 *d, u32 at, s32 x, s32 y, s32 w, s32 h, s32 r, u32 col)
{
    u16 c = se565(col);
    u8 b[10] = {2, (u8)x, (u8)(x >> 8), (u8)y, (u8)w, (u8)(w >> 8), (u8)h, (u8)r, (u8)c, (u8)(c >> 8)};
    return se_put(d, at, b, 10) ? at + 10 : at;
}

/* ---- the keyboard's lighting, drawn like the keyboard does it ----
 * Effects measured one by one on the keyboard firmware in the emulator (Dec 12 2026): keys = QMK's RGB-matrix list
 * (51, incl. Flower Blooming at 23, Starlight Dual Sat before Dual Hue, Chilkey's fixed blue at 50), the light bar and
 * side strips = QMK's RGB-light list (44, fixed blue at 43). The maths follows QMK's own effects (time from speed,
 * positions in QMK's 224 x 64 key grid); random ones use a fixed hash so the picture is steady between frames. */
static u32 se_rand(u32 a) { a ^= a >> 15; a *= 0x2C1B3C6Du; a ^= a >> 12; a *= 0x297A2D39u; return a ^ (a >> 15); }
static u32 se_sin8(u32 a) { return (u32)(128 + SIN[a & 255]); }
static u32 se_abs(s32 v) { return (u32)(v < 0 ? -v : v); }
static u32 se_isqrt(u32 v) { u32 r = 0, b = 1u << 14; while (b > v) b >>= 2; while (b) { if (v >= r + b) { v -= r + b; r = (r >> 1) + b; } else r >>= 1; b >>= 2; } return r; }
static u32 se_atan8(s32 y, s32 x)                         /* 0..255 round the circle, like QMK's atan2_8 */
{
    u32 ax = se_abs(x), ay = se_abs(y), a;
    if (!ax && !ay) return 0;
    a = ax >= ay ? ay * 32 / ax : 64 - ax * 32 / ay;      /* 0..64 in the first octant pair */
    if (x < 0) a = 128 - a;
    if (y < 0) a = 256 - a;
    return a & 255;
}
static u32 se_clip(s32 v) { return (u32)(v < 0 ? 0 : v > 255 ? 255 : v); }

/* one key light: QMK point x 0..224, y 0..64, key number k, at ms */
static u32 se_fx(s32 x, s32 y, u32 k, u32 ms)
{
    volatile u8 *n = NW->tx_num[4];
    u32 known = n[7] == 1, e = known ? n[2] : 13, spd = known ? n[6] * 2u : 127;
    s32 H = known ? n[3] * 2 : 0, S = known ? n[4] * 2 : 255, V = known ? n[5] * 2 : 200;
    u32 t = (ms * (spd / 4 + 1) / 256) & 255;             /* QMK's effect time */
    s32 dx = x - 112, dy = y - 32;
    u32 dist = se_isqrt((u32)(dx * dx + dy * dy)), ang = se_atan8(dy, dx), r;
    s32 co = (s32)se_sin8(t + 64) - 128, si = (s32)se_sin8(t) - 128;
    u32 slot = ms / 1100, age = ms - slot * 1100;         /* the reactive effects: a pretend key press every 1.1 s */
    s32 px = (s32)(se_rand(slot) % 200) + 12, py = (s32)(se_rand(slot + 77) % 56) + 4;
    u32 pd = se_isqrt((u32)((x - px) * (x - px) + (y - py) * (y - py)));
    V = V * 220 / 255 + 20;                               /* a little light even when dim, so the picture reads */
    switch (e) {
    case 0: return 0x15171C;
    case 2: break;                                        /* alphas & mods: this keyboard marks no key as a modifier, so all one colour (measured) */
    case 3: H += (s32)(spd / 4) * (y >> 4); break;                                        /* gradients */
    case 4: H += (s32)(spd / 4) * (x >> 5); break;
    case 5: V = V * (s32)(se_abs((s32)se_sin8(t) - 128) * 2) / 255; break;                /* breathing */
    case 6: case 7: { s32 d = (s32)se_abs(x * 228 / 255 + 28 - (s32)t) * 8;               /* bands */
        if (e == 6) S = S > d ? S - d : 0; else V = V > d ? V - d : 0; break; }
    case 8: S = S * (s32)((S - t - ang * 3) & 255) / 255; break;                          /* pinwheel bands */
    case 9: V = V * (s32)((V - t - ang * 3) & 255) / 255; break;
    case 10: S = S * (s32)((S + dist - t - ang) & 255) / 255; break;                      /* spiral bands */
    case 11: V = V * (s32)((V + dist - t - ang) & 255) / 255; break;
    case 12: H += (s32)t; break;                                                          /* cycles */
    case 13: H = x - (s32)t; break;
    case 14: H = y - (s32)t; break;
    case 15: H += (s32)se_abs(y - 32) + x - (s32)t; break;
    case 16: H = (s32)(3 * dist / 2 + t); break;
    case 17: { s32 ex = 56 - (s32)se_abs(dx); H = (s32)(3 * se_isqrt((u32)(ex * ex + dy * dy)) + t); break; }
    case 18: H = (s32)(ang + t); break;
    case 19: H = (s32)dist - (s32)t - (s32)ang; break;
    case 20: H += (dy * co + dx * si) / 128; break;                                       /* beacons, pinwheels */
    case 21: H += (dy * 2 * co + dx * 2 * si) / 128; break;
    case 22: H += (dy * 3 * co + (56 - (s32)se_abs(dx)) * 3 * si) / 128; break;
    case 23: H += (y < 32 ? x : -x) + (s32)t; break;                                       /* flower blooming */
    case 24: r = se_rand(k * 31 + (ms + k * 97) / 700); H += (s32)(r & 127) - 64; break;  /* raindrops */
    case 25: r = se_rand(k * 53 + (ms + k * 61) / 500); H = (s32)(r & 255); S = 128 + (s32)((r >> 8) & 127); V = V * (s32)(64 + ((r >> 16) & 191)) / 255; break;
    case 26: H += (s32)(se_abs((s32)se_sin8(t) - 128) * 12 / 255); break;                 /* hue effects */
    case 27: H += (s32)(se_abs((s32)se_sin8(t) + x - 128) * 12 / 255); break;
    case 28: H += (s32)(se_abs(x - (s32)t) * 24 / 255); break;
    case 29: r = se_rand(k * 37 + ms / 200); if (r % 9) return 0x15171C; H = (s32)(r >> 8); break;   /* pixel rain (QMK's order: rain, flow, fractal; measured) */
    case 30: r = se_rand((u32)(x / 14) * 7 + ms / 150 + (u32)y / 14 * 131); if (r % 3) return 0x15171C; H = (s32)(r >> 8); break;   /* pixel flow */
    case 31: r = se_rand(se_abs(dx) / 14 * 31 + (u32)y / 14 * 7 + ms / 300); if (!(r & 1)) return 0x15171C; break;   /* pixel fractal */
    case 32: r = se_rand(k * 91 + ms / 900); if (r % 9 > 1) return 0x15171C; H = r % 9 ? 40 : 0; S = 255; break;   /* typing heatmap */
    case 33: { u32 head = (ms / 90 + se_rand((u32)x / 14) % 12) % 12, row = (u32)y / 6; /* digital rain */
        u32 d = (head + 12 - row) % 12; if (d > 4) return 0x15171C; H = 85; S = d ? 255 : 80; V = V * (s32)(5 - d) / 5; break; }
    case 34: if (pd > 8 || age > 600) return 0x15171C; V = V * (s32)(600 - age) / 600; break;     /* reactive */
    case 35: if (pd <= 8 && age < 600) H += (s32)(600 - age) / 5; break;
    case 36: case 37: if (pd > age / 12 + 6 || age > 700) return 0x15171C; V = V * (s32)(700 - age) / 700; break;
    case 38: case 39: if ((se_abs(x - px) > 6 && se_abs(y - py) > 6) || age > 700) return 0x15171C; V = V * (s32)(700 - age) / 700; break;
    case 40: case 41: if ((se_abs(x - px) > 6 && se_abs(y - py) > 6) || se_abs((s32)pd - (s32)age / 8) > 10) return 0x15171C; break;
    case 42: case 43: if (se_abs((s32)pd - (s32)age / 6) > 9) return 0x15171C; H += (s32)pd * 4; break;   /* splash */
    case 44: case 45: if (se_abs((s32)pd - (s32)age / 6) > 9) return 0x15171C; break;
    case 46: case 47: case 48: r = se_rand(k * 17);                                     /* starlight */
        V = V * (s32)se_sin8(ms / 9 + r) / 255;
        if (e == 47) S -= (s32)((r >> 8) & 127);
        if (e == 48) H += (s32)((r >> 8) & 63) - 32;
        break;
    case 49: V = V * (s32)(se_abs((s32)se_sin8(((ms + k * 315) * (spd / 8 + 1) / 256) & 255) - 128) * 2) / 255; break;   /* riverflow */
    case 50: return 0x000055;                                                             /* Chilkey's fixed blue */
    }
    return se_hsv((u32)H & 255, se_clip(S), se_clip(V));
}
/* light bar + side strips, LED k 0..14 (0-4 the bar, 5-9 left side, 10-14 right side) */
static u32 se_bar(u32 k, u32 ms)
{
    u32 known = NW->kb_bar_known, e = known ? NW->kb_bar[1] : 6, m, r;
    s32 H = known ? NW->kb_bar[3] : 0, S = known ? NW->kb_bar[4] : 255, V = known ? NW->kb_bar[0] : 200;
    u32 pos = k % 5 + (k >= 10 ? 5 : 0);                  /* the two strips run as one row of 10 */
    V = V * 220 / 255 + 20;
    if (e == 0) return 0x15171C;
    if (e == 43) return 0x000055;
    if (e >= 2 && e <= 5) { static const u16 per[4] = {3000, 2000, 1400, 900}; V = V * (s32)se_sin8(ms * 256 / per[e - 2] - 64) / 255; }
    else if (e >= 6 && e <= 8) H += (s32)(ms / (e == 6 ? 60 : e == 7 ? 30 : 15));                      /* rainbow mood */
    else if (e >= 9 && e <= 14) { m = e - 9; H += (s32)(pos * 25) * (m & 1 ? -1 : 1) + (s32)(ms / (40 - m * 5)); }   /* swirl */
    else if (e >= 15 && e <= 23) {                        /* snake (15-20), knight (21-23): a short lit run moving along */
        u32 len = e >= 21 ? 3 : 4, step = e >= 21 ? 120 - (e - 21) * 30 : 160 - ((e - 15) / 2) * 40, n = 10 + len, p = (ms / step) % (e >= 21 ? 2 * n : n);
        s32 at = (s32)(e >= 21 && p >= n ? 2 * n - 1 - p : p) - (s32)len, d = (s32)pos - at;
        if (e < 21 && (e & 1)) d = (s32)(9 - pos) - at;
        if (d < 0 || d >= (s32)len) return 0x15171C;
        V = V * (s32)(len - (u32)d) / (s32)len;
    }
    else if (e == 24) { if (((pos + ms / 1000) & 1)) H = 85; else H = 0; S = 255; }                   /* christmas */
    else if (e >= 25 && e <= 34) { static const u8 range[5] = {255, 170, 127, 85, 64}; m = e - 25; H += (s32)(pos * range[m % 5] / 10) * (m >= 5 ? -1 : 1); }   /* gradients */
    else if (e == 35) { m = (ms / 800) % 3; return m == 0 ? 0xC00000 : m == 1 ? 0x00C000 : 0x0000C0; }   /* RGB test */
    else if (e == 36) { if ((pos < 5) == ((ms / 500) & 1)) return 0x15171C; }                         /* alternating */
    else if (e >= 37 && e <= 42) { r = se_rand(k * 13 + ms / (300 - (e - 37) * 40)); if (r % 4) return 0x15171C; V = V * (s32)(96 + (r >> 8) % 160) / 255; }   /* twinkle */
    return se_hsv((u32)H & 255, se_clip(S), se_clip(V));
}

static void se_px(s32 x, s32 y, u16 c) { if (x >= 0 && y >= 0 && x < SC_W && y < SC_H) NW->sc_px[y * SC_W + x] = c; }
static void se_add(s32 x, s32 y, s32 w, s32 h, u32 col, u32 a)   /* blend a box towards a colour (a 0..255) */
{
    s32 i, j; u16 c = se565(col);
    for (j = y; j < y + h; j++) for (i = x; i < x + w; i++)
        if (i >= 0 && j >= 0 && i < SC_W && j < SC_H) NW->sc_px[j * SC_W + i] = sc_blend(NW->sc_px[j * SC_W + i], c, a);
}
static void se_rbox(s32 x, s32 y, s32 w, s32 h, s32 r, u32 col)
{
    s32 k; u16 c = se565(col);
    if (r * 2 > h) r = h / 2; if (r * 2 > w) r = w / 2;
    sc_rect(x, y + r, w, h - 2 * r, c);
    for (k = 0; k < r; k++) {
        s32 dy = r - k, in = 0;
        while (in < r && (r - in) * (r - in) + dy * dy > r * r) in++;
        sc_rect(x + in, y + k, w - 2 * in, 1, c); sc_rect(x + in, y + h - 1 - k, w - 2 * in, 1, c);
    }
}
static void se_ring(s32 cx, s32 cy, s32 r, u32 col)
{
    s32 x = r, y = 0, err = 1 - r; u16 c = se565(col);
    while (x >= y) {
        se_px(cx + x, cy + y, c); se_px(cx - x, cy + y, c); se_px(cx + x, cy - y, c); se_px(cx - x, cy - y, c);
        se_px(cx + y, cy + x, c); se_px(cx - y, cy + x, c); se_px(cx + y, cy - x, c); se_px(cx - y, cy - x, c);
        y++; if (err < 0) err += 2 * y + 1; else { x--; err += 2 * (y - x) + 1; }
    }
}

/* one keycap: under-glow around it, dark body, lighter top face, a shine-through legend in the key's light */
static s32 se_key(s32 x, s32 y, s32 w, s32 h, u32 tick, u32 legend)
{
    s32 qx = (x - SE_X - 6) * 224 / 290, qy = (y - SE_Y - 5) * 64 / 48;
    u32 led = se_fx(qx < 0 ? 0 : qx, qy < 0 ? 0 : qy, (u32)(qx / 15 + (qy / 13) * 16), tick);
    if (NW->ds_row >= 12 && NW->ds_row <= 16) led = se_mix(led, 0x000000, 190);   /* picking a light-bar setting (rows DS_BEFFECT..DS_BSPEED): the keys step back */
    se_add(x - 1, y - 1, w + 2, h + 2, led, 150);                        /* light leaking round the cap */
    sc_rect(x, y, w, h, se565(0x1E2027));                                /* cap sides */
    sc_rect(x + 1, y, w - 2, h - 2, se565(se_mix(0x2C2F37, led, 70)));   /* top face, tinted by the light under it */
    sc_rect(x + 1, y, w - 2, 1, se565(se_mix(0x3A3D46, led, 60)));       /* its lit top edge */
    if (legend && w >= 5) sc_rect(x + 2, y + 2, w >= 16 ? 6 : 3, 2, se565(se_mix(led, 0xFFFFFF, 40)));   /* the legend, light shining through */
    return w;
}

static void se_front(u32 tick)
{
    s32 i, r, x, y;
    const s32 u = 13, top = SE_Y + 5;                                    /* one key unit 13 px wide; rows 8 px apart */
    /* the underglow strips light the desk round both ends */
    for (i = 0; i < 5; i++) {
        u32 a = 110 - i * 20;
        se_add(SE_X - 5 + i, SE_Y + 6, 1, SE_H - 10, se_bar(5 + (u32)i, tick), a);
        se_add(SE_X + SE_W + 4 - i, SE_Y + 6, 1, SE_H - 10, se_bar(10 + (u32)i, tick), a);
    }
    /* aluminium case: shadow, body, front lip, lit top edge */
    se_rbox(SE_X + 1, SE_Y + 2, SE_W, SE_H, 6, 0x050608);
    se_rbox(SE_X, SE_Y, SE_W, SE_H, 6, 0x23262D);
    sc_rect(SE_X + 3, SE_Y + SE_H - 4, SE_W - 6, 3, se565(0x1A1C22));
    sc_rect(SE_X + 6, SE_Y, SE_W - 12, 1, se565(0x4A4E58));
    se_rbox(SE_X + 3, SE_Y + 3, SE_W - 6, SE_H - 8, 3, 0x0C0D11);         /* the dark plate the keys sit in */
    x = SE_X + 6;
    /* function row: Esc, gap, F1-F12 in threes of four, then Print / Scroll / Pause */
    y = top;
    x += se_key(x, y, u - 1, 6, tick, 1) + 1 + u / 2;
    for (r = 0; r < 3; r++) { for (i = 0; i < 4; i++) x += se_key(x, y, u - 1, 6, tick, 1) + 1; x += u / 3; }
    {   s32 nx = SE_X + 6 + (s32)(15.25f * u);
        for (i = 0; i < 3; i++) se_key(nx + i * u, y, u - 1, 6, tick, 1);
    }
    /* the screen module over the numpad: Calc key, the little screen (showing this page), the knob */
    {
        s32 px = SE_X + 6 + (s32)(18.5f * u), sw = 30;
        {   s32 cx = px + 5, cy = y + 3;                  /* Calc: a round aluminium button, not a keycap */
            sc_ellipse(cx, cy + 1, 5, 5, se565(0x08090B), 0);              /* shadow */
            sc_ellipse(cx, cy, 5, 5, se565(0x464646), 0);                  /* rim */
            sc_ellipse(cx, cy - 1, 4, 4, se565(0x696969), 0);              /* top face */
            se_ring(cx, cy - 1, 4, 0x575757);
            sc_rect(cx - 2, cy - 3, 2, 1, se565(0x9A9A9A));                /* light catching the top edge */
        }
        sc_rect(px + u - 1, y - 2, sw + 2, 10, se565(0x08090C));
        sc_rect(px + u, y - 1, sw, 8, se565(0x0E1320));
        sc_rect(px + u + 1, y, sw - 2, 1, se565(C_ACCENT));
        sc_rect(px + u + 2, y + 2, 12, 1, se565(0x8A93A3));
        sc_rect(px + u + 2, y + 4, 18, 1, se565(se_mix(C_ACCENT, 0x0E1320, 120)));
        sc_ellipse(px + u + sw + 8, y + 2, 6, 6, se565(0x0A0B0E), 0);   /* knob: shadow, body, knurl, top, fin */
        sc_ellipse(px + u + sw + 7, y + 1, 6, 6, se565(0x4B505B), 0);
        se_ring(px + u + sw + 7, y + 1, 6, 0x2F333B);
        sc_ellipse(px + u + sw + 7, y + 1, 4, 4, se565(0x6B7280), 0);
        sc_rect(px + u + sw + 7, y - 3, 1, 4, se565(0xD5D9E0));
    }
    /* the five main rows, the navigation block and the numpad */
    {
        static const u8 w4[5][15] = {          /* key widths in quarter units */
            {4,4,4,4,4,4,4,4,4,4,4,4,4,8,0}, {6,4,4,4,4,4,4,4,4,4,4,4,4,6,0},
            {7,4,4,4,4,4,4,4,4,4,4,4,9,0,0}, {9,4,4,4,4,4,4,4,4,4,4,11,0,0,0},
            {5,5,5,25,5,5,5,5,0,0,0,0,0,0,0}};
        for (r = 0; r < 5; r++) {
            s32 ky = top + 9 + r * 8;
            x = SE_X + 6;
            for (i = 0; i < 15 && w4[r][i]; i++) {
                s32 w = w4[r][i] * u / 4;
                se_key(x, ky, w - 1, 7, tick, !(r == 4 && i == 3));
                x += w;
            }
            {   s32 nx = SE_X + 6 + (s32)(15.25f * u), k;           /* Ins Home PgUp / Del End PgDn / arrows */
                if (r <= 1) for (k = 0; k < 3; k++) se_key(nx + k * u, ky, u - 1, 7, tick, 1);
                if (r == 3) se_key(nx + u, ky, u - 1, 7, tick, 1);
                if (r == 4) for (k = 0; k < 3; k++) se_key(nx + k * u, ky, u - 1, 7, tick, 1);
            }
            {   s32 px = SE_X + 6 + (s32)(18.5f * u), k;             /* numpad: + and Enter are two rows tall */
                for (k = 0; k < 4; k++) {
                    if (k == 3 && (r == 1 || r == 3)) continue;
                    if (r == 4 && k == 1) continue;
                    se_key(px + k * u, ky, (r == 4 && k == 0 ? 2 * u : u) - 1, (k == 3 && (r == 0 || r == 2)) ? 15 : 7, tick, 1);
                }
            }
        }
        /* the light bar (LEDs 115-119) in the plate under Del / End / Page Down */
        {   s32 nx = SE_X + 6 + (s32)(15.25f * u), k;
            for (k = 0; k < 5; k++) {
                u32 c = se_bar((u32)k, tick);
                se_add(nx + k * 8 - 2, top + 24, 11, 6, c, 110);
                sc_rect(nx + k * 8, top + 25, 7, 3, se565(c));
            }
        }
    }
}

static void se_back(u32 tick)
{
    /* the underside, from the ND104 line drawing (outer case 57..1287 x 192..560), flipped left-to-right */
#define BX(v) (SE_X + ((s32)(v) - 57) * SE_W / 1230)
#define BY(v) (SE_Y + ((s32)(v) - 192) * SE_H / 368)
    s32 i, k, side;
    se_rbox(SE_X + 1, SE_Y + 2, SE_W, SE_H, 6, 0x050608);
    se_rbox(SE_X, SE_Y, SE_W, SE_H, 6, 0x23262D);
    se_ring(BX(82), BY(218), 2, 0x4A4E58); se_ring(BX(1262), BY(218), 2, 0x4A4E58);
    se_ring(BX(82), BY(537), 2, 0x4A4E58); se_ring(BX(1262), BY(537), 2, 0x4A4E58);
    se_rbox(BX(150), BY(215), BX(1195) - BX(150), SE_Y + SE_H - BY(215) - 1, 12, 0x1C1E24);   /* stepped inner shell */
    se_rbox(BX(178), BY(232), BX(1166) - BX(178), SE_Y + SE_H - BY(232) - 1, 9, 0x282B33);
    sc_rect(BX(230), BY(196), BX(1115) - BX(230), 4, se565(0x1C1E24));                        /* back-edge recess + tabs */
    sc_rect(BX(469), SE_Y, 3, 3, se565(0x3A3D46)); sc_rect(BX(859), SE_Y, 3, 3, se565(0x3A3D46));
    {   static const s16 fx[4] = {228, 1113, 228, 1113}, fy[4] = {280, 280, 500, 500};          /* rubber feet */
        for (i = 0; i < 4; i++) { sc_ellipse(BX(fx[i]), BY(fy[i]), 4, 4, se565(0x141518), 0); se_ring(BX(fx[i]), BY(fy[i]), 4, 0x4A4E58); se_ring(BX(fx[i]), BY(fy[i]), 2, 0x33363E); }
    }
    {   s32 x0 = BX(255), x1 = BX(1090), y0 = BY(305), y1 = BY(467), rr = (y1 - y0) / 2;       /* centre panel */
        se_rbox(x0, y0, x1 - x0, y1 - y0, rr, 0x1C1E24);
        for (k = 0; k < 3; k++) for (i = y0 + 2; i < y1 - 1; i += 2) {                         /* hatched bands */
            s32 hx = BX(330 + k * 210) + (y1 - i) * 3 / 4;
            sc_rect(hx, i, BX(430) - BX(330), 1, se565(0x30333B));
        }
        for (side = 0; side < 2; side++) {                                                       /* ring circles */
            s32 cx = BX(side ? 1010 : 332), cy = BY(386);
            sc_ellipse(cx, cy, rr + 1, rr + 1, se565(0x282B33), 0);
            for (k = rr; k > 1; k -= 3) se_ring(cx, cy, k, 0x40444D);
        }
        se_ring(BX(670), BY(386), 6, 0x9CA3AF); se_ring(BX(670), BY(386), 4, 0x9CA3AF);          /* the logo */
        sc_ellipse(BX(670), BY(386), 1, 1, se565(0x9CA3AF), 0);
    }
    /* J-shaped underglow slots near each end (flipped: the keyboard's left strip is on the right here) */
    for (side = 0; side < 2; side++) {
        s32 sx = BX(side ? 148 : 1196), out = side ? -1 : 1, y0 = BY(292), y1 = BY(518), seg = (y1 - y0) / 5;
        for (k = 0; k < 5; k++) {
            u32 c = se_bar((side ? 5 : 10) + (u32)k, tick);
            se_add(sx - 2, y0 + k * seg - 1, 5, seg + 2, c, 60);
            sc_rect(sx, y0 + k * seg, 1, seg, se565(c));
        }
        se_add(sx + out * 1 - 1, y1, 4, 3, se_bar(side ? 9 : 14, tick), 120);
        sc_rect(sx + out, y1, 1, 1, se565(se_bar(side ? 9 : 14, tick)));
        sc_rect(sx + out * 2, y1 + 1, 1, 1, se565(se_bar(side ? 9 : 14, tick)));
    }
#undef BX
#undef BY
}

static void se_paint(void)
{
    if (NW->clk_prev) return;                             /* the clock-style preview has the top of the screen */
    if (NW->se_back) se_back(UPTIME_MS); else se_front(UPTIME_MS);
}

/* ---- on-device Settings: the knob turns / presses and Calc run this menu; no PC needed ----
 * Choices live in the screen's own flash, sector 0x7E000: patch code ends below it (patch.ld), Chilkey's own
 * settings are in 0x7F000. Written only through Chilkey's wrappers (they check alignment, turn interrupts off and
 * refresh the flash controller afterwards, as the stock firmware does for its own settings). */
#define DS_ADDR   0x7E000u
#define DS_MAGIC  0x31534455u                                           /* "UDS1" */
#define DC_MAGIC  0x314C4344u                                           /* "DCL1": the dice lists, at DS_ADDR + DC_OFF */
#define DC_OFF    0x100u
#define DC_WORDS  ((4 + 4 + 2 * 8 * 16) / 4)                             /* magic, counts, the two lists: 264 bytes */
#define stock_flash_erase  FN(0x9744, u32, (u32))                       /* 4 KB-aligned address -> 0 ok, 2 refused */
#define stock_flash_write  FN(0x97D0, u32, (u32, const void *, u32))    /* 16-aligned address, length a multiple of 4 */
#define stock_flash_unlock FN(0x97AC, void, (void))                     /* 0x55FA64B4 -> 0x4004A018 (stock does this first) */
#define stock_flash_lock   FN(0x978C, void, (void))                     /* 0 -> 0x4004A018 (and this afterwards) */
typedef struct { u32 magic; u8 accent, style, layout, side, os, south, pad[2]; u32 sum; } ds_rec_t;
_Static_assert(sizeof(ds_rec_t) == 16, "one 16-byte record");
enum { DS_ACCENT, DS_ACCPICK, DS_STYLE, DS_LAYOUT, DS_SIDE, DS_OS, DS_MOTION, DS_EFFECT, DS_BRIGHT, DS_HUE, DS_SAT, DS_SPEED,
       DS_BEFFECT, DS_BBRIGHT, DS_BHUE, DS_BSAT, DS_BSPEED,
       DS_CONN, DS_COMPUTER, DS_WINLOCK, DS_NKRO, DS_SLEEP, DS_KNOB,
       DS_KEYLIGHT, DS_KEYDISP, DS_BATTHI, DS_DYNLIGHT, DS_CHGLED, DS_CALCMODE, DS_LAMPTEST, DS_SLEEPNOW, DS_ROWS };
_Static_assert(DS_BEFFECT == 12 && DS_BSPEED == 16, "se_key dims the keys on the light-bar rows by number");
/* the rows that are one press = one keyboard action (no value to pick) */
#define DS_TAP_ROW(r) ((r) == DS_WINLOCK || (r) == DS_NKRO || (r) == DS_KNOB || (r) >= DS_KEYLIGHT)
static const char *const DS_LABEL[DS_ROWS] = {"Accent colour", "Match colour", "Clock style", "Clock layout", "Clock side", "OS icon", "Clock motion",
    "Key light effect", "Key brightness", "Key colour", "Key saturation", "Key speed",
    "Bar light effect", "Bar brightness", "Bar colour", "Bar saturation", "Bar speed",
    "Connection", "Computer", "Win key lock", "NKRO", "Sleep after", "Knob & Calc",
    "Key lights on/off", "Typed keys on screen", "Full light on battery", "Dynamic lighting", "Charging light",
    "Calculator", "Light test", "Deep sleep now"};
/* keyboard rows = Chilkey's own key combinations, pressed by the keyboard itself (screen-keys patch): Fn is r5c10 */
static const char *const KB_CONN_NAME[5] = {"USB", "Bluetooth 1", "Bluetooth 2", "Bluetooth 3", "2.4G"};
static const u8 KB_CONN_KEY[5][2] = {{5, 3}, {4, 1}, {4, 2}, {4, 3}, {4, 4}};        /* Fn + Space / Z / X / C / V */
static const u8 KB_SLEEP_STEP[9] = {1, 2, 5, 10, 15, 20, 30, 45, 60};
static const char *const DS_EFFECT_NAME[51] = {"Off", "Solid colour", "Alphas & mods", "Gradient up/down", "Gradient left/right",
    "Breathing", "Band saturation", "Band brightness", "Pinwheel saturation", "Pinwheel brightness", "Spiral saturation",
    "Spiral brightness", "Cycle all", "Cycle left/right", "Cycle up/down", "Rainbow chevron", "Cycle out/in", "Cycle out/in dual",
    "Cycle pinwheel", "Cycle spiral", "Dual beacon", "Rainbow beacon", "Rainbow pinwheels", "Flower blooming", "Raindrops",
    "Jellybean raindrops", "Hue breathing", "Hue pendulum", "Hue wave", "Pixel rain", "Pixel flow", "Pixel fractal",
    "Typing heatmap", "Digital rain", "Reactive simple", "Reactive", "Reactive wide", "Reactive multi wide", "Reactive cross",
    "Reactive multi cross", "Reactive nexus", "Reactive multi nexus", "Splash", "Multi splash", "Solid splash",
    "Solid multi splash", "Starlight", "Starlight dual sat", "Starlight dual hue", "Riverflow", "Fixed blue"};
static const char *const DS_BAR_NAME[14] = {"Off", "Solid colour", "Breathing", "Rainbow mood", "Rainbow swirl", "Snake", "Knight",
    "Christmas", "Gradient", "RGB test", "Alternating", "Twinkle", "Fixed blue", ""};
static const u8 DS_BAR_FIRST[13] = {0, 1, 2, 6, 9, 15, 21, 24, 25, 35, 36, 37, 43};   /* family starts; 44 = end */
#define kb_uart_write FN(0x12F60, u32, (u32, const void *, u32, u32))   /* (device 1 = keyboard link, buf, len, timeout ms) */
#define stock_cksum   FN(0x40E10, u32, (const void *, u32))             /* ~sum of bytes, as every frame uses */
enum { KL_BRIGHT, KL_EFFECT, KL_SPEED, KL_HUE, KL_SAT };

/* queue a VIA request (a "set" for the same value replaces the one still waiting: fast turns send only the last) */
static void br_ask(const u8 *pkt, u32 n)
{
    u32 i, k = NW->br_qn;
    if (n > 8) n = 8;
    if (k && NW->br_q[k - 1][0] == 0x07 && pkt[0] == 0x07 && NW->br_q[k - 1][1] == pkt[1] && NW->br_q[k - 1][2] == pkt[2]) k--;   /* same light, same setting: the newest wins */
    else if (k >= 16) return;
    for (i = 0; i < 8; i++) NW->br_q[k][i] = i < n ? pkt[i] : 0;
    NW->br_qn = (u8)(k + 1);
}
static void br_send_head(void)
{
    u32 i;
    u8 *f = NW->br_tx;
    f[0] = 0xA5; f[1] = 0x3C; f[2] = 0; f[3] = 32;
    for (i = 0; i < 32; i++) f[4 + i] = i < 8 ? NW->br_q[0][i] : 0;
    f[36] = (u8)stock_cksum(f + 1, 35);
    kb_uart_write(1, f, 37, 50);
    NW->br_at = UPTIME_MS;
}
static void br_pop(void)
{
    u32 i, j;
    for (i = 1; i < NW->br_qn; i++) for (j = 0; j < 8; j++) NW->br_q[i - 1][j] = NW->br_q[i][j];
    if (NW->br_qn) NW->br_qn--;
    NW->br_busy = 0;
}
static void kl_mirror(void)                       /* the Settings picture lights the keys like the real keyboard */
{
    volatile u8 *n = NW->tx_num[4];
    n[2] = NW->kl[KL_EFFECT]; n[3] = NW->kl[KL_HUE] >> 1; n[4] = NW->kl[KL_SAT] >> 1; n[5] = NW->kl[KL_BRIGHT] >> 1;
    n[6] = NW->kl[KL_SPEED] >> 1; n[7] = 1;
    NW->se_drawn = 0;
}
/* every GUI tick while Settings is up: send / match / retry */
static void kb_code_clear(void);
static void br_tick(void)
{
    u32 now = UPTIME_MS;
    if (NW->kb_clr_at && (u32)(now - NW->kb_clr_at) > 1000u) kb_code_clear();
    if (NW->br_busy) {
        if (NW->br_rx_seq != NW->br_seen) {
            const u8 *r = NW->br_rx, *q = NW->br_q[0];
            NW->br_seen = NW->br_rx_seq;
            if (r[0] == q[0] && (q[0] != 0x08 || (r[1] == q[1] && r[2] == q[2]))) {   /* the answer to what we asked */
                NW->br_ok = 1;
                if (q[0] == 0x08 && q[1] == 3 && q[2] >= 1 && q[2] <= 4) {
                    if (q[2] == 1) NW->kl[KL_BRIGHT] = r[3];
                    if (q[2] == 2) NW->kl[KL_EFFECT] = r[3] < 51 ? r[3] : 0;
                    if (q[2] == 3) NW->kl[KL_SPEED] = r[3];
                    if (q[2] == 4) { NW->kl[KL_HUE] = r[3]; NW->kl[KL_SAT] = r[4]; NW->kl_known = 1; }
                    kl_mirror();
                }
                if (q[0] == 0x08 && q[1] == 0 && q[2] == 4 && q[3] == 11 && r[3] == 11) { NW->kb_sleep = r[4]; NW->se_drawn = 0; }
                if (q[0] == 0x08 && q[1] == 2 && q[2] >= 1 && q[2] <= 4) {
                    if (q[2] == 1) NW->kb_bar[KL_BRIGHT] = r[3];
                    if (q[2] == 2) NW->kb_bar[KL_EFFECT] = r[3] <= 43 ? r[3] : 0;
                    if (q[2] == 3) NW->kb_bar[KL_SPEED] = r[3];
                    if (q[2] == 4) { NW->kb_bar[KL_HUE] = r[3]; NW->kb_bar[KL_SAT] = r[4]; NW->kb_bar_known = 1; }
                    NW->se_drawn = 0;
                }
                if ((q[0] == 0x04 || q[0] == 0x05) && q[1] == 5 && q[2] == 7 && q[3] == 0 && r[1] == 5 && r[2] == 7) { NW->kb_knob = (r[4] | r[5]) ? 2 : 1; NW->se_drawn = 0; }
                br_pop();
            }
        } else if ((u32)(now - NW->br_at) > 1200u) {
            if (++NW->br_try < 3) br_send_head();
            else { NW->br_qn = 0; NW->br_busy = 0; if (!NW->br_ok) NW->br_ok = 2; NW->se_drawn = 0; }   /* no bridge on this keyboard */
        }
    } else if (NW->br_qn) {
        NW->br_busy = 1; NW->br_try = 0;
        br_send_head();
    } else if (NW->br_ok == 1 && (u32)(now - NW->br_poll_at) > 1500u
               && !(NW->ds_edit && NW->ds_row >= DS_EFFECT && NW->ds_row <= DS_BSPEED)) {
        /* nothing pending: read the lighting again, so a change made with the keyboard's own keys (Fn + ...) shows
           in the picture within a second or two. Not while a lighting row is being edited here (it would fight). */
        static const u8 rd[8][3] = {{0x08, 3, 2}, {0x08, 3, 1}, {0x08, 3, 3}, {0x08, 3, 4}, {0x08, 2, 2}, {0x08, 2, 1}, {0x08, 2, 3}, {0x08, 2, 4}};
        u32 i;
        NW->br_poll_at = now;
        for (i = 0; i < 8; i++) br_ask(rd[i], 3);
    }
}
static void br_enter(void)                        /* Settings opened: read the keyboard's lighting */
{
    static const u8 rd[4][3] = {{0x08, 3, 2}, {0x08, 3, 1}, {0x08, 3, 3}, {0x08, 3, 4}};
    static const u8 sl[4] = {0x08, 0, 4, 11};
    u32 i;
    if (NW->br_ok == 2) NW->br_ok = 0;            /* try again: the keyboard may have been updated since */
    static const u8 km[4] = {0x04, 5, 7, 0};      /* the knob/Calc mode slot (keymap layer 5, row 7, col 0) */
    static const u8 bar[4][3] = {{0x08, 2, 2}, {0x08, 2, 1}, {0x08, 2, 3}, {0x08, 2, 4}};   /* light bar (channel 2) */
    for (i = 0; i < 4; i++) br_ask(rd[i], 3);
    for (i = 0; i < 4; i++) br_ask(bar[i], 3);
    if (NW->kb_clr_at) kb_code_clear();           /* left Settings before the borrowed slot was emptied */
    br_ask(sl, 4);
    br_ask(km, 4);
    NW->kb_done = 0;
}
static void kl_change(u32 row, s32 d)
{
    u32 bar = row >= DS_BEFFECT;
    u8 *L = bar ? NW->kb_bar : NW->kl, p[5] = {0x07, (u8)(bar ? 2 : 3), 0, 0, 0};
    s32 v;
    if (NW->br_ok != 1) return;
    if (bar) row -= DS_BEFFECT - DS_EFFECT;               /* the same five settings */
    switch (row) {
    case DS_EFFECT:
        v = bar ? ((s32)L[KL_EFFECT] + 44 + d) % 44 : ((s32)L[KL_EFFECT] + 51 + d) % 51;   /* every one, like Fn + ] */
        L[KL_EFFECT] = (u8)v; p[2] = 2; p[3] = (u8)v; break;
    case DS_BRIGHT: v = (s32)L[KL_BRIGHT] + d * 13; L[KL_BRIGHT] = (u8)(v < 0 ? 0 : v > 255 ? 255 : v); p[2] = 1; p[3] = L[KL_BRIGHT]; break;
    case DS_SPEED:  v = (s32)L[KL_SPEED] + d * 13;  L[KL_SPEED] = (u8)(v < 0 ? 0 : v > 255 ? 255 : v);  p[2] = 3; p[3] = L[KL_SPEED]; break;
    case DS_HUE:    L[KL_HUE] = (u8)(L[KL_HUE] + d * 8); p[2] = 4; p[3] = L[KL_HUE]; p[4] = L[KL_SAT]; break;
    default:        v = (s32)L[KL_SAT] + d * 13;    L[KL_SAT] = (u8)(v < 0 ? 0 : v > 255 ? 255 : v);    p[2] = 4; p[3] = L[KL_HUE]; p[4] = L[KL_SAT]; break;
    }
    br_ask(p, 5);
    if (bar) NW->se_drawn = 0; else kl_mirror();
}
/* hold Fn + a key for tenths x 100 ms (the keyboard presses Fn first, like a hand) */
static void kb_fn(u32 r, u32 c, u32 tenths)
{
    u8 p[7] = {0xF1, 2, 5, 10, (u8)r, (u8)c, (u8)tenths};
    br_ask(p, 7);
}
/* a Fn + Right Shift function, by its own keycode: put it on the unused matrix slot row 7 col 1 (layer 0, not a real
   key), press that slot, then empty it again (pressing Fn + RShift + key virtually would race the key ahead of
   RShift: the keyboard reads the matrix row by row) */
static void kb_code(u16 kc)
{
    u8 set[6] = {0x05, 0, 7, 1, (u8)(kc >> 8), (u8)kc}, tap[5] = {0xF1, 1, 7, 1, 3}, clr[6] = {0x05, 0, 7, 1, 0, 0};
    (void)clr;
    br_ask(set, 6); br_ask(tap, 5);
    NW->kb_clr_at = UPTIME_MS | 1;                 /* emptied by br_tick once the keyboard has surely seen the press */
}
static void kb_code_clear(void)
{
    static const u8 clr[6] = {0x05, 0, 7, 1, 0, 0};
    br_ask(clr, 6); NW->kb_clr_at = 0;
}
static void kb_sleep_set(void)
{
    u8 w[5] = {0x07, 0, 4, 11, NW->kb_sleep}, sv[2] = {0x09, 0};
    br_ask(w, 5); br_ask(sv, 2);
}
static void kb_action(u32 row)                     /* press on a keyboard row */
{
    u32 o = NW->ds_opt;
    switch (row) {
    case DS_CONN:     if (o < 5) kb_fn(KB_CONN_KEY[o][0], KB_CONN_KEY[o][1], 3); break;
    case DS_COMPUTER: kb_fn(2, o ? 2 : 1, 35); break;                                             /* Fn + Q / W held */
    case DS_WINLOCK:  kb_fn(5, 1, 3); break;                                                      /* Fn + Win */
    case DS_NKRO:     kb_fn(4, 6, 3); break;                                                      /* Fn + N */
    case DS_KEYLIGHT: kb_fn(6, 11, 3); break;                                                     /* Fn + \ */
    case DS_KEYDISP:  kb_code(0x7E18); break;                                                     /* Fn + RShift + Del */
    case DS_BATTHI:   kb_code(0x7E15); break;                                                     /* Fn + RShift + H */
    case DS_DYNLIGHT: kb_code(0x7E23); break;                                                     /* Fn + RShift + L */
    case DS_CHGLED:   kb_fn(4, 7, 3); break;                                                      /* Fn + M */
    case DS_CALCMODE: kb_fn(7, 12, 3); break;                                                     /* Fn + Calc */
    case DS_LAMPTEST: kb_fn(4, 10, 35); break;                                                    /* Fn + / held */
    case DS_SLEEPNOW: kb_fn(3, 0, 35); break;                                                     /* Fn + Caps held */
    case DS_KNOB: {                                /* computer mode: the knob then stops reaching this screen (Calc + knob brings it back) */
        u8 w[6] = {0x05, 5, 7, 0, 0, (u8)(NW->kb_knob == 2 ? 0 : 1)};
        br_ask(w, 6);
        break; }
    }
    NW->kb_done = (u8)row;
}
static void kb_link(u32 v)                         /* the PC's pair / connect request (command 34) */
{
    NW->ds_opt = (u8)(v & 15);
    if (v & 0x10) kb_action(DS_CONN);
    else if ((v & 15) < 4) kb_fn(KB_CONN_KEY[(v & 15) + 1][0], KB_CONN_KEY[(v & 15) + 1][1], 35);   /* pair: held 3.5 s */
}
static const char *kb_value(u32 row, u32 editing)
{
    u32 o = NW->ds_opt, i;
    char *b = NW->ds_pct;
    if (NW->br_ok == 2) return "Update keyboard";
    switch (row) {
    case DS_CONN:     return editing ? KB_CONN_NAME[o % 5] : NW->kb_done == DS_CONN ? KB_CONN_NAME[o % 5] : "Choose";
    case DS_COMPUTER: return editing || NW->kb_done == DS_COMPUTER ? (o ? "Mac" : "Windows") : "Choose";
    case DS_WINLOCK:
    case DS_NKRO:     return NW->kb_done == row ? "Switched" : "Press to switch";
    case DS_KNOB:     return NW->kb_knob == 2 ? "Computer" : NW->kb_knob == 1 ? "Screen" : "Update keyboard";
    case DS_LAMPTEST: case DS_SLEEPNOW: return NW->kb_done == row ? "Started" : "Press to start";
    case DS_CALCMODE: return "Press to open";                                    /* Chilkey's calculator, on this screen */
    case DS_KEYLIGHT: case DS_KEYDISP: case DS_BATTHI: case DS_DYNLIGHT: case DS_CHGLED:
                      return NW->kb_done == row ? "Switched" : "Press to switch";
    default:
        if (!NW->kb_sleep) return "...";
        i = NW->kb_sleep; if (i >= 10) *b++ = (char)('0' + i / 10); *b++ = (char)('0' + i % 10); *b++ = ' '; *b++ = 'm'; *b = 0;
        return NW->ds_pct;
    }
}
static const char *kl_value(u32 row, char *buf)
{
    static const u8 hue_at[13] = {10, 25, 45, 70, 100, 125, 140, 175, 195, 215, 235, 250, 255};
    static const char *const hue_name[13] = {"Red", "Orange", "Yellow", "Lime", "Green", "Teal", "Cyan", "Blue", "Indigo", "Purple", "Magenta", "Pink", "Red"};
    u32 v, i;
    if (NW->br_ok == 2) return "Update keyboard";
    if (!NW->kl_known) return "...";
    if (row >= DS_BEFFECT) {                              /* the light bar */
        if (!NW->kb_bar_known) return "...";
        if (row == DS_BEFFECT) {
            u32 e = NW->kb_bar[KL_EFFECT], f = 0, k; char *q = NW->ds_name; const char *nm;
            while (f < 12 && DS_BAR_FIRST[f + 1] <= e) f++;
            nm = DS_BAR_NAME[f]; while (*nm) *q++ = *nm++;
            k = e - DS_BAR_FIRST[f];
            if (f >= 2 && f <= 8 && f != 7) { *q++ = ' '; if (k + 1 >= 10) *q++ = '1'; *q++ = (char)('0' + (k + 1) % 10); }
            if (f == 11) { *q++ = ' '; *q++ = (char)('1' + k); }
            *q = 0; return NW->ds_name;
        }
        if (row == DS_BHUE) { for (i = 0; i < 12 && NW->kb_bar[KL_HUE] >= hue_at[i]; i++) ; return hue_name[i]; }
        v = NW->kb_bar[row == DS_BBRIGHT ? KL_BRIGHT : row == DS_BSAT ? KL_SAT : KL_SPEED];
        v = (v * 100 + 127) / 255;
        { char *q = buf; if (v >= 100) *q++ = '1'; if (v >= 10) *q++ = (char)('0' + (v / 10) % 10); *q++ = (char)('0' + v % 10); *q++ = '%'; *q = 0; }
        return buf;
    }
    if (row == DS_EFFECT) return DS_EFFECT_NAME[NW->kl[KL_EFFECT] < 51 ? NW->kl[KL_EFFECT] : 0];
    if (row == DS_HUE) { for (i = 0; i < 12 && NW->kl[KL_HUE] >= hue_at[i]; i++) ; return hue_name[i]; }
    v = NW->kl[row == DS_BRIGHT ? KL_BRIGHT : row == DS_SAT ? KL_SAT : KL_SPEED];
    v = (v * 100 + 127) / 255;
    { char *q = buf; if (v >= 100) *q++ = '1'; if (v >= 10) *q++ = (char)('0' + (v / 10) % 10); *q++ = (char)('0' + v % 10); *q++ = '%'; *q = 0; }
    return buf;
}
static const char *const DS_ACC_NAME[9] = {"Purple", "Green", "Blue", "Pink", "Orange", "Teal", "Red", "Gold", "Match clock"};
/* "Match clock": each face's colours, its main one first; "Match colour" steps through them (0 = the accent chosen before:
   the faces that draw in the accent, or are black and white; a 0 after the first ends the list). Taken from the faces as redrawn Dec 13 2026. */
static const u32 CLK_PAL[31][4] = {
    {0, 0x60A5FA, 0x34D399, 0xF472B6},            {0xFF8A3D, 0xFFB560, 0xC2410C, 0},          {0, 0x94A3B8, 0xF59E0B, 0x38BDF8},
    {0x61CED8, 0x5AEBFF, 0x2DD4BF, 0},            {0x5ACBFF, 0xFF5C5C, 0xFFAA3C, 0xA078FF},  {0xF5C542, 0xFF8FBA, 0x7EE8BE, 0xB4A0FF},
    {0, 0, 0, 0},                                 {0xFFD666, 0xFF8FBA, 0x7EE8BE, 0x8FC9FF},  {0xFFB23F, 0x3FD5FF, 0, 0},
    {0x9BE15D, 0xD8FF8A, 0xFF5C8A, 0x5CE1FF},     {0, 0, 0, 0},                              {0xD71921, 0, 0, 0},
    {0xFF3D9A, 0xFFC93D, 0x22C7A9, 0x9B5CFF},     {0xFBA43C, 0xF26B32, 0xD6343C, 0xFFD25A},  {0xFF2BD6, 0x2DE2E6, 0xC040FF, 0},
    {0xFF2E93, 0x29E0FF, 0xFFE12B, 0x9B5CFF},     {0xE6197F, 0xFF7A00, 0xFFD400, 0x2BB673},  {0xFF3D7F, 0x2EC4B6, 0xFFB627, 0x7B5CFF},
    {0, 0xE5E5E5, 0, 0},                          {0, 0x22C55E, 0x3B82F6, 0xF43F5E},         {0xFF6A2A, 0xFFD23F, 0xE8361A, 0},
    {0xE8743B, 0xFFC23C, 0x7BC86C, 0x9AD8F7},     {0x6A9BFF, 0xFFD23F, 0xE0913A, 0x3E8ED0},  {0xA78BFA, 0xFFD970, 0xE9D8FF, 0},
    {0xE7BC51, 0xE8A08C, 0xC7A6F2, 0xC9D0D8},     {0xFF4FA3, 0x2F8BFF, 0xFF8A1F, 0xA64DFF},  {0xE7A429, 0xC0172E, 0x1F4FC4, 0x14915A},
    {0xF870AF, 0xB9A2FF, 0x6FE3FF, 0},            {0xF29BB0, 0xE5484D, 0xF5C542, 0},         {0xD89A3D, 0x3CFF6B, 0x7FFFE0, 0},
    {0xEA4A55, 0x3E8EDB, 0xFFE27A, 0}};
static u32 acc_count(u32 st) { u32 n = 1; while (n < 4 && CLK_PAL[st][n]) n++; return n; }   /* how many colours the face offers */
static void acc_follow_tick(void)
{
    u32 st = NW->clk_style <= 30 ? NW->clk_style : 0, c;
    if (!NW->acc_follow || NW->acc_for == st + 1) return;
    if (NW->acc_for && NW->acc_for != 0xFF) NW->acc_pick = 0;        /* another face: start from its main colour (0xFF = a fresh pick) */
    NW->acc_for = (u8)(st + 1);
    if (NW->acc_pick >= acc_count(st)) NW->acc_pick = 0;
    c = CLK_PAL[st][NW->acc_pick] ? CLK_PAL[st][NW->acc_pick] : NW->acc_base ? NW->acc_base : 0xFB923C;
    if (c != NW->accent) { NW->accent = c; NW->tx_shown[1]--; NW->tx_shown[4]--; NW->se_drawn = 0; }
}
static const char *const DS_STYLE_NAME[31] = {"Classic", "Nixie", "Flip", "Retro LCD", "Pixel", "Candy", "Neon", "Doodle", "Binary", "UFO",
    "Roman", "Dot matrix", "60s Groovy", "70s Sunset", "80s Synthwave", "90s Arcade", "Psychedelic melt", "Kaleidoscope", "Op-art",
    "3D blocks", "Lava lamp", "Seasons", "Space", "Angel numbers", "Balloons", "Neon sign", "Stained glass", "Kawaii gamer", "Cat clock",
    "Circuit board", "Sky writer"};
static const char *const DS_LAYOUT_NAME[3] = {"Classic", "Big", "Banner"};
static const char *const DS_SIDE_NAME[2] = {"Left", "Right"};
static const char *const DS_OS_NAME[3] = {"Windows", "Linux", "Apple"};

static u32 ds_accent_idx(void) { u32 i; if (NW->acc_follow) return 8; for (i = 0; i < 8; i++) if (DS_ACCENTS[i] == NW->accent) return i; return 0xFF; }
static u32 ds_base_idx(void) { u32 i; for (i = 0; i < 8; i++) if (DS_ACCENTS[i] == NW->acc_base) return i; return 4; }
static u32 ds_sum(const ds_rec_t *r) { const u8 *b = (const u8 *)r; u32 i, h = 0x811C9DC5u; for (i = 0; i < 12; i++) h = (h ^ b[i]) * 16777619u; return h; }
static void ds_now(ds_rec_t *r)
{
    nw_zero(r, sizeof(*r));
    r->magic = DS_MAGIC; r->accent = (u8)ds_accent_idx(); r->style = NW->clk_style; r->layout = NW->clk_layout;
    r->side = NW->clk_side; r->os = NW->clk_os; r->south = (u8)(NW->clk_south | (NW->clk_still & 1) << 1);
    r->pad[0] = (u8)ds_base_idx();                                    /* "Match clock": the accent to fall back on */
    r->pad[1] = NW->acc_pick;                                         /* and which of the face's colours */
    r->sum = ds_sum(r);
}
static void ds_load(void)
{
    const ds_rec_t *r = (const ds_rec_t *)DS_ADDR;
    if (r->magic != DS_MAGIC || r->sum != ds_sum(r)) return;          /* never saved (erased flash) or damaged: defaults */
    if (r->accent < 8) NW->accent = DS_ACCENTS[r->accent];
    if (r->accent == 8) { NW->acc_follow = 1; NW->acc_base = DS_ACCENTS[r->pad[0] < 8 ? r->pad[0] : 4]; NW->acc_for = 0; NW->acc_pick = r->pad[1] & 3; }
    if (r->style <= 30 && ((NW_CLK_MASK >> r->style) & 1)) NW->clk_style = r->style;
    NW->clk_layout = r->layout < 3 ? r->layout : 0; NW->clk_side = r->side & 1; NW->clk_os = r->os < 3 ? r->os : 0; NW->clk_south = r->south & 1; clk_still_set((r->south >> 1) & 1);
#if NW_DICE
    {   /* the dice lists typed on the keyboard */
        const volatile u32 *df = (const volatile u32 *)(DS_ADDR + DC_OFF); u32 *dv = (u32 *)&NW->dc_magic, j;
        if (df[0] != DC_MAGIC) return;
        for (j = 0; j < DC_WORDS; j++) dv[j] = df[j];
        NW->dc_len = 0; NW->dc_q = 0;
        if (NW->dc_n[0] > 8) NW->dc_n[0] = 0;
        if (NW->dc_n[1] > 8) NW->dc_n[1] = 0;
        for (j = 0; j < 16; j++) ((char *)NW->dc_list)[j * 16 + 15] = 0;   /* (each name ends) */
    }
#endif
}
/* Save if different from what's in flash: erase the sector, write the 16 bytes. */
static void ds_save(void)
{
    ds_rec_t now;
    const ds_rec_t *r = (const ds_rec_t *)DS_ADDR;
    u32 i;
    ds_now(&now);
    for (i = 0; i < 4 && ((const u32 *)&now)[i] == ((const volatile u32 *)r)[i]; i++) ;
#if NW_DICE
    {   /* the dice lists typed on the keyboard live in the same sector, after the record */
        const u32 *dv = (const u32 *)&NW->dc_magic; const volatile u32 *df = (const volatile u32 *)(DS_ADDR + DC_OFF);
        u32 j;
        NW->dc_magic = DC_MAGIC;
        for (j = 1; j < DC_WORDS && (dv[j] & (j == 1 ? 0xFFFFu : ~0u)) == (df[j] & (j == 1 ? 0xFFFFu : ~0u)); j++) ;
        if (i == 4 && j == DC_WORDS && df[0] == DC_MAGIC) return;   /* already saved: no flash wear */
        stock_flash_unlock();
        i = stock_flash_erase(DS_ADDR) != 0 || stock_flash_write(DS_ADDR, &now, sizeof(now)) != 0 || stock_flash_write(DS_ADDR + DC_OFF, dv, DC_WORDS * 4) != 0;
        stock_flash_lock();
        if (i) DIAG[16]++; else DIAG[17]++;
        return;
    }
#endif
    if (i == 4) return;                                               /* already saved: no flash wear */
    /* exactly like Chilkey's own settings save (0x1A95E..0x1AA12): unlock, erase, write, lock. Without the unlock
       the real screen reset (Dec 12; the emulator now checks this) */
    stock_flash_unlock();
    i = stock_flash_erase(DS_ADDR) != 0 || stock_flash_write(DS_ADDR, &now, sizeof(now)) != 0;
    stock_flash_lock();
    if (i) DIAG[16]++; else DIAG[17]++;                               /* refused / done (query 0x80 + 64 / 68) */
}
static void ds_preview(void)                                          /* a clock row shows the face at the top */
{
    NW->clk_prev = NW->ds_row >= DS_ACCPICK && NW->ds_row <= DS_MOTION ? (u8)(NW->clk_style + 1) : 0;
}
static void ds_change(s32 d)
{
    switch (NW->ds_row) {
    case DS_ACCENT: {
        u32 i = ds_accent_idx();
        i = i == 0xFF ? 0 : (u32)((s32)i + 9 + d) % 9;
        if (i == 8) {                                  /* falls back on the accent you had saved, not the ones scrolled past */
            const ds_rec_t *r = (const ds_rec_t *)DS_ADDR;
            if (!NW->acc_follow) NW->acc_base = r->magic == DS_MAGIC && r->sum == ds_sum(r) && r->accent < 8 ? DS_ACCENTS[r->accent] : 0;
            NW->acc_follow = 1; NW->acc_for = 0; acc_follow_tick();
        }
        else { NW->acc_follow = 0; NW->accent = DS_ACCENTS[i]; }
        NW->tx_shown[1]--; NW->tx_shown[4]--;
        break; }
    case DS_STYLE: {
        u32 s = NW->clk_style, k;
        for (k = 0; k < 31; k++) { s = (u32)((s32)s + 31 + d) % 31; if ((NW_CLK_MASK >> s) & 1) break; }
        NW->clk_style = (u8)s;
        break; }
    case DS_LAYOUT: NW->clk_layout = (u8)((u32)((s32)NW->clk_layout + 3 + d) % 3); break;
    case DS_SIDE:   NW->clk_side ^= 1; break;
    case DS_OS:     NW->clk_os = (u8)((u32)((s32)NW->clk_os + 3 + d) % 3); break;
    case DS_MOTION: clk_still_set(NW->clk_still ^ 1u); break;
    case DS_EFFECT: case DS_BRIGHT: case DS_HUE: case DS_SAT: case DS_SPEED:
    case DS_BEFFECT: case DS_BBRIGHT: case DS_BHUE: case DS_BSAT: case DS_BSPEED: kl_change(NW->ds_row, d); break;
    case DS_CONN:     NW->ds_opt = (u8)((NW->ds_opt + 5 + d) % 5); break;
    case DS_COMPUTER: NW->ds_opt ^= 1; break;
    case DS_SLEEP: {
        u32 i = 0;
        while (i < 8 && KB_SLEEP_STEP[i] < NW->kb_sleep) i++;
        i = (u32)((s32)i + d); if ((s32)i < 0) i = 0; if (i > 8) i = 8;
        NW->kb_sleep = KB_SLEEP_STEP[i];
        break; }
    }
}
/* one knob / Calc code from the keyboard (queued by the 0x3A stub) */
static void ds_key(u32 code)
{
    u32 lo = code & 0xFF;
    s32 d = lo == 0xE9 ? 1 : lo == 0xEA ? -1 : 0;
    if (NW->kb_knob == 2 && !(code & 0x10000)) NW->kb_knob = 1;   /* the keyboard only passes knob codes on in screen mode: switched back by Calc + knob */
    if (d) {
        if (NW->ds_edit) ds_change(d);
        else { s32 r = (s32)NW->ds_row + d; NW->ds_row = (u8)(r < 0 ? 0 : r >= DS_ROWS ? DS_ROWS - 1 : r); }
    } else if (lo == 0xE2 || lo == 0x92) {                            /* press: change / save; Calc: done (keeps it) */
        u32 row = NW->ds_row, kbrow = row >= DS_CONN, ready = row < DS_EFFECT || NW->br_ok == 1;
        if (NW->ds_edit) {
            u8 save[2] = {0x09, (u8)(row >= DS_BEFFECT ? 2 : 3)};
            NW->ds_edit = 0; NW->ds_hint_at = UPTIME_MS | 1;
            if (row == DS_SLEEP) { if (ready && NW->kb_sleep) kb_sleep_set(); }
            else if (kbrow) { if (lo == 0xE2 && ready) kb_action(row); }    /* Calc cancels a keyboard action */
            else if (row >= DS_EFFECT) { if (ready) br_ask(save, 2); }
            else ds_save();
        } else if (lo == 0xE2 && ready) {
            if (row == DS_ACCPICK) {                  /* Match colour: the face's next colour, saved */
                if (NW->acc_follow) { u32 st = NW->clk_style <= 30 ? NW->clk_style : 0; NW->acc_pick = (u8)((NW->acc_pick + 1) % acc_count(st)); NW->acc_for = 0xFF; acc_follow_tick(); NW->tx_shown[1]--; NW->tx_shown[4]--; ds_save(); NW->ds_hint_at = UPTIME_MS | 1; }
            }
            else if (DS_TAP_ROW(row)) { if (row != DS_KNOB || NW->kb_knob) { kb_action(row); NW->ds_hint_at = UPTIME_MS | 1; } }
            else { if (kbrow && row != DS_SLEEP && NW->kb_done != row) NW->ds_opt = 0; NW->ds_edit = 1; }
        }
    }
    ds_preview();
    NW->se_drawn = 0;
}
static const char *ds_value(u32 i)
{
    u32 a;
    if (i >= DS_CONN) return kb_value(i, NW->ds_edit && NW->ds_row == i);
    if (i >= DS_EFFECT) return kl_value(i, NW->ds_pct);
    switch (i) {
    case DS_ACCENT: a = ds_accent_idx(); return a < 9 ? DS_ACC_NAME[a] : "Custom";
    case DS_ACCPICK: {
        char *pk = NW->acc_txt;
        u32 st = NW->clk_style <= 30 ? NW->clk_style : 0;
        if (!NW->acc_follow) return "Off";
        pk[0] = (char)('1' + NW->acc_pick); pk[1] = ' '; pk[2] = 'o'; pk[3] = 'f'; pk[4] = ' '; pk[5] = (char)('0' + acc_count(st)); pk[6] = 0;
        return pk; }
    case DS_STYLE:  return NW->clk_style <= 30 ? DS_STYLE_NAME[NW->clk_style] : "Classic";
    case DS_LAYOUT: return DS_LAYOUT_NAME[NW->clk_layout < 3 ? NW->clk_layout : 0];
    case DS_SIDE:   return DS_SIDE_NAME[NW->clk_side & 1];
    case DS_MOTION: return NW->clk_still ? "Still" : "Animated";
    default:        return DS_OS_NAME[NW->clk_os < 3 ? NW->clk_os : 0];
    }
}

/* write this page's scene (background, title, hint, the list) and show it */
static void se_compose(void)
{
    u8 *d = NW->sc_live;
    u32 at = 0, k, sel = NW->ds_row, edit = NW->ds_edit, top;
    u32 saved = NW->ds_hint_at && (u32)(UPTIME_MS - NW->ds_hint_at) < 1500u;
    u32 acc = C_ACCENT;
    {   u16 a = se565(0x121826), b = se565(0x07090E);
        u8 g[11] = {3, 0, 0, 0, 64, 1, 172, (u8)a, (u8)(a >> 8), (u8)b, (u8)(b >> 8)};
        if (se_put(d, at, g, 11)) at += 11;
    }
    {   u16 c = se565(acc); u8 o[7] = {4, 14, 0, 11, 4, (u8)c, (u8)(c >> 8)}; if (se_put(d, at, o, 7)) at += 7; }
    at = se_text(d, at, 24, 3, 120, 0, 0xFFFFFF, "SETTINGS");
    at = se_text(d, at, 130, 3, 182, 2, saved ? se_mix(acc, 0xFFFFFF, 102) : 0xB8C0CC,
                 saved ? (sel >= DS_CONN && sel != DS_SLEEP ? "SENT TO THE KEYBOARD" : "SAVED") : sel >= DS_EFFECT && NW->br_ok != 1 ? "KEYBOARD UPDATE NEEDED"
                 : edit ? (sel >= DS_CONN && sel != DS_SLEEP ? "TURN, PRESS TO DO IT" : "TURN, PRESS TO SAVE")
                 : sel == DS_ACCPICK ? (NW->acc_follow ? "PRESS FOR NEXT COLOUR" : "PICK MATCH CLOCK FIRST")
                 : DS_TAP_ROW(sel) ? (sel == DS_LAMPTEST || sel == DS_SLEEPNOW ? "PRESS TO START" : sel == DS_CALCMODE ? "PRESS TO OPEN" : "PRESS TO SWITCH") : "PRESS TO CHANGE");   /* ~22 characters fit */
    if (NW->clk_prev) {                                   /* the clock style preview: a dark stage */
        at = se_box(d, at, 6, 14, 308, 68, 8, 0x0B0F16);
        at = se_box(d, at, 6, 14, 308, 2, 1, se_mix(acc, 0x0B0F16, 100));
        if (NW->clk_prev == 1 && ((const char *)0x20003810)[2] == ':') { char t[6]; for (k = 0; k < 5; k++) t[k] = ((const char *)0x20003810)[k]; t[5] = 0;
            u8 h[11]; u16 c = se565(0xFFFFFF);
            h[0] = 8; h[1] = 6; h[2] = 0; h[3] = 34; h[4] = 52; h[5] = 1; h[6] = 2; h[7] = 1; h[8] = (u8)c; h[9] = (u8)(c >> 8); h[10] = 5;
            if (se_put(d, at, h, 11) && se_put(d, at + 11, (const u8 *)t, 5)) at += 16; }
    }
    top = sel >= 1 ? sel - 1 : 0; if (top > DS_ROWS - 4) top = DS_ROWS - 4;
    for (k = 0; k < 4; k++) {
        u32 i = top + k, on = i == sel, y = 84 + k * 21;
        const char *lab = DS_LABEL[i], *val = ds_value(i);
        char v[40];
        if (on) at = se_box(d, at, 6, y, 308, 20, 7, se_mix(acc, 0x161A24, edit ? 115 : 64));
        at = se_text(d, at, 16, y + 2, 170, 0, on ? 0xFFFFFF : 0xB8C0CC, lab);
        if (on && edit) { char *p = v; p = put_str(p, "<  "); { u32 j = 0; while (val[j] && j < 30) *p++ = val[j++]; *p = 0; } p = put_str(p, "  >"); val = v; }
        at = se_text(d, at, 150, y + 2, 156, 2, on && edit ? se_mix(acc, 0xFFFFFF, 102) : on ? 0xFFFFFF : 0x8A93A3, val);
    }
    NW->sc_live_len = at;
    NW->sc_app = 0x80 | VP_SETTINGS;
    NW->sc_last_commit = UPTIME_MS;
    NW->sc_seq++;
}

#define SE_FRAME_MS 100u                           /* light animation on the Settings picture: 10 frames a second (was 4) */
static void se_tick(void)
{
    u32 now = UPTIME_MS, e = NW->tx_num[4][7] == 1 ? NW->tx_num[4][2] : 13, be = NW->kb_bar_known ? NW->kb_bar[1] : 6;
    u32 anim = !(e <= 4 || e == 50) || !(be <= 1 || (be >= 25 && be <= 34) || be == 43);
    if (NW->ds_dirty_at && (u32)(now - NW->ds_dirty_at) >= 3000u) { NW->ds_dirty_at = 0; ds_save(); }   /* Studio's change, once quiet */
    if (NW->active != VP_SETTINGS || !NW->scr[VP_SETTINGS]) { NW->se_drawn = 0; NW->br_was_on = 0; return; }
    if (!NW->br_was_on) { NW->br_was_on = 1; br_enter(); }
    br_tick();
    if (!NW->se_flip_at) NW->se_flip_at = now;
    if (NW->ds_row >= DS_EFFECT && NW->ds_row <= DS_BSPEED) {   /* picking a lighting effect: the front (keys, the light bar under Del/End/PgDn, the underglow at the ends) */
        u32 want = 0;
        if (NW->se_back != want) { NW->se_back = (u8)want; NW->se_drawn = 0; }
        NW->se_flip_at = now;
    } else if (!NW->clk_prev && (u32)(now - NW->se_flip_at) >= (NW->se_back ? 4000u : 8000u)) { NW->se_flip_at = now; NW->se_back ^= 1; NW->se_drawn = 0; }
    if (anim && (u32)(now - NW->se_at) >= SE_FRAME_MS) { NW->se_tick++; NW->se_drawn = 0; }
    if (NW->tx_seq[4] != NW->se_seq || NW->clk_prev != NW->se_prev) NW->se_drawn = 0;
    if (NW->ds_hint_at && (u32)(now - NW->ds_hint_at) >= 1500u) { NW->ds_hint_at = 0; NW->se_drawn = 0; }
    if (NW->se_drawn) return;
    NW->se_at = now;
    NW->se_seq = NW->tx_seq[4];
    NW->se_prev = NW->clk_prev;
    NW->se_drawn = 1;
    { u32 t0 = UPTIME_MS; se_compose(); t0 = UPTIME_MS - t0; if (t0 > NW->dbg_t[2]) NW->dbg_t[2] = t0; }
}
#endif

/* The radar map (slot 9, ~27 KB) is only needed on the Radar page: away from it, give the memory back. Only a
   finished picture that hasn't had a piece for 2 s is freed (never one being sent), and it's marked not ready
   before it goes, so nothing draws from it. The PC sends the map again when the Radar page opens. */
static void radar_map_release(void)
{
    u8 *m = NW->slot_mem[9];
    if (!m || NW->active == VP_RADAR || !NW->pet_ok[9]) return;
    if (NW->map_at && (u32)(UPTIME_MS - NW->map_at) < 2000u) return;
    NW->pet_ok[9] = 0;
    NW->slot_mem[9] = 0;
    NW->slot_cap[9] = 0;
    NW->pet_dsc[9][2] = 0;
    lv_mem_free_fn(m);
}

/* ---- clock layouts -----------------------------------------------------------------------------
   The stock clock page's own objects (lv_ui offsets below) moved into one of 3 layouts, each with its column on the
   left or the right: 0 Classic (the stock one), 1 Big (time large on one side, a line, date + weekday under it, the
   icons in a column), 2 Banner (date, weekday and battery along the top, a line, the time in the middle, icons along
   the bottom). The pieces keep working as before (battery, caps lock, num lock, connection); our accent goes on the
   lines, the weekday and am/pm. The Windows-key icon can show a Linux or Apple logo instead (same lock state). */
#define UI_BASE   ((void *)0x20002000)
#define UI_CLOCK  0x0C
#define UI_CTIME  0x30
#define CLK_TEXT  ((const char *)0x20003810)
#define UI_CWIN   0x14
#define UI_CBT    0x18
#define UI_CDOTS  0x1C
#define UI_CCAPS  0x20
#define UI_CPOWER 0x24
#define UI_CWDAY  0x28
#define UI_CBAR   0x2C
#define UI_CDATE  0x34
#define UI_CCHRG  0x38
#define UI_CNUM   0x3C
#define UI_CBATT  0x40
#define UI_CPM    0x44
/* positions: caps win bt num bar dots power charge batt-text date weekday time pm canvas; line x y w; bullet x y */
static const s16 CLK_POS[6][14][2] = {
    {{20,14},{20,53},{20,93},{20,131},{58,13},{259,153},{257,14},{245,14},{261,19},{83,17},{143,134},{67,53},{263,52},{84,54}},     /* Classic, left */
    {{274,14},{274,53},{274,93},{274,131},{260,13},{203,153},{201,14},{189,14},{205,19},{27,17},{87,134},{11,53},{207,52},{28,54}},  /* Classic, right */
    {{27,40},{27,68},{27,96},{27,124},{72,13},{21,156},{19,12},{13,12},{23,17},{88,126},{208,126},{78,36},{284,82},{82,40}},       /* Big, left */
    {{267,40},{267,68},{267,96},{267,124},{246,13},{261,156},{259,12},{253,12},{263,17},{14,126},{134,126},{4,36},{210,82},{8,40}},  /* Big, right */
    {{10,140},{44,140},{78,140},{112,140},{-40,13},{272,152},{266,8},{254,8},{270,13},{10,8},{124,8},{51,46},{246,46},{52,50}},    /* Banner, icons left */
    {{284,140},{250,140},{216,140},{182,140},{-40,13},{10,152},{266,8},{254,8},{270,13},{10,8},{124,8},{51,46},{246,46},{52,50}},  /* Banner, icons right */
};
static const s16 CLK_LINE[6][5] = {   /* line x y w, bullet x y (w 0 = none) */
    {0, 0, 0, 0, 0}, {0, 0, 0, 0, 0}, {86, 116, 226, 198, 134}, {12, 116, 226, 124, 134}, {8, 34, 304, 0, 0}, {8, 34, 304, 0, 0}};
static const u8 CLK_OFF[13] = {UI_CCAPS, UI_CWIN, UI_CBT, UI_CNUM, UI_CBAR, UI_CDOTS, UI_CPOWER, UI_CCHRG, UI_CBATT, UI_CDATE, UI_CWDAY, UI_CTIME, UI_CPM};

/* The Windows-key icon as a Linux or Apple logo: the stock icon hides, ours shows its lock state ("F:/win.bin" is
   unlocked; any other picture the stock code puts there means locked). */
/* 0 Linux, 1 Linux locked, 2 Apple, 3 Apple locked: unpacked into graphics memory the first time it's shown */
static const u32 *os_pic(u32 k)
{
    static const u8 *const Z[4] = {Z_os_linux, Z_os_linux_l, Z_os_apple, Z_os_apple_l};
    u32 *d = NW->os_dsc[k];
    if (!d[2]) {
        u8 *buf = lv_mem_alloc(26 * 26 * 3);
        if (!buf) return 0;
        unrle(unrle(Z[k], buf, 26 * 26, 2), buf + 2, 26 * 26, 1);
        d[0] = 5u | (26u << 10) | (26u << 21); d[1] = 26 * 26 * 3; d[2] = (u32)buf;
    }
    return d;
}

static void clk_os_icon(lv_obj_t *scr, u32 idx)
{
    lv_obj_t *win = UI_OBJ(UI_BASE, UI_CWIN);
    const char *src;
    u32 locked, want;
    if (!win) return;
    if (NW->clk_os == 0 || NW->clk_os > 2) {              /* Windows: the stock icon itself */
        if (NW->clk_os_shown != 0) { lv_obj_set_size(win, 26, 26); if (NW->clk_osimg) lv_obj_set_size(NW->clk_osimg, 0, 0); NW->clk_os_shown = 0; }
        return;
    }
    src = *(const char **)((u8 *)win + 32);
    locked = !(src && src[0] == 'F' && src[3] == 'w' && src[4] == 'i' && src[5] == 'n' && src[6] == '.');
    want = NW->clk_os * 2 + locked;
    if (!NW->clk_osimg) NW->clk_osimg = lv_img_create(scr);
    if (want != NW->clk_os_shown) {
        const u32 *pic = os_pic((NW->clk_os - 1) * 2 + locked);
        if (!pic) return;                                 /* no graphics memory right now: try again next time */
        lv_img_set_src(NW->clk_osimg, pic);
        lv_set_style_prop(NW->clk_osimg, STYLE_IMG_RECOLOR, lv_color_hex(C_ACCENT), 0);    /* tinted like the stock icons */
        lv_set_style_prop(NW->clk_osimg, STYLE_IMG_RECOLOR_OPA, 205, 0);
        lv_obj_set_size(NW->clk_osimg, 26, 26);
        lv_obj_set_size(win, 0, 0);
        NW->clk_os_shown = (u8)want;
    }
    lv_obj_set_pos(NW->clk_osimg, CLK_POS[idx][1][0], CLK_POS[idx][1][1]);
}

static void clk_layout_tick(void)
{
    lv_obj_t *scr = UI_OBJ(UI_BASE, UI_CLOCK);
    u32 on = scr && lv_scr_act() == scr, L = NW->clk_layout < 3 ? NW->clk_layout : 0, idx = L * 2 + (NW->clk_side & 1), key, i;
    if (!on) { NW->clk_was_on = 0; return; }
    key = L << 16 | idx << 8 | (C_ACCENT & 0xFF) ^ (C_ACCENT >> 8 & 0xFF) ^ (C_ACCENT >> 16);
    if (!NW->clk_line) { NW->clk_line = new_rect(scr, 0, 0, 0, 0, C_ACCENT, 1); NW->clk_bullet = new_rect(scr, 0, 0, 0, 0, C_ACCENT, 2); }
    if (NW->clk_was_on && key == NW->clk_applied) { if (NW->clk_osimg || NW->clk_os) goto os; return; }
    NW->clk_was_on = 1;
    NW->clk_applied = key;
    for (i = 0; i < 13; i++) { lv_obj_t *o = UI_OBJ(UI_BASE, CLK_OFF[i]); if (o) lv_obj_set_pos(o, CLK_POS[idx][i][0], CLK_POS[idx][i][1]); }
    if (NW->clk_img) lv_obj_set_pos(NW->clk_img, CLK_POS[idx][13][0], CLK_POS[idx][13][1]);
    lv_obj_set_pos(NW->clk_line, CLK_LINE[idx][0], CLK_LINE[idx][1]);
    lv_obj_set_size(NW->clk_line, CLK_LINE[idx][2], CLK_LINE[idx][2] ? 2 : 0);
    lv_obj_set_pos(NW->clk_bullet, CLK_LINE[idx][3], CLK_LINE[idx][4]);
    lv_obj_set_size(NW->clk_bullet, CLK_LINE[idx][3] ? 4 : 0, CLK_LINE[idx][3] ? 4 : 0);
    style_bg_color(NW->clk_line, lv_color_hex(C_ACCENT), 0);
    style_bg_color(NW->clk_bullet, lv_color_hex(C_ACCENT), 0);
    if (UI_OBJ(UI_BASE, UI_CWDAY)) style_text_color(UI_OBJ(UI_BASE, UI_CWDAY), lv_color_hex(C_ACCENT), 0);   /* the accent */
    if (UI_OBJ(UI_BASE, UI_CDATE)) style_text_color(UI_OBJ(UI_BASE, UI_CDATE), lv_color_hex(C_ACCENT), 0);   /* the date: the full accent too */
    {   /* the icons (caps, Windows, connection, num lock, the bar, dots, battery) tinted with the accent; ~80 %, so the
           lit dot and a locked icon still stand apart from the rest */
        static const u8 ICONS[8] = {UI_CCAPS, UI_CWIN, UI_CBT, UI_CNUM, UI_CBAR, UI_CDOTS, UI_CPOWER, UI_CCHRG};
        for (i = 0; i < 8; i++) {
            lv_obj_t *o = UI_OBJ(UI_BASE, ICONS[i]);
            if (!o) continue;
            lv_set_style_prop(o, STYLE_IMG_RECOLOR, lv_color_hex(C_ACCENT), 0);
            lv_set_style_prop(o, STYLE_IMG_RECOLOR_OPA, 205, 0);
        }
    }
    if (UI_OBJ(UI_BASE, UI_CPM)) style_text_color(UI_OBJ(UI_BASE, UI_CPM), lv_color_hex(C_ACCENT), 0);
    NW->clk_os_shown = 0xFF;
os:
    clk_os_icon(scr, idx);
}

/* ---- clock styles ------------------------------------------------------------------------------
   On the stock clock page, a style replaces only the big time text (lv_ui+0x30 at 67,53): the text is faded to
   nothing and a 180x64 picture at (84,54) shows the time drawn in the style, from the same "08:36" the stock code
   writes at 0x20003810 every minute. Everything else on the page stays the stock one. The picture memory exists
   only while a style is showing on the clock page. */
#define CLK_W 216                                         /* the time (180) and am/pm beside it */
#define CLK_H 64
#if NW_CLK_MASK > 1
static const u32 sc_blank[3];
static u8 *clk_px(void) { return (u8 *)(NW->clk_blk + 4); }

/* one pixel over what's there (colour 0xRRGGBB, coverage a 0-255), on a canvas with its own alpha */
static void ck_dot(s32 x, s32 y, u32 c, u32 a)
{
    u8 *p;
    u32 da, oa, v, dr, dg, db;
    if (x < 0 || y < 0 || x >= CLK_W || y >= CLK_H || !a) return;
    p = clk_px() + ((u32)y * CLK_W + (u32)x) * 3;
    da = p[2];
    oa = a + da * (255 - a) / 255;
    v = p[0] | p[1] << 8;
    dr = (v >> 11) * 255 / 31; dg = ((v >> 5) & 63) * 255 / 63; db = (v & 31) * 255 / 31;
    {
        u32 k = da * (255 - a) / 255;
        u32 r = (((c >> 16) & 255) * a + dr * k) / oa, g = (((c >> 8) & 255) * a + dg * k) / oa, b = ((c & 255) * a + db * k) / oa;
        v = (r >> 3) << 11 | (g >> 2) << 5 | (b >> 3);
    }
    p[0] = (u8)v; p[1] = (u8)(v >> 8); p[2] = (u8)oa;
}

static u32 ck_isqrt(u32 v);
static void ck_poly_aa(const s32 *X, const s32 *Y, u32 n, u32 c, u32 a);
static void ck_tri_aa(s32 ax, s32 ay, s32 bx, s32 by, s32 cx, s32 cy, u32 c, u32 a);
static void ck_wu(s32 x0, s32 y0, s32 x1, s32 y1, u32 c, u32 a);
static void ck_circle_aa(s32 cx, s32 cy, s32 R, u32 c, u32 a);
static void ck_rdot(s32 cx, s32 cy, s32 r16, u32 c, u32 a);
static void ck_twinkle(s32 x, s32 y, s32 r, u32 b);
static void ck_rect(s32 x, s32 y, s32 w, s32 h, s32 r, u32 c, u32 a)   /* rounded, edges smoothed */
{
    s32 i, j;
    for (j = 0; j < h; j++) for (i = 0; i < w; i++) {
        s32 dx = i < r ? r - i : i >= w - r ? i - (w - r - 1) : 0, dy = j < r ? r - j : j >= h - r ? j - (h - r - 1) : 0;
        u32 k = a;
        if (dx && dy) {
            s32 d2 = dx * dx + dy * dy, r2 = r * r;
            if (d2 > r2 + r) continue;
            if (d2 > r2 - r) k = a * (u32)(r2 + r - d2) / (u32)(2 * r);
        }
        ck_dot(x + i, y + j, c, k);
    }
}

/* digit g (0-9, 10 = ':') of font f as 0-255 coverage into dst (w*h bytes) */
static void ck_glyph(u32 f, u32 g, u8 *dst)
{
    const u8 *z = 0;
    u32 n = ((u32)CLK_FW[f] * CLK_FH[f] + 1) / 2, done = 0, i;
    if (f < CLK_NFONTS && CLK_FZ[f]) z = CLK_FZ[f] + CLK_FOFF[f][g];   /* (tables from gen_clock.py; 0 = font not built in) */
    if (!z) { for (i = 0; i < n * 2; i++) dst[i] = 0; return; }
    if ((CLK_UP_MASK >> f) & 1) {                         /* runs, copies of the row above, literals (gen_clock.py up_pack) */
        u32 m = n * 2, w = CLK_FW[f];
        while (done < m) {
            u32 t = *z++, k = t >> 6;
            t = (t & 0x3F) + 1;
            if (k == 0 || k == 1) { u8 v = k ? 255 : 0; for (; t && done < m; t--) dst[done++] = v; }
            else if (k == 2) { for (; t && done < m; t--, done++) dst[done] = done >= w ? dst[done - w] : 0; }
            else { for (i = 0; i < t; i++) if (done < m) dst[done++] = (u8)((i & 1 ? z[i >> 1] & 15 : z[i >> 1] >> 4) * 17);
                   z += (t + 1) >> 1; }
        }
        return;
    }
    if ((CLK_NIB_MASK >> f) & 1) {                        /* nibble runs (gen_clock.py nib_pack) */
        u32 m = n * 2;
        while (done < m) {
            u32 t = *z++;
            if (t < 0x80) { u8 v = t & 0x40 ? 255 : 0; for (t = (t & 0x3F) + 1; t && done < m; t--) dst[done++] = v; }
            else { for (i = 0, t = (t & 0x7F) + 1; i < t; i++) if (done < m) dst[done++] = (u8)((i & 1 ? z[i >> 1] & 15 : z[i >> 1] >> 4) * 17);
                   z += (t + 1) >> 1; }
        }
        return;
    }
    while (done < n) {                                    /* run-length, one packed byte (2 pixels) a unit */
        u32 t = *z++;
        if (t < 0x80) { u8 b = *z++; for (t++; t && done < n; t--, done++) { dst[done * 2] = (b >> 4) * 17; dst[done * 2 + 1] = (b & 15) * 17; } }
        else for (t -= 0x7F; t && done < n; t--, done++) { u8 b = *z++; dst[done * 2] = (b >> 4) * 17; dst[done * 2 + 1] = (b & 15) * 17; }
    }
}

static void ck_mask(const u8 *m, u32 w, u32 h, s32 x, s32 y, u32 c, u32 a)
{
    u32 i, j;
    for (j = 0; j < h; j++) for (i = 0; i < w; i++) { u32 v = m[j * w + i]; if (v) ck_dot(x + (s32)i, y + (s32)j, c, v * a / 255); }
}

/* blur m (w*h) by a box of radius r, twice, into out (same size); tmp holds w*h bytes */
static void ck_blur(const u8 *m, u8 *out, u8 *tmp, u32 w, u32 h, u32 r)
{
    u32 pass, i, j;
    const u8 *src = m;
    for (pass = 0; pass < 2; pass++) {
        for (j = 0; j < h; j++) for (i = 0; i < w; i++) {            /* across */
            u32 sum = 0, k, n = 0;
            for (k = i > r ? i - r : 0; k <= i + r && k < w; k++) { sum += src[j * w + k]; n++; }
            tmp[j * w + i] = (u8)(sum / n);
        }
        for (j = 0; j < h; j++) for (i = 0; i < w; i++) {            /* down */
            u32 sum = 0, k, n = 0;
            for (k = j > r ? j - r : 0; k <= j + r && k < h; k++) { sum += tmp[k * w + i]; n++; }
            out[j * w + i] = (u8)(sum / n);
        }
        src = out;
    }
}

#define CK_PAD 6   /* room around a digit for its glow */
static void ck_digit(u32 f, u32 g, s32 cx, s32 cy, u32 c, u32 glow, u32 core)
{
    u32 w = CLK_FW[f], h = CLK_FH[f], W = w + 2 * CK_PAD, H = h + 2 * CK_PAD, i, j;
    u8 *m = NW->clk_tmp, *pad = m + w * h, *bl = pad + W * H, *t2 = bl + W * H;
    ck_glyph(f, g, m);
    if (glow) {
        for (i = 0; i < W * H; i++) pad[i] = 0;
        for (j = 0; j < h; j++) for (i = 0; i < w; i++) pad[(j + CK_PAD) * W + i + CK_PAD] = m[j * w + i];
        ck_blur(pad, bl, t2, W, H, 2);
        ck_mask(bl, W, H, cx - (s32)W / 2, cy - (s32)H / 2, c, glow);
        if (glow == 255) ck_mask(bl, W, H, cx - (s32)W / 2, cy - (s32)H / 2, c, 200);   /* neon: twice as bright */
    }
    ck_mask(m, w, h, cx - (s32)w / 2, cy - (s32)h / 2, glow ? core : c, 255);         /* a lit core runs hotter */
}

/* a filled, smooth-edged disc */
static void ck_disc(s32 cx, s32 cy, s32 r, u32 c, u32 a)
{
    s32 x, y, r2 = r * r;
    for (y = -r - 1; y <= r + 1; y++) for (x = -r - 1; x <= r + 1; x++) {
        s32 d2 = x * x + y * y;
        if (d2 <= r2 - r) ck_dot(cx + x, cy + y, c, a);
        else if (d2 <= r2 + r) ck_dot(cx + x, cy + y, c, a * (u32)(r2 + r - d2) / (u32)(2 * r));
    }
}
/* a thick line with round ends (discs along it), angle in 256ths of a turn from 12 o'clock */
static void ck_hand(s32 cx, s32 cy, u32 ang, s32 len, s32 r, u32 c)
{
    s32 k;
    for (k = 0; k <= len; k += 1)
        ck_disc(cx + SIN[ang & 255] * k / 127, cy - SIN[(ang + 64) & 255] * k / 127, r, c, 255);
}
/* Dot matrix: 5x7 grids, a row a byte (bit 4 = left column) - digits 0-9, then a, p, m */
static const u8 CK_DM[13][7] = {
    {14, 17, 17, 17, 17, 17, 14}, {4, 12, 4, 4, 4, 4, 14}, {14, 17, 1, 6, 8, 16, 31}, {30, 1, 1, 14, 1, 1, 30}, {2, 6, 10, 18, 31, 2, 2},
    {31, 16, 30, 1, 1, 17, 14}, {6, 8, 16, 30, 17, 17, 14}, {31, 1, 2, 4, 8, 8, 8}, {14, 17, 17, 14, 17, 17, 14}, {14, 17, 17, 15, 1, 2, 12},
    {14, 17, 17, 31, 17, 17, 17}, {30, 17, 17, 30, 16, 16, 16}, {17, 27, 21, 21, 17, 17, 17}};
/* one dot-matrix glyph: top-left x y, dot pitch, lit dot radius; unlit dots show faintly (an LED grid) */
static void ck_dm(u32 g, s32 x, s32 y, s32 pitch, s32 r, u32 c, u32 grid)
{
    s32 row, col;
    for (row = 0; row < 7; row++) for (col = 0; col < 5; col++) {
        s32 cx = x + col * pitch + pitch / 2, cy = y + row * pitch + pitch / 2;
        if ((CK_DM[g][row] >> (4 - col)) & 1) ck_disc(cx, cy, r, c, 255);
        else if (grid) ck_disc(cx, cy, r > 1 ? r - 1 : 1, grid, 255);
    }
}
/* a round dot with a fractional radius (r16 in 16ths of a pixel), its edge smoothed */
static u32 ck_isqrt(u32 v);
static void ck_rdot(s32 cx, s32 cy, s32 r16, u32 c, u32 a)
{
    s32 x, y, R = r16 / 16 + 1;
    for (y = -R; y <= R; y++) for (x = -R; x <= R; x++) {
        s32 d = (s32)ck_isqrt((u32)((x * x + y * y) * 256)), e = r16 - d;
        if (e > -8) ck_dot(cx + x, cy + y, c, e >= 8 ? a : a * (u32)(e + 8) / 16);
    }
}
/* full-colour hue 0-255 -> 0xRRGGBB */
static u32 ck_hue(u32 h)
{
    u32 r, g, b, x = (h & 255) * 6, f = x & 255;
    switch (x >> 8) {
    case 0: r = 255; g = f; b = 0; break;       case 1: r = 255 - f; g = 255; b = 0; break;
    case 2: r = 0; g = 255; b = f; break;       case 3: r = 0; g = 255 - f; b = 255; break;
    case 4: r = f; g = 0; b = 255; break;       default: r = 255; g = 0; b = 255 - f; break;
    }
    return r << 16 | g << 8 | b;
}
/* angle (256ths of a turn) and an approximate distance, from (dx, dy) */
static u32 ck_ang(s32 dx, s32 dy)
{
    s32 ax = dx < 0 ? -dx : dx, ay = dy < 0 ? -dy : dy, r;
    if (!ax && !ay) return 0;
    r = ay * 64 / (ax + ay);
    if (dx >= 0 && dy >= 0) return (u32)r;
    if (dx < 0 && dy >= 0) return (u32)(128 - r);
    if (dx < 0) return (u32)(128 + r);
    return (u32)(256 - r) & 255;
}
static s32 ck_rad(s32 dx, s32 dy) { s32 ax = dx < 0 ? -dx : dx, ay = dy < 0 ? -dy : dy, mx = ax > ay ? ax : ay, mn = ax > ay ? ay : ax; return mx + mn * 3 / 8; }
/* one pixel set outright (no blending) */
static void ck_put(s32 x, s32 y, u32 c, u32 a)
{
    u8 *p; u16 v;
    if (x < 0 || y < 0 || x >= CLK_W || y >= CLK_H) return;
    p = clk_px() + ((u32)y * CLK_W + (u32)x) * 3;
    v = (u16)(((c >> 19) & 31) << 11 | ((c >> 10) & 63) << 5 | ((c >> 3) & 31));
    p[0] = (u8)v; p[1] = (u8)(v >> 8); p[2] = (u8)a;
}
static u32 clk_hm(const char *t, u32 *m) { *m = (u32)(t[3] - '0') * 10 + (u32)(t[4] - '0'); return (u32)(t[0] - '0') * 10 + (u32)(t[1] - '0'); }

static u32 mix_rgb(u32 a, u32 b, u32 t);
static u32 ck_hash(u32 x) { x *= 2654435761u; return x ^ (x >> 15); }
/* A toadstool: a red cap with white spots on a cream stem, base at (x, y) */
static void ck_shroom(s32 x, s32 y, s32 r, u32 cap)
{
    s32 dy;
    ck_rect(x - r / 3, y - r, (r * 2) / 3 + 1, r, 2, 0xF6E7C8, 255);
    for (dy = -r; dy <= 0; dy++) { s32 hw = 0; while ((hw + 1) * (hw + 1) <= r * r - dy * dy) hw++; ck_rect(x - hw, y - r + dy, hw * 2 + 1, 1, 0, cap, 255); }
    ck_disc(x - r / 2, y - r - r / 2, r / 4 + 1, 0xFFFFFF, 255); ck_disc(x + r / 3, y - r - r / 3, r / 5 + 1, 0xFFFFFF, 255); ck_disc(x, y - r * 2 + 2, r / 5 + 1, 0xFFFFFF, 255);
}
/* An eyeball looking about (the colon of the melt face) */
static void ck_eye(s32 x, s32 y, u32 phase, u32 iris)
{
    s32 lx = SIN[(phase * 3) & 255] / 64, ly = SIN[(phase * 5 + 64) & 255] / 90;   /* looking slowly round */
    ck_disc(x, y, 6, 0x000000, 255); ck_disc(x, y, 5, 0xFFFFFF, 255);
    ck_disc(x + lx, y + ly, 3, iris, 255); ck_disc(x + lx, y + ly, 1, 0x000000, 255);
}
/* neon slime: pink, orange, yellow, green, teal, violet, round and round, each band melting softly into the next */
static u32 ck_slime(u32 t)
{
    static const u32 pal[6] = {0xFF3FA4, 0xFF9A2E, 0xFFE14A, 0x5BE36B, 0x2FD9E0, 0x9B5CFF};
    u32 b = (t / 40) % 6, f = t % 40;
    return f < 26 ? pal[b] : mix_rgb(pal[b], pal[(b + 1) % 6], (f - 26) * 255 / 14);
}
/* the psychedelic poster palette, flowing smoothly: magenta, orange, yellow, green, violet, round and round (t in 256ths of a turn... of a band) */
static u32 ck_melt_col(u32 t)
{
    static const u32 pal[5] = {0xE6197F, 0xFF7A00, 0xFFD400, 0x2BB673, 0x7B3FE4};
    u32 b = (t / 48) % 5, f = t % 48;
    return f < 36 ? pal[b] : mix_rgb(pal[b], pal[(b + 1) % 5], (f - 36) * 255 / 12);   /* a band, then a soft change to the next */
}
/* The trippy digit renderer: the digit's own shape, warped (a wave runs through it), filled by depth (nested bands from
   the edge in: kind 0 rainbow rings, kind 1 a kaleidoscope), outlined in black, and (kind 0) dripping off its bottoms. */
static void ck_trip(u32 d, s32 cx, s32 cy, u32 phase, u32 idx, u32 kind)
{
    u32 tf = NW->trip_font ? NW->trip_font : 4, w = CLK_FW[tf], h = CLK_FH[tf], W = w + 2 * CK_PAD, H = h + 2 * CK_PAD, i, j;
    u8 *m = NW->clk_tmp, *pad = m + w * h, *bl = pad + W * H, *t2 = bl + W * H;
    s32 x0 = cx - (s32)W / 2, y0 = cy - (s32)H / 2, ox, oy;
    ck_glyph(tf, d, m);
    for (i = 0; i < W * H; i++) pad[i] = 0;
    for (j = 0; j < h; j++) for (i = 0; i < w; i++) pad[(j + CK_PAD) * W + i + CK_PAD] = m[j * w + i];
    ck_blur(pad, bl, t2, W, H, kind == 6 ? 4 : 2);        /* depth inside the stroke ~ how blurred-full it is (balloons: deeper, for the puff) */
    for (oy = 0; oy < (s32)H; oy++) for (ox = 0; ox < (s32)W; ox++) {
        s32 sh = kind == 0 ? SIN[(oy * 9 + phase * 2 + idx * 50) & 255] / 6 : 0;   /* a slow wobble (melt only), 16ths of a pixel */
        s32 whole = sh >= 0 ? sh / 16 : -((15 - sh) / 16), fr = sh - whole * 16, sx = ox + whole, s1 = sx + 1;
        u32 core, v, fa;
        core = ((sx >= 0 && sx < (s32)W ? pad[oy * W + sx] : 0) * (u32)(16 - fr) + (s1 >= 0 && s1 < (s32)W ? pad[oy * W + s1] : 0) * (u32)fr) / 16;
        v = ((sx >= 0 && sx < (s32)W ? bl[oy * W + sx] : 0) * (u32)(16 - fr) + (s1 >= 0 && s1 < (s32)W ? bl[oy * W + s1] : 0) * (u32)fr) / 16;
        if (sx < 0) sx = 0;
        if (sx >= (s32)W) sx = (s32)W - 1;
        if (v > 30) {                                     /* the outline (under the fill, so the fill's smoothed edge sits on it) */
            static const u32 edge[12] = {0x2A0A3A, 0x16203A, 0xFFF1D6, 0xFF3CAC, 0xF4F4F4, 0x2E2E33, 0x3A3A44, 0xFFFFFF, 0x3B1356, 0x000000, 0, 0x000000};
            if (kind == 5) { if (v > 25) ck_dot(x0 + ox, y0 + oy, v > 60 && v < 75 ? 0x6A6A72 : 0x3C3C42, v > 70 ? 255 : (v - 25) * 255 / 45); }   /* the lead round the edge, a glint along it */
            else if (kind != 9 && kind != 6) ck_dot(x0 + ox, y0 + oy, kind == 12 ? 0xC8A86A : edge[kind < 12 ? kind : 0], v > 90 ? 255 : (v - 30) * 255 / 60);   /* (circuit: the routed board edge, FR4 tan) */   /* (balloons: their seam is the edge) */
        }
        fa = core >= 190 ? 255 : core <= 50 ? 0 : (core - 50) * 255 / 140;   /* the fill's own smoothed edge */
        if (fa) {
            u32 c;
            if (kind == 0) {                              /* glossy neon slime: swirled bands of colour, a wet shine on the upper-left edges */
                s32 gx = (sx + 1 < (s32)W ? bl[oy * W + sx + 1] : 0) - (sx > 0 ? bl[oy * W + sx - 1] : 0), gy = (oy + 1 < (s32)H ? bl[(oy + 1) * W + sx] : 0) - (oy > 0 ? bl[(oy - 1) * W + sx] : 0);
                u32 m = (u32)(sx * 5 + oy * 3 + SIN[(oy * 7 + SIN[(sx * 5 + (s32)phase) & 255] / 2 + (s32)phase) & 255] / 2 + SIN[(sx * 6 - oy * 4 + (s32)phase * 2) & 255] / 3 + (s32)idx * 50 + 4000);
                c = ck_slime(m);
                if (-gx - gy > 50 && v < 215) c = mix_rgb(c, 0xFFFFFF, (u32)(-gx - gy - 50) * 3 > 210 ? 210 : (u32)(-gx - gy - 50) * 3);   /* the wet shine */
                else if (gx + gy > 60) c = mix_rgb(c, 0x2A0A3A, (u32)(gx + gy - 60) > 90 ? 90 : (u32)(gx + gy - 60));                     /* the shaded side */
            }
            else if (kind == 1) {                         /* a kaleidoscope mosaic: little rosettes of triangle facets in jewel colours,
                                                             radiating from centres on a staggered grid, turning slowly */
                static const u32 jw[6] = {0x6A3FB5, 0x2B4FC8, 0x2EC4B6, 0xE0457B, 0xF2B84B, 0x3A2A8A};
                s32 gxp = x0 + sx, gyp = y0 + oy, row = (gyp + 66) / 22, best = 99999, bx = 0, by = 0, a1, b1;
                for (a1 = -1; a1 <= 1; a1++) for (b1 = -1; b1 <= 1; b1++) {   /* the nearest rosette centre (rows of them, every other row shifted) */
                    s32 r2 = row + b1, ry = r2 * 22 - 66 + 11, rx = ((gxp + 66 - (r2 & 1) * 11) / 22 + a1) * 22 - 66 + (r2 & 1) * 11 + 11, dd = (gxp - rx) * (gxp - rx) + (gyp - ry) * (gyp - ry);
                    if (dd < best) { best = dd; bx = rx; by = ry; }
                }
                {
                    u32 an = (ck_ang(gxp - bx, gyp - by) + phase) & 255, sec = an * 8 / 256, fr = an * 8 % 256, rr = (u32)ck_rad(gxp - bx, gyp - by), hs2 = ck_hash((u32)(bx * 31 + by * 17));
                    c = jw[((sec & 1) * 3 + (rr / 6) + hs2) % 6];                                  /* alternate facets, rings of colour */
                    if (rr < 2) c = mix_rgb(c, 0xFFFFFF, 150);                                       /* a bright heart */
                    if (fr < 18 || fr > 238 || rr % 6 == 0) c = mix_rgb(c, 0x141032, 120);          /* the facets' edges */
                    else c = mix_rgb(c, 0xFFFFFF, (u32)(SIN[(an * 3 + rr * 20) & 255] + 127) / 8);  /* a glint across each facet */
                }
            }
            else if (kind == 2) {                         /* 70s: the digit filled with stripes of warm colour */
                static const u32 band[5] = {0xFFD166, 0xF6A13A, 0xEF6C2A, 0xC4452B, 0x7A2E1E};
                c = band[(u32)oy * 5 / H];
            } else if (kind == 5) {                       /* stained glass: the digit cut into a few big panes by straight lead lines,
                                                             each pane its own streaky jewel glass, lit from behind */
                static const u32 jewel[8] = {0x1F4FC4, 0xC0172E, 0xE8A21C, 0x14915A, 0x1A9BA8, 0x7B2FBE, 0xE06A1C, 0xF2C14E};
                u32 id = 0, L, best = 999, hh;
                for (L = 0; L < 4; L++) {                 /* four cuts across the digit, at angles of their own */
                    u32 hl = ck_hash(L * 131 + idx * 977 + d * 37);
                    s32 py = (s32)H * (s32)(L + 1) / 5 + (s32)(hl % 7) - 3, px = (s32)W / 2 + (s32)((hl >> 4) % 9) - 4;
                    u32 an = (L == 1 ? 64 + (hl >> 8) % 30 - 15 : (hl >> 8) % 70 + 256 - 35) & 255;   /* (one cut runs up and down) */
                    s32 dd = ((sx - px) * SIN[an] - (oy - py) * SIN[(an + 64) & 255]) * 16 / 127, ad = dd < 0 ? -dd : dd;
                    if (dd > 0) id |= 1u << L;
                    if ((u32)ad < best) best = (u32)ad;
                }
                hh = ck_hash((u32)(sx * 31 + oy * 17));
                c = jewel[(id * 5 + idx * 3 + d) % 8];
                c = mix_rgb(c, 0xFFFFFF, 15 + (u32)(SIN[(sx * 9 + oy * 2 + (s32)id * 50) & 255] + 127) / 6 + (hh & 7));   /* streaks in the glass */
                c = mix_rgb(c, 0x000000, (u32)(SIN[(sx * 2 - oy * 5 + (s32)id * 30) & 255] + 127) / 10);
                { s32 lb = SIN[(sx * 3 - oy * 2 - (s32)phase * 9) & 255]; if (lb > 100) c = mix_rgb(c, 0xFFF6D8, (u32)(lb - 100) * 3); }   /* light passing */
                if (best < 15) c = mix_rgb(best < 6 ? 0x3C3C42 : mix_rgb(0x3C3C42, c, (best - 6) * 255 / 9), 0x8A8A92, best < 3 ? 70 : 0);   /* the lead, a glint on it */
            } else if (kind == 11) {                      /* 90s cartoon: flat bright colour, a shine on the upper part */
                static const u32 pal[4] = {0xFF2E93, 0x29E0FF, 0xFFE12B, 0x9B5CFF};
                c = pal[idx & 3];
                if (v > 180 && oy < (s32)H / 3 + 4) c = mix_rgb(c, 0xFFFFFF, 140);
            } else if (kind == 12) {                      /* a circuit board cut in the digit's shape: green solder mask, copper traces under
                                                             it (horizontal runs with 45-degree jogs), gold vias, current pulsing along */
                u32 row = (u32)(oy + 2) % 6, lane = (u32)(oy + 2) / 6, hs = ck_hash(lane * 31 + idx * 7);
                s32 jog = (s32)(hs % 9) + 6;                  /* where this lane's trace steps down */
                u32 on = row == 0 && (sx < jog || sx > jog + 2);
                if (sx >= jog && sx <= jog + 5 && (u32)(oy + 2) % 6 == (u32)(sx - jog)) on = 1;   /* the 45-degree jog */
                c = on ? 0x1FA35A : 0x0B5E34;
                if (row == 0 && (u32)sx == (hs >> 8) % (W - 8) + 4) c = 0xE8C060;                    /* a gold via */
                if (on) { u32 p = (u32)(sx + (s32)lane * 40 + 4000 - (s32)phase * 3) % 90; if (p < 6) c = mix_rgb(c, 0xB8FFD8, 200 - p * 30); }   /* current */
            } else if (kind == 6) {                       /* a foil (mylar) balloon: blown up into a pillow, lit from the top left, a flat
                                                             crimped seam round the edge, a metallic sheen sliding over */
                static const u32 base[4] = {0xF0609E, 0xF2C24E, 0x3FB0E0, 0xB45AD8}, dark[4] = {0x7A1E48, 0x7A5410, 0x145070, 0x52206A};   /* pink, gold, blue, purple foil */
                s32 l = sx > 0 ? bl[oy * W + sx - 1] : 0, r = sx + 1 < (s32)W ? bl[oy * W + sx + 1] : 0;
                s32 u = oy > 0 ? bl[(oy - 1) * W + sx] : 0, dn = oy + 1 < (s32)H ? bl[(oy + 1) * W + sx] : 0;
                s32 lit = (r - l) * -2 + (dn - u) * -2 + (s32)v / 4 - 30, sh = SIN[(sx * 3 - oy * 2 + (s32)phase * 5 + (s32)idx * 40) & 255];
                c = mix_rgb(dark[idx & 3], base[idx & 3], v * 3 / 2 > 255 ? 255 : v * 3 / 2);   /* deeper inside = fuller, brighter */
                if (lit > 0) c = mix_rgb(c, 0xFFFFFF, (u32)(lit > 130 ? 130 : lit));             /* the side facing the light */
                else c = mix_rgb(c, dark[idx & 3], (u32)(-lit > 160 ? 160 : -lit));               /* the side turned away */
                if (SIN[(sx * 22 + oy * 3) & 255] > 100 && v > 110) c = mix_rgb(c, dark[idx & 3], 70);            /* pleats down the foil */
                if (v < 95) c = mix_rgb(base[idx & 3], ((u32)(sx * 3 + oy * 3) % 7 < 3) ? 0xFFFFFF : dark[idx & 3], ((u32)(sx * 3 + oy * 3) % 7 < 3) ? 90 : 70);   /* the scalloped crimp round the edge */
                if (sh > 95 && v > 120) c = mix_rgb(c, 0xFFFFFF, (u32)(sh - 95) * 7 > 230 ? 230 : (u32)(sh - 95) * 7);   /* the sheen */
            } else if (kind == 7) {                       /* kawaii: pastel pink to lavender, a glossy top */
                c = mix_rgb(0xFF9ECF, 0xB9A2FF, (u32)oy * 255 / H);
                if (v > 150 && oy < (s32)H / 2 - 4) c = mix_rgb(c, 0xFFFFFF, 110);
            } else {                                      /* op-art (Vasarely): a black and white checkerboard inside the digit, swelling
                                                             where a slow bulge rolls across the time; the squares' edges smoothed */
                s32 gx = x0 + sx, gy = y0 + oy, bx = (s32)(phase * 2 % 260) - 40, ddx = gx - bx, ddy = gy - 32, r2 = ddx * ddx + ddy * ddy;
                s32 mag = 256 + 512 * 900 / (900 + r2);           /* how much the squares swell here (x256) */
                s32 u = (ddx * 16 * 256 / mag) + 4096, v = (ddy * 16 * 256 / mag) + 4096, su, sv;   /* 16ths of a pixel */
                u32 fu = (u32)u % 112, fv = (u32)v % 112;     /* 3.5 px squares */
                su = fu < 56 ? (fu < 8 ? (s32)fu - 8 : fu > 48 ? 48 - (s32)fu : 8) : (fu < 64 ? 56 - (s32)fu : fu > 104 ? (s32)fu - 104 : -8);
                sv = fv < 56 ? (fv < 8 ? (s32)fv - 8 : fv > 48 ? 48 - (s32)fv : 8) : (fv < 64 ? 56 - (s32)fv : fv > 104 ? (s32)fv - 104 : -8);
                c = mix_rgb(0x0A0A0A, 0xF4F4F4, (u32)(su * sv + 64) * 255 / 128);
            }
            ck_dot(x0 + ox, y0 + oy, c, fa);
        }
    }
    if (kind == 0) {                                      /* drips: many, growing off the bottoms of the strokes, letting go, growing again */
        for (ox = CK_PAD + 1; ox < (s32)(W - CK_PAD - 1); ox += 3) {
            u32 hsh = (u32)(ox * 2654435761u) ^ (d * 97 + idx * 31), len, cyc, c;
            s32 yb = -1, x, y, k;
            if (hsh % 5 > 2) continue;
            for (oy = (s32)H - 1; oy >= 0; oy--) if (pad[oy * W + ox] > 170) { yb = oy; break; }
            if (yb < 0) continue;
            cyc = (phase + (hsh >> 8)) % 110;
            x = x0 + ox; y = y0 + yb;
            c = ck_slime((u32)(ox * 5 + yb * 3 + (s32)idx * 50 + 4000));
            len = (cyc < 70 ? cyc : 70) * (5 + (hsh >> 12) % 9) / 70;
            for (k = 0; k <= (s32)len; k++) ck_disc(x, y + k, k < 3 ? 3 : 2, 0x2A0A3A, 220);   /* its dark edge */
            for (k = 0; k < (s32)len; k++) ck_disc(x, y + k, k < 3 ? 2 : 1, c, 255);
            if (cyc < 70) { ck_disc(x, y + (s32)len, 3, 0x2A0A3A, 220); ck_disc(x, y + (s32)len, 2, c, 255); ck_dot(x - 1, y + (s32)len - 1, 0xFFFFFF, 220); }   /* its round tip, a glint */
            else { s32 fy = y + (s32)len + 3 + (s32)((cyc - 70) * (cyc - 70) / 24); if (fy < 63) { ck_disc(x, fy, 3, 0x2A0A3A, 200); ck_disc(x, fy, 2, c, 255); } }   /* a drop, falling */
        }
    }
}

/* a..b (0xRRGGBB), t 0-255 (more is clamped) */
static u32 mix_rgb(u32 a, u32 b, u32 t)
{
    u32 r, g, bl;
    if (t > 255) t = 255;
    r = ((a >> 16 & 255) * (255 - t) + (b >> 16 & 255) * t) / 255;
    g = ((a >> 8 & 255) * (255 - t) + (b >> 8 & 255) * t) / 255;
    bl = ((a & 255) * (255 - t) + (b & 255) * t) / 255;
    return r << 16 | g << 8 | bl;
}

/* Lava lamp: each digit is a little lava lamp: a cone of brushed metal at the bottom, a tapered glass bottle of
   coloured liquid lit from below, a cap; inside, the digit is a soft lump of wax with blobs rising and sinking past it
   and a pool of wax resting on the bottom. Every edge smoothed. */
static s32 ck_lamp_hw(s32 y)                              /* the glass bottle's half width at row y (16ths) */
{
    return y < 40 ? 6 * 16 + (y - 7) * 9 * 16 / 33 : 15 * 16 - (y - 40) * 4 * 16 / 10;
}
static void ck_lavalamp(s32 x, u32 d, u32 now, u32 i)
{
    static const u32 liq[4] = {0xE85A00, 0x0098D8, 0x8A20C8, 0xE89A00}, wax[4] = {0xFFB070, 0x8FE8FF, 0xF08AFF, 0xFFE08A};   /* orange, blue, purple, amber */
    s32 y, dx;
    ck_disc(x, 30, 20, liq[i & 3], 34); ck_disc(x, 30, 15, liq[i & 3], 40);   /* the lamp's glow on the dark */
    for (y = 50; y < 64; y++) {                           /* the base: a cone, shaded like brushed metal */
        s32 hw = 9 * 16 + (y - 50) * 6 * 16 / 13;
        for (dx = -16; dx <= 16; dx++) { s32 e = hw - (dx < 0 ? -dx : dx) * 16; if (e > -8) ck_dot(x + dx, y, mix_rgb(0xE8E8F0, 0x55555F, (u32)(dx + 16) * 255 / 32), e >= 8 ? 255 : (u32)(e + 8) * 255 / 16); }
    }
    for (y = 1; y < 7; y++) {                             /* the cap */
        s32 hw = 4 * 16 + (y - 1) * 2 * 16 / 6;
        for (dx = -7; dx <= 7; dx++) { s32 e = hw - (dx < 0 ? -dx : dx) * 16; if (e > -8) ck_dot(x + dx, y, mix_rgb(0xE8E8F0, 0x55555F, (u32)(dx + 7) * 255 / 14), e >= 8 ? 255 : (u32)(e + 8) * 255 / 16); }
    }
    for (y = 7; y < 50; y++) {                            /* the glass and its liquid, glowing more toward the bulb below */
        s32 hw = ck_lamp_hw(y);
        u32 c = mix_rgb(mix_rgb(liq[i & 3], 0x000000, 70), mix_rgb(liq[i & 3], 0xFFFFFF, 40), (u32)(y - 7) * 255 / 43);
        for (dx = -16; dx <= 16; dx++) {
            s32 e = hw - (dx < 0 ? -dx : dx) * 16;
            if (e > -8) ck_dot(x + dx, y, dx * 16 == -hw + 48 || dx * 16 == -hw + 64 ? mix_rgb(c, 0xFFFFFF, 90) : c, e >= 8 ? 255 : (u32)(e + 8) * 255 / 16);   /* (a highlight down the glass) */
        }
    }
    ck_rect(x - 9, 44, 19, 6, 3, wax[i & 3], 255);         /* the wax pool on the bottom */
    {   /* two blobs rising and sinking, staying inside the glass */
        u32 k;
        for (k = 0; k < 2; k++) {
            s32 by = 27 + SIN[(now / (28 + k * 9) + i * 60 + k * 128) & 255] * 17 / 127, r = 3 + (s32)k;
            s32 lim = ck_lamp_hw(by) / 16 - r - 1, bx = x + SIN[(now / 47 + i * 90 + k * 70) & 255] * lim / 127;
            ck_disc(bx, by, r, wax[i & 3], 255);
        }
    }
    ck_digit(35, d, x + 1, 30, mix_rgb(liq[i & 3], 0x000000, 90), 0, 0);              /* the digit, a glossy lump of wax: its shadow side */
    ck_digit(35, d, x, 29, wax[i & 3], 90, mix_rgb(wax[i & 3], 0xFFFFFF, 90));        /* lit, glowing */
}
static void ck_lava(const char *t)
{
    static const s32 tx[4] = {19, 59, 121, 161};
    static const u8 pd[4] = {0, 1, 3, 4};
    u32 now = CK_NOW, i;
    for (i = 0; i < 4; i++) ck_lavalamp(tx[i], (u32)(t[pd[i]] - '0'), now, i);
    for (i = 0; i < 2; i++) { s32 y = i ? 40 : 24; ck_disc(90, y, 5, 0xFF7A2A, 70); ck_disc(90, y, 4, 0xFF9A4A, 230); ck_disc(89, y - 1, 2, 0xFFD8B0, 200); ck_dot(88, y - 2, 0xFFFFFF, 230); }   /* the colon: two glossy bubbles */
}

/* ---- the Seasons face: its look follows the date (the stock date label, "2026-12-09") ---- */
static u32 ck_doy(u32 *month, u32 *day)                   /* day of the year (0-365) from the keyboard's own date */
{
    static const u16 start[12] = {0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334};
    lv_obj_t *dl = UI_OBJ(UI_BASE, UI_CDATE);
    const char *d = dl ? *(const char **)((u8 *)dl + 32) : 0;
    u32 m = 12, dd = 9;
    if (d && d[4] == '-' && d[7] == '-') { m = (u32)(d[5] - '0') * 10 + (u32)(d[6] - '0'); dd = (u32)(d[8] - '0') * 10 + (u32)(d[9] - '0'); }
    if (m < 1 || m > 12) m = 12;
    if (dd < 1 || dd > 31) dd = 1;
    *month = m; *day = dd;
    return start[m - 1] + dd - 1;
}
/* season 0 winter, 1 spring, 2 summer, 3 autumn (northern; flipped south), and how far into the next one we blend (0-255) */
static u32 ck_season(u32 *blend, u32 *month, u32 *day)
{
    u32 doy = ck_doy(month, day), s = (*month % 12) / 3;  /* by the calendar: Dec-Feb winter, Mar-May spring, Jun-Aug summer, Sep-Nov autumn */
    (void)doy;
    *blend = (*month % 3 == 2 && *day > 23) ? (*day - 23) * 30 : 0;   /* the last week of a season fades into the next */
    if (NW->clk_south) s = (s + 2) % 4;
    return s;
}
/* Seasons: a little town along the bottom that lives through the year (snowy roofs and frosted pines, blossom, green,
   autumn colours) and through the day (sun or moon and stars; windows lit at night; smoke from the chimneys when it's
   cold), things falling past; the time in Lilita above it, coloured for the season. Follows the keyboard's date. */
static void ck_house(s32 x, s32 w, s32 h, u32 wall, u32 roof, u32 se, u32 night, u32 now, u32 smoke)
{
    s32 base = 63, top = base - h, k;
    ck_rect(x, top, w, h, 0, wall, 255);
    ck_tri_aa(x - 2, top + 1, x + w + 1, top + 1, x + w / 2, top - w / 2 + 1, roof, 255);
    if (se == 0) ck_tri_aa(x - 2, top + 1, x + w + 1, top + 1, x + w / 2, top - w / 2 + 1, 0xF4FAFF, 200);   /* snow on the roof */
    ck_rect(x + w / 2 - 1, base - 4, 3, 4, 0, 0x4A3326, 255);                                                 /* the door */
    for (k = 0; k + 3 <= w - 2; k += 5) ck_rect(x + 2 + k, top + 3, 2, 2, 0, night ? 0xFFD76A : 0x7AA6C8, 255);   /* windows */
    if (smoke) for (k = 0; k < 4; k++) {                  /* chimney smoke, rising and thinning */
        u32 q = (now / 90 + (u32)k * 4) % 14;
        ck_disc(x + w - 3 + (s32)q / 4 + SIN[(q * 9 + (u32)x) & 255] / 80, top - w / 2 - (s32)q, 1 + (s32)q / 7, 0xD8D8E0, 110 - q * 7);
    }
    if (smoke) ck_rect(x + w - 4, top - w / 2 + 2, 2, 4, 0, roof, 255);   /* the chimney */
}
static void ck_ttree(s32 x, u32 se, u32 now, u32 pine)
{
    static const u32 leaf[4] = {0x2F5A3A, 0x6FBF5A, 0x2E8B3E, 0xE8743B}, leaf2[4] = {0x2F5A3A, 0xF6A6C8, 0x3EA54E, 0xC0392B};
    s32 sw = SIN[(now / 12 + (u32)x * 5) & 255] / 90;     /* a breeze */
    ck_rect(x - 1, 55, 3, 9, 0, 0x5A3A22, 255);
    if (pine) {
        ck_tri_aa(x - 7, 57, x + 7, 57, x + sw, 46, leaf[0], 255); ck_tri_aa(x - 5, 51, x + 5, 51, x + sw, 41, leaf[0], 255);
        if (se == 0) { ck_tri_aa(x - 5, 51, x + 5, 51, x + sw, 41, 0xF4FAFF, 150); ck_tri_aa(x - 3, 48, x + 3, 48, x + sw, 41, 0xFFFFFF, 220); }
    } else if (se == 0) {                                  /* a bare winter tree */
        ck_wu(x, 56, x - 5 + sw, 46, 0x5A3A22, 255); ck_wu(x, 56, x + 4 + sw, 45, 0x5A3A22, 255); ck_wu(x, 58, x + sw, 44, 0x5A3A22, 255);
    } else {
        ck_disc(x + sw, 49, 7, leaf[se], 255); ck_disc(x + sw - 3, 47, 4, leaf2[se], 255); ck_disc(x + sw + 3, 51, 3, leaf2[se], 255);
    }
}
static void ck_seasons(const char *t)
{
    static const s32 dx[4] = {33, 64, 116, 147};
    static const u8 pos_digits[4] = {0, 1, 3, 4};
    static const u32 fill[4] = {0xE3F4FF, 0xFF9EC7, 0xFFC23C, 0xE8743B}, rim[4] = {0x5B8FB8, 0x7A3A6A, 0xB86B00, 0x7A2E12};
    static const u32 wall[5] = {0xE8D9C4, 0xC9A27A, 0xB85C4A, 0xD8C49A, 0x8FA9C8}, roof[5] = {0x8C3A2E, 0x4A4A58, 0x6A4A3A, 0x2E5A7A, 0x7A2E2E};
    u32 blend, month, day, se = ck_season(&blend, &month, &day), nx = (se + 1) % 4, now = CK_NOW, i, m, h = clk_hm(t, &m), night;
    if (NW->clk_ampm[0] == 'p' || NW->clk_ampm[0] == 'P') h = h % 12 + 12; else if (NW->clk_ampm[0] == 'a' || NW->clk_ampm[0] == 'A') h %= 12;
    night = h < 7 || h >= 19;
    if (blend > 128) se = nx;
    if (night) {                                          /* the moon and a few stars */
        ck_disc(160, 8, 5, 0xF4ECD6, 255);
        for (i = 0; i < 7; i++) { u32 sd = ck_hash(i * 13 + 7); s32 tw = SIN[(now / 9 + sd) & 255]; if (tw > 0) ck_dot(8 + (s32)(sd % 150), 2 + (s32)((sd >> 9) % 12), 0xFFFFFF, (u32)tw * 2); }
    } else if (se != 0) { ck_disc(160, 8, 8, 0xFFE66B, 60); ck_disc(160, 8, 5, 0xFFF0A0, 255); }   /* the sun */
    /* the town, left to right (nothing touches the sides) */
    ck_ttree(8, se, now, 1);
    ck_house(15, 14, 12, wall[0], roof[0], se, night, now, se == 0 || se == 3);
    ck_house(33, 12, 9, wall[1], roof[1], se, night, now, 0);
    ck_ttree(51, se, now, 0);
    { s32 cx = 66; ck_rect(cx - 5, 47, 11, 17, 0, 0xEDE3D0, 255); ck_tri_aa(cx - 6, 48, cx + 6, 48, cx, 33, roof[4], 255);   /* the church and its steeple */
      if (se == 0) ck_tri_aa(cx - 4, 44, cx + 4, 44, cx, 33, 0xF4FAFF, 180);
      ck_rdot(cx, 52, 24, night ? 0xFFD76A : 0x7AA6C8, 255); ck_rect(cx - 1, 59, 3, 5, 0, 0x4A3326, 255); }
    ck_house(77, 15, 13, wall[2], roof[2], se, night, now, se == 0 || se == 3);
    ck_ttree(98, se, now, 1);
    ck_house(105, 13, 10, wall[3], roof[3], se, night, now, 0);
    ck_house(123, 16, 12, wall[4], roof[0], se, night, now, se == 0);
    ck_ttree(145, se, now, 0);
    ck_house(152, 12, 9, wall[0], roof[1], se, night, now, 0);
    ck_ttree(172, se, now, 1);
    for (i = 0; i < 4; i++) {                             /* the time above the roofs */
        u32 d = (u32)(t[pos_digits[i]] - '0');
        ck_digit(37, d, dx[i] + 1, 20, mix_rgb(rim[se], 0x000000, 60), 0, 0);
        ck_digit(37, d, dx[i], 18, fill[se], 0, 0);
    }
    ck_disc(90, 12, 2, fill[se], 255); ck_disc(90, 25, 2, fill[se], 255);
    for (i = 0; i < 14; i++) {                            /* falling things: snow / petals / leaves (summer: fireflies at night) */
        u32 seed = i * 2654435761u, sp = 6 + (seed >> 8) % 7, fa;
        s32 py = (s32)((now / 30 * sp / 10 + (seed >> 12)) % 72) - 4, px = (s32)((seed >> 3) % 176) + SIN[(now / 20 + i * 40) & 255] / 24;
        fa = py < 8 ? (py < 0 ? 0 : (u32)py * 32) : py > 56 ? (py > 63 ? 0 : (u32)(63 - py) * 36) : 255;
        if (px < 8) fa = px < 0 ? 0 : fa * (u32)px / 8;
        if (px > 170) fa = px > 178 ? 0 : fa * (u32)(178 - px) / 8;
        if (!fa) continue;
        if (se == 0) ck_disc(px, py, 1, 0xFFFFFF, 230 * fa / 255);
        else if (se == 1) ck_disc(px, py, 1, 0xF9C6D8, fa);
        else if (se == 3) { s32 tx = SIN[(now / 6 + i * 50) & 255] * 2 / 127; ck_disc(px - tx, py, 1, i & 1 ? 0xC0392B : 0xF5A524, fa); ck_disc(px + tx, py, 1, i & 1 ? 0xC0392B : 0xF5A524, fa); }
        else if (night && i < 6) { s32 tw = SIN[(now / 7 + seed) & 255]; if (tw > 20) ck_disc(px, 30 + (s32)((seed >> 9) % 20), 1, 0xE8FF8A, (u32)tw * 2); }   /* fireflies */
    }
    if (month == 10 && day == 31) { ck_disc(40, 60, 3, 0xF5891F, 255); ck_dot(40, 56, 0x2F6B2A, 255); }   /* Halloween: a pumpkin by a door */
    if (month == 12 && day >= 24 && day <= 26) { ck_disc(66, 32, 2, 0xFFE66B, 255); }                     /* Christmas: a star on the steeple */
}

/* ---- Space: the solar system is the clock ---- */
static void ck_ring(s32 cx, s32 cy, s32 rx, s32 ry, u32 c, u32 a, u32 step)   /* an ellipse outline (dotted with step > 1) */
{
    u32 k;
    for (k = 0; k < 256; k += step) ck_dot(cx + SIN[k & 255] * rx / 127, cy - SIN[(k + 64) & 255] * ry / 127, c, a);
}
static void ck_seg(s32 x0, s32 y0, s32 x1, s32 y1, u32 c, u32 a)                /* a thin straight line */
{
    s32 n = (x1 > x0 ? x1 - x0 : x0 - x1) + (y1 > y0 ? y1 - y0 : y0 - y1), k;
    if (n == 0) n = 1;
    for (k = 0; k <= n; k++) ck_dot(x0 + (x1 - x0) * k / n, y0 + (y1 - y0) * k / n, c, a);
}
static void ck_planet(s32 x, s32 y, s32 r, u32 c, u32 ringed)
{
    ck_disc(x, y, r, c, 255);
    ck_disc(x - r / 3, y - r / 3, r / 2 > 0 ? r / 2 : 1, mix_rgb(c, 0xFFFFFF, 110), 200);   /* lit side */
    if (ringed) ck_ring(x, y, r + 5, 2, 0xE8D7A8, 230, 4);
}
static void ck_space(const char *t)
{
    static const s32 dx[4] = {21, 62, 118, 159};
    static const u8 pd[4] = {0, 1, 3, 4};
    u32 now = CK_NOW, m, h = clk_hm(t, &m), i;
    u32 ah = ((h % 12) * 256 / 12 + m * 256 / 720) & 255, am = (m * 256 / 60) & 255, as = (now / 1000 % 60) * 256 / 60 + (now % 1000) * 256 / 60000;
    s32 x, y, hx, hy, mx, my, sx, sy;
    (void)x; (void)y;
    /* (no nebula patches: just stars) */
    for (i = 0; i < 46; i++) {                            /* stars: two layers drifting, twinkling */
        u32 sd = i * 2654435761u, layer = i & 1;
        s32 px = (s32)(((sd >> 7) % 180 + now / (layer ? 900 : 1800)) % 180), py = (s32)((sd >> 15) % 64);
        u32 tw = 120 + (u32)(SIN[(now / 9 + sd) & 255] + 127) / 2;
        if (px < 10) tw = tw * (u32)px / 10;
        if (px > 169) tw = tw * (u32)(179 - px) / 10;     /* drifting in and out softly at the sides */
        ck_dot(px, py, layer ? 0xFFFFFF : 0x9FC3FF, tw);
    }
    {   /* orbits: thin and smooth; the near half brighter than the far half, both ends fading out (no oval frame) */
        static const s32 orx[3] = {86, 64, 42}, ory[3] = {29, 22, 15};
        u32 k, q;
        for (q = 0; q < 3; q++) for (k = 0; k < 512; k++) {
            s32 x16 = 90 * 16 + SIN[(k / 2) & 255] * orx[q] * 16 / 127 * (k & 1 ? 1 : 1), y16 = 32 * 16 - SIN[((k / 2) + 64) & 255] * ory[q] * 16 / 127;
            s32 ax = x16 / 16 - 90; u32 a = y16 > 32 * 16 ? 150 : 55, fx = (u32)(ax < 0 ? -ax : ax), f;
            if (k & 1) { x16 += SIN[((k / 2) + 64) & 255] * orx[q] * 8 / 127 / 128; }
            f = fx * 127 / (u32)orx[q]; a = f > 90 ? a * (127 - f) / 37 : a;
            ck_dot(x16 >> 4, y16 >> 4, 0x5A6CA8, a * (u32)(16 - (y16 & 15)) / 16 / 2);
            ck_dot(x16 >> 4, (y16 >> 4) + 1, 0x5A6CA8, a * (u32)(y16 & 15) / 16 / 2);
        }
    }
    hx = 90 + SIN[ah] * 86 / 127; hy = 32 - SIN[(ah + 64) & 255] * 29 / 127;
    mx = 90 + SIN[am] * 64 / 127; my = 32 - SIN[(am + 64) & 255] * 22 / 127;
    sx = 90 + SIN[as & 255] * 42 / 127; sy = 32 - SIN[(as + 64) & 255] * 15 / 127;
    if (hy <= 32) ck_planet(hx, hy, 5, 0xE0913A, 1);      /* the far side of the orbits: behind the digits */
    if (my <= 32) ck_planet(mx, my, 4, 0x3E8ED0, 0);
    if (sy <= 32) ck_planet(sx, sy, 2, 0xE5484D, 0);
    for (i = 0; i < 4; i++) ck_digit(39, (u32)(t[pd[i]] - '0'), dx[i], 32, 0x9FC3FF, 110, 0xF4F8FF);   /* starlit digits, a wide sci-fi face (Michroma) */
    ck_disc(90, 32, 9, 0xFFB347, 60); ck_disc(90, 32, 6, 0xFFD23F, 255); ck_disc(89, 31, 3, 0xFFF4B0, 255);   /* the sun is the colon */
    if (hy > 32) ck_planet(hx, hy, 5, 0xE0913A, 1);       /* the near side: in front */
    if (my > 32) ck_planet(mx, my, 4, 0x3E8ED0, 0);
    if (sy > 32) ck_planet(sx, sy, 2, 0xE5484D, 0);
    { u32 ma = (now / 12) & 255; ck_disc(mx + SIN[ma] * 8 / 127, my - SIN[(ma + 64) & 255] * 4 / 127, 1, 0xD7DEE8, 255); }   /* its moon */
    if (now / 1000 % 23 < 2) {                            /* a comet now and then */
        s32 k, p = (s32)(now % 2000) * 200 / 2000 - 10;
        for (k = 0; k < 14; k++) ck_disc(p - k * 2, 6 + (p - k * 2) / 5, k < 2 ? 2 : 1, 0xE6F7FF, 255 - (u32)k * 17);
    }
}

/* ---- Angel numbers: sacred geometry, and something special at angel times ---- */
/* the angel number in a time ("01:11" -> "111"), its meaning, how big the show is (0 none, 1, 2 for 11:11) */
static u32 ck_angel(const char *t, char *num, const char **mean)
{
    char d[5]; u32 n = 0, k, same = 1, up = 1;
    if (t[0] != '0') d[n++] = t[0];
    d[n++] = t[1]; d[n++] = t[3]; d[n++] = t[4];
    for (k = 0; k < n; k++) num[k] = d[k];
    num[n] = 0;
    for (k = 1; k < n; k++) { if (d[k] != d[0]) same = 0; if (d[k] != d[k - 1] + 1) up = 0; }
    if (n == 4 && d[0] == '1' && same) { *mean = "make a wish"; return 2; }
    if (same) {
        static const char *const M[10] = {"", "new beginnings", "balance", "guidance", "protection", "change", "harmony", "luck", "abundance", "completion"};
        *mean = M[d[0] - '0']; return d[0] != '0';
    }
    if (up && n >= 3) { *mean = "step by step"; return 1; }
    if (n == 4 && d[0] == d[2] && d[1] == d[3]) { *mean = d[0] == '1' && d[1] == '0' ? "awakening" : "trust the timing"; return 1; }
    if (n == 4 && d[0] == d[3] && d[1] == d[2]) { *mean = "a mirror: reflect"; return 1; }
    return 0;
}
static u32 ck_moon_phase(void)                            /* 0-255 through the lunar month, from the keyboard's date */
{
    lv_obj_t *dl = UI_OBJ(UI_BASE, UI_CDATE);
    const char *d = dl ? *(const char **)((u8 *)dl + 32) : 0;
    u32 mo, dy, doy = ck_doy(&mo, &dy), y = 2026, days;
    if (d && d[0] >= '0' && d[0] <= '9') y = (u32)(d[0] - '0') * 1000 + (u32)(d[1] - '0') * 100 + (u32)(d[2] - '0') * 10 + (u32)(d[3] - '0');
    days = (y - 2000) * 36524 / 100 + doy + 360;           /* ~days since the new moon of 2000-01-06 (+ a whole number of months) */
    return (days * 1000 % 29530) * 256 / 29530;
}
static u32 ck_isqrt(u32 v);
static void ck_wu(s32 x0, s32 y0, s32 x1, s32 y1, u32 c, u32 a);
/* a thin circle with a smoothed line (about 1.2 px) */
static void ck_circle_aa(s32 cx, s32 cy, s32 R, u32 c, u32 a)
{
    s32 x, y;
    for (y = -R - 2; y <= R + 2; y++) for (x = -R - 2; x <= R + 2; x++) {
        s32 d = (s32)ck_isqrt((u32)((x * x + y * y) * 256)) - R * 16;
        if (d < 0) d = -d;
        if (d < 18) ck_dot(cx + x, cy + y, c, d <= 6 ? a : a * (u32)(18 - d) / 12);
    }
}
/* a tiny moon in phase ph (0 new .. 128 full .. 255), radius r: only the lit part drawn, a hint of the rest */
static void ck_mphase(s32 cx, s32 cy, s32 r, u32 ph, u32 c)
{
    s32 off = (128 - (s32)(ph < 128 ? 128 - ph : ph - 128)) * (2 * r + 1) / 128, x, y, sx = ph < 128 ? -1 : 1;
    ck_disc(cx, cy, r, c, 30);
    for (y = -r - 1; y <= r + 1; y++) for (x = -r - 1; x <= r + 1; x++) {
        s32 d1 = r * 16 - (s32)ck_isqrt((u32)((x * x + y * y) * 256)), xs = x - sx * off, d2 = (s32)ck_isqrt((u32)((xs * xs + y * y) * 256)) - r * 16, e = d1 < d2 ? d1 : d2;
        if (e > -8) ck_dot(cx + x, cy + y, c, e >= 8 ? 255 : (u32)(e + 8) * 255 / 16);
    }
}
/* a fine four-point star (tarot style): thin rays, a bright heart */
static void ck_tstar(s32 x, s32 y, s32 r, u32 c, u32 a)
{
    s32 k;
    ck_rdot(x, y, 14, c, a);
    for (k = 1; k <= r; k++) { u32 q = a * (u32)(r + 1 - k) / (u32)(r + 1); ck_dot(x + k, y, c, q); ck_dot(x - k, y, c, q); ck_dot(x, y + k, c, q); ck_dot(x, y - k, c, q); }
}
/* Angel numbers, in the style of a celestial tarot deck: gold line art on the dark, the time engraved in Cinzel,
   the moon's phases above it (the real one in the middle), fine stars. At an angel time each kind of number has its
   own show (and its meaning under the time). */
static void ck_spirit(const char *t, char *cap)
{
    static const s32 dx[4] = {21, 62, 118, 159};
    static const u8 pd[4] = {0, 1, 3, 4};
    char num[6]; const char *mean = "";
    u32 now = CK_NOW, show = ck_angel(t, num, &mean), i, k, gold = 0xF2D58A, ph = ck_moon_phase();
    u32 same = num[0] && num[1] == num[0] && num[2] == num[0], n = 0;
    while (num[n]) n++;
    for (k = 0; k < 5; k++) ck_mphase(66 + (s32)k * 12, 5, 3, (ph + 256 - 64 + k * 32) & 255, k == 2 ? 0xFFF1C8 : 0xC9B27A);   /* the moon's phases, today's in the middle */
    for (i = 0; i < 6; i++) {                             /* fine stars, twinkling here and there */
        u32 sd = ck_hash(i * 29 + 5); s32 tw = SIN[(now / 8 + sd) & 255];
        if (tw > 0) ck_tstar(8 + (s32)(sd % 164), 14 + (s32)((sd >> 9) % 44), 2 + (s32)(sd >> 20) % 2, 0xE9DCB8, (u32)tw * 2);
    }
    if (show) {
        s32 rot = (s32)(now / 25);
        if (show == 2 || (same && num[0] == '1')) {       /* 1:11, 11:11: make a wish: shooting stars */
            for (k = 0; k < (show == 2 ? 3u : 1u); k++) {
                u32 q = (now / 8 + k * 97) % 260; s32 sx = (s32)q - 40, sy = 4 + (s32)k * 9 + (s32)q / 8, j;
                for (j = 0; j < 10; j++) ck_rdot(sx - j * 3, sy - j * 3 / 8, 16 - j, 0xFFF1C8, 230 - (u32)j * 22);
            }
        } else if (same && n == 3) {                      /* 2:22 .. 5:55: that many lights orbiting, joined by fine gold lines */
            u32 m = (u32)(num[0] - '0'); s32 px[9], py[9];
            for (k = 0; k < m; k++) { u32 an = (u32)(rot + (s32)(k * 256 / m)) & 255; px[k] = 90 + SIN[an] * 22 / 127; py[k] = 32 - SIN[(an + 64) & 255] * 22 / 127; }
            for (k = 0; k < m; k++) ck_wu(px[k], py[k], px[(k + (m == 5 ? 2 : 1)) % m], py[(k + (m == 5 ? 2 : 1)) % m], gold, m == 2 ? 140 : 110);
            for (k = 0; k < m; k++) { ck_rdot(px[k], py[k], 40, 0xFFF1C8, 90); ck_rdot(px[k], py[k], 20, 0xFFFFFF, 255); }
        } else if (num[1] == num[3] && num[0] == num[2] && n == 4) {   /* 10:10, 12:12: a sunburst */
            for (k = 0; k < 16; k++) { u32 an = (k * 16 + (u32)rot) & 255; ck_wu(90 + SIN[an] * 26 / 127, 32 - SIN[(an + 64) & 255] * 26 / 127, 90 + SIN[an] * 58 / 127, 32 - SIN[(an + 64) & 255] * 30 / 127, gold, 100); }
        } else if (n == 4 && num[0] == num[3] && num[1] == num[2]) {    /* 12:21: a mirror: sparkles mirrored about the colon */
            for (k = 0; k < 5; k++) { u32 sd = ck_hash(k * 7 + 3); s32 sx = 8 + (s32)(sd % 70), sy = 10 + (s32)((sd >> 8) % 44), tw = SIN[(now / 6 + sd) & 255];
                if (tw > 0) { ck_tstar(sx, sy, 3, 0xFFF1C8, (u32)tw * 2); ck_tstar(180 - sx, sy, 3, 0xFFF1C8, (u32)tw * 2); } }
        } else {                                          /* 12:34: step by step: stars climbing over the digits */
            for (k = 0; k < 4; k++) { u32 on = (now / 300 + 4 - k) % 5; if (on) ck_tstar(dx[k] + 12, 46 - (s32)k * 9, 4, 0xFFF1C8, on * 60); }
        }
    }
    for (i = 0; i < 4; i++) ck_digit(41, (u32)(t[pd[i]] - '0'), dx[i], 33, show ? 0xFFC94A : gold, show ? 150 : 70, show ? 0xFFE9A0 : 0xF6DFA0);   /* engraved gold (brighter at an angel time) */
    ck_tstar(90, 25, 3, gold, 255); ck_tstar(90, 41, 3, gold, 255);   /* the colon: two little stars */
    if (cap) {                                            /* the caption: "222 - balance" */
        u32 n = 0;
        cap[0] = 0;
        if (show) { for (k = 0; num[k] && n < 6; k++) cap[n++] = num[k]; cap[n++] = ' '; cap[n++] = '-'; cap[n++] = ' '; for (k = 0; mean[k] && n < 22; k++) cap[n++] = mean[k]; cap[n] = 0; }
    }
}


/* ---- Balloons: foil number balloons on curly ribbons ---- */
static void ck_balloon(u32 d, s32 x, s32 y, u32 i, u32 now)
{
    s32 k, px = x, py = y + 21;
    for (k = 0; k < 40; k++) {                            /* the ribbon, curling down off the page */
        s32 nx = x + SIN[(k * 22 + now / 8 + i * 50) & 255] / 42, ny = y + 21 + k;
        ck_wu(px, py, nx, ny, 0xD9D9E3, 200); px = nx; py = ny;
    }
    ck_disc(x, y + 21, 2, 0x8C8C99, 255);                 /* the knot */
    NW->trip_font = 43;                                   /* (Titan One: chunky and round, like number balloons) */
    ck_trip(d, x, y, now / 60, i, 6);
    NW->trip_font = 0;
}
static void ck_balloons(const char *t)
{
    static const s32 dx[4] = {21, 62, 118, 159};
    static const u8 pd[4] = {0, 1, 3, 4};
    u32 now = CK_NOW, i;
    for (i = 0; i < 4; i++) {
        u32 d = (u32)(t[pd[i]] - '0') + 1, e;
        s32 x = dx[i] + SIN[(now / 14 + i * 70) & 255] / 60, y = 29 + SIN[(now / 11 + i * 97) & 255] / 45;
        if (NW->bal_d[i] != d) { NW->bal_old[i] = NW->bal_d[i]; NW->bal_d[i] = (u8)d; NW->bal_at[i] = UPTIME_MS; }
        e = NW->clk_still ? 99999 : UPTIME_MS - NW->bal_at[i];
        if (e < 1800) {                                   /* a change: the old one floats up and away, the new one rises in */
            if (NW->bal_old[i]) ck_balloon(NW->bal_old[i] - 1u, x + (s32)e / 120, y - (s32)e / 18, i, now);
            ck_balloon(d - 1, x, y + 70 - (s32)e * 70 / 1800, i, now);
        } else ck_balloon(d - 1, x, y, i, now);
    }
    for (i = 0; i < 2; i++) { s32 y = i ? 39 : 23; ck_disc(90, y, 4, 0x8A8E96, 255); ck_disc(90, y, 3, 0xD8DCE4, 255); ck_disc(89, y - 1, 1, 0xFFFFFF, 255); }   /* the colon: two little silver balls */
}

/* ---- Neon sign: bent glass tubes ---- */
static void ck_tube(u32 g, s32 cx, s32 cy, u32 c, u32 a)   /* a smooth pre-drawn tube (fonts 24-26; g 10 = the heart) at brightness a */
{
    u32 tc = mix_rgb(0x3A3A3A, c, a), k, k0, k1, start = 1;
    ck_digit(26, g, cx, cy, 0x2A2A2E, 0, 0);               /* the painted-out jumps */
    ck_digit(24, g, cx, cy, tc, a > 30 ? a : 0, tc);      /* the glass, and its glow (a full bloom) */
    if (a > 120) ck_digit(25, g, cx, cy, mix_rgb(c, 0xFFFFFF, 190 * a / 255), 0, 0);   /* the white-hot core */
    if (g > 9) return;
    k0 = NEON_OFF[g]; k1 = NEON_OFF[g + 1];
    for (k = k0; k < k1; k += 2) {                        /* electrodes where each stroke starts and ends */
        if (NEON_PTS[k] == 127) { start = 1; continue; }
        if (start || k + 2 >= k1 || NEON_PTS[k + 2] == 127) ck_rect(cx + NEON_PTS[k] - 1, cy + NEON_PTS[k + 1] - 1, 3, 3, 1, 0x9A9AA2, 255);
        start = 0;
    }
}
static void ck_neonsign(const char *t)
{
    static const u32 RAINBOW[4] = {0xFF3B2F, 0xFF3B2F, 0x3FA9FF, 0x3FA9FF};   /* a real bar sign: neon red for the hours, argon blue for the minutes */
    static const s32 dx[4] = {21, 62, 118, 159};
    static const u8 pd[4] = {0, 1, 3, 4};
    u32 now = CK_NOW, i, hum = 225 + (u32)(SIN[(now / 7) & 255] + 127) / 9;
    if (UPTIME_MS - NW->neo_seen > 1500) NW->neo_on = now;      /* switched on (again): warm up */
    NW->neo_seen = UPTIME_MS;
    for (i = 0; i < 4; i++) {
        u32 d = (u32)(t[pd[i]] - '0') + 1, c = RAINBOW[i], a = hum, e, h = ck_hash(now / 70 + i * 13);
        s32 x = dx[i];
        if (NW->neo_d[i] != d) { NW->neo_old[i] = NW->neo_d[i]; NW->neo_d[i] = (u8)d; NW->neo_at[i] = UPTIME_MS; }
        e = NW->clk_still ? 99999 : UPTIME_MS - NW->neo_at[i];
        ck_rect(x - 2, 9, 4, 3, 1, 0x5A5A60, 255); ck_rect(x - 2, 52, 4, 3, 1, 0x5A5A60, 255);   /* clips */
        if (NW->clk_still) ;
        else if (now - NW->neo_on < 1800 && h % 1800 > now - NW->neo_on) a = h & 1 ? 40 : 0;   /* warming up: stutters, then catches */
        else if (ck_hash(now / 90 + i * 31) % 211 == 0) a = 50;                              /* now and then a flicker */
        else if (i == (now / 23000) % 4 && (now % 23000) < 2200 && (ck_hash(now / 60) & 3) == 0) a = 25 + (ck_hash(now / 40) & 63);   /* a tired tube, sputtering */
        else a = a * (230 + (ck_hash(i * 77 + 5) & 25)) / 255;                                   /* no two tubes quite as bright */
        if (e < 700) {                                    /* a change: the old tube dims, the new one sparks on */
            if (NW->neo_old[i] && e < 350) ck_tube(NW->neo_old[i] - 1u, x, 31, c, 220 - e * 220 / 350);
            a = e < 350 ? 0 : (h & 1 ? a : 60);
        }
        ck_disc(x, 31, 20, c, a / 34);                    /* light spilling on the page */
        ck_tube(d - 1, x, 31, c, a);
        {   /* grime: a few dark smudges on the glass */
            u32 g = d - 1, k0 = NEON_OFF[g], k1 = NEON_OFF[g + 1], k;
            for (k = k0; k < k1; k += 2) if (NEON_PTS[k] != 127 && (ck_hash(k * 13 + d) % 5) == 0) ck_rdot(x + NEON_PTS[k], 31 + NEON_PTS[k + 1], 18, 0x1A120E, 120);
        }
    }
    {   /* gritty: the slack wires between the letters, the colon's two little tube dots */
        s32 k, j;
        for (k = 0; k < 3; k++) for (j = 0; j < 12; j++) {
            s32 xa = dx[k] + 6 + (dx[k + 1] - dx[k] - 12) * j / 12, xb = dx[k] + 6 + (dx[k + 1] - dx[k] - 12) * (j + 1) / 12;
            s32 ya = 55 + (6 - (j - 6) * (j - 6) / 6), yb = 55 + (6 - (j + 1 - 6) * (j + 1 - 6) / 6);
            ck_wu(xa, ya, xb, yb, 0x46464C, 220);
        }
        for (k = 0; k < 2; k++) { s32 y = k ? 39 : 23; ck_disc(90, y, 6, 0xFF3B2F, hum / 6); ck_disc(90, y, 2, 0xFF7A6A, 255); ck_dot(90, y, 0xFFE0D8, 255); }
    }
}

/* ---- Stained glass ---- */
static void ck_stained(const char *t)
{
    static const s32 dx[4] = {21, 62, 118, 159};
    static const u8 pd[4] = {0, 1, 3, 4};
    static const u32 jewel[4] = {0xC0172E, 0x1F4FC4, 0xE8A21C, 0x14915A};
    u32 now = CK_NOW, i, ph = now / 200;
    for (i = 0; i < 8; i++) {                             /* flecks of coloured light falling below the window */
        u32 sd = ck_hash(i * 13 + 2);
        s32 fx = 6 + (s32)(sd % 168) + SIN[(now / 30 + sd) & 255] / 40, fy = 56 + (s32)((sd >> 9) % 7);
        ck_disc(fx, fy, 1, mix_rgb(jewel[i & 3], 0xFFFFFF, 90), 120 + (u32)(SIN[(now / 8 + sd) & 255] + 127) / 3);
    }
    NW->trip_font = 45;                                   /* gothic blackletter (Pirata One), like a cathedral window's lettering */
    for (i = 0; i < 4; i++) ck_trip((u32)(t[pd[i]] - '0'), dx[i], 31, ph, i, 5);
    NW->trip_font = 0;
    {   /* the colon: a little rose window, its petals glowing in turn */
        u32 k;
        ck_disc(90, 31, 10, 0x2E2E33, 255);
        for (k = 0; k < 8; k++) {
            u32 lit = (now / 300 + k) % 8 == 0 ? 120 : 0;
            ck_disc(90 + SIN[(k * 32) & 255] * 6 / 127, 31 - SIN[(k * 32 + 64) & 255] * 6 / 127, 2, mix_rgb(jewel[k & 3], 0xFFFFFF, 40 + lit), 255);
        }
        ck_disc(90, 31, 2, 0xFFE9A8, 255);
    }
}

/* ---- Kawaii gamer: pastel bubble digits under a cat-ear headset ---- */
static void ck_heart(s32 x, s32 y, u32 c)                 /* a 7x6 pixel heart */
{
    static const u8 H[6] = {0x36, 0x7F, 0x7F, 0x3E, 0x1C, 0x08};
    s32 r, k;
    for (r = 0; r < 6; r++) for (k = 0; k < 7; k++) if (H[r] >> (6 - k) & 1) ck_dot(x + k, y + r, c, 255);
}
static void ck_tri_aa(s32 ax, s32 ay, s32 bx, s32 by, s32 cx, s32 cy, u32 c, u32 a);
static void ck_twinkle(s32 x, s32 y, s32 r, u32 b);
/* a smooth heart, about 2r wide, centred on x, its top lobes at y */
static void ck_heart_aa(s32 x, s32 y, s32 r, u32 c, u32 a)
{
    ck_disc(x - r / 2 - 1, y, r / 2 + 1, c, a); ck_disc(x + r / 2 + 1, y, r / 2 + 1, c, a);
    ck_tri_aa(x - r - 1, y + 1, x + r + 1, y + 1, x, y + r + 2, c, a);
}
/* Kawaii gamer: squishy pastel digits with a glossy top and blushing cheeks, hopping in turn; controller buttons for the
   colon; little hearts float up off them now and then and sparkles twinkle round. Nothing frames the time. */
static void ck_kawaii(const char *t)
{
    static const s32 dx[4] = {21, 62, 118, 159};
    static const u8 pd[4] = {0, 1, 3, 4};
    static const u32 hc[3] = {0xFF6FB5, 0xB9A2FF, 0x6FE3FF};
    u32 now = CK_NOW, i;
    for (i = 0; i < 4; i++) {
        u32 d = (u32)(t[pd[i]] - '0');
        s32 y = 32 + (((now / 400 + i) & 3) == 0 ? -2 : 0);   /* a little hop, taking turns */
        { s32 q; for (q = 0; q < 8; q++) ck_digit(47, d, dx[i] + (q < 3 ? -2 : q > 4 ? 2 : 0) + (q == 3 ? -2 : q == 4 ? 2 : 0) * 0, y + (q % 3 == 0 ? -2 : q % 3 == 2 ? 2 : 0), 0xFFFFFF, 0, 0); }   /* a thick white sticker edge */
        NW->trip_font = 47;                               /* (Mochiy Pop One: round and cute) */
        ck_trip(d, dx[i], y, 0, i, 7);
        NW->trip_font = 0;
        if (d != 1) { ck_disc(dx[i] - 8, y + 9, 2, 0xFF6FB5, 130); ck_disc(dx[i] + 8, y + 9, 2, 0xFF6FB5, 130); }   /* blush (a 1 has no cheeks) */
    }
    for (i = 0; i < 3; i++) {                             /* hearts floating up up off a digit, swaying, fading */
        u32 per = 4200 + i * 900, tt = (now + i * 1500) % per, lap = (now + i * 1500) / per, hs = ck_hash(i * 13 + lap * 7);
        s32 x = dx[hs % 4] + (s32)((hs >> 5) % 13) - 6 + SIN[(tt / 8 + i * 70) & 255] / 40, y = 22 - (s32)(tt * 22 / per);
        u32 a = tt < 500 ? tt * 255 / 500 : tt > per - 1400 ? (per - tt) * 255 / 1400 : 255;
        ck_heart_aa(x, y, 4, 0xFFFFFF, a); ck_heart_aa(x, y + 1, 3, hc[i], a);   /* white-edged, like a sticker */
    }
    ck_disc(90, 24, 3, 0x6FE3FF, 255); ck_dot(89, 23, 0xFFFFFF, 255);   /* the colon: two controller buttons */
    ck_disc(90, 40, 3, 0xFF6FB5, 255); ck_dot(89, 39, 0xFFFFFF, 255);
    for (i = 0; i < 5; i++) {                             /* sparkles, one at a time here and there */
        u32 per = 1700 + i * 230, tt = (now + i * 610) % per, hs = ck_hash(i * 31 + (now + i * 610) / per);
        if (tt < 700) ck_twinkle(10 + (s32)(hs % 160), 4 + (s32)((hs >> 8) % 56), 3, tt < 350 ? tt * 255 / 350 : (700 - tt) * 255 / 350);
    }
}

/* ---- Cat clock: a retro black cat between the hours and minutes, eyes and tail ticking side to side ---- */
static void ck_tri(s32 x0, s32 y0, s32 x1, s32 y1, s32 x2, s32 y2, u32 c)   /* a filled triangle (lines fanned from a corner) */
{
    s32 k;
    for (k = 0; k <= 16; k++) ck_seg(x0, y0, x1 + (x2 - x1) * k / 16, y1 + (y2 - y1) * k / 16, c, 255);
}
static void ck_wu(s32 x0, s32 y0, s32 x1, s32 y1, u32 c, u32 a);
/* Doodle: one digit as if drawn in a notebook with felt pens: a white marker outline round the shape, the inside filled
   with diagonal hatching in a colour, all a touch shaky and "boiling" (the drawing shifts a little a few times a second,
   like hand-drawn animation). */
static void ck_doodle(u32 d, s32 cx, s32 cy, u32 boil, u32 idx, u32 fill)
{
    static const u32 ink[4] = {0xFF8FBA, 0xFFD666, 0x7EE8BE, 0x8FC9FF};
    u32 w = CLK_FW[7], h = CLK_FH[7], W = w + 2 * CK_PAD, H = h + 2 * CK_PAD, i, j, hs = ck_hash(boil * 7 + idx * 131);
    u8 *m = NW->clk_tmp, *pad = m + w * h, *bl = pad + W * H, *t2 = bl + W * H;
    s32 x0 = cx - (s32)W / 2, y0 = cy - (s32)H / 2 + (s32)(hs >> 8) % 3 - 1, ox, oy, jx = (s32)(hs % 25) - 12;   /* the boil: a shake, in 16ths */
    ck_glyph(7, d, m);
    for (i = 0; i < W * H; i++) pad[i] = 0;
    for (j = 0; j < h; j++) for (i = 0; i < w; i++) pad[(j + CK_PAD) * W + i + CK_PAD] = m[j * w + i];
    ck_blur(pad, bl, t2, W, H, 1);
    for (oy = 0; oy < (s32)H; oy++) for (ox = 0; ox < (s32)W; ox++) {
        s32 sh = jx + SIN[(oy * 7 + boil * 40 + idx * 60) & 255] / 16, whole = sh >= 0 ? sh / 16 : -((15 - sh) / 16), fr = sh - whole * 16, a0 = ox + whole, a1 = a0 + 1;
        u32 v0 = a0 >= 0 && a0 < (s32)W ? bl[oy * W + a0] : 0, v1 = a1 >= 0 && a1 < (s32)W ? bl[oy * W + a1] : 0;
        u32 v = (v0 * (u32)(16 - fr) + v1 * (u32)fr) / 16, up, dn, ring, in;
        if (v < 25) continue;
        up = v >= 75 ? 255 : (v - 25) * 255 / 50;                     /* the outer edge of the marker line */
        dn = v <= 170 ? 255 : v >= 220 ? 0 : (220 - v) * 255 / 50;    /* its inner edge */
        ring = up < dn ? up : dn;
        in = v <= 170 ? 0 : v >= 220 ? 255 : (v - 170) * 255 / 50;    /* inside the line: the hatching */
        if (in && (u32)(ox + oy) * 255 / (W + H) <= fill) {   /* (a new digit: the hatching is scribbled in from the top left) */
            u32 u = (u32)((ox + oy + 400) * 16 + jx) % 72, dd = u < 36 ? u : 72 - u;   /* a diagonal stroke every 4.5 px */
            if (dd < 20) ck_dot(x0 + ox, y0 + oy, ink[idx & 3], dd < 10 ? in : in * (20 - dd) / 10);
        }
        if (ring) ck_dot(x0 + ox, y0 + oy, 0xF5F0E1, ring);
    }
}
/* a little hand-drawn star (outline), shaky */
static void ck_dstar(s32 x, s32 y, s32 r, u32 c, u32 boil)
{
    s32 px[5], py[5], k, j = (s32)(ck_hash(boil * 3 + (u32)x) % 3) - 1;
    for (k = 0; k < 5; k++) { px[k] = x + SIN[(k * 51 + j * 3) & 255] * r / 127; py[k] = y - SIN[(k * 51 + 64 + j * 3) & 255] * r / 127; }
    for (k = 0; k < 5; k++) ck_wu(px[k], py[k], px[(k + 2) % 5], py[(k + 2) % 5], c, 255);
}
static void ck_doodles(const char *t)
{
    static const s32 dx[4] = {21, 61, 119, 159}, dy[4] = {31, 33, 31, 33};
    static const u8 pd[4] = {0, 1, 3, 4};
    u32 boil = CK_NOW / 240, i, k, now = CK_NOW;
    for (i = 0; i < 4; i++) {
        u32 d = (u32)(t[pd[i]] - '0'), e, fill;
        if (NW->dd_d[i] != d + 1) { NW->dd_at[i] = NW->dd_d[i] ? UPTIME_MS : UPTIME_MS - 9999; NW->dd_d[i] = (u8)(d + 1); }
        e = NW->clk_still ? 9999 : UPTIME_MS - NW->dd_at[i];
        fill = e >= 1200 ? 255 : e * 255 / 1200;
        ck_doodle(d, dx[i], dy[i] + (e < 1200 ? 0 : 0), boil, i, fill);
    }
    {   /* a little doodle buddy walking along the tops of the digits, to and fro, looking where it's going */
        u32 q = now / 45 % 320, dir = q < 160;
        s32 bx = 12 + (s32)(dir ? q : 319 - q), by = 6 + ((now / 160) & 1), lg = (now / 160) & 1 ? 2 : -2, o = dir ? 1 : -1;
        if (bx > 78 && bx < 102) by -= 4 - ((bx - 90) * (bx - 90)) / 36;   /* a hop over the colon */
        ck_disc(bx, by, 6, 0xFFE3EE, 255); ck_circle_aa(bx, by, 6, 0xF5F0E1, 255);   /* its round head, a pale pink face */
        ck_rdot(bx + o, by - 1, 18, 0x2A2A30, 255); ck_rdot(bx + 4 * o, by - 1, 18, 0x2A2A30, 255);   /* eyes, looking ahead */
        ck_dot(bx + 2 * o, by + 3, 0xE0457B, 255); ck_dot(bx + 3 * o, by + 3, 0xE0457B, 255); ck_dot(bx + o, by + 2, 0xE0457B, 200); ck_dot(bx + 4 * o, by + 2, 0xE0457B, 200);   /* a smile */
        ck_wu(bx - 2, by + 6, bx - 2 - lg, by + 10, 0xF5F0E1, 255); ck_wu(bx + 2, by + 6, bx + 2 + lg, by + 10, 0xF5F0E1, 255);   /* legs, walking */
    }
    for (k = 0; k < 2; k++) {                             /* the colon: two scribbled rings */
        s32 cy = k ? 40 : 24, q;
        for (q = 0; q < 9; q++) {
            u32 a0 = (u32)q * 32 + boil * 5, a1 = a0 + 34;
            ck_wu(90 + SIN[a0 & 255] * 3 / 127, cy - SIN[(a0 + 64) & 255] * 3 / 127, 90 + SIN[a1 & 255] * 3 / 127, cy - SIN[(a1 + 64) & 255] * 3 / 127, 0xF5F0E1, 255);
        }
    }
    ck_dstar(dx[3] + 15, 7, 5, 0xFFD666, boil);          /* doodles in the margins of the time */
    ck_dstar(dx[0] - 14, 52, 3, 0xFF8FBA, boil + 1);
}
static u32 ck_isqrt(u32 v);
/* a filled convex polygon (n <= 6 corners, any winding) with smoothed edges */
static void ck_poly_aa(const s32 *X, const s32 *Y, u32 n, u32 c, u32 a)
{
    s32 nx[6], ny[6], ln[6], x, y, k, x0 = X[0], x1 = X[0], y0 = Y[0], y1 = Y[0], area = 0, sg;
    for (k = 0; k < (s32)n; k++) { s32 q = (k + 1) % (s32)n; area += X[k] * Y[q] - X[q] * Y[k]; }
    sg = area < 0 ? -1 : 1;
    for (k = 0; k < (s32)n; k++) {
        s32 q = (k + 1) % (s32)n;
        nx[k] = -(Y[q] - Y[k]) * sg; ny[k] = (X[q] - X[k]) * sg; ln[k] = (s32)ck_isqrt((u32)(nx[k] * nx[k] + ny[k] * ny[k]));
        if (!ln[k]) ln[k] = 1;
        if (X[k] < x0) x0 = X[k]; if (X[k] > x1) x1 = X[k]; if (Y[k] < y0) y0 = Y[k]; if (Y[k] > y1) y1 = Y[k];
    }
    for (y = y0 - 1; y <= y1 + 1; y++) for (x = x0 - 1; x <= x1 + 1; x++) {
        s32 mn = 9999;
        for (k = 0; k < (s32)n; k++) { s32 d = ((x - X[k]) * nx[k] + (y - Y[k]) * ny[k]) * 16 / ln[k]; if (d < mn) mn = d; }
        if (mn > -8) ck_dot(x, y, c, mn >= 8 ? a : a * (u32)(mn + 8) / 16);
    }
}
/* one seven-segment digit as on a microwave / stove / VCR display (a vacuum fluorescent display): slanted, pointed
   segments with small gaps; lit ones blue-green with a bloom, the unlit ones faintly there. Top-left x y. */
static void ck_seg7(s32 x, s32 y, u32 mask, u32 lit, u32 ghost)
{
    static const u8 SEGS[7][3] = {{0, 3, 0}, {1, 1, 0}, {1, 1, 1}, {0, 3, 2}, {1, 0, 1}, {1, 0, 0}, {0, 3, 1}};   /* a..g: vertical?, x side, part */
    const s32 W = 26, H = 46, t = 6, g = 1;
    u32 k, pass;
    for (pass = 0; pass < 2; pass++) for (k = 0; k < 7; k++) {
        s32 X[6], Y[6], j, on = (mask >> k) & 1, e = pass ? 0 : 2;
        if (!pass && !on) continue;                       /* the bloom: only lit segments, a little bigger */
        if (!SEGS[k][0]) {                                /* a, g, d: across */
            s32 yc = SEGS[k][2] == 0 ? t / 2 : SEGS[k][2] == 1 ? H / 2 : H - t / 2, xa = t / 2 + g, xb = W - t / 2 - g;
            X[0] = xa - e; Y[0] = yc; X[1] = xa + t / 2; Y[1] = yc - t / 2 - e; X[2] = xb - t / 2; Y[2] = yc - t / 2 - e;
            X[3] = xb + e; Y[3] = yc; X[4] = xb - t / 2; Y[4] = yc + t / 2 + e; X[5] = xa + t / 2; Y[5] = yc + t / 2 + e;
        } else {                                          /* b, c, e, f: up and down */
            s32 xc = SEGS[k][1] ? W - t / 2 : t / 2, ya = SEGS[k][2] ? H / 2 + g : t / 2 + g, yb = SEGS[k][2] ? H - t / 2 - g : H / 2 - g;
            X[0] = xc; Y[0] = ya - e; X[1] = xc + t / 2 + e; Y[1] = ya + t / 2; X[2] = xc + t / 2 + e; Y[2] = yb - t / 2;
            X[3] = xc; Y[3] = yb + e; X[4] = xc - t / 2 - e; Y[4] = yb - t / 2; X[5] = xc - t / 2 - e; Y[5] = ya + t / 2;
        }
        for (j = 0; j < 6; j++) { X[j] += x + (H - Y[j]) * 3 / 16; Y[j] += y; }   /* the slant */
        ck_poly_aa(X, Y, 6, on ? lit : ghost, pass ? 255 : 60);
    }
}
static void ck_vfd(const char *t)
{
    static const u8 SEG7[10] = {0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F};
    static const s32 dx[4] = {6, 42, 104, 140};
    static const u8 pd[4] = {0, 1, 3, 4};
    u32 i, on = CK_NOW % 1000 < 500;
    s32 x;
    for (x = 4; x < 176; x++) {                           /* the display's filament wires, very faint, fading at their ends */
        u32 fa = x < 20 ? (u32)(x - 4) * 2 : x > 160 ? (u32)(176 - x) * 2 : 32;
        ck_dot(x, 21, 0x9AFFE8, fa); ck_dot(x, 41, 0x9AFFE8, fa);
    }
    for (i = 0; i < 4; i++) {
        u32 d = (u32)(t[pd[i]] - '0');
        ck_seg7(dx[i], 9, (i == 0 && d == 0) ? 0 : SEG7[d % 10], 0x46F5C8, 0x163A34);   /* (a leading 0 stays dark, like the real thing) */
    }
    {   /* the colon: two slanted squares, blinking every second */
        s32 X[4], Y[4], k, j;
        for (k = 0; k < 2; k++) {
            s32 cy = k ? 40 : 24, cx = 90 + (55 - cy) * 3 / 16;
            X[0] = cx - 2; Y[0] = cy - 3; X[1] = cx + 3; Y[1] = cy - 3; X[2] = cx + 2; Y[2] = cy + 3; X[3] = cx - 3; Y[3] = cy + 3;
            if (on) { s32 X2[4], Y2[4]; for (j = 0; j < 4; j++) { X2[j] = X[j] + (X[j] < cx ? -2 : 2); Y2[j] = Y[j] + (Y[j] < cy ? -2 : 2); } ck_poly_aa(X2, Y2, 4, 0x46F5C8, 60); }
            ck_poly_aa(X, Y, 4, on ? 0x46F5C8 : 0x163A34, 255);
        }
    }
}
static void ck_tri_aa(s32 ax, s32 ay, s32 bx, s32 by, s32 cx, s32 cy, u32 c, u32 a)
{
    s32 X[3] = {ax, bx, cx}, Y[3] = {ay, by, cy};
    ck_poly_aa(X, Y, 3, c, a);
}
/* a one-pixel line with smoothed steps (Wu) */
static void ck_wu(s32 x0, s32 y0, s32 x1, s32 y1, u32 c, u32 a)
{
    s32 dx = x1 - x0, dy = y1 - y0, k, n = (dx < 0 ? -dx : dx) > (dy < 0 ? -dy : dy) ? (dx < 0 ? -dx : dx) : (dy < 0 ? -dy : dy);
    if (!n) { ck_dot(x0, y0, c, a); return; }
    for (k = 0; k <= n; k++) {
        if ((dx < 0 ? -dx : dx) >= (dy < 0 ? -dy : dy)) {
            s32 x = x0 + dx * k / n, y16 = y0 * 16 + dy * 16 * k / n, f = y16 & 15;
            ck_dot(x, y16 >> 4, c, a * (u32)(16 - f) / 16); ck_dot(x, (y16 >> 4) + 1, c, a * (u32)f / 16);
        } else {
            s32 y = y0 + dy * k / n, x16 = x0 * 16 + dx * 16 * k / n, f = x16 & 15;
            ck_dot(x16 >> 4, y, c, a * (u32)(16 - f) / 16); ck_dot((x16 >> 4) + 1, y, c, a * (u32)f / 16);
        }
    }
}
/* Cat clock: a little black cat sits between the hours and the minutes; its tail swings like a pendulum and its big eyes
   glance from side to side in time; its belly buttons are the colon. Cream digits with a soft pink shadow. */
static void ck_cat(const char *t)
{
    static const s32 dx[4] = {17, 53, 127, 163};
    static const u8 pd[4] = {0, 1, 3, 4};
    u32 now = CK_NOW, i, ph = (now % 2000) * 256 / 2000;
    s32 sw = SIN[ph], tail = 128 + sw * 30 / 127, look = sw * 2 / 127, k;
    const u32 fur = 0x16161A, rim = 0x6A6A78;
    for (i = 0; i < 4; i++) {                             /* 50s diner: cherry-red script with a chrome edge, a turquoise shadow */
        u32 d = (u32)(t[pd[i]] - '0');
        ck_digit(49, d, dx[i] + 3, 35, 0x2EC4B6, 0, 0);
        ck_digit(49, d, dx[i] - 1, 32, 0xF4F4F8, 0, 0); ck_digit(49, d, dx[i] + 1, 32, 0xF4F4F8, 0, 0); ck_digit(49, d, dx[i], 31, 0xF4F4F8, 0, 0); ck_digit(49, d, dx[i], 33, 0xF4F4F8, 0, 0);
        ck_digit(49, d, dx[i], 32, 0xE0283A, 0, 0);
    }
    for (i = 0; i < 3; i++) {                             /* atomic-age starbursts, twinkling */
        static const s32 sx[3] = {38, 146, 112}, sy[3] = {6, 7, 58};
        s32 tw = SIN[(now / 7 + i * 85) & 255], r = 4 + (tw > 0 ? tw / 30 : 0), k;
        for (k = 0; k < 8; k++) { u32 an = (u32)k * 32 + now / 40; s32 rr = k & 1 ? r / 2 : r; ck_wu(sx[i], sy[i], sx[i] + SIN[an & 255] * rr / 127, sy[i] - SIN[(an + 64) & 255] * rr / 127, k & 1 ? 0x2EC4B6 : 0xF5C542, 230); }
    }
    for (k = 0; k < 2; k++) {                             /* a soft grey rim (so black fur shows on the dark page), then the fur */
        u32 c = k ? fur : rim; s32 o = k ? 0 : 1;
        ck_hand(90, 49, (u32)tail & 255, 12, 2 + o, c);
        ck_disc(90 + SIN[tail & 255] * 13 / 127, 49 - SIN[(tail + 64) & 255] * 13 / 127, 3 + o, c, 255);   /* the tail */
        ck_rect(80 - o, 24 - o, 20 + 2 * o, 28 + 2 * o, 9, c, 255);                                          /* body */
        ck_tri_aa(78 - o, 1 - o, 81, 12, 88 + o, 6, c, 255); ck_tri_aa(102 + o, 1 - o, 99, 12, 92 - o, 6, c, 255);   /* ears */
        ck_disc(90, 14, 11 + o, c, 255);                                                                       /* head */
    }
    ck_tri_aa(80, 4, 82, 10, 85, 7, 0xF29BB0, 255); ck_tri_aa(100, 4, 98, 10, 95, 7, 0xF29BB0, 255);   /* pink inside the ears */
    ck_rect(82, 8, 7, 9, 3, 0xFFFFFF, 255); ck_rect(91, 8, 7, 9, 3, 0xFFFFFF, 255);                  /* big eyes */
    ck_disc(85 + look, 13, 2, 0x101010, 255); ck_disc(94 + look, 13, 2, 0x101010, 255);              /* glancing with the tail */
    ck_dot(84 + look, 12, 0xFFFFFF, 200); ck_dot(93 + look, 12, 0xFFFFFF, 200);
    ck_tri_aa(88, 18, 92, 18, 90, 20, 0xF27E9C, 255);                                                /* nose */
    ck_wu(88, 21, 90, 22, 0xC8C8C8, 200); ck_wu(90, 22, 92, 21, 0xC8C8C8, 200);                    /* mouth */
    ck_wu(73, 17, 83, 19, 0xD8D8D8, 170); ck_wu(73, 22, 83, 21, 0xD8D8D8, 170);                    /* whiskers */
    ck_wu(97, 19, 107, 17, 0xD8D8D8, 170); ck_wu(97, 21, 107, 22, 0xD8D8D8, 170);
    ck_tri_aa(83, 24, 83, 30, 90, 27, 0xE0283A, 255); ck_tri_aa(97, 24, 97, 30, 90, 27, 0xE0283A, 255); ck_rdot(90, 27, 22, 0xB01E2E, 255);   /* a red bow tie */
    ck_rect(84, 32, 12, 16, 6, 0xF2F2F2, 255);                                                     /* belly, its buttons the colon */
    ck_disc(90, 36, 2, fur, 255); ck_disc(90, 43, 2, fur, 255);
    ck_disc(85, 51, 3, 0xF2F2F2, 255); ck_disc(95, 51, 3, 0xF2F2F2, 255);                          /* paws */
}

/* ---- the eras: each its own display font and its own motion ---- */
static void ck_daisy(s32 x, s32 y, s32 r, u32 petal, u32 mid, u32 spin)
{
    u32 k;
    for (k = 0; k < 8; k++) ck_disc(x + SIN[(k * 32 + spin) & 255] * r / 127, y - SIN[(k * 32 + spin + 64) & 255] * r / 127, r / 2 + 1, petal, 255);
    ck_disc(x, y, r / 2 + 1, mid, 255);
}
static u32 ck_isqrt(u32 v) { u32 r = 0, b = 1u << 30; while (b > v) b >>= 2; while (b) { if (v >= r + b) { v -= r + b; r = (r >> 1) + b; } else r >>= 1; b >>= 2; } return r; }
/* 60s: one swollen groovy digit, Peter Max style: a rainbow of bands from its own colour at the rim to sunny cream at the
   heart, a soft plum outline. It sways like jelly: each row is shifted by a fraction of a pixel and the coverage
   blended, so the edges stay smooth (no steps). Painted straight onto the page, no box behind it. */
static void ck_groovy(u32 d, s32 cx, s32 cy, u32 ph, u32 idx)
{
    static const u32 rim[4] = {0xFF3D9A, 0xFF7A1A, 0x22C7A9, 0x9B5CFF}, mid[4] = {0xFF9A3D, 0xFFC93D, 0xB8E04A, 0xFF6FB5};
    u32 w = CLK_FW[17], h = CLK_FH[17], W = w + 2 * CK_PAD, H = h + 2 * CK_PAD, i, j;
    u8 *m = NW->clk_tmp, *pad = m + w * h, *bl = pad + W * H, *t2 = bl + W * H;
    s32 x0 = cx - (s32)W / 2, y0 = cy - (s32)H / 2, ox, oy;
    ck_glyph(17, d, m);
    for (i = 0; i < W * H; i++) pad[i] = 0;
    for (j = 0; j < h; j++) for (i = 0; i < w; i++) pad[(j + CK_PAD) * W + i + CK_PAD] = m[j * w + i];
    ck_blur(pad, bl, t2, W, H, 2);
    for (oy = 0; oy < (s32)H; oy++) {
        s32 sh = SIN[(oy * 5 + ph * 6 + idx * 64) & 255] * 24 / 127;   /* the sway, 16ths of a pixel (up to 1.5 px) */
        s32 whole = sh >= 0 ? sh / 16 : -((15 - sh) / 16), fr = sh - whole * 16;
        for (ox = 0; ox < (s32)W; ox++) {
            s32 a0 = ox + whole, a1 = a0 + 1;
            u32 c0 = a0 >= 0 && a0 < (s32)W ? pad[oy * W + a0] : 0, c1 = a1 >= 0 && a1 < (s32)W ? pad[oy * W + a1] : 0;
            u32 v0 = a0 >= 0 && a0 < (s32)W ? bl[oy * W + a0] : 0, v1 = a1 >= 0 && a1 < (s32)W ? bl[oy * W + a1] : 0;
            u32 core = (c0 * (u32)(16 - fr) + c1 * (u32)fr) / 16, v = (v0 * (u32)(16 - fr) + v1 * (u32)fr) / 16, a, c;
            if (v > 14) {                                 /* the outline: a soft plum halo, its outer edge faded out */
                a = v >= 60 ? 255 : (v - 14) * 255 / 46;
                ck_dot(x0 + ox, y0 + oy, 0x2A0B3E, a);
            }
            if (core > 40) {                              /* the digit: rim colour -> warm middle -> cream heart, blended */
                u32 dep = v < 90 ? 0 : v - 90;            /* 0 at the edge .. ~165 deep inside */
                c = dep < 52 ? 0xFFF3B0 : dep < 62 ? mix_rgb(0xFFF3B0, mid[idx & 3], (dep - 52) * 255 / 10)
                  : dep < 104 ? mid[idx & 3] : dep < 116 ? mix_rgb(mid[idx & 3], rim[idx & 3], (dep - 104) * 255 / 12) : rim[idx & 3];   /* a cream edge, a warm band, the colour inside; softly joined */
                { s32 gl = SIN[(ox * 4 + oy * 3 - (s32)ph * 5 + (s32)idx * 40) & 255]; if (gl > 110 && dep > 40) c = mix_rgb(c, 0xFFFFFF, (u32)(gl - 110) * 6); }   /* a shimmer rolling through */
                a = core >= 200 ? 255 : (core - 40) * 255 / 160;
                ck_dot(x0 + ox, y0 + oy, c, a);
            }
        }
    }
}
/* the peace sign, drawn by distance so every edge is smoothed: a ring, the stem, two legs */
static void ck_peace(s32 cx, s32 cy, s32 r, u32 c)
{
    s32 x, y, R = r * 16, lw = 20;                        /* 16ths of a pixel; the line is 1.25 px wide */
    for (y = -r - 2; y <= r + 2; y++) for (x = -r - 2; x <= r + 2; x++) {
        s32 X = x * 16, Y = y * 16, dr = (s32)ck_isqrt((u32)(X * X + Y * Y)), d = dr - (R - lw / 2), best;
        if (d < 0) d = -d;
        best = d;
        if (dr < R) {
            s32 dv = X < 0 ? -X : X;                      /* the stem */
            if (dv < best) best = dv;
            if (Y > 0) {                                  /* the legs: 45 degrees down from the centre */
                s32 dl = ((X < 0 ? -X : X) * 181 - Y * 181) / 256;
                if (dl < 0) dl = -dl;
                if (dl < best) best = dl;
            }
        }
        if (best < lw / 2 + 8) ck_dot(cx + x, cy + y, c, best <= lw / 2 - 8 ? 255 : (u32)(lw / 2 + 8 - best) * 255 / 16);
    }
}
static void ck_sixties(const char *t)                     /* flower power: swollen rainbow digits swaying like jelly, daisy stickers on two
                                                             of them, a peace sign for the colon */
{
    static const s32 dx[4] = {21, 61, 119, 159};
    static const u8 pd[4] = {0, 1, 3, 4};
    u32 now = CK_NOW, i, sp = now / 30;
    s32 by[4];
    for (i = 0; i < 4; i++) { by[i] = 30 + SIN[(now / 9 + i * 64) & 255] / 80; ck_groovy((u32)(t[pd[i]] - '0'), dx[i], by[i], now / 60, i); }
    ck_daisy(dx[0] - 9, by[0] - 15, 6, 0xFFFFFF, 0xFFB000, sp);          /* two daisies stuck on the digits like stickers, riding along with them */
    ck_daisy(dx[2] + 11, by[2] - 14, 4, 0xFF6FB5, 0xFFE14D, 256 - sp);
    ck_peace(90, 30, 7, 0xFFF3B0);
}
/* 70s sunset: one fat round digit filled with sunset stripes (yellow at the top down to plum), thin cream lines between
   the stripes, a cream outline and a soft brown drop shadow. Every edge comes from the font's own smoothed coverage. */
static void ck_sunset(u32 d, s32 cx, s32 cy, u32 ph)
{
    static const u32 band[5] = {0xFFD25A, 0xFBA43C, 0xF26B32, 0xD6343C, 0x8E2A4E};
    u32 w = CLK_FW[18], h = CLK_FH[18], W = w + 2 * CK_PAD, H = h + 2 * CK_PAD, i, j;
    u8 *m = NW->clk_tmp, *pad = m + w * h, *bl = pad + W * H, *t2 = bl + W * H;
    s32 x0 = cx - (s32)W / 2, y0 = cy - (s32)H / 2, ox, oy;
    ck_glyph(18, d, m);
    for (i = 0; i < W * H; i++) pad[i] = 0;
    for (j = 0; j < h; j++) for (i = 0; i < w; i++) pad[(j + CK_PAD) * W + i + CK_PAD] = m[j * w + i];
    ck_blur(pad, bl, t2, W, H, 1);
    for (oy = 0; oy < (s32)H; oy++) for (ox = 0; ox < (s32)W; ox++) {
        u32 core = pad[oy * W + ox], v = bl[oy * W + ox], sv = ox >= 2 && oy >= 2 ? bl[(oy - 2) * W + ox - 2] : 0, a;
        if (sv > 10) ck_dot(x0 + ox, y0 + oy, 0x3A1A10, sv >= 90 ? 200 : (sv - 10) * 200 / 80);          /* the drop shadow */
        if (v > 10) ck_dot(x0 + ox, y0 + oy, 0xFFF1D6, v >= 70 ? 255 : (v - 10) * 255 / 60);            /* the cream outline */
        if (core > 30) {
            s32 ry = oy - CK_PAD, y16 = ry * 16 * 5 / (s32)h, b = y16 >> 4, f = y16 & 15;   /* which stripe, and how far down it */
            u32 c, k;
            if (b < 0) b = 0;
            if (b > 4) b = 4;
            c = band[b];
            { s32 gl = SIN[(ox * 5 - oy * 2 - (s32)ph * 4) & 255]; if (gl > 115) c = mix_rgb(c, 0xFFF6E0, (u32)(gl - 115) * 7); }   /* warm light gliding across */
            a = core >= 200 ? 255 : (core - 30) * 255 / 170;
            k = b < 4 && f >= 13 ? (u32)(16 - f) * 64 : 256;   /* the cream line under each stripe (fades in over its last rows) */
            if (k > 256) k = 256;
            ck_dot(x0 + ox, y0 + oy, c, a * k / 256);
        }
    }
}
/* the retro sun: a disc whose lower half is cut by gaps that drift down as it sets; smoothed edges all round */
static void ck_retrosun(s32 cx, s32 cy, s32 r, u32 now)
{
    s32 x, y, R = r * 16;
    for (y = -r - 1; y <= r + 1; y++) for (x = -r - 1; x <= r + 1; x++) {
        s32 X = x * 16, Y = y * 16, dr = (s32)ck_isqrt((u32)(X * X + Y * Y)), e = R - dr;
        u32 a, c;
        if (e <= -8) continue;
        a = e >= 8 ? 255 : (u32)(e + 8) * 255 / 16;
        if (y > 0) {                                      /* the gaps, wider toward the bottom */
            s32 p = (Y + (s32)(now / 40 % 64)) & 63, gap = 6 + Y / 8;
            if (p < gap) continue;
            if (p < gap + 8) a = a * (u32)(p - gap) / 8;
        }
        c = mix_rgb(0xFFE066, 0xF2552C, (u32)(y + r) * 255 / (u32)(2 * r));
        ck_dot(cx + x, cy + y, c, a);
    }
}
static void ck_seventies(const char *t)                   /* 70s sunset: fat striped digits, a striped sun for the colon, racing stripes curving up */
{
    static const s32 dx[4] = {22, 61, 119, 158};
    static const u8 pd[4] = {0, 1, 3, 4};
    static const u32 st[3] = {0xF2A03A, 0xE5602C, 0xB03A2E};
    u32 now = CK_NOW, i, k;
    s32 x;
    for (k = 0; k < 3; k++) for (x = 0; x < 180; x++) {  /* the stripes: flat along the bottom, sweeping up at the left */
        s32 y16 = (56 + (s32)k * 3) * 16 - (x < 34 ? (34 - x) * (34 - x) * 16 / 70 : 0), yi = y16 >> 4, f = y16 & 15;
        u32 fade = x > 164 ? (u32)(179 - x) * 17 : 255;
        if (y16 < 0) continue;
        ck_dot(x, yi, st[k], fade * (u32)(16 - f) / 16);
        ck_dot(x, yi + 1, st[k], fade);
        ck_dot(x, yi + 2, st[k], fade * (u32)f / 16);
    }
    for (i = 0; i < 4; i++) ck_sunset((u32)(t[pd[i]] - '0'), dx[i], 30, now / 60);
    ck_retrosun(90, 30, 8, now);                          /* the colon: a striped sun going down */
}
/* 80s synthwave: one chrome digit (heavy italic). Above its horizon a deep blue sky going pale toward the line, a white
   horizon, hot pink going down to purple below it; a soft magenta neon glow round it; now and then a shine sweeps across.
   Every edge from the font's smoothed coverage. */
static void ck_chrome(u32 d, s32 cx, s32 cy, u32 now, u32 idx)
{
    u32 w = CLK_FW[19], h = CLK_FH[19], W = w + 2 * CK_PAD, H = h + 2 * CK_PAD, i, j;
    u8 *m = NW->clk_tmp, *pad = m + w * h, *bl = pad + W * H, *t2 = bl + W * H;
    s32 x0 = cx - (s32)W / 2, y0 = cy - (s32)H / 2, ox, oy, hz = CK_PAD + (s32)h * 11 / 20;   /* the horizon row */
    s32 sw = (s32)((now / 7 + idx * 18) % 520) - 60;      /* the shine's place (mostly off the digit: it comes by every few seconds) */
    ck_glyph(19, d, m);
    for (i = 0; i < W * H; i++) pad[i] = 0;
    for (j = 0; j < h; j++) for (i = 0; i < w; i++) pad[(j + CK_PAD) * W + i + CK_PAD] = m[j * w + i];
    ck_blur(pad, bl, t2, W, H, 2);
    for (oy = 0; oy < (s32)H; oy++) for (ox = 0; ox < (s32)W; ox++) {
        u32 core = pad[oy * W + ox], v = bl[oy * W + ox], a, c;
        u32 mx = core;
        if (v > 6) ck_dot(x0 + ox, y0 + oy, 0xFF2BD6, v >= 110 ? 110 : (v - 6) * 110 / 104);    /* the neon glow */
        if (ox > 0 && oy > 0 && ox < (s32)W - 1 && oy < (s32)H - 1) {   /* a crisp light rim: the shape grown by a pixel */
            u32 n0 = pad[oy * W + ox - 1], n1 = pad[oy * W + ox + 1], n2 = pad[(oy - 1) * W + ox], n3 = pad[(oy + 1) * W + ox];
            if (n0 > mx) mx = n0; if (n1 > mx) mx = n1; if (n2 > mx) mx = n2; if (n3 > mx) mx = n3;
        }
        if (mx > 30) ck_dot(x0 + ox, y0 + oy, 0xFFD2F4, mx >= 200 ? 255 : (mx - 30) * 255 / 170);
        if (core > 30) {
            if (oy < hz - 1) c = mix_rgb(0x1440C8, 0xA8F4FF, (u32)(oy - CK_PAD < 0 ? 0 : oy - CK_PAD) * 255 / (u32)(hz - 1 - CK_PAD));
            else if (oy < hz + 1) c = 0xFFFFFF;
            else c = mix_rgb(0xFF5FD2, 0x4A1580, (u32)(oy - hz - 1) * 255 / (u32)(H - CK_PAD - hz - 1));
            { s32 q = ox + oy / 2 - sw; if (q >= 0 && q < 5) c = mix_rgb(c, 0xFFFFFF, q == 2 ? 230 : 150); }   /* the shine */
            a = core >= 200 ? 255 : (core - 30) * 255 / 170;
            ck_dot(x0 + ox, y0 + oy, c, a);
        }
    }
}
/* a four-point twinkle: thin rays fading out from a bright centre (b 0-255) */
static void ck_twinkle(s32 x, s32 y, s32 r, u32 b)
{
    s32 k;
    if (!b) return;
    ck_disc(x, y, 1, 0xFFFFFF, b);
    for (k = 1; k <= r; k++) {
        u32 a = b * (u32)(r + 1 - k) / (u32)(r + 1);
        ck_dot(x + k, y, 0xFFFFFF, a); ck_dot(x - k, y, 0xFFFFFF, a); ck_dot(x, y + k, 0xFFFFFF, a); ck_dot(x, y - k, 0xFFFFFF, a);
    }
}
static void ck_eighties(const char *t)                    /* synthwave: chrome digits with a neon glow, a laser grid fading into the dark under them,
                                                             a twinkle running over the chrome, a neon colon */
{
    static const s32 dx[4] = {21, 62, 118, 159};
    static const u8 pd[4] = {0, 1, 3, 4};
    u32 now = CK_NOW, i, k, tw;
    s32 x, y;
    for (k = 0; k < 5; k++) {                             /* the floor: lines rushing toward you, faded at the sides and at the far line */
        u32 z = (k * 64 + now / 12) % 320;                /* 0 far .. 320 near, in 64ths */
        s32 y16 = 51 * 16 + (s32)(z * z / 640);           /* perspective: the lines spread as they come */
        u32 near = z * 255 / 320 * 3 / 2 > 255 ? 255 : z * 255 / 320 * 3 / 2;
        if (y16 >= 64 * 16) continue;
        for (x = 0; x < 180; x++) {
            s32 off = x - 90; u32 side = 255 - (u32)(off * off) * 255 / 8100, a = side * near / 255 * 200 / 255;
            ck_dot(x, y16 >> 4, 0xC040FF, a * (u32)(16 - (y16 & 15)) / 16);
            ck_dot(x, (y16 >> 4) + 1, 0xC040FF, a * (u32)(y16 & 15) / 16);
        }
    }
    for (k = 0; k < 9; k++) for (y = 51; y < 64; y++) {  /* the rails, meeting far away in the middle; smoothed */
        s32 x16 = 90 * 16 + ((s32)k - 4) * (16 * 6 + (y - 51) * 16 * 14 / 12), off = (x16 >> 4) - 90;
        u32 side = off * off >= 8100 ? 0 : 255 - (u32)(off * off) * 255 / 8100, a = side * (u32)(y - 50) / 13 * 230 / 255;
        ck_dot(x16 >> 4, y, 0xC040FF, a * (u32)(16 - (x16 & 15)) / 16);
        ck_dot((x16 >> 4) + 1, y, 0xC040FF, a * (u32)(x16 & 15) / 16);
    }
    for (i = 0; i < 4; i++) ck_chrome((u32)(t[pd[i]] - '0'), dx[i], 28, now, i);
    ck_disc(90, 21, 3, 0xFF2BD6, 90); ck_disc(90, 21, 2, 0xFFFFFF, 255);   /* the colon: two neon dots */
    ck_disc(90, 36, 3, 0x2DE2E6, 90); ck_disc(90, 36, 2, 0xFFFFFF, 255);
    tw = now % 2600;                                      /* a twinkle on a digit's top edge, a different digit each time */
    if (tw < 600) { u32 which = now / 2600 % 4; ck_twinkle(dx[which] + 8, 11, 5, tw < 300 ? tw * 255 / 300 : (600 - tw) * 255 / 300); }
}
static void ck_tri_aa(s32 ax, s32 ay, s32 bx, s32 by, s32 cx, s32 cy, u32 c, u32 a);
static void ck_circle_aa(s32 cx, s32 cy, s32 R, u32 c, u32 a);
static void ck_wu(s32 x0, s32 y0, s32 x1, s32 y1, u32 c, u32 a);
static void ck_nineties(const char *t)                    /* cartoon: loud colours, digits hopping in turn, Memphis shapes bobbing behind */
{
    static const s32 dx[4] = {21, 62, 118, 159};
    static const u8 pd[4] = {0, 1, 3, 4};
    static const u32 pal[5] = {0xFF2E93, 0x29E0FF, 0xFFE12B, 0x9B5CFF, 0x3CFF6B};
    u32 now = CK_NOW, i, hop = now / 220 % 8;
    s32 k;
    {   /* Memphis shapes behind the time, bold and smooth, bobbing: a squiggle, a triangle, a ring, a zigzag, a dot cluster */
        s32 b0 = SIN[(now / 7) & 255] / 60, b1 = SIN[(now / 7 + 85) & 255] / 60, b2 = SIN[(now / 7 + 170) & 255] / 60;
        for (k = 0; k < 18; k++) ck_disc(34 + k, 7 + b0 + SIN[(k * 28 + now / 4) & 255] * 3 / 127, 1, 0x29E0FF, 255);   /* squiggle */
        ck_tri_aa(70, 60 + b1, 80, 60 + b1, 75, 51 + b1, 0xFFE12B, 255);                                           /* triangle */
        ck_circle_aa(140, 8 + b2, 4, 0xFF2E93, 255); ck_circle_aa(140, 8 + b2, 3, 0xFF2E93, 255);                  /* ring */
        for (k = 0; k < 4; k++) { s32 zx = 144 + k * 4, zy = 56 + b0 + (k & 1) * 4, zy2 = 56 + b0 + ((k + 1) & 1) * 4;     /* zigzag */
            ck_wu(zx, zy, zx + 4, zy2, 0x9B5CFF, 255); ck_wu(zx, zy + 1, zx + 4, zy2 + 1, 0x9B5CFF, 255); }
        for (k = 0; k < 6; k++) ck_disc(104 + (k % 3) * 4, 52 + (k / 3) * 4 + b2, 1, 0x3CFF6B, 255);                 /* dots */
    }
    NW->trip_font = 20;
    for (i = 0; i < 4; i++) {
        u32 d = (u32)(t[pd[i]] - '0');
        s32 y = 31 - (hop == i ? 4 : hop == i + 1 ? 1 : 0);
        ck_digit(20, d, dx[i] + 3, y + 3, i < 2 ? 0x29E0FF : 0xFF2E93, 0, 0);   /* a solid drop shadow */
        ck_trip(d, dx[i], y, 0, i, 11);
    }
    NW->trip_font = 0;
    ck_disc(90, 24, 3, 0xFFE12B, 255); ck_disc(90, 39, 3, 0xFFE12B, 255); ck_disc(90, 24, 1, 0x000000, 255); ck_disc(90, 39, 1, 0x000000, 255);
}

/* ---- Circuit board: PCB digits, copper traces with vias, current pulsing in, a chip for the colon ---- */
static void ck_circuit(const char *t)
{
    static const s32 dx[4] = {21, 61, 119, 159};
    static const u8 pd[4] = {0, 1, 3, 4};
    u32 now = CK_NOW, i, k;
    for (k = 0; k < 4; k++) {                             /* a bus of gold traces from the chip to the hours and the minutes */
        s32 y = 25 + (s32)k * 4;
        ck_wu(74, y, 81, y, 0xD8B050, 255); ck_wu(99, y, 106, y, 0xD8B050, 255);
        { u32 p = (now / 30 + k * 5) % 16; ck_dot(74 + (s32)p / 2, y, 0xFFF0B0, 220); ck_dot(106 - (s32)p / 2, y, 0xFFF0B0, 220); }
    }
    NW->trip_font = 51;                                   /* (Share Tech Mono: a technical face) */
    for (i = 0; i < 4; i++) ck_trip((u32)(t[pd[i]] - '0'), dx[i], 32, now / 20, i, 12);
    NW->trip_font = 0;
    ck_rect(82, 22, 16, 18, 1, 0x1A1A1E, 255);            /* the chip (a QFP): its pins on all four sides, pin 1 marked, its name in silkscreen */
    for (k = 0; k < 4; k++) {
        ck_rect(80, 24 + (s32)k * 4, 2, 2, 0, 0xD8D8E0, 255); ck_rect(98, 24 + (s32)k * 4, 2, 2, 0, 0xD8D8E0, 255);
        ck_rect(84 + (s32)k * 4, 20, 2, 2, 0, 0xD8D8E0, 255); ck_rect(84 + (s32)k * 4, 40, 2, 2, 0, 0xD8D8E0, 255);
    }
    ck_rdot(85, 25, 14, 0x6A6A72, 255);
    ck_rdot(90, 34, 20, (now / 500) & 1 ? 0x3CFF6B : 0x0E3A1E, 255);   /* a status LED */
    if ((now / 500) & 1) ck_disc(90, 34, 4, 0x3CFF6B, 50);
    for (k = 0; k < 4; k++) ck_rect(dx[k] - 6, 56, 3, 2, 0, 0xF4F4F4, 200), ck_rect(dx[k] + 4, 56, 3, 2, 0, 0xF4F4F4, 200);   /* silkscreen ticks under each board */
}

#ifndef FLIP_MS
#define FLIP_MS 600   /* how long a flip-clock card takes to flip */
#endif
/* One half of a flip-clock card (top = 1: the upper leaf) with its two digits, squashed toward the hinge (y 32) to
   sc/256 of its height, darkened by shade/255: the leaf mid-turn. */
static void ck_flipleaf(s32 x, const char *two, u32 top, u32 sc, u32 shade)
{
    u32 w = CLK_FW[1], h = CLK_FH[1], k, gx, c = mix_rgb(0xF0F0F0, 0x000000, shade);
    s32 hh = (s32)((top ? 30 : 29) * sc / 256), y, gy0 = 32 - (s32)h / 2;
    u8 *m = NW->clk_tmp;
    if (hh < 1) return;
    if (top) { ck_rect(x, 32 - hh, 80, hh, hh > 14 ? 7 : hh / 2, mix_rgb(0x2C2E34, 0x000000, shade), 255); ck_rect(x, 32 - (hh < 7 ? hh : 7), 80, hh < 7 ? hh : 7, 0, mix_rgb(0x2C2E34, 0x000000, shade), 255); }
    else { ck_rect(x, 32, 80, hh, hh > 14 ? 7 : hh / 2, mix_rgb(0x26282D, 0x000000, shade), 255); ck_rect(x, 32, 80, hh < 6 ? hh : 6, 0, mix_rgb(0x26282D, 0x000000, shade), 255); }
    for (k = 0; k < 2; k++) {
        s32 gl = x + (k ? 59 : 21) - (s32)w / 2;
        if (two[k] < '0' || two[k] > '9') continue;
        ck_glyph(1, (u32)(two[k] - '0'), m);
        for (y = top ? 32 - hh : 32; y < (top ? 32 : 32 + hh); y++) {
            s32 sy = 32 + (y - 32) * 256 / (s32)sc - gy0;   /* the glyph row this screen row shows */
            if (sy < 0 || sy >= (s32)h) continue;
            for (gx = 0; gx < w; gx++) { u32 v = m[(u32)sy * w + gx]; if (v) ck_dot(gl + (s32)gx, y, c, v); }
        }
    }
}

/* ---- Sky writer: a little plane writes the time in smoke over a city ---- */
static void ck_plane(s32 x, s32 y, u32 right, u32 now)   /* a chubby little red plane, ~20 px long */
{
    s32 f = right ? 1 : -1;
    ck_tri(x - 7 * f, y - 1, x - 12 * f, y - 9, x - 4 * f, y - 1, 0xC92A3A);   /* tail fin */
    ck_rect(x - 10, y - 3, 20, 7, 3, 0xE8414E, 255);                   /* body */
    ck_disc(x + 9 * f, y, 3, 0xE8414E, 255);                            /* nose */
    ck_rect(x - 8, y - 3, 16, 2, 1, 0xFF7A86, 255);                     /* shine along the top */
    ck_rect(x - 4, y + 1, 10, 3, 1, 0xFFFFFF, 255);                     /* wing */
    ck_disc(x + 4 * f, y - 1, 2, 0x9FE3FF, 255); ck_dot(x + 3 * f, y - 2, 0xFFFFFF, 255);   /* the window */
    ck_disc(x + 12 * f, y, 1, 0x555555, 255);
    if ((now / 50) & 1) ck_rect(x + 12 * f, y - 6, 1, 13, 0, 0xD8D8D8, 230);   /* the propeller, spinning */
    else ck_rect(x + 12 * f, y - 2, 1, 5, 0, 0xD8D8D8, 230);
}
static void ck_cloud(s32 x, s32 y, u32 c, u32 a)
{
    ck_disc(x, y, 4, c, a); ck_disc(x + 5, y - 2, 5, c, a); ck_disc(x + 10, y, 4, c, a); ck_rect(x, y, 11, 4, 2, c, a);
}
static void ck_sky(const char *t, const char *ap)
{
    static const s32 dx[4] = {21, 62, 118, 159};
    static const u8 pd[4] = {0, 1, 3, 4};
    u32 now = CK_NOW, m, h = clk_hm(t, &m), i, k, e, day, per = 1400;
    s32 x, y, px = -40, py = 8, pdir = 1;
    if (ap && (ap[0] == 'p' || ap[0] == 'P')) h = h % 12 + 12; else if (ap && (ap[0] == 'a' || ap[0] == 'A')) h %= 12;
    day = h >= 7 && h < 19;
    if (UPTIME_MS - NW->sky_seen > 2000) NW->sky_t[0] = 0;     /* just shown: write the time from the start */
    NW->sky_seen = UPTIME_MS;
    {   /* the sky over the city: sun or moon and stars, and today's weather (the forecast's icon) */
        u32 w = NW->flive[0].valid ? NW->flive[0].icon % 10u : (day ? 0u : 6u), flash = (w == 9) && (now % 6000) < 180;
        if (!day) {
            if (w != 4 && w != 9 && w != 8) for (i = 0; i < 10; i++) { u32 sd = ck_hash(i * 7 + 3); s32 tw = SIN[(now / 9 + sd) & 255]; if (tw > 0) ck_dot(16 + (s32)(sd % 148), 2 + (s32)((sd >> 9) % 26), 0xFFFFFF, (u32)tw * 2); }
            ck_disc(166, 8, 5, 0xF4ECD6, 255); ck_disc(164, 7, 4, 0x16182A, 0);
        } else if (w == 0 || w == 2) { ck_disc(166, 8, 8, 0xFFE27A, 50); ck_disc(166, 8, 5, 0xFFE27A, 255); }
        if (w == 1 || w == 2 || w == 7 || w == 4 || w == 9 || w == 5) for (i = 0; i < 3; i++) {   /* clouds drifting through, fading in and out at the sides */
            s32 cx = (s32)((now / (90 + i * 50) + i * 97) % 220) - 20, ed = cx + 5 < 175 - cx ? cx + 5 : 175 - cx;
            u32 fa = ed <= 0 ? 0 : ed >= 30 ? 255 : (u32)ed * 255 / 30;
            if (fa) ck_cloud(cx, 6 + (s32)i * 9, day ? (w == 4 || w == 9 ? 0xB8BCC8 : 0xFFFFFF) : 0x4A5070, (day ? 110u : 70u) * fa / 255);
        }
        if (w == 4 || w == 9) for (i = 0; i < 22; i++) {  /* rain */
            u32 sd = ck_hash(i * 13 + 1); s32 rx = 6 + (s32)(sd % 168), ry = (s32)((now / 6 + (sd >> 8)) % 70) - 4;
            if (ry > 0 && ry < 58) ck_wu(rx, ry, rx - 2, ry + 4, 0x9FC3FF, 120);
        }
        if (w == 5) for (i = 0; i < 18; i++) {            /* snow */
            u32 sd = ck_hash(i * 13 + 2); s32 sx = 6 + (s32)(sd % 168) + SIN[(now / 20 + sd) & 255] / 40, sy = (s32)((now / 40 + (sd >> 8)) % 68) - 2;
            if (sy > 0 && sy < 62) ck_disc(sx, sy, 1, 0xFFFFFF, 210);
        }
        if (w == 8) for (i = 0; i < 3; i++) {             /* fog: soft drifting wisps */
            s32 fx = (s32)((now / (60 + i * 30) + i * 70) % 240) - 60;
            ck_rect(fx, 38 + (s32)i * 8, 60, 5, 2, 0xC8CCD8, 45);
        }
        if (flash) {                                      /* a storm: lightning now and then */
            s32 lx = 40 + (s32)(ck_hash(now / 6000) % 100), k2;
            for (k2 = 0; k2 < 4; k2++) ck_wu(lx + (k2 & 1 ? 4 : -2), 4 + k2 * 9, lx + (k2 & 1 ? -2 : 4), 13 + k2 * 9, 0xFFF6C8, 255);
        }
        for (i = 0; i < 16; i++) {                        /* the city: towers of all heights, the far ends fading off (no box) */
            u32 sd = ck_hash(i * 31 + 9), fa = i == 0 || i == 15 ? 110 : i == 1 || i == 14 ? 190 : 255;
            s32 bx = 4 + (s32)i * 11, bw = 9 + (s32)(sd % 3), bh = 10 + (s32)((sd >> 8) % 18), wx, wy;
            u32 bc = day ? mix_rgb(0x6A7BA0, 0x46557A, (sd >> 4) & 255) : mix_rgb(0x2A3462, 0x3A3A78, (sd >> 4) & 255);
            ck_rect(bx, 64 - bh, bw, bh, 0, flash ? mix_rgb(bc, 0xFFFFFF, 80) : bc, fa);
            if ((sd >> 17) % 3 == 0) ck_rect(bx + 2, 64 - bh - 3, bw - 4, 3, 0, bc, fa);                       /* a stepped top */
            else if ((sd >> 17) % 3 == 1) ck_tri_aa(bx, 64 - bh, bx + bw - 1, 64 - bh, bx + bw / 2, 64 - bh - 5, bc, fa);   /* a spire */
            if (bh > 20 && ((sd >> 13) & 1)) { ck_rect(bx + bw / 2, 64 - bh - 4, 1, 4, 0, bc, fa); if (!day && (now / 700) & 1) ck_dot(bx + bw / 2, 64 - bh - 5, 0xFF3B30, 255); }   /* an antenna, its light blinking */
            for (wy = 64 - bh + 2; wy < 62; wy += 3) for (wx = bx + 2; wx < bx + bw - 1; wx += 3) {   /* windows: lights going on and off */
                u32 lit = ck_hash((u32)(wx * 7 + wy * 13) + (now / 4000) * 3);
                if (!day && lit % 3 == 0) ck_dot(wx, wy, 0xFFD76A, 230 * fa / 255);
                else if (day && lit % 5 == 0) ck_dot(wx, wy, 0xBFE6FF, 160 * fa / 255);
            }
        }
        for (i = 0; i < 2; i++) {                         /* two little cars going by (at night just their lights) */
            s32 cx = i ? 190 - (s32)((now / 30) % 220) : (s32)((now / 24) % 220) - 20, dir = i ? -1 : 1;
            u32 fa = cx < 10 ? (cx < 0 ? 0 : (u32)cx * 25) : cx > 170 ? (cx > 180 ? 0 : (u32)(180 - cx) * 25) : 255;
            if (!fa) continue;
            if (day) ck_rect(cx - 3, 61, 7, 3, 1, i ? 0xE5484D : 0xF5C542, fa);
            ck_dot(cx + 3 * dir, 62, 0xFFF4C0, fa); ck_dot(cx - 3 * dir, 62, 0xFF3B30, fa);
        }
    }
    /* a new time: the plane writes it, a digit after another */
    {   /* a changed digit gets rewritten (all four when the face first shows); the rest stay written */
        u32 nw = 0;
        for (i = 0; i < 4; i++) if (NW->sky_t[i] != t[pd[i]]) nw |= 1u << i;
        if (nw) { if (!NW->sky_t[0]) nw = 15; for (i = 0; i < 4; i++) NW->sky_t[i] = t[pd[i]]; NW->sky_new = (u8)nw; NW->sky_at = UPTIME_MS; }
    }
    e = NW->clk_still ? 99999 : UPTIME_MS - NW->sky_at;
    {
        u32 slot = 0, writing = 0;
        for (i = 0; i < 4; i++) {
            u32 g = (u32)(NW->sky_t[i] - '0'), k0 = NEON_OFF[g], k1 = NEON_OFF[g + 1], n = 0, shown, cnt = 0, fresh = (NW->sky_new >> i) & 1;
            s32 lx = 0, ly = 0, have = 0;
            for (k = k0; k < k1; k += 2) if (NEON_PTS[k] != 127) n++;
            if (fresh) { shown = e < slot * per ? 0 : e >= (slot + 1) * per ? n : n * (e - slot * per) / per; slot++; }
            else shown = n;
            for (k = k0; k < k1 && cnt < shown; k += 2) {
                s32 sx, sy, j, steps;
                if (NEON_PTS[k] == 127) { have = 0; continue; }
                sx = dx[i] + NEON_PTS[k] + SIN[(now / 30 + k * 9) & 255] / 110; sy = 28 + NEON_PTS[k + 1];
                steps = have ? ((sx > lx ? sx - lx : lx - sx) + (sy > ly ? sy - ly : ly - sy)) / 2 + 1 : 1;
                for (j = 1; j <= steps; j++) {            /* puffs all along the way: no gaps on straight strokes */
                    s32 qx = have ? lx + (sx - lx) * j / steps : sx, qy = have ? ly + (sy - ly) * j / steps : sy;
                    u32 thin = fresh && shown < n && shown - cnt < 6;   /* just written: thin, then it puffs out */
                    if (!thin) ck_disc(qx, qy, 3, day ? 0xFFFFFF : 0xEDE9FF, 50);     /* a soft puff round the smoke */
                    ck_disc(qx, qy, thin ? 1 : 2, day ? 0xFFFFFF : 0xEDE9FF, 255);
                }
                if (have && sx != lx) pdir = sx > lx ? 1 : 0;
                lx = sx; ly = sy; have = 1; cnt++;
            }
            if (fresh && shown && shown < n) { px = lx + (pdir ? 12 : -12); py = ly < 9 ? 9 : ly; writing = 1; }   /* the plane at the tip */
        }
        if (!writing && e < slot * per) { px = -40; }
        if (e >= slot * per) e = 99999;                   /* all written */
    }
    if (e == 99999 && !NW->clk_still) {                 /* written: the plane flies off to the right, then the sky is the city's again */
        u32 n = 0, er = UPTIME_MS - NW->sky_at, tot;
        for (k = 0; k < 4; k++) n += (NW->sky_new >> k) & 1;
        tot = n * per;
        if (er < tot + 1600) { px = 166 + (s32)(er - tot) / 6; py = 9; pdir = 1; } else px = -40;
    }
    if (px > -30 && px < 200)
    ck_plane(px, py, (u32)pdir, now);
}

/* ---- UFO: a little flying saucer beaming up a cow, over and over (cute) ---- */
static void ck_cow(s32 x, s32 y, u32 now, u32 a)
{
    s32 kick = SIN[(now / 3) & 255] / 64, k;
    for (k = 0; k < 4; k++) { s32 lx = x - 5 + k * 3 + (k == 1 || k == 2 ? 1 : 0); ck_wu(lx, y + 3, lx + (k & 1 ? kick : -kick), y + 7, 0xF4F4F4, a); }   /* legs, kicking */
    ck_rect(x - 7, y - 4, 15, 8, 4, 0xF6F6F6, a);                                   /* body */
    ck_disc(x - 3, y - 1, 2, 0x1A1A1A, a); ck_disc(x + 3, y + 1, 1, 0x1A1A1A, a);   /* spots */
    ck_wu(x - 7, y - 2, x - 10, y + 2 + kick / 2, 0xF6F6F6, a);                     /* tail */
    ck_rect(x + 5, y - 7, 7, 6, 3, 0xF6F6F6, a);                                    /* head */
    ck_rect(x + 8, y - 4, 5, 4, 2, 0xF7A8B8, a);                                    /* snout */
    ck_dot(x + 7, y - 6, 0x1A1A1A, a); ck_dot(x + 10, y - 6, 0x1A1A1A, a);          /* eyes, wide */
    ck_dot(x + 5, y - 8, 0xE8D8B0, a); ck_dot(x + 11, y - 8, 0xE8D8B0, a);          /* horns */
}
static void ck_ufo(const char *t)
{
    static const s32 dx[4] = {20, 58, 122, 160};
    static const u8 pd[4] = {0, 1, 3, 4};
    static const u32 lights[4] = {0xFF5C8A, 0xFFD23F, 0x5CE1FF, 0x9BE15D};
    u32 now = CK_NOW, i, cyc = now % 7000, k;
    s32 ux = 90 + SIN[(now / 16) & 255] / 40, uy = 9 + SIN[(now / 11) & 255] / 80, y;
    for (i = 0; i < 8; i++) { u32 sd = ck_hash(i * 17 + 3); s32 tw = SIN[(now / 9 + sd) & 255]; if (tw > 0) ck_dot(10 + (s32)(sd % 160), 2 + (s32)((sd >> 9) % 16), 0xFFFFFF, (u32)tw * 2); }   /* stars */
    for (i = 0; i < 4; i++) {                             /* the time, cartoon style */
        u32 d = (u32)(t[pd[i]] - '0');
        ck_digit(53, d, dx[i] + 2, 36, 0x1E3A1E, 0, 0);
        ck_digit(53, d, dx[i], 34, 0x9BE15D, 0, 0);
    }
    for (y = uy + 5; y < 60; y++) {                       /* the tractor beam: soft-edged, bands of light running up it */
        s32 hw16 = (4 * 16) + (y - uy - 5) * 16 * 9 / 50, x2;
        u32 band = 70 + ((u32)(y * 4 + 4000 - (s32)(now / 8)) % 24 < 6 ? 60 : 0);   /* bands of light running up */
        for (x2 = -14; x2 <= 14; x2++) { s32 e = hw16 - (x2 < 0 ? -x2 : x2) * 16; if (e > -16) ck_dot(ux + x2, y, 0xE8FFB0, (e >= 16 ? band : band * (u32)(e + 16) / 32)); }
    }
    {   /* the cow: lifted up the beam (5 s), then a new one is on the ground again */
        s32 cy = cyc < 5000 ? 56 - (s32)(cyc * 40 / 5000) : 56;
        u32 a = cyc < 4300 ? 255 : cyc < 5000 ? (5000 - cyc) * 255 / 700 : (cyc - 5000) * 255 / 2000;
        ck_cow(ux + SIN[(now / 7) & 255] / 60, cy, now, a);
    }
    ck_rect(ux - 13, uy - 1, 27, 7, 3, 0xB8C0CC, 255);    /* the saucer */
    ck_rect(ux - 13, uy + 2, 27, 3, 1, 0x7A8290, 255);
    ck_disc(ux, uy - 2, 6, 0x9FE7FF, 120);                 /* its glass dome, an alien peeking out */
    ck_disc(ux, uy - 2, 3, 0x7FD858, 255); ck_dot(ux - 1, uy - 3, 0x111111, 255); ck_dot(ux + 1, uy - 3, 0x111111, 255);
    ck_disc(ux - 2, uy - 5, 1, 0xFFFFFF, 160);
    for (k = 0; k < 5; k++) ck_rdot(ux - 10 + (s32)k * 5, uy + 3, 12, lights[(k + now / 200) % 4], 255);   /* lights chasing round the rim */
}

static void clk_ampm_draw(u32 st, const char *ap, u32 low);
static void clk_draw(u32 st, const char *t, const char *ap, u32 low)
{
    static const u8 pos[4] = {0, 1, 3, 4};               /* "08:36": digits at 0 1 3 4 */
    u8 *px = clk_px();
    u32 i, k;
    for (i = 0; i < CLK_W * CLK_H * 3; i++) px[i] = 0;
    if ((CLK_ON(1) && st == 1)) {                                        /* Nixie tubes */
        static const s32 tx[4] = {4, 44, 100, 140};
        for (i = 0; i < 4; i++) {
            u32 d = (u32)(t[pos[i]] - '0');
            {   /* the glass tube: a domed top, a flat base; the dome silvered by the getter */
                s32 gy;
                ck_rect(tx[i], 1, 36, 50, 18, 0x5A4636, 255); ck_rect(tx[i], 30, 36, 31, 4, 0x5A4636, 255);         /* the glass edge */
                ck_rect(tx[i] + 1, 2, 34, 48, 17, 0x171210, 255); ck_rect(tx[i] + 1, 30, 34, 30, 3, 0x171210, 255);  /* inside */
                for (gy = 2; gy < 14; gy++) ck_rect(tx[i] + 4 + (14 - gy) / 2, gy, 28 - (14 - gy), 1, 0, 0x55555E, (u32)(14 - gy) * 9);   /* getter */
                ck_disc(tx[i] + 18, 1, 2, 0x5A4636, 255);                                                      /* the exhaust tip */
                ck_rect(tx[i] + 1, 55, 34, 5, 2, 0x0C0A09, 255);                                                 /* the base */
            }
            {   /* flicker: a hum, now and then a dip or a dropout; a change rolls through the cathodes before it settles */
                u32 now = CK_NOW, h = ck_hash(now / 70 + i * 17), b = 232 + (u32)(SIN[(now / 4 + i * 70) & 255] + 127) / 11, e;
                if (NW->nix_d[i] != d + 1) { NW->nix_d[i] = (u8)(d + 1); NW->nix_at[i] = UPTIME_MS; }
                e = NW->clk_still ? 99999 : UPTIME_MS - NW->nix_at[i];
                if (h % 29 == 0) b = 150;                 /* a dip */
                if (h % 113 == 0) b = 45;                 /* a dropout */
                if (e < 600 && d <= 9) { d = (d + 1 + e / 60) % 10; b = 200 + (h & 31); }   /* the roll */
                for (k = 0; k < 10; k++) if (k != d) ck_digit(0, k, tx[i] + 18, 32, 0x2A1E17, 0, 0); /* unlit cathodes */
                if (d <= 9) ck_digit(0, d, tx[i] + 18, 32, mix_rgb(0x5A2406, 0xFF6A10, b), 230 * b / 255, mix_rgb(0x6A3410, 0xFFB560, b));
                {   /* the anode mesh in front of the glow, then the glass catching the light */
                    s32 mx, my;
                    for (my = 9; my < 55; my += 3) for (mx = tx[i] + 5 + ((my / 3) & 1); mx < tx[i] + 32; mx += 3) ck_dot(mx, my, 0x0A0705, 110);
                    for (my = 8; my < 52; my++) {
                        u32 ga = (u32)(my < 18 ? (my - 8) * 8 : my > 42 ? (52 - my) * 8 : 80);
                        ck_dot(tx[i] + 4, my, 0xFFF4E8, ga); ck_dot(tx[i] + 5, my, 0xFFF4E8, ga / 3); ck_dot(tx[i] + 31, my, 0xFFF4E8, ga / 3);
                    }
                    ck_dot(tx[i] + 7, 6, 0xFFF4E8, 90); ck_dot(tx[i] + 6, 7, 0xFFF4E8, 90); ck_dot(tx[i] + 9, 5, 0xFFF4E8, 70);   /* the highlight curving over the dome */
                }
            }
        }
        {
            u32 cb = 225 + (u32)(SIN[(CK_NOW / 3) & 255] + 127) / 9;
            ck_rect(86, 20, 8, 8, 4, mix_rgb(0x5A2406, 0xFF8A2A, cb), 255);
            ck_rect(86, 38, 8, 8, 4, mix_rgb(0x5A2406, 0xFF8A2A, cb), 255);
        }
    } else if ((CLK_ON(2) && st == 2)) {                                 /* Flip clock: a change flips the card's leaf over */
        static const s32 cx[2] = {2, 98};
        u32 now = CK_NOW;
        for (i = 0; i < 2; i++) {
            const char *nw = t + i * 3;
            u32 e;
            if (!NW->flp_cur[i][0]) { NW->flp_cur[i][0] = nw[0]; NW->flp_cur[i][1] = nw[1]; NW->flp_at[i] = now - 100000; }
            else if (NW->flp_cur[i][0] != nw[0] || NW->flp_cur[i][1] != nw[1]) {
                NW->flp_old[i][0] = NW->flp_cur[i][0]; NW->flp_old[i][1] = NW->flp_cur[i][1];
                NW->flp_cur[i][0] = nw[0]; NW->flp_cur[i][1] = nw[1]; NW->flp_at[i] = UPTIME_MS;
            }
            e = NW->clk_still ? 99999 : UPTIME_MS - NW->flp_at[i];
            ck_rect(cx[i] + 2, 4, 80, 59, 7, 0x000000, 160);            /* shadow */
            if (e >= FLIP_MS) {
                ck_flipleaf(cx[i], nw, 1, 256, 0); ck_flipleaf(cx[i], nw, 0, 256, 0);
            } else {
                ck_flipleaf(cx[i], nw, 1, 256, 0);                         /* behind: the new top ... */
                ck_flipleaf(cx[i], NW->flp_old[i], 0, 256, 0);             /* ... and the old bottom, until the leaf lands */
                if (e < FLIP_MS / 2) ck_flipleaf(cx[i], NW->flp_old[i], 1, 256 * (FLIP_MS / 2 - e) / (FLIP_MS / 2), e * 150 / (FLIP_MS / 2));   /* the old top folding down */
                else ck_flipleaf(cx[i], nw, 0, 256 * (e - FLIP_MS / 2) / (FLIP_MS / 2), (FLIP_MS - e) * 150 / (FLIP_MS / 2));             /* the new bottom swinging into place */
            }
            ck_rect(cx[i], 31, 80, 2, 0, 0x101010, 255);                 /* the split */
            ck_rect(cx[i] - 1, 27, 3, 9, 1, 0x50525A, 255);              /* hinges */
            ck_rect(cx[i] + 78, 27, 3, 9, 1, 0x50525A, 255);
        }
        ck_rect(87, 22, 6, 6, 3, 0xC8C8C8, CK_NOW % 1000 < 500 ? 255 : 110);   /* the colon, blinking softly */
        ck_rect(87, 38, 6, 6, 3, 0xC8C8C8, CK_NOW % 1000 < 500 ? 255 : 110);
    } else if ((CLK_ON(3) && st == 3)) { ck_vfd(t);         /* Retro LCD: an appliance display (microwave, stove, VCR) */
    } else if ((CLK_ON(4) && st == 4)) {                                 /* Pixel: chunky blocks, a colour each, a hard shadow */
        static const s32 dx[4] = {20, 62, 118, 160};
        static const u32 pal[4] = {0xFF5C5C, 0xFFAA3C, 0x5AC8FF, 0xA078FF};
        u32 hop = CK_NOW / 250 % 8, blink = CK_NOW % 1000 < 500;
        for (i = 0; i < 4; i++) {
            s32 y = hop == i ? 29 : 32;                   /* hopping in turn, like a game's idle sprites (whole pixels: it's pixel art) */
            ck_digit(3, (u32)(t[pos[i]] - '0'), dx[i] + 3, 35, 0x32204A, 0, 0);
            ck_digit(3, (u32)(t[pos[i]] - '0'), dx[i], y, pal[i], 0, 0);
        }
        ck_rect(89, 21, 7, 7, 0, 0x32204A, 255); ck_rect(86, 18, 7, 7, 0, blink ? 0xF0F0F0 : 0x6A6A78, 255);   /* the colon, as blocks, blinking */
        ck_rect(89, 39, 7, 7, 0, 0x32204A, 255); ck_rect(86, 36, 7, 7, 0, blink ? 0xF0F0F0 : 0x6A6A78, 255);
    } else if ((CLK_ON(5) && st == 5)) {                                 /* Candy: bubbly pastel digits with a dark rim and a shine */
        static const s32 dx[4] = {21, 62, 118, 159}, dy[4] = {30, 34, 29, 33};
        static const u32 fill[4] = {0xFF8FBA, 0x7EE8BE, 0xFFD666, 0xB4A0FF}, rim[4] = {0xAA3C6E, 0x288C64, 0xAF7814, 0x5A46B4};
        for (i = 0; i < 4; i++) {
            u32 d = (u32)(t[pos[i]] - '0');
            s32 y = dy[i] + SIN[(CK_NOW / 8 + i * 64) & 255] / 64;   /* a gentle jelly bob, each in its own time */
            ck_digit(5, d, dx[i], y + 2, rim[i], 0, 0);
            ck_digit(4, d, dx[i], y, fill[i], 0, 0);
            ck_rect(dx[i] - 10, y - 16, 6, 6, 3, 0xFFFFFF, 140 + (u32)(SIN[(CK_NOW / 5 + i * 40) & 255] + 127) / 3);   /* the shine glints */
        }
        ck_rect(85, 20, 10, 10, 5, 0xFF8FBA, 255);
        ck_rect(85, 36, 10, 10, 5, 0x7EE8BE, 255);
    } else if ((CLK_ON(7) && st == 7)) { ck_doodles(t);    /* Doodle: marker outlines, coloured hatching, lines that boil like a hand-drawn cartoon */
    } else if ((CLK_ON(8) && st == 8)) {                                 /* Binary: a column of LEDs per digit (8 4 2 1, top down): amber for the hours,
                                                             cyan for the minutes; dim sockets for the unlit ones; the plain digit small underneath */
        static const s32 cx[4] = {33, 63, 117, 147};
        static const u8 bits[4] = {2, 4, 3, 4};           /* hours 0-2 | 0-9 : minutes 0-5 | 0-9 */
        u32 j;
        for (i = 0; i < 4; i++) {
            u32 d = (u32)(t[pos[i]] - '0'), led = i < 2 ? 0xFFB23F : 0x3FD5FF, r, c2;
            for (j = 0; j < 4; j++) {
                s32 y = 6 + (s32)j * 12;
                u32 bit = 3 - j;                          /* top row = 8 */
                if (bit >= bits[i]) continue;             /* (no LED: that digit never gets so big) */
                if ((d >> bit) & 1) {
                    ck_disc(cx[i], y, 8, led, 45); ck_disc(cx[i], y, 6, led, 110);   /* the glow */
                    ck_disc(cx[i], y, 5, led, 255); ck_disc(cx[i], y, 3, mix_rgb(led, 0xFFFFFF, 80 + (u32)(SIN[(CK_NOW / 6 + j * 30 + i * 50) & 255] + 127) / 3), 255); ck_disc(cx[i] - 2, y - 2, 1, 0xFFFFFF, 220);   /* breathing */
                } else { ck_disc(cx[i], y, 5, 0x3A4252, 255); ck_disc(cx[i], y, 4, 0x1A1E28, 255); }
            }
            for (r = 0; r < 7; r++) for (c2 = 0; c2 < 5; c2++)   /* the plain digit, small, so it reads at a glance */
                if ((CK_DM[d][r] >> (4 - c2)) & 1) ck_dot(cx[i] - 2 + (s32)c2, 55 + (s32)r, led, 170);
        }
        ck_disc(90, 18, 2, 0xC8CCD8, CK_NOW % 1000 < 500 ? 220 : 70); ck_disc(90, 30, 2, 0xC8CCD8, CK_NOW % 1000 < 500 ? 220 : 70);   /* the seconds */
    } else if ((CLK_ON(9) && st == 9)) { ck_ufo(t);         /* UFO: a cow being beamed up */
    } else if ((CLK_ON(11) && st == 11)) {                                /* Dot matrix, Nothing OS style: crisp round white dots all the same size, no glow,
                                                             no grid of dead dots; the colon in Nothing's red, blinking each second */
        static const s32 dx[4] = {14, 50, 104, 140};
        u32 row, col, on = (CK_NOW / 1000) & 1 ? 255 : 40;
        for (i = 0; i < 4; i++) {
            u32 g = (u32)(t[pos[i]] - '0');
            for (row = 0; row < 7; row++) for (col = 0; col < 5; col++) if ((CK_DM[g][row] >> (4 - col)) & 1)
                ck_rdot(dx[i] + (s32)col * 6 + 3, 11 + (s32)row * 6 + 3, 40, 0xF2F2F2, 255);   /* 2.5 px round: big dots, small gaps */
        }
        ck_rdot(90, 26, 40, 0xD71921, on); ck_rdot(90, 38, 40, 0xD71921, on);
    } else if ((CLK_ON(12) && st == 12)) { ck_sixties(t);
    } else if ((CLK_ON(13) && st == 13)) { ck_seventies(t);
    } else if ((CLK_ON(14) && st == 14)) { ck_eighties(t);
    } else if ((CLK_ON(15) && st == 15)) { ck_nineties(t);
    } else if ((CLK_ON(16) && st == 16)) {                                /* Psychedelic melt: big glossy digits of swirled neon slime, dripping */
        static const s32 dx[4] = {21, 61, 119, 159};
        u32 ph = CK_NOW / 60;
        NW->trip_font = 27;                               /* (Bowlby One: big and bold, for the slime) */
        for (i = 0; i < 4; i++) ck_trip((u32)(t[pos[i]] - '0'), dx[i], 28, ph, i, 0);
        NW->trip_font = 0;
        for (k = 0; k < 2; k++) {                         /* the colon: two glossy drops, one with a drip */
            s32 y = k ? 38 : 21 + SIN[(ph * 4) & 255] / 120; u32 c = ck_slime(ph * 2 + k * 90);
            ck_disc(90, y, 5, 0x2A0A3A, 220); ck_disc(90, y, 4, c, 255); ck_disc(88, y - 2, 1, 0xFFFFFF, 230);
            if (k) { ck_disc(90, y + 6 + (s32)(ph % 20) / 4, 2, 0x2A0A3A, 200); ck_disc(90, y + 6 + (s32)(ph % 20) / 4, 1, c, 255); }
        }
    } else if ((CLK_ON(17) && st == 17)) {                                /* Kaleidoscope: heavy digits filled with a turning mosaic of jewel facets */
        static const s32 dx[4] = {21, 61, 119, 159};
        static const u32 jw[4] = {0x6A3FB5, 0x2EC4B6, 0xE0457B, 0xF2B84B};
        u32 ph = CK_NOW / 60;
        NW->trip_font = 29;                               /* (Archivo Black) */
        for (i = 0; i < 4; i++) ck_trip((u32)(t[pos[i]] - '0'), dx[i], 32, ph, i, 1);
        NW->trip_font = 0;
        for (k = 0; k < 2; k++) {                         /* the colon: two little mosaic squares, their facets turning */
            s32 y = k ? 40 : 23, q;
            ck_rect(84, y - 6, 13, 13, 1, 0x16203A, 255);
            for (q = 0; q < 4; q++) {
                s32 ax = q == 0 ? 86 : q == 1 ? 94 : q == 2 ? 94 : 86, ay = q < 2 ? y - 4 : y + 4, bx = q == 0 ? 94 : q == 1 ? 94 : q == 2 ? 86 : 86, by = q == 0 ? y - 4 : q == 1 ? y + 4 : q == 2 ? y + 4 : y - 4;
                ck_tri_aa(90, y, ax, ay, bx, by, jw[(q + ph / 8 + k) % 4], 255);
            }
        }
    } else if ((CLK_ON(18) && st == 18)) {                                /* Op-art: a Vasarely checkerboard in each digit, a bulge rolling through */
        static const s32 dx[4] = {21, 62, 118, 159};
        NW->trip_font = 31;                               /* (Righteous: round geometric digits) */
        for (i = 0; i < 4; i++) ck_trip((u32)(t[pos[i]] - '0'), dx[i], 32, CK_NOW / 60, i, 4);
        NW->trip_font = 0;
        for (k = 0; k < 2; k++) { s32 y = k ? 41 : 23; ck_circle_aa(90, y, 4, 0xF4F4F4, 255); ck_circle_aa(90, y, 2, 0xF4F4F4, 255); ck_rdot(90, y, 12, 0xF4F4F4, 255); }   /* the colon: little target rings */
    } else if ((CLK_ON(19) && st == 19)) {                                /* 3D blocks: glossy toy blocks (Bungee), a primary colour each; the depth swings
                                                             slowly left and right as if they turned in space; lit top edges */
        static const s32 dx[4] = {21, 61, 119, 159};
        static const u32 face[4] = {0xE53935, 0xFDD835, 0x1E88E5, 0x43A047};
        s32 sw = SIN[(CK_NOW / 24) & 255], k2;            /* -127..127: which way the depth runs */
        for (i = 0; i < 4; i++) {
            u32 d = (u32)(t[pos[i]] - '0');
            s32 bob = SIN[(CK_NOW / 10 + i * 50) & 255] / 90;
            for (k2 = 7; k2 >= 1; k2--) ck_digit(33, d, dx[i] + sw * k2 / 160, 30 + bob + k2, mix_rgb(face[i], 0x000000, 120 + (u32)k2 * 12), 0, 0);   /* the depth */
            ck_digit(33, d, dx[i] - 1, 29 + bob, mix_rgb(face[i], 0xFFFFFF, 150), 0, 0);   /* light on the top-left edges */
            ck_digit(33, d, dx[i], 30 + bob, face[i], 0, 0);
        }
        for (k = 0; k < 2; k++) { s32 y = k ? 40 : 22, k3; for (k3 = 4; k3 >= 1; k3--) ck_rect(87 + sw * k3 / 160, y + k3, 7, 7, 2, 0x5A5A66, 255); ck_rect(87, y, 7, 7, 2, 0xF4F4F4, 255); }
    } else if ((CLK_ON(24) && st == 24)) { ck_balloons(t);
    } else if ((CLK_ON(25) && st == 25)) { ck_neonsign(t);
    } else if ((CLK_ON(26) && st == 26)) { ck_stained(t);
    } else if ((CLK_ON(27) && st == 27)) { ck_kawaii(t);
    } else if ((CLK_ON(28) && st == 28)) { ck_cat(t);
    } else if ((CLK_ON(29) && st == 29)) { ck_circuit(t);
    } else if ((CLK_ON(30) && st == 30)) { ck_sky(t, ap);
    } else if ((CLK_ON(22) && st == 22)) {                                /* Space: planets as the clock's hands (see ck_space) */
        ck_space(t);
    } else if ((CLK_ON(23) && st == 23)) {                                /* Angel numbers (see ck_spirit) */
        ck_spirit(t, NW->clk_capt);
    } else if ((CLK_ON(21) && st == 21)) {                                /* Seasons: the look follows the date (see ck_seasons) */
        ck_seasons(t);
    } else if ((CLK_ON(20) && st == 20)) {                                /* Lava lamp: the wax becomes the time (see ck_lava) */
        ck_lava(t);
    }
    clk_ampm_draw(st, ap, low);
}

/* am / pm in the style, beside the time (x 182-214): raised (Classic, Banner) or on the line (Big) */
static void clk_ampm_draw(u32 st, const char *ap, u32 low)
{
    u32 g0, k;
    s32 cy = low ? 46 : 14;
    if ((ap[0] != 'a' && ap[0] != 'p' && ap[0] != 'A' && ap[0] != 'P')) return;
    g0 = (ap[0] == 'a' || ap[0] == 'A') ? 0 : 1;
    for (k = 0; k < 2; k++) {
        u32 g = k ? 2 : g0;                               /* a/p, then m */
        s32 cx = 189 + (s32)k * 16;
        if ((CLK_ON(19) && st == 19)) { s32 sw = SIN[(CK_NOW / 24) & 255], k3; for (k3 = 3; k3 >= 1; k3--) ck_digit(34, g, cx + sw * k3 / 160, cy + k3, 0x2A2A33, 0, 0); ck_digit(34, g, cx, cy, k ? 0x1E88E5 : 0xE53935, 0, 0); }   /* little 3D letters */
        else         if ((CLK_ON(18) && st == 18)) {                   /* op-art: black and white letters, swapping back and forth */
            u32 inv = ((CK_NOW / 900) + k) & 1, fg = inv ? 0x0A0A0A : 0xF4F4F4, bg = inv ? 0xF4F4F4 : 0x0A0A0A;
            ck_digit(32, g, cx - 1, cy, bg, 0, 0); ck_digit(32, g, cx + 1, cy, bg, 0, 0); ck_digit(32, g, cx, cy - 1, bg, 0, 0); ck_digit(32, g, cx, cy + 1, bg, 0, 0);
            ck_digit(32, g, cx, cy, fg, 0, 0); }
        else if ((CLK_ON(1) && st == 1)) ck_digit(8, g, cx, cy, 0xFF6A10, 230, 0xFFB560);
        else if ((CLK_ON(2) && st == 2)) { if (!k) { ck_rect(180, cy - 11, 34, 22, 5, 0x2C2E34, 255); ck_rect(180, cy, 34, 1, 0, 0x101010, 255); } ck_digit(9, g, cx, cy, 0xF0F0F0, 0, 0); }
        else if ((CLK_ON(3) && st == 3)) ck_digit(10, g, cx, cy, 0x46F5C8, 120, 0xA8FFE6);   /* the display's own AM / PM indicator */
        else if ((CLK_ON(4) && st == 4)) { ck_digit(11, g, cx + 2, cy + 2, 0x32204A, 0, 0); ck_digit(11, g, cx, cy, k ? 0x5AC8FF : 0xFFAA3C, 0, 0); }
        else if ((CLK_ON(5) && st == 5)) { ck_digit(13, g, cx, cy + 1, k ? 0x5A46B4 : 0xAA3C6E, 0, 0); ck_digit(12, g, cx, cy, k ? 0xB4A0FF : 0xFF8FBA, 0, 0); }
        else if ((CLK_ON(7) && st == 7)) ck_digit(15, g, cx, cy, 0xF5F0E1, 0, 0);
        else if ((CLK_ON(8) && st == 8)) { u32 rr, cc; for (rr = 0; rr < 7; rr++) for (cc = 0; cc < 5; cc++) if ((CK_DM[10 + g][rr] >> (4 - cc)) & 1) ck_rdot(cx - 7 + (s32)cc * 3, cy - 10 + (s32)rr * 3, 16, k ? 0x3FD5FF : 0xFFB23F, 255); }   /* little LEDs, like the clock */
        else if ((CLK_ON(11) && st == 11)) { u32 rr, cc; for (rr = 0; rr < 7; rr++) for (cc = 0; cc < 5; cc++) if ((CK_DM[10 + g][rr] >> (4 - cc)) & 1) ck_rdot(cx - 7 + (s32)cc * 3, cy - 10 + (s32)rr * 3, 18, 0xF2F2F2, 255); }   /* g: a p m -> glyphs 10 11 12 */
        else if ((CLK_ON(12) && st == 12)) ck_digit(21, g, cx, cy, 0xFF4FA3, 0, 0);
        else if ((CLK_ON(13) && st == 13)) { ck_digit(55, g, cx + 1, cy + 1, 0x3A1A10, 0, 0); ck_digit(55, g, cx, cy, 0xFBA43C, 0, 0); }   /* Bagel, sunset orange */
        else if ((CLK_ON(14) && st == 14)) ck_digit(22, g, cx, cy, 0x2DE2E6, 200, 0xE8F7FF);
        else if ((CLK_ON(15) && st == 15)) { ck_digit(23, g, cx + 2, cy + 2, 0xFF2E93, 0, 0); ck_digit(23, g, cx, cy, 0xFFE12B, 0, 0); }
        else if ((CLK_ON(16) && st == 16)) { ck_digit(28, g, cx + 1, cy + 1, 0x2A0A3A, 0, 0); ck_digit(28, g, cx - 1, cy, 0x2A0A3A, 0, 0); ck_digit(28, g, cx, cy, ck_slime(CK_NOW / 30 + k * 60), 0, 0); ck_dot(cx - 3, cy - 4, 0xFFFFFF, 200); }   /* slime letters */
        else if ((CLK_ON(17) && st == 17)) { NW->trip_font = 30; ck_trip(g, cx, cy, CK_NOW / 60, k, 1); NW->trip_font = 0; }   /* mosaic letters too */
        else if ((CLK_ON(20) && st == 20)) ck_digit(36, g, cx, cy, k ? 0xFFC93F : 0xFF6A2A, 120, k ? 0xFFE9A8 : 0xFFB08A);   /* glowing wax letters */
        else if ((CLK_ON(21) && st == 21)) {             /* in the town's own letters, the season's colour */
            static const u32 sf[4] = {0xE3F4FF, 0xFF9EC7, 0xFFC23C, 0xE8743B};
            u32 bl, mo, dy, se = ck_season(&bl, &mo, &dy);
            if (bl > 128) se = (se + 1) % 4;
            ck_digit(38, g, cx + 1, cy + 1, 0x2A2A33, 0, 0); ck_digit(38, g, cx, cy, sf[se], 0, 0); }
        else if ((CLK_ON(22) && st == 22)) ck_digit(40, g, cx, cy, 0x9FC3FF, 110, 0xF4F8FF);
        else if ((CLK_ON(23) && st == 23)) ck_digit(42, g, cx, cy, 0xF2D58A, 70, 0xF6DFA0);   /* engraved gold, like the time */
        else if ((CLK_ON(24) && st == 24)) { ck_digit(44, g, cx + 1, cy + 1, 0x7A5410, 0, 0); ck_digit(44, g, cx, cy, 0xF2C24E, 0, 0); ck_digit(44, g, cx - 1, cy - 1, 0xFFF0C0, 0, 0); ck_digit(44, g, cx, cy, 0xF2C24E, 0, 0); }   /* little foil letters */
        else if ((CLK_ON(25) && st == 25)) ck_digit(56, g, cx, cy, 0xFF3B2F, 255, 0xFFD0C8);   /* multi-line letters, like little tubes */
        else if ((CLK_ON(26) && st == 26)) {             /* each letter its own leaded glass */
            static const u32 gl[3] = {0x14915A, 0x1F4FC4, 0xC0172E};
            ck_digit(46, g, cx - 1, cy, 0x3C3C42, 0, 0); ck_digit(46, g, cx + 1, cy, 0x3C3C42, 0, 0); ck_digit(46, g, cx, cy - 1, 0x3C3C42, 0, 0); ck_digit(46, g, cx, cy + 1, 0x3C3C42, 0, 0);
            ck_digit(46, g, cx, cy, gl[(g * 2 + k) % 3], 50, mix_rgb(gl[(g * 2 + k) % 3], 0xFFFFFF, 60)); }
        else if ((CLK_ON(27) && st == 27)) { ck_digit(48, g, cx - 1, cy, 0xFFFFFF, 0, 0); ck_digit(48, g, cx + 1, cy, 0xFFFFFF, 0, 0); ck_digit(48, g, cx, cy - 1, 0xFFFFFF, 0, 0); ck_digit(48, g, cx, cy + 1, 0xFFFFFF, 0, 0); ck_digit(48, g, cx, cy, k ? 0xB9A2FF : 0xFF9ECF, 0, 0); }   /* little sticker letters */
        else if ((CLK_ON(9) && st == 9)) { ck_digit(54, g, cx + 1, cy + 1, 0x1E3A1E, 0, 0); ck_digit(54, g, cx, cy, 0x9BE15D, 0, 0); }   /* cartoon green */
        else if ((CLK_ON(28) && st == 28)) { ck_digit(50, g, cx + 2, cy + 2, 0x2EC4B6, 0, 0); ck_digit(50, g, cx, cy, 0xE0283A, 0, 0); }   /* diner script */
        else if ((CLK_ON(29) && st == 29)) ck_digit(52, g, cx, cy, 0xF4F4F4, 0, 0);   /* silkscreen */
        else if ((CLK_ON(30) && st == 30)) ck_digit(57, g, cx, cy, 0xF4F2FF, 40, 0xFFFFFF);   /* a smoky script */
        else if (st >= 18) { ck_digit(13, g, cx, cy, 0x0A0A0A, 0, 0); ck_digit(12, g, cx, cy, 0xF4F4F4, 0, 0); }
    }
}

static void clk_release(void)
{
    if (NW->clk_img) { lv_obj_set_size(NW->clk_img, 0, 0); lv_img_set_src(NW->clk_img, sc_blank); }
    if (NW->clk_pimg) { lv_obj_set_size(NW->clk_pimg, 0, 0); lv_img_set_src(NW->clk_pimg, sc_blank); NW->clk_pdrawn = 0xFF; }
    if (NW->clk_lava) { lv_mem_free_fn(NW->clk_lava); NW->clk_lava = 0; }
    if (NW->clk_blk) lv_mem_free_fn(NW->clk_blk);
    if (NW->clk_tmp) lv_mem_free_fn(NW->clk_tmp);
    NW->clk_blk = 0; NW->clk_tmp = 0;
}

static void tick_clock(void)
{
    lv_obj_t *scr = UI_OBJ(UI_BASE, UI_CLOCK), *lab;
    u32 st = NW->clk_style, i, fresh = 0;
    if (st > 30 || !((NW_CLK_MASK >> st) & 1)) st = 0;
    if (!scr || lv_scr_act() != scr) {
        u32 prev = NW->clk_prev && NW->active == VP_SETTINGS;   /* the Settings preview draws in the same memory */
        if (NW->clk_blk && !prev) clk_release();
        return;
    }
    lab = UI_OBJ(UI_BASE, UI_CTIME);
    if (!lab) return;
    if (st == 0) {                                        /* Classic: the stock text, nothing of ours */
        if (NW->clk_hidden) { style_text_opa(lab, 255, 0); NW->clk_hidden = 0; }
        if (UI_OBJ(UI_BASE, UI_CPM)) style_text_opa(UI_OBJ(UI_BASE, UI_CPM), 255, 0);
        if (NW->clk_blk) clk_release();
        return;
    }
    if (!NW->clk_img) { NW->clk_img = lv_img_create(scr); lv_obj_set_size(NW->clk_img, 0, 0); NW->clk_applied = 0xFFFFFFFFu; }
    if (!NW->clk_blk) {
        u32 tw = CLK_MAXW + 2 * CK_PAD, th = CLK_MAXH + 2 * CK_PAD;   /* the largest cell + glow room, 3 planes */
        NW->clk_blk = safe_alloc(16 + CLK_W * CLK_H * 3);
        NW->clk_tmp = NW->clk_blk ? lv_mem_alloc(CLK_MAXW * CLK_MAXH + 3 * tw * th) : 0;
        if (!NW->clk_blk || !NW->clk_tmp) { clk_release(); return; }
        NW->clk_blk[0] = 5u | ((u32)CLK_W << 10) | ((u32)CLK_H << 21);
        NW->clk_blk[1] = CLK_W * CLK_H * 3;
        NW->clk_blk[2] = (u32)(NW->clk_blk + 4);
        NW->clk_drawn = 0xFF;
    }
    for (i = 0; i < 5; i++) if (NW->clk_time[i] != CLK_TEXT[i]) fresh = 1;
    {   /* am / pm: the stock label's text ("am", "pm", or nothing in 24-hour time); the style draws it, the label hides */
        lv_obj_t *pm = UI_OBJ(UI_BASE, UI_CPM);
        const char *ap = pm ? *(const char **)((u8 *)pm + 32) : 0;
        char a0 = ap ? ap[0] : 0, a1 = a0 ? ap[1] : 0;
        if (a0 != NW->clk_ampm[0] || a1 != NW->clk_ampm[1]) { NW->clk_ampm[0] = a0; NW->clk_ampm[1] = a1; NW->clk_ampm[2] = 0; fresh = 1; }
        if (pm) style_text_opa(pm, 0, 0);
    }
    if (NW->clk_drawn != st || (NW->clk_applied >> 16) != NW->clk_layout) fresh = 1;
    if (!NW->clk_still && st && (u32)(UPTIME_MS - NW->clk_anim_at) >= (st == 20 ? 170u : 140u)) { NW->clk_anim_at = UPTIME_MS; NW->clk_phase++; fresh = 1; }   /* every face moves (unless held still) */
    if ((CLK_ON(2) && st == 2) && ((u32)(UPTIME_MS - NW->flp_at[0]) < FLIP_MS + 100 || (u32)(UPTIME_MS - NW->flp_at[1]) < FLIP_MS + 100) && (u32)(UPTIME_MS - NW->clk_anim_at) >= 45) { NW->clk_anim_at = UPTIME_MS; fresh = 1; }   /* a flip in progress */   /* bobbing, flicker */   /* orbits, orbs */
    if (CLK_TEXT[2] != ':' || CLK_TEXT[0] < '0' || CLK_TEXT[0] > '9') return;   /* not written yet */
    if (fresh) {
        for (i = 0; i < 5; i++) NW->clk_time[i] = CLK_TEXT[i];
        NW->clk_drawn = (u8)st;
        NW->clk_capt[0] = 0;
        clk_draw(st, NW->clk_time, NW->clk_ampm, NW->clk_layout == 1);
        {   /* the Angel numbers caption, just under the time (only while an angel number shows) */
            u32 idx = (NW->clk_layout < 3 ? NW->clk_layout : 0) * 2 + (NW->clk_side & 1);
            if (NW->clk_capt[0] && (!NW->clk_cap || NW->clk_caphost != scr)) {
                NW->clk_cap = new_label(scr, 0, 0, 180, 16, FONT_BOLD_12, 0xFFD970, ALIGN_CENTER, LONG_DOT);
                NW->clk_caphost = scr;
            }
            if (NW->clk_cap && NW->clk_caphost == scr) {
                lv_obj_set_pos(NW->clk_cap, CLK_POS[idx][13][0], CLK_POS[idx][13][1] + 62);
                lv_label_set_text(NW->clk_cap, NW->clk_capt);
            }
        }
        lv_img_set_src(NW->clk_img, NW->clk_blk);
        lv_obj_set_size(NW->clk_img, CLK_W, CLK_H);
        lv_obj_invalidate(NW->clk_img);
    }
    if (!NW->clk_hidden) { style_text_opa(lab, 0, 0); NW->clk_hidden = 1; }
}

/* Settings: the picked clock style, drawn live (the real time) at the top of the Settings screen */
static void clk_preview_tick(void)
{
    lv_obj_t *scr = NW->scr[VP_SETTINGS];
    u32 st = NW->clk_prev ? NW->clk_prev - 1u : 0, i, fresh = 0;
    u32 on = NW->clk_prev && NW->active == VP_SETTINGS && scr && lv_scr_act() == scr && st && st <= 30 && ((NW_CLK_MASK >> st) & 1);
    if (!on) { if (NW->clk_pimg && NW->clk_phost == scr && NW->clk_pdrawn != 0xFF) { lv_obj_set_size(NW->clk_pimg, 0, 0); NW->clk_pdrawn = 0xFF; } return; }
    if (CLK_TEXT[2] != ':' || CLK_TEXT[0] < '0' || CLK_TEXT[0] > '9') return;
    if (!NW->clk_blk) {
        u32 tw = CLK_MAXW + 2 * CK_PAD, th = CLK_MAXH + 2 * CK_PAD;
        NW->clk_blk = safe_alloc(16 + CLK_W * CLK_H * 3);
        NW->clk_tmp = NW->clk_blk ? lv_mem_alloc(CLK_MAXW * CLK_MAXH + 3 * tw * th) : 0;
        if (!NW->clk_blk || !NW->clk_tmp) { clk_release(); return; }
        NW->clk_blk[0] = 5u | ((u32)CLK_W << 10) | ((u32)CLK_H << 21);
        NW->clk_blk[1] = CLK_W * CLK_H * 3;
        NW->clk_blk[2] = (u32)(NW->clk_blk + 4);
        NW->clk_pdrawn = 0xFF;
    }
    if (!NW->clk_pimg || NW->clk_phost != scr) {          /* (the Settings screen can be built again) */
        NW->clk_pimg = lv_img_create(scr); NW->clk_phost = scr;
        lv_obj_set_pos(NW->clk_pimg, 52, 16); lv_obj_set_size(NW->clk_pimg, 0, 0);
        NW->clk_pdrawn = 0xFF;
    }
    for (i = 0; i < 5; i++) if (NW->clk_ptime[i] != CLK_TEXT[i]) fresh = 1;
    if (!NW->clk_still && st && (u32)(UPTIME_MS - NW->clk_anim_at) >= (st == 20 ? 170u : 140u)) { NW->clk_anim_at = UPTIME_MS; NW->clk_phase++; fresh = 1; }   /* every face moves (unless held still) */
    if ((CLK_ON(2) && st == 2) && ((u32)(UPTIME_MS - NW->flp_at[0]) < FLIP_MS + 100 || (u32)(UPTIME_MS - NW->flp_at[1]) < FLIP_MS + 100) && (u32)(UPTIME_MS - NW->clk_anim_at) >= 45) { NW->clk_anim_at = UPTIME_MS; fresh = 1; }   /* a flip in progress */   /* bobbing, flicker */
    if (fresh || NW->clk_pdrawn != st) {
        lv_obj_t *pm = UI_OBJ(UI_BASE, UI_CPM);
        const char *ap = pm ? *(const char **)((u8 *)pm + 32) : 0;
        char a[3] = {ap ? ap[0] : 0, ap && ap[0] ? ap[1] : 0, 0};
        for (i = 0; i < 5; i++) NW->clk_ptime[i] = CLK_TEXT[i];
        clk_draw(st, NW->clk_ptime, a, 0);
        NW->clk_pdrawn = (u8)st;
        NW->clk_drawn = 0xFF;                             /* the clock page draws its own again when it's back */
        lv_img_set_src(NW->clk_pimg, NW->clk_blk);
        lv_obj_set_size(NW->clk_pimg, CLK_W, CLK_H);
        lv_obj_invalidate(NW->clk_pimg);
    }
}
#endif

/* Free the scene canvas. First every page's canvas picture is pointed at a tiny permanent blank image: a page
   drawn later (its own scene not there yet) must never read the freed block (that crashed the screen). */
static const u16 sc_dot = 0x1082;
static const u32 sc_blank[3] = {4u | (1u << 10) | (1u << 21), 2, (u32)&sc_dot};
static void sc_release(void)
{
    u32 vp, i;
    for (vp = 0; vp <= VP_COUNT; vp++) {
        if (!NW->scv_img[vp]) continue;
        lv_obj_set_size(NW->scv_img[vp], 0, 0);
        lv_img_set_src(NW->scv_img[vp], sc_blank);
        NW->sc_src_set = 0;
        for (i = 0; i < 12; i++) lv_label_set_text(NW->scv_lbl[vp][i], "");
        for (i = 0; i < 12; i++) NW->sc_lm[i].l = 0;     /* (the label cache no longer matches) */
    }
    if (NW->sc_blk) lv_mem_free_fn(NW->sc_blk);
    NW->sc_blk = 0; NW->sc_px = 0;
}

/* PC-drawn pages never show a bare dark screen. Until the page's drawing arrives, a card: its name in the accent and a
   short accent bar on a track, with
     - the PC there (it sent something in the last 20 s, or drew in the last 10 minutes): "Syncing" with moving dots,
       the bar sliding (over Bluetooth a drawing can take a few seconds);
     - no PC, on the pages that have nothing to show without it (System, Wi-Fi, Storage, Pet, Radar): "Waiting for
       your computer" and what to do, the bar still.
   Only the card's small area is redrawn. */
#define SY_CARD_ONLY(vp) ((vp) == VP_SYSTEM || (vp) == VP_WIFI || (vp) == VP_DRIVES || (vp) == VP_PET || (vp) == VP_RADAR)
static void sync_card(u32 show)
{
    static const char *const VPN[VP_COUNT + 1] = {"", "SPOTIFY", "SYSTEM", "POMODORO", "WI-FI", "NOTES", "STORAGE", "PET",
                                                  "SETTINGS", "", "APPS", "PET GAMES", "FISH TANK", "RADAR", "DVD", "TINY TOWN"};
    static const char *const APN[8] = {"MOON", "CRYPTO", "AGENDA", "TYPING", "CLIPBOARD", "DICE", "VISUALIZER", "NOTIFICATIONS"};
    static const char *const DOTS[4] = {"Syncing", "Syncing .", "Syncing . .", "Syncing . . ."};
    u32 a = NW->active, mode, i;
    if (a > VP_COUNT || !NW->sy_title[a]) return;
    {
        u32 pc = (NW->sc_last_commit && (u32)(UPTIME_MS - NW->sc_last_commit) < 600000u) || (NW->pc_at && (u32)(UPTIME_MS - NW->pc_at) < 20000u);
        u32 up = show && NW->sc_px && NW->sc_src_set == NW->scv_img[a];
        mode = up || (a == VP_APPS && NW->vz_on) ? 0 : pc ? 1 : SY_CARD_ONLY(a) ? 2 : 0;
    }
    if (a == VP_APPS && mode && NW->sy_on[a] && NW->sy_app != NW->app_cur) NW->sy_on[a] = 0;   /* another app: new name */
    if (mode != NW->sy_on[a]) {
        NW->sy_on[a] = (u8)mode;
        if (mode) {
            NW->sy_app = NW->app_cur;
            lv_label_set_text(NW->sy_title[a], a == VP_APPS ? APN[NW->app_cur & 7] : VPN[a]);
            style_text_color(NW->sy_title[a], lv_color_hex(C_ACCENT), 0);
            lv_label_set_text(NW->sy_sub[a], mode == 1 ? DOTS[0] : "Waiting for your computer");
            lv_label_set_text(NW->sy_hint[a], mode == 1 ? "" : "Open ND104 Studio, by cable or Bluetooth");
            lv_obj_set_size(NW->sy_track[a], 120, 4);
            style_bg_color(NW->sy_bar[a], lv_color_hex(C_ACCENT), 0);
            lv_obj_set_size(NW->sy_bar[a], 30, 4);
            lv_obj_set_pos(NW->sy_bar[a], mode == 1 ? 100 : 145, 120);
            NW->sy_step = 0; NW->sy_at = UPTIME_MS;
        } else {
            lv_label_set_text(NW->sy_title[a], ""); lv_label_set_text(NW->sy_sub[a], ""); lv_label_set_text(NW->sy_hint[a], "");
            lv_obj_set_size(NW->sy_track[a], 0, 0); lv_obj_set_size(NW->sy_bar[a], 0, 0);
        }
    }
    if (mode != 1 || (u32)(UPTIME_MS - NW->sy_at) < 90) return;
    NW->sy_at = UPTIME_MS;
    i = ++NW->sy_step % 36;                                   /* the bar goes along the track and back */
    lv_obj_set_pos(NW->sy_bar[a], 100 + (s32)(i < 18 ? i : 36 - i) * 5, 120);
    if (NW->sy_step % 5 == 0) lv_label_set_text(NW->sy_sub[a], DOTS[(NW->sy_step / 5) & 3]);
}

static void tick_scene(void)
{
    /* the scene is for an app on the Apps page (0-7) or for a page (0x80 | page) */
    u32 vp = NW->sc_app & 0x80 ? NW->sc_app & 0x7F : VP_APPS;
    u32 show = NW->sc_live_len && NW->active == vp && vp <= VP_COUNT && NW->scv_img[vp]
             && (vp != VP_APPS || (NW->sc_app == NW->app_cur && !NW->vz_on));
    if (NW->active <= VP_COUNT && NW->scv_img[NW->active] && NW->sc_host != NW->active) {   /* this page's own objects */
        u32 i;
        if (NW->sc_img) { lv_obj_set_size(NW->sc_img, 0, 0); for (i = 0; i < 12; i++) lv_label_set_text(NW->sc_lbl[i], ""); }
        for (i = 0; i < 12; i++) NW->sc_lm[i].l = 0;     /* (the label cache no longer matches) */
        NW->sc_host = NW->active;
        NW->sc_img = NW->scv_img[NW->active];
        if (!NW->sc_px) { lv_obj_set_size(NW->sc_img, 0, 0); lv_img_set_src(NW->sc_img, sc_blank); }
        NW->sc_src_set = 0;                               /* (another page's image: show the picture again) */
        for (i = 0; i < 12; i++) NW->sc_lbl[i] = NW->scv_lbl[NW->active][i];
        NW->sc_shown = NW->sc_seq - 1;
    }
    if (!NW->sc_img) return;
    {   /* the curtain: while the PC is drawing scenes (a frame in the last 10 minutes), the old plain layout
           never peeks through, not even before this page's first frame arrives */
        u32 a = NW->active, on = ((NW->sc_last_commit && (u32)(UPTIME_MS - NW->sc_last_commit) < 600000u)
                                  || (NW->pc_at && (u32)(UPTIME_MS - NW->pc_at) < 20000u) || SY_CARD_ONLY(a))
                                 && !(a == VP_APPS && NW->vz_on);
        if (a <= VP_COUNT && NW->scv_curtain[a] && NW->scv_curtain_on[a] != on) {
            NW->scv_curtain_on[a] = (u8)on;
            lv_obj_set_size(NW->scv_curtain[a], on ? SC_W : 0, on ? SC_H : 0);
        }
    }
    sync_card(show);
    if (!show) {
        if (NW->sc_px) sc_release();                      /* no scene for this app (or the visualizer): plain layout */
        return;
    }
    if (!NW->sc_px) {
        NW->sc_blk = safe_alloc(16 + SC_W * SC_H * 2);
        if (!NW->sc_blk) return;
        NW->sc_px = (u16 *)(NW->sc_blk + 4);
        NW->sc_blk[0] = 4u | ((u32)SC_W << 10) | ((u32)SC_H << 21);
        NW->sc_blk[1] = SC_W * SC_H * 2;
        NW->sc_blk[2] = (u32)NW->sc_px;
        NW->sc_shown = NW->sc_seq - 1;
    }
    /* redraw on a new frame; the twinkle redraw only when the scene has stars, and only every ~0.3 s: a full
       redraw is expensive here, and doing it every 80 ms on every page kept this thread close to the watchdog */
    if (NW->sc_shown != NW->sc_seq || (NW->sc_has_stars && (NW->tk_t & 31) == 0)) {
        u32 fresh = NW->sc_shown != NW->sc_seq;
        NW->sc_shown = NW->sc_seq;
        { u32 t0 = UPTIME_MS; sc_scene(); t0 = UPTIME_MS - t0; if (t0 > NW->dbg_t[0]) NW->dbg_t[0] = t0; }
        if (fresh && (NW->sc_src_set != NW->sc_img || NW->sc_src_blk != NW->sc_blk)) { NW->sc_src_set = NW->sc_img; NW->sc_src_blk = NW->sc_blk; lv_img_set_src(NW->sc_img, NW->sc_blk); lv_obj_set_size(NW->sc_img, SC_W, SC_H); NW->sc_full = 1; }
        {   /* repaint only the rows that changed (a Settings animation frame touches the keyboard picture only):
               the panel transfer and LVGL's redraw cost scale with the area */
            s32 y, y0 = -1, y1 = -1;
            for (y = 0; y < SC_H; y++) {
                const u32 *r = (const u32 *)(NW->sc_px + y * SC_W);
                u32 h = 0, x;
                for (x = 0; x < SC_W / 2; x++) h = ((h << 5) | (h >> 27)) ^ r[x];
                if (h != NW->sc_rowsum[y] || NW->sc_full) { NW->sc_rowsum[y] = h; if (y0 < 0) y0 = y; y1 = y; }
            }
            NW->sc_full = 0;
            if (y1 - y0 + 1 > (s32)NW->dbg_t[1]) NW->dbg_t[1] = (u32)(y1 - y0 + 1);
            if (y0 >= 0) { s16 a[4] = {0, (s16)y0, SC_W - 1, (s16)y1}; lv_obj_invalidate_area(NW->sc_img, a); }
        }
    }
}

static void tick_apps(void)
{
    volatile u8 *n = NW->tx_num[5];
    if (NW->active != VP_APPS || !NW->scr[VP_APPS]) return;
    if (NW->tx_seq[5] != NW->tx_shown[5]) { NW->tx_shown[5] = NW->tx_seq[5]; draw_apps(); }
    if (!NW_VIZ) return;
    if (n[1] == 1 && !NW->vz_on) {                        /* visualizer on: picture memory only while it runs */
        if (!NW->vz_px) {                                 /* full screen if the memory is there, else the strip */
            NW->vz_pw = 320; NW->vz_ph = 172;
            NW->vz_px = safe_alloc(320 * 172 * 2);
            if (!NW->vz_px) { NW->vz_pw = 300; NW->vz_ph = 100; NW->vz_px = safe_alloc(300 * 100 * 2); }
        }
        if (!NW->vz_px) return;
        lv_obj_set_pos(NW->vz_img, VZ_W == 320 ? 0 : 10, VZ_W == 320 ? 0 : 50);
        NW->vz_last_e = 0xFF;
        NW->vz_name_e = 0xFF;
        NW->vz_dsc[0] = 4u | ((u32)VZ_W << 10) | ((u32)VZ_H << 21);
        NW->vz_dsc[1] = VZ_W * VZ_H * 2;
        NW->vz_dsc[2] = (u32)NW->vz_px;
        vz_draw();
        lv_img_set_src(NW->vz_img, NW->vz_dsc);
        lv_obj_set_size(NW->vz_img, VZ_W, VZ_H);
        NW->vz_on = 1;
        NW->vz_shown = NW->vz_seq;
    } else if (n[1] != 1 && NW->vz_on) {
        lv_obj_set_size(NW->vz_img, 0, 0);
        lv_img_set_src(NW->vz_img, sc_blank);            /* never left pointing at freed memory */
        lv_mem_free_fn(NW->vz_px);
        NW->vz_px = 0;
        NW->vz_on = 0;
        lv_label_set_text(NW->vz_name, "");
    }
    if (NW->vz_on && (NW->vz_seq != NW->vz_shown || (u32)(UPTIME_MS - NW->vz_last_draw) >= 33)) {
        static const char *const VZN[10] = {"BARS", "MIRROR", "DOTS", "WAVE", "PLASMA", "TUNNEL", "WARP", "RIBBONS", "BLOOM", "SCOPE"};
        u32 e = NW->vz_effect % 10;
        NW->vz_shown = NW->vz_seq;
        u32 quiet = (u32)(UPTIME_MS - NW->vz_loud_at) > 2000;
        if (e != NW->vz_name_e) { NW->vz_name_e = e; lv_label_set_text(NW->vz_name, VZN[e]); NW->vz_name_until = UPTIME_MS + 2000; NW->vz_quiet_shown = 0; }
        else if (NW->vz_name_until && (s32)(UPTIME_MS - NW->vz_name_until) > 0) { NW->vz_name_until = 0; lv_label_set_text(NW->vz_name, ""); NW->vz_quiet_shown = 0; }
        else if (!NW->vz_name_until && quiet != NW->vz_quiet_shown) {   /* silence: say so instead of a dead line */
            NW->vz_quiet_shown = quiet;
            style_text_color(NW->vz_name, lv_color_hex(quiet ? C_ACCENT : C_WHITE), 0);
            lv_label_set_text(NW->vz_name, quiet ? "Waiting for music..." : "");
        }
        NW->vz_last_draw = UPTIME_MS;
        vz_draw();
        lv_obj_invalidate(NW->vz_img);
    }
}


/* ---- the DVD page: the logo bounces round the screen, a new rainbow colour at every wall like the old players.
 * Game: press the knob as it hits a corner (+1, and it gets faster); a missed corner or a press with no corner costs
 * one of 3 lives. Just watch: the screensaver, counting corners. Knob turn/press in the menu, Calc = back to the menu. */
/* DVD-LOGO BEGIN (gen_dvd.py) */
#define DVD_W 76
#define DVD_H 34
static const u8 DVD_MASK[1292] = {  /* 76 x 34, 4-bit coverage, high nibble first */
    0x00, 0x00, 0x00, 0x9F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xA0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE, 0xDA, 0x73, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xCF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xE1, 0x00, 0x00, 0x00, 0x00, 0x00, 0x2E, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xB5, 0x00, 0x00, 0x00, 0x00, 0x01, 0xEF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xF5, 0x00, 0x00,
    0x00, 0x00, 0x01, 0xDF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xA1, 0x00, 0x00, 0x00, 0x05, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFA, 0x00, 0x00, 0x00, 0x00, 0x0B, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFD, 0x20, 0x00, 0x00, 0x01, 0x33, 0x33, 0x33, 0x33, 0x34, 0x58, 0xBF, 0xFF, 0xFF, 0xFF, 0xFF, 0xCD, 0xFF,
    0xFF, 0xFE, 0x10, 0x00, 0x00, 0x00, 0x9F, 0xFF, 0xFF, 0xFF, 0x53, 0x33, 0x33, 0x33, 0x33, 0x46, 0x8D, 0xFF, 0xFF, 0xFF, 0xFF, 0xC0, 0x00, 0x00,
    0x03, 0x33, 0x33, 0x33, 0x10, 0x00, 0x00, 0x04, 0xDF, 0xFF, 0xFF, 0xFF, 0xCA, 0xFF, 0xFF, 0xFF, 0x50, 0x00, 0x00, 0x06, 0xFF, 0xFF, 0xFF, 0xF6,
    0x33, 0x33, 0x33, 0x30, 0x00, 0x00, 0x00, 0x6E, 0xFF, 0xFF, 0xFF, 0xF7, 0x00, 0x00, 0x1E, 0xFF, 0xFF, 0xFF, 0x60, 0x00, 0x00, 0x00, 0x2E, 0xFF,
    0xFF, 0xFF, 0xE7, 0xFF, 0xFF, 0xFF, 0xA0, 0x00, 0x00, 0x4F, 0xFF, 0xFF, 0xFF, 0x73, 0xFF, 0xFF, 0xFF, 0xF3, 0x00, 0x00, 0x00, 0x05, 0xFF, 0xFF,
    0xFF, 0xFD, 0x00, 0x00, 0x3F, 0xFF, 0xFF, 0xFF, 0x20, 0x00, 0x00, 0x00, 0x09, 0xFF, 0xFF, 0xFF, 0xF4, 0xDF, 0xFF, 0xFF, 0xE1, 0x00, 0x02, 0xEF,
    0xFF, 0xFF, 0xF9, 0x07, 0xFF, 0xFF, 0xFF, 0xD0, 0x00, 0x00, 0x00, 0x00, 0xCF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x7F, 0xFF, 0xFF, 0xFD, 0x00, 0x00,
    0x00, 0x00, 0x07, 0xFF, 0xFF, 0xFF, 0xF2, 0x9F, 0xFF, 0xFF, 0xF5, 0x00, 0x0C, 0xFF, 0xFF, 0xFF, 0xB0, 0x0B, 0xFF, 0xFF, 0xFF, 0xA0, 0x00, 0x00,
    0x00, 0x00, 0xAF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0xAF, 0xFF, 0xFF, 0xFA, 0x00, 0x00, 0x00, 0x00, 0x08, 0xFF, 0xFF, 0xFF, 0xF1, 0x4F, 0xFF, 0xFF,
    0xFA, 0x00, 0x9F, 0xFF, 0xFF, 0xFC, 0x10, 0x1D, 0xFF, 0xFF, 0xFF, 0x60, 0x00, 0x00, 0x00, 0x00, 0xCF, 0xFF, 0xFF, 0xFD, 0x00, 0x00, 0xDF, 0xFF,
    0xFF, 0xF6, 0x00, 0x00, 0x00, 0x00, 0x0D, 0xFF, 0xFF, 0xFF, 0xB0, 0x1D, 0xFF, 0xFF, 0xFE, 0x05, 0xFF, 0xFF, 0xFF, 0xD2, 0x00, 0x3F, 0xFF, 0xFF,
    0xFF, 0x30, 0x00, 0x00, 0x00, 0x02, 0xFF, 0xFF, 0xFF, 0xF8, 0x00, 0x03, 0xFF, 0xFF, 0xFF, 0xF3, 0x00, 0x00, 0x00, 0x00, 0x7F, 0xFF, 0xFF, 0xFF,
    0x40, 0x09, 0xFF, 0xFF, 0xFF, 0x5E, 0xFF, 0xFF, 0xFE, 0x30, 0x00, 0x6F, 0xFF, 0xFF, 0xFD, 0x10, 0x00, 0x00, 0x00, 0x0A, 0xFF, 0xFF, 0xFF, 0xE2,
    0x00, 0x06, 0xFF, 0xFF, 0xFF, 0xE1, 0x00, 0x00, 0x00, 0x06, 0xFF, 0xFF, 0xFF, 0xFA, 0x00, 0x04, 0xFF, 0xFF, 0xFF, 0xEF, 0xFF, 0xFF, 0xF4, 0x00,
    0x00, 0xAF, 0xFF, 0xFF, 0xFB, 0x00, 0x00, 0x00, 0x00, 0x8F, 0xFF, 0xFF, 0xFF, 0x60, 0x00, 0x09, 0xFF, 0xFF, 0xFF, 0xA0, 0x00, 0x00, 0x02, 0x9F,
    0xFF, 0xFF, 0xFF, 0xC1, 0x00, 0x00, 0xDF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x60, 0x00, 0x00, 0xDF, 0xFF, 0xFF, 0xF7, 0x00, 0x00, 0x00, 0x4B, 0xFF,
    0xFF, 0xFF, 0xF9, 0x00, 0x00, 0x0C, 0xFF, 0xFF, 0xFF, 0x82, 0x23, 0x47, 0xBF, 0xFF, 0xFF, 0xFF, 0xFB, 0x10, 0x00, 0x00, 0x8F, 0xFF, 0xFF, 0xFF,
    0xFF, 0xF8, 0x00, 0x00, 0x02, 0xFF, 0xFF, 0xFF, 0xF5, 0x22, 0x35, 0x8C, 0xFF, 0xFF, 0xFF, 0xFF, 0x90, 0x00, 0x00, 0x2F, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x80, 0x00, 0x00, 0x00, 0x3F, 0xFF, 0xFF, 0xFF, 0xFF, 0x90, 0x00, 0x00, 0x05, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xE6, 0x00, 0x00, 0x00, 0x5F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xB3, 0x00, 0x00, 0x00, 0x00,
    0x0C, 0xFF, 0xFF, 0xFF, 0xFB, 0x00, 0x00, 0x00, 0x09, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xF9, 0x20, 0x00, 0x00, 0x00, 0x8F,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE, 0x94, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07, 0xFF, 0xFF, 0xFF, 0xC1, 0x00, 0x00, 0x00, 0x0C, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xD8, 0x20, 0x00, 0x00, 0x00, 0x00, 0xCF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xED, 0xB8, 0x41, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x02, 0xFF, 0xFF, 0xFE, 0x20, 0x00, 0x00, 0x00, 0x1E, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE, 0xDA, 0x74, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x22, 0x22, 0x22, 0x22, 0x22, 0x22, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xCF, 0xFF, 0xE3, 0x00, 0x00,
    0x00, 0x00, 0x12, 0x22, 0x22, 0x22, 0x22, 0x22, 0x21, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7F, 0xFF, 0x50, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x2F,
    0xF6, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0B, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x12, 0x23, 0x34,
    0x44, 0x55, 0x56, 0x68, 0x66, 0x65, 0x55, 0x44, 0x43, 0x32, 0x21, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x24, 0x57, 0x8A, 0xBC, 0xDD, 0xEE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xEE, 0xDD, 0xCB, 0x98, 0x75, 0x42, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x36, 0x8B, 0xCE, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xEC, 0xA8, 0x52, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x27, 0xBE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xDA, 0x61, 0x00, 0x00, 0x00, 0x2A, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE, 0xB8, 0x65, 0x43, 0x33, 0x34, 0x68, 0xAE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFE, 0x91, 0x00, 0x00, 0xEF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xA1, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFA, 0x00, 0x00, 0xAF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xB4, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x13, 0xAF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xF6, 0x00, 0x00, 0x04, 0xAE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xEB, 0x98, 0x76, 0x66, 0x78, 0x9B, 0xDF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xD9, 0x30,
    0x00, 0x00, 0x00, 0x01, 0x48, 0xBD, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xDA, 0x74, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x24, 0x68, 0xAC, 0xDE,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xED, 0xBA, 0x86, 0x42,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xCD, 0xDD, 0xEE, 0xEE, 0xEE,
    0xEE, 0xEE, 0xEE, 0xDD, 0xDC, 0xBB, 0xA9, 0x87, 0x65, 0x32, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
};
/* DVD-LOGO END */
#define DV_W 320
#define DV_H 172
#define DV_TOL 10            /* px from the other wall that still counts as a corner */
#define DV_WIN 650           /* ms after a corner to press */
#define DV_EARLY 220         /* ms before a corner a press still counts */
static const u32 DV_RAINBOW[8] = {0xFF2A2A, 0xFF8C1A, 0xFFE21A, 0x3CFF4A, 0x1AE8FF, 0x2A6BFF, 0x9B3CFF, 0xFF3CC8};

static void dv_paint(void)                 /* the logo in this colour */
{
    u32 i, n = DVD_W * DVD_H;
    u16 c = nw_col(DV_RAINBOW[NW->dv_hue & 7]);
    u8 *p = NW->dv_px;
    if (!p) return;
    for (i = 0; i < n; i++) {
        u32 v = (DVD_MASK[i >> 1] >> ((i & 1) ? 0 : 4)) & 15;
        p[i * 3] = (u8)c; p[i * 3 + 1] = (u8)(c >> 8); p[i * 3 + 2] = (u8)(v * 17);
    }
    NW->dv_shown_hue = NW->dv_hue;
    if (NW->dv_img) lv_obj_invalidate(NW->dv_img);
}

static void dv_text(lv_obj_t *l, const char *t) { if (l) lv_label_set_text(l, t); }

static void dv_hud(void)
{
    char b[40], *q = b;
    const char *t;
    if (NW->dv_mode == 1) {
        t = "SCORE "; while (*t) *q++ = *t++;
        q = put_int(q, (int)NW->dv_score);
        t = "   LIVES "; while (*t) *q++ = *t++;
        *q++ = (char)('0' + NW->dv_lives);
    } else if (NW->dv_mode == 2) {
        t = "CORNERS "; while (*t) *q++ = *t++;
        q = put_int(q, (int)NW->dv_corners);
    }
    *q = 0;
    dv_text(NW->dv_hud, b);
}

static void dv_say(const char *t, u32 ms) { dv_text(NW->dv_msg, t); NW->dv_msg_until = ms ? UPTIME_MS + ms : 0; }

/* the page's text and menu in the accent (the system colour from Settings / Studio); the logo keeps its rainbow */
static void dv_colours(void)
{
    u32 i, a = C_ACCENT;
    NW->dv_acc = a;
    style_text_color(NW->dv_hud, lv_color_hex(a), 0);
    style_text_color(NW->dv_msg, lv_color_hex(a), 0);
    style_text_color(NW->dv_title, lv_color_hex(a), 0);
    style_bg_color(NW->dv_box, lv_color_hex(accent_tint(10)), 0);
    for (i = 0; i < 2; i++) {
        style_bg_color(NW->dv_row[i], lv_color_hex(accent_tint(NW->dv_sel == i ? 32 : 10)), 0);
        style_text_color(NW->dv_row[i], lv_color_hex(NW->dv_sel == i ? a : 0x8A8A8A), 0);
    }
}

static void dv_menu(void)
{
    NW->dv_mode = 0;
    lv_obj_set_pos(NW->dv_box, 70, 52);
    dv_colours();
    dv_say("", 0);
    dv_hud();
}

static void dv_start(u32 mode)
{
    s32 v;
    NW->dv_mode = (u8)mode;
    lv_obj_set_pos(NW->dv_box, -400, 0);
    NW->dv_score = 0; NW->dv_corners = 0; NW->dv_lives = 3; NW->dv_corner_at = 0; NW->dv_press_at = 0; NW->dv_since = 0;
    NW->dv_speed = mode == 1 ? 70 : 55;                           /* px a second */
    v = (s32)(NW->dv_speed * 256 / 1000);
    NW->dv_vx = NW->dv_vx < 0 ? -v : v; NW->dv_vy = NW->dv_vy < 0 ? -v : v;
    dv_say(mode == 1 ? "PRESS AT THE CORNERS" : "", mode == 1 ? 2000 : 0);
    dv_hud();
}

static void dv_life(const char *why)
{
    if (NW->dv_lives) NW->dv_lives--;
    if (!NW->dv_lives) {
        char b[40], *q = b; const char *t = "GAME OVER  ";
        if (NW->dv_score > NW->dv_best) NW->dv_best = NW->dv_score;
        while (*t) *q++ = *t++;
        q = put_int(q, (int)NW->dv_score);
        t = " (BEST "; while (*t) *q++ = *t++;
        q = put_int(q, (int)NW->dv_best); *q++ = ')'; *q = 0;
        NW->dv_mode = 3;
        dv_say(b, 0);
    } else dv_say(why, 1200);
    dv_hud();
}

static void dv_point(void)
{
    s32 v;
    NW->dv_score++;
    NW->dv_corner_at = 0; NW->dv_press_at = 0;
    NW->dv_speed = NW->dv_speed * 112 / 100;                      /* faster every corner */
    if (NW->dv_speed > 360) NW->dv_speed = 360;
    v = (s32)(NW->dv_speed * 256 / 1000);
    NW->dv_vx = NW->dv_vx < 0 ? -v : v;
    NW->dv_vy = NW->dv_vy < 0 ? -v : v;
    dv_say("CORNER! +1", 900);
    dv_hud();
}

static void dv_key(u32 code)
{
    u32 lo = code & 0xFF;
    if (!NW->dv_img) return;
    if (lo == 0x92) { dv_menu(); return; }                        /* Calc: back to the menu */
    if (NW->dv_mode == 0) {
        if (lo == 0xE9 || lo == 0xEA) { NW->dv_sel ^= 1; dv_menu(); }
        else if (lo == 0xE2) dv_start(NW->dv_sel ? 2 : 1);
    } else if (NW->dv_mode == 3) {
        if (lo == 0xE2) dv_start(1);
    } else if (NW->dv_mode == 1 && lo == 0xE2) {
        if (NW->dv_corner_at) dv_point();                         /* just after a corner: scored */
        else if (!NW->dv_press_at) NW->dv_press_at = UPTIME_MS | 1; /* maybe just before one: wait and see */
    }
}

/* aim the next bounce at a corner (every few walls, so corners come often enough to play) */
static void dv_aim(void)
{
    s32 mx = (DV_W - DVD_W) << 8, my = (DV_H - DVD_H) << 8, tx, dy, ny, ay = NW->dv_vy < 0 ? -NW->dv_vy : NW->dv_vy;
    if (!NW->dv_vx || !NW->dv_vy) return;
    tx = NW->dv_vx > 0 ? (mx - NW->dv_x) / NW->dv_vx : NW->dv_x / -NW->dv_vx;       /* ms to the next side wall */
    if (tx < 300) return;
    dy = NW->dv_vy > 0 ? my - NW->dv_y : NW->dv_y;
    ny = dy / tx;                                                 /* the speed that meets the top/bottom then too */
    if (ny * 2 >= ay && ny <= ay * 2) NW->dv_vy = NW->dv_vy > 0 ? ny : -ny;
}

static void build_dvd(void)
{
    lv_obj_t *s = new_screen(), *r;
    u32 i;
    flat_style(s, 0x000000, 0);
    NW->dv_px = safe_alloc(DVD_W * DVD_H * 3);
    NW->dv_img = NW->dv_px ? lv_img_create(s) : 0;
    NW->dv_dsc[0] = 5u | (DVD_W << 10) | (DVD_H << 21);           /* CF_TRUE_COLOR_ALPHA */
    NW->dv_dsc[1] = DVD_W * DVD_H * 3;
    NW->dv_dsc[2] = (u32)NW->dv_px;
    NW->dv_x = 40 << 8; NW->dv_y = 30 << 8; NW->dv_vx = 14; NW->dv_vy = 14;
    if (NW->dv_img) { dv_paint(); lv_img_set_src(NW->dv_img, NW->dv_dsc); lv_obj_set_size(NW->dv_img, DVD_W, DVD_H); lv_obj_set_pos(NW->dv_img, 40, 30); }
    NW->dv_hud = new_label(s, 8, 4, 220, 16, FONT_BOLD_12, 0x9A9A9A, ALIGN_LEFT, LONG_DOT);
    NW->dv_msg = new_label(s, 0, 140, 320, 26, FONT_REGULAR_21, C_WHITE, ALIGN_CENTER, LONG_DOT);
    NW->dv_box = new_rect(s, 70, 52, 180, 72, 0x141414, 12);
    r = NW->dv_title = new_label(NW->dv_box, 0, 4, 180, 16, FONT_BOLD_12, C_ACCENT, ALIGN_CENTER, LONG_DOT);
    lv_label_set_text(r, "TURN + PRESS");
    for (i = 0; i < 2; i++) {
        NW->dv_row[i] = new_label(NW->dv_box, 10, 22 + i * 24, 160, 22, FONT_REGULAR_17, C_WHITE, ALIGN_CENTER, LONG_DOT);
        flat_style(NW->dv_row[i], 0x141414, 8);
        lv_label_set_text(NW->dv_row[i], i ? "Just watch" : "Play the game");
    }
    NW->scr[VP_DVD] = s;
    NW->dv_t = UPTIME_MS;
    dv_menu();
}

static void tick_dvd(void)
{
    u32 now = UPTIME_MS, dt, hx = 0, hy = 0;
    s32 mx = (DV_W - DVD_W) << 8, my = (DV_H - DVD_H) << 8, tol = DV_TOL << 8;
    if (NW->active != VP_DVD || !NW->dv_img || lv_scr_act() != NW->scr[VP_DVD]) { NW->dv_t = now; return; }
    dt = now - NW->dv_t;
    NW->dv_t = now;
    if (dt > 60) dt = 60;
    if (NW->dv_mode == 3) dt = 0;                                 /* game over: it rests */
    NW->dv_x += NW->dv_vx * (s32)dt; NW->dv_y += NW->dv_vy * (s32)dt;
    if (NW->dv_x < 0) { NW->dv_x = -NW->dv_x; NW->dv_vx = -NW->dv_vx; hx = 1; }
    if (NW->dv_x > mx) { NW->dv_x = 2 * mx - NW->dv_x; NW->dv_vx = -NW->dv_vx; hx = 1; }
    if (NW->dv_y < 0) { NW->dv_y = -NW->dv_y; NW->dv_vy = -NW->dv_vy; hy = 1; }
    if (NW->dv_y > my) { NW->dv_y = 2 * my - NW->dv_y; NW->dv_vy = -NW->dv_vy; hy = 1; }
    if (hx || hy) {
        u32 corner = (hx && hy) || (hx && (NW->dv_y < tol || NW->dv_y > my - tol)) || (hy && (NW->dv_x < tol || NW->dv_x > mx - tol));
        NW->dv_hue = (u8)((NW->dv_hue + 1) & 7);                  /* a new colour at every wall */
        if (corner) {
            NW->dv_corners++; NW->dv_since = 0;
            if (NW->dv_mode == 1) {
                if (NW->dv_press_at && now - NW->dv_press_at <= DV_EARLY) dv_point();   /* pressed just before: counts */
                else NW->dv_corner_at = now | 1;
            } else if (NW->dv_mode == 2) { dv_say("CORNER!", 1200); dv_hud(); }
        } else if (++NW->dv_since >= (NW->dv_mode == 1 ? 3 : 7)) dv_aim();   /* the game gets corners often; watching, now and then */
    }
    if (NW->dv_mode == 1) {
        if (NW->dv_press_at && now - NW->dv_press_at > DV_EARLY) { NW->dv_press_at = 0; dv_life("NO CORNER THERE"); }
        else if (NW->dv_corner_at && now - NW->dv_corner_at > DV_WIN) { NW->dv_corner_at = 0; dv_life("MISSED IT"); }
    }
    if (NW->dv_msg_until && (s32)(now - NW->dv_msg_until) > 0) dv_say("", 0);
    if (NW->dv_shown_hue != NW->dv_hue) dv_paint();
    if (NW->dv_acc != C_ACCENT) dv_colours();                    /* the accent was changed (Settings, Studio, clock face) */
    if ((u16)(NW->dv_x >> 8) != NW->dv_px_x || (u16)(NW->dv_y >> 8) != NW->dv_px_y) {
        NW->dv_px_x = (u16)(NW->dv_x >> 8); NW->dv_px_y = (u16)(NW->dv_y >> 8);
        lv_obj_set_pos(NW->dv_img, (lv_coord_t)NW->dv_px_x, (lv_coord_t)NW->dv_px_y);
    }
}

/* Chilkey's calculator (stock page: its screen at lv_ui +0xCC, its parts at +0xD4..+0x104): the 8 key pictures
 * (+0xD4..+0xF0) are tinted with the accent like the clock's icons, and the numbers (the entry +0xF4 at 5,49 and the
 * line above it +0xF8 at 3,10, both text) are written in it. The battery picture (+0xFC) is tinted ~80 % like the
 * clock page's; its text (+0x100/+0x104) keeps its colours. */
static void calc_accent_tick(void)
{
    lv_obj_t *scr = UI_OBJ(UI_BASE, 0xCC);
    u32 o, a = C_ACCENT;
    if (!scr || lv_scr_act() != scr) { if (!scr) NW->calc_acc = 0; return; }
    if (NW->calc_acc == a) return;
    NW->calc_acc = a;
    for (o = 0xD4; o <= 0xF0; o += 4) {
        lv_obj_t *k = UI_OBJ(UI_BASE, o);
        if (!k) continue;
        lv_set_style_prop(k, STYLE_IMG_RECOLOR, lv_color_hex(a), 0);
        lv_set_style_prop(k, STYLE_IMG_RECOLOR_OPA, 150, 0);
    }
    for (o = 0xF4; o <= 0xF8; o += 4) {
        lv_obj_t *t = UI_OBJ(UI_BASE, o);
        if (t) style_text_color(t, lv_color_hex(a), 0);
    }
    if (UI_OBJ(UI_BASE, 0xFC)) {                     /* the battery picture: ~80 %, as on the clock page */
        lv_set_style_prop(UI_OBJ(UI_BASE, 0xFC), STYLE_IMG_RECOLOR, lv_color_hex(a), 0);
        lv_set_style_prop(UI_OBJ(UI_BASE, 0xFC), STYLE_IMG_RECOLOR_OPA, 205, 0);
    }
}

/* Chilkey's typed-keys pop-up (stock screen at lv_ui +0x108, made when a key comes in): the grid picture (+0x110)
 * and the special-key picture (+0x118, Enter etc.) are tinted with the accent; the typed letter (+0x114), the
 * key's name (+0x124, "MENU" etc.) and the time (+0x11C) are written in it. The battery and charging pictures (+0x120,
 * +0x128) are tinted ~80 % like the clock page's; its number (+0x12C) keeps its colour. Tinted again whenever the pop-up comes back (new objects). */
static void typing_accent_tick(void)
{
    static const u16 IMGS[4] = {0x110, 0x118, 0x120, 0x128}, TXTS[3] = {0x114, 0x124, 0x11C};
    lv_obj_t *scr = UI_OBJ(UI_BASE, 0x108);
    u32 i, a = C_ACCENT;
    if (!scr || lv_scr_act() != scr) { NW->type_acc = 0; return; }
    if (NW->type_acc == (a | 0x1000000u)) return;
    NW->type_acc = a | 0x1000000u;                 /* (bit 24: never 0, even for a black accent) */
    for (i = 0; i < 4; i++) {
        lv_obj_t *k = UI_OBJ(UI_BASE, IMGS[i]);
        if (!k) continue;
        lv_set_style_prop(k, STYLE_IMG_RECOLOR, lv_color_hex(a), 0);
        lv_set_style_prop(k, STYLE_IMG_RECOLOR_OPA, i == 0 ? 255 : i == 1 ? 200 : 205, 0);   /* battery: ~80 %, as on the clock */
    }
    for (i = 0; i < 3; i++) {
        lv_obj_t *t = UI_OBJ(UI_BASE, TXTS[i]);
        if (t) style_text_color(t, lv_color_hex(a), 0);
    }
}


#if NW_TOWN
/* ---- Tiny Town ---------------------------------------------------------------------------------------------------
 * The game is its own program, written to the external flash at TG_BASE (the GIF space: the GIF screen and the game
 * are either/or in Studio). It starts with a header (magic, API version, size, entry points); this page checks it,
 * gives the game a 320x172 RGB565 picture and its own memory, calls it every tick and forwards the keys. Only the
 * rows the game changed are repainted. The picture memory is freed when the page is left; the game's own memory
 * (the town) is kept until a restart, so the town is paused, not lost. */
#define TG_BASE  0x70410000u
#define TG_MAGIC 0x4E574F54u           /* "TOWN" */
#define TG_API   1
typedef struct { u32 api; u32 (*now)(void); void *(*alloc)(u32); void (*free)(void *); u32 accent; } tg_svc_t;
typedef struct {
    u32 magic, api, size, sum, state_size;
    void (*init)(const tg_svc_t *, void *st);
    void (*frame)(const tg_svc_t *, void *st, u16 *px, u32 dt_ms);
    void (*key)(const tg_svc_t *, void *st, u32 code);   /* 0x40000|HID usage for typed keys, else consumer code */
} tg_head_t;
#define TG_HEAD ((const tg_head_t *)TG_BASE)

static u32 tg_now(void) { return UPTIME_MS; }
static void *tg_alloc(u32 n) { return safe_alloc(n); }
static void tg_free(void *p) { if (p) lv_mem_free_fn(p); }
#define TG_SVC (*(tg_svc_t *)NW->tg_svc)

static u32 tg_valid(void)
{
    const tg_head_t *h = TG_HEAD;
    u32 e = TG_BASE + h->size;
#define TG_IN(f) ((u32)(f) > TG_BASE && (u32)(f) < e)
    return h->magic == TG_MAGIC && h->api == TG_API && h->size > sizeof(tg_head_t) && h->size < 0x3C0000u
        && h->state_size < 0x40000u && TG_IN(h->init) && TG_IN(h->frame) && TG_IN(h->key);
#undef TG_IN
}

static void build_town(void)
{
    lv_obj_t *s = new_screen();
    flat_style(s, 0x000000, 0);
    NW->tg_img = lv_img_create(s);
    lv_obj_set_pos(NW->tg_img, 0, 0);
    lv_obj_set_size(NW->tg_img, 0, 0);
    NW->tg_msg = new_label(s, 0, 70, 320, 40, FONT_BOLD_12, C_ACCENT, ALIGN_CENTER, LONG_DOT);
    lv_label_set_text(NW->tg_msg, "");
    NW->scr[VP_TOWN] = s;
}

static void tg_release(void)
{
    if (!NW->tg_blk) return;
    if (NW->tg_img) { lv_obj_set_size(NW->tg_img, 0, 0); lv_img_set_src(NW->tg_img, sc_blank); }
    lv_mem_free_fn(NW->tg_blk);
    NW->tg_blk = 0;
}

static void tg_say(const char *t) { if (NW->tg_msg) lv_label_set_text(NW->tg_msg, t); }

static void tick_town(void)
{
    u32 now = UPTIME_MS, dt, y, x;
    s32 y0 = -1, y1 = -1;
    u16 *px;
    if (NW->active != VP_TOWN || !NW->tg_img || lv_scr_act() != NW->scr[VP_TOWN]) { tg_release(); NW->tg_t = now; return; }
    if (NW->tg_state == 0 || NW->tg_state == 2) {               /* (checked again each visit: the game may have been installed since) */
        if (!tg_valid()) { NW->tg_state = 2; tg_say("TINY TOWN ISN'T INSTALLED\nInstall it from ND104 Studio (Screens)"); return; }
        TG_SVC.api = TG_API; TG_SVC.now = tg_now; TG_SVC.alloc = tg_alloc; TG_SVC.free = tg_free;
        if (!NW->tg_st) NW->tg_st = TG_HEAD->state_size ? safe_alloc(TG_HEAD->state_size) : (void *)4;
        if (!NW->tg_st) { NW->tg_state = 3; tg_say("NOT ENOUGH MEMORY FOR TINY TOWN"); return; }
        if (TG_HEAD->state_size) nw_zero(NW->tg_st, TG_HEAD->state_size);
        TG_SVC.accent = C_ACCENT;
        TG_HEAD->init(&TG_SVC, NW->tg_st);
        NW->tg_state = 1;
        tg_say("");
    }
    if (NW->tg_state != 1) return;
    if (!NW->tg_blk) {
        NW->tg_blk = safe_alloc(16 + SC_W * SC_H * 2);
        if (!NW->tg_blk) { tg_say("NOT ENOUGH MEMORY FOR TINY TOWN"); return; }
        tg_say("");
        NW->tg_blk[0] = 4u | ((u32)SC_W << 10) | ((u32)SC_H << 21);
        NW->tg_blk[1] = SC_W * SC_H * 2;
        NW->tg_blk[2] = (u32)(NW->tg_blk + 4);
        nw_zero(NW->tg_blk + 4, SC_W * SC_H * 2);
        lv_img_set_src(NW->tg_img, NW->tg_blk);
        lv_obj_set_size(NW->tg_img, SC_W, SC_H);
        NW->tg_full = 1;
        NW->tg_t = now;
    }
    px = (u16 *)(NW->tg_blk + 4);
    dt = now - NW->tg_t;
    if (dt < 33 && !NW->tg_full) return;                        /* ~30 frames a second at most */
    NW->tg_t = now;
    if (dt > 200) dt = 200;
    TG_SVC.accent = C_ACCENT;
    TG_HEAD->frame(&TG_SVC, NW->tg_st, px, dt);
    for (y = 0; y < SC_H; y++) {                                /* repaint only the rows that changed */
        const u32 *r = (const u32 *)(px + y * SC_W);
        u32 h = 0;
        for (x = 0; x < SC_W / 2; x++) h = ((h << 5) | (h >> 27)) ^ r[x];
        if (h != NW->tg_rowsum[y] || NW->tg_full) { NW->tg_rowsum[y] = h; if (y0 < 0) y0 = (s32)y; y1 = (s32)y; }
    }
    NW->tg_full = 0;
    if (y0 >= 0) { s16 a[4] = {0, (s16)y0, SC_W - 1, (s16)y1}; lv_obj_invalidate_area(NW->tg_img, a); }
}

static void tg_key(u32 code)
{
    if (NW->tg_state == 1 && NW->tg_st) TG_HEAD->key(&TG_SVC, NW->tg_st, code & 0x4FFFFu);
}
#endif

/* Features switched off at build time are never referenced, so the linker leaves their code and pictures out. */
static void build_page(u32 vp)
{
    if (NW_SPOTIFY && vp == VP_NOWPLAY) build_nowplaying();
    else if (NW_SYSTEM && vp == VP_SYSTEM) build_system();
    else if (NW_WIFI && vp == VP_WIFI) build_wifi();
    else if (NW_NOTES && vp == VP_NOTES) build_notes();
    else if (NW_DRIVES && vp == VP_DRIVES) build_drives();
    else if (NW_PET && vp == VP_PET) build_pet();
    else if (NW_SETTINGS && vp == VP_SETTINGS) build_settings();
    else if (NW_APPS && vp == VP_APPS) build_apps();
    else if (NW_PET && vp == VP_GAME) build_game();
    else if (NW_POMODORO && vp == VP_POMO) build_pomodoro();
    else if (NW_TANK && vp == VP_TANK) build_tank();
    else if (NW_RADAR && vp == VP_RADAR) build_radar();
    else if (NW_DVD && vp == VP_DVD) build_dvd();
#if NW_TOWN
    else if (vp == VP_TOWN) build_town();
#endif
}

static void show_page(u32 vp)
{
    nw_init();
    if (!NW->scr[vp]) build_page(vp);
    NW->active = vp;
    NW->home = vp;
    lv_scr_load(NW->scr[vp]);
    NW->shown = NW->seq - 1;
    NW->last_sec = 0xFFFFFFFFu;
    NW->art_shown = NW->art_seq - 1;
    NW->sys_force = 1;
    NW->pm_shown = NW->pm_seq - 1;
    NW->pm_sec = 0xFFFFFFFFu;
    NW->tx_shown[0] = NW->tx_seq[0] - 1;
    NW->tx_shown[1] = NW->tx_seq[1] - 1;
    NW->tx_shown[2] = NW->tx_seq[2] - 1;
    NW->tx_shown[3] = NW->tx_seq[3] - 1;
    NW->tx_shown[4] = NW->tx_seq[4] - 1;
    NW->tx_shown[5] = NW->tx_seq[5] - 1;
    NW->tx_shown[6] = NW->tx_seq[6] - 1;
    NW->pet_shown = NW->pet_seq - 1;
    if (vp == VP_GAME) { NW->gm_src[0] = NW->gm_src[1] = NW->gm_src[2] = (const void *)1; NW->gm_t_drawn = 0xFFFFFFFFu; }
}

static void goto_entry(u32 e);
static u32 cycle_step(u32 next);

/* Replaces "bl 0x20C14" (page key handler) at 0x20D9A. Runs in the LVGL thread. */
void nw_key(u32 key)
{
    /* stock guard (0x20C1E): keys are ignored while ui word 0 is set and flag 0x2000C13D is clear */
    if (*(volatile u32 *)0x20002000 != 0 && *(volatile u8 *)0x2000C13D == 0) {
        orig_page_key(key);
        return;
    }
    nw_init();
    DIAG[8] = UPTIME_MS;
    DIAG[9] = 0xFFFFFFFFu;
    DIAG[10] = 0;
    NW->last_key = key;
    NW->key_count++;
    if (!KEY_NEXT(key) && !KEY_PREV(key)) {
        orig_page_key(key);                       /* not a page key: stock behaviour */
        return;
    }
    if (!cycle_step(KEY_NEXT(key))) orig_page_key(key);   /* pop-up or unknown state: let the firmware handle it */
}

/* Go to the next (or previous) page that is on. 0 = not on one of the cycle's pages right now. */
static u32 cycle_step(u32 next)
{
    u32 vp;
    {
        u32 i, cur = 0xFF, e = 0, step = next ? 1 : CYCLE_N - 1;
        vp = NW->active;
        if (vp != VP_NONE && NW->scr[vp] && lv_scr_act() == NW->scr[vp]) {
            for (i = 0; i < CYCLE_N; i++) if (CYCLE[i] == (vp == VP_APPS ? (0x20 | NW->app_cur) : vp)) cur = i;
        } else if (PAGE_COUNTER <= 3) {
            for (i = 0; i < CYCLE_N; i++) if (CYCLE[i] == (0x10 | PAGE_COUNTER)) cur = i;
        }
        if (cur == 0xFF) return 0;
        for (i = 1; i <= CYCLE_N; i++) {          /* next enabled entry in that direction */
            e = CYCLE[(cur + i * step) % CYCLE_N];
            if (cycle_enabled(e)) break;
        }
        if (i > CYCLE_N || (cur + i * step) % CYCLE_N == cur) return 1;   /* nothing else enabled */
        goto_entry(e);
        return 1;
    }
}

/* Show cycle entry e: a stock page (0x10|n), an app screen (0x20|k) or one of our pages. */
static void goto_entry(u32 e)
{
    {
        if ((e & 0xF0) == 0x20) {                 /* an app screen: the Apps page shows app k */
            static const char *const names[8] = {"MOON", "CRYPTO", "AGENDA", "TYPING", "CLIPBOARD", "DICE", "VISUALIZER", "NOTIFICATIONS"};
            NW->app_cur = e & 7;
            PAGE_COUNTER = PAGE_WEATHER;
            show_page(VP_APPS);
            if (NW->ap_title) {                   /* show the new app's name at once; the PC fills the rest */
                u32 k;
                lv_label_set_text(NW->ap_title, names[e & 7]); style_text_color(NW->ap_title, lv_color_hex(C_ACCENT), 0);
                lv_label_set_text(NW->ap_big, "...");
                for (k = 0; k < 5; k++) lv_label_set_text(NW->ap_line[k], "");
                lv_obj_set_size(NW->ap_img, 0, 0); NW->ap_src = 0;
            }
            return;
        }
        if (e & 0x10) {                           /* a stock page: same switch the firmware uses */
            NW->active = NW->home = VP_NONE;
            PAGE_COUNTER = (u8)(e & 0x0F);
            orig_page_switch(e & 0x0F);
        } else {
            PAGE_COUNTER = PAGE_WEATHER;          /* our pages keep the stock counter on weather */
            show_page(e);
        }
    }
}

/* A stock page the user switched off is on screen (power-on, or the stock firmware switched on its own, e.g. after
   a pop-up or waking up): go back to the page the user was on, or at power-on to the first page that is on.
   (It used to always pick the first page, so a 2-page setup jumped back to its first page, e.g. Notes.)
   Checked a few times a second from the GUI timer. */
static void stock_guard(void)
{
    u32 i;
    if ((u32)(UPTIME_MS - NW->guard_at) < 300) return;
    NW->guard_at = UPTIME_MS;
    if (NW->active != VP_NONE || PAGE_COUNTER > 3 || cycle_enabled(0x10 | PAGE_COUNTER)) return;
    if (*(volatile u32 *)0x20002000 != 0 && *(volatile u8 *)0x2000C13D == 0) return;   /* stock busy (setup, update) */
    if (NW->home != VP_NONE && NW->home <= VP_COUNT && page_enabled(NW->home)) { show_page(NW->home); return; }
    for (i = 0; i < CYCLE_N; i++) if (cycle_enabled(CYCLE[i])) { goto_entry(CYCLE[i]); return; }
}

/*
 * Replaces "bl 0x480F4" where the firmware goes back to "the current page":
 * 0x4804E (a pop-up such as the volume overlay closes) and 0x45676 (page re-shown).
 * Our pages keep the stock counter on "weather", so after the stock switch we
 * put the user's page back on top.
 */
void nw_resume(u32 page)
{
    if (NW->magic == NW_MAGIC && page == PAGE_WEATHER && NW->home != VP_NONE && NW->scr[NW->home]) {
        show_page(NW->home);                      /* straight back to our page: no flash of the stock one */
        return;
    }
    orig_page_switch(page);
}

/* Replaces "bl 0x3FC34" in the 10 ms GUI timer (0x4026E). */
void nw_tick(void *ui)
{
    u32 t_in;
    CRUMB(90);
    {
        u32 t0 = UPTIME_MS, dt;
        orig_weather_tick(ui);
        dt = UPTIME_MS - t0;
        if (dt > DIAG[15]) DIAG[15] = dt;                       /* slowest stock tick */
    }
    CRUMB(1);
    nw_init();
    t_in = UPTIME_MS;
    {
        u32 gap = t_in - NW->seen_uptime;
        if (gap < 60000) {
            if (gap > DIAG[10]) DIAG[10] = gap;
            if (gap > DIAG[11]) DIAG[11] = gap;
            if (DIAG[9] == 0xFFFFFFFFu) DIAG[9] = t_in - DIAG[8];
        }
    }
    DIAG[5]++;
    NW->seen_uptime = t_in;
    cap_hook();
    stock_guard();
    CRUMB(2);
    if (NW->remote) {                             /* the PC's remote control, done here in the GUI thread */
        u32 r = NW->remote;
        NW->remote = 0;
        if (r == 0x201 || r == 0x202) { if (!cycle_step(r == 0x201)) goto_entry(CYCLE[0]); }
        else if ((r & 0xF00) == 0x100 && cycle_enabled(r & 0xFF)) { CRUMB(0x200 | (r & 0xFF)); goto_entry(r & 0xFF); }
        CRUMB(29);
    }
    if (NW->active != VP_NONE && (!NW->scr[NW->active] || lv_scr_act() != NW->scr[NW->active]))
        NW->active = VP_NONE;              /* stock code switched screens on its own */
    /* build our pages in the background, one every 500 ms from 3 s after start-up */
    if (NW->prebuilt < VP_COUNT && UPTIME_MS > 3000 + NW->prebuilt * 1500) {   /* spread out: a build blocks this thread */
        u32 vp = ++NW->prebuilt;
        if (page_enabled(vp) && !NW->scr[vp]) {
            u32 t0 = UPTIME_MS, dt;
            CRUMB(100 + vp); build_page(vp);
            dt = UPTIME_MS - t0;
            if (dt > DIAG[14]) { DIAG[14] = dt; DIAG[13] = vp; }      /* slowest page build: which and how long */
            NW->build_ms[vp] = dt > 65535 ? 65535 : (u16)dt;
        }
    }
    if (NW_SPOTIFY && !NW->art_tried) {    /* allocate once, in the LVGL thread; only Now Playing shows album art
                                              (builds without it keep these 2 x 28.8 KB of graphics memory free) */
        NW->art_tried = 1;
        NW->art_buf[0] = lv_mem_alloc(ART_MAX * ART_MAX * 2);
        NW->art_buf[1] = NW->art_buf[0] ? lv_mem_alloc(ART_MAX * ART_MAX * 2) : 0;
    }
    CRUMB(3);
    if (NW_FORECAST) tick_forecast(ui);
    CRUMB(4);
    if (NW_SPOTIFY) tick_nowplaying();
    CRUMB(11);
    if (NW_NOTES && NW->active == VP_NOTES && NW->tx_seq[1] != NW->tx_shown[1]) { NW->tx_shown[1] = NW->tx_seq[1]; draw_notes(); }
    CRUMB(12);
    CRUMB(13);
    if (NW_BREAKOUT) tick_breakout();
    CRUMB(14);
    if (NW_PET) tick_game();
    CRUMB(15);
    if (NW_APPS) tick_apps();
#if NW_DICE
    dc_tick();
#endif
#if NW_TYPING
    ty_tick();
#endif
    CRUMB(16);
    if (NW_TANK) tick_tank();
    if (NW_DVD) tick_dvd();
#if NW_TOWN
    tick_town();
#endif
    CRUMB(28);
    calc_accent_tick();
    typing_accent_tick();
    /* scenes: on the page that has a canvas and is showing; the picture memory only while one is up */
    CRUMB(17);
    np_accent_tick();
    CRUMB(19);
    if (NW->kq_w - NW->kq_r > 8) NW->kq_r = NW->kq_w;                /* fell behind: drop the backlog */
    while (NW->kq_r != NW->kq_w) {                                    /* knob / Calc from the keyboard, on our pages */
        u32 c = NW->kq[NW->kq_r & 7];
        NW->kq_r++;
#if NW_TOWN
        if (NW->active == VP_TOWN) { tg_key(c); continue; }         /* the game takes the knob, Calc, arrows and Enter */
#endif
        if (c & 0x40000u) {                                           /* a typed key: only the dice take typing */
#if NW_DICE
            if (NW->active == VP_APPS && NW->app_cur == APP_DICE) dc_type(c & 0xFF);
#endif
            continue;
        }
#if NW_SETTINGS
        if (NW->active == VP_SETTINGS) { ds_key(c); continue; }
#endif
        if (NW_DVD && NW->active == VP_DVD) { dv_key(c); continue; }
        if (NW_POMODORO && NW->active == VP_POMO) { pm_key(c); continue; }
#if NW_DICE
        if (NW->active == VP_APPS && NW->app_cur == APP_DICE) { dc_key(c); continue; }
#endif
        /* the DVD page runs on the screen itself */
        /* every other page is run by the PC: keep it for the PC to collect (query 0x54), unless the PC sent it (op 33) */
        if (!(c & 0x10000u)) {
            u32 lo = c & 0xFF, k = lo == 0xE9 ? 1 : lo == 0xEA ? 2 : lo == 0xE2 ? 3 : lo == 0x92 ? 4 : 0;
            if (k) {
                if (NW->kp_w - NW->kp_r >= 16) NW->kp_r = NW->kp_w - 15;     /* the PC isn't collecting: keep the newest */
                NW->kp[NW->kp_w & 15] = (u8)k;
                NW->kp_w++;
            }
        }
    }
    CRUMB(20);
#if NW_SETTINGS
    se_tick();
    acc_follow_tick();
#endif
    CRUMB(21);
    if (NW->active <= VP_COUNT && NW->scv_img[NW->active]) { NW->tk_t++; tick_scene(); }
    else if (NW->sc_px) sc_release();
    CRUMB(22);
    if (NW_RADAR) radar_map_release();
    CRUMB(23);
#if NW_CLK_MASK > 1
    if (NW_STOCK & 1) tick_clock();
    CRUMB(24);
    if (NW_STOCK & 1) clk_layout_tick();                  /* after the style: a new style picture gets its place */
#if NW_CLK_MASK > 1
    if (NW_SETTINGS) clk_preview_tick();
#endif
#endif
    CRUMB(18);
    if (NW->pl_want_buf && !NW->pl_buf) {
        NW->pl_buf = lv_mem_alloc(PL_SLOTS * PL_CS * PL_CS * 2);
        if (!NW->pl_buf) NW->pl_want_buf = 0;          /* no memory: covers stay grey */
    }
    if (NW->scr[VP_NOWPLAY] && NW->pl_box && (NW->pl_seq != NW->pl_shown || NW->pl_cover_seq != NW->pl_cover_shown)) {
        u32 r, rows_changed = NW->pl_seq != NW->pl_shown;
        NW->pl_shown = NW->pl_seq;
        NW->pl_cover_shown = NW->pl_cover_seq;
        if (NW->pl_on) {
            for (r = 0; r < PL_VIS; r++) {
                u32 sl = NW->pl_slot[r];
                if (rows_changed) {
                    lv_label_set_text(NW->pl_row[r], NW->pl_live[r]);
                    lv_label_set_text(NW->pl_sub[r], NW->pl_live[r + PL_VIS]);
                }
                if (sl < PL_SLOTS && NW->pl_dsc[sl][2]) {
                    lv_img_set_src(NW->pl_img[r], NW->pl_dsc[sl]);
                    lv_obj_set_size(NW->pl_img[r], PL_CS, PL_CS);
                    lv_obj_set_size(NW->pl_ph[r], 0, 0);          /* icons have see-through corners: no box behind them */
                    lv_obj_invalidate(NW->pl_img[r]);
                } else {
                    lv_obj_set_size(NW->pl_img[r], 0, 0);
                    lv_obj_set_size(NW->pl_ph[r], sl == 0xFF && !NW->pl_live[r][0] ? 0 : PL_CS, sl == 0xFF && !NW->pl_live[r][0] ? 0 : PL_CS);
                }
            }
            if (rows_changed) lv_obj_set_pos(NW->pl_hl, 6, 32 + NW->pl_sel * 45);
        }
        if (NW->pl_on != NW->pl_was_on) {
            NW->pl_was_on = NW->pl_on;
            lv_obj_set_size(NW->pl_box, NW->pl_on ? 320 : 0, NW->pl_on ? 172 : 0);
        }
    }
    CRUMB(26);
    if (NW_POMODORO) tick_pomodoro();
    CRUMB(27);
    if (NW->scr[VP_NOWPLAY] && NW->art && NW->art_seq != NW->art_shown) {
        NW->art_shown = NW->art_seq;
        if (NW->art_on) {
            lv_img_set_src(NW->art, NW->art_dsc[NW->art_front & 1]);
            lv_obj_set_pos(NW->art, ART_X + (ART_S - NW->art_w) / 2, ART_Y + (ART_S - NW->art_h) / 2);
            lv_obj_set_size(NW->art, NW->art_w, NW->art_h);
        } else {
            lv_obj_set_size(NW->art, 0, 0);
        }
    }
    CRUMB(9);
}

/*
 * Jump-table target for command 0x3B. Runs inside the dispatcher's frame:
 * r1 = payload pointer, r6 = payload length, reply status byte at [sp, #0x26].
 * r4-r8 are callee-saved by nw_cmd; the dispatcher's tail at 0x41262 decides
 * whether to send the reply.
 */
__attribute__((naked, used, section(".text.stub"))) void nw_cmd_stub(void)
{
    __asm volatile(
        "mov r0, r1\n"
        "mov r1, r6\n"
        "bl nw_cmd\n"
        "cmp r0, #0x100\n"             /* >= 0x100: we already sent our own reply */
        "blo 1f\n"
        "ldr r0, =0x40FEF\n"           /* dispatcher exit without the status reply */
        "bx r0\n"
        "1:\n"
        "strb.w r0, [sp, #0x26]\n"
        "ldr r0, =0x41263\n"
        "bx r0\n"
        ".ltorg\n");
}


/*
 * Jump-table target for command 0x3A (key report from the keyboard for the typing
 * visualiser): payload [flags, code_hi, code_lo]. The knob's keys (consumer volume
 * up/down/mute and Calculator, which the knob press sends) are answered OK and dropped,
 * so neither the "Vol +/-" pop-up nor the calculator appears; every other key goes to
 * the stock handler 0x410D2.
 * Registers as for nw_cmd_stub: r1 = payload, r6 = length, status at [sp, #0x26].
 */
__attribute__((naked, used, section(".text.stub3a"))) void nw_key3a_stub(void)
{
    __asm volatile(
        "cmp r6, #3\n"                 /* a typed key (type byte 0): count it for the typing stats (DIAG[18]) */
        "bne 8f\n"
        "ldrb r2, [r1, #1]\n"
        "cbnz r2, 8f\n"
        "ldr r0, =0x801FFF48\n"
        "ldr r2, [r0]\n"
        "adds r2, r2, #1\n"
        "str r2, [r0]\n"
        "8:\n"
        "ldr r0, =0x801F0000\n"         /* one of our pages on screen (NW->active != 0)? */
        "ldr r2, [r0]\n"
        "ldr r3, =0x4E574839\n"         /* NW_MAGIC */
        "cmp r2, r3\n"
        "bne 3f\n"
        "ldr r2, [r0, #12]\n"
        "cmp r2, #0\n"
        "bne 5f\n"                      /* yes: no typing pop-ups over it (Notes typing, etc.) */
        "3:\n"
        "cmp r6, #3\n"
        "bne 1f\n"
        "ldrb r2, [r1, #1]\n"
        "ldrb r3, [r1, #2]\n"
        "lsls r2, r2, #8\n"
        "orrs r2, r2, r3\n"
        "ldr r0, =0x801FFF30\n"        /* DIAG[12]: last key report, to check codes */
        "str r2, [r0]\n"
        "tst r2, #0xFF00\n"            /* consumer keys only (non-zero type byte) */
        "beq 1f\n"
        "uxtb r3, r2\n"
        "cmp r3, #0xE9\n beq 2f\n"      /* volume up   */
        "cmp r3, #0xEA\n beq 2f\n"      /* volume down */
        "cmp r3, #0xE2\n beq 2f\n"      /* mute        */
        "cmp r3, #0x92\n beq 2f\n"      /* calculator 0x192 (the knob press) */
        "1:\n"
        "ldr r0, =0x410D3\n"          /* stock handler */
        "bx r0\n"
        "2:\n"
        "movs r0, #0xFE\n"
        "strb.w r0, [sp, #0x26]\n"
        "ldr r0, =0x41263\n"          /* dispatcher tail (sends the reply) */
        "bx r0\n"
        "5:\n"                         /* one of our pages: the knob and Calc go to the page (queue), all dropped */
        "cmp r6, #3\n"
        "bne 2b\n"
        "ldrb r2, [r1, #1]\n"
        "ldrb r3, [r1, #2]\n"
        "lsls r2, r2, #8\n"
        "orrs r2, r2, r3\n"
        "tst r2, #0xFF00\n"            /* a typed key (not consumer): queued marked 0x40000, for pages that take typing (dice) */
        "bne 9f\n"
        "orr r2, r2, #0x40000\n"
        "b 6f\n"
        "9:\n"
        "uxtb r3, r2\n"
        "cmp r3, #0xE9\n beq 6f\n"
        "cmp r3, #0xEA\n beq 6f\n"
        "cmp r3, #0xE2\n beq 6f\n"
        "cmp r3, #0x92\n beq 6f\n"
        "b 2b\n"
        "6:\n"
        "ldr r3, [r0, #16]\n"          /* kq[kq_w & 7] = code; kq_w++ */
        "and ip, r3, #7\n"
        "add ip, r0, ip, lsl #2\n"
        "str r2, [ip, #20]\n"
        "adds r3, r3, #1\n"
        "str r3, [r0, #16]\n"
        "b 2b\n"
        ".ltorg\n");
}


/* (always built, even without Settings, so the build never refers to a missing symbol) */
/* Jump-table target for command 0x3D: the keyboard's answer to a bridge request (A5 3D 00 20 <32 bytes>).
 * Copied for the Settings page; leaves through the dispatcher's normal exit 0x40FEE without sending anything back
 * (an acknowledgement would only be ignored by the keyboard, but there's no need to send it).
 * Registers as for nw_cmd_stub: r1 = payload, r6 = length. */
__attribute__((used)) void nw_bridge_rx(const u8 *p, u32 n)
{
    u32 i;
    if (NW->magic != NW_MAGIC || n < 32) return;
    for (i = 0; i < 32; i++) NW->br_rx[i] = p[i];
    NW->br_rx_seq++;
}
__attribute__((naked, used, section(".text.stub3d"))) void nw_br3d_stub(void)
{
    __asm volatile(
        "push {r0, r1, r2, r3, ip, lr}\n"
        "mov r0, r1\n"
        "mov r1, r6\n"
        "bl nw_bridge_rx\n"
        "pop {r0, r1, r2, r3, ip, lr}\n"
        "ldr r0, =0x40FEF\n"           /* dispatcher's normal "handled" exit (r0 = 1, add sp, pop), no reply */
        "bx r0\n"
        ".ltorg\n");
}

/* ---------------------------------------------------------------- crash recorder
 * The fault vectors (HardFault, MemManage, BusFault, UsageFault) and the task-watchdog restart call are pointed
 * here by the builder; we note where it happened, then hand over to the stock handler unchanged. */
static u32 ram_ok(u32 a) { return (a >= 0x20000000u && a < 0x20100000u - 32) || (a >= 0x80000000u && a < 0x80200000u - 32); }

__attribute__((used)) void nw_fault_note(u32 *sp, u32 exc)
{
    volatile u32 *c = CRASH;
    u32 n = c[0] == 0x31544C46u ? c[10] + 1 : 1;
    c[0] = 0x31544C46u;                      /* "FLT1" */
    c[4] = (u32)sp;
    if (ram_ok((u32)sp)) { c[1] = sp[6]; c[2] = sp[5]; c[3] = sp[7]; } else { c[1] = c[2] = c[3] = 0; }
    c[5] = *(volatile u32 *)0xE000ED28u; c[6] = *(volatile u32 *)0xE000ED2Cu;
    c[7] = *(volatile u32 *)0xE000ED34u; c[8] = *(volatile u32 *)0xE000ED38u;
    c[9] = exc; c[10] = n;
}

#define FAULT_STUB(name, orig, num) \
__attribute__((naked, used)) void name(void) { __asm volatile( \
    "tst lr, #4\n" "ite eq\n" "mrseq r0, msp\n" "mrsne r0, psp\n" "movs r1, #" #num "\n" \
    "push {r4, lr}\n" "bl nw_fault_note\n" "pop {r4, lr}\n" "ldr r0, =" #orig "\n" "bx r0\n" ".ltorg\n"); }
FAULT_STUB(nw_fault_hard, 0x9B31, 3)
FAULT_STUB(nw_fault_mem, 0xA74D, 4)
FAULT_STUB(nw_fault_bus, 0x8EC5, 5)
FAULT_STUB(nw_fault_usage, 0xCFDD, 6)

__attribute__((used)) void nw_wdog_note(u32 a0)
{
    volatile u32 *c = CRASH;
    u32 n = c[0] == 0x31474457u ? c[10] + 1 : 1;
    c[0] = 0x31474457u;                      /* "WDG1" */
    c[10] = n; c[11] = a0;
    if (ram_ok(a0)) { c[1] = ((volatile u32 *)a0)[0]; c[2] = ((volatile u32 *)a0)[1]; }   /* the task's name, if a0 points at it */
    c[3] = DIAG[2]; c[4] = DIAG[6];                                                        /* where the GUI thread was */
}

/* replaces "bl 0x112F8" at 0x113C0 (the task watchdog's restart): note it, then go on exactly as before */
__attribute__((naked, used)) void nw_wdog(void)
{
    __asm volatile(
        "push {r0, r1, r2, r3, r4, lr}\n"
        "bl nw_wdog_note\n"
        "pop {r0, r1, r2, r3, r4, lr}\n"
        "ldr r12, =0x112F9\n"
        "bx r12\n"
        ".ltorg\n");
}
