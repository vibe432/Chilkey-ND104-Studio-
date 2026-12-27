//! QingKe V3C hart: RV32IMAC + Zba/Zbb/Zbs + Xwchc (WCH compressed byte/half loads/stores),
//! machine mode only, WCH CSRs, hardware prologue/epilogue (HPE) register stacking.

/// Memory interface used by the CPU. `Err(())` = access fault.
pub trait Bus {
    fn read(&mut self, addr: u32, size: u8) -> Result<u32, ()>;
    fn write(&mut self, addr: u32, size: u8, val: u32) -> Result<(), ()>;
    /// Instruction fetch of a 16-bit parcel.
    fn fetch16(&mut self, addr: u32) -> Result<u16, ()> {
        self.read(addr, 2).map(|v| v as u16)
    }
}

pub const CAUSE_MISALIGNED_FETCH: u32 = 0;
pub const CAUSE_FETCH_FAULT: u32 = 1;
pub const CAUSE_ILLEGAL: u32 = 2;
pub const CAUSE_BREAKPOINT: u32 = 3;
pub const CAUSE_LOAD_FAULT: u32 = 5;
pub const CAUSE_STORE_FAULT: u32 = 7;
pub const CAUSE_ECALL_M: u32 = 11;

#[derive(Debug, Clone, Copy)]
pub struct Trap {
    pub cause: u32,
    pub tval: u32,
}

/// Registers saved by the QingKe hardware stack (HPE).
const HPE_REGS: [usize; 16] = [1, 5, 6, 7, 10, 11, 12, 13, 14, 15, 16, 17, 28, 29, 30, 31];

pub struct Cpu {
    pub x: [u32; 32],
    pub pc: u32,
    pub mstatus: u32,
    pub mtvec: u32,
    pub mepc: u32,
    pub mcause: u32,
    pub mtval: u32,
    pub mscratch: u32,
    pub intsyscr: u32, // 0x804
    pub other_csr: std::collections::HashMap<u16, u32>,
    /// HPE frames: Some(regs) when the trap entry stacked registers.
    hpe: Vec<Option<[u32; 16]>>,
    pub instret: u64,
    reservation: Option<u32>,
    pub wfi: bool,
    /// Set when an exception (not interrupt) was taken; runner may stop.
    pub last_exception: Option<(Trap, u32)>,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

#[inline(always)]
fn sext(v: u32, bits: u32) -> u32 {
    let s = 32 - bits;
    (((v << s) as i32) >> s) as u32
}
#[inline(always)]
fn bits(v: u32, hi: u32, lo: u32) -> u32 {
    (v >> lo) & ((1u32 << (hi - lo + 1)) - 1)
}
#[inline(always)]
fn bit(v: u32, b: u32) -> u32 {
    (v >> b) & 1
}

// ---- 32-bit encoders used by the compressed expander ----
fn enc_i(imm: u32, rs1: u32, f3: u32, rd: u32, op: u32) -> u32 {
    ((imm & 0xfff) << 20) | (rs1 << 15) | (f3 << 12) | (rd << 7) | op
}
fn enc_s(imm: u32, rs2: u32, rs1: u32, f3: u32, op: u32) -> u32 {
    (bits(imm, 11, 5) << 25) | (rs2 << 20) | (rs1 << 15) | (f3 << 12) | (bits(imm, 4, 0) << 7) | op
}
fn enc_b(imm: u32, rs2: u32, rs1: u32, f3: u32) -> u32 {
    (bit(imm, 12) << 31)
        | (bits(imm, 10, 5) << 25)
        | (rs2 << 20)
        | (rs1 << 15)
        | (f3 << 12)
        | (bits(imm, 4, 1) << 8)
        | (bit(imm, 11) << 7)
        | 0x63
}
fn enc_j(imm: u32, rd: u32) -> u32 {
    (bit(imm, 20) << 31) | (bits(imm, 10, 1) << 21) | (bit(imm, 11) << 20) | (bits(imm, 19, 12) << 12) | (rd << 7) | 0x6f
}
fn enc_r(f7: u32, rs2: u32, rs1: u32, f3: u32, rd: u32, op: u32) -> u32 {
    (f7 << 25) | (rs2 << 20) | (rs1 << 15) | (f3 << 12) | (rd << 7) | op
}

/// Expand a 16-bit instruction to its 32-bit equivalent. None = illegal.
pub fn expand(c: u16) -> Option<u32> {
    let c = c as u32;
    let op = c & 3;
    let f3 = bits(c, 15, 13);
    let rdp = bits(c, 4, 2) + 8; // rd'/rs2'
    let rs1p = bits(c, 9, 7) + 8;
    let rd = bits(c, 11, 7);
    let rs2 = bits(c, 6, 2);
    // Xwchc register-relative byte offset: b0=[12] b1=[5] b2=[6] b3=[10] b4=[11]
    let qk_b = || bit(c, 12) | (bit(c, 5) << 1) | (bit(c, 6) << 2) | (bit(c, 10) << 3) | (bit(c, 11) << 4);
    // Xwchc register-relative half offset: b1=[5] b2=[6] b3=[10] b4=[11] b5=[12]
    let qk_h = || (bit(c, 5) << 1) | (bit(c, 6) << 2) | (bit(c, 10) << 3) | (bit(c, 11) << 4) | (bit(c, 12) << 5);
    Some(match (op, f3) {
        (0, 0) => {
            let imm = (bits(c, 12, 11) << 4) | (bits(c, 10, 7) << 6) | (bit(c, 6) << 2) | (bit(c, 5) << 3);
            if imm == 0 {
                return None;
            }
            enc_i(imm, 2, 0, rdp, 0x13)
        }
        (0, 1) => enc_i(qk_b(), rs1p, 4, rdp, 0x03), // qk.c.lbu
        (0, 2) => {
            let imm = (bits(c, 12, 10) << 3) | (bit(c, 6) << 2) | (bit(c, 5) << 6);
            enc_i(imm, rs1p, 2, rdp, 0x03)
        }
        (0, 4) => {
            if bits(c, 12, 11) != 0 {
                return None;
            }
            let ob = bits(c, 10, 7); // b0..b3 at [7..10]
            let oh = (bits(c, 10, 8) << 1) | (bit(c, 7) << 4);
            match bits(c, 6, 5) {
                0 => enc_i(ob, 2, 4, rdp, 0x03), // qk.c.lbusp
                1 => enc_i(oh, 2, 5, rdp, 0x03), // qk.c.lhusp
                2 => enc_s(ob, rdp, 2, 0, 0x23), // qk.c.sbsp
                _ => enc_s(oh, rdp, 2, 1, 0x23), // qk.c.shsp
            }
        }
        (0, 5) => enc_s(qk_b(), rdp, rs1p, 0, 0x23), // qk.c.sb
        (0, 6) => {
            let imm = (bits(c, 12, 10) << 3) | (bit(c, 6) << 2) | (bit(c, 5) << 6);
            enc_s(imm, rdp, rs1p, 2, 0x23)
        }
        (1, 0) => {
            let imm = sext((bit(c, 12) << 5) | rs2, 6);
            enc_i(imm, rd, 0, rd, 0x13)
        }
        (1, 1) | (1, 5) => {
            let imm = (bit(c, 12) << 11)
                | (bit(c, 11) << 4)
                | (bits(c, 10, 9) << 8)
                | (bit(c, 8) << 10)
                | (bit(c, 7) << 6)
                | (bit(c, 6) << 7)
                | (bits(c, 5, 3) << 1)
                | (bit(c, 2) << 5);
            enc_j(sext(imm, 12), if f3 == 1 { 1 } else { 0 })
        }
        (1, 2) => enc_i(sext((bit(c, 12) << 5) | rs2, 6), 0, 0, rd, 0x13),
        (1, 3) => {
            if rd == 2 {
                let imm = (bit(c, 12) << 9) | (bit(c, 6) << 4) | (bit(c, 5) << 6) | (bits(c, 4, 3) << 7) | (bit(c, 2) << 5);
                if imm == 0 {
                    return None;
                }
                enc_i(sext(imm, 10), 2, 0, 2, 0x13)
            } else {
                let imm = sext((bit(c, 12) << 17) | (rs2 << 12), 18);
                if imm == 0 {
                    return None;
                }
                (imm & 0xfffff000) | (rd << 7) | 0x37
            }
        }
        (1, 4) => {
            let sh = (bit(c, 12) << 5) | rs2;
            match bits(c, 11, 10) {
                0 => {
                    if bit(c, 12) != 0 {
                        return None;
                    }
                    enc_i(sh, rs1p, 5, rs1p, 0x13)
                }
                1 => {
                    if bit(c, 12) != 0 {
                        return None;
                    }
                    enc_i(sh | 0x400, rs1p, 5, rs1p, 0x13)
                }
                2 => enc_i(sext(sh, 6), rs1p, 7, rs1p, 0x13),
                _ => {
                    if bit(c, 12) != 0 {
                        return None;
                    }
                    let (f7, f3) = match bits(c, 6, 5) {
                        0 => (0x20, 0),
                        1 => (0, 4),
                        2 => (0, 6),
                        _ => (0, 7),
                    };
                    enc_r(f7, rdp, rs1p, f3, rs1p, 0x33)
                }
            }
        }
        (1, 6) | (1, 7) => {
            let imm = (bit(c, 12) << 8) | (bits(c, 11, 10) << 3) | (bits(c, 6, 5) << 6) | (bits(c, 4, 3) << 1) | (bit(c, 2) << 5);
            enc_b(sext(imm, 9), 0, rs1p, if f3 == 6 { 0 } else { 1 })
        }
        (2, 0) => {
            if bit(c, 12) != 0 {
                return None;
            }
            enc_i(rs2, rd, 1, rd, 0x13)
        }
        (2, 1) => enc_i(qk_h(), rs1p, 5, rdp, 0x03), // qk.c.lhu
        (2, 2) => {
            if rd == 0 {
                return None;
            }
            let imm = (bit(c, 12) << 5) | (bits(c, 6, 4) << 2) | (bits(c, 3, 2) << 6);
            enc_i(imm, 2, 2, rd, 0x03)
        }
        (2, 4) => {
            if bit(c, 12) == 0 {
                if rs2 == 0 {
                    if rd == 0 {
                        return None;
                    }
                    enc_i(0, rd, 0, 0, 0x67)
                } else {
                    enc_r(0, rs2, 0, 0, rd, 0x33)
                }
            } else if rs2 == 0 {
                if rd == 0 {
                    0x00100073 // ebreak
                } else {
                    enc_i(0, rd, 0, 1, 0x67)
                }
            } else {
                enc_r(0, rs2, rd, 0, rd, 0x33)
            }
        }
        (2, 5) => enc_s(qk_h(), rdp, rs1p, 1, 0x23), // qk.c.sh
        (2, 6) => {
            let imm = (bits(c, 12, 9) << 2) | (bits(c, 8, 7) << 6);
            enc_s(imm, rs2, 2, 2, 0x23)
        }
        _ => return None,
    })
}

impl Cpu {
    pub fn new() -> Self {
        Cpu {
            x: [0; 32],
            pc: 0,
            mstatus: 0,
            mtvec: 0,
            mepc: 0,
            mcause: 0,
            mtval: 0,
            mscratch: 0,
            intsyscr: 0,
            other_csr: Default::default(),
            hpe: Vec::new(),
            instret: 0,
            reservation: None,
            wfi: false,
            last_exception: None,
        }
    }

    #[inline(always)]
    pub fn mie(&self) -> bool {
        self.mstatus & 8 != 0
    }

    /// Nesting depth of traps currently being handled.
    pub fn trap_depth(&self) -> usize {
        self.hpe.len()
    }

    fn enter_trap(&mut self, cause: u32, tval: u32, epc: u32, target: u32) {
        let stacked = if self.intsyscr & 1 != 0 {
            let mut f = [0u32; 16];
            for (i, r) in HPE_REGS.iter().enumerate() {
                f[i] = self.x[*r];
            }
            Some(f)
        } else {
            None
        };
        self.hpe.push(stacked);
        self.mepc = epc;
        self.mcause = cause;
        self.mtval = tval;
        let mie = self.mstatus & 8;
        self.mstatus = (self.mstatus & !(8 | 0x80)) | (mie << 4) | 0x1800;
        self.pc = target;
        self.wfi = false;
    }

    /// Vector table lookup (absolute-address mode): entry n holds the handler address.
    fn vector_target<B: Bus>(&mut self, bus: &mut B, n: u32) -> u32 {
        let base = self.mtvec & !3;
        if self.mtvec & 3 == 3 {
            bus.read(base + 4 * n, 4).unwrap_or(0) & !1
        } else if self.mtvec & 1 == 1 {
            base + 4 * n
        } else {
            base
        }
    }

    /// Take an interrupt (number n in the vector table). `vtf` = fast vector address (bypasses table).
    pub fn take_interrupt<B: Bus>(&mut self, bus: &mut B, n: u32, vtf: Option<u32>) {
        let target = vtf.unwrap_or_else(|| self.vector_target(bus, n));
        let epc = self.pc;
        self.enter_trap(0x8000_0000 | n, 0, epc, target);
    }

    fn take_exception<B: Bus>(&mut self, bus: &mut B, t: Trap, epc: u32) {
        self.last_exception = Some((t, epc));
        // QingKe: ecall -> its own vector, everything else -> HardFault (3)
        let n = match t.cause {
            CAUSE_ECALL_M => 5,
            CAUSE_BREAKPOINT => 9,
            _ => 3,
        };
        let target = self.vector_target(bus, n);
        self.enter_trap(t.cause, t.tval, epc, target);
    }

    fn mret(&mut self) {
        if let Some(Some(f)) = self.hpe.pop() {
            for (i, r) in HPE_REGS.iter().enumerate() {
                self.x[*r] = f[i];
            }
        }
        let mpie = (self.mstatus >> 7) & 1;
        self.mstatus = (self.mstatus & !8) | (mpie << 3) | 0x80;
        self.pc = self.mepc;
    }

    pub fn csr_read(&self, n: u16) -> u32 {
        match n {
            0x300 => self.mstatus,
            0x301 => 0x4000_1105 | (1 << 1) | (1 << 12), // RV32 I M A C (+B bit)
            0x305 => self.mtvec,
            0x340 => self.mscratch,
            0x341 => self.mepc,
            0x342 => self.mcause,
            0x343 => self.mtval,
            0x800 => self.mstatus & 0x88, // gintenr
            0x804 => self.intsyscr,
            0xB00 | 0xC00 => self.instret as u32,
            0xB80 | 0xC80 => (self.instret >> 32) as u32,
            0xB02 | 0xC02 => self.instret as u32,
            0xB82 | 0xC82 => (self.instret >> 32) as u32,
            0xF11 => 0x0000_0489, // mvendorid (WCH-ish)
            0xF12 => 0,
            0xF13 => 0xDC68D886,
            0xF14 => 0,
            _ => *self.other_csr.get(&n).unwrap_or(&0),
        }
    }

    pub fn csr_write(&mut self, n: u16, v: u32) {
        match n {
            0x300 => self.mstatus = v,
            0x305 => self.mtvec = v,
            0x340 => self.mscratch = v,
            0x341 => self.mepc = v & !1,
            0x342 => self.mcause = v,
            0x343 => self.mtval = v,
            0x800 => self.mstatus = (self.mstatus & !0x88) | (v & 0x88),
            0x804 => self.intsyscr = v,
            _ => {
                self.other_csr.insert(n, v);
            }
        }
    }

    /// Execute one instruction (or take a pending exception). Returns false if the hart is in WFI.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> bool {
        if self.wfi {
            return false;
        }
        let pc = self.pc;
        match self.exec(bus) {
            Ok(()) => {
                self.instret += 1;
            }
            Err(t) => self.take_exception(bus, t, pc),
        }
        self.x[0] = 0;
        true
    }

    #[inline(always)]
    fn exec<B: Bus>(&mut self, bus: &mut B) -> Result<(), Trap> {
        let pc = self.pc;
        if pc & 1 != 0 {
            return Err(Trap { cause: CAUSE_MISALIGNED_FETCH, tval: pc });
        }
        let lo = bus.fetch16(pc).map_err(|_| Trap { cause: CAUSE_FETCH_FAULT, tval: pc })?;
        let (inst, len) = if lo & 3 != 3 {
            match expand(lo) {
                Some(i) => (i, 2),
                None => return Err(Trap { cause: CAUSE_ILLEGAL, tval: lo as u32 }),
            }
        } else {
            let hi = bus.fetch16(pc.wrapping_add(2)).map_err(|_| Trap { cause: CAUSE_FETCH_FAULT, tval: pc })?;
            ((lo as u32) | ((hi as u32) << 16), 4)
        };
        self.exec32(bus, inst, len)
    }

    fn exec32<B: Bus>(&mut self, bus: &mut B, i: u32, len: u32) -> Result<(), Trap> {
        let pc = self.pc;
        let mut next = pc.wrapping_add(len);
        let rd = bits(i, 11, 7) as usize;
        let rs1 = bits(i, 19, 15) as usize;
        let rs2 = bits(i, 24, 20) as usize;
        let f3 = bits(i, 14, 12);
        let f7 = bits(i, 31, 25);
        let a = self.x[rs1];
        let b = self.x[rs2];
        let imm_i = sext(i >> 20, 12);
        let illegal = Trap { cause: CAUSE_ILLEGAL, tval: i };
        let w = |s: &mut Self, v: u32| {
            if rd != 0 {
                s.x[rd] = v
            }
        };
        match i & 0x7f {
            0x37 => w(self, i & 0xfffff000),
            0x17 => w(self, pc.wrapping_add(i & 0xfffff000)),
            0x6f => {
                let imm = sext((bit(i, 31) << 20) | (bits(i, 19, 12) << 12) | (bit(i, 20) << 11) | (bits(i, 30, 21) << 1), 21);
                w(self, next);
                next = pc.wrapping_add(imm);
            }
            0x67 => {
                let t = a.wrapping_add(imm_i) & !1;
                w(self, next);
                next = t;
            }
            0x63 => {
                let imm = sext((bit(i, 31) << 12) | (bit(i, 7) << 11) | (bits(i, 30, 25) << 5) | (bits(i, 11, 8) << 1), 13);
                let take = match f3 {
                    0 => a == b,
                    1 => a != b,
                    4 => (a as i32) < (b as i32),
                    5 => (a as i32) >= (b as i32),
                    6 => a < b,
                    7 => a >= b,
                    _ => return Err(illegal),
                };
                if take {
                    next = pc.wrapping_add(imm);
                }
            }
            0x03 => {
                let addr = a.wrapping_add(imm_i);
                let lf = |_| Trap { cause: CAUSE_LOAD_FAULT, tval: addr };
                let v = match f3 {
                    0 => sext(bus.read(addr, 1).map_err(lf)?, 8),
                    1 => sext(bus.read(addr, 2).map_err(lf)?, 16),
                    2 => bus.read(addr, 4).map_err(lf)?,
                    4 => bus.read(addr, 1).map_err(lf)?,
                    5 => bus.read(addr, 2).map_err(lf)?,
                    _ => return Err(illegal),
                };
                w(self, v);
            }
            0x23 => {
                let imm = sext((bits(i, 31, 25) << 5) | bits(i, 11, 7), 12);
                let addr = a.wrapping_add(imm);
                let sz = match f3 {
                    0 => 1,
                    1 => 2,
                    2 => 4,
                    _ => return Err(illegal),
                };
                if self.reservation.is_some_and(|r| r & !3 == addr & !3) {
                    self.reservation = None;
                }
                bus.write(addr, sz, b).map_err(|_| Trap { cause: CAUSE_STORE_FAULT, tval: addr })?;
            }
            0x13 => {
                let sh = imm_i & 31;
                let top = bits(i, 31, 25);
                let v = match f3 {
                    0 => a.wrapping_add(imm_i),
                    2 => ((a as i32) < (imm_i as i32)) as u32,
                    3 => (a < imm_i) as u32,
                    4 => a ^ imm_i,
                    6 => a | imm_i,
                    7 => a & imm_i,
                    1 => match top {
                        0x00 => a << sh,
                        0x14 => a | (1 << sh),  // bseti
                        0x24 => a & !(1 << sh), // bclri
                        0x34 => a ^ (1 << sh),  // binvi
                        0x30 => match rs2 {
                            0 => a.leading_zeros(),
                            1 => a.trailing_zeros(),
                            2 => a.count_ones(),
                            4 => sext(a & 0xff, 8),
                            5 => sext(a & 0xffff, 16),
                            _ => return Err(illegal),
                        },
                        _ => return Err(illegal),
                    },
                    5 => match top {
                        0x00 => a >> sh,
                        0x20 => ((a as i32) >> sh) as u32,
                        0x24 => (a >> sh) & 1,   // bexti
                        0x30 => a.rotate_right(sh), // rori
                        0x14 if (i >> 20) == 0x287 => {
                            // orc.b
                            let mut r = 0;
                            for k in 0..4 {
                                if (a >> (8 * k)) & 0xff != 0 {
                                    r |= 0xff << (8 * k);
                                }
                            }
                            r
                        }
                        0x34 if (i >> 20) == 0x698 => a.swap_bytes(), // rev8
                        _ => return Err(illegal),
                    },
                    _ => unreachable!(),
                };
                w(self, v);
            }
            0x33 => {
                let sh = b & 31;
                let v = match (f7, f3) {
                    (0x00, 0) => a.wrapping_add(b),
                    (0x20, 0) => a.wrapping_sub(b),
                    (0x00, 1) => a << sh,
                    (0x00, 2) => ((a as i32) < (b as i32)) as u32,
                    (0x00, 3) => (a < b) as u32,
                    (0x00, 4) => a ^ b,
                    (0x00, 5) => a >> sh,
                    (0x20, 5) => ((a as i32) >> sh) as u32,
                    (0x00, 6) => a | b,
                    (0x00, 7) => a & b,
                    // M
                    (0x01, 0) => a.wrapping_mul(b),
                    (0x01, 1) => (((a as i32 as i64) * (b as i32 as i64)) >> 32) as u32,
                    (0x01, 2) => (((a as i32 as i64).wrapping_mul(b as u64 as i64)) >> 32) as u32,
                    (0x01, 3) => (((a as u64) * (b as u64)) >> 32) as u32,
                    (0x01, 4) => {
                        if b == 0 {
                            u32::MAX
                        } else {
                            (a as i32).wrapping_div(b as i32) as u32
                        }
                    }
                    (0x01, 5) => a.checked_div(b).unwrap_or(u32::MAX),
                    (0x01, 6) => {
                        if b == 0 {
                            a
                        } else {
                            (a as i32).wrapping_rem(b as i32) as u32
                        }
                    }
                    (0x01, 7) => {
                        if b == 0 {
                            a
                        } else {
                            a % b
                        }
                    }
                    // Zba
                    (0x10, 2) => (a << 1).wrapping_add(b),
                    (0x10, 4) => (a << 2).wrapping_add(b),
                    (0x10, 6) => (a << 3).wrapping_add(b),
                    // Zbb
                    (0x20, 7) => a & !b,
                    (0x20, 6) => a | !b,
                    (0x20, 4) => !(a ^ b),
                    (0x05, 4) => (a as i32).min(b as i32) as u32,
                    (0x05, 5) => a.min(b),
                    (0x05, 6) => (a as i32).max(b as i32) as u32,
                    (0x05, 7) => a.max(b),
                    (0x04, 4) if rs2 == 0 => a & 0xffff, // zext.h
                    (0x30, 1) => a.rotate_left(sh),
                    (0x30, 5) => a.rotate_right(sh),
                    // Zbs
                    (0x14, 1) => a | (1 << sh),
                    (0x24, 1) => a & !(1 << sh),
                    (0x24, 5) => (a >> sh) & 1,
                    (0x34, 1) => a ^ (1 << sh),
                    _ => return Err(illegal),
                };
                w(self, v);
            }
            0x0f => match f3 {
                0 | 1 => {} // fence / fence.i
                7 => {
                    // WCH "mcpy": copy bytes [rs2, rs1) to rs3 (rs3 = bits 31:27)
                    let dst = self.x[bits(i, 31, 27) as usize];
                    let (src, end) = (b, a);
                    let mut k = 0u32;
                    while src.wrapping_add(k) < end {
                        let v = bus.read(src.wrapping_add(k), 1).map_err(|_| Trap { cause: CAUSE_LOAD_FAULT, tval: src.wrapping_add(k) })?;
                        bus.write(dst.wrapping_add(k), 1, v).map_err(|_| Trap { cause: CAUSE_STORE_FAULT, tval: dst.wrapping_add(k) })?;
                        k += 1;
                    }
                }
                _ => return Err(illegal),
            },
            0x2f => {
                if f3 != 2 {
                    return Err(illegal);
                }
                let f5 = f7 >> 2;
                let lf = |_| Trap { cause: CAUSE_LOAD_FAULT, tval: a };
                let sf = |_| Trap { cause: CAUSE_STORE_FAULT, tval: a };
                match f5 {
                    0x02 => {
                        let v = bus.read(a, 4).map_err(lf)?;
                        self.reservation = Some(a);
                        w(self, v);
                    }
                    0x03 => {
                        if self.reservation == Some(a) {
                            bus.write(a, 4, b).map_err(sf)?;
                            w(self, 0);
                        } else {
                            w(self, 1);
                        }
                        self.reservation = None;
                    }
                    _ => {
                        let old = bus.read(a, 4).map_err(lf)?;
                        let new = match f5 {
                            0x01 => b,
                            0x00 => old.wrapping_add(b),
                            0x04 => old ^ b,
                            0x0c => old & b,
                            0x08 => old | b,
                            0x10 => (old as i32).min(b as i32) as u32,
                            0x14 => (old as i32).max(b as i32) as u32,
                            0x18 => old.min(b),
                            0x1c => old.max(b),
                            _ => return Err(illegal),
                        };
                        bus.write(a, 4, new).map_err(sf)?;
                        w(self, old);
                    }
                }
            }
            0x73 => {
                if f3 == 0 {
                    match i >> 20 {
                        0x000 => return Err(Trap { cause: CAUSE_ECALL_M, tval: 0 }),
                        0x001 => return Err(Trap { cause: CAUSE_BREAKPOINT, tval: pc }),
                        0x302 => {
                            self.mret();
                            return Ok(());
                        }
                        0x105 => {
                            self.pc = next;
                            self.wfi = true;
                            return Ok(());
                        }
                        _ => return Err(illegal),
                    }
                }
                let csr = (i >> 20) as u16;
                let src = if f3 & 4 != 0 { rs1 as u32 } else { a };
                let old = self.csr_read(csr);
                let new = match f3 & 3 {
                    1 => Some(src),
                    2 => (rs1 != 0).then_some(old | src),
                    3 => (rs1 != 0).then_some(old & !src),
                    _ => return Err(illegal),
                };
                if let Some(n) = new {
                    self.csr_write(csr, n);
                }
                w(self, old);
            }
            _ => return Err(illegal),
        }
        self.pc = next;
        Ok(())
    }
}

/// Direct access to plain memory (RAM / flash) for fast paths: no side effects, cannot fault.
/// `None` = the access must go through `Bus::read` / `Bus::write`.
pub trait FastMem {
    fn fast_mem(&mut self, a: u32, len: u32, write: bool) -> Option<&mut [u8]>;
}
