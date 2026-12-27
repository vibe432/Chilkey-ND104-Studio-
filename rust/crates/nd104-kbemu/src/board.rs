//! CH585 memory map and peripherals.
//! Unmodelled peripheral registers behave as plain read/write storage; every access is logged
//! so we can see what the firmware touches and model it as needed.

use crate::cpu::Bus;
use crate::flashctl::FlashCtl;
use crate::pfic::{Pfic, SysTick};
use std::collections::BTreeMap;

pub const FLASH_SIZE: usize = 0x80000; // 448K code + DataFlash area up to 0x7FFFF
pub const RAM_BASE: u32 = 0x2000_0000;
pub const RAM_SIZE: usize = 128 * 1024;
pub const PERIPH_BASE: u32 = 0x4000_0000;
pub const PERIPH_SIZE: usize = 0x10000;
pub const APP_BASE: u32 = 0x6000;

pub const IRQ_GPIOA: u32 = 17;
pub const IRQ_GPIOB: u32 = 18;

#[derive(Default, Clone)]
pub struct AccessInfo {
    pub reads: u64,
    pub writes: u64,
    pub last_pc: u32,
    pub last_val: u32,
    pub size: u8,
}

pub struct Board {
    pub flash: Vec<u8>,
    pub ram: Vec<u8>,
    pub regs: Vec<u8>,
    pub pfic: Pfic,
    pub systick: SysTick,
    /// External level driven onto each GPIO pin (PA = bits 0..15, PB = bits 0..23).
    pub pa_in: u32,
    pub pb_in: u32,
    pub cycles: u64,
    pub hclk: u64,
    safe_step: u8,
    safe_until: u64,
    pub log: BTreeMap<u32, AccessInfo>,
    pub log_enabled: bool,
    pub pc: u32,
    /// Level interrupt lines from peripherals (bit n = irq n).
    pub lines: [u32; 8],
    /// Unmapped/faulting accesses seen.
    pub faults: Vec<(u32, u32, bool)>,
    pub flashctl: FlashCtl,
    /// Bytes transmitted on UART0..3 (THR writes).
    pub uart_tx: [Vec<u8>; 4],
    /// Bytes waiting to be received on UART0..3.
    pub uart_rx: [std::collections::VecDeque<u8>; 4],
    /// RAM write watchpoints (addr range start..end); hits are printed.
    pub watch: Vec<(u32, u32)>,
    /// ADC result per input channel (12-bit); channel 15 = temperature sensor.
    pub adc: [u16; 16],
    /// LLE countdown timer (0x4000C264): value and the cycle it was written.
    lle_timer: (u32, u64),
    /// GPIO trace (cycle, reg offset, value, is_write) while enabled.
    pub gpio_trace: Option<Vec<(u64, u32, u32, bool)>>,
    /// Cycles to fast-forward after the current instruction (timer polling = waiting for time).
    pub skip: u64,
    /// Instructions executed since the last tick (so time reads are exact).
    pub pending: u64,
    pub periph_writes: u64,
    /// Debug: (uart, byte pattern) - sets tx_hit when the UART output ends with it.
    pub tx_watch: Option<(usize, Vec<u8>)>,
    pub tx_hit: Option<u32>,
    /// Closed switch contacts between two pins (global ids: PA n = n, PB n = 32 + n).
    pub switches: Vec<(u8, u8)>,
}

const PA: u32 = 0x10A0;
const PB: u32 = 0x10C0;

impl Board {
    pub fn new() -> Self {
        let mut b = Board {
            flash: vec![0xff; FLASH_SIZE],
            ram: vec![0; RAM_SIZE],
            regs: vec![0; PERIPH_SIZE],
            pfic: Pfic::default(),
            systick: SysTick::default(),
            pa_in: 0xffff,
            pb_in: 0xff_ffff,
            cycles: 0,
            hclk: 78_000_000,
            safe_step: 0,
            safe_until: 0,
            log: BTreeMap::new(),
            log_enabled: false,
            pc: 0,
            lines: [0; 8],
            faults: Vec::new(),
            flashctl: FlashCtl::default(),
            uart_tx: Default::default(),
            uart_rx: Default::default(),
            watch: Vec::new(),
            adc: [3945; 16], // battery ~80% (firmware range: ADC ~3560 = 4% .. 4085 = 100%, see kbadc)
            lle_timer: (0, 0),
            gpio_trace: None,
            skip: 0,
            pending: 0,
            periph_writes: 0,
            tx_watch: None,
            tx_hit: None,
            switches: Vec::new(),
        };
        // factory info page (ROM_CFG_*): temperature calibration and a fixed, locally
        // administered BLE MAC so the BLE library accepts the chip
        b.flash[0x7f014..0x7f016].copy_from_slice(&2048u16.to_le_bytes());
        b.flash[0x7f018..0x7f01e].copy_from_slice(&[0x34, 0x30, 0x31, 0x44, 0x4e, 0x02]);
        b.regs[0x1041] = 0x93; // R8_CHIP_ID = CH585
        b.regs[0x1042] = 0x0c; // R8_SAFE_ACCESS_ID
        b.regs[0x1044] = 0x01; // reset status: power on
        b
    }

    pub fn load_app(&mut self, image: &[u8]) {
        // Stand-in for WCH's bootloader below the app: `j .` at 0, then zeros (its vector table
        // has zero entries; the stock firmware dereferences a NULL table and relies on that).
        self.flash[..APP_BASE as usize].fill(0);
        self.flash[..4].copy_from_slice(&0x0000_006fu32.to_le_bytes());
        let a = APP_BASE as usize;
        let n = image.len().min(FLASH_SIZE - a);
        self.flash[a..a + n].copy_from_slice(&image[..n]);
    }

    fn reg_get(&self, off: u32, size: u8) -> u32 {
        let o = off as usize;
        let mut v = 0;
        for i in 0..size as usize {
            v |= (self.regs[o + i] as u32) << (8 * i);
        }
        v
    }
    fn reg_set(&mut self, off: u32, size: u8, v: u32) {
        let o = off as usize;
        for i in 0..size as usize {
            self.regs[o + i] = (v >> (8 * i)) as u8;
        }
    }

    /// GPIO pin level as seen by the MCU: outputs read back their driven value.
    pub fn pin_levels(&self, port: u32) -> u32 {
        let (base, ext) = if port == 0 { (PA, self.pa_in) } else { (PB, self.pb_in) };
        let dir = self.reg_get(base, 4);
        let out = self.reg_get(base + 8, 4);
        let mut inp = ext;
        // a closed switch pulls an input low when its other side is driven low
        for &(a, b) in &self.switches {
            for (x, y) in [(a, b), (b, a)] {
                if (x as u32) / 32 == port && self.driven_low(y) {
                    inp &= !(1 << (x % 32));
                }
            }
        }
        (out & dir) | (inp & !dir)
    }

    fn driven_low(&self, pin: u8) -> bool {
        let base = if pin < 32 { PA } else { PB };
        let bit = 1u32 << (pin % 32);
        self.reg_get(base, 4) & bit != 0 && self.reg_get(base + 8, 4) & bit == 0
    }

    /// True if the app left the bootloader's "stay in DFU" magic (0xA5A5A5A5 at 0x5F00).
    pub fn dfu_magic(&self) -> bool {
        self.flash[0x5f00..0x5f04] == [0xa5; 4]
    }

    /// Decode the WS2812 stream that TMR1 PWM+DMA sends to the LEDs (what the LED chain sees).
    /// Returns one (r, g, b) per LED, or None if the LED output is not running.
    pub fn led_frame(&self) -> Option<Vec<[u8; 3]>> {
        let b = 0x2400u32; // TMR1
        let ctrl = self.regs[b as usize];
        let dma = self.regs[(b + 1) as usize];
        if ctrl & 0x0c != 0x0c || dma & 1 == 0 {
            return None;
        }
        let period = self.reg_get(b + 0xc, 4).max(1);
        let beg = self.reg_get(b + 0x18, 4) & 0x1fffc;
        let end = self.reg_get(b + 0x1c, 4) & 0x1fffc;
        if end <= beg || end as usize > RAM_SIZE {
            return None;
        }
        let mut bits = Vec::with_capacity(((end - beg) / 4) as usize);
        let mut started = false;
        for a in (beg..end).step_by(4) {
            let o = a as usize;
            let duty = u32::from_le_bytes(self.ram[o..o + 4].try_into().unwrap());
            if duty == 0 {
                if started && bits.len() % 24 == 0 {
                    break; // reset gap after the frame
                }
                continue;
            }
            started = true;
            bits.push(duty * 2 > period);
        }
        Some(
            bits.chunks_exact(24)
                .map(|c| {
                    let byte = |k: usize| c[k * 8..k * 8 + 8].iter().fold(0u8, |v, &b| (v << 1) | b as u8);
                    [byte(1), byte(0), byte(2)] // WS2812 sends G, R, B
                })
                .collect(),
        )
    }

    /// Close or open a switch between two pins.
    pub fn reg16(&self, off: u32) -> u32 {
        self.reg_get(off, 2)
    }

    pub fn set_switch(&mut self, a: u8, b: u8, closed: bool) {
        let before = [self.pin_levels(0), self.pin_levels(1)];
        self.switches.retain(|&(x, y)| !((x, y) == (a, b) || (x, y) == (b, a)));
        if closed {
            self.switches.push((a, b));
        }
        let after = [self.pin_levels(0), self.pin_levels(1)];
        self.gpio_edge(0, before[0], after[0]);
        self.gpio_edge(1, before[1], after[1]);
    }

    pub fn gpio_out(&self, port: u32) -> (u32, u32) {
        let base = if port == 0 { PA } else { PB };
        (self.reg_get(base, 4), self.reg_get(base + 8, 4))
    }

    /// Cycles until the next timer/RTC event (for fast-forwarding WFI).
    pub fn cycles_to_event(&self) -> u64 {
        let mut best = self.systick.cycles_to_event().unwrap_or(u64::MAX);
        for n in 0..4u32 {
            let b = 0x2000 + n * 0x400;
            if self.regs[b as usize] & 0x05 == 0x04 && self.regs[(b + 2) as usize] & 1 != 0 {
                let end = self.reg_get(b + 0xc, 4) as u64;
                let cnt = self.reg_get(b + 8, 4) as u64;
                if end > cnt {
                    best = best.min(end - cnt);
                }
            }
        }
        if self.regs[0x1031] & 0x20 != 0 {
            let trig = self.reg_get(0x1034, 4);
            let d = trig.wrapping_sub(self.rtc_cnt32k()) as u64;
            if d > 0 && d < 0x1000_0000 {
                best = best.min(d * self.hclk / 32768 + 1);
            }
        }
        best
    }

    fn rtc_cnt32k(&self) -> u32 {
        ((self.cycles + self.pending) / 1000 * 32768 / (self.hclk / 1000)) as u32
    }

    fn periph_read(&mut self, off: u32, size: u8) -> u32 {
        let v = match off {
            0x1040 => {
                let unlocked = self.cycles < self.safe_until;
                if size == 1 {
                    if unlocked { 0x0b } else { 0 }
                } else {
                    (if unlocked { 0x0b } else { 0 }) | (self.reg_get(off + 1, size - 1) << 8)
                }
            }
            0x1038 | 0x103a | 0x103c if size >= 1 => {
                // reading the RTC counter is how the firmware waits: let time pass meanwhile
                self.skip += 800;
                let c = self.rtc_cnt32k();
                let full = [c as u16 as u32, (c / 65536) as u32, (c / (32768 * 86400)) as u32];
                match off {
                    0x1038 => {
                        if size == 4 {
                            (c & 0xffff) | (((c / 65536) & 0xffff) << 16)
                        } else {
                            full[0]
                        }
                    }
                    0x103a => full[1],
                    _ => full[2],
                }
            }
            // UART0..3 receive side (RBR, LSR, IIR, RFC)
            0x3008 | 0x3408 | 0x3808 | 0x3c08 if size == 1 && self.regs[(off - 5) as usize] & 0x80 == 0 => {
                let n = ((off - 0x3008) / 0x400) as usize;
                self.uart_rx[n].pop_front().unwrap_or(0) as u32
            }
            0x3005 | 0x3405 | 0x3805 | 0x3c05 if size == 1 => {
                let n = ((off - 0x3005) / 0x400) as usize;
                0x60 | (!self.uart_rx[n].is_empty()) as u32
            }
            0x3004 | 0x3404 | 0x3804 | 0x3c04 if size == 1 => {
                let n = ((off - 0x3004) / 0x400) as usize;
                if !self.uart_rx[n].is_empty() && self.regs[(off - 3) as usize] & 1 != 0 { 0x04 } else { 0x01 }
            }
            0x300a | 0x340a | 0x380a | 0x3c0a if size == 1 => {
                let n = ((off - 0x300a) / 0x400) as usize;
                self.uart_rx[n].len().min(255) as u32
            }
            0x8005 if size == 1 => self.regs[0x8005] as u32 | 0x20,
            0x8006 if size == 1 => self.regs[0x8006] as u32 | 0x60,
            // --- BLE radio stub (closed WCH library; we only need it to believe the radio works) ---
            // LLE countdown timer, 1 tick per microsecond
            0xc264 if size == 4 => {
                let (v, t) = self.lle_timer;
                let el = ((self.cycles - t) * 1_000_000 / self.hclk) as u32;
                v.saturating_sub(el)
            }
            // RF status: calibration done + PLL locked
            0xd090 if size == 4 => self.reg_get(off, 4) | 0x0600_0000,
            // live 32 kHz clock level in bit 7
            0x102f if size == 1 => {
                let half = (((self.cycles + self.pending) / 1000 * 65536) / (self.hclk / 1000)) as u32 & 1;
                (self.regs[0x102f] as u32 & 0x7f) | (half << 7)
            }
            // oscillator calibration: HALT toggles while counting; count = ideal (perfectly tuned LSI)
            0x1053 if size == 1 => {
                let c = self.regs[0x1053];
                if c & 0x20 != 0 {
                    self.regs[0x1053] ^= 0x08;
                }
                c as u32
            }
            0x1050 | 0x1052 => {
                let mult = [1u64, 2, 4, 32, 64, 128, 1024, 2048][(self.regs[0x1053] & 7) as usize];
                let total = self.hclk * mult / 32000;
                let (cnt, ov) = ((total % 0x3fff) as u32, (total / 0x3fff) as u32);
                match (off, size) {
                    (0x1050, 2) => cnt,
                    (0x1050, 4) => cnt | (ov << 16) | ((self.regs[0x1053] as u32) << 24),
                    _ => ov,
                }
            }
            0x1804 if size == 1 => self.flashctl.data_read(&self.flash) as u32,
            0x1800 if size == 4 => self.flashctl.data_read32(),
            0x1806 if size == 1 => self.flashctl.ctrl_read() as u32,
            o if (PA + 4..PA + 8).contains(&o) => self.pin_levels(0) >> (8 * (o - PA - 4)),
            o if (PB + 4..PB + 8).contains(&o) => self.pin_levels(1) >> (8 * (o - PB - 4)),
            _ => self.reg_get(off, size),
        };
        let v = if size == 4 { v } else { v & ((1u32 << (8 * size)) - 1) };
        if let Some(t) = self.gpio_trace.as_mut() {
            if (0x10a0..0x10e0).contains(&off) {
                t.push((self.cycles, off, v, false));
            }
        }
        if self.log_enabled {
            let e = self.log.entry(PERIPH_BASE + off).or_default();
            e.reads += 1;
            e.last_pc = self.pc;
            e.last_val = v;
            e.size = size;
        }
        v
    }

    fn periph_write(&mut self, off: u32, size: u8, v: u32) {
        self.periph_writes += 1;
        if let Some(t) = self.gpio_trace.as_mut() {
            if (0x10a0..0x10e0).contains(&off) || (0x1090..0x10a0).contains(&off) {
                t.push((self.cycles, off, v, true));
            }
        }
        if self.log_enabled {
            let e = self.log.entry(PERIPH_BASE + off).or_default();
            e.writes += 1;
            e.last_pc = self.pc;
            e.last_val = v;
            e.size = size;
        }
        match off {
            0x1040 => {
                let b = v as u8;
                if b == 0x57 {
                    self.safe_step = 1;
                } else if b == 0xa8 && self.safe_step == 1 {
                    self.safe_until = self.cycles + 1000;
                    self.safe_step = 0;
                } else {
                    self.safe_until = 0;
                    self.safe_step = 0;
                }
            }
            0x1041 | 0x1042 => {}
            0x3008 | 0x3408 | 0x3808 | 0x3c08 if size == 1 => {
                let n = ((off - 0x3008) / 0x400) as usize;
                // only when DLAB is clear (LCR bit7)
                if self.regs[(0x3003 + n * 0x400) as usize] & 0x80 == 0 {
                    self.uart_tx[n].push(v as u8);
                    if let Some(w) = &self.tx_watch {
                        let t = &self.uart_tx[n];
                        if n == w.0 && t.len() >= w.1.len() && t[t.len() - w.1.len()..] == w.1[..] {
                            self.tx_hit = Some(self.pc);
                        }
                    }
                } else {
                    self.reg_set(off, size, v);
                }
            }
            0xc264 if size == 4 => self.lle_timer = (v, self.cycles),
            // software reset (RB_SOFTWARE_RESET in R8_RST_WDOG_CTRL)
            0x1046 if size == 1 => {
                if v & 1 != 0 {
                    self.pfic.reset_requested = true;
                }
                self.regs[0x1046] = (v as u8) & !1;
            }
            // timers: INT_FLAG write-1-to-clear; ALL_CLEAR resets the count
            0x2006 | 0x2406 | 0x2806 | 0x2c06 if size == 1 => self.regs[off as usize] &= !(v as u8),
            0x2000 | 0x2400 | 0x2800 | 0x2c00 if size == 1 => {
                self.regs[off as usize] = v as u8;
                if v & 2 != 0 {
                    self.reg_set(off + 8, 4, 0);
                }
            }
            // RTC flag register: TMR_CLR / TRIG_CLR
            0x1030 if size == 1 => {
                let mut f = self.regs[0x1030];
                if v & 0x10 != 0 { f &= !0x40; }
                if v & 0x20 != 0 { f &= !0x80; }
                self.regs[0x1030] = f;
            }
            // USB INT_FG: bits 0..4 write-1-to-clear
            0x8006 if size == 1 => self.regs[0x8006] &= !((v as u8) & 0x1f),
            // ADC: a write with START (bit0) set completes the conversion immediately
            0x105a if size == 1 && v & 1 != 0 => {
                let ch = (self.regs[0x1058] & 0x0f) as usize;
                let val = self.adc[ch];
                self.regs[0x105a] = (v as u8) & !1;
                self.reg_set(0x105c, 2, val as u32);
                self.regs[0x105e] |= 0x80; // ADC_IF_EOC
            }
            0x1800 if size == 4 => self.flashctl.data_write32(v, &mut self.flash),
            0x1804 if size == 1 => self.flashctl.data_write(v as u8, &mut self.flash),
            0x1806 if size == 1 => self.flashctl.ctrl_write(v as u8, &mut self.flash),
            // write-1-to-clear interrupt flags
            0x109c..=0x109f => {
                for i in 0..size as u32 {
                    self.regs[(off + i) as usize] &= !((v >> (8 * i)) as u8);
                }
            }
            // GPIO CLR / SET registers act on OUT
            o if (PA + 0xC..PA + 0x10).contains(&o) || (PB + 0xC..PB + 0x10).contains(&o) => {
                let base = if o < PB { PA } else { PB };
                let sh = 8 * (o - base - 0xC);
                let out = self.reg_get(base + 8, 4) & !(v << sh);
                self.reg_set(base + 8, 4, out);
            }
            o if (PA + 0x18..PA + 0x1C).contains(&o) || (PB + 0x18..PB + 0x1C).contains(&o) => {
                let base = if o < PB { PA } else { PB };
                let sh = 8 * (o - base - 0x18);
                let out = self.reg_get(base + 8, 4) | (v << sh);
                self.reg_set(base + 8, 4, out);
            }
            _ => self.reg_set(off, size, v),
        }
    }

    /// Read-only views for peripherals implemented elsewhere.
    pub fn reg32(&self, addr: u32) -> u32 {
        self.reg_get(addr - PERIPH_BASE, 4)
    }
    pub fn reg8(&self, addr: u32) -> u8 {
        self.regs[(addr - PERIPH_BASE) as usize]
    }
    pub fn set_reg8(&mut self, addr: u32, v: u8) {
        self.regs[(addr - PERIPH_BASE) as usize] = v;
    }

    pub fn set_line(&mut self, irq: u32, on: bool) {
        let (i, b) = ((irq / 32) as usize, irq % 32);
        if on {
            self.lines[i] |= 1 << b;
        } else {
            self.lines[i] &= !(1 << b);
        }
    }

    /// Advance timers by `cycles` and refresh interrupt lines.
    pub fn tick(&mut self, cycles: u64) {
        self.pending = 0;
        let rtc_before = self.rtc_cnt32k();
        self.cycles += cycles;
        // general purpose timers TMR0..3
        for (n, irq) in [(0u32, 16u32), (1, 24), (2, 25), (3, 32)] {
            let b = 0x2000 + n * 0x400;
            let ctrl = self.regs[b as usize];
            if ctrl & 0x05 == 0x04 {
                let end = self.reg_get(b + 0xc, 4) as u64;
                let mut cnt = self.reg_get(b + 8, 4) as u64 + cycles;
                if end > 0 && cnt >= end {
                    cnt %= end;
                    self.regs[(b + 6) as usize] |= 1;
                }
                self.reg_set(b + 8, 4, cnt as u32);
            }
            let fire = self.regs[(b + 6) as usize] & self.regs[(b + 2) as usize] & 0x1f != 0;
            self.set_line(irq, fire);
        }
        // RTC trigger (compare on the 32 kHz count) and RTC timer mode
        let rtc_after = self.rtc_cnt32k();
        let mode = self.regs[0x1031];
        if rtc_after != rtc_before {
            if mode & 0x20 != 0 {
                let trig = self.reg_get(0x1034, 4);
                let mask = if mode & 0x08 != 0 { !1u32 } else { !0 };
                let span = rtc_after.wrapping_sub(rtc_before);
                if trig.wrapping_sub(rtc_before.wrapping_add(1)) & mask < span || (trig & mask) == (rtc_after & mask) {
                    self.regs[0x1030] |= 0x80;
                }
            }
            if mode & 0x10 != 0 {
                let period = 4096u32 << (mode & 7); // 0.125 s * 2^mode
                if rtc_after / period != rtc_before / period {
                    self.regs[0x1030] |= 0x40;
                }
            }
        }
        // UART receive interrupts: UART0 = 26, UART1 = 27, UART2 = 33, UART3 = 34
        for (n, irq) in [(0usize, 26u32), (1, 27), (2, 33), (3, 34)] {
            let ier = self.regs[0x3001 + n * 0x400];
            self.set_line(irq, !self.uart_rx[n].is_empty() && ier & 1 != 0);
        }
        let rtc_irq = self.regs[0x1030] & 0xc0 != 0;
        self.set_line(28, rtc_irq);
        self.systick.tick(cycles);
        let st = self.systick.ctlr & 2 != 0 && self.systick.sr & 1 != 0;
        self.set_line(crate::pfic::IRQ_SYSTICK, st);
        let sw = self.systick.ctlr & (1 << 31) != 0;
        self.set_line(crate::pfic::IRQ_SW, sw);
        // GPIO interrupts (level or edge flags handled by update_gpio_irq)
        let fa = self.reg_get(0x109c, 2) & self.reg_get(0x1090, 2);
        let fb = self.reg_get(0x109e, 2) & self.reg_get(0x1092, 2);
        self.set_line(IRQ_GPIOA, fa != 0);
        self.set_line(IRQ_GPIOB, fb != 0);
    }

    /// Update an external input pin; sets GPIO interrupt flags per the configured mode.
    pub fn drive_pin(&mut self, port: u32, pin: u32, high: bool) {
        let before = self.pin_levels(port);
        let ext = if port == 0 { &mut self.pa_in } else { &mut self.pb_in };
        if high {
            *ext |= 1 << pin;
        } else {
            *ext &= !(1 << pin);
        }
        let after = self.pin_levels(port);
        self.gpio_edge(port, before, after);
    }

    fn gpio_edge(&mut self, port: u32, before: u32, after: u32) {
        // CH585 GPIO interrupts exist for PA0-15 and PB0-15 (some PB pins remapped); mode bit:
        // 0 = level, 1 = edge; polarity from OUT register (0 = low/falling, 1 = high/rising).
        if port > 1 {
            return;
        }
        let (en_off, mode_off, if_off, base) =
            if port == 0 { (0x1090, 0x1094, 0x109c, PA) } else { (0x1092, 0x1096, 0x109e, PB) };
        let en = self.reg_get(en_off, 2);
        let mode = self.reg_get(mode_off, 2);
        let pol = self.reg_get(base + 8, 2);
        let changed = before ^ after;
        let mut flags = 0;
        for p in 0..16 {
            if en >> p & 1 == 0 {
                continue;
            }
            let hi = after >> p & 1 != 0;
            let want_hi = pol >> p & 1 != 0;
            if mode >> p & 1 != 0 {
                if changed >> p & 1 != 0 && hi == want_hi {
                    flags |= 1 << p;
                }
            } else if hi == want_hi {
                flags |= 1 << p;
            }
        }
        if flags != 0 {
            let f = self.reg_get(if_off, 2) | flags;
            self.reg_set(if_off, 2, f);
        }
    }
}

impl Default for Board {
    fn default() -> Self {
        Self::new()
    }
}

impl Bus for Board {
    #[inline(always)]
    fn read(&mut self, addr: u32, size: u8) -> Result<u32, ()> {
        let s = size as usize;
        if addr >= RAM_BASE && (addr - RAM_BASE) as usize + s <= RAM_SIZE {
            let o = (addr - RAM_BASE) as usize;
            return Ok(match size {
                1 => self.ram[o] as u32,
                2 => u16::from_le_bytes([self.ram[o], self.ram[o + 1]]) as u32,
                _ => u32::from_le_bytes(self.ram[o..o + 4].try_into().unwrap()),
            });
        }
        if (addr as usize) + s <= FLASH_SIZE {
            let o = addr as usize;
            return Ok(match size {
                1 => self.flash[o] as u32,
                2 => u16::from_le_bytes([self.flash[o], self.flash[o + 1]]) as u32,
                _ => u32::from_le_bytes(self.flash[o..o + 4].try_into().unwrap()),
            });
        }
        if addr >= PERIPH_BASE && (addr - PERIPH_BASE) as usize + s <= PERIPH_SIZE {
            return Ok(self.periph_read(addr - PERIPH_BASE, size));
        }
        if (0xE000_E000..0xE000_F000).contains(&addr) {
            let lines = self.lines;
            return Ok(self.pfic.read(addr - 0xE000_E000, &lines, &[0; 8]));
        }
        if (0xE000_F000..0xE000_F100).contains(&addr) {
            return Ok(self.systick.read(addr - 0xE000_F000));
        }
        self.faults.push((addr, self.pc, false));
        Err(())
    }

    #[inline(always)]
    fn write(&mut self, addr: u32, size: u8, v: u32) -> Result<(), ()> {
        let s = size as usize;
        if addr >= RAM_BASE && (addr - RAM_BASE) as usize + s <= RAM_SIZE {
            if !self.watch.is_empty() && self.watch.iter().any(|&(a, b)| addr < b && addr + size as u32 > a) {
                eprintln!("watch: write {addr:#x} <- {v:#x} (size {size}) pc={:#x} cyc={}", self.pc, self.cycles);
            }
            let o = (addr - RAM_BASE) as usize;
            match size {
                1 => self.ram[o] = v as u8,
                2 => self.ram[o..o + 2].copy_from_slice(&(v as u16).to_le_bytes()),
                _ => self.ram[o..o + 4].copy_from_slice(&v.to_le_bytes()),
            }
            return Ok(());
        }
        if addr >= PERIPH_BASE && (addr - PERIPH_BASE) as usize + s <= PERIPH_SIZE {
            self.periph_write(addr - PERIPH_BASE, size, v);
            return Ok(());
        }
        if (0xE000_E000..0xE000_F000).contains(&addr) {
            self.pfic.write(addr - 0xE000_E000, size, v);
            return Ok(());
        }
        if (0xE000_F000..0xE000_F100).contains(&addr) {
            self.systick.write(addr - 0xE000_F000, v);
            return Ok(());
        }
        // writes to flash are ignored (flash is programmed via the flash controller)
        if (addr as usize) < FLASH_SIZE {
            self.faults.push((addr, self.pc, true));
            return Ok(());
        }
        self.faults.push((addr, self.pc, true));
        Err(())
    }

    #[inline(always)]
    fn fetch16(&mut self, addr: u32) -> Result<u16, ()> {
        if addr >= RAM_BASE && ((addr - RAM_BASE) as usize) + 2 <= RAM_SIZE {
            let o = (addr - RAM_BASE) as usize;
            return Ok(u16::from_le_bytes([self.ram[o], self.ram[o + 1]]));
        }
        if (addr as usize) + 2 <= FLASH_SIZE {
            let o = addr as usize;
            return Ok(u16::from_le_bytes([self.flash[o], self.flash[o + 1]]));
        }
        Err(())
    }
}
