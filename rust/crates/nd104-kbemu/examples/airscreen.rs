//! PC -> keyboard -> screen -> keyboard -> PC, over USB, Bluetooth and 2.4G.
//! Sends the frames the engine sends (0x1C vendor reports carrying A5 frames) and traces every hop:
//! did the keyboard forward it on UART1, did the screen answer on UART1, did the answer reach the PC?
use nd104_core_free::*;
mod nd104_core_free {
    pub fn crc16_ccitt(d: &[u8]) -> u16 {
        let mut crc: u16 = 0xFFFF;
        for &b in d { crc ^= (b as u16) << 8; for _ in 0..8 { crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 }; } }
        crc
    }
    /// Same as nd104_core::frames::build_cmd.
    pub fn build_cmd(cmd: u8, payload: &[u8], kind: u8) -> Vec<u8> {
        let mut p = vec![0u8; 32];
        p[8] = 0xA5; p[9] = cmd; p[10] = 0; p[11] = payload.len() as u8;
        p[12..12 + payload.len()].copy_from_slice(payload);
        let sum: u32 = p[9..].iter().map(|&b| b as u32).sum();
        p[12 + payload.len()] = ((sum ^ 0xFF) & 0xFF) as u8;
        p[0] = 0x1C; p[1] = kind; p[5] = (4 + payload.len() + 1) as u8;
        let crc = crc16_ccitt(&p);
        p[6] = (crc & 0xFF) as u8; p[7] = (crc >> 8) as u8;
        p
    }
}
use nd104_kbemu::screen::Screen;
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;

struct Rig { kb: Session, sc: Screen, air: Air, tx_kb: usize, tx_sc: usize, to_screen: Vec<u8>, to_kb: Vec<u8> }

impl Rig {
    fn step(&mut self, ms: f64) {
        let mut t = 0.0;
        while t < ms {
            self.kb.run_ms(2.0);
            self.air.tick(&mut self.kb);
            let tx = &self.kb.m.board.uart_tx[1];
            if tx.len() < self.tx_kb { self.tx_kb = 0; }
            if tx.len() > self.tx_kb { let b = tx[self.tx_kb..].to_vec(); self.to_screen.extend(&b); self.sc.board.uart_rx[1].extend(b); self.tx_kb = tx.len(); }
            let target = self.sc.board.cycles + 240_000;
            while self.sc.board.cycles < target && self.sc.halted.is_none() { self.sc.run(20_000); }
            let tx = &self.sc.board.uart_tx[1];
            if tx.len() > self.tx_sc { let b: Vec<u8> = tx[self.tx_sc..].to_vec(); self.to_kb.extend(&b); self.kb.m.board.uart_rx[1].extend(b); self.tx_sc = tx.len(); }
            t += 2.0;
        }
    }
    fn fnkey(&mut self, k: (usize, usize), hold: f64) {
        self.kb.key(5, 10, true); self.step(30.0); self.kb.key(k.0, k.1, true); self.step(hold);
        self.kb.key(k.0, k.1, false); self.step(30.0); self.kb.key(5, 10, false); self.step(30.0);
    }
    /// Send one vendor report on the current link; return (ms until the PC got a reply with A5 3B at [8..], reply).
    fn send(&mut self, usb: bool, pkt: Vec<u8>, wait_ms: f64) -> Option<(f64, Vec<u8>)> {
        self.kb.take_reports(2); self.air.vendor_in.clear();
        if usb { self.kb.m.usb.out_queue.push_back((2, pkt)); } else { self.air.to_keyboard.push_back(pkt); }
        let t0 = self.kb.ms();
        while self.kb.ms() - t0 < wait_ms {
            self.step(2.0);
            let got: Vec<Vec<u8>> = if usb { self.kb.take_reports(2) } else { self.air.vendor_in.drain(..).collect() };
            if let Some(r) = got.into_iter().find(|r| r.len() >= 13 && r[8] == 0xA5) { return Some((self.kb.ms() - t0, r)); }
        }
        None
    }
}

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }

fn trial(r: &mut Rig, name: &str, usb: bool) {
    println!("\n=== {name} ===  [{}]", r.air.status(&mut r.kb));
    for e in r.air.events.drain(..) { println!("   event: {e}"); }
    // 1. stock time sync (fire and forget)
    r.to_screen.clear(); r.to_kb.clear();
    r.send(usb, build_cmd(0x38, &[0, 1, 0x07, 0xEA, 12, 11, 12, 34, 56, 5], 3), 300.0);
    println!("time sync 0x38   keyboard->screen UART: {}", if r.to_screen.is_empty() { "NOTHING".into() } else { hex(&r.to_screen[..r.to_screen.len().min(24)]) });
    // 2. patched query (needs the screen's answer)
    for what in [0u8, 8] {
        r.to_screen.clear(); r.to_kb.clear();
        let rep = r.send(usb, build_cmd(0x3B, &[11, what], 2), 1500.0);
        println!("query 3B [11,{what}]  ->screen: {}", if r.to_screen.is_empty() { "NOTHING".into() } else { hex(&r.to_screen[..r.to_screen.len().min(20)]) });
        println!("                  screen->kb: {}", if r.to_kb.is_empty() { "NOTHING".into() } else { hex(&r.to_kb[..r.to_kb.len().min(20)]) });
        match rep { Some((ms, rr)) => println!("                  PC got reply after {ms:.0} ms: {}", hex(&rr[..16])), None => println!("                  PC got NO reply within 1.5 s") }
    }
    // 3. throughput: 30 status queries back to back
    let t0 = r.kb.ms(); let mut ok = 0;
    for _ in 0..30 { if r.send(usb, build_cmd(0x3B, &[11, 0], 2), 600.0).is_some() { ok += 1; } }
    let dt = r.kb.ms() - t0;
    println!("30 queries: {ok} answered in {:.0} ms ({:.1} round trips/s)", dt, ok as f64 * 1000.0 / dt);
}

fn main() {
    let home = std::env::var("HOME").unwrap();
    let scr = std::env::args().nth(1).unwrap_or(format!("{home}/.config/nd104/firmware/nd104-custom.bin"));
    let kbf = std::env::args().nth(2).unwrap_or(nd104_kbemu::fwpaths::stock());
    let mcu = std::fs::read(&scr).unwrap();
    let ui = std::fs::read(format!("{home}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    println!("keyboard fw: {kbf}\nscreen fw:   {scr}");
    let mut kb = Session::new(&std::fs::read(&kbf).unwrap());
    kb.boot(6000.0).unwrap();
    let mut sc = Screen::new(&mcu, &ui);
    sc.board.log_enabled = false;
    let mut r = Rig { kb, sc, air: Air::default(), tx_kb: 0, tx_sc: 0, to_screen: vec![], to_kb: vec![] };
    r.step(9000.0);
    trial(&mut r, "USB cable", true);
    // Bluetooth 1: unplug, Fn+Z, pair
    r.kb.set_cable(false); r.step(500.0);
    r.fnkey((4, 1), 80.0); r.step(2500.0);
    r.air.pair_request = true; r.step(1500.0);
    trial(&mut r, "Bluetooth 1 (cable out)", false);
    // 2.4G
    r.fnkey((4, 4), 80.0); r.step(1500.0);
    r.air.dongle = true; r.step(500.0);
    r.fnkey((4, 4), 3300.0); r.step(500.0);
    r.air.pair_request = true; r.step(1500.0);
    trial(&mut r, "2.4G receiver (cable out)", false);
    // wireless but cable back in (charging) - common real situation
    r.kb.set_cable(true); r.step(1500.0);
    trial(&mut r, "2.4G with cable plugged in for charging", false);
    let log = String::from_utf8_lossy(&r.kb.m.board.uart_tx[0]).to_string();
    if std::env::var("KBLOG").is_ok() { for l in log.lines().rev().take(60).collect::<Vec<_>>().into_iter().rev() { println!("kb: {l}"); } }
}
