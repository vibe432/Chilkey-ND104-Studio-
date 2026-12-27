/* Tiny Town drawing: everything draws into the 320x172 RGB565 picture the firmware hands to frame(). */
#ifndef GFX_H
#define GFX_H
#include "town.h"
#define RGB(r, g, b) ((u16)((((r) >> 3) << 11) | (((g) >> 2) << 5) | ((b) >> 3)))
static inline u16 rgb24(u32 c) { return RGB((c >> 16) & 255, (c >> 8) & 255, c & 255); }
u16 shade(u16 c, s32 pct);                       /* pct 100 = same, <100 darker, >100 lighter */
u16 mix(u16 a, u16 b, u32 t);                    /* t 0..256 from a to b */
void g_fill(u16 *px, u16 c);
void g_rect(u16 *px, s32 x, s32 y, s32 w, s32 h, u16 c);
void g_rect_blend(u16 *px, s32 x, s32 y, s32 w, s32 h, u16 c, u32 t);
void g_frame(u16 *px, s32 x, s32 y, s32 w, s32 h, u16 c);
void g_px(u16 *px, s32 x, s32 y, u16 c);
void g_hline(u16 *px, s32 x0, s32 x1, s32 y, u16 c);
void g_line(u16 *px, s32 x0, s32 y0, s32 x1, s32 y1, u16 c);
void g_tri(u16 *px, s32 x0, s32 y0, s32 x1, s32 y1, s32 x2, s32 y2, u16 c);
void g_quad(u16 *px, s32 x0, s32 y0, s32 x1, s32 y1, s32 x2, s32 y2, s32 x3, s32 y3, u16 c);
void g_ellipse(u16 *px, s32 cx, s32 cy, s32 rx, s32 ry, u16 c, u32 blend);   /* blend 0 = solid, else 1..256 */
s32 g_text(u16 *px, s32 x, s32 y, const char *s, u16 c);                      /* returns the x after the text */
s32 g_text_w(const char *s);
void g_text_c(u16 *px, s32 cx, s32 y, const char *s, u16 c);                  /* centred on cx */
char *s_num(char *d, s32 v);                                                  /* writes v, returns the end */
char *s_cat(char *d, const char *s);
void *m_set(void *d, int v, u32 n);
u32 rom8(const void *p);
#endif
