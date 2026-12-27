//! High-level driver for scripted tests: boot, run for N ms, press switches, talk VIA.

use crate::machine::Machine;

pub struct Session {
    pub m: Machine,
    pub knob_phase: usize,
    /// Battery charge in percent (what the firmware measures on its battery ADC).
    pub battery: u8,
}

impl Session {
    pub fn new(image: &[u8]) -> Self {
        let mut s = Session { m: Machine::new(image), knob_phase: 0, battery: 80 };
        s.update_power();
        s
    }

    /// A keyboard that has been used before: boots once so the firmware creates its saved settings, then stores a
    /// realistic last battery level (0x75002). A brand-new emulated keyboard has never saved one; the firmware then
    /// restores 0 -> 1 % on a warm start and its low-battery protection powers it off ~30 s after the cable comes out
    /// (looked like a "no computer = shutdown" rule; it isn't, on a real keyboard).
    pub fn used(image: &[u8], battery_pct: u8) -> Self {
        let mut first = Session::new(image);
        let _ = first.boot(6000.0);
        first.run_ms(500.0);
        let mut flash = first.m.board.flash.clone();
        flash[0x75002] = battery_pct.clamp(1, 100);
        let mut s = Session::from_flash(flash);
        s.battery = battery_pct;
        s.update_power();
        s
    }

    pub fn from_flash(flash: Vec<u8>) -> Self {
        let mut s = Session { m: Machine::from_flash(flash), knob_phase: 0, battery: 80 };
        s.update_power();
        s
    }

    /// Battery ADC + the charger chip's status line: PA11 is pulled low while charging
    /// (cable in and battery not full), which the firmware shows as a green breathing Fn key.
    fn update_power(&mut self) {
        self.m.board.adc = [crate::nd104::battery_adc(self.battery); 16];
        let charging = self.m.usb.cable && self.battery < 100;
        self.m.board.drive_pin(0, 11, !charging);
    }

    pub fn ms(&self) -> f64 {
        self.m.board.cycles as f64 * 1000.0 / self.m.board.hclk as f64
    }

    /// Run for `ms` milliseconds of emulated time.
    pub fn run_ms(&mut self, ms: f64) {
        let end = self.m.board.cycles + (ms * self.m.board.hclk as f64 / 1000.0) as u64;
        while self.m.board.cycles < end && self.m.halted.is_none() {
            self.m.run(20_000);
        }
    }

    /// Boot until the virtual host has configured the device (or timeout).
    pub fn boot(&mut self, timeout_ms: f64) -> Result<(), String> {
        let start = self.ms();
        while !self.m.usb.configured {
            if let Some(h) = &self.m.halted {
                return Err(h.clone());
            }
            if self.ms() - start > timeout_ms {
                return Err("USB not configured before timeout".into());
            }
            self.run_ms(10.0);
        }
        // let the firmware finish its post-enumeration work
        self.run_ms(300.0);
        self.m.usb.reports.clear();
        Ok(())
    }

    /// Send a 32-byte VIA/raw-HID report on EP2 and wait for the reply.
    pub fn via(&mut self, cmd: &[u8]) -> Option<Vec<u8>> {
        let mut pkt = cmd.to_vec();
        pkt.resize(32, 0);
        self.m.usb.reports.retain(|(ep, _, _)| *ep != 2);
        self.m.usb.out_queue.push_back((2, pkt));
        for _ in 0..200 {
            self.run_ms(1.0);
            if let Some(i) = self.m.usb.reports.iter().position(|(ep, _, _)| *ep == 2) {
                return self.m.usb.reports.remove(i).map(|(_, d, _)| d);
            }
        }
        None
    }

    /// Plug / unplug the USB cable: VBUS sense (PA15) and the host connection.
    pub fn set_cable(&mut self, plugged: bool) {
        self.m.board.drive_pin(0, 15, plugged);
        self.m.usb.cable = plugged;
        self.update_power();
    }

    /// Set the battery charge the firmware measures (percent).
    pub fn set_battery(&mut self, pct: u8) {
        self.battery = pct.min(100);
        self.update_power();
    }

    pub fn press(&mut self, a: u8, b: u8) {
        self.m.board.set_switch(a, b, true);
    }
    pub fn release(&mut self, a: u8, b: u8) {
        self.m.board.set_switch(a, b, false);
    }

    /// Drain reports received on an endpoint.
    pub fn take_reports(&mut self, ep: u8) -> Vec<Vec<u8>> {
        let mut out = vec![];
        self.m.usb.reports.retain(|(e, d, _)| {
            if *e == ep {
                out.push(d.clone());
                false
            } else {
                true
            }
        });
        out
    }
}

/// Pin name for a global pin id.
pub fn pin_name(p: u8) -> String {
    if p < 32 {
        format!("PA{}", p)
    } else {
        format!("PB{}", p - 32)
    }
}

/// Parse "PA12" / "PB7" into a global pin id.
pub fn parse_pin(s: &str) -> Option<u8> {
    let s = s.to_ascii_uppercase();
    let n: u8 = s.get(2..)?.parse().ok()?;
    match &s[..2] {
        "PA" => Some(n),
        "PB" => Some(32 + n),
        _ => None,
    }
}
