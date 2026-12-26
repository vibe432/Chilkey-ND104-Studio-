//! Machine = CPU + board, with interrupt dispatch and time keeping.

use crate::board::{Board, APP_BASE};
use crate::cpu::Cpu;
use crate::usb::{UsbHost, IRQ_USB};

/// V3.0.14: the firmware's "send over the air" (Bluetooth / 2.4G) routine, 0x13240(data, len).
pub const AIR_SEND: u32 = 0x13240;
/// Return address used by Machine::call (end of flash: never code).
const CALL_RET: u32 = 0x0007_fff0;

pub struct Machine {
    pub cpu: Cpu,
    pub board: Board,
    /// Stack of interrupt numbers being serviced (None = exception frame).
    active: Vec<Option<u32>>,
    pub halted: Option<String>,
    /// Optional PC breakpoints.
    pub breakpoints: Vec<u32>,
    /// Over-the-air link up (emulated Bluetooth host / 2.4G receiver): every message the firmware hands to its
    /// radio (0x13240(data, len): report id first) is taken here instead and the call returns at once.
    pub air_hook: bool,
    pub air_out: Vec<Vec<u8>>,
    /// Ring buffer of recent PCs (for crash reports).
    pub recent: [u32; 64],
    rpos: usize,
    /// Ring of recent calls (from, to).
    pub calls: Vec<(u32, u32)>,
    cpos: usize,
    pub usb: UsbHost,
    next_usb: u64,
    pub entered_dfu: bool,
    pub reboots: u32,
    loop_pc: u32,
    loop_count: u32,
    loop_writes: u64,
    loop_regs: [u32; 32],
    pub no_idle: bool,
    /// Some((PA, PB) wake-pin masks) while the chip is shut down.
    pub powered_off: Option<(u32, u32)>,
    pub shutdowns: u32,
    pub shutdown_wakes: u32,
    pub rtc_wakes: u32,
    off_rtc_flags: u8,
    /// R16_POWER_PLAN when it went to sleep (0x04 = core kept = resume, else restart).
    pub off_plan: u32,
    pub resumes: u32,
    pub no_rtcskip: bool,
}

const TICK_BATCH: u64 = 64;

impl Machine {
    pub fn new(image: &[u8]) -> Self {
        let mut board = Board::new();
        board.load_app(image);
        let mut cpu = Cpu::new();
        cpu.pc = APP_BASE;
        Machine { cpu, board, active: Vec::new(), halted: None, breakpoints: Vec::new(), air_hook: false, air_out: Vec::new(), recent: [0; 64], rpos: 0, calls: vec![(0, 0); 256], cpos: 0, usb: UsbHost::new(), next_usb: 0, entered_dfu: false, reboots: 0, loop_pc: 0, loop_count: 0, loop_writes: 0, loop_regs: [0; 32], powered_off: None, shutdowns: 0, shutdown_wakes: 0, rtc_wakes: 0, off_rtc_flags: 0, off_plan: 0, resumes: 0, no_idle: std::env::var("KB_NO_IDLE").is_ok(), no_rtcskip: std::env::var("KB_NO_RTCSKIP").is_ok() }
    }

    /// Start from a complete flash image (bootloader area + app + EEPROM), as after a real flash.
    pub fn from_flash(flash: Vec<u8>) -> Self {
        let mut m = Machine::new(&[]);
        m.board.flash = flash;
        m
    }

    fn active_mask(&self) -> [u32; 8] {
        let mut m = [0u32; 8];
        for n in self.active.iter().flatten() {
            m[(*n / 32) as usize] |= 1 << (n % 32);
        }
        m
    }

    /// Highest-priority pending + enabled interrupt (lower priority value wins, then lower number).
    fn pending_irq(&self) -> Option<u32> {
        let p = &self.board.pfic;
        let act = self.active_mask();
        let mut best: Option<(u8, u32)> = None;
        for w in 0..8 {
            let mut m = (p.sw_pending[w] | self.board.lines[w]) & p.enabled[w] & !act[w];
            while m != 0 {
                let b = m.trailing_zeros();
                m &= m - 1;
                let n = w as u32 * 32 + b;
                let pr = p.prio[n as usize];
                if best.map_or(true, |(bp, _)| pr < bp) {
                    best = Some((pr, n));
                }
            }
        }
        best.map(|(_, n)| n)
    }

    fn check_interrupts(&mut self) {
        if let Some(n) = self.pending_irq() {
            // WFI wakes on any pending enabled interrupt, even with interrupts masked
            self.cpu.wfi = false;
            if self.cpu.mie() {
                // software-pending bit is consumed on entry
                self.board.pfic.sw_pending[(n / 32) as usize] &= !(1 << (n % 32));
                let vtf = self.board.pfic.vtf(n);
                self.cpu.take_interrupt(&mut self.board, n, vtf);
                self.active.push(Some(n));
            }
        }
    }

    /// Run up to `max` instructions. Returns instructions executed.
    pub fn run(&mut self, max: u64) -> u64 {
        let mut done = 0;
        let mut batch = 0u64;
        while done < max && self.halted.is_none() {
            if let Some(cfg) = self.powered_off {
                // chip is switched off (LowPower_Shutdown): nothing runs until an armed GPIO
                // interrupt pin fires (a key, or USB power on PA15), then it restarts from reset
                self.board.tick(20_000);
                done += 1;
                let fa = self.board.reg16(0x109c) & cfg.0;
                let fb = self.board.reg16(0x109e) & cfg.1;
                // RTC wake (R8_SLP_WAKE_CTRL bit 3): a new RTC trigger/timer flag
                let rtc = self.board.reg16(0x100e) & 0x08 != 0 && (self.board.regs[0x1030] & 0xc0 & !self.off_rtc_flags) != 0;
                if rtc {
                    self.rtc_wakes += 1;
                }
                if fa != 0 || fb != 0 || rtc {
                    self.powered_off = None;
                    self.shutdown_wakes += 1;
                    if self.off_plan & 0x04 != 0 {
                        // sleep with core retention (RB_PWR_CORE): execution resumes after the WFI
                        self.resumes += 1;
                    } else {
                        // shutdown: the chip restarts from reset
                        self.reboot();
                    }
                }
                continue;
            }
            if self.cpu.wfi {
                // fast-forward to the next timer event
                let skip = self.board.cycles_to_event().clamp(1, if self.usb.attached { 2_000 } else { 100_000 });
                self.board.tick(skip);
                self.service_usb();
                self.check_interrupts();
                if self.cpu.wfi {
                    done += 1; // count idle slices so callers make progress
                }
                continue;
            }
            let pc = self.cpu.pc;
            self.board.pc = pc;
            self.recent[self.rpos] = pc;
            self.rpos = (self.rpos + 1) & 63;
            if pc < APP_BASE {
                self.halted = Some(format!("jumped into the bootloader area at {pc:#x} (DFU / reboot request)"));
                break;
            }
            if !self.breakpoints.is_empty() && self.breakpoints.contains(&pc) {
                self.halted = Some(format!("breakpoint at {pc:#x}"));
                break;
            }
            if self.air_hook && pc == AIR_SEND {
                // the radio's send: hand the message to the emulated host, return to the caller
                let (a, n) = (self.cpu.x[10], self.cpu.x[11].min(64));
                let msg: Vec<u8> = (0..n).map(|i| crate::cpu::Bus::read(&mut self.board, a + i, 1).unwrap_or(0) as u8).collect();
                self.air_out.push(msg);
                self.cpu.pc = self.cpu.x[1];
                done += 1;
                continue;
            }
            self.board.pending = batch;
            let depth = self.cpu.trap_depth();
            let ra = self.cpu.x[1];
            self.cpu.step(&mut self.board);
            if self.cpu.wfi && self.board.pfic.sctlr & 4 != 0 && self.board.reg16(0x1020) & 0x8000 != 0 {
                // deep sleep with a power plan = shutdown: remember the armed wake pins
                let (ea, eb) = (self.board.reg16(0x1090), self.board.reg16(0x1092));
                self.powered_off = Some((ea, eb));
                self.off_rtc_flags = self.board.regs[0x1030] & 0xc0;
                self.off_plan = self.board.reg16(0x1020);
                self.shutdowns += 1;
                self.cpu.wfi = false;
                continue;
            }
            let nra = self.cpu.x[1];
            if nra != ra && (nra == pc.wrapping_add(4) || nra == pc.wrapping_add(2)) && self.cpu.pc != nra {
                self.calls[self.cpos] = (pc, self.cpu.pc);
                self.cpos = (self.cpos + 1) & 255;
            }
            let nd = self.cpu.trap_depth();
            if nd > depth {
                // exception entry
                let (t, epc) = self.cpu.last_exception.take().unwrap();
                self.active.push(None);
                self.halted = Some(format!(
                    "exception cause={} tval={:#x} at pc={:#x} (handler {:#x})",
                    t.cause, t.tval, epc, self.cpu.pc
                ));
            } else if nd < depth {
                self.active.pop();
            }
            if self.board.pfic.reset_requested {
                if self.board.dfu_magic() {
                    self.halted = Some("DFU: firmware set the bootloader magic and reset -> keyboard is in update mode (5542:0104)".into());
                    self.entered_dfu = true;
                } else {
                    self.reboot();
                }
            }
            done += 1;
            batch += 1;
            // idle detection: a short backward branch taken over and over with no peripheral
            // writes is a wait loop; skip ahead to the next timer event
            let npc = self.cpu.pc;
            if npc < pc && pc - npc <= 0x100 {
                if npc == self.loop_pc && self.board.periph_writes == self.loop_writes && self.cpu.x == self.loop_regs {
                    self.loop_count += 1;
                    if self.loop_count > 200 && !self.usb.busy() && !self.no_idle {
                        batch += self.board.cycles_to_event().clamp(1, 1_500);
                    }
                } else {
                    self.loop_pc = npc;
                    self.loop_count = 0;
                    self.loop_writes = self.board.periph_writes;
                    self.loop_regs = self.cpu.x;
                }
            }
            if self.board.skip > 0 {
                if !self.usb.busy() && !self.no_rtcskip {
                    batch += self.board.skip;
                }
                self.board.skip = 0;
            }
            if batch >= TICK_BATCH {
                self.board.tick(batch);
                batch = 0;
                self.service_usb();
                self.check_interrupts();
            }
        }
        if batch > 0 {
            self.board.tick(batch);
        }
        done
    }

    /// Software reset: CPU and peripherals restart, flash (code + EEPROM) is kept.
    pub fn reboot(&mut self) {
        let mut b = Board::new();
        b.flash = std::mem::take(&mut self.board.flash);
        b.cycles = self.board.cycles;
        b.uart_tx = std::mem::take(&mut self.board.uart_tx);
        b.adc = self.board.adc;
        b.pa_in = self.board.pa_in;
        b.pb_in = self.board.pb_in;
        b.switches = std::mem::take(&mut self.board.switches);
        b.flashctl = std::mem::take(&mut self.board.flashctl);
        b.log = std::mem::take(&mut self.board.log);
        self.board = b;
        self.cpu = Cpu::new();
        self.cpu.pc = APP_BASE;
        self.active.clear();
        let cable = self.usb.cable;
        self.usb = UsbHost::new();
        self.usb.cable = cable;
        self.next_usb = 0;
        self.reboots += 1;
    }

    fn service_usb(&mut self) {
        if self.board.cycles >= self.next_usb {
            self.next_usb = self.board.cycles + 2000;
            self.usb.frame = self.board.cycles / (self.board.hclk / 1000);
            self.usb.poll(&mut self.board);
        }
        let lvl = UsbHost::irq_level(&self.board);
        self.board.set_line(IRQ_USB, lvl);
    }

    /// Not inside an interrupt handler (a firmware function can be called now).
    pub fn trap_free(&self) -> bool { self.cpu.trap_depth() == 0 }

    /// Run the firmware function at `addr` with `args` (a0..) to its return, from wherever the CPU is now (as a
    /// library callback would), then put every register back. Not inside an interrupt handler.
    pub fn call(&mut self, addr: u32, args: &[u32], max_instr: u64) -> Result<u32, String> {
        if self.cpu.trap_depth() != 0 { return Err("the CPU is in an interrupt handler".into()); }
        if self.halted.is_some() || self.powered_off.is_some() { return Err("the keyboard isn't running".into()); }
        let (x, pc, wfi) = (self.cpu.x, self.cpu.pc, self.cpu.wfi);
        for (i, a) in args.iter().enumerate().take(8) { self.cpu.x[10 + i] = *a; }
        self.cpu.x[1] = CALL_RET;
        self.cpu.x[2] = (x[2].wrapping_sub(256)) & !15;           // a fresh frame below the interrupted one
        self.cpu.pc = addr;
        self.cpu.wfi = false;
        let bp = std::mem::replace(&mut self.breakpoints, vec![CALL_RET]);
        let mut n = 0u64;
        let mut res = Err(format!("{addr:#x} didn't return within {max_instr} instructions"));
        while n < max_instr {
            n += self.run((max_instr - n).min(20_000)).max(1);
            if let Some(h) = self.halted.take() {
                res = if self.cpu.pc == CALL_RET { Ok(self.cpu.x[10]) } else { self.halted = Some(h.clone()); Err(h) };
                break;
            }
        }
        self.breakpoints = bp;
        if self.halted.is_none() { self.cpu.x = x; self.cpu.pc = pc; self.cpu.wfi = wfi; }
        res
    }

    pub fn recent_calls(&self, n: usize) -> Vec<(u32, u32)> {
        (0..n).map(|i| self.calls[(self.cpos + 256 - n + i) & 255]).collect()
    }

    pub fn recent_pcs(&self) -> Vec<u32> {
        (0..64).map(|i| self.recent[(self.rpos + i) & 63]).collect()
    }
}
