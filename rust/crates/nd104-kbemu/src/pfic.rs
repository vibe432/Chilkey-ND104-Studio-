//! QingKe PFIC (interrupt controller, 0xE000E000) and SysTick (0xE000F000).

pub const IRQ_SYSTICK: u32 = 12;
pub const IRQ_SW: u32 = 14;

pub struct Pfic {
    pub enabled: [u32; 8],
    pub sw_pending: [u32; 8],
    pub prio: Vec<u8>,
    pub ithresh: u32,
    pub vtf_id: [u8; 4],
    pub vtf_addr: [u32; 4],
    pub sctlr: u32,
    /// Set when firmware requested a system reset.
    pub reset_requested: bool,
}

impl Default for Pfic {
    fn default() -> Self {
        Pfic { enabled: [0; 8], sw_pending: [0; 8], prio: vec![0; 256], ithresh: 0, vtf_id: [0; 4], vtf_addr: [0; 4], sctlr: 0, reset_requested: false }
    }
}

impl Pfic {
    pub fn is_enabled(&self, n: u32) -> bool {
        self.enabled[(n / 32) as usize] >> (n % 32) & 1 != 0
    }

    /// Fast-interrupt (VTF) address for irq n, if configured.
    pub fn vtf(&self, n: u32) -> Option<u32> {
        (0..4).find(|&i| self.vtf_id[i] as u32 == n && self.vtf_addr[i] & 1 != 0).map(|i| self.vtf_addr[i] & !1)
    }

    pub fn read(&self, off: u32, lines: &[u32; 8], active: &[u32; 8]) -> u32 {
        let idx = ((off & 0x1f) / 4) as usize;
        match off {
            0x000..=0x01f => self.enabled[idx],
            0x020..=0x03f => self.sw_pending[idx] | lines[idx],
            0x040 => self.ithresh,
            0x04c => {
                let act = active.iter().any(|&a| a != 0) as u32;
                (act << 8) | ((self.sw_pending.iter().zip(lines).any(|(a, b)| a | b != 0) as u32) << 9)
            }
            0x050..=0x053 => self.vtf_id[(off - 0x50) as usize] as u32,
            0x060..=0x06f => self.vtf_addr[((off - 0x60) / 4) as usize],
            0x100..=0x11f => self.enabled[idx],
            0x180..=0x19f => self.enabled[idx],
            0x300..=0x31f => active[idx],
            0x400..=0x4ff => {
                let b = (off - 0x400) as usize;
                u32::from_le_bytes([self.prio[b], self.prio[(b + 1) & 255], self.prio[(b + 2) & 255], self.prio[(b + 3) & 255]])
            }
            0xd10 => self.sctlr,
            _ => 0,
        }
    }

    pub fn write(&mut self, off: u32, size: u8, v: u32) {
        let idx = ((off & 0x1f) / 4) as usize;
        match off {
            0x040 => self.ithresh = v,
            0x048 => {
                // CFGR: KEY3 | RESETSYS(bit7)
                if v & 0xffff0000 == 0xBEEF0000 && v & 0x80 != 0 {
                    self.reset_requested = true;
                }
            }
            0x050..=0x053 => {
                for i in 0..size as u32 {
                    let k = (off - 0x50 + i) as usize;
                    if k < 4 {
                        self.vtf_id[k] = (v >> (8 * i)) as u8;
                    }
                }
            }
            0x060..=0x06f => self.vtf_addr[((off - 0x60) / 4) as usize] = v,
            0x100..=0x11f => self.enabled[idx] |= v << (8 * (off & 3)),
            0x180..=0x19f => self.enabled[idx] &= !(v << (8 * (off & 3))),
            0x200..=0x21f => self.sw_pending[idx] |= v << (8 * (off & 3)),
            0x280..=0x29f => self.sw_pending[idx] &= !(v << (8 * (off & 3))),
            0x400..=0x4ff => {
                for i in 0..size as u32 {
                    self.prio[((off - 0x400 + i) & 255) as usize] = (v >> (8 * i)) as u8;
                }
            }
            0xd10 => {
                self.sctlr = v;
                if v & (1 << 31) != 0 {
                    self.reset_requested = true;
                }
            }
            _ => {}
        }
    }
}

#[derive(Default)]
pub struct SysTick {
    pub ctlr: u32,
    pub sr: u32,
    pub cnt: u64,
    pub cmp: u64,
    /// fractional cycles for HCLK/8 mode
    frac: u64,
}

impl SysTick {
    pub fn read(&self, off: u32) -> u32 {
        match off {
            0x00 => self.ctlr,
            0x04 => self.sr,
            0x08 => self.cnt as u32,
            0x0c => (self.cnt >> 32) as u32,
            0x10 => self.cmp as u32,
            0x14 => (self.cmp >> 32) as u32,
            _ => 0,
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x00 => {
                self.ctlr = v & !(1 << 5);
                if v & (1 << 5) != 0 {
                    // INIT: reload counter (0 when counting up, cmp when counting down)
                    self.cnt = if v & (1 << 4) != 0 { self.cmp } else { 0 };
                }
            }
            0x04 => self.sr = v, // write 0 clears CNTIF; bit31 SWIE is in CTLR on V3/V4
            0x08 => self.cnt = (self.cnt & !0xffff_ffff) | v as u64,
            0x0c => self.cnt = (self.cnt & 0xffff_ffff) | ((v as u64) << 32),
            0x10 => self.cmp = (self.cmp & !0xffff_ffff) | v as u64,
            0x14 => self.cmp = (self.cmp & 0xffff_ffff) | ((v as u64) << 32),
            _ => {}
        }
    }

    /// Advance by `cycles` HCLK cycles.
    pub fn tick(&mut self, cycles: u64) {
        if self.ctlr & 1 == 0 {
            return;
        }
        let n = if self.ctlr & 4 != 0 {
            cycles
        } else {
            self.frac += cycles;
            let n = self.frac / 8;
            self.frac %= 8;
            n
        };
        if n == 0 {
            return;
        }
        let down = self.ctlr & (1 << 4) != 0;
        let reload = self.ctlr & (1 << 3) != 0;
        if !down {
            let before = self.cnt;
            self.cnt = self.cnt.wrapping_add(n);
            if before < self.cmp && self.cnt >= self.cmp {
                self.sr |= 1;
                if reload {
                    self.cnt -= self.cmp.max(1) * ((self.cnt) / self.cmp.max(1));
                }
            }
        } else if self.cnt <= n {
            self.sr |= 1;
            self.cnt = if reload { self.cmp } else { 0 };
        } else {
            self.cnt -= n;
        }
    }

    /// Cycles until the next compare event (for fast-forwarding WFI).
    pub fn cycles_to_event(&self) -> Option<u64> {
        if self.ctlr & 3 != 3 {
            return None;
        }
        let ticks = if self.ctlr & (1 << 4) != 0 {
            self.cnt
        } else if self.cnt < self.cmp {
            self.cmp - self.cnt
        } else {
            return None;
        };
        Some(if self.ctlr & 4 != 0 { ticks } else { ticks * 8 }.max(1))
    }

    pub fn irq(&self) -> bool {
        (self.ctlr & 2 != 0 && self.sr & 1 != 0) || self.ctlr & (1 << 31) != 0
    }
}
