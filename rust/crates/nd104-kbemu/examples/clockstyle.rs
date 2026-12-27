//! Every screen of a screen firmware, as the PC's "show this screen" sees it: two pictures 1.5 s apart each,
//! and on the clock page every built-in style. Stock keyboard firmware, cable in. Pictures to $OUT.
//! usage: clockstyle <screen.bin> <style> [frames] [layout 0-2] [side 0-1]: one clock style, a picture every 0.7 s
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
    // style: a number, a comma list, or "all" (every style built in)
    let styles: Vec<u8> = if a[2] == "all" { (0..=30).collect() } else { a[2].split(',').map(|x| x.parse().unwrap()).collect() };
    let frames: usize = a.get(3).map(|x| x.parse().unwrap()).unwrap_or(4);
    let layout: u8 = a.get(4).map(|x| x.parse().unwrap()).unwrap_or(0);   // 0 classic, 1 big, 2 banner
    let side: u8 = a.get(5).map(|x| x.parse().unwrap()).unwrap_or(0);     // 0 left, 1 right
    if let Ok(t) = std::env::var("TIME") {                                  // TIME=21:09: set the clock first (what the engine sends)
        let (h, m) = t.split_once(':').unwrap();
        let mut f = vec![0xA5, 0x38, 0, 10, 0, 1, 7, 0xEA, 12, 27, h.parse().unwrap(), m.parse().unwrap(), 0, 6];
        let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8);
        r.inject = f; r.step(1500.0);
    }
    r.cmd(&[28, 0, 16]); r.step(2000.0);
    for style in styles {
        let st = r.cmd(&[30, style, layout, side, 0, if std::env::var("STILL").is_ok() { 2 } else { 0 }]);   // STILL: faces held still
        if st != Some(0xFE) { continue; }
        println!("style {style} answer {:02x?}", st);
        r.step(2500.0);
        for k in 0..frames { r.shot(&format!("s{style:02}_L{layout}{side}_{k}")); r.step(700.0); }
        let d = r.sc.peek(0x801F_FF00 + 11 * 4, 4); println!("style {style} longest stall so far {} ms", u32::from_le_bytes([d[0], d[1], d[2], d[3]]));
    }
    println!("screen alive at the end: {}", r.sc.halted.is_none());
}
