//! Keyboard-only relay probe with an instant fake screen.
//! PC vendor report (0x1C + A5 frame) -> keyboard -> UART1 -> fake screen answers A5 3B 00 01 FE chk
//! -> keyboard -> back to the PC? Tried over USB, Bluetooth and 2.4G, with the code path traced.
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;

fn crc16(d: &[u8]) -> u16 { let mut c: u16 = 0xFFFF; for &b in d { c ^= (b as u16) << 8; for _ in 0..8 { c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 }; } } c }
fn build_cmd(cmd: u8, payload: &[u8], kind: u8) -> Vec<u8> {
    let mut p = vec![0u8; 32];
    p[8] = 0xA5; p[9] = cmd; p[11] = payload.len() as u8; p[12..12 + payload.len()].copy_from_slice(payload);
    let sum: u32 = p[9..].iter().map(|&b| b as u32).sum(); p[12 + payload.len()] = ((sum ^ 0xFF) & 0xFF) as u8;
    p[0] = 0x1C; p[1] = kind; p[5] = (4 + payload.len() + 1) as u8;
    let c = crc16(&p); p[6] = c as u8; p[7] = (c >> 8) as u8; p
}
fn frame(cmd: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![0xA5, cmd, 0, payload.len() as u8]; f.extend_from_slice(payload);
    let sum: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((sum ^ 0xFF) & 0xFF) as u8); f
}
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }

struct R { s: Session, a: Air, txp: usize, answer: bool, uart: Vec<u8> }
impl R {
    fn step(&mut self, ms: f64) {
        let t = self.s.ms();
        while self.s.ms() - t < ms {
            self.s.run_ms(1.0); self.a.tick(&mut self.s);
            let tx = &self.s.m.board.uart_tx[1];
            if tx.len() < self.txp { self.txp = 0; }
            if tx.len() > self.txp {
                let b = tx[self.txp..].to_vec(); self.txp = tx.len(); self.uart.extend(&b);
                // fake screen: answer every 0x3B frame with status OK
                if self.answer { let mut i = 0; while i + 1 < b.len() { if b[i] == 0xA5 && b[i + 1] == 0x3B { self.s.m.board.uart_rx[1].extend(frame(0x3B, &[0xFE])); } i += 1; } }
            }
        }
    }
    fn fnkey(&mut self, k: (usize, usize), hold: f64) { self.s.key(5, 10, true); self.step(30.0); self.s.key(k.0, k.1, true); self.step(hold); self.s.key(k.0, k.1, false); self.step(30.0); self.s.key(5, 10, false); self.step(30.0); }
    fn round(&mut self, usb: bool, trace: bool) -> String {
        self.s.take_reports(2); self.a.vendor_in.clear(); self.uart.clear();
        let pkt = build_cmd(0x3B, &[11, 0], 2);
        if trace { self.s.m.board.tx_watch = Some((1, vec![0xA5, 0x3B])); self.s.m.board.tx_hit = None; }
        if usb { self.s.m.usb.out_queue.push_back((2, pkt)); } else { self.a.to_keyboard.push_back(pkt); }
        let t0 = self.s.ms();
        let mut out = String::new();
        let mut traced = false;
        while self.s.ms() - t0 < 800.0 {
            if trace && !traced { for _ in 0..50 { self.s.m.run(100); if let Some(pc) = self.s.m.board.tx_hit.take() { out += &format!("\n      forwarded to UART1 at pc {pc:#x}; calls {}", self.s.m.recent_calls(10).iter().map(|(f, t)| format!("{f:x}>{t:x}")).collect::<Vec<_>>().join(" ")); traced = true; break; } } }
            self.step(1.0);
            let got: Vec<Vec<u8>> = if usb { self.s.take_reports(2) } else { self.a.vendor_in.drain(..).collect() };
            if let Some(r) = got.iter().find(|r| r.len() >= 13 && r[8] == 0xA5) {
                return format!("UART1 {} | reply after {:.0} ms: {}{out}", hex(&self.uart[..self.uart.len().min(9)]), self.s.ms() - t0, hex(&r[..14]));
            }
            if let Some(r) = got.first() { out += &format!("\n      other vendor report: {}", hex(&r[..14.min(r.len())])); }
        }
        format!("UART1 {} | NO reply{out}", if self.uart.is_empty() { "nothing".into() } else { hex(&self.uart[..self.uart.len().min(20)]) })
    }
    fn trial(&mut self, name: &str, usb: bool) {
        println!("\n=== {name} === [{}]", self.a.status(&mut self.s));
        for e in self.a.events.drain(..) { println!("   event: {e}"); }
        println!("   round 1: {}", self.round(usb, true));
        let t0 = self.s.ms(); let mut ok = 0; let mut worst = 0f64;
        for _ in 0..40 { let t = self.s.ms(); if self.round(usb, false).contains("reply after") { ok += 1; worst = worst.max(self.s.ms() - t); } }
        println!("   40 rounds: {ok} answered, {:.1} round trips/s, slowest {worst:.0} ms", ok as f64 * 1000.0 / (self.s.ms() - t0));
    }
}

fn main() {
    let f = std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock());
    let mut s = Session::new(&std::fs::read(&f).unwrap());
    s.boot(6000.0).unwrap();
    let mut r = R { s, a: Air::default(), txp: 0, answer: true, uart: vec![] };
    r.step(1500.0);
    r.trial("USB cable", true);
    r.s.set_cable(false); r.step(500.0);
    r.fnkey((4, 1), 80.0); r.step(2500.0);
    r.a.pair_request = true; r.step(1500.0);
    r.trial("Bluetooth 1, cable out", false);
    let lp = r.s.m.board.uart_tx[0].len();
    r.fnkey((4, 4), 80.0); r.step(1500.0);
    r.a.dongle = true; r.step(500.0);
    r.fnkey((4, 4), 3300.0); r.step(500.0);
    r.a.pair_request = true; r.step(1500.0);
    r.trial("2.4G, cable out", false);
    if std::env::var("KBLOG").is_ok() { for l in String::from_utf8_lossy(&r.s.m.board.uart_tx[0][lp..]).lines().filter(|l| !l.trim().is_empty() && !l.contains("processed")).take(80) { println!("   kb: {l}"); } }
    r.s.set_cable(true); r.step(2000.0);
    println!("\n(cable plugged back in while on 2.4G) [{}]", r.a.status(&mut r.s));
    for e in r.a.events.drain(..) { println!("   event: {e}"); }
}
