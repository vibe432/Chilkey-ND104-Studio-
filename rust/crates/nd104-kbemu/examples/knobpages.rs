//! Every screen page with the keyboard in screen mode (screen-keys-knob): turn right, left, press, Calc, and the PC
//! collects them with query 0x54 (all pages but Settings, which uses them itself).
use nd104_kbemu::screen::Screen;
use nd104_kbemu::session::Session;

const FN: (usize, usize) = (5, 10);
const PGUP: (usize, usize) = (6, 4);
const CALC: (usize, usize) = (7, 12);
const KNOB_PRESS: (usize, usize) = (6, 9);

struct Rig { kb: Session, sc: Screen, tx_kb: usize, tx_sc: usize, inject: Vec<u8>, sent_at: Vec<f64>, q_seen: u32, lat: Vec<f64> }
impl Rig {
    fn step(&mut self, ms: f64) {
        let mut t = 0.0;
        while t < ms {
            self.kb.run_ms(2.0);
            let tx = &self.kb.m.board.uart_tx[1];
            if tx.len() < self.tx_kb { self.tx_kb = 0; }
            // whole keyboard frames only (A5 cmd 00 len payload chk), so a test frame never lands inside one
            let mut i = self.tx_kb;
            while i < tx.len() {
                if tx[i] != 0xA5 { self.sc.board.uart_rx[1].push_back(tx[i]); i += 1; continue; }
                if i + 4 > tx.len() { break; }
                let end = i + 4 + tx[i + 3] as usize + 1;
                if end > tx.len() { break; }
                if tx[i + 1] == 0x3A && end - i == 8 && tx[i + 5] != 0 { self.sent_at.push(self.kb.ms()); }
                if std::env::var("BTRACE").is_ok() && tx[i + 1] == 0x3D { println!("      kb->screen at {:.0} ms: {:02x?}", self.kb.ms(), &tx[i..(i + 12).min(end)]); }
                if std::env::var("TRACE").is_ok() && tx[i + 1] != 0x35 { println!("      kb->screen at {:.0} ms: {:02x?}", self.kb.ms(), &tx[i..end]); }
                self.sc.board.uart_rx[1].extend(tx[i..end].iter().copied());
                i = end;
            }
            self.tx_kb = i;
            if !self.inject.is_empty() { let f = std::mem::take(&mut self.inject); self.sc.board.uart_rx[1].extend(f); }
            let target = self.sc.board.cycles + 240_000;
            while self.sc.board.cycles < target && self.sc.halted.is_none() { self.sc.run(20_000); }
            let tx = &self.sc.board.uart_tx[1];
            if std::env::var("BTRACE").is_ok() && tx.len() > self.tx_sc { let b = &tx[self.tx_sc..]; let mut i = 0; while i + 1 < b.len() { if b[i] == 0xA5 && (b[i + 1] == 0x3C || b[i + 1] == 0x3D) { println!("      screen->kb at {:.0} ms: {:02x?}", self.kb.ms(), &b[i..(i + 12).min(b.len())]); } i += 1; } }
            if tx.len() > self.tx_sc { let b: Vec<u8> = tx[self.tx_sc..].to_vec(); self.kb.m.board.uart_rx[1].extend(b); self.tx_sc = tx.len(); }
            t += 2.0;
            if std::env::var("BACKLOG").is_ok() && (self.kb.ms() as u64) % 1000 < 2 { println!("      t={:.0} screen rx backlog {} bytes", self.kb.ms(), self.sc.board.uart_rx[1].len()); }
            let q = { let v = self.sc.peek(0x801F_0010, 4); u32::from_le_bytes([v[0], v[1], v[2], v[3]]) };
            if q < self.q_seen { self.q_seen = 0; }
            while self.q_seen < q { self.q_seen += 1; if !self.sent_at.is_empty() { let a = self.sent_at.remove(0); self.lat.push(self.kb.ms() - a); } }
        }
    }
    fn tap(&mut self, k: (usize, usize)) { self.kb.key(k.0, k.1, true); self.step(50.0); self.kb.key(k.0, k.1, false); self.step(2600.0); self.trace(&format!("tap r{}c{}", k.0, k.1)); }
    fn trace(&mut self, what: &str) {
        if std::env::var("TRACE").is_err() { return; }
        let a = self.active(); let q = self.rd(0x801F_0010, 4);
        println!("      [{what}] page {a}, knob codes queued {}", u32::from_le_bytes(q.try_into().unwrap()));
    }
    fn fn_tap(&mut self, k: (usize, usize)) { self.kb.key(FN.0, FN.1, true); self.step(40.0); self.tap(k); self.kb.key(FN.0, FN.1, false); self.step(200.0); }
    fn turn(&mut self, n: i32) { for _ in 0..n.abs() { self.kb.knob(n.signum(), 3.0); self.step(400.0); } self.step(2600.0); self.trace(&format!("turn {n}")); }
    fn rd(&mut self, a: u32, n: u32) -> Vec<u8> { self.sc.peek(a, n) }
    fn active(&mut self) -> u32 { let v = self.rd(0x801F_000C, 4); u32::from_le_bytes([v[0], v[1], v[2], v[3]]) }
    fn shot(&mut self, name: &str) {
        let dir = std::env::var("OUT").unwrap_or(".".into());
        let rgb = self.sc.board.panel.visible_rgb(320, 172);
        std::fs::write(format!("{dir}/{name}.png"), nd104_kbemu::panel::png(320, 172, &rgb)).unwrap();
    }
    fn alive(&self) -> bool { self.sc.halted.is_none() && self.kb.m.halted.is_none() }
}


fn main() {
    let h = std::env::var("HOME").unwrap();
    let scr = std::env::args().nth(1).expect("screen firmware .bin");
    let kbf = std::env::args().nth(2).unwrap_or(format!("{h}/nd104/keyboard-firmware/mods/VN001_V3.0.14_screen-keys-knob.bin"));
    let mcu = std::fs::read(&scr).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut kb = Session::used(&std::fs::read(&kbf).unwrap(), 100);
    kb.boot(6000.0).unwrap();
    let mut r = Rig { kb, sc: Screen::new(&mcu, &ui), tx_kb: 0, tx_sc: 0, inject: vec![], sent_at: vec![], q_seen: 0, lat: vec![] };
    r.sc.board.log_enabled = false;
    r.step(14000.0);
    let q = |r: &mut Rig, w: u8| -> u8 {
        let f = { let mut f = vec![0xA5, 0x3B, 0, 2, 11, w]; let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f };
        for _ in 0..3 {
            let t0 = r.sc.board.uart_tx[1].len();
            r.inject = f.clone();
            let mut out = vec![];
            for _ in 0..60 { r.step(100.0); out = r.sc.board.uart_tx[1][t0..].to_vec(); if out.windows(5).any(|x| x[0] == 0xA5 && x[1] == 0x3B && x[2] == 0) { break; } }
            if let Some(v) = out.windows(5).find(|x| x[0] == 0xA5 && x[1] == 0x3B && x[2] == 0).map(|x| x[4]) { return v; }
        }
        0xEE
    };
    let (mut ok, mut bad) = (0, 0);
    println!("query 0x55 (understood): {}", q(&mut r, 0x55));
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..24 {
        r.fn_tap(PGUP); r.step(1500.0);
        let a = r.active();
        if a == 0 || !seen.insert(a) { continue; }
        while q(&mut r, 0x54) != 0 {}                       // empty it
        r.turn(1); r.turn(-1); r.tap(KNOB_PRESS); r.tap(CALC);
        let got: Vec<u8> = (0..5).map(|_| q(&mut r, 0x54)).collect();
        let want: Vec<u8> = if a == 3 || a == 8 || a == 14 { vec![0; 5] } else { vec![1, 2, 3, 4, 0] };   // Pomodoro, Settings and DVD use the knob on the screen itself
        let pass = got == want;
        if pass { ok += 1 } else { bad += 1 }
        println!("  {}  page {a:2}: PC collects {:?} (want {:?})", if pass { "PASS" } else { "FAIL" }, got, want);
        r.shot(&format!("knobpage_{a}"));
    }
    println!("alive {} == {ok} passed, {bad} failed", r.alive());
}
