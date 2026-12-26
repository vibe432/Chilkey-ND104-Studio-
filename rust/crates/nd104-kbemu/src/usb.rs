//! Virtual USB host attached to the CH585 full-speed device controller (0x40008000).
//! It plays the PC: bus reset, enumeration, SET_CONFIGURATION, HID setup, then polls the
//! interrupt IN endpoints and collects reports. Host-to-device reports can be queued.

use crate::board::Board;
use crate::cpu::Bus;
use std::collections::VecDeque;

const BASE: u32 = 0x4000_8000;
pub const IRQ_USB: u32 = 22;

const R_CTRL: u32 = BASE;
const R_DEV_CTRL: u32 = BASE + 1;
const R_INT_EN: u32 = BASE + 2;
const R_INT_FG: u32 = BASE + 6;
const R_INT_ST: u32 = BASE + 7;
const R_RX_LEN: u32 = BASE + 8;

const FG_BUS_RST: u8 = 0x01;
const FG_TRANSFER: u8 = 0x02;

fn dma_reg(ep: u8) -> u32 {
    match ep {
        0 | 4 => BASE + 0x10,
        1..=3 => BASE + 0x10 + 4 * ep as u32,
        5..=7 => BASE + 0x54 + 4 * (ep as u32 - 5),
        _ => unreachable!(),
    }
}
fn ctrl_reg(ep: u8) -> u32 {
    match ep {
        0..=4 => BASE + 0x22 + 4 * ep as u32,
        _ => BASE + 0x66 + 4 * (ep as u32 - 5),
    }
}
fn tlen_reg(ep: u8) -> u32 {
    ctrl_reg(ep) - 2
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Resp {
    Ack,
    Nak,
    Stall,
    None,
}

#[derive(Debug, Clone)]
pub struct ControlReq {
    pub setup: [u8; 8],
    pub data_out: Vec<u8>,
    pub tag: &'static str,
}

#[derive(Debug)]
enum Stage {
    Setup,
    DataIn(Vec<u8>),
    DataOut(usize),
    StatusIn,
    StatusOut,
}

#[derive(Debug, Clone)]
pub struct Endpoint {
    pub num: u8,
    pub iface: u8,
    pub max_packet: u16,
    pub interval: u8,
}

#[derive(Default)]
pub struct Descriptors {
    pub device: Vec<u8>,
    pub config: Vec<u8>,
    pub strings: Vec<(u8, String)>,
    pub report: Vec<(u8, Vec<u8>)>,
    pub in_eps: Vec<Endpoint>,
    pub out_eps: Vec<Endpoint>,
    pub hid_ifaces: Vec<u8>,
}

pub struct UsbHost {
    pub attached: bool,
    /// USB cable plugged in (false = the PC side is gone).
    pub cable: bool,
    reset_done: bool,
    ctrl_queue: VecDeque<ControlReq>,
    cur: Option<(ControlReq, Stage)>,
    /// Number of the endpoint whose transaction the firmware is still handling.
    in_flight: bool,
    pub desc: Descriptors,
    pub configured: bool,
    pub enum_failed: Option<String>,
    /// Reports received on interrupt IN endpoints (ep, data, cycle).
    pub reports: VecDeque<(u8, Vec<u8>, u64)>,
    /// Reports to send on interrupt OUT endpoints.
    pub out_queue: VecDeque<(u8, Vec<u8>)>,
    next_poll: Vec<u64>,
    pub frame: u64,
    pub log: Vec<String>,
    pub verbose: bool,
    out_tog: [bool; 8],
    enum_step: u8,
}

impl UsbHost {
    pub fn new() -> Self {
        UsbHost {
            attached: false,
            cable: true,
            reset_done: false,
            ctrl_queue: VecDeque::new(),
            cur: None,
            in_flight: false,
            desc: Descriptors::default(),
            configured: false,
            enum_failed: None,
            reports: VecDeque::new(),
            out_queue: VecDeque::new(),
            next_poll: vec![0; 8],
            frame: 0,
            log: Vec::new(),
            verbose: false,
            out_tog: [false; 8],
            enum_step: 0,
        }
    }

    fn note(&mut self, s: String) {
        if self.verbose {
            eprintln!("usb: {s}");
        }
        self.log.push(s);
    }

    /// True while the host is enumerating or has transfers queued: time must not be skipped then.
    pub fn busy(&self) -> bool {
        self.attached && (!self.configured || self.cur.is_some() || !self.ctrl_queue.is_empty() || !self.out_queue.is_empty() || self.in_flight)
    }

    pub fn irq_level(board: &Board) -> bool {
        board.reg8(R_INT_FG) & board.reg8(R_INT_EN) & 0x1f != 0
    }

    pub fn control(&mut self, req: ControlReq) {
        self.ctrl_queue.push_back(req);
    }

    fn get_desc(ty: u8, idx: u8, lang: u16, len: u16, tag: &'static str) -> ControlReq {
        let w = ((ty as u16) << 8) | idx as u16;
        ControlReq {
            setup: [0x80, 0x06, w as u8, (w >> 8) as u8, lang as u8, (lang >> 8) as u8, len as u8, (len >> 8) as u8],
            data_out: vec![],
            tag,
        }
    }

    // ---------------- low-level transactions ----------------

    fn buf_addr(board: &Board, ep: u8, tx: bool) -> u32 {
        let base = board.reg32(dma_reg(ep));
        if ep == 0 {
            return base;
        }
        if ep == 4 {
            return base + if tx { 128 } else { 64 };
        }
        let m = match ep {
            1 => (board.reg8(BASE + 0xc) >> 6) & 3,
            2 => (board.reg8(BASE + 0xd) >> 2) & 3,
            3 => (board.reg8(BASE + 0xd) >> 6) & 3,
            5 => board.reg8(BASE + 0xe) & 3,
            6 => (board.reg8(BASE + 0xe) >> 2) & 3,
            7 => (board.reg8(BASE + 0xe) >> 4) & 3,
            _ => 0,
        };
        // bit1 = RX_EN, bit0 = TX_EN: with both enabled the TX buffer follows the RX buffer
        if tx && m == 3 {
            base + 64
        } else {
            base
        }
    }

    fn signal(&mut self, board: &mut Board, st: u8, flag: u8) {
        board.set_reg8(R_INT_ST, st);
        let fg = board.reg8(R_INT_FG) | flag;
        board.set_reg8(R_INT_FG, fg);
        self.in_flight = flag & FG_TRANSFER != 0;
    }

    fn setup(&mut self, board: &mut Board, pkt: &[u8; 8]) {
        let a = Self::buf_addr(board, 0, false);
        for (i, b) in pkt.iter().enumerate() {
            let _ = board.write(a + i as u32, 1, *b as u32);
        }
        board.set_reg8(R_RX_LEN, 8);
        self.signal(board, 0x80 | 0x40 | 0x30, FG_TRANSFER);
    }

    fn token_in(&mut self, board: &mut Board, ep: u8) -> (Resp, Vec<u8>) {
        let c = board.reg8(ctrl_reg(ep));
        match c & 3 {
            0 => {
                let len = board.reg8(tlen_reg(ep)) as u32;
                let a = Self::buf_addr(board, ep, true);
                let data: Vec<u8> = (0..len.min(64)).map(|i| board.read(a + i, 1).unwrap_or(0) as u8).collect();
                if c & 0x10 != 0 && ep != 0 {
                    board.set_reg8(ctrl_reg(ep), c ^ 0x40);
                }
                self.signal(board, 0x40 | 0x20 | ep, FG_TRANSFER);
                (Resp::Ack, data)
            }
            2 => (Resp::Nak, vec![]),
            3 => (Resp::Stall, vec![]),
            _ => (Resp::None, vec![]),
        }
    }

    fn token_out(&mut self, board: &mut Board, ep: u8, data: &[u8]) -> Resp {
        let c = board.reg8(ctrl_reg(ep));
        match (c >> 2) & 3 {
            0 => {
                let a = Self::buf_addr(board, ep, false);
                for (i, b) in data.iter().enumerate() {
                    let _ = board.write(a + i as u32, 1, *b as u32);
                }
                board.set_reg8(R_RX_LEN, data.len() as u8);
                if c & 0x10 != 0 && ep != 0 {
                    board.set_reg8(ctrl_reg(ep), c ^ 0x80);
                }
                self.signal(board, 0x40 | ep, FG_TRANSFER);
                Resp::Ack
            }
            2 => Resp::Nak,
            3 => Resp::Stall,
            _ => Resp::None,
        }
    }

    // ---------------- scheduling ----------------

    /// Called often by the machine. Performs at most one transaction when the bus is free.
    pub fn poll(&mut self, board: &mut Board) {
        let ctrl = board.reg8(R_CTRL);
        let dev = board.reg8(R_DEV_CTRL);
        let up = self.cable && ctrl & 0x20 != 0 && dev & 0x01 != 0;
        if up != self.attached {
            self.attached = up;
            self.note(format!("device {} (ctrl={ctrl:#x} udev={dev:#x}) frame {}", if up { "attached" } else { "detached" }, self.frame));
            self.reset_done = false;
            self.configured = false;
            self.cur = None;
            self.ctrl_queue.clear();
            self.enum_step = 0;
        }
        if !self.attached {
            return;
        }
        // the firmware must clear the previous interrupt before the next transaction
        if board.reg8(R_INT_FG) & (FG_TRANSFER | FG_BUS_RST) != 0 {
            return;
        }
        self.in_flight = false;
        if !self.reset_done {
            self.reset_done = true;
            self.note("bus reset".into());
            self.signal(board, 0, FG_BUS_RST);
            return;
        }
        if self.cur.is_none() {
            if let Some(r) = self.ctrl_queue.pop_front() {
                self.cur = Some((r, Stage::Setup));
            } else if self.enum_step < 100 {
                self.enumerate_next();
                if let Some(r) = self.ctrl_queue.pop_front() {
                    self.cur = Some((r, Stage::Setup));
                }
            }
        }
        if self.cur.is_some() {
            self.control_step(board);
            return;
        }
        if self.configured {
            self.interrupt_step(board);
        }
    }

    fn control_step(&mut self, board: &mut Board) {
        let (req, stage) = self.cur.take().unwrap();
        let wlen = u16::from_le_bytes([req.setup[6], req.setup[7]]) as usize;
        let dir_in = req.setup[0] & 0x80 != 0;
        let next = match stage {
            Stage::Setup => {
                self.setup(board, &req.setup);
                if wlen == 0 {
                    Stage::StatusIn
                } else if dir_in {
                    Stage::DataIn(vec![])
                } else {
                    Stage::DataOut(0)
                }
            }
            Stage::DataIn(mut got) => match self.token_in(board, 0) {
                (Resp::Ack, d) => {
                    let short = d.len() < 64;
                    got.extend_from_slice(&d);
                    if short || got.len() >= wlen {
                        got.truncate(wlen);
                        self.finish_in(&req, got);
                        Stage::StatusOut
                    } else {
                        Stage::DataIn(got)
                    }
                }
                (Resp::Nak, _) | (Resp::None, _) => Stage::DataIn(got),
                (Resp::Stall, _) => {
                    self.note(format!("STALL on {} data", req.tag));
                    self.after_control(&req, false);
                    return;
                }
            },
            Stage::DataOut(off) => {
                let end = (off + 64).min(req.data_out.len());
                match self.token_out(board, 0, &req.data_out[off..end].to_vec()) {
                    Resp::Ack if end >= req.data_out.len() => Stage::StatusIn,
                    Resp::Ack => Stage::DataOut(end),
                    Resp::Stall => {
                        self.note(format!("STALL on {} data out", req.tag));
                        self.after_control(&req, false);
                        return;
                    }
                    _ => Stage::DataOut(off),
                }
            }
            Stage::StatusIn => match self.token_in(board, 0) {
                (Resp::Ack, _) => {
                    self.after_control(&req, true);
                    return;
                }
                (Resp::Stall, _) => {
                    self.note(format!("STALL on {} status", req.tag));
                    self.after_control(&req, false);
                    return;
                }
                _ => Stage::StatusIn,
            },
            Stage::StatusOut => match self.token_out(board, 0, &[]) {
                Resp::Ack => {
                    self.after_control(&req, true);
                    return;
                }
                Resp::Stall => {
                    self.after_control(&req, false);
                    return;
                }
                _ => Stage::StatusOut,
            },
        };
        self.cur = Some((req, next));
    }

    fn finish_in(&mut self, req: &ControlReq, data: Vec<u8>) {
        let ty = req.setup[3];
        let idx = req.setup[2];
        self.note(format!("{} -> {} bytes: {}", req.tag, data.len(), hex(&data[..data.len().min(32)])));
        match (req.setup[1], ty) {
            (0x06, 1) => self.desc.device = data,
            (0x06, 2) => {
                if data.len() > 9 {
                    self.parse_config(&data);
                }
                self.desc.config = data;
            }
            (0x06, 3) if idx != 0 => {
                let s: Vec<u16> = data.get(2..).unwrap_or(&[]).chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                self.desc.strings.push((idx, String::from_utf16_lossy(&s)));
            }
            (0x06, 0x22) => self.desc.report.push((req.setup[4], data)),
            _ => {}
        }
    }

    fn after_control(&mut self, req: &ControlReq, ok: bool) {
        if req.setup[1] == 0x09 && req.setup[0] == 0x00 && ok {
            self.configured = true;
            self.note("configured".into());
        }
        if !ok && self.enum_step < 100 && req.tag.starts_with("enum") {
            self.enum_failed = Some(req.tag.to_string());
        }
    }

    fn parse_config(&mut self, d: &[u8]) {
        let mut i = 0;
        let mut iface = 0;
        let mut is_hid = false;
        self.desc.in_eps.clear();
        self.desc.out_eps.clear();
        self.desc.hid_ifaces.clear();
        while i + 2 <= d.len() && d[i] >= 2 {
            let (len, ty) = (d[i] as usize, d[i + 1]);
            if i + len > d.len() {
                break;
            }
            match ty {
                4 => {
                    iface = d[i + 2];
                    is_hid = d[i + 5] == 3;
                    if is_hid {
                        self.desc.hid_ifaces.push(iface);
                    }
                }
                5 => {
                    let addr = d[i + 2];
                    let ep = Endpoint { num: addr & 0x0f, iface, max_packet: u16::from_le_bytes([d[i + 4], d[i + 5]]), interval: d[i + 6] };
                    if d[i + 3] & 3 == 3 {
                        if addr & 0x80 != 0 {
                            self.desc.in_eps.push(ep);
                        } else {
                            self.desc.out_eps.push(ep);
                        }
                    }
                }
                _ => {}
            }
            let _ = is_hid;
            i += len;
        }
    }

    /// Queue the next enumeration request (mirrors what Linux does).
    fn enumerate_next(&mut self) {
        let step = self.enum_step;
        self.enum_step += 1;
        match step {
            0 => self.control(Self::get_desc(1, 0, 0, 64, "enum: device (64)")),
            1 => self.control(ControlReq { setup: [0x00, 0x05, 5, 0, 0, 0, 0, 0], data_out: vec![], tag: "enum: set address" }),
            2 => self.control(Self::get_desc(1, 0, 0, 18, "enum: device")),
            3 => self.control(Self::get_desc(2, 0, 0, 9, "enum: config (9)")),
            4 => {
                let total = self.desc.config.get(2..4).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(9);
                self.control(Self::get_desc(2, 0, 0, total, "enum: config"));
            }
            5 => self.control(Self::get_desc(3, 0, 0, 255, "enum: languages")),
            6..=8 => {
                let idx = self.desc.device.get(14 + (step - 6) as usize).copied().unwrap_or(0);
                if idx != 0 {
                    self.control(Self::get_desc(3, idx, 0x0409, 255, "enum: string"));
                }
            }
            9 => {
                let cfg = self.desc.config.get(5).copied().unwrap_or(1);
                self.control(ControlReq { setup: [0x00, 0x09, cfg, 0, 0, 0, 0, 0], data_out: vec![], tag: "enum: set configuration" });
            }
            10 => {
                for &i in &self.desc.hid_ifaces.clone() {
                    self.control(ControlReq { setup: [0x21, 0x0a, 0, 0, i, 0, 0, 0], data_out: vec![], tag: "enum: set idle" });
                    // report descriptor length from the HID descriptor in the config
                    let len = self.hid_report_len(i).unwrap_or(256);
                    self.control(ControlReq {
                        setup: [0x81, 0x06, 0, 0x22, i, 0, len as u8, (len >> 8) as u8],
                        data_out: vec![],
                        tag: "enum: report descriptor",
                    });
                }
                self.enum_step = 100;
            }
            _ => {}
        }
    }

    fn hid_report_len(&self, iface: u8) -> Option<u16> {
        let d = &self.desc.config;
        let mut i = 0;
        let mut cur = 255;
        while i + 2 <= d.len() && d[i] >= 2 {
            match d[i + 1] {
                4 => cur = d[i + 2],
                0x21 if cur == iface && d[i] >= 9 => return Some(u16::from_le_bytes([d[i + 7], d[i + 8]])),
                _ => {}
            }
            i += d[i] as usize;
        }
        None
    }

    fn interrupt_step(&mut self, board: &mut Board) {
        // host -> device reports first
        if let Some((ep, data)) = self.out_queue.front().cloned() {
            match self.token_out(board, ep, &data) {
                Resp::Ack => {
                    self.out_tog[ep as usize] ^= true;
                    self.out_queue.pop_front();
                }
                Resp::Stall => {
                    self.note(format!("OUT ep{ep} stalled"));
                    self.out_queue.pop_front();
                }
                _ => {}
            }
            return;
        }
        let eps = self.desc.in_eps.clone();
        for e in eps {
            let n = e.num as usize;
            if self.frame < self.next_poll[n] {
                continue;
            }
            match self.token_in(board, e.num) {
                (Resp::Ack, d) => {
                    self.next_poll[n] = self.frame + e.interval.max(1) as u64;
                    self.reports.push_back((e.num, d, board.cycles));
                    return; // bus busy until the firmware handles it
                }
                _ => self.next_poll[n] = self.frame + e.interval.max(1) as u64,
            }
        }
    }
}

impl Default for UsbHost {
    fn default() -> Self {
        Self::new()
    }
}

pub fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}
