#include "gfx.h"
#include "font.h"
/* a byte of .assets (external flash): read through an aligned 32-bit load (byte loads from it misbehave on the real chip) */
u32 rom8(const void *p) { u32 a = (u32)p; return (*(const volatile u32 *)(a & ~3u) >> ((a & 3) * 8)) & 0xFF; }

/* gcc may emit calls to these for struct copies / zeroing */
void *memset(void *d, int v, u32 n) { u8 *p = d; while (n--) *p++ = (u8)v; return d; }
void *memcpy(void *d, const void *s, u32 n) { u8 *p = d; const u8 *q = s; while (n--) *p++ = *q++; return d; }
void *m_set(void *d, int v, u32 n) { return memset(d, v, n); }

u16 shade(u16 c, s32 pct)
{
    s32 r = (c >> 11) * pct / 100, g = ((c >> 5) & 63) * pct / 100, b = (c & 31) * pct / 100;
    if (r > 31) r = 31; if (g > 63) g = 63; if (b > 31) b = 31;
    return (u16)(r << 11 | g << 5 | b);
}
u16 mix(u16 a, u16 b, u32 t)
{
    u32 r = ((a >> 11) * (256 - t) + (b >> 11) * t) >> 8;
    u32 g = (((a >> 5) & 63) * (256 - t) + ((b >> 5) & 63) * t) >> 8;
    u32 bl = ((a & 31) * (256 - t) + (b & 31) * t) >> 8;
    return (u16)(r << 11 | g << 5 | bl);
}

void g_fill(u16 *px, u16 c)
{
    u32 *p = (u32 *)px, v = (u32)c | (u32)c << 16, n = SW * SH / 2;
    while (n--) *p++ = v;
}
void g_px(u16 *px, s32 x, s32 y, u16 c) { if ((u32)x < SW && (u32)y < SH) px[y * SW + x] = c; }
void g_hline(u16 *px, s32 x0, s32 x1, s32 y, u16 c)
{
    if ((u32)y >= SH) return;
    if (x0 < 0) x0 = 0;
    if (x1 > SW - 1) x1 = SW - 1;
    for (u16 *p = px + y * SW + x0; x0 <= x1; x0++) *p++ = c;
}
void g_rect(u16 *px, s32 x, s32 y, s32 w, s32 h, u16 c) { for (s32 j = 0; j < h; j++) g_hline(px, x, x + w - 1, y + j, c); }
void g_rect_blend(u16 *px, s32 x, s32 y, s32 w, s32 h, u16 c, u32 t)
{
    for (s32 j = y; j < y + h; j++) {
        if ((u32)j >= SH) continue;
        for (s32 i = x; i < x + w; i++) if ((u32)i < SW) px[j * SW + i] = mix(px[j * SW + i], c, t);
    }
}
void g_frame(u16 *px, s32 x, s32 y, s32 w, s32 h, u16 c)
{
    g_hline(px, x, x + w - 1, y, c); g_hline(px, x, x + w - 1, y + h - 1, c);
    for (s32 j = y; j < y + h; j++) { g_px(px, x, j, c); g_px(px, x + w - 1, j, c); }
}
void g_line(u16 *px, s32 x0, s32 y0, s32 x1, s32 y1, u16 c)
{
    s32 dx = x1 > x0 ? x1 - x0 : x0 - x1, dy = y1 > y0 ? y0 - y1 : y1 - y0, sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1, e = dx + dy;
    for (;;) {
        g_px(px, x0, y0, c);
        if (x0 == x1 && y0 == y1) break;
        s32 e2 = 2 * e;
        if (e2 >= dy) { e += dy; x0 += sx; }
        if (e2 <= dx) { e += dx; y0 += sy; }
    }
}
/* filled triangle, scanline: top-left fill rule close enough for pixel art (edges shared by two shapes overlap) */
void g_tri(u16 *px, s32 x0, s32 y0, s32 x1, s32 y1, s32 x2, s32 y2, u16 c)
{
    s32 t;
    if (y0 > y1) { t = y0; y0 = y1; y1 = t; t = x0; x0 = x1; x1 = t; }
    if (y1 > y2) { t = y1; y1 = y2; y2 = t; t = x1; x1 = x2; x2 = t; }
    if (y0 > y1) { t = y0; y0 = y1; y1 = t; t = x0; x0 = x1; x1 = t; }
    if (y2 == y0) { s32 a = x0 < x1 ? x0 : x1, b = x0 > x1 ? x0 : x1; if (x2 < a) a = x2; if (x2 > b) b = x2; g_hline(px, a, b, y0, c); return; }
    for (s32 y = y0 < 0 ? 0 : y0; y <= y2 && y < SH; y++) {
        s32 xa = x0 + (x2 - x0) * (y - y0) / (y2 - y0), xb;
        if (y < y1) xb = x0 + (x1 - x0) * (y - y0) / (y1 - y0);
        else xb = y2 == y1 ? x1 : x1 + (x2 - x1) * (y - y1) / (y2 - y1);
        if (xa > xb) { t = xa; xa = xb; xb = t; }
        g_hline(px, xa, xb, y, c);
    }
}
void g_quad(u16 *px, s32 x0, s32 y0, s32 x1, s32 y1, s32 x2, s32 y2, s32 x3, s32 y3, u16 c)
{
    g_tri(px, x0, y0, x1, y1, x2, y2, c);
    g_tri(px, x0, y0, x2, y2, x3, y3, c);
}
void g_ellipse(u16 *px, s32 cx, s32 cy, s32 rx, s32 ry, u16 c, u32 blend)
{
    if (rx <= 0 || ry <= 0) return;
    for (s32 j = -ry; j <= ry; j++) {
        s32 y = cy + j;
        if ((u32)y >= SH) continue;
        for (s32 i = -rx; i <= rx; i++) {
            if (i * i * ry * ry + j * j * rx * rx > rx * rx * ry * ry) continue;
            s32 x = cx + i;
            if ((u32)x >= SW) continue;
            px[y * SW + x] = blend ? mix(px[y * SW + x], c, blend) : c;
        }
    }
}

s32 g_text(u16 *px, s32 x, s32 y, const char *s, u16 c)
{
    for (; *s; s++) {
        u32 ch = (u8)*s;
        if (ch >= 'a' && ch <= 'z') ch -= 32;
        if (ch < 32 || ch > 95) ch = '?';
        const u8 *g = FONT5[ch - 32];
        for (s32 i = 0; i < 5; i++) {
            u32 col = g[i];
            for (s32 j = 0; j < 7; j++)
                if (col >> j & 1) g_px(px, x + i, y + j, c);
        }
        x += 6;
    }
    return x;
}
s32 g_text_w(const char *s) { s32 n = 0; while (*s++) n++; return n ? n * 6 - 1 : 0; }
void g_text_c(u16 *px, s32 cx, s32 y, const char *s, u16 c) { g_text(px, cx - g_text_w(s) / 2, y, s, c); }

char *s_num(char *d, s32 v)
{
    char t[12]; s32 n = 0; u32 u = v < 0 ? (u32)-v : (u32)v;
    if (v < 0) *d++ = '-';
    do { t[n++] = (char)('0' + u % 10); u /= 10; } while (u);
    while (n) *d++ = t[--n];
    *d = 0;
    return d;
}
char *s_cat(char *d, const char *s) { while (*s) *d++ = *s++; *d = 0; return d; }
