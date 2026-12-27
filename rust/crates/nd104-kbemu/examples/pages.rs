//! Every screen of a screen firmware, as the PC's "show this screen" sees it: two pictures 1.5 s apart each,
//! and on the clock page every built-in style. Stock keyboard firmware, cable in. Pictures to $OUT.
//! usage: pages <screen.bin> <S1|S2|S3>
use nd104_kbemu::screen::Screen;
use nd104_kbemu::session::Session;

struct Rig { kb: Session, sc: Screen, tk: usize, ts: usize, inject: Vec<u8>, prof: Option<std::collections::HashMap<u32, u32>> }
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
            if let Some(p) = self.prof.as_mut() {               // PROF: sample where the screen's CPU is, every ~500 instructions
                while self.sc.board.cycles < target && self.sc.halted.is_none() { self.sc.run(500); *p.entry(self.sc.cpu.r[15]).or_default() += 1; }
            } else {
                while self.sc.board.cycles < target && self.sc.halted.is_none() { self.sc.run(20_000); }
            }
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
    let mut r = Rig { kb, sc: Screen::new(&mcu, &ui), tk: 0, ts: 0, inject: vec![], prof: None };
    r.sc.board.log_enabled = false;
    r.step(12000.0);
    if let Ok(h) = std::env::var("ACCENT") { let c = u32::from_str_radix(&h, 16).unwrap(); r.cmd(&[29, (c >> 16) as u8, (c >> 8) as u8, c as u8]); r.step(1500.0); }   // ACCENT=rrggbb: try the pages in that accent
    if std::env::var("FC").is_ok() {                        // a week of forecast, as the engine sends it
        let days: [(&str, u8, i16, i16); 7] = [("Today", 6, 49, 35), ("Mon", 1, 61, 35), ("Tue", 2, 61, 37), ("Wed", 3, 57, 49), ("Thu", 4, 59, -2), ("Fri", 8, 108, 49), ("Sat", 9, 60, 51)];
        for (i, (n, ic, hi, lo)) in days.iter().enumerate() {
            let (hi, lo) = (*hi as u16, *lo as u16);
            let mut p = vec![5, i as u8, *ic, (hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8, 0];
            p.extend(n.bytes()); r.cmd(&p);
        }
        r.cmd(&[6]); r.step(500.0);
    }
    println!("at start: graphics free {:?} KB", r.cmd(&[11, 0x40]).map(|v| v as u32 * 4));
    let pages: Vec<(&str, u8)> = match a[2].as_str() {
        "S0" => vec![("clock", 16), ("settings", 8), ("clock", 16)],
        "SS" => vec![("clock", 16), ("settings", 8), ("settings", 8), ("settings", 8)],
        "SW" => vec![("clock", 16), ("weather", 17), ("clock", 16), ("weather", 17)],
        "S1" => vec![("clock", 16), ("weather", 17), ("settings", 8)],
        "S2" => vec![("clock", 16), ("weather", 17), ("image", 18), ("gif", 19), ("spotify", 1), ("system", 2), ("pomodoro", 3), ("wifi", 4),
                     ("notes", 5), ("drives", 6), ("radar", 13), ("settings", 8)],
        _ => vec![("pet", 7), ("tank", 12), ("app_moon", 32), ("app_crypto", 33), ("app_agenda", 34), ("app_typing", 35),
                  ("app_clipboard", 36), ("app_dice", 37), ("app_visualizer", 38), ("app_notify", 39)],
    };
    for (name, code) in pages {
        let st = r.cmd(&[28, 0, code]);
        if std::env::var("PROF").ok().as_deref() == Some(name) && r.prof.is_none() {
            r.step(1500.0); r.prof = Some(Default::default()); r.step(4000.0);
            let mut v: Vec<(u32, u32)> = r.prof.take().unwrap().into_iter().collect(); v.sort_by(|a, b| b.1.cmp(&a.1));
            let f = format!("{}/prof.txt", std::env::var("OUT").unwrap());
            std::fs::write(&f, v.iter().map(|(a, n)| format!("{a:08x} {n}\n")).collect::<String>()).unwrap();
        }
        r.step(3500.0); r.shot(name); r.step(1500.0); r.shot(&format!("{name}_b"));
        let free = r.cmd(&[11, 0x40]).map(|v| v as u32 * 4);
        let stall: u32 = (0..4u8).map(|i| r.cmd(&[11, 0x80 + 44 + i]).unwrap_or(0) as u32).enumerate().fold(0, |a, (i, b)| a | b << (8 * i));
        let build: u32 = (0..4u8).map(|i| r.cmd(&[11, 0x80 + 56 + i]).unwrap_or(0) as u32).enumerate().fold(0, |a, (i, b)| a | b << (8 * i));
        println!("{name:15} longest freeze so far {stall} ms (slowest page build {build} ms)");
        if std::env::var("DBG").is_ok() { let v: Vec<u32> = (0..3u8).map(|i| r.cmd(&[11, 0x50 + i]).unwrap_or(0) as u32).collect();
            println!("{:15} scene draw {} ms, rows repainted {}, settings compose {} ms", "", v[0] * 4, v[1] * 4, v[2] * 4); }
        r.cmd(&[17]);
        println!("{name:15} answer {:02x?}  graphics free {:?} KB  {}", st, free, if r.sc.halted.is_some() { "SCREEN STOPPED" } else { "" });
    }
    if a[2] == "S1" {
        r.cmd(&[28, 0, 16]); r.step(2000.0);
        for s in 0u8..=30 {
            let st = r.cmd(&[30, s]);
            r.step(3000.0); r.shot(&format!("style{s:02}")); r.step(1500.0); r.shot(&format!("style{s:02}_b"));
            println!("style {s:2}  answer {:02x?}  {}", st, if r.sc.halted.is_some() { "SCREEN STOPPED" } else { "" });
        }
    }
    println!("screen alive at the end: {}", r.sc.halted.is_none());
}
