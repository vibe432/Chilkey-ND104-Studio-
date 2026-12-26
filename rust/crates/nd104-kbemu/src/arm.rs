//! ARMv8-M mainline (Cortex-M33) Thumb-2 interpreter for the ND104 screen MCU (UB32F341S).
//! Covers the Thumb/Thumb-2 integer ISA, the parts of the DSP extension and single-precision
//! VFP that compiled code uses, and M-profile exceptions (stacking, EXC_RETURN, MSP/PSP,
//! PRIMASK/BASEPRI, NVIC + SCB + SysTick are modelled by the board via `ArmSys`).

use crate::cpu::Bus;

#[derive(Debug, Clone)]
pub struct Stop(pub String);

pub struct Arm {
    pub r: [u32; 16],
    pub msp: u32,
    pub psp: u32,
    pub n: bool,
    pub z: bool,
    pub c: bool,
    pub v: bool,
    pub q: bool,
    pub ge: u8,
    pub ipsr: u32,
    pub itstate: u8,
    pub primask: bool,
    pub faultmask: bool,
    pub basepri: u8,
    pub control: u32,
    pub s: [u32; 32],
    pub fpscr: u32,
    pub sleeping: bool,
    pub instret: u64,
    pub(crate) excl: Option<u32>,
    /// Pending synchronous exception raised by the current instruction (SVC = 11).
    pub raise: Option<u32>,
    pub last_pc: u32,
}

impl Default for Arm {
    fn default() -> Self {
        Self::new()
    }
}

#[inline(always)]
fn bits(v: u32, hi: u32, lo: u32) -> u32 {
    (v >> lo) & (((1u64 << (hi - lo + 1)) - 1) as u32)
}
#[inline(always)]
fn bit(v: u32, b: u32) -> bool {
    (v >> b) & 1 != 0
}
pub(crate) fn sext(v: u32, nbits: u32) -> u32 {
    let s = 32 - nbits;
    (((v << s) as i32) >> s) as u32
}

pub(crate) fn add_with_carry(x: u32, y: u32, cin: bool) -> (u32, bool, bool) {
    let u = x as u64 + y as u64 + cin as u64;
    let s = x as i32 as i64 + y as i32 as i64 + cin as i64;
    let r = u as u32;
    (r, u >> 32 != 0, (r as i32 as i64) != s)
}

/// shift types: 0 LSL, 1 LSR, 2 ASR, 3 ROR, 4 RRX
fn shift_c(v: u32, t: u32, n: u32, cin: bool) -> (u32, bool) {
    if n == 0 && t != 4 {
        return (v, cin);
    }
    match t {
        0 => {
            if n >= 33 {
                (0, false)
            } else if n == 32 {
                (0, v & 1 != 0)
            } else {
                (v << n, (v >> (32 - n)) & 1 != 0)
            }
        }
        1 => {
            if n >= 33 {
                (0, false)
            } else if n == 32 {
                (0, v >> 31 != 0)
            } else {
                (v >> n, (v >> (n - 1)) & 1 != 0)
            }
        }
        2 => {
            if n >= 32 {
                let s = (v as i32 >> 31) as u32;
                (s, s & 1 != 0)
            } else {
                (((v as i32) >> n) as u32, ((v as i32 >> (n - 1)) & 1) != 0)
            }
        }
        3 => {
            let m = n % 32;
            let r = v.rotate_right(m);
            (r, r >> 31 != 0)
        }
        _ => (((cin as u32) << 31) | (v >> 1), v & 1 != 0),
    }
}

fn decode_imm_shift(t: u32, imm5: u32) -> (u32, u32) {
    match t {
        0 => (0, imm5),
        1 => (1, if imm5 == 0 { 32 } else { imm5 }),
        2 => (2, if imm5 == 0 { 32 } else { imm5 }),
        _ => {
            if imm5 == 0 {
                (4, 1)
            } else {
                (3, imm5)
            }
        }
    }
}

fn thumb_expand_imm_c(imm12: u32, cin: bool) -> (u32, bool) {
    if bits(imm12, 11, 10) == 0 {
        let b = imm12 & 0xff;
        let v = match bits(imm12, 9, 8) {
            0 => b,
            1 => (b << 16) | b,
            2 => (b << 24) | (b << 8),
            _ => (b << 24) | (b << 16) | (b << 8) | b,
        };
        (v, cin)
    } else {
        let un = 0x80 | (imm12 & 0x7f);
        let r = un.rotate_right(bits(imm12, 11, 7));
        (r, r >> 31 != 0)
    }
}

fn sat_s(v: i64, n: u32) -> (u32, bool) {
    let max = (1i64 << (n - 1)) - 1;
    let min = -(1i64 << (n - 1));
    if v > max {
        (max as u32, true)
    } else if v < min {
        (min as u32, true)
    } else {
        (v as u32, false)
    }
}
fn sat_u(v: i64, n: u32) -> (u32, bool) {
    let max = if n == 32 { u32::MAX as i64 } else { (1i64 << n) - 1 };
    if v > max {
        (max as u32, true)
    } else if v < 0 {
        (0, true)
    } else {
        (v as u32, false)
    }
}

type R<T> = Result<T, Stop>;

impl Arm {
    pub fn new() -> Self {
        Arm {
            r: [0; 16],
            msp: 0,
            psp: 0,
            n: false,
            z: false,
            c: false,
            v: false,
            q: false,
            ge: 0,
            ipsr: 0,
            itstate: 0,
            primask: false,
            faultmask: false,
            basepri: 0,
            control: 0,
            s: [0; 32],
            fpscr: 0,
            sleeping: false,
            instret: 0,
            excl: None,
            raise: None,
            last_pc: 0,
        }
    }

    pub fn reset<B: Bus>(&mut self, bus: &mut B, vtor: u32) {
        let sp = bus.read(vtor, 4).unwrap_or(0);
        let pc = bus.read(vtor + 4, 4).unwrap_or(0);
        self.msp = sp;
        self.r[13] = sp;
        self.r[15] = pc & !1;
        self.ipsr = 0;
        self.control = 0;
    }

    pub fn xpsr(&self) -> u32 {
        ((self.n as u32) << 31)
            | ((self.z as u32) << 30)
            | ((self.c as u32) << 29)
            | ((self.v as u32) << 28)
            | ((self.q as u32) << 27)
            | (((self.itstate as u32) & 3) << 25)
            | (1 << 24)
            | ((self.ge as u32) << 16)
            | ((((self.itstate as u32) >> 2) & 0x3f) << 10)
            | self.ipsr
    }
    fn set_xpsr(&mut self, x: u32) {
        self.n = bit(x, 31);
        self.z = bit(x, 30);
        self.c = bit(x, 29);
        self.v = bit(x, 28);
        self.q = bit(x, 27);
        self.ge = bits(x, 19, 16) as u8;
        self.itstate = ((bits(x, 15, 10) << 2) | bits(x, 26, 25)) as u8;
        self.ipsr = x & 0x1ff;
    }

    fn thread_uses_psp(&self) -> bool {
        self.ipsr == 0 && self.control & 2 != 0
    }
    /// Save r13 into its bank.
    fn bank_out(&mut self) {
        if self.thread_uses_psp() {
            self.psp = self.r[13];
        } else {
            self.msp = self.r[13];
        }
    }
    fn bank_in(&mut self) {
        self.r[13] = if self.thread_uses_psp() { self.psp } else { self.msp };
    }

    /// Exception entry (stacking). `ret` = return address.
    pub fn exception_entry<B: Bus>(&mut self, bus: &mut B, num: u32, vtor: u32) -> R<()> {
        let ret = self.r[15];
        self.bank_out();
        let use_psp = self.thread_uses_psp();
        let mut sp = if use_psp { self.psp } else { self.msp };
        let align = sp & 4 != 0;
        sp = (sp - 32) & !7;
        let x = self.xpsr() | if align { 1 << 9 } else { 0 };
        let frame = [self.r[0], self.r[1], self.r[2], self.r[3], self.r[12], self.r[14], ret, x];
        for (i, w) in frame.iter().enumerate() {
            bus.write(sp + 4 * i as u32, 4, *w).map_err(|_| Stop(format!("stacking fault at {sp:#x}")))?;
        }
        if use_psp {
            self.psp = sp;
        } else {
            self.msp = sp;
        }
        let thread = self.ipsr == 0;
        // EXC_RETURN (secure, no FP frame, DCRS=1)
        self.r[14] = 0xFFFF_FFE1 | 0x10 | ((thread as u32) << 3) | ((use_psp as u32) << 2) | 0x40 | 0x20 | 1;
        self.ipsr = num;
        self.itstate = 0;
        self.bank_in();
        let h = bus.read(vtor + 4 * num, 4).map_err(|_| Stop(format!("vector {num} unreadable")))?;
        self.r[15] = h & !1;
        self.sleeping = false;
        Ok(())
    }

    /// Exception return. Returns the number of the exception that finished.
    fn exception_return<B: Bus>(&mut self, bus: &mut B, exc_ret: u32) -> R<u32> {
        let done = self.ipsr;
        self.bank_out();
        let to_thread = bit(exc_ret, 3);
        let psp = bit(exc_ret, 2);
        let mut sp = if psp { self.psp } else { self.msp };
        let mut f = [0u32; 8];
        for (i, w) in f.iter_mut().enumerate() {
            *w = bus.read(sp + 4 * i as u32, 4).map_err(|_| Stop(format!("unstacking fault at {sp:#x}")))?;
        }
        sp += 32;
        if bit(f[7], 9) {
            sp += 4;
        }
        if !bit(exc_ret, 4) {
            sp += 72; // FP frame (not produced by us, but keep the layout)
        }
        if psp {
            self.psp = sp;
        } else {
            self.msp = sp;
        }
        self.r[0] = f[0];
        self.r[1] = f[1];
        self.r[2] = f[2];
        self.r[3] = f[3];
        self.r[12] = f[4];
        self.r[14] = f[5];
        self.r[15] = f[6] & !1;
        self.set_xpsr(f[7]);
        if to_thread {
            self.ipsr = 0;
            if psp {
                self.control |= 2;
            } else {
                self.control &= !2;
            }
        }
        self.bank_in();
        Ok(done)
    }

    fn cond(&self, c: u32) -> bool {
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
        if c & 1 != 0 && c != 15 {
            !r
        } else {
            r
        }
    }

    pub fn in_it_block(&self) -> bool {
        self.itstate & 0xf != 0
    }
    fn in_it(&self) -> bool {
        self.itstate & 0xf != 0
    }
    pub(crate) fn it_advance(&mut self) {
        if self.itstate & 7 == 0 {
            self.itstate = 0;
        } else {
            self.itstate = (self.itstate & 0xe0) | ((self.itstate << 1) & 0x1f);
        }
    }

    fn nz(&mut self, v: u32) {
        self.n = v >> 31 != 0;
        self.z = v == 0;
    }

    /// Write a register; writes to PC branch (`interwork` = BX semantics with EXC_RETURN).
    fn wreg<B: Bus>(&mut self, bus: &mut B, d: u32, v: u32, done: &mut Option<u32>) -> R<()> {
        if d == 15 {
            self.branch_x(bus, v, done)?;
        } else {
            self.r[d as usize] = v;
        }
        Ok(())
    }

    fn branch_x<B: Bus>(&mut self, bus: &mut B, target: u32, done: &mut Option<u32>) -> R<()> {
        if self.ipsr != 0 && target >= 0xF000_0000 {
            *done = Some(self.exception_return(bus, target)?);
            return Ok(());
        }
        self.r[15] = target & !1;
        Ok(())
    }

    fn rd(&self, n: u32, pc: u32) -> u32 {
        if n == 15 {
            pc.wrapping_add(4)
        } else {
            self.r[n as usize]
        }
    }

    fn ld<B: Bus>(&self, bus: &mut B, a: u32, sz: u8) -> R<u32> {
        bus.read(a, sz).map_err(|_| Stop(format!("load fault at {a:#x} (pc {:#x})", self.last_pc)))
    }
    fn st<B: Bus>(&mut self, bus: &mut B, a: u32, sz: u8, v: u32) -> R<()> {
        if self.excl.is_some_and(|e| e & !3 == a & !3) {
            self.excl = None;
        }
        bus.write(a, sz, v).map_err(|_| Stop(format!("store fault at {a:#x} (pc {:#x})", self.last_pc)))
    }

    /// Execute one instruction. Returns Some(exception number) when an exception return happened.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> R<Option<u32>> {
        let pc = self.r[15];
        self.last_pc = pc;
        let hw1 = bus.fetch16(pc).map_err(|_| Stop(format!("fetch fault at {pc:#x}")))? as u32;
        let wide = matches!(hw1 >> 11, 0b11101 | 0b11110 | 0b11111);
        let hw2 = if wide { bus.fetch16(pc + 2).map_err(|_| Stop(format!("fetch fault at {pc:#x}")))? as u32 } else { 0 };
        let len = if wide { 4 } else { 2 };
        let mut done = None;
        // IT condition
        let in_it = self.in_it();
        let is_it_insn = !wide && hw1 & 0xff00 == 0xbf00 && hw1 & 0xf != 0;
        if in_it && !is_it_insn {
            let c = (self.itstate >> 4) as u32;
            self.it_advance();
            if !self.cond(c) {
                self.r[15] = pc + len;
                self.instret += 1;
                return Ok(None);
            }
        }
        self.r[15] = pc + len;
        if wide {
            self.exec32(bus, pc, hw1, hw2, in_it, &mut done)?;
        } else {
            self.exec16(bus, pc, hw1, in_it, &mut done)?;
        }
        self.instret += 1;
        Ok(done)
    }

    fn undef(&self, pc: u32, hw1: u32, hw2: Option<u32>) -> Stop {
        match hw2 {
            Some(h) => Stop(format!("unimplemented instruction {hw1:04x} {h:04x} at {pc:#x}")),
            None => Stop(format!("unimplemented instruction {hw1:04x} at {pc:#x}")),
        }
    }

    fn exec16<B: Bus>(&mut self, bus: &mut B, pc: u32, h: u32, in_it: bool, done: &mut Option<u32>) -> R<()> {
        let setflags = !in_it;
        match h >> 10 {
            0b000000..=0b001111 => {
                let op = bits(h, 13, 11);
                let rd = bits(h, 2, 0);
                let rm_n = bits(h, 5, 3);
                match op {
                    0..=2 => {
                        let imm5 = bits(h, 10, 6);
                        let (t, n) = decode_imm_shift(op, imm5);
                        let (r, c) = shift_c(self.r[rm_n as usize], t, n, self.c);
                        self.r[rd as usize] = r;
                        if setflags {
                            self.nz(r);
                            self.c = c;
                        }
                    }
                    3 => {
                        let a = self.r[rm_n as usize];
                        let b = if bit(h, 10) { bits(h, 8, 6) } else { self.r[bits(h, 8, 6) as usize] };
                        let (r, c, v) = if bit(h, 9) { add_with_carry(a, !b, true) } else { add_with_carry(a, b, false) };
                        self.r[rd as usize] = r;
                        if setflags {
                            self.nz(r);
                            self.c = c;
                            self.v = v;
                        }
                    }
                    _ => {
                        let rdn = bits(h, 10, 8) as usize;
                        let imm = h & 0xff;
                        match op {
                            4 => {
                                self.r[rdn] = imm;
                                if setflags {
                                    self.nz(imm);
                                }
                            }
                            5 => {
                                let (r, c, v) = add_with_carry(self.r[rdn], !imm, true);
                                self.nz(r);
                                self.c = c;
                                self.v = v;
                            }
                            6 | 7 => {
                                let (r, c, v) = if op == 6 { add_with_carry(self.r[rdn], imm, false) } else { add_with_carry(self.r[rdn], !imm, true) };
                                self.r[rdn] = r;
                                if setflags {
                                    self.nz(r);
                                    self.c = c;
                                    self.v = v;
                                }
                            }
                            _ => unreachable!(),
                        }
                    }
                }
            }
            0b010000 => {
                let rdn = bits(h, 2, 0) as usize;
                let rm = bits(h, 5, 3) as usize;
                let a = self.r[rdn];
                let b = self.r[rm];
                let op = bits(h, 9, 6);
                let (mut c, mut v) = (self.c, self.v);
                let r = match op {
                    0 => a & b,
                    1 => a ^ b,
                    2 | 3 | 4 | 7 => {
                        let t = match op { 2 => 0, 3 => 1, 4 => 2, _ => 3 };
                        let (r, cc) = shift_c(a, t, b & 0xff, self.c);
                        c = cc;
                        r
                    }
                    5 => {
                        let (r, cc, vv) = add_with_carry(a, b, self.c);
                        c = cc;
                        v = vv;
                        r
                    }
                    6 => {
                        let (r, cc, vv) = add_with_carry(a, !b, self.c);
                        c = cc;
                        v = vv;
                        r
                    }
                    8 => a & b,
                    9 => {
                        let (r, cc, vv) = add_with_carry(!b, 0, true);
                        c = cc;
                        v = vv;
                        r
                    }
                    10 => {
                        let (r, cc, vv) = add_with_carry(a, !b, true);
                        c = cc;
                        v = vv;
                        r
                    }
                    11 => {
                        let (r, cc, vv) = add_with_carry(a, b, false);
                        c = cc;
                        v = vv;
                        r
                    }
                    12 => a | b,
                    13 => a.wrapping_mul(b),
                    14 => a & !b,
                    _ => !b,
                };
                let write = !matches!(op, 8 | 10 | 11);
                let flags = setflags || !write;
                if write {
                    self.r[if op == 9 { rdn } else { rdn }] = r;
                }
                if flags {
                    self.nz(r);
                    if op != 13 {
                        self.c = c;
                        self.v = v;
                    }
                }
            }
            0b010001 => {
                let op = bits(h, 9, 8);
                let rm = bits(h, 6, 3);
                let rdn = (bits(h, 7, 7) << 3) | bits(h, 2, 0);
                match op {
                    0 => {
                        let r = self.rd(rdn, pc).wrapping_add(self.rd(rm, pc));
                        if rdn == 15 {
                            self.branch_x(bus, r & !1, done)?;
                        } else {
                            self.r[rdn as usize] = r;
                        }
                    }
                    1 => {
                        let (r, c, v) = add_with_carry(self.rd(rdn, pc), !self.rd(rm, pc), true);
                        self.nz(r);
                        self.c = c;
                        self.v = v;
                    }
                    2 => {
                        let v = self.rd(rm, pc);
                        if rdn == 15 {
                            self.branch_x(bus, v & !1, done)?;
                        } else {
                            self.r[rdn as usize] = v;
                        }
                    }
                    _ => {
                        let t = self.rd(rm, pc);
                        if bit(h, 7) {
                            self.r[14] = (pc + 2) | 1;
                        }
                        self.branch_x(bus, t, done)?;
                    }
                }
            }
            0b010010 | 0b010011 => {
                let rt = bits(h, 10, 8) as usize;
                let a = ((pc + 4) & !3) + (h & 0xff) * 4;
                self.r[rt] = self.ld(bus, a, 4)?;
            }
            0b010100..=0b010111 => {
                let rt = bits(h, 2, 0) as usize;
                let a = self.r[bits(h, 5, 3) as usize].wrapping_add(self.r[bits(h, 8, 6) as usize]);
                match bits(h, 11, 9) {
                    0 => self.st(bus, a, 4, self.r[rt])?,
                    1 => self.st(bus, a, 2, self.r[rt])?,
                    2 => self.st(bus, a, 1, self.r[rt])?,
                    3 => self.r[rt] = sext(self.ld(bus, a, 1)?, 8),
                    4 => self.r[rt] = self.ld(bus, a, 4)?,
                    5 => self.r[rt] = self.ld(bus, a, 2)?,
                    6 => self.r[rt] = self.ld(bus, a, 1)?,
                    _ => self.r[rt] = sext(self.ld(bus, a, 2)?, 16),
                }
            }
            0b011000..=0b100011 => {
                let rt = bits(h, 2, 0) as usize;
                let rn = bits(h, 5, 3) as usize;
                let imm5 = bits(h, 10, 6);
                let (sz, l) = match h >> 11 {
                    0b01100 => (4, false),
                    0b01101 => (4, true),
                    0b01110 => (1, false),
                    0b01111 => (1, true),
                    0b10000 => (2, false),
                    _ => (2, true),
                };
                let a = self.r[rn].wrapping_add(imm5 * sz as u32);
                if l {
                    self.r[rt] = self.ld(bus, a, sz)?;
                } else {
                    self.st(bus, a, sz, self.r[rt])?;
                }
            }
            0b100100..=0b100111 => {
                let rt = bits(h, 10, 8) as usize;
                let a = self.r[13].wrapping_add((h & 0xff) * 4);
                if bit(h, 11) {
                    self.r[rt] = self.ld(bus, a, 4)?;
                } else {
                    self.st(bus, a, 4, self.r[rt])?;
                }
            }
            0b101000..=0b101011 => {
                let rd = bits(h, 10, 8) as usize;
                let imm = (h & 0xff) * 4;
                self.r[rd] = if bit(h, 11) { self.r[13].wrapping_add(imm) } else { ((pc + 4) & !3).wrapping_add(imm) };
            }
            0b101100..=0b101111 => self.misc16(bus, pc, h, done)?,
            0b110000..=0b110011 => {
                let rn = bits(h, 10, 8) as usize;
                let list = h & 0xff;
                let mut a = self.r[rn];
                if bit(h, 11) {
                    for i in 0..8 {
                        if list >> i & 1 != 0 {
                            self.r[i] = self.ld(bus, a, 4)?;
                            a += 4;
                        }
                    }
                    if list >> rn & 1 == 0 {
                        self.r[rn] = a;
                    }
                } else {
                    for i in 0..8 {
                        if list >> i & 1 != 0 {
                            self.st(bus, a, 4, self.r[i])?;
                            a += 4;
                        }
                    }
                    self.r[rn] = a;
                }
            }
            0b110100..=0b110111 => {
                let c = bits(h, 11, 8);
                if c == 15 {
                    self.raise = Some(11); // SVC
                } else if c == 14 {
                    return Err(self.undef(pc, h, None));
                } else if self.cond(c) {
                    self.r[15] = pc.wrapping_add(4).wrapping_add(sext((h & 0xff) << 1, 9));
                }
            }
            0b111000 | 0b111001 => {
                self.r[15] = pc.wrapping_add(4).wrapping_add(sext((h & 0x7ff) << 1, 12));
            }
            _ => return Err(self.undef(pc, h, None)),
        }
        Ok(())
    }

    fn misc16<B: Bus>(&mut self, bus: &mut B, pc: u32, h: u32, done: &mut Option<u32>) -> R<()> {
        match bits(h, 11, 5) {
            0b0000000..=0b0000011 => self.r[13] = self.r[13].wrapping_add((h & 0x7f) * 4),
            0b0000100..=0b0000111 => self.r[13] = self.r[13].wrapping_sub((h & 0x7f) * 4),
            0b0010000..=0b0010111 => {
                let rd = bits(h, 2, 0) as usize;
                let m = self.r[bits(h, 5, 3) as usize];
                self.r[rd] = match bits(h, 7, 6) {
                    0 => sext(m & 0xffff, 16),
                    1 => sext(m & 0xff, 8),
                    2 => m & 0xffff,
                    _ => m & 0xff,
                };
            }
            0b0001000..=0b0001111 | 0b1001000..=0b1001111 | 0b0011000..=0b0011111 | 0b1011000..=0b1011111 => {
                // CBZ / CBNZ
                let rn = bits(h, 2, 0) as usize;
                let imm = (bits(h, 9, 9) << 6) | (bits(h, 7, 3) << 1);
                let nz = bit(h, 11);
                if (self.r[rn] != 0) == nz {
                    self.r[15] = pc + 4 + imm;
                }
            }
            0b0100000..=0b0101111 => {
                // PUSH
                let list = (h & 0xff) | if bit(h, 8) { 1 << 14 } else { 0 };
                let cnt = list.count_ones();
                let mut a = self.r[13] - 4 * cnt;
                self.r[13] = a;
                for i in 0..15 {
                    if list >> i & 1 != 0 {
                        self.st(bus, a, 4, self.r[i])?;
                        a += 4;
                    }
                }
            }
            0b0110011 => {
                // CPS
                let im = bit(h, 4);
                if bit(h, 1) {
                    self.primask = im;
                }
                if bit(h, 0) {
                    self.faultmask = im;
                }
            }
            0b1010000..=0b1010111 => {
                let rd = bits(h, 2, 0) as usize;
                let m = self.r[bits(h, 5, 3) as usize];
                self.r[rd] = match bits(h, 7, 6) {
                    0 => m.swap_bytes(),
                    1 => ((m & 0x00ff00ff) << 8) | ((m >> 8) & 0x00ff00ff),
                    3 => sext(((m & 0xff) << 8) | ((m >> 8) & 0xff), 16),
                    _ => return Err(self.undef(pc, h, None)),
                };
            }
            0b1100000..=0b1101111 => {
                // POP
                let list = (h & 0xff) | if bit(h, 8) { 1 << 15 } else { 0 };
                let mut a = self.r[13];
                let mut newpc = None;
                for i in 0..16 {
                    if list >> i & 1 != 0 {
                        let v = self.ld(bus, a, 4)?;
                        a += 4;
                        if i == 15 {
                            newpc = Some(v);
                        } else {
                            self.r[i] = v;
                        }
                    }
                }
                self.r[13] = a;
                if let Some(v) = newpc {
                    self.branch_x(bus, v, done)?;
                }
            }
            0b1110000..=0b1110111 => return Err(Stop(format!("BKPT at {pc:#x}"))),
            0b1111000..=0b1111111 => {
                if h & 0xf != 0 {
                    self.itstate = (h & 0xff) as u8;
                } else {
                    match bits(h, 7, 4) {
                        2 | 3 => self.sleeping = true, // WFE / WFI
                        _ => {}                         // NOP, YIELD, SEV
                    }
                }
            }
            _ => return Err(self.undef(pc, h, None)),
        }
        Ok(())
    }

    fn exec32<B: Bus>(&mut self, bus: &mut B, pc: u32, h1: u32, h2: u32, in_it: bool, done: &mut Option<u32>) -> R<()> {
        let _ = in_it;
        let op1 = bits(h1, 12, 11);
        let op2 = bits(h1, 10, 4);
        match op1 {
            1 => {
                if op2 & 0b1100100 == 0 {
                    self.ldm_stm(bus, h1, h2, done)
                } else if op2 & 0b1100100 == 0b0000100 {
                    self.ld_st_dual_excl(bus, pc, h1, h2, done)
                } else if op2 & 0b1100000 == 0b0100000 {
                    self.dp_shifted(bus, pc, h1, h2, done)
                } else {
                    self.coproc(bus, pc, h1, h2)
                }
            }
            2 => {
                if bit(h2, 15) {
                    self.branch_misc(bus, pc, h1, h2, done)
                } else if bit(h1, 9) {
                    self.dp_plain_imm(pc, h1, h2)
                } else {
                    self.dp_mod_imm(h1, h2)
                }
            }
            _ => {
                if op2 & 0b1110001 == 0 {
                    self.store_single(bus, pc, h1, h2)
                } else if op2 & 0b1100111 == 0b0000001 || op2 & 0b1100111 == 0b0000011 || op2 & 0b1100111 == 0b0000101 {
                    self.load_single(bus, pc, h1, h2, done)
                } else if op2 & 0b1110000 == 0b0100000 {
                    self.dp_register(pc, h1, h2)
                } else if op2 & 0b1111000 == 0b0110000 {
                    self.multiply(pc, h1, h2)
                } else if op2 & 0b1111000 == 0b0111000 {
                    self.long_multiply(pc, h1, h2)
                } else if op2 & 0b1000000 != 0 {
                    self.coproc(bus, pc, h1, h2)
                } else {
                    Err(self.undef(pc, h1, Some(h2)))
                }
            }
        }
    }

    fn ldm_stm<B: Bus>(&mut self, bus: &mut B, h1: u32, h2: u32, done: &mut Option<u32>) -> R<()> {
        let rn = bits(h1, 3, 0) as usize;
        let w = bit(h1, 5);
        let l = bit(h1, 4);
        let list = h2 & 0xdfff;
        let cnt = list.count_ones();
        let db = bits(h1, 8, 7) == 2;
        let base = self.r[rn];
        let mut a = if db { base - 4 * cnt } else { base };
        let wb = if db { base - 4 * cnt } else { base + 4 * cnt };
        let mut newpc = None;
        for i in 0..16 {
            if list >> i & 1 != 0 {
                if l {
                    let v = self.ld(bus, a, 4)?;
                    if i == 15 {
                        newpc = Some(v);
                    } else {
                        self.r[i] = v;
                    }
                } else {
                    let v = self.r[i];
                    self.st(bus, a, 4, v)?;
                }
                a += 4;
            }
        }
        if w && !(l && list >> rn & 1 != 0) {
            self.r[rn] = wb;
        }
        if let Some(v) = newpc {
            self.branch_x(bus, v, done)?;
        }
        Ok(())
    }

    fn ld_st_dual_excl<B: Bus>(&mut self, bus: &mut B, pc: u32, h1: u32, h2: u32, done: &mut Option<u32>) -> R<()> {
        let rn = bits(h1, 3, 0);
        let rt = bits(h2, 15, 12) as usize;
        let p = bit(h1, 8);
        let u = bit(h1, 7);
        let w = bit(h1, 5);
        let l = bit(h1, 4);
        if !p && !w {
            match (bits(h1, 8, 7), l) {
                (0, false) => {
                    // STREX
                    let rd = bits(h2, 11, 8) as usize;
                    let a = self.r[rn as usize] + (h2 & 0xff) * 4;
                    if self.excl == Some(a) {
                        self.st(bus, a, 4, self.r[rt])?;
                        self.r[rd] = 0;
                    } else {
                        self.r[rd] = 1;
                    }
                    self.excl = None;
                    return Ok(());
                }
                (0, true) => {
                    let a = self.r[rn as usize] + (h2 & 0xff) * 4;
                    self.r[rt] = self.ld(bus, a, 4)?;
                    self.excl = Some(a);
                    return Ok(());
                }
                (1, _) => {
                    let op3 = bits(h2, 7, 4);
                    let a = self.rd(rn, pc);
                    if l {
                        match op3 {
                            0 | 1 => {
                                // TBB / TBH
                                let m = self.r[bits(h2, 3, 0) as usize];
                                let off = if op3 == 0 { self.ld(bus, a.wrapping_add(m), 1)? } else { self.ld(bus, a.wrapping_add(m << 1), 2)? };
                                self.r[15] = pc + 4 + off * 2;
                            }
                            4 | 5 => {
                                let sz = if op3 == 4 { 1 } else { 2 };
                                self.r[rt] = self.ld(bus, a, sz)?;
                                self.excl = Some(a);
                            }
                            8 | 9 | 10 | 12 | 13 | 14 => {
                                // LDAB/LDAH/LDA, LDAEXB/H/EX
                                let sz = [1u8, 2, 4, 4][(op3 & 3) as usize];
                                self.r[rt] = self.ld(bus, a, sz)?;
                                if op3 >= 12 {
                                    self.excl = Some(a);
                                }
                            }
                            _ => return Err(self.undef(pc, h1, Some(h2))),
                        }
                    } else {
                        match op3 {
                            4 | 5 => {
                                let rd = bits(h2, 3, 0) as usize;
                                let sz = if op3 == 4 { 1 } else { 2 };
                                if self.excl == Some(a) {
                                    self.st(bus, a, sz, self.r[rt])?;
                                    self.r[rd] = 0;
                                } else {
                                    self.r[rd] = 1;
                                }
                                self.excl = None;
                            }
                            8 | 9 | 10 => {
                                let sz = [1u8, 2, 4][(op3 & 3) as usize];
                                self.st(bus, a, sz, self.r[rt])?;
                            }
                            12 | 13 | 14 => {
                                let rd = bits(h2, 3, 0) as usize;
                                let sz = [1u8, 2, 4][(op3 & 3) as usize];
                                if self.excl == Some(a) {
                                    self.st(bus, a, sz, self.r[rt])?;
                                    self.r[rd] = 0;
                                } else {
                                    self.r[rd] = 1;
                                }
                                self.excl = None;
                            }
                            _ => return Err(self.undef(pc, h1, Some(h2))),
                        }
                    }
                    return Ok(());
                }
                _ => return Err(self.undef(pc, h1, Some(h2))),
            }
        }
        // LDRD / STRD (immediate / literal)
        let rt2 = bits(h2, 11, 8) as usize;
        let imm = (h2 & 0xff) * 4;
        let base = if rn == 15 { (pc + 4) & !3 } else { self.r[rn as usize] };
        let off = if u { base.wrapping_add(imm) } else { base.wrapping_sub(imm) };
        let a = if p { off } else { base };
        if l {
            let v1 = self.ld(bus, a, 4)?;
            let v2 = self.ld(bus, a + 4, 4)?;
            self.r[rt] = v1;
            self.r[rt2] = v2;
        } else {
            self.st(bus, a, 4, self.r[rt])?;
            self.st(bus, a + 4, 4, self.r[rt2])?;
        }
        if w {
            self.r[rn as usize] = off;
        }
        let _ = done;
        Ok(())
    }

    fn dp_op(&mut self, op: u32, s: bool, rn: u32, rd: u32, a: u32, b: u32, carry: bool, pc: u32, h1: u32, h2: u32) -> R<()> {
        let (mut c, mut v) = (carry, self.v);
        let (res, write) = match op {
            0 => (a & b, rd != 15),
            1 => (a & !b, true),
            2 => (if rn == 15 { b } else { a | b }, true),
            3 => (if rn == 15 { !b } else { a | !b }, true),
            4 => (a ^ b, rd != 15),
            6 => {
                // PKHBT / PKHTB (b already shifted)
                let tb = bit(h2, 5);
                (if tb { (a & 0xffff0000) | (b & 0xffff) } else { (a & 0xffff) | (b & 0xffff0000) }, true)
            }
            8 => {
                let (r, cc, vv) = add_with_carry(a, b, false);
                c = cc;
                v = vv;
                (r, rd != 15)
            }
            10 => {
                let (r, cc, vv) = add_with_carry(a, b, self.c);
                c = cc;
                v = vv;
                (r, true)
            }
            11 => {
                let (r, cc, vv) = add_with_carry(a, !b, self.c);
                c = cc;
                v = vv;
                (r, true)
            }
            13 => {
                let (r, cc, vv) = add_with_carry(a, !b, true);
                c = cc;
                v = vv;
                (r, rd != 15)
            }
            14 => {
                let (r, cc, vv) = add_with_carry(!a, b, true);
                c = cc;
                v = vv;
                (r, true)
            }
            _ => return Err(self.undef(pc, h1, Some(h2))),
        };
        if write {
            self.r[rd as usize] = res;
        }
        if s {
            self.nz(res);
            self.c = c;
            self.v = v;
        }
        Ok(())
    }

    pub(crate) fn dp_shifted<B: Bus>(&mut self, _bus: &mut B, pc: u32, h1: u32, h2: u32, _done: &mut Option<u32>) -> R<()> {
        let op = bits(h1, 8, 5);
        let s = bit(h1, 4);
        let rn = bits(h1, 3, 0);
        let rd = bits(h2, 11, 8);
        let rm = bits(h2, 3, 0);
        let imm5 = (bits(h2, 14, 12) << 2) | bits(h2, 7, 6);
        let (t, n) = decode_imm_shift(bits(h2, 5, 4), imm5);
        let (b, c) = shift_c(self.rd(rm, pc), t, n, self.c);
        let a = if rn == 15 { 0 } else { self.r[rn as usize] };
        self.dp_op(op, s, rn, rd, a, b, c, pc, h1, h2)
    }

    pub(crate) fn dp_mod_imm(&mut self, h1: u32, h2: u32) -> R<()> {
        let op = bits(h1, 8, 5);
        let s = bit(h1, 4);
        let rn = bits(h1, 3, 0);
        let rd = bits(h2, 11, 8);
        let imm12 = (bits(h1, 10, 10) << 11) | (bits(h2, 14, 12) << 8) | (h2 & 0xff);
        let (b, c) = thumb_expand_imm_c(imm12, self.c);
        let a = if rn == 15 { 0 } else { self.r[rn as usize] };
        let pc = self.last_pc;
        self.dp_op(op, s, rn, rd, a, b, c, pc, h1, h2)
    }

    pub(crate) fn dp_plain_imm(&mut self, pc: u32, h1: u32, h2: u32) -> R<()> {
        let op = bits(h1, 8, 4);
        let rn = bits(h1, 3, 0);
        let rd = bits(h2, 11, 8) as usize;
        let imm12 = (bits(h1, 10, 10) << 11) | (bits(h2, 14, 12) << 8) | (h2 & 0xff);
        let a = if rn == 15 { (pc + 4) & !3 } else { self.r[rn as usize] };
        match op {
            0 => self.r[rd] = a.wrapping_add(imm12),
            0b01010 => self.r[rd] = a.wrapping_sub(imm12),
            0b00100 => self.r[rd] = (bits(h1, 3, 0) << 12) | imm12,
            0b01100 => self.r[rd] = (self.r[rd] & 0xffff) | (((bits(h1, 3, 0) << 12) | imm12) << 16),
            0b10000 | 0b10010 | 0b11000 | 0b11010 => {
                let sat = (h2 & 0x1f) + if op & 0b01000 == 0 { 1 } else { 0 };
                let imm5 = (bits(h2, 14, 12) << 2) | bits(h2, 7, 6);
                let sh = bit(h1, 5);
                if op == 0b10010 || op == 0b11010 {
                    // SSAT16 / USAT16
                    let sat = h2 & 0xf;
                    let x = self.r[rn as usize];
                    let mut out = 0;
                    for k in 0..2 {
                        let v = ((x >> (16 * k)) & 0xffff) as i16 as i64;
                        let (r, q) = if op == 0b10010 { sat_s(v, sat + 1) } else { sat_u(v, sat) };
                        self.q |= q;
                        out |= (r & 0xffff) << (16 * k);
                    }
                    self.r[rd] = out;
                } else {
                    let (t, n) = decode_imm_shift(if sh { 2 } else { 0 }, imm5);
                    let (v, _) = shift_c(self.r[rn as usize], t, n, self.c);
                    let (r, q) = if op & 0b01000 == 0 { sat_s(v as i32 as i64, sat) } else { sat_u(v as i32 as i64, sat - 0) };
                    self.q |= q;
                    self.r[rd] = r;
                }
            }
            0b10100 | 0b11100 => {
                let lsb = (bits(h2, 14, 12) << 2) | bits(h2, 7, 6);
                let w = (h2 & 0x1f) + 1;
                let v = (self.r[rn as usize] >> lsb) & if w == 32 { u32::MAX } else { (1 << w) - 1 };
                self.r[rd] = if op == 0b10100 { sext(v, w) } else { v };
            }
            0b10110 => {
                let lsb = (bits(h2, 14, 12) << 2) | bits(h2, 7, 6);
                let msb = h2 & 0x1f;
                if msb >= lsb {
                    let w = msb - lsb + 1;
                    let mask = (if w == 32 { u32::MAX } else { (1u32 << w) - 1 }) << lsb;
                    let src = if rn == 15 { 0 } else { self.r[rn as usize] << lsb };
                    self.r[rd] = (self.r[rd] & !mask) | (src & mask);
                }
            }
            _ => return Err(self.undef(pc, h1, Some(h2))),
        }
        Ok(())
    }

    fn branch_misc<B: Bus>(&mut self, bus: &mut B, pc: u32, h1: u32, h2: u32, done: &mut Option<u32>) -> R<()> {
        let op1 = bits(h2, 14, 12);
        let s = bit(h1, 10) as u32;
        if op1 & 0b101 == 0b000 {
            let op = bits(h1, 9, 4);
            if op & 0b111000 != 0b111000 {
                // B<cond>.W
                let c = bits(h1, 9, 6);
                let imm = (s << 20) | (bits(h2, 11, 11) << 19) | (bits(h2, 13, 13) << 18) | (bits(h1, 5, 0) << 12) | ((h2 & 0x7ff) << 1);
                if self.cond(c) {
                    self.r[15] = pc.wrapping_add(4).wrapping_add(sext(imm, 21));
                }
                return Ok(());
            }
            match op {
                0b111000 | 0b111001 => {
                    // MSR
                    let v = self.r[bits(h1, 3, 0) as usize];
                    self.write_special(bits(h2, 7, 0), v, bits(h2, 11, 10));
                }
                0b111010 => {
                    // hints
                    if matches!(h2 & 0xff, 2 | 3) {
                        self.sleeping = true;
                    }
                }
                0b111011 => {
                    if bits(h2, 7, 4) == 2 {
                        self.excl = None; // CLREX
                    } // DSB/DMB/ISB
                }
                0b111110 | 0b111111 => {
                    let rd = bits(h2, 11, 8) as usize;
                    self.r[rd] = self.read_special(h2 & 0xff);
                }
                _ => {
                    if op == 0b111100 {
                        // BXJ - not on M
                    }
                    return Err(self.undef(pc, h1, Some(h2)));
                }
            }
            return Ok(());
        }
        let j1 = bit(h2, 13) as u32;
        let j2 = bit(h2, 11) as u32;
        let i1 = !(j1 ^ s) & 1;
        let i2 = !(j2 ^ s) & 1;
        let imm = (s << 24) | (i1 << 23) | (i2 << 22) | (bits(h1, 9, 0) << 12) | ((h2 & 0x7ff) << 1);
        let target = pc.wrapping_add(4).wrapping_add(sext(imm, 25));
        match op1 {
            0b001 | 0b011 => self.r[15] = target,
            0b101 | 0b111 => {
                self.r[14] = (pc + 4) | 1;
                self.r[15] = target;
            }
            _ => return Err(self.undef(pc, h1, Some(h2))),
        }
        let _ = (bus, done);
        Ok(())
    }

    fn read_special(&self, sysm: u32) -> u32 {
        match sysm {
            0..=7 => {
                let mut v = 0;
                if sysm & 1 != 0 {
                    v |= self.ipsr;
                }
                if sysm & 4 == 0 {
                    v |= self.xpsr() & 0xf80f_0000;
                }
                v
            }
            8 => {
                if self.thread_uses_psp() {
                    self.msp
                } else {
                    self.r[13]
                }
            }
            9 => {
                if self.thread_uses_psp() {
                    self.r[13]
                } else {
                    self.psp
                }
            }
            10 | 11 => 0, // MSPLIM / PSPLIM
            16 => self.primask as u32,
            17 | 18 => self.basepri as u32,
            19 => self.faultmask as u32,
            20 => self.control,
            _ => 0,
        }
    }

    fn write_special(&mut self, sysm: u32, v: u32, mask: u32) {
        match sysm {
            0..=3 => {
                if mask & 2 != 0 {
                    self.n = bit(v, 31);
                    self.z = bit(v, 30);
                    self.c = bit(v, 29);
                    self.v = bit(v, 28);
                    self.q = bit(v, 27);
                }
                if mask & 1 != 0 {
                    self.ge = bits(v, 19, 16) as u8;
                }
            }
            8 => {
                if self.thread_uses_psp() {
                    self.msp = v & !3
                } else {
                    self.r[13] = v & !3
                }
            }
            9 => {
                if self.thread_uses_psp() {
                    self.r[13] = v & !3
                } else {
                    self.psp = v & !3
                }
            }
            10 | 11 => {}
            16 => self.primask = v & 1 != 0,
            17 => self.basepri = v as u8,
            18 => {
                if v as u8 != 0 && (self.basepri == 0 || (v as u8) < self.basepri) {
                    self.basepri = v as u8
                }
            }
            19 => self.faultmask = v & 1 != 0,
            20 => {
                if self.ipsr == 0 {
                    self.bank_out();
                    self.control = (self.control & !3) | (v & 3) | (v & 4);
                    self.bank_in();
                } else {
                    self.control = (self.control & !1) | (v & 1) | (v & 4);
                }
            }
            _ => {}
        }
    }

    fn store_single<B: Bus>(&mut self, bus: &mut B, pc: u32, h1: u32, h2: u32) -> R<()> {
        let sz = match bits(h1, 6, 5) {
            0 => 1,
            1 => 2,
            2 => 4,
            _ => return Err(self.undef(pc, h1, Some(h2))),
        };
        let rn = bits(h1, 3, 0) as usize;
        let rt = bits(h2, 15, 12) as usize;
        let base = self.r[rn];
        if bit(h1, 7) {
            self.st(bus, base.wrapping_add(h2 & 0xfff), sz, self.r[rt])?;
        } else if bit(h2, 11) {
            let (p, u, w) = (bit(h2, 10), bit(h2, 9), bit(h2, 8));
            let imm = h2 & 0xff;
            let off = if u { base.wrapping_add(imm) } else { base.wrapping_sub(imm) };
            let a = if p { off } else { base };
            self.st(bus, a, sz, self.r[rt])?;
            if w {
                self.r[rn] = off;
            }
        } else {
            let a = base.wrapping_add(self.r[bits(h2, 3, 0) as usize] << bits(h2, 5, 4));
            self.st(bus, a, sz, self.r[rt])?;
        }
        Ok(())
    }

    fn load_single<B: Bus>(&mut self, bus: &mut B, pc: u32, h1: u32, h2: u32, done: &mut Option<u32>) -> R<()> {
        let sz = match bits(h1, 6, 5) {
            0 => 1u8,
            1 => 2,
            _ => 4,
        };
        let signed = bit(h1, 8);
        let rn = bits(h1, 3, 0);
        let rt = bits(h2, 15, 12);
        let mut wb = None;
        let a = if rn == 15 {
            let base = (pc + 4) & !3;
            let imm = h2 & 0xfff;
            if bit(h1, 7) { base.wrapping_add(imm) } else { base.wrapping_sub(imm) }
        } else {
            let base = self.r[rn as usize];
            if bit(h1, 7) {
                base.wrapping_add(h2 & 0xfff)
            } else if bit(h2, 11) {
                let (p, u, w) = (bit(h2, 10), bit(h2, 9), bit(h2, 8));
                let imm = h2 & 0xff;
                let off = if u { base.wrapping_add(imm) } else { base.wrapping_sub(imm) };
                if w {
                    wb = Some(off);
                }
                if p { off } else { base }
            } else if bits(h2, 11, 6) == 0 {
                base.wrapping_add(self.r[bits(h2, 3, 0) as usize] << bits(h2, 5, 4))
            } else {
                return Err(self.undef(pc, h1, Some(h2)));
            }
        };
        if rt == 15 && sz != 4 {
            return Ok(()); // PLD / PLI
        }
        let mut v = self.ld(bus, a, sz)?;
        if signed {
            v = sext(v, 8 * sz as u32);
        }
        if let Some(o) = wb {
            self.r[rn as usize] = o;
        }
        self.wreg(bus, rt, v, done)?;
        Ok(())
    }

    pub(crate) fn dp_register(&mut self, pc: u32, h1: u32, h2: u32) -> R<()> {
        let rn = bits(h1, 3, 0) as usize;
        let rd = bits(h2, 11, 8) as usize;
        let rm = bits(h2, 3, 0) as usize;
        let op1 = bits(h1, 7, 4);
        let op2 = bits(h2, 7, 4);
        if op1 & 0b1000 == 0 && op2 == 0 {
            let t = bits(h1, 6, 5);
            let (r, c) = shift_c(self.r[rn], t, self.r[rm] & 0xff, self.c);
            self.r[rd] = r;
            if bit(h1, 4) {
                self.nz(r);
                self.c = c;
            }
            return Ok(());
        }
        if op1 & 0b1000 == 0 && op2 & 0b1000 != 0 {
            let rot = bits(h2, 5, 4) * 8;
            let m = self.r[rm].rotate_right(rot);
            let acc = if rn == 15 { 0 } else { self.r[rn] };
            self.r[rd] = match bits(h1, 6, 4) {
                0 => acc.wrapping_add(sext(m & 0xffff, 16)),
                1 => acc.wrapping_add(m & 0xffff),
                2 => {
                    let lo = (acc as u16).wrapping_add(sext(m & 0xff, 8) as u16);
                    let hi = ((acc >> 16) as u16).wrapping_add(sext((m >> 16) & 0xff, 8) as u16);
                    lo as u32 | ((hi as u32) << 16)
                }
                3 => {
                    let lo = (acc as u16).wrapping_add((m & 0xff) as u16);
                    let hi = ((acc >> 16) as u16).wrapping_add(((m >> 16) & 0xff) as u16);
                    lo as u32 | ((hi as u32) << 16)
                }
                4 => acc.wrapping_add(sext(m & 0xff, 8)),
                5 => acc.wrapping_add(m & 0xff),
                _ => return Err(self.undef(pc, h1, Some(h2))),
            };
            return Ok(());
        }
        if op1 & 0b1000 != 0 && op2 & 0b1100 == 0 {
            return self.parallel(pc, h1, h2);
        }
        if op1 & 0b1100 == 0b1000 && op2 & 0b1100 == 0b1000 {
            let a = self.r[rn];
            let b = self.r[rm];
            self.r[rd] = match (bits(h1, 5, 4), bits(h2, 5, 4)) {
                (0, 0) => {
                    let (r, q) = sat_s(b as i32 as i64 + a as i32 as i64, 32);
                    self.q |= q;
                    r
                }
                (0, 2) => {
                    let (r, q) = sat_s(b as i32 as i64 - a as i32 as i64, 32);
                    self.q |= q;
                    r
                }
                (1, 0) => a.swap_bytes(),
                (1, 1) => ((a & 0x00ff00ff) << 8) | ((a >> 8) & 0x00ff00ff),
                (1, 2) => a.reverse_bits(),
                (1, 3) => sext(((a & 0xff) << 8) | ((a >> 8) & 0xff), 16),
                (2, 0) => {
                    let mut r = 0;
                    for k in 0..4 {
                        let src = if self.ge >> k & 1 != 0 { a } else { b };
                        r |= src & (0xff << (8 * k));
                    }
                    r
                }
                (3, 0) => a.leading_zeros(),
                _ => return Err(self.undef(pc, h1, Some(h2))),
            };
            return Ok(());
        }
        Err(self.undef(pc, h1, Some(h2)))
    }

    /// DSP parallel add/subtract (signed/unsigned, plain/saturating/halving).
    fn parallel(&mut self, pc: u32, h1: u32, h2: u32) -> R<()> {
        let rn = bits(h1, 3, 0) as usize;
        let rd = bits(h2, 11, 8) as usize;
        let rm = bits(h2, 3, 0) as usize;
        let op = bits(h1, 6, 4); // 001 ADD16? per table: op1
        let kind = bits(h2, 5, 4); // 00 signed, 01 Q, 10 SH, (unsigned with h2 bit6)
        let unsigned = bit(h2, 6);
        let a = self.r[rn];
        let b = self.r[rm];
        let lane16 = |x: u32, i: u32| -> i64 { let v = (x >> (16 * i)) & 0xffff; if unsigned { v as i64 } else { v as i16 as i64 } };
        let lane8 = |x: u32, i: u32| -> i64 { let v = (x >> (8 * i)) & 0xff; if unsigned { v as i64 } else { v as i8 as i64 } };
        let mut ge = 0u8;
        let mut out = 0u32;
        let fin = |v: i64, bitsz: u32, kind: u32, s: &mut Self| -> (u32, bool) {
            let _ = s;
            match kind {
                0 => (v as u32 & ((1u64 << bitsz) - 1) as u32, if unsigned { v >= (1i64 << bitsz) || v >= 0 && false } else { v >= 0 }),
                1 => {
                    let (r, _) = if unsigned { sat_u(v, bitsz) } else { sat_s(v, bitsz) };
                    (r & ((1u64 << bitsz) - 1) as u32, false)
                }
                _ => (((v >> 1) as u32) & ((1u64 << bitsz) - 1) as u32, false),
            }
        };
        match op {
            1 | 2 | 6 | 5 => {
                // ADD16(1), ASX(2), SAX(6)?, SUB16(5)  -- halfword lanes
                let (x0, x1) = (lane16(a, 0), lane16(a, 1));
                let (y0, y1) = (lane16(b, 0), lane16(b, 1));
                let (r0, r1) = match op {
                    1 => (x0 + y0, x1 + y1),
                    2 => (x0 - y1, x1 + y0),
                    6 => (x0 + y1, x1 - y0),
                    _ => (x0 - y0, x1 - y1),
                };
                for (i, r) in [r0, r1].into_iter().enumerate() {
                    let (v, _) = fin(r, 16, kind, self);
                    out |= v << (16 * i);
                    let g = if unsigned { if matches!(op, 1) || (op == 2 && i == 1) || (op == 6 && i == 0) { r >= 0x10000 } else { r >= 0 } } else { r >= 0 };
                    if g {
                        ge |= 3 << (2 * i);
                    }
                }
            }
            0 | 4 => {
                for i in 0..4 {
                    let r = if op == 0 { lane8(a, i) + lane8(b, i) } else { lane8(a, i) - lane8(b, i) };
                    let (v, _) = fin(r, 8, kind, self);
                    out |= v << (8 * i);
                    let g = if unsigned && op == 0 { r >= 0x100 } else { r >= 0 };
                    if g {
                        ge |= 1 << i;
                    }
                }
            }
            _ => return Err(self.undef(pc, h1, Some(h2))),
        }
        if kind == 0 {
            self.ge = ge;
        }
        self.r[rd] = out;
        Ok(())
    }

    pub(crate) fn multiply(&mut self, pc: u32, h1: u32, h2: u32) -> R<()> {
        let rn = bits(h1, 3, 0) as usize;
        let ra = bits(h2, 15, 12);
        let rd = bits(h2, 11, 8) as usize;
        let rm = bits(h2, 3, 0) as usize;
        let op1 = bits(h1, 6, 4);
        let op2 = bits(h2, 5, 4);
        let a = self.r[rn];
        let b = self.r[rm];
        let acc = if ra == 15 { 0 } else { self.r[ra as usize] };
        let half = |x: u32, top: bool| -> i64 { (if top { x >> 16 } else { x & 0xffff }) as i16 as i64 };
        self.r[rd] = match (op1, op2) {
            (0, 0) => acc.wrapping_add(a.wrapping_mul(b)),
            (0, 1) => acc.wrapping_sub(a.wrapping_mul(b)),
            (1, _) => {
                let p = half(a, bit(h2, 5)) * half(b, bit(h2, 4));
                if ra == 15 {
                    p as u32
                } else {
                    let s = p + acc as i32 as i64;
                    if s != s as i32 as i64 {
                        self.q = true;
                    }
                    s as u32
                }
            }
            (2, _) | (4, _) => {
                let bb = if bit(h2, 4) { b.rotate_right(16) } else { b };
                let p1 = half(a, false) * half(bb, false);
                let p2 = half(a, true) * half(bb, true);
                let s = if op1 == 2 { p1 + p2 } else { p1 - p2 } + acc as i32 as i64;
                if ra != 15 && s != s as i32 as i64 {
                    self.q = true;
                }
                s as u32
            }
            (3, _) => {
                let p = (a as i32 as i64 * half(b, bit(h2, 4))) >> 16;
                (p + if ra == 15 { 0 } else { acc as i32 as i64 }) as u32
            }
            (5, _) | (6, _) => {
                let p = a as i32 as i64 * b as i32 as i64;
                let acc64 = (acc as i64) << 32;
                let mut r = if op1 == 5 { acc64.wrapping_add(p) } else { acc64.wrapping_sub(p) };
                if bit(h2, 4) {
                    r = r.wrapping_add(0x8000_0000);
                }
                (r >> 32) as u32
            }
            (7, 0) => {
                let mut s = 0u32;
                for k in 0..4 {
                    s += (((a >> (8 * k)) & 0xff) as i32 - ((b >> (8 * k)) & 0xff) as i32).unsigned_abs();
                }
                acc.wrapping_add(s)
            }
            _ => return Err(self.undef(pc, h1, Some(h2))),
        };
        Ok(())
    }

    fn long_multiply(&mut self, pc: u32, h1: u32, h2: u32) -> R<()> {
        let rn = bits(h1, 3, 0) as usize;
        let lo = bits(h2, 15, 12) as usize;
        let hi = bits(h2, 11, 8) as usize;
        let rm = bits(h2, 3, 0) as usize;
        let op1 = bits(h1, 6, 4);
        let op2 = bits(h2, 7, 4);
        let a = self.r[rn];
        let b = self.r[rm];
        let acc = ((self.r[hi] as u64) << 32) | self.r[lo] as u64;
        let r: u64 = match (op1, op2) {
            (0, 0) => (a as i32 as i64).wrapping_mul(b as i32 as i64) as u64,
            (2, 0) => a as u64 * b as u64,
            (4, 0) => acc.wrapping_add((a as i32 as i64).wrapping_mul(b as i32 as i64) as u64),
            (6, 0) => acc.wrapping_add(a as u64 * b as u64),
            (6, 6) => a as u64 * b as u64 + self.r[lo] as u64 + self.r[hi] as u64,
            (1, 15) => {
                self.r[hi] = if b == 0 { 0 } else { (a as i32).wrapping_div(b as i32) as u32 };
                return Ok(());
            }
            (3, 15) => {
                self.r[hi] = a.checked_div(b).unwrap_or(0);
                return Ok(());
            }
            (4, 8..=11) => {
                let x = ((if bit(h2, 5) { a >> 16 } else { a }) & 0xffff) as i16 as i64;
                let y = ((if bit(h2, 4) { b >> 16 } else { b }) & 0xffff) as i16 as i64;
                acc.wrapping_add((x * y) as u64)
            }
            (4, 12) | (4, 13) | (5, 12) | (5, 13) => {
                let bb = if bit(h2, 4) { b.rotate_right(16) } else { b };
                let p1 = (a & 0xffff) as i16 as i64 * (bb & 0xffff) as i16 as i64;
                let p2 = (a >> 16) as i16 as i64 * (bb >> 16) as i16 as i64;
                acc.wrapping_add(if op1 == 4 { p1 + p2 } else { p1 - p2 } as u64)
            }
            _ => return Err(self.undef(pc, h1, Some(h2))),
        };
        self.r[lo] = r as u32;
        self.r[hi] = (r >> 32) as u32;
        Ok(())
    }

    // ---------------- single precision VFP ----------------
    fn sf(&self, i: u32) -> f32 {
        f32::from_bits(self.s[i as usize])
    }
    fn set_sf(&mut self, i: u32, v: f32) {
        self.s[i as usize] = v.to_bits();
    }

    fn coproc<B: Bus>(&mut self, bus: &mut B, pc: u32, h1: u32, h2: u32) -> R<()> {
        let cp = bits(h2, 11, 8);
        if cp != 10 && cp != 11 {
            return Err(self.undef(pc, h1, Some(h2)));
        }
        let dbl = cp == 11;
        let vd = bits(h2, 15, 12);
        let d = bits(h1, 6, 6);
        let sd = if dbl { vd * 2 + d * 32 } else { (vd << 1) | d };
        // load/store (VLDR/VSTR/VLDM/VSTM/VPUSH/VPOP)
        if bits(h1, 11, 9) == 0b110 {
            let rn = bits(h1, 3, 0) as usize;
            let p = bit(h1, 8);
            let u = bit(h1, 7);
            let w = bit(h1, 5);
            let l = bit(h1, 4);
            let imm8 = h2 & 0xff;
            if bits(h1, 8, 5) & 0b1101 == 0b0100 || (!p && !u && !w) {
                // 64-bit transfers between core and extension registers (VMOV two regs) - rarely used
                if bits(h1, 8, 5) == 0b0010 {
                    let rt = bits(h2, 15, 12) as usize;
                    let rt2 = bits(h1, 3, 0) as usize;
                    let m = ((bits(h2, 3, 0) << 1) | bits(h2, 5, 5)) as usize;
                    if l {
                        self.r[rt] = self.s[m];
                        self.r[rt2] = self.s[m + 1];
                    } else {
                        self.s[m] = self.r[rt];
                        self.s[m + 1] = self.r[rt2];
                    }
                    return Ok(());
                }
            }
            let base = if rn == 15 { (pc + 4) & !3 } else { self.r[rn] };
            if p && !w {
                // VLDR / VSTR
                let a = if u { base + imm8 * 4 } else { base - imm8 * 4 };
                let words = if dbl { 2 } else { 1 };
                for k in 0..words {
                    if l {
                        self.s[((sd + k) & 31) as usize] = self.ld(bus, a + 4 * k, 4)?;
                    } else {
                        let v = self.s[((sd + k) & 31) as usize];
                        self.st(bus, a + 4 * k, 4, v)?;
                    }
                }
                return Ok(());
            }
            // VLDM / VSTM
            let words = imm8;
            let mut a = if p { base - words * 4 } else { base };
            let start = a;
            for k in 0..words {
                if l {
                    self.s[((sd + k) & 31) as usize] = self.ld(bus, a, 4)?;
                } else {
                    let v = self.s[((sd + k) & 31) as usize];
                    self.st(bus, a, 4, v)?;
                }
                a += 4;
            }
            if w {
                self.r[rn] = if p { start } else { base + words * 4 };
            }
            return Ok(());
        }
        if bits(h1, 11, 8) != 0b1110 {
            return Err(self.undef(pc, h1, Some(h2)));
        }
        if bit(h2, 4) {
            // register transfers
            let rt = bits(h2, 15, 12) as usize;
            let l = bit(h1, 4);
            match bits(h1, 7, 5) {
                0 => {
                    let n = ((bits(h1, 3, 0) << 1) | bits(h2, 7, 7)) as usize;
                    if l {
                        self.r[rt] = self.s[n];
                    } else {
                        self.s[n] = self.r[rt];
                    }
                }
                7 => {
                    if l {
                        if rt == 15 {
                            self.n = bit(self.fpscr, 31);
                            self.z = bit(self.fpscr, 30);
                            self.c = bit(self.fpscr, 29);
                            self.v = bit(self.fpscr, 28);
                        } else {
                            self.r[rt] = self.fpscr;
                        }
                    } else {
                        self.fpscr = self.r[rt];
                    }
                }
                _ => return Err(self.undef(pc, h1, Some(h2))),
            }
            return Ok(());
        }
        if dbl {
            return Err(self.undef(pc, h1, Some(h2)));
        }
        let sn = (bits(h1, 3, 0) << 1) | bits(h2, 7, 7);
        let sm = (bits(h2, 3, 0) << 1) | bits(h2, 5, 5);
        let opc1 = (bits(h1, 7, 7) << 2) | bits(h1, 5, 4);
        let opc3 = bits(h2, 7, 6);
        let (a, b) = (self.sf(sn), self.sf(sm));
        match opc1 {
            0b000 => {
                let p = a * b;
                let cur = self.sf(sd);
                self.set_sf(sd, if bit(h2, 6) { cur - p } else { cur + p });
            }
            0b001 => {
                let p = a * b;
                let cur = self.sf(sd);
                self.set_sf(sd, if bit(h2, 6) { -cur + p } else { -cur - p });
            }
            0b010 => self.set_sf(sd, if bit(h2, 6) { -(a * b) } else { a * b }),
            0b011 => self.set_sf(sd, if bit(h2, 6) { a - b } else { a + b }),
            0b100 => self.set_sf(sd, a / b),
            0b110 | 0b101 => {
                let cur = self.sf(sd);
                let neg_p = bit(h2, 6);
                let p = if neg_p { -a } else { a };
                let r = if opc1 == 0b110 { p.mul_add(b, cur) } else { p.mul_add(b, -cur) };
                self.set_sf(sd, r);
            }
            0b111 => {
                let opc2 = bits(h1, 3, 0);
                if opc3 & 1 == 0 {
                    // VMOV immediate
                    let imm8 = (opc2 << 4) | bits(h2, 3, 0);
                    let sign = (imm8 >> 7) & 1;
                    let b6 = (imm8 >> 6) & 1;
                    let exp = ((b6 ^ 1) << 7) | (if b6 == 1 { 0b11111 } else { 0 } << 2) | ((imm8 >> 4) & 3);
                    let frac = (imm8 & 0xf) << 19;
                    self.s[sd as usize] = (sign << 31) | (exp << 23) | frac;
                    return Ok(());
                }
                match (opc2, opc3) {
                    (0, 1) => self.s[sd as usize] = self.s[sm as usize],
                    (0, 3) => self.set_sf(sd, b.abs()),
                    (1, 1) => self.set_sf(sd, -b),
                    (1, 3) => self.set_sf(sd, b.sqrt()),
                    (4, _) | (5, _) => {
                        let y = if opc2 == 5 { 0.0 } else { b };
                        let x = self.sf(sd);
                        let (n, z, c, v) = if x.is_nan() || y.is_nan() {
                            (false, false, true, true)
                        } else if x == y {
                            (false, true, true, false)
                        } else if x < y {
                            (true, false, false, false)
                        } else {
                            (false, false, true, false)
                        };
                        self.fpscr = (self.fpscr & 0x0fff_ffff) | ((n as u32) << 31) | ((z as u32) << 30) | ((c as u32) << 29) | ((v as u32) << 28);
                    }
                    (8, _) => {
                        let m = self.s[sm as usize];
                        self.set_sf(sd, if bit(h2, 7) { m as i32 as f32 } else { m as f32 });
                    }
                    (12, _) | (13, _) => {
                        let r = if opc2 == 13 { (b as i32) as u32 } else { b.max(0.0) as u32 };
                        self.s[sd as usize] = r;
                    }
                    _ => return Err(self.undef(pc, h1, Some(h2))),
                }
            }
            _ => return Err(self.undef(pc, h1, Some(h2))),
        }
        Ok(())
    }
}
