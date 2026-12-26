/* Compiled WITHOUT -fPIC: runs before r9 is set. Only word reads from the external flash. */
#include "town.h"
extern u32 __rd_start[], __rd_end[], __bss_end[], __got_org[];
extern const tg_head_t HEAD;
u32 tg_setup(const tg_svc_t *s, u32 *st)
{
    u32 n = (u32)__rd_end - (u32)__rd_start, all = (u32)__bss_end - (u32)__rd_start, i, delta;
    const volatile u32 *src = (const volatile u32 *)__rd_start;
    const volatile u32 *rel = (const volatile u32 *)((u32)&HEAD + HEAD.reloc_at);
    u32 *m = s->alloc(all + 4);
    st[0] = 0;
    if (!m) return 0;
    for (i = 0; i < n / 4; i++) m[i] = src[i];
    for (; i < all / 4; i++) m[i] = 0;
    delta = (u32)m - (u32)__rd_start;
    for (i = 0; i < HEAD.reloc_n; i++) m[rel[i] / 4] += delta;   /* pointers into .rd/.bss now point into the copy */
    st[0] = (u32)m + ((u32)__got_org - (u32)__rd_start);
    return st[0];
}
