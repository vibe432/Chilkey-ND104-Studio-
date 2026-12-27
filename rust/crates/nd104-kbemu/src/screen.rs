//! ND104 screen MCU (U-BEST UB32F341S, Cortex-M33) board model.
//! Memory: code/flash at 0x0 (app at 0x8000), SRAM 0x20000000, PSRAM 0x80000000,
//! UI assets (external flash, memory mapped) at 0x70000000 (+0x80000 = UI.bin).
//! Chip peripherals are undocumented: unmodelled registers are plain storage and every access is
//! logged so behaviour can be added where the firmware needs it.

use crate::arm::{Arm, Stop};
use crate::cpu::Bus;
use crate::panel::Panel;
use std::collections::BTreeMap;

/// Small fast hasher for register-address keys.
#[derive(Default, Clone, Copy)]
pub struct AddrHasher(u64);
impl std::hash::Hasher for AddrHasher {
    fn finish(&self) -> u64 { self.0 }
    fn write(&mut self, b: &[u8]) { for &x in b { self.0 = (self.0 ^ x as u64).wrapping_mul(0x100000001b3); } }
    fn write_u32(&mut self, v: u32) { self.0 = (v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 16; }
}
pub type HashMap<K, V> = std::collections::HashMap<K, V, std::hash::BuildHasherDefault<AddrHasher>>;

pub const APP_BASE: u32 = 0x8000;
const FLASH_SIZE: usize = 0x10_0000;
const SRAM_BASE: u32 = 0x2000_0000;
const SRAM_SIZE: usize = 0x8_0000;
const PSRAM_BASE: u32 = 0x8000_0000;
const PSRAM_SIZE: usize = 0x20_0000;
const XIP_BASE: u32 = 0x7000_0000;
const XIP_SIZE: usize = 0x80_0000;
pub const UI_OFFSET: u32 = 0x8_0000;

#[derive(Default, Clone)]
pub struct Access {
    pub reads: u64,
    pub writes: u64,
    pub last_pc: u32,
    pub last_val: u32,
}

pub struct ScreenBoard {
    pub flash: Vec<u8>,
    pub sram: Vec<u8>,
    pub psram: Vec<u8>,
    pub xip: Vec<u8>,
    pub regs: HashMap<u32, u32>,
    pub log: BTreeMap<u32, Access>,
    pub log_enabled: bool,
    pub pc: u32,
    pub cycles: u64,
    pub hclk: u64,
    // system control space
    pub vtor: u32,
    pub nvic_en: [u32; 16],
    pub nvic_pend: [u32; 16],
    pub nvic_prio: Vec<u8>,
    pub shpr: [u8; 12], // system handler priorities for exceptions 4..15
    pub pendsv: bool,
    pub systick_pend: bool,
    pub st_ctrl: u32,
    pub st_load: u32,
    pub st_val: u32,
    pub aircr: u32,
    pub reset_req: bool,
    pub faults: Vec<(u32, u32, bool)>,
    /// Reads per register since the last poll check.
    poll_reads: HashMap<u32, u32>,
    /// Registers detected as polled status registers: reads alternate all-ones / zero.
    pub auto_status: BTreeMap<u32, (u32, bool)>,
    /// Registers with a fixed read value (hand-modelled).
    pub fixed: HashMap<u32, u32>,
    pub panel: Panel,
    lcd_dc: bool,
    pub blits: u64,
    pub dma_xfers: u64,
    pub xip_reads: u64,
    /// Byte/halfword DATA reads from the game area of the external flash (>= 0x70400000): the real chip returns the
    /// wrong bytes for them (offset 2 reads byte 4, offset 3 byte 6...; word reads are fine), so they are garbled here
    /// too. (count, first pc, first address)
    pub xip_narrow: (u64, u32, u32),
    pub jpegs: u64,
    pub jpeg_errors: Vec<String>,
    in_dma: bool,
    /// UART0 (0x40042000) / UART1 (0x40042800): bytes waiting to be received, bytes sent.
    pub uart_rx: [std::collections::VecDeque<u8>; 2],
    pub uart_tx: [Vec<u8>; 2],
    /// Receive timeout (status +0x8 bit 21, enabled by control +0x4 bit 14, cleared by writing +0x1C bit 13): the
    /// real UART raises it when the line goes quiet after a burst, and the firmware's driver (0xC378) hands a frame to
    /// its parser on it. Without it frames only arrived once the driver's buffer filled (~2.7 s late).
    rto_armed: [bool; 2],
    rto_idle: [u64; 2],
    rto_flag: [bool; 2],
    pub rto_hits: u64,
    /// UART register reads by firmware address (who polls the UARTs): (uart, offset, pc) -> count
    pub uart_readers: BTreeMap<(usize, u32, u32), u64>,
    /// Set when the firmware erased/programmed its flash (settings).
    pub flash_dirty: bool,
    /// The 4 KB flash sectors the firmware itself erased or programmed (its saved settings): only these are kept
    /// between runs, never the program.
    pub written: std::collections::BTreeSet<usize>,
    /// End of the installed program in flash (saved settings are never put back below it).
    pub app_end: usize,
    /// Peripheral writes so far (idle-loop detection).
    pub periph_writes: u64,
}

impl ScreenBoard {
    pub fn new(mcu: &[u8], ui: &[u8]) -> Self {
        let mut b = ScreenBoard {
            flash: vec![0xff; FLASH_SIZE],
            sram: vec![0; SRAM_SIZE],
            psram: vec![0; PSRAM_SIZE],
            xip: vec![0xff; XIP_SIZE],
            regs: HashMap::default(),
            log: BTreeMap::new(),
            log_enabled: false,
            pc: 0,
            cycles: 0,
            hclk: 120_000_000,
            vtor: APP_BASE,
            nvic_en: [0; 16],
            nvic_pend: [0; 16],
            nvic_prio: vec![0; 512],
            shpr: [0; 12],
            pendsv: false,
            systick_pend: false,
            st_ctrl: 0,
            st_load: 0,
            st_val: 0,
            aircr: 0,
            reset_req: false,
            faults: vec![],
            poll_reads: HashMap::default(),
            auto_status: BTreeMap::new(),
            fixed: HashMap::default(),
            panel: Panel::default(),
            lcd_dc: false,
            blits: 0,
            dma_xfers: 0,
            xip_reads: 0,
            xip_narrow: (0, 0, 0),
            jpegs: 0,
            jpeg_errors: vec![],
            in_dma: false,
            uart_rx: Default::default(),
            uart_tx: Default::default(),
            rto_armed: [false; 2],
            rto_idle: [0; 2],
            rto_flag: [false; 2],
            rto_hits: 0,
            uart_readers: BTreeMap::new(),
            flash_dirty: false,
            written: Default::default(),
            app_end: 0,
            periph_writes: 0,
        };
        let n = mcu.len().min(FLASH_SIZE - APP_BASE as usize);
        b.app_end = APP_BASE as usize + n;
        b.flash[APP_BASE as usize..APP_BASE as usize + n].copy_from_slice(&mcu[..n]);
        let u = ui.len().min(XIP_SIZE - UI_OFFSET as usize);
        b.xip[UI_OFFSET as usize..UI_OFFSET as usize + u].copy_from_slice(&ui[..u]);
        b
    }

    fn mem(&mut self, addr: u32, size: usize) -> Option<&mut [u8]> {
        let (buf, base) = match addr {
            a if (a as usize) < FLASH_SIZE => (&mut self.flash, 0),
            a if (SRAM_BASE..SRAM_BASE + SRAM_SIZE as u32).contains(&a) => (&mut self.sram, SRAM_BASE),
            a if (PSRAM_BASE..PSRAM_BASE + PSRAM_SIZE as u32).contains(&a) => (&mut self.psram, PSRAM_BASE),
            a if (XIP_BASE..XIP_BASE + XIP_SIZE as u32).contains(&a) => {
                self.xip_reads += 1;
                (&mut self.xip, XIP_BASE)
            }
            _ => return None,
        };
        let o = (addr - base) as usize;
        buf.get_mut(o..o + size)
    }

    fn uart_of(a: u32) -> Option<(usize, u32)> {
        match a & !0x7ff {
            0x4004_2000 => Some((0, a & 0x7ff)),
            0x4004_2800 => Some((1, a & 0x7ff)),
            _ => None,
        }
    }

    fn periph_read(&mut self, a: u32, size: u8) -> u32 {
        self.periph_writes += 1; // any peripheral access counts as activity for idle detection
        if let Some((u, off)) = Self::uart_of(a) {
            { *self.uart_readers.entry((u, off & !3, self.pc)).or_default() += 1; }
            match off & !3 {
                0x0 => {
                    let b = self.uart_rx[u].pop_front();
                    if b.is_some() { self.rto_armed[u] = true; self.rto_idle[u] = 0; }
                    return b.map(|b| b as u32).unwrap_or(0x400);
                }
                // status: 22 data waiting, 21 receive timeout, 17 transmit buffer empty, 27 transmission complete
                // (sending is instant here, so the last two are always set; the driver at 0xC378 sends from its
                // TX-empty interrupt and calls its done callback on "complete" - without them it waited for its timeout)
                0x8 => return (*self.regs.get(&(a & !3)).unwrap_or(&0) & !(3 << 21))
                    | if self.uart_rx[u].is_empty() { 0 } else { 1 << 22 }
                    | if self.rto_flag[u] { 1 << 21 } else { 0 }
                    | {   // only while the driver is sending (its TX interrupts enabled): elsewhere they read as before
                        let cr = *self.regs.get(&((a & !0x7ff) + 4)).unwrap_or(&0);
                        if u == 1 { (if cr & (1 << 2) != 0 { 1 << 17 } else { 0 }) | (if cr & (1 << 6) != 0 { 1 << 27 } else { 0 }) } else { 0 }
                    },
                0xc => return (*self.regs.get(&(a & !3)).unwrap_or(&0) & !0xfe) | ((self.uart_rx[u].len().min(127) as u32) << 1),
                _ => {}
            }
        }
        let w = a & !3;
        *self.poll_reads.entry(w).or_default() += 1;
        let v = if let Some(&f) = self.fixed.get(&w) {
            f
        } else if let Some(st) = self.auto_status.get_mut(&w) {
            st.0 += 1;
            st.1 = !st.1;
            if st.1 { 0xffff_ffff } else { 0 }
        } else {
            *self.regs.get(&w).unwrap_or(&0)
        };
        let sh = 8 * (a & 3);
        let v = if size == 4 { v } else { (v >> sh) & ((1u32 << (8 * size)) - 1) };
        if self.log_enabled {
            let e = self.log.entry(w).or_default();
            e.reads += 1;
            e.last_pc = self.pc;
            e.last_val = v;
        }
        v
    }

    fn periph_write(&mut self, a: u32, size: u8, v: u32) {
        if let Some((u, 0)) = Self::uart_of(a) {
            self.uart_tx[u].push(v as u8);
            return;
        }
        if let Some((u, 0x1c)) = Self::uart_of(a) {
            if v & (1 << 13) != 0 { self.rto_flag[u] = false; }   // clear the receive timeout
        }
        match a {
            // LCD D/C pin (0 = command, 1 = data)
            0x4004_1848 => self.lcd_dc = v & 1 != 0,
            // LCD interface data register: bytes go to the panel
            0x4004_4804 => {
                if size == 1 || !self.in_dma {
                    self.panel.byte(v as u8, self.lcd_dc);
                } else {
                    self.panel.byte((v >> 8) as u8, self.lcd_dc);
                    self.panel.byte(v as u8, self.lcd_dc);
                }
                return;
            }
            // JPEG decoder: +0x04 bit0 starts a decode; +0x08 = irq enable + status (bit10 done,
            // bit13 error, write bit5 to acknowledge)
            0x4000_B004 => {
                self.regs.insert(a, v);
                if v & 1 != 0 {
                    let ok = self.jpeg_decode();
                    let st = *self.regs.get(&0x4000_B008).unwrap_or(&0) | if ok { 0x400 } else { 0x2000 };
                    self.regs.insert(0x4000_B008, st);
                }
                return;
            }
            0x4000_B008 => {
                let old = *self.regs.get(&a).unwrap_or(&0);
                let mut nv = (old & (0x400 | 0x2000)) | (v & !(0x400 | 0x2000));
                if v & 0x20 != 0 {
                    nv &= !(0x400 | 0x2000 | 0x20);
                }
                self.regs.insert(a, nv);
                return;
            }
            // DMA status/flag registers: write 1 to clear
            0x4000_080c | 0x4000_0818 | 0x4000_0824 => {
                let f = *self.regs.get(&a).unwrap_or(&0) & !v;
                self.regs.insert(a, f);
                return;
            }
            // LCD interface flags: write 1 to clear
            0x4004_4810 => {
                let f = *self.regs.get(&a).unwrap_or(&0) & !v;
                self.regs.insert(a, f);
                return;
            }
            _ => {}
        }
        let w = a & !3;
        let old = *self.regs.get(&w).unwrap_or(&0);
        let sh = 8 * (a & 3);
        let nv = if size == 4 { v } else {
            let m = ((1u64 << (8 * size)) - 1) as u32;
            (old & !(m << sh)) | ((v & m) << sh)
        };
        self.regs.insert(w, nv);
        self.periph_writes += 1;
        if self.log_enabled {
            let e = self.log.entry(w).or_default();
            e.writes += 1;
            e.last_pc = self.pc;
            e.last_val = nv;
        }
        // blitter control: start bit
        if w == 0x4000_C008 && nv & 1 != 0 {
            self.blit(nv);
            let cr = *self.regs.get(&w).unwrap_or(&0) & !1;
            self.regs.insert(w, cr);
        }
        // DMA channel control: enable bit 24
        if (0x4000_0840..0x4000_0a40).contains(&w) && (w - 0x4000_0840) % 0x40 == 0 && nv & (1 << 24) != 0 {
            self.dma_run((w - 0x4000_0840) / 0x40);
        }
    }

    /// Hardware JPEG decoder: decode the JPEG whose scan data the input pointer points into,
    /// write RGB565 pixels to the output buffer.
    fn jpeg_decode(&mut self) -> bool {
        let r = |s: &Self, o: u32| *s.regs.get(&(0x4000_B000 + o)).unwrap_or(&0);
        let inp = r(self, 0x18);
        let out = r(self, 0x1c);
        let size = r(self, 0x10);
        let (w, h) = ((size & 0xffff) + 1, (size >> 16) + 1);
        self.jpegs += 1;
        // find the SOI marker (FF D8 FF) at or before the input pointer
        let mut soi = None;
        for back in 0..0x40000u32 {
            let a = inp.wrapping_sub(back);
            if self.read(a, 1).unwrap_or(0) == 0xff && self.read(a + 1, 1).unwrap_or(0) == 0xd8 && self.read(a + 2, 1).unwrap_or(0) == 0xff {
                soi = Some(a);
                break;
            }
        }
        let Some(start) = soi else {
            self.jpeg_errors.push(format!("no JPEG header before {inp:#x}"));
            return false;
        };
        let max = 0x80000u32;
        let data: Vec<u8> = (0..max).map_while(|i| self.read(start + i, 1).ok().map(|v| v as u8)).collect();
        let opts = zune_jpeg::zune_core::options::DecoderOptions::default().jpeg_set_out_colorspace(zune_jpeg::zune_core::colorspace::ColorSpace::RGB);
        let mut dec = zune_jpeg::JpegDecoder::new_with_options(zune_jpeg::zune_core::bytestream::ZCursor::new(&data[..]), opts);
        let pix = match dec.decode() {
            Ok(p) => p,
            Err(e) => {
                self.jpeg_errors.push(format!("decode failed at {start:#x}: {e:?}"));
                return false;
            }
        };
        let (iw, ih) = dec.dimensions().unwrap_or((w as usize, h as usize));
        for y in 0..(h as usize).min(ih) {
            for x in 0..(w as usize).min(iw) {
                let i = (y * iw + x) * 3;
                let (rr, gg, bb) = (pix[i] as u32, pix[i + 1] as u32, pix[i + 2] as u32);
                let c = ((rr >> 3) << 11) | ((gg >> 2) << 5) | (bb >> 3);
                let _ = self.write(out + ((y * w as usize + x) * 2) as u32, 2, c);
            }
        }
        true
    }


    /// DMA channel transfer, performed instantly.
    fn dma_run(&mut self, ch: u32) {
        let base = 0x4000_0840 + ch * 0x40;
        let ctrl = *self.regs.get(&base).unwrap_or(&0);
        let cfg = *self.regs.get(&(base + 4)).unwrap_or(&0);
        let dst = *self.regs.get(&(base + 8)).unwrap_or(&0);
        let src = *self.regs.get(&(base + 0x1c)).unwrap_or(&0);
        let count = (ctrl & 0x00ff_ffff) + 1;
        let sw = 1u32 << ((cfg >> 10) & 3);
        let dw = 1u32 << ((cfg >> 2) & 3);
        let (sinc, dinc) = (cfg & 0x100 != 0, cfg & 1 != 0);
        self.in_dma = true;
        for i in 0..count {
            let v = self.read(src + if sinc { i * sw } else { 0 }, sw as u8).unwrap_or(0);
            let _ = self.write(dst + if dinc { i * dw } else { 0 }, dw as u8, v);
        }
        self.in_dma = false;
        self.regs.insert(base, ctrl & !(1 << 24));
        self.dma_xfers += 1;
        if std::env::var("SCR_DMA_LOG").is_ok() {      // (debugging the panel transfers)
            let nz = (0..count.min(60000)).filter(|i| self.read(src + i * sw, sw as u8).unwrap_or(0) != 0).count();
            eprintln!("dma ch{ch} src={src:#x} dst={dst:#x} count={count} cfg={cfg:#x} sw={sw} dw={dw} nonzero={nz}");
        }
        let st = *self.regs.get(&0x4000_080c).unwrap_or(&0) | (1 << ch);
        self.regs.insert(0x4000_080c, st);
        if (0x4004_4800..0x4004_4900).contains(&dst) {
            let f = *self.regs.get(&0x4004_4810).unwrap_or(&0) | 0x200 | 0x8;
            self.regs.insert(0x4004_4810, f);
        }
    }

    fn px_get(&mut self, a: u32, fmt: u32) -> (u8, u8, u8, u8) {
        match fmt & 0xf {
            0 => { let v = self.read(a, 4).unwrap_or(0); ((v >> 16) as u8, (v >> 8) as u8, v as u8, (v >> 24) as u8) }
            1 => { let b = self.read(a, 1).unwrap_or(0) as u8; let g = self.read(a + 1, 1).unwrap_or(0) as u8; let r = self.read(a + 2, 1).unwrap_or(0) as u8; (r, g, b, 255) }
            _ => { let c = self.read(a, 2).unwrap_or(0); ((((c >> 11) & 0x1f) << 3) as u8, (((c >> 5) & 0x3f) << 2) as u8, ((c & 0x1f) << 3) as u8, 255) }
        }
    }
    fn px_bytes(fmt: u32) -> u32 { match fmt & 0xf { 0 => 4, 1 => 3, _ => 2 } }

    /// 2D blitter (0x4000C008): mode 0 copy, 1 copy+convert, 2 blend, 3 fill.
    fn blit(&mut self, cr: u32) {
        let r = |s: &Self, o: u32| *s.regs.get(&(0x4000_C008 + o)).unwrap_or(&0);
        let mode = (cr >> 8) & 3;
        let (fga, fgo, fgf) = (r(self, 0x08), r(self, 0x0c), r(self, 0x10));
        let (bga, bgo, bgf) = (r(self, 0x18), r(self, 0x1c), r(self, 0x20));
        let (oa, oo, of) = (r(self, 0x28), r(self, 0x2c), r(self, 0x30));
        let color = r(self, 0x34);
        let size = r(self, 0x38);
        let (w, h) = ((size >> 16) + 1, (size & 0xffff) + 1);
        let (fb, bb, ob) = (Self::px_bytes(fgf), Self::px_bytes(bgf), Self::px_bytes(of));
        self.blits += 1;
        for y in 0..h {
            for x in 0..w {
                let out = oa + (y * (w + oo) + x) * ob;
                let px = match mode {
                    3 => { let c = color & 0xffff; ((((c >> 11) & 0x1f) << 3) as u8, (((c >> 5) & 0x3f) << 2) as u8, ((c & 0x1f) << 3) as u8) }
                    0 | 1 => { let p = self.px_get(fga + (y * (w + fgo) + x) * fb, fgf); (p.0, p.1, p.2) }
                    _ => {
                        let f = self.px_get(fga + (y * (w + fgo) + x) * fb, fgf);
                        let b = self.px_get(bga + (y * (w + bgo) + x) * bb, bgf);
                        let ga = fgf >> 24;
                        let a = match (fgf >> 16) & 3 { 1 => ga, 2 => (f.3 as u32 * ga) / 255, _ => f.3 as u32 } as u32;
                        let a = if (fgf >> 8) & 3 == 2 && (fgf >> 16) & 3 == 0 { ga } else { a };
                        let mix = |fc: u8, bc: u8| ((fc as u32 * a + bc as u32 * (255 - a)) / 255) as u8;
                        (mix(f.0, b.0), mix(f.1, b.1), mix(f.2, b.2))
                    }
                };
                let v = match of & 0xf {
                    0 => 0xff00_0000 | ((px.0 as u32) << 16) | ((px.1 as u32) << 8) | px.2 as u32,
                    _ => (((px.0 as u32) >> 3) << 11) | (((px.1 as u32) >> 2) << 5) | ((px.2 as u32) >> 3),
                };
                let _ = self.write(out, ob.min(4) as u8, v);
            }
        }
    }

    // ---- System Control Space (NVIC, SCB, SysTick) ----
    fn scs_read(&mut self, a: u32) -> u32 {
        match a {
            0xE000_E010 => {
                let v = self.st_ctrl;
                self.st_ctrl &= !(1 << 16); // COUNTFLAG clears on read
                v
            }
            0xE000_E014 => self.st_load,
            0xE000_E018 => self.st_val,
            0xE000_E01C => 0x4000_0000 | (self.hclk / 100) as u32, // CALIB: no ref, 10 ms
            0xE000_E100..=0xE000_E13F => self.nvic_en[((a - 0xE000_E100) / 4) as usize],
            0xE000_E180..=0xE000_E1BF => self.nvic_en[((a - 0xE000_E180) / 4) as usize],
            0xE000_E200..=0xE000_E23F => self.nvic_pend[((a - 0xE000_E200) / 4) as usize],
            0xE000_E280..=0xE000_E2BF => self.nvic_pend[((a - 0xE000_E280) / 4) as usize],
            0xE000_E400..=0xE000_E5FF => {
                let i = (a - 0xE000_E400) as usize;
                u32::from_le_bytes([self.nvic_prio[i], self.nvic_prio[i + 1], self.nvic_prio[i + 2], self.nvic_prio[i + 3]])
            }
            0xE000_ED00 => 0x410F_D210, // CPUID: Cortex-M33
            0xE000_ED04 => ((self.pendsv as u32) << 28) | ((self.systick_pend as u32) << 26),
            0xE000_ED08 => self.vtor,
            0xE000_ED0C => 0xFA05_0000 | (self.aircr & 0x700),
            0xE000_ED18..=0xE000_ED23 => {
                let i = (a - 0xE000_ED18) as usize;
                u32::from_le_bytes([self.shpr[i], self.shpr[i + 1], self.shpr[i + 2], self.shpr[i + 3]])
            }
            _ => *self.regs.get(&a).unwrap_or(&0),
        }
    }

    fn scs_write(&mut self, addr: u32, size: u8, v: u32) {
        // byte-addressed arrays (priorities) use the exact address; other registers are words
        let a = if (0xE000_E400..0xE000_E600).contains(&addr) || (0xE000_ED18..0xE000_ED24).contains(&addr) { addr } else { addr & !3 };
        let v = if a != addr { v << (8 * (addr & 3)) } else { v };
        match a {
            0xE000_E010 => self.st_ctrl = (self.st_ctrl & (1 << 16)) | (v & 7),
            0xE000_E014 => self.st_load = v & 0xff_ffff,
            0xE000_E018 => {
                self.st_val = 0;
                self.st_ctrl &= !(1 << 16);
            }
            0xE000_E100..=0xE000_E13F => self.nvic_en[((a - 0xE000_E100) / 4) as usize] |= v,
            0xE000_E180..=0xE000_E1BF => self.nvic_en[((a - 0xE000_E180) / 4) as usize] &= !v,
            0xE000_E200..=0xE000_E23F => self.nvic_pend[((a - 0xE000_E200) / 4) as usize] |= v,
            0xE000_E280..=0xE000_E2BF => self.nvic_pend[((a - 0xE000_E280) / 4) as usize] &= !v,
            0xE000_E400..=0xE000_E5FF => {
                let i = (a - 0xE000_E400) as usize;
                for k in 0..size as usize {
                    self.nvic_prio[i + k] = (v >> (8 * k)) as u8;
                }
            }
            0xE000_ED04 => {
                if v & (1 << 28) != 0 { self.pendsv = true; }
                if v & (1 << 27) != 0 { self.pendsv = false; }
                if v & (1 << 26) != 0 { self.systick_pend = true; }
                if v & (1 << 25) != 0 { self.systick_pend = false; }
            }
            0xE000_ED08 => self.vtor = v & !0x7f,
            0xE000_ED0C => {
                if v >> 16 == 0x05FA {
                    self.aircr = v & 0x700;
                    if v & 4 != 0 {
                        self.reset_req = true;
                    }
                }
            }
            0xE000_ED18..=0xE000_ED23 => {
                let i = (a - 0xE000_ED18) as usize;
                for k in 0..size as usize {
                    self.shpr[i + k] = (v >> (8 * k)) as u8;
                }
            }
            _ => {
                self.regs.insert(a, v);
            }
        }
    }

    /// Called periodically: registers read very often without being written are status polls.
    pub fn detect_polls(&mut self, window_instr: u64) {
        let thr = (window_instr / 20) as u32;
        let hot: Vec<u32> = self.poll_reads.iter().filter(|(_, &n)| n > thr).map(|(&a, _)| a).collect();
        for a in hot {
            if !self.fixed.contains_key(&a) && !self.auto_status.contains_key(&a) {
                self.auto_status.insert(a, (0, false));
            }
        }
        self.poll_reads.clear();
    }

    pub fn tick(&mut self, cycles: u64) {
        self.cycles += cycles;
        let lcd = *self.regs.get(&0x4004_4810).unwrap_or(&0) & *self.regs.get(&0x4004_480c).unwrap_or(&0);
        if lcd != 0 {
            self.raise_irq(17);
        }
        if *self.regs.get(&0x4000_080c).unwrap_or(&0) != 0 {
            self.raise_irq(4); // DMA transfer complete
        }
        for u in 0..2 {
            if !self.uart_rx[u].is_empty() {
                self.raise_irq(u as u32);
                self.rto_idle[u] = 0;
            } else if self.rto_armed[u] {
                // ~0.5 ms of a quiet line after the last byte was read (a few character times)
                self.rto_idle[u] += cycles;
                if self.rto_idle[u] >= 60_000 { self.rto_armed[u] = false; self.rto_flag[u] = true; self.rto_hits += 1; }
            }
            let base = if u == 0 { 0x4004_2000 } else { 0x4004_2800 };
            let cr = *self.regs.get(&(base + 4)).unwrap_or(&0);
            if self.rto_flag[u] && cr & (1 << 14) != 0 {
                self.raise_irq(u as u32);
            }
            // transmit interrupts enabled (bit 2 TX empty, bit 6 TX complete): both conditions are always true here
            // (UART1 only: the keyboard link's driver clears them; UART0's handler does nothing until its driver is set up)
            if u == 1 && cr & ((1 << 2) | (1 << 6)) != 0 {
                self.raise_irq(u as u32);
            }
        }
        if *self.regs.get(&0x4000_B008).unwrap_or(&0) & 0x2400 != 0 {
            self.raise_irq(75); // JPEG done / error
        }
        if self.st_ctrl & 1 != 0 && self.st_load > 0 {
            let period = self.st_load as u64 + 1;
            let mut val = self.st_val as u64;
            if val == 0 {
                val = period;
            }
            if cycles >= val {
                let rem = (cycles - val) % period;
                val = period - rem;
                self.st_ctrl |= 1 << 16;
                if self.st_ctrl & 2 != 0 {
                    self.systick_pend = true;
                }
            } else {
                val -= cycles;
            }
            self.st_val = val as u32;
        }
    }

    pub fn cycles_to_event(&self) -> u64 {
        if self.st_ctrl & 3 == 3 && self.st_load > 0 {
            (if self.st_val == 0 { self.st_load as u64 + 1 } else { self.st_val as u64 }).max(1)
        } else {
            100_000
        }
    }

    /// Priority of an exception (lower = more urgent).
    pub fn prio(&self, exc: u32) -> i32 {
        match exc {
            2 => -2,
            3 => -1,
            4..=15 => self.shpr[(exc - 4) as usize] as i32,
            _ => self.nvic_prio[(exc - 16) as usize] as i32,
        }
    }

    pub fn raise_irq(&mut self, irq: u32) {
        self.nvic_pend[(irq / 32) as usize] |= 1 << (irq % 32);
    }
}

impl ScreenBoard {
    /// Backlight level 0.0..1.0 as the firmware drives it: the backlight pin's function
    /// (0x400A0010 bits 4-7: 1 = PWM, otherwise plain GPIO driven by 0x40040844) and
    /// the PWM duty (period 0x400461A0, compare 0x400461A4; unconfigured = full).
    pub fn backlight(&self) -> f32 {
        let g = |a: u32| *self.regs.get(&a).unwrap_or(&0);
        if (g(0x400a_0010) >> 4) & 0xf != 1 {
            // plain GPIO: the pin level register at 0x40040844 (0 = lit at boot, 1 = "screen close")
            return if g(0x4004_0844) & 1 != 0 { 0.0 } else { 1.0 };
        }
        let per = g(0x4004_61a0);
        if per == 0 {
            return 1.0;
        }
        ((g(0x4004_61a4) as f32 + 1.0) / (per as f32 + 1.0)).clamp(0.0, 1.0)
    }
}

impl crate::cpu::FastMem for ScreenBoard {
    #[inline(always)]
    fn fast_mem(&mut self, a: u32, len: u32, write: bool) -> Option<&mut [u8]> {
        let (buf, o) = if a.wrapping_sub(SRAM_BASE) < SRAM_SIZE as u32 {
            (&mut self.sram, a.wrapping_sub(SRAM_BASE) as usize)
        } else if a.wrapping_sub(PSRAM_BASE) < PSRAM_SIZE as u32 {
            (&mut self.psram, a.wrapping_sub(PSRAM_BASE) as usize)
        } else if !write && (a as usize) < FLASH_SIZE {
            (&mut self.flash, a as usize)
        } else {
            return None;
        };
        buf.get_mut(o..o + len as usize)
    }
}

impl Bus for ScreenBoard {
    #[inline(always)]
    fn fetch16(&mut self, a: u32) -> Result<u16, ()> {
        let o = a as usize;
        if o + 1 < FLASH_SIZE {
            return Ok(u16::from_le_bytes([self.flash[o], self.flash[o + 1]]));
        }
        if a >= SRAM_BASE && ((a - SRAM_BASE) as usize) + 1 < SRAM_SIZE {
            let o = (a - SRAM_BASE) as usize;
            return Ok(u16::from_le_bytes([self.sram[o], self.sram[o + 1]]));
        }
        if a.wrapping_sub(XIP_BASE) < XIP_SIZE as u32 - 1 {   // instruction fetches from the external flash are fine
            let o = (a - XIP_BASE) as usize;
            self.xip_reads += 1;
            return Ok(u16::from_le_bytes([self.xip[o], self.xip[o + 1]]));
        }
        self.read(a, 2).map(|v| v as u16)
    }
    #[inline(always)]
    fn read(&mut self, a: u32, size: u8) -> Result<u32, ()> {
        // fast paths: SRAM, PSRAM, flash
        let (buf, o) = if a.wrapping_sub(SRAM_BASE) < SRAM_SIZE as u32 {
            (&self.sram, a.wrapping_sub(SRAM_BASE) as usize)
        } else if a.wrapping_sub(PSRAM_BASE) < PSRAM_SIZE as u32 {
            (&self.psram, a.wrapping_sub(PSRAM_BASE) as usize)
        } else if (a as usize) < FLASH_SIZE {
            (&self.flash, a as usize)
        } else {
            (&self.sram, usize::MAX)
        };
        if o != usize::MAX && o + 4 <= buf.len() {
            let b = &buf[o..o + 4];
            return Ok(match size {
                1 => b[0] as u32,
                2 => u16::from_le_bytes([b[0], b[1]]) as u32,
                _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            });
        }
        if size < 4 && (0x7040_0000..XIP_BASE + XIP_SIZE as u32 - 8).contains(&a) {
            // the real chip's quirk: a narrow data read takes its bytes from (a & !3) + (a & 1) + 2 * (a & 2)
            if self.xip_narrow.0 == 0 { self.xip_narrow.1 = self.pc; self.xip_narrow.2 = a; }
            self.xip_narrow.0 += 1;
            let q = |a: u32| ((a & !3) + (a & 1) + 2 * (a & 2) - XIP_BASE) as usize;
            let b0 = self.xip[q(a)] as u32;
            return Ok(if size == 1 { b0 } else { b0 | (self.xip[q(a + 1)] as u32) << 8 });
        }
        if let Some(m) = self.mem(a, size as usize) {
            return Ok(match size {
                1 => m[0] as u32,
                2 => u16::from_le_bytes([m[0], m[1]]) as u32,
                _ => u32::from_le_bytes([m[0], m[1], m[2], m[3]]),
            });
        }
        if (0x4000_0000..0x6000_0000).contains(&a) || (0x8800_0000..0xE000_0000).contains(&a) {
            return Ok(self.periph_read(a, size));
        }
        if (0xE000_0000..0xE010_0000).contains(&a) {
            let w = self.scs_read(a & !3);
            return Ok(if size == 4 { w } else { (w >> (8 * (a & 3))) & ((1u32 << (8 * size)) - 1) });
        }
        self.faults.push((a, self.pc, false));
        Err(())
    }
    #[inline(always)]
    fn write(&mut self, a: u32, size: u8, v: u32) -> Result<(), ()> {
        let (buf, o) = if a.wrapping_sub(SRAM_BASE) < SRAM_SIZE as u32 {
            (&mut self.sram, a.wrapping_sub(SRAM_BASE) as usize)
        } else if a.wrapping_sub(PSRAM_BASE) < PSRAM_SIZE as u32 {
            (&mut self.psram, a.wrapping_sub(PSRAM_BASE) as usize)
        } else {
            (&mut self.sram, usize::MAX)
        };
        if o != usize::MAX && o + 4 <= buf.len() {
            let b = v.to_le_bytes();
            match size {
                1 => buf[o] = b[0],
                2 => buf[o..o + 2].copy_from_slice(&b[..2]),
                _ => buf[o..o + 4].copy_from_slice(&b),
            }
            return Ok(());
        }
        if (a as usize) < FLASH_SIZE {
            self.faults.push((a, self.pc, true));
            return Ok(()); // flash is not writable by plain stores
        }
        if let Some(m) = self.mem(a, size as usize) {
            m.copy_from_slice(&v.to_le_bytes()[..size as usize]);
            return Ok(());
        }
        if (0x4000_0000..0x6000_0000).contains(&a) || (0x8800_0000..0xE000_0000).contains(&a) {
            self.periph_write(a, size, v);
            return Ok(());
        }
        if (0xE000_0000..0xE010_0000).contains(&a) {
            self.scs_write(a, size, v);
            return Ok(());
        }
        self.faults.push((a, self.pc, true));
        Err(())
    }
}

pub struct Screen {
    pub cpu: Arm,
    pub board: ScreenBoard,
    pub halted: Option<String>,
    active: Vec<u32>,
    pub recent: [u32; 64],
    rpos: usize,
    pub calls: Vec<(u32, u32)>,
    cpos: usize,
    pub breakpoints: Vec<u32>,
    /// Calls into the (absent) mask ROM: (pc, r0, r1).
    pub rom_calls: Vec<(u32, u32, u32)>,
    /// How many times each exception was taken.
    pub exc_count: BTreeMap<u32, u64>,
    /// Firmware log lines captured by hooking its printf-style logger.
    pub log_lines: Vec<String>,
    pub log_fn: u32,
    // tight-loop (idle) detection
    loop_pc: u32,
    loop_count: u32,
    loop_writes: u64,
    pub idle_skips: u64,
    pub skip_pcs: BTreeMap<u32, u64>,
    loop_regs: [u32; 16],
    /// Idle-thread loop heads (stock + patched ND104 screen firmware).
    pub idle_pcs: Vec<u32>,
    /// Optional per-PC instruction counts (profiling).
    pub prof: Option<std::collections::HashMap<u32, u64>>,
    /// Record call history (debug tools only).
    pub track_calls: bool,
    /// Clock cycles charged per instruction, in 1/16ths (16 = exact). Raised to keep emulated
    /// time in step with the wall clock when the host cannot run 120 M instructions/s.
    pub cycle_scale: u64,
    since_poll: u64,
    /// Native shortcuts found by signature: memmove entry, TLSF heap check entry.
    pub hle_memmove: u32,
    pub hle_heapcheck: u32,
    pub hle_objtree: u32,
    heapcheck_calls: u64,
    heapcheck_last: u32,
    heapcheck_ret: u32,
    pub hle_hits: u64,
    pub dcache: crate::armfast::DCache,
    pub use_dcache: bool,
    pub slowprof: Option<std::collections::HashMap<u32, u64>>,
    pub no_idle: bool,
    /// System resets so far.
    pub resets: u32,
}

/// Saved-settings file format: "NDS2", then per sector the address (u32 LE) and its 4096 bytes.
const SETTINGS_MAGIC: &[u8; 4] = b"NDS2";

impl Screen {
    /// The firmware's saved settings to persist between runs: only the sectors it erased/programmed itself.
    /// (The old format saved all of flash 0x60000..0x80000 and put it back on every start, which overwrote the
    /// program when a bigger custom firmware reached that far.)
    pub fn settings(&self) -> Vec<u8> {
        let mut out = SETTINGS_MAGIC.to_vec();
        for &a in &self.board.written {
            if a + 4096 <= self.board.flash.len() && a >= self.board.app_end {
                out.extend_from_slice(&(a as u32).to_le_bytes());
                out.extend_from_slice(&self.board.flash[a..a + 4096]);
            }
        }
        out
    }
    /// Put saved settings back: sectors beyond the installed program only; an old-format file is ignored.
    pub fn load_settings(&mut self, d: &[u8]) {
        if d.len() < 4 || &d[..4] != SETTINGS_MAGIC { return; }
        let mut o = 4;
        while o + 4 + 4096 <= d.len() {
            let a = u32::from_le_bytes(d[o..o + 4].try_into().unwrap()) as usize;
            if a % 4096 == 0 && a >= self.board.app_end && a + 4096 <= self.board.flash.len() {
                self.board.flash[a..a + 4096].copy_from_slice(&d[o + 4..o + 4 + 4096]);
                self.board.written.insert(a);
            }
            o += 4 + 4096;
        }
    }

    fn cstr(&mut self, a: u32) -> String {
        let mut v = vec![];
        for i in 0..200 {
            let b = self.board.read(a + i, 1).unwrap_or(0) as u8;
            if b == 0 { break; }
            v.push(b);
        }
        String::from_utf8_lossy(&v).to_string()
    }

    /// Format a printf call: fmt in r1, args r2, r3, then the stack.
    fn capture_log(&mut self) {
        let fmt = self.cstr(self.cpu.r[1]);
        let mut args = vec![self.cpu.r[2], self.cpu.r[3]];
        for i in 0..6 {
            args.push(self.board.read(self.cpu.r[13] + 4 * i, 4).unwrap_or(0));
        }
        let mut out = String::new();
        let mut it = args.into_iter();
        let mut ch = fmt.chars().peekable();
        while let Some(c) = ch.next() {
            if c != '%' { out.push(c); continue; }
            let mut spec = String::new();
            while let Some(&n) = ch.peek() {
                ch.next();
                if n.is_ascii_alphabetic() || n == '%' { spec.push(n); break; }
                spec.push(n);
            }
            let conv = spec.chars().last().unwrap_or('d');
            let v = if conv == '%' { 0 } else { it.next().unwrap_or(0) };
            match conv {
                'd' | 'i' => out.push_str(&(v as i32).to_string()),
                'u' => out.push_str(&v.to_string()),
                'x' | 'X' | 'p' => out.push_str(&format!("{v:x}")),
                'c' => out.push(v as u8 as char),
                's' => { let st = self.cstr(v); out.push_str(&st); }
                'f' => out.push_str("<f>"),
                '%' => out.push('%'),
                _ => out.push_str(&format!("<{spec}:{v:x}>")),
            }
        }
        let line = if std::env::var("SCR_LOG_PC").is_ok() { format!("{} (from {:#x})", out.trim_end(), self.cpu.r[14] & !1) } else { out.trim_end().to_string() };
        if self.log_lines.len() < 5000 {
            self.log_lines.push(line);
        }
    }

    pub fn peek(&mut self, a: u32, n: u32) -> Vec<u8> {
        (0..n).map(|i| self.board.read(a + i, 1).unwrap_or(0) as u8).collect()
    }

    pub fn new(mcu: &[u8], ui: &[u8]) -> Self {
        let mut board = ScreenBoard::new(mcu, ui);
        let mut cpu = Arm::new();
        cpu.reset(&mut board, APP_BASE);
        let mut sc = Screen { cpu, board, halted: None, active: vec![], recent: [0; 64], rpos: 0, calls: vec![(0, 0); 256], cpos: 0, breakpoints: vec![], rom_calls: vec![], exc_count: BTreeMap::new(), log_lines: vec![], log_fn: 0xb018, loop_pc: 0, loop_count: 0, loop_writes: 0, idle_skips: 0, skip_pcs: BTreeMap::new(), loop_regs: [0; 16], idle_pcs: vec![0x3cf66], prof: None, track_calls: false, cycle_scale: 16, since_poll: 0, hle_memmove: u32::MAX, hle_heapcheck: u32::MAX, hle_objtree: u32::MAX, heapcheck_calls: 0, heapcheck_last: 0, hle_hits: 0, heapcheck_ret: u32::MAX, dcache: crate::armfast::DCache::new(FLASH_SIZE), use_dcache: std::env::var("SCR_NO_DCACHE").is_err(), slowprof: None, no_idle: std::env::var("SCR_NO_IDLE").is_ok(), resets: 0 };
        if std::env::var("SCR_NO_HLE").is_err() {
            sc.find_hle();
        }
        sc
    }

    fn exec_prio(&self) -> i32 {
        let mut p = 256;
        for &e in &self.active {
            p = p.min(self.board.prio(e));
        }
        if self.cpu.primask {
            p = p.min(0);
        }
        if self.cpu.basepri != 0 {
            p = p.min(self.cpu.basepri as i32);
        }
        p
    }

    fn pending(&self) -> Option<(u32, i32)> {
        let mut best: Option<(u32, i32)> = None;
        let cand = |e: u32, b: &ScreenBoard, best: &mut Option<(u32, i32)>| {
            let p = b.prio(e);
            if best.map_or(true, |(_, bp)| p < bp) {
                *best = Some((e, p));
            }
        };
        if self.board.systick_pend {
            cand(15, &self.board, &mut best);
        }
        if self.board.pendsv {
            cand(14, &self.board, &mut best);
        }
        for w in 0..16 {
            let mut m = self.board.nvic_pend[w] & self.board.nvic_en[w];
            while m != 0 {
                let b = m.trailing_zeros();
                m &= m - 1;
                cand(16 + w as u32 * 32 + b, &self.board, &mut best);
            }
        }
        best
    }

    fn take(&mut self, exc: u32) -> Result<(), Stop> {
        match exc {
            14 => self.board.pendsv = false,
            15 => self.board.systick_pend = false,
            n if n >= 16 => {
                let i = n - 16;
                self.board.nvic_pend[(i / 32) as usize] &= !(1 << (i % 32));
            }
            _ => {}
        }
        let vtor = self.board.vtor;
        self.cpu.exception_entry(&mut self.board, exc, vtor)?;
        self.active.push(exc);
        *self.exc_count.entry(exc).or_default() += 1;
        Ok(())
    }

    fn check_irq(&mut self) {
        if let Some((e, p)) = self.pending() {
            self.cpu.sleeping = false;
            if p < self.exec_prio() {
                if let Err(s) = self.take(e) {
                    self.halted = Some(s.0);
                }
            }
        }
    }

    /// Fast path: no debugging aids (breakpoints, profiling, call history). Falls back to
    /// `run_slow` for anything unusual (sleep, ROM calls, the log hook).
    pub fn run(&mut self, max: u64) -> u64 {
        if !self.breakpoints.is_empty() || self.track_calls {
            return self.run_slow(max);
        }
        let mut n = 0u64;
        let mut batch = 0u64;
        let scale = self.cycle_scale;
        while n < max && self.halted.is_none() {
            let pc = self.cpu.r[15];
            if self.cpu.sleeping || pc == self.log_fn || pc >= 0x1100_0000 && pc < 0x1200_0000 {
                if batch > 0 {
                    self.board.tick((batch * scale) >> 4);
                    batch = 0;
                }
                n += self.run_slow(1);
                continue;
            }
            if let Some(h) = self.prof.as_mut() {
                *h.entry(pc).or_default() += 1;
            }
            if pc == self.hle_memmove || pc == self.hle_heapcheck || pc == self.heapcheck_ret || pc == self.hle_objtree {
                if self.hle(pc, &mut batch) {
                    n += 1;
                    continue;
                }
            }
            self.board.pc = pc;
            if self.use_dcache && self.cpu.step_fast(&mut self.board, &mut self.dcache) {
                // ran from the decode cache
            } else {
            if let Some(h) = self.slowprof.as_mut() {
                let h1 = self.board.fetch16(pc).unwrap_or(0) as u32;
                let wide = matches!(h1 >> 11, 0b11101 | 0b11110 | 0b11111);
                let key = if wide { (h1 << 16) | self.board.fetch16(pc + 2).unwrap_or(0) as u32 } else { h1 };
                *h.entry(key).or_default() += 1;
            }
            match self.cpu.step(&mut self.board) {
                Ok(None) => {}
                Ok(Some(done)) => {
                    if let Some(i) = self.active.iter().rposition(|&e| e == done) {
                        self.active.remove(i);
                    }
                }
                Err(s) => {
                    self.recent[self.rpos] = pc;
                    self.rpos = (self.rpos + 1) & 63;
                    self.halted = Some(s.0);
                    break;
                }
            }
            }
            if let Some(e) = self.cpu.raise.take() {
                if let Err(s) = self.take(e) {
                    self.halted = Some(s.0);
                }
            }
            let npc = self.cpu.r[15];
            if npc < pc {
                self.recent[self.rpos] = pc;
                self.rpos = (self.rpos + 1) & 63;
                // wait-loop detection: the RTOS idle thread, or a tiny spin loop (<= 3 instructions)
                if !self.no_idle && (pc - npc <= 6 || self.idle_pcs.contains(&npc)) {
                    self.idle_check(pc, npc);
                }
            }
            n += 1;
            batch += 1;
            if batch >= 64 {
                self.board.tick((batch * scale) >> 4);
                batch = 0;
                self.check_irq();
                if self.board.reset_req {
                    self.system_reset();
                }
                self.since_poll += 64;
                if self.since_poll >= 200_000 {
                    self.board.detect_polls(self.since_poll);
                    self.since_poll = 0;
                }
            }
        }
        if batch > 0 {
            self.board.tick((batch * scale) >> 4);
            self.check_irq();
        }
        n
    }

    /// System reset requested by the firmware (AIRCR SYSRESETREQ): restart the chip like the
    /// hardware does. Flash (incl. saved settings) and the UI assets stay; the LCD panel keeps
    /// its picture until the firmware redraws it. Both RAMs keep their contents too: the firmware leaves itself a
    /// "waking up" mark at 0x20000004 before the reset that ends a sleep, and shows the saved page when it finds it.
    pub fn system_reset(&mut self) {
        let mut b = ScreenBoard::new(&[], &[]);
        b.flash = std::mem::take(&mut self.board.flash);
        b.sram = std::mem::take(&mut self.board.sram);
        b.psram = std::mem::take(&mut self.board.psram);
        b.xip = std::mem::take(&mut self.board.xip);
        b.panel = std::mem::take(&mut self.board.panel);
        b.uart_tx = std::mem::take(&mut self.board.uart_tx);
        b.cycles = self.board.cycles;
        b.log_enabled = self.board.log_enabled;
        self.board = b;
        self.cpu = Arm::new();
        self.cpu.reset(&mut self.board, APP_BASE);
        self.active.clear();
        self.resets += 1;
        self.log_lines.push("[emulator] screen MCU restarted (system reset)".into());
    }

    /// Real-time pacing: call every ~100 ms of wall time with whether emulated time is behind.
    /// Behind = charge more cycles per instruction (a slower-clocked chip); ahead = go back
    /// toward the real 120 MHz.
    pub fn adapt_clock(&mut self, behind: bool) {
        self.cycle_scale = if behind { (self.cycle_scale + 1).min(24 * 16) } else { self.cycle_scale.saturating_sub(1).max(16) };
    }
    /// Effective CPU clock in MHz under the current pacing.
    pub fn effective_mhz(&self) -> f64 {
        120.0 * 16.0 / self.cycle_scale as f64
    }

    /// Result of the last real heap check (0 = heap consistent).
    pub fn heapcheck_result(&self) -> u32 {
        self.heapcheck_last
    }

    /// Find the library routines that are run natively (by their code bytes, so rebuilt
    /// firmware works too).
    pub fn find_hle(&mut self) {
        const MEMMOVE: [u8; 24] = [0x10, 0xb5, 0x43, 0x1a, 0x93, 0x42, 0x09, 0xd2, 0x83, 0x18, 0x88, 0x18, 0x03, 0xe0, 0x10, 0xf8, 0x01, 0x1d, 0x03, 0xf8, 0x01, 0x1d, 0x52, 0x1e];
        let f = &self.board.flash;
        let find = |sig: &[u8]| f.windows(sig.len()).position(|w| w == sig).map(|p| p as u32).unwrap_or(u32::MAX);
        self.hle_memmove = find(&MEMMOVE);
        // TLSF heap check: signature taken from the stock build, located the same way
        let hc: Vec<u8> = [0xe92d4ff0u32].iter().flat_map(|_| [0x2d, 0xe9, 0xf0, 0x4f, 0x85, 0xb0, 0x04, 0x46, 0x14, 0x30, 0x04, 0xf1, 0x4c, 0x0b, 0x4f, 0xf0, 0x00, 0x08, 0x01, 0x23, 0x00, 0x27, 0x02, 0x90, 0x03, 0xfa, 0x08, 0xf9]).collect();
        self.hle_heapcheck = find(&hc);
        // LVGL object-tree search (is `target` anywhere below `obj`?), used by its object asserts
        const OBJTREE: [u8; 32] = [0x2d, 0xe9, 0xf0, 0x41, 0x80, 0x68, 0x0c, 0x46, 0x00, 0x28, 0x14, 0xbf, 0x45, 0x68, 0x00, 0x25, 0x00, 0x2d, 0x2e, 0x46, 0x18, 0xbf, 0x01, 0x26, 0x13, 0xd0, 0xd0, 0xf8, 0x00, 0x80, 0x00, 0x27];
        self.hle_objtree = self.board.flash.windows(32).position(|w| w == OBJTREE).map(|p| p as u32).unwrap_or(u32::MAX);
    }

    /// Native version of the object-tree search. None = a read failed (run it normally).
    fn objtree(&mut self, obj: u32, target: u32, depth: u32, steps: &mut u64) -> Option<bool> {
        if depth > 64 {
            return None;
        }
        let spec = self.board.read(obj.wrapping_add(8), 4).ok()?;
        if spec == 0 {
            return Some(false);
        }
        let cnt = self.board.read(spec.wrapping_add(4), 4).ok()?;
        let arr = self.board.read(spec, 4).ok()?;
        for i in 0..cnt {
            *steps += 1;
            let c = self.board.read(arr.wrapping_add(i * 4), 4).ok()?;
            if c == target || self.objtree(c, target, depth + 1, steps)? {
                return Some(true);
            }
        }
        Some(false)
    }

    /// Run a library routine natively. Returns false to execute it normally instead.
    fn hle(&mut self, pc: u32, batch: &mut u64) -> bool {
        if pc == self.heapcheck_ret {
            // a real heap check just returned: remember its verdict
            self.heapcheck_last = self.cpu.r[0];
            self.heapcheck_ret = u32::MAX;
            if pc != self.hle_memmove && pc != self.hle_heapcheck {
                return false;
            }
        }
        if self.cpu.in_it_block() {
            return false;
        }
        let ret = self.cpu.r[14] & !1;
        if pc == self.hle_objtree {
            let mut steps = 0;
            match self.objtree(self.cpu.r[0], self.cpu.r[1], 0, &mut steps) {
                Some(f) => {
                    self.cpu.r[0] = f as u32;
                    *batch += 10 + steps * 12;
                }
                None => return false,
            }
        } else if pc == self.hle_memmove {
            let (dst, src, n) = (self.cpu.r[0], self.cpu.r[1], self.cpu.r[2]);
            if n > 0x40_0000 {
                return false;
            }
            let mut tmp = Vec::with_capacity(n as usize);
            for i in 0..n {
                match self.board.read(src.wrapping_add(i), 1) {
                    Ok(v) => tmp.push(v as u8),
                    Err(_) => return false,
                }
            }
            for (i, b) in tmp.into_iter().enumerate() {
                if self.board.write(dst.wrapping_add(i as u32), 1, b as u32).is_err() {
                    return false;
                }
            }
            // what the routine leaves behind (callers treat r0-r3 as clobbered)
            self.cpu.r[2] = u32::MAX;
            *batch += 8 + n as u64 / 2;
        } else {
            self.heapcheck_calls += 1;
            if self.heapcheck_calls % 32 == 1 {
                self.heapcheck_ret = ret;
                return false; // the real check, every 32nd call
            }
            self.cpu.r[0] = self.heapcheck_last;
            *batch += 2000;
        }
        self.hle_hits += 1;
        self.cpu.r[15] = ret;
        self.cpu.instret += 1;
        true
    }

    fn idle_check(&mut self, _pc: u32, npc: u32) {
        let idle_thread = self.idle_pcs.contains(&npc) && self.cpu.ipsr == 0;
        if npc == self.loop_pc && self.board.periph_writes == self.loop_writes && (idle_thread || self.cpu.r == self.loop_regs) {
            self.loop_count += 1;
            if self.loop_count > if idle_thread { 2 } else { 400 } {
                let skip = self.board.cycles_to_event().clamp(1, 200_000);
                self.board.tick(skip);
                self.idle_skips += 1;
                self.check_irq();
            }
        } else {
            self.loop_pc = npc;
            self.loop_count = 0;
            self.loop_writes = self.board.periph_writes;
            self.loop_regs = self.cpu.r;
        }
    }

    pub fn run_slow(&mut self, max: u64) -> u64 {
        let mut n = 0;
        let mut batch = 0u64;
        let mut since_poll = 0u64;
        while n < max && self.halted.is_none() {
            since_poll += 1;
            if since_poll >= 200_000 {
                self.board.detect_polls(since_poll);
                since_poll = 0;
            }
            if self.cpu.sleeping {
                let skip = self.board.cycles_to_event().clamp(1, 200_000);
                self.board.tick(skip);
                self.check_irq();
                n += 1;
                continue;
            }
            let pc = self.cpu.r[15];
            self.board.pc = pc;
            if let Some(h) = self.prof.as_mut() {
                *h.entry(pc).or_default() += 1;
            }
            self.recent[self.rpos] = pc;
            self.rpos = (self.rpos + 1) & 63;
            if !self.breakpoints.is_empty() && self.breakpoints.contains(&pc) {
                self.halted = Some(format!("breakpoint at {pc:#x}"));
                break;
            }
            if pc == self.log_fn {
                self.capture_log();
            }
            if (0x1100_0000..0x1200_0000).contains(&pc) {
                // mask ROM helpers: flash sector erase / program are emulated, the rest
                // (protected clock register writes) just return
                if self.rom_calls.len() < 1000 {
                    self.rom_calls.push((pc, self.cpu.r[0], self.cpu.r[1]));
                }
                // the flash controller must be unlocked first (stock writes 0x55FA64B4 to 0x4004A018 before, 0 after);
                // a locked erase/program reset the real screen, so it stops the emulation here with that message
                let unlocked = *self.board.regs.get(&0x4004_A018).unwrap_or(&0) == 0x55FA_64B4;
                if matches!(pc & !1, 0x1100_0470 | 0x1100_04c0) && !unlocked {
                    self.halted = Some(format!("flash {} while the flash controller is LOCKED (0x4004A018 != 0x55FA64B4): the real screen resets here; called from {:#x}",
                        if pc & !1 == 0x1100_0470 { "erase" } else { "program" }, self.cpu.r[14]));
                    break;
                }
                match pc & !1 {
                    0x1100_0470 => {
                        let a = (self.cpu.r[0] as usize) << 12;
                        if a + 4096 <= self.board.flash.len() && a >= 0x10000 {
                            self.board.flash[a..a + 4096].fill(0xff);
                            self.board.written.insert(a);
                            self.board.flash_dirty = true;
                            self.dcache.clear();
                        }
                        self.cpu.r[0] = 0;
                    }
                    0x1100_04c0 => {
                        // (dst, src, 16-byte lines): stock's wrapper at 0x97D0 takes words and passes them >> 2 (its 32-byte
                        // settings record is written with length 8)
                        let (dst, src, lines) = (self.cpu.r[0] as usize, self.cpu.r[1], self.cpu.r[2] as usize);
                        for i in 0..lines * 16 {
                            let b = self.board.read(src + i as u32, 1).unwrap_or(0xff) as u8;
                            if dst + i < self.board.flash.len() && dst >= 0x10000 {
                                self.board.flash[dst + i] &= b;
                                self.board.written.insert((dst + i) & !0xfff);
                            }
                        }
                        self.board.flash_dirty = true;
                        self.dcache.clear();
                        self.cpu.r[0] = 0;
                    }
                    _ => {}
                }
                self.cpu.r[15] = self.cpu.r[14] & !1;
                n += 1;
                continue;
            }
            let lr = self.cpu.r[14];
            match self.cpu.step(&mut self.board) {
                Ok(Some(done)) => {
                    if let Some(i) = self.active.iter().rposition(|&e| e == done) {
                        self.active.remove(i);
                    }
                }
                Ok(None) => {}
                Err(s) => {
                    self.halted = Some(s.0);
                    break;
                }
            }
            if self.track_calls && self.cpu.r[14] != lr && (self.cpu.r[14] & !1) == pc + 4 || (self.cpu.r[14] & !1) == pc + 2 && self.cpu.r[14] != lr {
                self.calls[self.cpos] = (pc, self.cpu.r[15]);
                self.cpos = (self.cpos + 1) & 255;
            }
            if let Some(e) = self.cpu.raise.take() {
                if let Err(s) = self.take(e) {
                    self.halted = Some(s.0);
                }
            }
            // idle detection: the same short backward branch taken over and over with no peripheral
            // writes is a wait loop (e.g. the RTOS idle thread); skip ahead to the next timer event
            let npc = self.cpu.r[15];
            if npc < pc && pc - npc <= 0x180 {
                // the RTOS idle thread (CPU-usage counting loop) is skipped straight away; any other
                // loop only when it makes no progress (same registers, no peripheral writes)
                let idle_thread = self.idle_pcs.contains(&npc) && self.cpu.ipsr == 0;
                if npc == self.loop_pc && self.board.periph_writes == self.loop_writes && (idle_thread || self.cpu.r == self.loop_regs) {
                    self.loop_count += 1;
                    if self.loop_count > if idle_thread { 2 } else { 400 } {
                        let skip = self.board.cycles_to_event().clamp(1, 200_000);
                        self.board.tick(skip);
                        self.idle_skips += 1;
                        *self.skip_pcs.entry(npc).or_default() += 1;
                        self.check_irq();
                    }
                } else {
                    self.loop_pc = npc;
                    self.loop_count = 0;
                    self.loop_writes = self.board.periph_writes;
                    self.loop_regs = self.cpu.r;
                }
            }
            if self.board.reset_req {
                self.system_reset();
            }
            n += 1;
            batch += 1;
            if batch >= 32 {
                self.board.tick((batch * self.cycle_scale) >> 4);
                batch = 0;
                self.check_irq();
            }
        }
        if batch > 0 {
            self.board.tick((batch * self.cycle_scale) >> 4);
        }
        n
    }

    pub fn recent_calls(&self, n: usize) -> Vec<(u32, u32)> {
        (0..n).map(|i| self.calls[(self.cpos + 256 - n + i) & 255]).collect()
    }
    pub fn recent_pcs(&self) -> Vec<u32> {
        (0..64).map(|i| self.recent[(self.rpos + i) & 63]).collect()
    }
}
