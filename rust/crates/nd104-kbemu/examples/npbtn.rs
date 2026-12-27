//! Spotify page: step the knob across the buttons, a picture each (highlighted buttons). usage: npbtn <screen.bin>
use nd104_kbemu::screen::Screen;
use nd104_kbemu::session::Session;

struct Rig { kb: Session, sc: Screen, tk: usize, ts: usize, inject: Vec<u8> }
impl Rig {
    fn step(&mut self, ms: f64) {
        let mut t = 0.0;
        while t < ms {
            self.kb.run_ms(2.0);
            let tx = &self.kb.m.board.uart_tx[1];
            let mut i = self.tk;
            while i < tx.len() {                          // whole keyboard frames only, so a test frame never lands inside one
                if tx[i] != 0xA5 { self.sc.board.uart_rx[1].push_back(tx[i]); i += 1; continue; }
                if i + 4 > tx.len() { break; }
                let end = i + 4 + tx[i + 3] as usize + 1;
                if end > tx.len() { break; }
                self.sc.board.uart_rx[1].extend(tx[i..end].iter().copied());
                i = end;
            }
            self.tk = i;
            if !self.inject.is_empty() { let f = std::mem::take(&mut self.inject); self.sc.board.uart_rx[1].extend(f); }
            let target = self.sc.board.cycles + 240_000;
            while self.sc.board.cycles < target && self.sc.halted.is_none() { self.sc.run(20_000); }
            let tx = &self.sc.board.uart_tx[1];
            if tx.len() > self.ts { let b = tx[self.ts..].to_vec(); self.kb.m.board.uart_rx[1].extend(b); self.ts = tx.len(); }
            t += 2.0;
        }
    }
    /// A 0x3B command to the screen; returns its status byte (FE ok, FC not built in).
    fn cmd(&mut self, p: &[u8]) -> Option<u8> {
        let mut f = vec![0xA5, 0x3B, 0, p.len() as u8]; f.extend_from_slice(p);
        let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8);
        let t0 = self.sc.board.uart_tx[1].len();
        self.inject = f;
        for _ in 0..40 {
            self.step(100.0);
            let out = &self.sc.board.uart_tx[1][t0..];
            if let Some(w) = out.windows(5).find(|x| x[0] == 0xA5 && x[1] == 0x3B && x[2] == 0) { return Some(w[4]); }
        }
        None
    }
    fn turn(&mut self, n: i32) { for _ in 0..n.abs() { self.kb.knob(n.signum(), 3.0); self.step(400.0); } self.step(1500.0); }
    fn shot(&mut self, name: &str) {
        let dir = std::env::var("OUT").unwrap_or(".".into());
        let rgb = self.sc.board.panel.visible_rgb(320, 172);
        std::fs::write(format!("{dir}/{name}.png"), nd104_kbemu::panel::png(320, 172, &rgb)).unwrap();
    }
}

fn main() {
    let h = std::env::var("HOME").unwrap();
    let a: Vec<String> = std::env::args().collect();
    let mcu = std::fs::read(&a[1]).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut kb = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    kb.boot(6000.0).unwrap();
    let mut r = Rig { kb, sc: Screen::new(&mcu, &ui), tk: 0, ts: 0, inject: vec![] };
    r.sc.board.log_enabled = false;
    r.step(12000.0);
    println!("goto spotify {:02x?}", r.cmd(&[28, 0, 1]));
    r.step(3000.0); r.shot("np00");
    let mut k = 1;
    for flags in [0u8, 0b101] {                           // shuffle and liked off, then on
        r.cmd(&[14, flags, 50]);
        for sel in 0u8..7 { r.cmd(&[12, sel]); r.step(800.0); r.shot(&format!("np{k:02}")); k += 1; }
    }
    r.cmd(&[12, 0xFF]); r.cmd(&[14, 0b10, 50]); r.step(800.0); r.shot(&format!("np{k:02}"));   // volume mode lights the volume button
    println!("screen alive at the end: {}", r.sc.halted.is_none());
}
