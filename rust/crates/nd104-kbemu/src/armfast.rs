//! Pre-decoded fast path for the Cortex-M33 core.
//!
//! Each 16-bit / 32-bit instruction in flash is decoded once into an `Op`. The common
//! instructions then run through flat handlers; everything else (IT blocks, exception
//! returns, peripheral or XIP accesses, rarely used encodings) returns `false` so the
//! exact decoder in `arm.rs` runs it. Memory accesses here only touch plain RAM / flash
//! through `FastMem`, which cannot fault and has no side effects, so semantics are identical.

use crate::arm::{add_with_carry, sext, Arm};
use crate::cpu::{Bus, FastMem};

#[derive(Clone, Copy, Default)]
pub struct Op {
    k: u8,
    a: u8,
    b: u8,
    c: u8,
    /// 1 = 32-bit instruction
    w: u8,
    imm: u32,
}

// kinds (0 = not decoded yet)
const SLOW: u8 = 1;
const MOVS_I: u8 = 2;
const CMP_I: u8 = 3;
const ADDS_I: u8 = 4; // a = rd, b = rn
const SUBS_I: u8 = 5;
const ADDS_R: u8 = 6; // a = rd, b = rn, c = rm
const SUBS_R: u8 = 7;
const DP: u8 = 8; // a = rdn, b = rm, c = op
const ADD_HI: u8 = 9;
const CMP_HI: u8 = 10;
const MOV_HI: u8 = 11;
const BX: u8 = 12; // a = rm, c = link
const LDR_LIT: u8 = 13; // a = rt, imm = address
const LD: u8 = 14; // a = rt, b = rn, c = size | signed<<3, imm = offset
const ST: u8 = 15; // a = rt, b = rn, c = size, imm = offset
const LDR_R: u8 = 16; // a = rt, b = rn, c = rm, imm = size | signed<<3
const STR_R: u8 = 17; // a = rt, b = rn, c = rm, imm = size
const MOV_ADDR: u8 = 18; // a = rd, imm = value (ADR)
const ADD_SP_I: u8 = 19; // a = rd, imm
const SP_ADJ: u8 = 20; // imm = signed delta
const PUSH: u8 = 21; // imm = list
const POP: u8 = 22; // imm = list
const CBZ: u8 = 23; // a = rn, c = nz, imm = target
const EXT: u8 = 24; // a = rd, b = rm, c = op
const BCOND: u8 = 25; // c = cond, imm = target
const B: u8 = 26; // imm = target
const BL: u8 = 27; // imm = target
const MOVW: u8 = 28; // a = rd, imm
const MOVT: u8 = 29; // a = rd, imm
const IT: u8 = 30; // imm = firstcond/mask byte
const NOP: u8 = 31;
const DP32: u8 = 32; // c = 0 mod-imm, 1 shifted, 2 plain-imm, 3 register, 4 multiply; imm = h1<<16 | h2
const LDST_IDX: u8 = 33; // a = rt, b = rn, c = size | signed<<3 | load<<4, imm = P<<10|U<<9|W<<8|imm8
const LDST_REG: u8 = 34; // a = rt, b = rn, c = size | signed<<3 | load<<4, imm = rm | shift<<4
const PUSHW: u8 = 35; // imm = list
const POPW: u8 = 36; // imm = list

fn op(k: u8, a: u32, b: u32, c: u32, imm: u32) -> Op {
    Op { k, a: a as u8, b: b as u8, c: c as u8, w: 0, imm }
}

fn decode16(h: u32, pc: u32) -> Op {
    let lo3 = |s: u32| (h >> s) & 7;
    match h >> 11 {
        0b00011 => {
            let (rd, rn, x) = (lo3(0), lo3(3), lo3(6));
            match (h >> 9) & 3 {
                0 => op(ADDS_R, rd, rn, x, 0),
                1 => op(SUBS_R, rd, rn, x, 0),
                2 => op(ADDS_I, rd, rn, 0, x),
                _ => op(SUBS_I, rd, rn, 0, x),
            }
        }
        0b00100 => op(MOVS_I, lo3(8), 0, 0, h & 0xff),
        0b00101 => op(CMP_I, lo3(8), 0, 0, h & 0xff),
        0b00110 => op(ADDS_I, lo3(8), lo3(8), 0, h & 0xff),
        0b00111 => op(SUBS_I, lo3(8), lo3(8), 0, h & 0xff),
        0b01000 => {
            if h >> 10 == 0b010000 {
                let o = (h >> 6) & 0xf;
                if matches!(o, 2 | 3 | 4 | 7) { return op(SLOW, 0, 0, 0, 0); }
                op(DP, lo3(0), lo3(3), o, 0)
            } else {
                let rm = (h >> 3) & 0xf;
                let rdn = ((h >> 4) & 8) | (h & 7);
                match (h >> 8) & 3 {
                    0 if rdn != 15 && rm != 15 => op(ADD_HI, rdn, rm, 0, 0),
                    1 if rdn != 15 && rm != 15 => op(CMP_HI, rdn, rm, 0, 0),
                    2 if rdn != 15 && rm != 15 => op(MOV_HI, rdn, rm, 0, 0),
                    3 if h & 7 == 0 && rm != 15 => op(BX, rm, 0, (h >> 7) & 1, 0),
                    _ => op(SLOW, 0, 0, 0, 0),
                }
            }
        }
        0b01001 => op(LDR_LIT, lo3(8), 0, 0, ((pc + 4) & !3) + (h & 0xff) * 4),
        0b01010 | 0b01011 => {
            let (rt, rn, rm) = (lo3(0), lo3(3), lo3(6));
            match (h >> 9) & 7 {
                0 => op(STR_R, rt, rn, rm, 4),
                1 => op(STR_R, rt, rn, rm, 2),
                2 => op(STR_R, rt, rn, rm, 1),
                3 => op(LDR_R, rt, rn, rm, 1 | 8),
                4 => op(LDR_R, rt, rn, rm, 4),
                5 => op(LDR_R, rt, rn, rm, 2),
                6 => op(LDR_R, rt, rn, rm, 1),
                _ => op(LDR_R, rt, rn, rm, 2 | 8),
            }
        }
        0b01100 => op(ST, lo3(0), lo3(3), 4, ((h >> 6) & 31) * 4),
        0b01101 => op(LD, lo3(0), lo3(3), 4, ((h >> 6) & 31) * 4),
        0b01110 => op(ST, lo3(0), lo3(3), 1, (h >> 6) & 31),
        0b01111 => op(LD, lo3(0), lo3(3), 1, (h >> 6) & 31),
        0b10000 => op(ST, lo3(0), lo3(3), 2, ((h >> 6) & 31) * 2),
        0b10001 => op(LD, lo3(0), lo3(3), 2, ((h >> 6) & 31) * 2),
        0b10010 => op(ST, lo3(8), 13, 4, (h & 0xff) * 4),
        0b10011 => op(LD, lo3(8), 13, 4, (h & 0xff) * 4),
        0b10100 => op(MOV_ADDR, lo3(8), 0, 0, ((pc + 4) & !3) + (h & 0xff) * 4),
        0b10101 => op(ADD_SP_I, lo3(8), 0, 0, (h & 0xff) * 4),
        0b10110 | 0b10111 => {
            let o7 = (h >> 5) & 0x7f;
            match o7 {
                0b0000000..=0b0000011 => op(SP_ADJ, 0, 0, 0, (h & 0x7f) * 4),
                0b0000100..=0b0000111 => op(SP_ADJ, 0, 0, 0, ((h & 0x7f) * 4).wrapping_neg()),
                0b0001000..=0b0001111 | 0b1001000..=0b1001111 | 0b0011000..=0b0011111 | 0b1011000..=0b1011111 => {
                    let imm = (((h >> 9) & 1) << 6) | (((h >> 3) & 31) << 1);
                    op(CBZ, lo3(0), 0, (h >> 11) & 1, pc + 4 + imm)
                }
                0b0010000..=0b0010111 => op(EXT, lo3(0), lo3(3), (h >> 6) & 3, 0),
                0b0100000..=0b0101111 => op(PUSH, 0, 0, 0, (h & 0xff) | if h & 0x100 != 0 { 1 << 14 } else { 0 }),
                0b1100000..=0b1101111 => op(POP, 0, 0, 0, (h & 0xff) | if h & 0x100 != 0 { 1 << 15 } else { 0 }),
                0b1111000..=0b1111111 if h & 0xf != 0 => op(IT, 0, 0, 0, h & 0xff),
                0b1111000 if h & 0xff == 0 => op(NOP, 0, 0, 0, 0),
                _ => op(SLOW, 0, 0, 0, 0),
            }
        }
        0b11010 | 0b11011 => {
            let cond = (h >> 8) & 0xf;
            if cond >= 14 { return op(SLOW, 0, 0, 0, 0); }
            op(BCOND, 0, 0, cond, pc.wrapping_add(4).wrapping_add(sext((h & 0xff) << 1, 9)))
        }
        0b11100 => op(B, 0, 0, 0, pc.wrapping_add(4).wrapping_add(sext((h & 0x7ff) << 1, 12))),
        _ => op(SLOW, 0, 0, 0, 0),
    }
}

fn decode32(h1: u32, h2: u32, pc: u32) -> Op {
    // BL
    if h1 >> 11 == 0b11110 && h2 & 0xd000 == 0xd000 {
        let s = (h1 >> 10) & 1;
        let j1 = (h2 >> 13) & 1;
        let j2 = (h2 >> 11) & 1;
        let i1 = !(j1 ^ s) & 1;
        let i2 = !(j2 ^ s) & 1;
        let imm = (s << 24) | (i1 << 23) | (i2 << 22) | ((h1 & 0x3ff) << 12) | ((h2 & 0x7ff) << 1);
        return op(BL, 0, 0, 0, pc.wrapping_add(4).wrapping_add(sext(imm, 25)));
    }
    // LDR/STR{,B,H}.W Rt, [Rn, #imm12]
    let rn = h1 & 0xf;
    let rt = h2 >> 12;
    if rn != 15 && rt != 15 && rt != 13 {
        let imm = h2 & 0xfff;
        match h1 >> 4 {
            0xf8c => return op(ST, rt, rn, 4, imm),
            0xf8d => return op(LD, rt, rn, 4, imm),
            0xf88 => return op(ST, rt, rn, 1, imm),
            0xf89 => return op(LD, rt, rn, 1, imm),
            0xf8a => return op(ST, rt, rn, 2, imm),
            0xf8b => return op(LD, rt, rn, 2, imm),
            0xf99 => return op(LD, rt, rn, 1 | 8, imm),
            0xf9b => return op(LD, rt, rn, 2 | 8, imm),
            _ => {}
        }
    }
    // PUSH.W / POP.W
    if h1 == 0xe92d && h2 & 0xa000 == 0 && (h2 & 0x5fff).count_ones() >= 2 {
        return op(PUSHW, 0, 0, 0, h2 & 0x5fff);
    }
    if h1 == 0xe8bd && h2 & 0x2000 == 0 && h2 & 0xc000 != 0xc000 && h2.count_ones() >= 2 {
        return op(POPW, 0, 0, 0, h2);
    }
    // single loads / stores: register offset, pre/post-indexed imm8
    let ls = match h1 >> 4 {
        0xf80 => Some(1), 0xf81 => Some(1 | 16), 0xf82 => Some(2), 0xf83 => Some(2 | 16),
        0xf84 => Some(4), 0xf85 => Some(4 | 16), 0xf91 => Some(1 | 8 | 16), 0xf93 => Some(2 | 8 | 16),
        _ => None,
    };
    if let Some(sz) = ls {
        if rn != 15 && rt != 15 && rt != 13 {
            if h2 & 0x0fc0 == 0 {
                let rm = h2 & 0xf;
                if rm != 13 && rm != 15 {
                    return op(LDST_REG, rt, rn, sz, rm | (((h2 >> 4) & 3) << 4));
                }
            } else if h2 & 0x0800 != 0 {
                let (p, u, w) = ((h2 >> 10) & 1, (h2 >> 9) & 1, (h2 >> 8) & 1);
                let unpriv = p == 1 && u == 1 && w == 0;
                if !unpriv && (p == 1 || w == 1) && !(w == 1 && rt == rn) {
                    return op(LDST_IDX, rt, rn, sz, (p << 10) | (u << 9) | (w << 8) | (h2 & 0xff));
                }
            }
        }
    }
    // data processing that never touches memory or PC
    let rd = (h2 >> 8) & 0xf;
    let op1 = (h1 >> 11) & 3;
    let op2 = (h1 >> 4) & 0x7f;
    let packed = (h1 << 16) | h2;
    let cmp_form = |o: u32| (h1 >> 4) & 1 == 1 && matches!(o, 0 | 4 | 8 | 13);
    if op1 == 1 && op2 & 0b1100000 == 0b0100000 {
        let o = (h1 >> 5) & 0xf;
        if rd != 15 && rd != 13 || rd == 15 && cmp_form(o) {
            return op(DP32, 0, 0, 1, packed);
        }
    }
    if op1 == 2 && h2 & 0x8000 == 0 {
        if h1 & 0x200 == 0 {
            let o = (h1 >> 5) & 0xf;
            if rd != 15 && rd != 13 || rd == 15 && cmp_form(o) {
                return op(DP32, 0, 0, 0, packed);
            }
        } else if rd != 15 && rd != 13 {
            return op(DP32, 0, 0, 2, packed);
        }
    }
    if op1 == 3 && rd != 15 && rd != 13 {
        if op2 & 0b1110000 == 0b0100000 {
            return op(DP32, 0, 0, 3, packed);
        }
        if op2 & 0b1111000 == 0b0110000 {
            return op(DP32, 0, 0, 4, packed);
        }
    }
    // MOVW / MOVT
    if h2 & 0x8000 == 0 && (h1 & 0xfbf0 == 0xf240 || h1 & 0xfbf0 == 0xf2c0) {
        let rd = (h2 >> 8) & 0xf;
        if rd != 15 && rd != 13 {
            let imm = ((h1 & 0xf) << 12) | (((h1 >> 10) & 1) << 11) | (((h2 >> 12) & 7) << 8) | (h2 & 0xff);
            return op(if h1 & 0x80 != 0 { MOVT } else { MOVW }, rd, 0, 0, imm);
        }
    }
    op(SLOW, 0, 0, 0, 0)
}

/// Decode cache for code in flash (one entry per halfword).
pub struct DCache {
    ops: Vec<Op>,
}

impl DCache {
    pub fn new(flash_size: usize) -> Self {
        DCache { ops: vec![Op::default(); flash_size / 2] }
    }
    /// Forget everything (after the flash changed).
    pub fn clear(&mut self) {
        self.ops.iter_mut().for_each(|o| *o = Op::default());
    }
}

#[inline(always)]
fn rd_mem(m: &[u8], size: u32, signed: bool) -> u32 {
    match (size, signed) {
        (1, false) => m[0] as u32,
        (1, true) => m[0] as i8 as i32 as u32,
        (2, false) => u16::from_le_bytes([m[0], m[1]]) as u32,
        (2, true) => i16::from_le_bytes([m[0], m[1]]) as i32 as u32,
        _ => u32::from_le_bytes([m[0], m[1], m[2], m[3]]),
    }
}

impl Arm {
    /// Try to run the instruction at PC through the decode cache.
    /// Returns false when the exact decoder must run it (nothing has been changed then).
    #[inline(always)]
    pub fn step_fast<B: Bus + FastMem>(&mut self, bus: &mut B, dc: &mut DCache) -> bool {
        let it0 = self.itstate;
        if self.step_fast_inner(bus, dc) {
            true
        } else {
            self.itstate = it0;
            false
        }
    }

    #[inline(always)]
    fn step_fast_inner<B: Bus + FastMem>(&mut self, bus: &mut B, dc: &mut DCache) -> bool {
        let pc = self.r[15];
        let idx = (pc >> 1) as usize;
        if idx >= dc.ops.len() {
            return false;
        }
        let mut o = dc.ops[idx];
        if o.k == 0 {
            let h1 = match bus.fetch16(pc) { Ok(v) => v as u32, Err(_) => return false };
            o = if matches!(h1 >> 11, 0b11101 | 0b11110 | 0b11111) {
                match bus.fetch16(pc + 2) { Ok(h2) => Op { w: 1, ..decode32(h1, h2 as u32, pc) }, Err(_) => return false }
            } else {
                decode16(h1, pc)
            };
            dc.ops[idx] = o;
        }
        let (a, b, c) = (o.a as usize, o.b as usize, o.c as u32);
        let next = pc + 2 + 2 * o.w as u32;
        // inside an IT block: same order as the exact decoder (advance, then maybe skip);
        // 16-bit instructions do not set flags there
        let mut setflags = true;
        if self.itstate & 0xf != 0 {
            if matches!(o.k, SLOW | IT | BCOND | CBZ | NOP) {
                return false;
            }
            let cond = (self.itstate >> 4) as u32;
            self.it_advance();
            if !self.cond_fast(cond) {
                self.last_pc = pc;
                self.r[15] = next;
                self.instret += 1;
                return true;
            }
            setflags = false;
        }
        match o.k {
            MOVS_I => {
                self.r[a] = o.imm;
                if setflags {
                    self.n = false;
                    self.z = o.imm == 0;
                }
            }
            IT => self.itstate = o.imm as u8,
            NOP => {}
            DP32 => {
                let (h1, h2) = (o.imm >> 16, o.imm & 0xffff);
                let saved = (self.r, self.n, self.z, self.c, self.v, self.q);
                self.last_pc = pc;
                let r = match c {
                    0 => self.dp_mod_imm(h1, h2),
                    1 => { let mut d = None; self.dp_shifted(bus, pc, h1, h2, &mut d) }
                    2 => self.dp_plain_imm(pc, h1, h2),
                    3 => self.dp_register(pc, h1, h2),
                    _ => self.multiply(pc, h1, h2),
                };
                if r.is_err() {
                    (self.r, self.n, self.z, self.c, self.v, self.q) = saved;
                    return false;
                }
            }
            LDST_IDX | LDST_REG => {
                let size = c & 7;
                let load = c & 16 != 0;
                if !load && self.excl.is_some() {
                    return false;
                }
                let base = self.r[b];
                let (addr, wb) = if o.k == LDST_REG {
                    (base.wrapping_add(self.r[(o.imm & 0xf) as usize] << (o.imm >> 4)), None)
                } else {
                    let imm8 = o.imm & 0xff;
                    let off = if o.imm & 0x200 != 0 { base.wrapping_add(imm8) } else { base.wrapping_sub(imm8) };
                    (if o.imm & 0x400 != 0 { off } else { base }, if o.imm & 0x100 != 0 { Some(off) } else { None })
                };
                let v = self.r[a];
                let Some(m) = bus.fast_mem(addr, size, !load) else { return false };
                if load {
                    let x = rd_mem(m, size, c & 8 != 0);
                    if let Some(w) = wb { self.r[b] = w; }
                    self.r[a] = x;
                } else {
                    m.copy_from_slice(&v.to_le_bytes()[..size as usize]);
                    if let Some(w) = wb { self.r[b] = w; }
                }
            }
            PUSHW => {
                if self.excl.is_some() {
                    return false;
                }
                let cnt = o.imm.count_ones();
                let base = self.r[13].wrapping_sub(4 * cnt);
                let regs = self.r;
                let Some(m) = bus.fast_mem(base, 4 * cnt, true) else { return false };
                let mut off = 0;
                for i in 0..15 {
                    if o.imm >> i & 1 != 0 {
                        m[off..off + 4].copy_from_slice(&regs[i].to_le_bytes());
                        off += 4;
                    }
                }
                self.r[13] = base;
            }
            POPW => {
                let cnt = o.imm.count_ones();
                let base = self.r[13];
                let Some(m) = bus.fast_mem(base, 4 * cnt, false) else { return false };
                let mut vals = [0u32; 16];
                let mut off = 0;
                for i in 0..16 {
                    if o.imm >> i & 1 != 0 {
                        vals[i] = u32::from_le_bytes([m[off], m[off + 1], m[off + 2], m[off + 3]]);
                        off += 4;
                    }
                }
                if o.imm & 0x8000 != 0 && vals[15] >= 0xF000_0000 {
                    return false;
                }
                for i in 0..15 {
                    if o.imm >> i & 1 != 0 {
                        self.r[i] = vals[i];
                    }
                }
                self.r[13] = base.wrapping_add(4 * cnt);
                if o.imm & 0x8000 != 0 {
                    self.last_pc = pc;
                    self.r[15] = vals[15] & !1;
                    self.instret += 1;
                    return true;
                }
            }
            CMP_I => {
                let (r, cc, v) = add_with_carry(self.r[a], !o.imm, true);
                self.set_nzcv(r, cc, v);
            }
            ADDS_I | SUBS_I | ADDS_R | SUBS_R => {
                let y = if o.k == ADDS_R || o.k == SUBS_R { self.r[c as usize] } else { o.imm };
                let (r, cc, v) = if o.k == ADDS_I || o.k == ADDS_R { add_with_carry(self.r[b], y, false) } else { add_with_carry(self.r[b], !y, true) };
                self.r[a] = r;
                if setflags {
                    self.set_nzcv(r, cc, v);
                }
            }
            DP => {
                let x = self.r[a];
                let y = self.r[b];
                if !setflags && !matches!(c, 8 | 10 | 11) {
                    let r = match c {
                        0 => x & y,
                        1 => x ^ y,
                        12 => x | y,
                        14 => x & !y,
                        15 => !y,
                        13 => x.wrapping_mul(y),
                        5 => add_with_carry(x, y, self.c).0,
                        6 => add_with_carry(x, !y, self.c).0,
                        _ => add_with_carry(!y, 0, true).0, // 9 RSB
                    };
                    self.r[a] = r;
                    self.last_pc = pc;
                    self.r[15] = next;
                    self.instret += 1;
                    return true;
                }
                match c {
                    0 | 8 => { let r = x & y; if c == 0 { self.r[a] = r; } self.nz2(r); }
                    1 => { let r = x ^ y; self.r[a] = r; self.nz2(r); }
                    12 => { let r = x | y; self.r[a] = r; self.nz2(r); }
                    14 => { let r = x & !y; self.r[a] = r; self.nz2(r); }
                    15 => { let r = !y; self.r[a] = r; self.nz2(r); }
                    13 => { let r = x.wrapping_mul(y); self.r[a] = r; self.nz2(r); }
                    5 => { let (r, cc, v) = add_with_carry(x, y, self.c); self.r[a] = r; self.set_nzcv(r, cc, v); }
                    6 => { let (r, cc, v) = add_with_carry(x, !y, self.c); self.r[a] = r; self.set_nzcv(r, cc, v); }
                    9 => { let (r, cc, v) = add_with_carry(!y, 0, true); self.r[a] = r; self.set_nzcv(r, cc, v); }
                    10 => { let (r, cc, v) = add_with_carry(x, !y, true); self.set_nzcv(r, cc, v); }
                    _ => { let (r, cc, v) = add_with_carry(x, y, false); self.set_nzcv(r, cc, v); } // 11 CMN
                }
            }
            ADD_HI => self.r[a] = self.r[a].wrapping_add(self.r[b]),
            CMP_HI => {
                let (r, cc, v) = add_with_carry(self.r[a], !self.r[b], true);
                self.set_nzcv(r, cc, v);
            }
            MOV_HI => self.r[a] = self.r[b],
            BX => {
                let t = self.r[a];
                if t >= 0xF000_0000 {
                    return false;
                }
                if c != 0 {
                    self.r[14] = next | 1;
                }
                self.last_pc = pc;
                self.r[15] = t & !1;
                self.instret += 1;
                return true;
            }
            LDR_LIT => match bus.fast_mem(o.imm, 4, false) {
                Some(m) => self.r[a] = rd_mem(m, 4, false),
                None => return false,
            },
            LD => {
                let size = c & 7;
                let addr = self.r[b].wrapping_add(o.imm);
                let len = if size == 4 { 4 } else { size };
                match bus.fast_mem(addr, len, false) {
                    Some(m) => self.r[a] = rd_mem(m, size, c & 8 != 0),
                    None => return false,
                }
            }
            ST => {
                if self.excl.is_some() {
                    return false;
                }
                let addr = self.r[b].wrapping_add(o.imm);
                let v = self.r[a];
                match bus.fast_mem(addr, c, true) {
                    Some(m) => m.copy_from_slice(&v.to_le_bytes()[..c as usize]),
                    None => return false,
                }
            }
            LDR_R => {
                let size = o.imm & 7;
                let addr = self.r[b].wrapping_add(self.r[c as usize]);
                match bus.fast_mem(addr, size, false) {
                    Some(m) => self.r[a] = rd_mem(m, size, o.imm & 8 != 0),
                    None => return false,
                }
            }
            STR_R => {
                if self.excl.is_some() {
                    return false;
                }
                let addr = self.r[b].wrapping_add(self.r[c as usize]);
                let v = self.r[a];
                match bus.fast_mem(addr, o.imm, true) {
                    Some(m) => m.copy_from_slice(&v.to_le_bytes()[..o.imm as usize]),
                    None => return false,
                }
            }
            MOV_ADDR => self.r[a] = o.imm,
            ADD_SP_I => self.r[a] = self.r[13].wrapping_add(o.imm),
            SP_ADJ => self.r[13] = self.r[13].wrapping_add(o.imm),
            PUSH => {
                if self.excl.is_some() {
                    return false;
                }
                let cnt = o.imm.count_ones();
                let base = self.r[13].wrapping_sub(4 * cnt);
                let regs = self.r;
                let Some(m) = bus.fast_mem(base, 4 * cnt, true) else { return false };
                let mut off = 0;
                for i in 0..15 {
                    if o.imm >> i & 1 != 0 {
                        m[off..off + 4].copy_from_slice(&regs[i].to_le_bytes());
                        off += 4;
                    }
                }
                self.r[13] = base;
            }
            POP => {
                let cnt = o.imm.count_ones();
                let base = self.r[13];
                let Some(m) = bus.fast_mem(base, 4 * cnt, false) else { return false };
                let mut vals = [0u32; 16];
                let mut off = 0;
                for i in 0..16 {
                    if o.imm >> i & 1 != 0 {
                        vals[i] = u32::from_le_bytes([m[off], m[off + 1], m[off + 2], m[off + 3]]);
                        off += 4;
                    }
                }
                if o.imm & 0x8000 != 0 && vals[15] >= 0xF000_0000 {
                    return false; // exception return: exact path
                }
                for i in 0..15 {
                    if o.imm >> i & 1 != 0 {
                        self.r[i] = vals[i];
                    }
                }
                self.r[13] = base.wrapping_add(4 * cnt);
                if o.imm & 0x8000 != 0 {
                    self.last_pc = pc;
                    self.r[15] = vals[15] & !1;
                    self.instret += 1;
                    return true;
                }
            }
            CBZ => {
                if (self.r[a] != 0) == (c != 0) {
                    self.last_pc = pc;
                    self.r[15] = o.imm;
                    self.instret += 1;
                    return true;
                }
            }
            EXT => {
                let m = self.r[b];
                self.r[a] = match c {
                    0 => m as u16 as i16 as i32 as u32,
                    1 => m as u8 as i8 as i32 as u32,
                    2 => m & 0xffff,
                    _ => m & 0xff,
                };
            }
            BCOND => {
                if self.cond_fast(c) {
                    self.last_pc = pc;
                    self.r[15] = o.imm;
                    self.instret += 1;
                    return true;
                }
            }
            B => {
                self.last_pc = pc;
                self.r[15] = o.imm;
                self.instret += 1;
                return true;
            }
            BL => {
                self.r[14] = (pc + 4) | 1;
                self.last_pc = pc;
                self.r[15] = o.imm;
                self.instret += 1;
                return true;
            }
            MOVW => self.r[a] = o.imm,
            MOVT => self.r[a] = (self.r[a] & 0xffff) | (o.imm << 16),
            _ => return false,
        }
        self.last_pc = pc;
        self.r[15] = next;
        self.instret += 1;
        true
    }

    #[inline(always)]
    fn set_nzcv(&mut self, r: u32, c: bool, v: bool) {
        self.n = r >> 31 != 0;
        self.z = r == 0;
        self.c = c;
        self.v = v;
    }
    #[inline(always)]
    fn nz2(&mut self, r: u32) {
        self.n = r >> 31 != 0;
        self.z = r == 0;
    }
    #[inline(always)]
    fn cond_fast(&self, c: u32) -> bool {
        let r = match c >> 1 {
            0 => self.z,
            1 => self.c,
            2 => self.n,
            3 => self.v,
            4 => self.c && !self.z,
            5 => self.n == self.v,
            6 => !self.z && self.n == self.v,
            _ => true,
        };
        if c & 1 != 0 { !r } else { r }
    }
}
