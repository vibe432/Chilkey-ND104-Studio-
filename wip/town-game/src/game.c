/* Tiny Town, milestone 1: one house room, one person with needs who walks where you point and uses furniture.
 * Controls: arrows move the cursor (tile), knob turns jump between things, Enter / knob press opens the action
 * menu (or walks to the floor tile), Calc closes menus. 1 real second = 1 game minute. */
#include "gfx.h"

#define GW 8                    /* room size in tiles */
#define GH 8
#define TW 16                   /* half a tile's width / height on screen (tiles are 32 x 16 diamonds) */
#define TH 8
#define WALL_H 40
#define HUD_H 11
#define FX 256                  /* fixed point: 1 tile = 256 */

enum { N_HUNGER, N_ENERGY, N_HYGIENE, N_BLADDER, N_FUN, N_COUNT };
static const char *const NEED_NAME[N_COUNT] = {"HUNGER", "ENERGY", "HYGIENE", "BLADDER", "FUN"};

enum { O_BED, O_FRIDGE, O_STOVE, O_SOFA, O_TV, O_SHOWER, O_TOILET, O_TABLE, O_PLANT, O_KINDS };
typedef struct { const char *name; u8 w, d, h; u32 top, side; s8 use_dx, use_dy; u8 need; u16 gain; u16 mins; const char *verb; } kind_t;
/* use_dx/dy: where the person stands, relative to the object's first tile */
static const kind_t KIND[O_KINDS] = {
    [O_BED]    = {"BED",    2, 1, 10, 0x4F7BD6, 0x7A5634, 0, 1, N_ENERGY, 1000, 420, "SLEEP"},
    [O_FRIDGE] = {"FRIDGE", 1, 1, 30, 0xE8EEF2, 0xB8C4CC, 1, 0, N_HUNGER, 600, 30, "GRAB A SNACK"},
    [O_STOVE]  = {"STOVE",  1, 1, 14, 0x3A3F46, 0xD9DEE2, 1, 0, N_HUNGER, 1000, 60, "COOK A MEAL"},
    [O_SOFA]   = {"SOFA",   2, 1, 9,  0xC2553F, 0x96402F, 0, 1, N_ENERGY, 250, 45, "NAP"},
    [O_TV]     = {"TV",     1, 1, 16, 0x202428, 0x484E56, 0, 2, N_FUN, 700, 60, "WATCH TV"},
    [O_SHOWER] = {"SHOWER", 1, 1, 34, 0xBFE6F2, 0x8FB8C6, 0, 1, N_HYGIENE, 1000, 20, "SHOWER"},
    [O_TOILET] = {"TOILET", 1, 1, 10, 0xF4F6F8, 0xC9CFD4, 0, 1, N_BLADDER, 1000, 5, "USE TOILET"},
    [O_TABLE]  = {"TABLE",  1, 1, 9,  0xA8743F, 0x7A5230, 1, 0, N_FUN, 150, 30, "DAYDREAM"},
    [O_PLANT]  = {"PLANT",  1, 1, 18, 0x3FA34D, 0x8A5A36, 1, 0, N_FUN, 80, 10, "WATER PLANT"},
};

typedef struct { u8 kind, x, y; } obj_t;
#define MAX_OBJ 16
#define MAX_PATH 64

typedef struct {
    s32 x, y;                   /* position, fixed point tiles (centre of tile = +128) */
    u8 path[MAX_PATH][2], plen, pat;
    s16 need[N_COUNT];          /* 0..1000 */
    s8 doing;                   /* object index being used, -1 none */
    u8 going_to_use;            /* walking to doing's use tile */
    u16 left;                   /* game minutes left of the action */
    u32 walk_t;                 /* for the walk animation */
    u32 idle_ms;
    u32 skin, hair, shirt, pants;
    char name[12];
    u8 face;                    /* 0 down-right .. 3 */
} person_t;

typedef struct {
    u32 got;                    /* (first: the entry stubs load r9 from here) */
    u32 seed;
    u32 ms;                     /* real ms into the current game minute */
    u32 minute;                 /* game minutes since day 1 00:00 */
    s32 money;
    obj_t obj[MAX_OBJ]; u8 nobj;
    person_t p;
    s8 cx, cy;                  /* cursor tile */
    s32 camx, camy, cam_tx, cam_ty;   /* screen offset of tile (0,0)'s top corner, and where it eases to */
    u8 menu, menu_sel, menu_n, menu_obj;   /* action menu open, its choice, number of entries, for which object */
    u8 target;                  /* knob jumping: index of the last thing picked */
    u32 last_key, keys_seen, t;
    char toast[32]; u32 toast_ms;
} game_t;

static u32 rnd(game_t *g) { g->seed = g->seed * 1103515245u + 12345u; return g->seed >> 16; }

/* ---- the room ---- */
static s32 obj_at(game_t *g, s32 x, s32 y)
{
    for (s32 i = 0; i < g->nobj; i++) {
        const obj_t *o = &g->obj[i]; const kind_t *k = &KIND[o->kind];
        if (x >= o->x && x < o->x + k->w && y >= o->y && y < o->y + k->d) return i;
    }
    return -1;
}
static u32 walkable(game_t *g, s32 x, s32 y) { return x >= 0 && y >= 0 && x < GW && y < GH && obj_at(g, x, y) < 0; }
static void add(game_t *g, u32 kind, u32 x, u32 y) { if (g->nobj < MAX_OBJ) { obj_t *o = &g->obj[g->nobj++]; o->kind = (u8)kind; o->x = (u8)x; o->y = (u8)y; } }

/* breadth-first path over the tile grid (4 directions) */
static u32 find_path(game_t *g, s32 tx, s32 ty)
{
    person_t *p = &g->p;
    s32 sx = p->x / FX, sy = p->y / FX;
    u8 from[GW * GH], q[GW * GH];
    u32 qh = 0, qt = 0;
    if (!walkable(g, tx, ty)) return 0;
    m_set(from, 0xFF, sizeof from);
    from[sy * GW + sx] = (u8)(sy * GW + sx);
    q[qt++] = (u8)(sy * GW + sx);
    while (qh < qt) {
        u32 c = q[qh++]; s32 x = c % GW, y = c / GW;
        if (x == tx && y == ty) break;
        static const s8 D[4][2] = {{1, 0}, {-1, 0}, {0, 1}, {0, -1}};
        for (u32 d = 0; d < 4; d++) {
            s32 nx = x + D[d][0], ny = y + D[d][1];
            if (!walkable(g, nx, ny) || from[ny * GW + nx] != 0xFF) continue;
            from[ny * GW + nx] = (u8)c;
            q[qt++] = (u8)(ny * GW + nx);
        }
    }
    if (from[ty * GW + tx] == 0xFF) return 0;
    u8 rev[MAX_PATH][2]; u32 n = 0, c = (u32)(ty * GW + tx);
    while (c != (u32)(sy * GW + sx) && n < MAX_PATH) { rev[n][0] = (u8)(c % GW); rev[n][1] = (u8)(c / GW); n++; c = from[c]; }
    p->plen = (u8)n; p->pat = 0;
    for (u32 i = 0; i < n; i++) { p->path[i][0] = rev[n - 1 - i][0]; p->path[i][1] = rev[n - 1 - i][1]; }
    return 1;
}

static void toast(game_t *g, const char *s) { char *d = g->toast; while (*s && d < g->toast + 31) *d++ = *s++; *d = 0; g->toast_ms = 2500; }

static void use_obj(game_t *g, s32 i)
{
    person_t *p = &g->p; const obj_t *o = &g->obj[i]; const kind_t *k = &KIND[o->kind];
    s32 ux = o->x + k->use_dx, uy = o->y + k->use_dy;
    if (ux >= GW) ux = o->x - 1;
    if (uy >= GH) uy = o->y - 1;
    p->doing = (s8)i; p->left = 0;
    if (p->x / FX == ux && p->y / FX == uy) { p->going_to_use = 0; p->left = k->mins; p->plen = 0; return; }
    if (!find_path(g, ux, uy)) { p->doing = -1; toast(g, "CAN'T GET THERE"); return; }
    p->going_to_use = 1;
}

void game_init(const tg_svc_t *s, void *st)
{
    game_t *g = st;
    g->seed = s->now() | 1;
    g->minute = 8 * 60;         /* day 1, 8:00 */
    g->money = 1000;
    add(g, O_BED, 0, 0); add(g, O_SHOWER, 3, 0); add(g, O_TOILET, 4, 0);
    add(g, O_FRIDGE, 7, 2); add(g, O_STOVE, 7, 3); add(g, O_TABLE, 6, 5);
    add(g, O_SOFA, 1, 5); add(g, O_TV, 1, 7); add(g, O_PLANT, 7, 7);
    person_t *p = &g->p;
    p->x = 4 * FX + 128; p->y = 4 * FX + 128; p->doing = -1;
    for (u32 i = 0; i < N_COUNT; i++) p->need[i] = (s16)(550 + rnd(g) % 300);
    p->skin = 0xC68642; p->hair = 0x2B1B12; p->shirt = 0x3FA9F5; p->pants = 0x34495E;
    s_cat(p->name, "ALEX");
    g->cx = 4; g->cy = 4;
    g->cam_tx = g->camx = SW / 2; g->cam_ty = g->camy = HUD_H + WALL_H + 4;
}

/* ---- simulation ---- */
static void game_minute(game_t *g)
{
    static const s16 DECAY[N_COUNT] = {3, 2, 2, 4, 3};   /* per game minute */
    person_t *p = &g->p;
    g->minute++;
    for (u32 i = 0; i < N_COUNT; i++) { p->need[i] -= DECAY[i]; if (p->need[i] < 0) p->need[i] = 0; }
    if (p->doing >= 0 && !p->going_to_use && p->left) {
        const kind_t *k = &KIND[g->obj[p->doing].kind];
        s32 v = p->need[k->need] + k->gain / k->mins + DECAY[k->need] + 1;
        p->need[k->need] = (s16)(v > 1000 ? 1000 : v);
        if (--p->left == 0 || p->need[k->need] >= 1000) { p->doing = -1; p->left = 0; p->idle_ms = 0; }
    }
}

static void autonomy(game_t *g)
{
    person_t *p = &g->p;
    s32 worst = -1, wv = 450;
    for (s32 i = 0; i < N_COUNT; i++) if (p->need[i] < wv) { wv = p->need[i]; worst = i; }
    if (worst < 0) return;
    s32 best = -1, bg = 0;
    for (s32 i = 0; i < g->nobj; i++) { const kind_t *k = &KIND[g->obj[i].kind]; if (k->need == worst && k->gain > bg) { bg = k->gain; best = i; } }
    if (best >= 0) use_obj(g, best);
}

static void walk(game_t *g, u32 dt)
{
    person_t *p = &g->p;
    if (!p->plen || p->pat >= p->plen) {
        if (p->plen && p->doing >= 0 && p->going_to_use) { p->going_to_use = 0; p->left = KIND[g->obj[p->doing].kind].mins; }
        p->plen = 0;
        return;
    }
    s32 tx = p->path[p->pat][0] * FX + 128, ty = p->path[p->pat][1] * FX + 128, step = (s32)dt * FX * 2 / 1000;   /* 2 tiles/s */
    s32 dx = tx - p->x, dy = ty - p->y;
    if (dx) p->face = dx > 0 ? 0 : 2; else if (dy) p->face = dy > 0 ? 1 : 3;
    if (dx > step) dx = step; if (dx < -step) dx = -step;
    if (dy > step) dy = step; if (dy < -step) dy = -step;
    p->x += dx; p->y += dy;
    p->walk_t += dt;
    if (p->x == tx && p->y == ty) p->pat++;
}

/* ---- drawing ---- */
static void iso(game_t *g, s32 fx, s32 fy, s32 *sx, s32 *sy)      /* fixed-point tile position -> screen */
{
    *sx = g->camx + (fx - fy) * TW / FX;
    *sy = g->camy + (fx + fy) * TH / FX;
}

static void draw_floor(game_t *g, u16 *px)
{
    u16 a = rgb24(0xC79A5B), b = rgb24(0xB98A4D), line = rgb24(0x8E6634);
    for (s32 y = 0; y < GH; y++)
        for (s32 x = 0; x < GW; x++) {
            s32 x0, y0; iso(g, x * FX, y * FX, &x0, &y0);
            u16 c = (x + y) & 1 ? a : b;
            g_quad(px, x0, y0, x0 + TW, y0 + TH, x0, y0 + 2 * TH, x0 - TW, y0 + TH, c);
            g_line(px, x0, y0, x0 + TW, y0 + TH, line);
        }
    /* back walls: along y = 0 (upper right) and x = 0 (upper left) */
    u16 wl = rgb24(0xE7D3B0), wr = rgb24(0xD8C29A), trim = rgb24(0x9C7B52), dot = rgb24(0xCDB487);
    s32 ax, ay, bx, by, cx, cy;
    iso(g, 0, 0, &ax, &ay); iso(g, GW * FX, 0, &bx, &by); iso(g, 0, GH * FX, &cx, &cy);
    g_quad(px, ax, ay - WALL_H, bx, by - WALL_H, bx, by, ax, ay, wr);
    g_quad(px, cx, cy - WALL_H, ax, ay - WALL_H, ax, ay, cx, cy, wl);
    for (s32 i = 1; i < GW; i += 1) {   /* wallpaper dots */
        s32 sx, sy; iso(g, i * FX, 0, &sx, &sy);
        for (s32 j = 8; j < WALL_H - 4; j += 10) g_px(px, sx, sy - j, dot);
        iso(g, 0, i * FX, &sx, &sy);
        for (s32 j = 8; j < WALL_H - 4; j += 10) g_px(px, sx, sy - j, dot);
    }
    g_line(px, ax, ay - WALL_H, bx, by - WALL_H, trim); g_line(px, cx, cy - WALL_H, ax, ay - WALL_H, trim);
    g_line(px, ax, ay, ax, ay - WALL_H, trim);
    /* a window on the right wall */
    s32 wx, wy; iso(g, 5 * FX, 0, &wx, &wy);
    g_quad(px, wx, wy - 30, wx + 2 * TW, wy - 30 + 2 * TH, wx + 2 * TW, wy - 12 + 2 * TH, wx, wy - 12, rgb24(0x9FD6F0));
    g_line(px, wx + TW, wy - 30 + TH, wx + TW, wy - 12 + TH, trim);
}

static void draw_box(game_t *g, u16 *px, const obj_t *o, u32 hl)
{
    const kind_t *k = &KIND[o->kind];
    s32 ax, ay, bx, by, cx, cy, dx, dy, h = k->h;
    iso(g, o->x * FX, o->y * FX, &ax, &ay);
    iso(g, (o->x + k->w) * FX, o->y * FX, &bx, &by);
    iso(g, (o->x + k->w) * FX, (o->y + k->d) * FX, &cx, &cy);
    iso(g, o->x * FX, (o->y + k->d) * FX, &dx, &dy);
    u16 top = rgb24(k->top), side = rgb24(k->side);
    if (hl) { top = mix(top, 0xFFFF, 70); side = mix(side, 0xFFFF, 50); }
    g_quad(px, dx, dy - h, cx, cy - h, cx, cy, dx, dy, shade(side, 85));      /* left face */
    g_quad(px, cx, cy - h, bx, by - h, bx, by, cx, cy, shade(side, 65));      /* right face */
    g_quad(px, ax, ay - h, bx, by - h, cx, cy - h, dx, dy - h, top);          /* top */
    u16 edge = shade(side, 45);
    g_line(px, dx, dy - h, cx, cy - h, edge); g_line(px, cx, cy - h, bx, by - h, edge); g_line(px, cx, cy - h, cx, cy, edge);
    /* small details so things read at this size */
    switch (o->kind) {
    case O_BED: g_quad(px, ax, ay - h, ax + 10, ay - h + 5, ax, ay - h + 10, ax - 10, ay - h + 5, 0xFFFF); break;   /* pillow */
    case O_TV: g_quad(px, cx - 2, cy - h + 2, bx - 2, by - h + 2, bx - 2, by - 3, cx - 2, cy - 3, (g->t / 300) & 1 ? rgb24(0x5AC8FA) : rgb24(0x7FDBFF)); break;
    case O_STOVE: g_ellipse(px, (ax + cx) / 2, (ay + cy) / 2 - h, 4, 2, rgb24(0x111111), 0); break;
    case O_PLANT: g_ellipse(px, (ax + cx) / 2, (ay + cy) / 2 - h - 4, 7, 6, rgb24(0x2E8B3A), 0); g_ellipse(px, (ax + cx) / 2 - 2, (ay + cy) / 2 - h - 6, 3, 2, rgb24(0x5FC86B), 0); break;
    case O_FRIDGE: g_line(px, cx - 4, cy - h + 6, cx - 4, cy - 6, shade(side, 40)); break;
    }
}

static void draw_person(game_t *g, u16 *px, person_t *p)
{
    s32 sx, sy; iso(g, p->x, p->y, &sx, &sy);
    u32 sleeping = p->doing >= 0 && !p->going_to_use && g->obj[p->doing].kind == O_BED;
    g_ellipse(px, sx, sy, 5, 2, 0, 110);                              /* shadow */
    if (sleeping) return;                                             /* in bed: drawn as a lump in draw_world */
    u32 moving = p->plen != 0, ph = (p->walk_t / 140) & 1;
    u16 skin = rgb24(p->skin), hair = rgb24(p->hair), shirt = rgb24(p->shirt), pants = rgb24(p->pants);
    s32 l1 = moving && ph ? 1 : 0, l2 = moving && !ph ? 1 : 0;
    g_rect(px, sx - 3, sy - 7 + l1, 2, 7 - l1, pants);                /* legs */
    g_rect(px, sx + 1, sy - 7 + l2, 2, 7 - l2, pants);
    g_rect(px, sx - 3, sy - 14, 6, 7, shirt);                         /* body */
    g_rect(px, sx - 4, sy - 13, 1, 5, skin); g_rect(px, sx + 3, sy - 13, 1, 5, skin);   /* arms */
    g_rect(px, sx - 3, sy - 20, 6, 6, skin);                          /* head */
    g_rect(px, sx - 3, sy - 21, 6, 2, hair);
    if (p->face == 3 || p->face == 2) g_rect(px, sx - 3, sy - 19, 6, 3, hair);   /* facing away: back of the head */
    else { g_px(px, sx - 1 + (p->face == 0), sy - 17, 0); g_px(px, sx + 1 + (p->face == 0), sy - 17, 0); }
}

/* objects and people back to front: depth = x + y of their front-most tile */
static void draw_world(game_t *g, u16 *px)
{
    s32 cur = obj_at(g, g->cx, g->cy);
    person_t *p = &g->p;
    s32 pd = (p->x + p->y) / FX;
    u32 drawn_p = 0;
    for (s32 d = 0; d <= GW + GH; d++) {
        for (s32 i = 0; i < g->nobj; i++) {
            const obj_t *o = &g->obj[i]; const kind_t *k = &KIND[o->kind];
            if (o->x + k->w - 1 + o->y + k->d - 1 != d) continue;
            draw_box(g, px, o, i == cur);
            if (o->kind == O_BED && p->doing == i && !p->going_to_use) {   /* someone asleep: a lump + Zz */
                s32 sx, sy; iso(g, (o->x * FX + FX), o->y * FX + 128, &sx, &sy);
                g_ellipse(px, sx, sy - KIND[O_BED].h - 2, 9, 3, rgb24(p->shirt), 0);
                g_rect(px, sx - 12, sy - KIND[O_BED].h - 5, 5, 4, rgb24(p->skin));
                if ((g->t / 500) & 1) g_text(px, sx - 4, sy - KIND[O_BED].h - 18, "Z", 0xFFFF);
            }
        }
        if (!drawn_p && pd <= d) { draw_person(g, px, p); drawn_p = 1; }
    }
    if (!drawn_p) draw_person(g, px, p);
}

static void draw_cursor(game_t *g, u16 *px)
{
    s32 x0, y0; iso(g, g->cx * FX, g->cy * FX, &x0, &y0);
    u16 c = (g->t / 250) & 1 ? 0xFFFF : rgb24(0xFFE066);
    g_line(px, x0, y0, x0 + TW, y0 + TH, c); g_line(px, x0 + TW, y0 + TH, x0, y0 + 2 * TH, c);
    g_line(px, x0, y0 + 2 * TH, x0 - TW, y0 + TH, c); g_line(px, x0 - TW, y0 + TH, x0, y0, c);
}

static const char *const DAY[7] = {"MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"};

static void draw_hud(const tg_svc_t *s, game_t *g, u16 *px)
{
    char b[40], *e;
    u16 acc = rgb24(s->accent);
    g_rect(px, 0, 0, SW, HUD_H, rgb24(0x1B1E24));
    g_hline(px, 0, SW - 1, HUD_H - 1, acc);
    u32 m = g->minute % 1440, h = m / 60, mm = m % 60, h12 = h % 12 ? h % 12 : 12;
    e = s_cat(b, DAY[(g->minute / 1440) % 7]); e = s_cat(e, " ");
    e = s_num(e, (s32)h12); e = s_cat(e, mm < 10 ? ":0" : ":"); e = s_num(e, (s32)mm); s_cat(e, h < 12 ? " AM" : " PM");
    g_text(px, 3, 2, b, 0xFFFF);
    e = s_cat(b, "$"); s_num(e, g->money);
    g_text(px, SW - 3 - g_text_w(b), 2, b, rgb24(0x7EE081));
    g_text_c(px, SW / 2, 2, g->p.name, acc);

    /* needs, bottom left */
    person_t *p = &g->p;
    s32 y = SH - N_COUNT * 8 - 3;
    g_rect_blend(px, 0, y - 3, 96, N_COUNT * 8 + 6, 0, 150);
    for (u32 i = 0; i < N_COUNT; i++) {
        s32 v = p->need[i], w = v * 40 / 1000;
        u16 c = v > 600 ? rgb24(0x5BD46A) : v > 300 ? rgb24(0xF2C14E) : rgb24(0xEF5B5B);
        g_text(px, 3, y + i * 8, NEED_NAME[i], rgb24(0xCFD3DA));
        g_rect(px, 52, y + i * 8 + 1, 40, 5, rgb24(0x3A3F48));
        g_rect(px, 52, y + i * 8 + 1, w, 5, c);
    }
    /* what the person is doing, bottom right */
    const char *act = p->doing >= 0 ? KIND[g->obj[p->doing].kind].verb : p->plen ? "WALKING" : "IDLE";
    g_rect_blend(px, SW - 6 - g_text_w(act) - 4, SH - 14, g_text_w(act) + 8, 12, 0, 150);
    g_text(px, SW - 6 - g_text_w(act), SH - 12, act, 0xFFFF);
    /* key test readout (milestone 1: learning what the keyboard sends) */
    e = s_cat(b, "KEY "); { static const char HX[] = "0123456789ABCDEF"; u32 k = g->last_key; for (s32 sh = 16; sh >= 0; sh -= 4) *e++ = HX[(k >> sh) & 15]; *e = 0; }
    e = s_cat(e, " #"); s_num(e, (s32)g->keys_seen);
    g_text(px, SW - 3 - g_text_w(b), HUD_H + 3, b, rgb24(0x8A9099));

    if (g->toast_ms) { s32 w = g_text_w(g->toast) + 10; g_rect(px, SW / 2 - w / 2, HUD_H + 16, w, 12, rgb24(0x1B1E24)); g_text_c(px, SW / 2, HUD_H + 18, g->toast, rgb24(0xFFE066)); }
}

/* the action menu: a little card next to the cursor */
static void menu_items(game_t *g, const char **it, u32 *n)
{
    *n = 0;
    if (g->menu_obj == 0xFF) { it[(*n)++] = "GO HERE"; return; }
    const kind_t *k = &KIND[g->obj[g->menu_obj].kind];
    it[(*n)++] = k->verb;
    if (g->menu_obj != 0xFF && g->obj[g->menu_obj].kind == O_FRIDGE) it[(*n)++] = "HAVE A DRINK";
    it[(*n)++] = "CANCEL";
}
static void draw_menu(const tg_svc_t *s, game_t *g, u16 *px)
{
    const char *it[4]; u32 n; menu_items(g, it, &n);
    const char *title = g->menu_obj == 0xFF ? "FLOOR" : KIND[g->obj[g->menu_obj].kind].name;
    s32 w = 100, h = 14 + (s32)n * 11, x = SW - w - 6, y = HUD_H + 14;
    u16 acc = rgb24(s->accent);
    g_rect(px, x, y, w, h, rgb24(0x1B1E24)); g_frame(px, x, y, w, h, acc);
    g_text(px, x + 5, y + 3, title, acc);
    for (u32 i = 0; i < n; i++) {
        if (i == g->menu_sel) g_rect(px, x + 2, y + 12 + i * 11, w - 4, 10, mix(rgb24(0x1B1E24), acc, 110));
        g_text(px, x + 6, y + 13 + i * 11, it[i], 0xFFFF);
    }
}

void game_frame(const tg_svc_t *s, void *st, u16 *px, u32 dt)
{
    game_t *g = st;
    g->t += dt;
    g->ms += dt;
    while (g->ms >= 1000) { g->ms -= 1000; game_minute(g); }
    if (g->toast_ms) g->toast_ms = g->toast_ms > dt ? g->toast_ms - dt : 0;
    person_t *p = &g->p;
    walk(g, dt);
    if (p->doing < 0 && !p->plen) { p->idle_ms += dt; if (p->idle_ms > 4000) { p->idle_ms = 0; autonomy(g); } }

    /* camera: keep the cursor on screen, eased */
    s32 csx = SW / 2 - (g->cx - g->cy) * TW, csy = HUD_H + WALL_H + 4 + (SH - HUD_H - WALL_H - 40) / 2 - (g->cx + g->cy) * TH + 40;
    if (csy > HUD_H + WALL_H + 4) csy = HUD_H + WALL_H + 4;
    if (csy < SH - (GW + GH) * TH - 30) csy = SH - (GW + GH) * TH - 30;
    if (csx > SW / 2 + 40) csx = SW / 2 + 40;
    if (csx < SW / 2 - 40) csx = SW / 2 - 40;
    g->cam_tx = csx; g->cam_ty = csy;
    g->camx += (g->cam_tx - g->camx + (g->cam_tx > g->camx ? 3 : g->cam_tx < g->camx ? -3 : 0)) / 4;
    g->camy += (g->cam_ty - g->camy + (g->cam_ty > g->camy ? 3 : g->cam_ty < g->camy ? -3 : 0)) / 4;

    g_fill(px, rgb24(0x2A2F38));
    draw_floor(g, px);
    draw_cursor(g, px);
    draw_world(g, px);
    draw_hud(s, g, px);
    if (g->menu) draw_menu(s, g, px);
}

void game_key(const tg_svc_t *s, void *st, u32 code)
{
    game_t *g = st;
    g->last_key = code; g->keys_seen++;
    if (!(code & K_TYPED)) code &= 0xFF;                       /* consumer keys arrive as 0x1xx (type byte 1) */
    if ((code & 0xFF) == 0 && (code & K_TYPED)) return;      /* (key-up reports, if the keyboard sends them) */
    if (g->menu) {
        const char *it[4]; u32 n; menu_items(g, it, &n);
        if (code == K_UP || code == K_KNOB_L) g->menu_sel = (u8)((g->menu_sel + n - 1) % n);
        else if (code == K_DOWN || code == K_KNOB_R) g->menu_sel = (u8)((g->menu_sel + 1) % n);
        else if (code == K_CALC) g->menu = 0;
        else if (code == K_ENTER || code == K_PRESS) {
            const char *pick = it[g->menu_sel];
            g->menu = 0;
            if (pick[0] == 'C' && pick[1] == 'A' && pick[2] == 'N') return;
            if (g->menu_obj == 0xFF) { g->p.doing = -1; if (!find_path(g, g->cx, g->cy)) toast(g, "CAN'T GET THERE"); }
            else use_obj(g, g->menu_obj);
        }
        return;
    }
    if (code == K_UP) g->cy--;
    else if (code == K_DOWN) g->cy++;
    else if (code == K_LEFT) g->cx--;
    else if (code == K_RIGHT) g->cx++;
    else if (code == K_KNOB_R || code == K_KNOB_L) {               /* jump between the things in the room */
        g->target = (u8)((g->target + (code == K_KNOB_R ? 1 : g->nobj - 1)) % g->nobj);
        g->cx = (s8)g->obj[g->target].x; g->cy = (s8)g->obj[g->target].y;
    } else if (code == K_ENTER || code == K_PRESS) {
        s32 o = obj_at(g, g->cx, g->cy);
        g->menu = 1; g->menu_sel = 0; g->menu_obj = (u8)(o < 0 ? 0xFF : o);
    }
    if (g->cx < 0) g->cx = 0; if (g->cy < 0) g->cy = 0;
    if (g->cx >= GW) g->cx = GW - 1; if (g->cy >= GH) g->cy = GH - 1;
}

void tg_init_e(const tg_svc_t *, void *); void tg_frame_e(const tg_svc_t *, void *, u16 *, u32); void tg_key_e(const tg_svc_t *, void *, u32);
__attribute__((section(".head"), used)) const tg_head_t HEAD = {
    TG_MAGIC, TG_API, 0, 0, sizeof(game_t), tg_init_e, tg_frame_e, tg_key_e, 0, 0,
};
