//! Who gets the knob, with Chilkey's ORIGINAL keyboard firmware and with the screen-link one (what the engine's
//! hold_knob / regular mode rely on). Original: the knob reaches the screen's own pages by itself AND the computer gets
//! volume (so the engine must hold it). Screen-link: screen mode = screen only, its mode slot (VIA 04 5 7 0) reads 0;
//! Calc + knob = computer mode, the slot reads non-zero. usage: knobfwd   (ND104_CI_FW = firmware to use)
//!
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
    let out = std::env::temp_dir().join("nd104-knobfwd").display().to_string();
    std::fs::create_dir_all(&out).unwrap();
    std::env::set_var("OUT", &out);
    let (mut ok, mut bad) = (0, 0);
    let fw = match std::env::var("ND104_CI_FW") {
        Ok(p) => std::path::PathBuf::from(p),
        Err(_) => {
            let o = nd104_core::config::FirmwareOptions::from_config(&nd104_core::config::Config::load());
            let off = nd104_core::firmware::official_path().unwrap();
            let p = std::path::Path::new(&out).join("fw.bin");
            nd104_core::firmware::build(&off, &o, &p, &mut |_| {}).expect("build");
            p
        }
    };
    for (name, kbfw, want_br) in [("ORIGINAL keyboard firmware", nd104_core::kbfirmware::OFFICIAL, 2u8), ("screen-link keyboard firmware", nd104_core::kbfirmware::BRIDGE, 1u8)] {
        println!("== {name}");
        let mcu = std::fs::read(&fw).unwrap();
        let mut kb = Session::used(kbfw, 100);
        kb.boot(6000.0).unwrap();
        let mut r = Rig { kb, sc: Screen::new(&mcu, &nd104_core::firmware::OFFICIAL_UI.to_vec()), tx_kb: 0, tx_sc: 0, inject: vec![], sent_at: vec![], q_seen: 0, lat: vec![] };
        r.sc.board.log_enabled = false;
        r.step(14000.0);
        let mut check = |c: bool, what: String| { if c { ok += 1 } else { bad += 1 } println!("  {}  {what}", if c { "PASS" } else { "FAIL" }); };
        let f = |r: &mut Rig, name: &str, n: u32| -> u32 { let v = r.rd(nd104_kbemu::nwoff::addr(name), n); let mut b = [0u8; 4]; b[..n as usize].copy_from_slice(&v); u32::from_le_bytes(b) };
        // where the PC reads it (protocol::knob_route): the same addresses as nwoff
        check(nd104_kbemu::nwoff::addr("br_ok") == 0x801F_6733 && nd104_kbemu::nwoff::addr("kb_knob") == 0x801F_6744, "knob_route reads the right fields".into());
        // Settings
        for _ in 0..40 { if r.active() == 8 { break; } r.fn_tap(PGUP); r.step(700.0); }
        check(r.active() == 8, format!("reached Settings (page {})", r.active()));
        r.step(3000.0);
        let br = r.rd(0x801F_6733, 1)[0];
        check(br == want_br, format!("on Settings the screen knows the keyboard firmware: {br} (want {want_br})"));
        let consumer = |r: &mut Rig| -> Vec<u16> { let mut out = vec![]; for ep in 0..8 { for rep in r.kb.take_reports(ep) { if rep.len() >= 3 && rep[0] == 4 { out.push(rep[1] as u16 | (rep[2] as u16) << 8); } } } out };
        let slot = |r: &mut Rig| -> u16 { let v = r.kb.via(&[4, 5, 7, 0]).unwrap_or_default(); if v.len() >= 6 { (v[4] as u16) << 8 | v[5] as u16 } else { 0xFFFF } };
        consumer(&mut r);
        let row0 = f(&mut r, "ds_row", 1);
        let kq0 = r.rd(0x801F_0010, 1)[0];
        r.turn(1);
        let row1 = f(&mut r, "ds_row", 1);
        let kq1 = r.rd(0x801F_0010, 1)[0];
        check(kq1 != kq0, format!("the screen's knob count (what the PC reads to tell) went up: {kq0} -> {kq1}"));
        let pc = consumer(&mut r);
        check(row1 == row0 + 1, format!("the keyboard's knob reaches Settings by itself ({row0} -> {row1}): the PC must not forward it"));
        if want_br == 2 {
            let mut fr = vec![0xA5, 0x3B, 0, 3, 33, 0xE9, 0x01]; let sm: u32 = fr[1..].iter().map(|&b| b as u32).sum(); fr.push(((sm ^ 0xFF) & 0xFF) as u8);
            r.inject = fr; r.step(700.0);
            let row2 = f(&mut r, "ds_row", 1);
            check(row2 == row1 + 1, format!("a knob code sent on by the PC (op 33) moves Settings too ({row1} -> {row2})"));
            check(pc.iter().any(|&c| c == 0xE9 || c == 0xEA), format!("original firmware also sends volume to the PC ({pc:x?}): the engine must hold it"));
        } else {
            check(!pc.iter().any(|&c| c == 0xE9 || c == 0xEA), format!("screen-link, screen mode: no volume to the PC ({pc:x?})"));
            check(slot(&mut r) == 0, format!("screen-link mode slot reads 0 in screen mode ({:#x})", slot(&mut r)));
            r.kb.key(CALC.0, CALC.1, true); r.step(60.0); r.tap(KNOB_PRESS); r.kb.key(CALC.0, CALC.1, false); r.step(800.0);
            let s2 = slot(&mut r);
            consumer(&mut r); r.turn(1); let pc2 = consumer(&mut r);
            check(s2 != 0 && pc2.iter().any(|&c| c == 0xE9 || c == 0xEA), format!("Calc + knob: computer mode (slot {s2:#x}), volume to the PC ({pc2:x?})"));
            r.kb.key(CALC.0, CALC.1, true); r.step(60.0); r.tap(KNOB_PRESS); r.kb.key(CALC.0, CALC.1, false); r.step(800.0);
            check(slot(&mut r) == 0, "Calc + knob again: back to screen mode".into());
        }
        check(r.alive(), "keyboard and screen still running".into());
    }
    println!("== {ok} passed, {bad} failed");
    std::process::exit(if bad == 0 { 0 } else { 1 });
}
