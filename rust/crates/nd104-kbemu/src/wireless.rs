//! Bluetooth and 2.4G, emulated at the level the keyboard firmware sees them.
//!
//! The radio itself can't be emulated (WCH's library drives RF hardware), but everything around it is the
//! keyboard's own code, driven the way the radio library drives it:
//! - Bluetooth: the library advertises by itself in the emulator ("Advertising.." in the log). An emulated
//!   PC connects / disconnects by calling the firmware's GAP state callback (0x27e36: state 4 + "link
//!   established", state 3 + "link terminated" with a reason), and pairs by calling its pairing callback
//!   (0x25720: state 2 complete, 3 bonded), which sets the slot's bond bit like a real pairing does.
//! - 2.4G: the receiver connects / disconnects through the firmware's 2.4G task events (0x20 "rf connected",
//!   0x80 "rf disconnected"), posted with the firmware's own tmos_set_event.
//! - While a link is up, every message the firmware hands to its radio (0x13240) goes to the emulated PC:
//!   report 0x01 keys, 0x14 the vendor channel (Studio / the engine), others shown as they are. Vendor
//!   reports from the PC go into the firmware's wireless inbox (BT 0x20007d60, 2.4G 0x20006fa4), as the
//!   radio library's receive callback does.
//!
//! Rules, as with a real PC: a Bluetooth slot reconnects by itself only if both the keyboard (its bond bit)
//! and this PC remember the pairing; a new pairing needs "Pair" while the keyboard is in pairing mode.
//! Turning the PC's Bluetooth off, pulling the receiver, going out of range, changing mode, or the keyboard
//! sleeping / restarting drops the link.
use crate::nd104::kb_state;
use crate::session::Session;
use std::collections::VecDeque;

/// V3.0.14 addresses.
const GAP_STATE_CB: u32 = 0x27e36;
const PAIR_STATE_CB: u32 = 0x25720;
const TMOS_SET_EVENT: u32 = 0x2001_6bd8;
const BOND_FLAGS: u32 = 0x2000_226a;
const BT_INBOX: u32 = 0x2000_7d60;
const RF_INBOX: u32 = 0x2000_6fa4;
/// gp offset of the 2.4G task id (registered with handler 0x261dc at 0x266c4).
const RF_TASK_GP: u32 = 0x1c9;
const RF_CONNECTED: u32 = 0x20;
const RF_DISCONNECTED: u32 = 0x80;
/// HCI disconnect reasons.
pub const REASON_HOST_OFF: u8 = 0x13;          // remote user terminated the connection
pub const REASON_OUT_OF_RANGE: u8 = 0x08;      // connection (supervision) timeout

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AirLink {
    /// Bluetooth slot 1-3.
    Bt(u8),
    /// The 2.4G USB receiver.
    Rf,
}

impl std::fmt::Display for AirLink {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self { AirLink::Bt(n) => write!(f, "Bluetooth {n}"), AirLink::Rf => write!(f, "2.4G") }
    }
}

pub struct Air {
    /// The emulated PC's Bluetooth is switched on.
    pub host_bt: bool,
    /// The 2.4G receiver is plugged into the emulated PC.
    pub dongle: bool,
    /// The keyboard is within radio range of the PC.
    pub in_range: bool,
    /// Pairings this PC remembers: Bluetooth slots 1-3 (index 0-2) and the receiver (index 3).
    pub host_paired: [bool; 4],
    /// Connected now.
    pub link: Option<AirLink>,
    /// Vendor reports (32 bytes) from the PC, to go over the air.
    pub to_keyboard: VecDeque<Vec<u8>>,
    /// Vendor replies from the keyboard (32 bytes), for Studio / the engine.
    pub vendor_in: Vec<Vec<u8>>,
    /// Every other report the keyboard sent over the air (keys, media keys...), report id first.
    pub reports: Vec<(AirLink, Vec<u8>)>,
    /// What happened, for the window.
    pub events: Vec<String>,
    /// The PC asked to pair now ("Pair" button).
    pub pair_request: bool,
    // what the keyboard's radio is doing, from its log
    log_pos: usize,
    advertising_since: Option<f64>,
    /// The firmware switched advertising off and the library hasn't confirmed it yet.
    adv_off_at: Option<f64>,
    bt_pairing_mode: bool,
    rf_pairing_mode: bool,
    /// The keyboard's 2.4G radio is up ("start tx mode" in its log since it entered 2.4G / restarted).
    rf_ready: bool,
    mode: Option<AirLink>,
    reboots: u32,
}

impl Default for Air {
    fn default() -> Self {
        Air { host_bt: true, dongle: false, in_range: true, host_paired: [false; 4], link: None, to_keyboard: VecDeque::new(),
              vendor_in: vec![], reports: vec![], events: vec![], pair_request: false, log_pos: 0, advertising_since: None, adv_off_at: None,
              bt_pairing_mode: false, rf_pairing_mode: false, rf_ready: false, mode: None, reboots: 0 }
    }
}

fn rd(s: &mut Session, a: u32) -> u8 { crate::cpu::Bus::read(&mut s.m.board, a, 1).unwrap_or(0) as u8 }
fn wr(s: &mut Session, a: u32, b: &[u8]) { for (i, v) in b.iter().enumerate() { let _ = crate::cpu::Bus::write(&mut s.m.board, a + i as u32, 1, *v as u32); } }

impl Air {
    /// The link the keyboard is set to use (from its mode), if wireless.
    fn keyboard_mode(s: &Session) -> Option<AirLink> {
        let st = kb_state(&s.m.board.ram);
        match st.mode {
            "Bluetooth" => Some(AirLink::Bt(st.bt_slot.clamp(1, 3))),
            "2.4G" => Some(AirLink::Rf),
            _ => None,
        }
    }

    /// Is this Bluetooth slot bonded in the keyboard?
    pub fn keyboard_bonded(s: &mut Session, slot: u8) -> bool { rd(s, BOND_FLAGS) >> (slot.clamp(1, 5) - 1) & 1 != 0 }

    /// The radio's own advertising time ran out (a real radio ends advertising after the duration the firmware
    /// set; the emulated one never does by itself): deliver GAP_END_DISCOVERABLE_DONE (state 3 waiting, opcode 4).
    pub fn radio_adv_timeout(&mut self, s: &mut Session) -> bool {
        if self.link.is_some() || !s.m.trap_free() { return false; }
        self.advertising_since = None;
        self.adv_off_at = None;
        let ev = Self::scratch(s);
        wr(s, ev, &[0xd0, 0, 4, 0, 0, 0, 0, 0]);
        s.m.call(GAP_STATE_CB, &[3, ev], 4_000_000).is_ok()
    }
    /// Is the keyboard advertising right now (by its log)?
    pub fn advertising(&self) -> bool { self.advertising_since.is_some() }

    /// Read the keyboard's new log lines for what its radio is doing.
    fn read_log(&mut self, s: &Session) {
        let u = &s.m.board.uart_tx[0];
        if u.len() < self.log_pos { self.log_pos = 0; }
        let new = String::from_utf8_lossy(&u[self.log_pos..]).to_string();
        self.log_pos = u.len();
        for l in new.lines() {
            let l = l.trim();
            if l.starts_with("Advertising..") || l.starts_with("Connected Advertising") {
                if self.advertising_since.is_none() { self.advertising_since = Some(s.ms()); }
                self.adv_off_at = None;
            } else if l.starts_with("disable adv") {
                self.advertising_since = None;
                self.adv_off_at = Some(s.ms());
            } else if l.starts_with("Waiting for advertising") || l.starts_with("Disconnected..") || l.starts_with("Connected..") {
                self.adv_off_at = None;                                 // the library answered
            } else if l.starts_with("Advertising timeout") {
                self.advertising_since = None;
            } else if l == "STATE_PAIRING" || l == "pairing_mode" {
                self.bt_pairing_mode = true;
            } else if l == "WHITE" {
                self.bt_pairing_mode = false;                          // reconnect mode: only its bonded PC
            } else if l.starts_with("RF Repairing") || l.starts_with("access_pairing_process") {
                self.rf_pairing_mode = true;
            } else if l.starts_with("start tx mode") {
                self.rf_ready = true;
            } else if l.starts_with("blueth en") || l.starts_with("rf en") || l.starts_with("next_work_mode") {
                if !l.starts_with("next_work_mode 24") { self.rf_ready = false; }
                self.advertising_since = None;
                self.bt_pairing_mode = false;
                self.rf_pairing_mode = false;
            }
        }
    }

    /// Advance the emulated PC one step. Call often (every few emulated ms).
    pub fn tick(&mut self, s: &mut Session) {
        self.read_log(s);
        let alive = s.m.halted.is_none() && s.m.powered_off.is_none() && !s.m.entered_dfu;
        if s.m.reboots != self.reboots || !alive {
            // a restart or switching off drops the link without a goodbye
            self.reboots = s.m.reboots;
            if let Some(l) = self.link.take() { self.events.push(format!("{l}: link lost (the keyboard {})", if alive { "restarted" } else { "is off" })); }
            s.m.air_hook = false;
            self.advertising_since = None;
            self.rf_ready = false;
            if !alive { return; }
        }
        // the radio library confirms "advertising ended" (state 3, opcode 4 GAP_END_DISCOVERABLE_DONE) once the
        // radio has stopped; the emulated radio never does, and the keyboard waits for it before it goes on
        if self.adv_off_at.is_some_and(|t| s.ms() - t > 100.0) && self.link.is_none() && s.m.trap_free() {
            self.adv_off_at = None;
            let ev = Self::scratch(s);
            wr(s, ev, &[0xd0, 0, 4, 0, 0, 0, 0, 0]);
            let _ = s.m.call(GAP_STATE_CB, &[3, ev], 4_000_000);
        }
        let mode = Self::keyboard_mode(s);
        if mode != self.mode {
            if let Some(l) = self.link { self.disconnect(s, l, REASON_HOST_OFF, "the keyboard switched mode"); }
            self.mode = mode;
        }
        // drop the link when the PC side goes away
        if let Some(l) = self.link.filter(|_| s.m.trap_free()) {
            let why = match l {
                AirLink::Bt(_) if !self.host_bt => Some((REASON_HOST_OFF, "the PC's Bluetooth was switched off")),
                AirLink::Rf if !self.dongle => Some((REASON_HOST_OFF, "the receiver was unplugged")),
                _ if !self.in_range => Some((REASON_OUT_OF_RANGE, "out of range")),
                _ => None,
            };
            if let Some((r, w)) = why { self.disconnect(s, l, r, w); }
        }
        // connect
        if self.link.is_none() && self.in_range && s.m.trap_free() {
            match mode {
                Some(AirLink::Bt(n)) if self.host_bt => {
                    let adv = self.advertising_since.is_some_and(|t| s.ms() - t > 700.0);
                    let known = self.host_paired[n as usize - 1] && Self::keyboard_bonded(s, n);
                    let pair = self.pair_request && self.bt_pairing_mode;
                    if adv && (known || pair) { self.connect_bt(s, n, pair); }
                }
                Some(AirLink::Rf) if self.dongle && self.rf_ready => {
                    let pair = self.pair_request && self.rf_pairing_mode;
                    if self.host_paired[3] || pair { self.connect_rf(s, pair); }
                }
                _ => {}
            }
        }
        if self.pair_request && self.link.is_some() { self.pair_request = false; }
        // traffic
        if let Some(l) = self.link {
            for m in s.m.air_out.drain(..) {
                if m.first() == Some(&0x14) && m.len() >= 33 { self.vendor_in.push(m[1..33].to_vec()); } else { self.reports.push((l, m)); }
            }
            let inbox = if l == AirLink::Rf { RF_INBOX } else { BT_INBOX };
            if rd(s, inbox) == 0 {
                if let Some(mut r) = self.to_keyboard.pop_front() {
                    r.resize(32, 0);
                    wr(s, inbox + 2, &r);
                    wr(s, inbox + 1, &[0x14]);
                    wr(s, inbox, &[1]);
                }
            }
        } else {
            s.m.air_out.clear();
            self.to_keyboard.clear();                                   // nothing goes through without a link
        }
    }

    /// A scratch frame for event structures, well below the running code's stack.
    fn scratch(s: &Session) -> u32 { (s.m.cpu.x[2].wrapping_sub(1024)) & !15 }

    fn connect_bt(&mut self, s: &mut Session, n: u8, pair: bool) {
        // gapEstLinkReqEvent_t: event, status, opcode 5 (link established), address type, address, handle,
        // role (peripheral), interval 12 x 1.25 ms, latency, timeout 2 s
        let mut e = vec![0u8; 0x18];
        e[0] = 0xd0; e[2] = 5; e[4..10].copy_from_slice(&[0x50, 0x43, 0x4e, 0x44, 0x31, 0x30]); e[0xc] = 1; e[0xe] = 12; e[0x12] = 200;
        let ev = Self::scratch(s);
        wr(s, ev, &e);
        match s.m.call(GAP_STATE_CB, &[4, ev], 4_000_000) {
            Ok(_) => {
                self.link = Some(AirLink::Bt(n));
                s.m.air_hook = true;
                s.m.air_out.clear();
                if pair {
                    let _ = s.m.call(PAIR_STATE_CB, &[0, 2, 0], 4_000_000);    // pairing complete, success
                    let _ = s.m.call(PAIR_STATE_CB, &[0, 3, 0], 4_000_000);    // bonded
                    self.host_paired[n as usize - 1] = true;
                    self.events.push(format!("Bluetooth {n}: paired with this PC and connected"));
                } else {
                    self.events.push(format!("Bluetooth {n}: reconnected to this PC"));
                }
            }
            Err(e) => self.events.push(format!("Bluetooth {n}: connecting failed ({e})")),
        }
    }

    fn connect_rf(&mut self, s: &mut Session, pair: bool) {
        let task = rd(s, s.m.cpu.x[3].wrapping_sub(RF_TASK_GP)) as u32;
        match s.m.call(TMOS_SET_EVENT, &[task, RF_CONNECTED], 1_000_000) {
            Ok(_) => {
                self.link = Some(AirLink::Rf);
                s.m.air_hook = true;
                s.m.air_out.clear();
                if pair { self.host_paired[3] = true; }
                self.events.push(if pair { "2.4G: paired with the receiver and connected".into() } else { "2.4G: connected to the receiver".into() });
            }
            Err(e) => self.events.push(format!("2.4G: connecting failed ({e})")),
        }
    }

    fn disconnect(&mut self, s: &mut Session, l: AirLink, reason: u8, why: &str) {
        s.m.air_hook = false;
        self.link = None;
        self.advertising_since = None;
        match l {
            AirLink::Bt(_) => {
                // gapTerminateLinkEvent_t: event, status, opcode 6 (link terminated), handle, reason
                let mut d = vec![0u8; 0x10];
                d[0] = 0xd0; d[2] = 6; d[6] = reason;
                let ev = Self::scratch(s);
                wr(s, ev, &d);
                let _ = s.m.call(GAP_STATE_CB, &[3, ev], 4_000_000);
            }
            AirLink::Rf => {
                let task = rd(s, s.m.cpu.x[3].wrapping_sub(RF_TASK_GP)) as u32;
                let _ = s.m.call(TMOS_SET_EVENT, &[task, RF_DISCONNECTED], 1_000_000);
            }
        }
        self.events.push(format!("{l}: disconnected ({why})"));
    }

    /// The PC forgets a pairing (Bluetooth slot 1-3, or 4 = the receiver). Drops that link if it is up.
    pub fn forget(&mut self, s: &mut Session, which: u8) {
        let i = (which.clamp(1, 4) - 1) as usize;
        self.host_paired[i] = false;
        let l = if which == 4 { AirLink::Rf } else { AirLink::Bt(which) };
        if self.link == Some(l) { self.disconnect(s, l, REASON_HOST_OFF, "this PC forgot the keyboard"); }
    }

    /// One line for the window.
    pub fn status(&self, s: &mut Session) -> String {
        let mode = Self::keyboard_mode(s);
        match (self.link, mode) {
            (Some(l), _) => format!("{l}: connected to this PC"),
            (None, Some(AirLink::Bt(n))) => {
                let what = if self.advertising_since.is_none() { "starting" } else if self.bt_pairing_mode { "pairing mode, waiting for a PC (press Pair)" } else { "looking for its PC" };
                format!("Bluetooth {n}: {what}{}", if !self.host_bt { " · PC Bluetooth off" } else if !self.in_range { " · out of range" } else { "" })
            }
            (None, Some(AirLink::Rf)) => format!("2.4G: {}", if !self.dongle { "no receiver plugged in" } else if !self.in_range { "out of range" } else if self.rf_pairing_mode { "pairing mode (press Pair)" } else { "not paired with this receiver (press Pair after Fn + V 3 s)" }),
            (None, None) => "Wired (USB) mode".into(),
        }
    }
}
