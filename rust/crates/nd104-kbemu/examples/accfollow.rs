//! (rig copied from ondevice.rs) On-device Settings, computer OFF: stock keyboard firmware + a screen firmware, linked over their UARTs.
//! Fn+PgUp to the Settings page, then the knob (turn / press) and Calc run the menu. Checks the screen picture,
//! the saved record in the screen's flash (0x7E000), that nothing else in flash was touched, and that the choices
//! come back after a power cycle. Pictures go to $OUT (default the current folder).
//! usage: ondevice <screen.bin> [keyboard.bin]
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

fn check(ok: &mut u32, bad: &mut u32, cond: bool, what: &str) {
    if cond { *ok += 1; println!("  PASS  {what}"); } else { *bad += 1; println!("  FAIL  {what}"); }
}


fn main() {
    let h = std::env::var("HOME").unwrap();
    let scr = std::env::args().nth(1).expect("screen firmware .bin");
    let kbf = std::env::args().nth(2).expect("keyboard firmware .bin");
    let mcu = std::fs::read(&scr).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let (mut ok, mut bad) = (0u32, 0u32);
    let mut kb = Session::used(&std::fs::read(&kbf).unwrap(), 80);
    kb.boot(6000.0).unwrap();
    let mut r = Rig { kb, sc: Screen::new(&mcu, &ui), tx_kb: 0, tx_sc: 0, inject: vec![], sent_at: vec![], q_seen: 0, lat: vec![] };
    r.sc.board.log_enabled = false;
    r.step(9000.0);
    let acc = |r: &mut Rig| { let a = r.rd(nd104_kbemu::nwoff::addr("accent"), 4); u32::from_le_bytes([a[0], a[1], a[2], a[3]]) };
    let style = |r: &mut Rig| r.rd(nd104_kbemu::nwoff::addr("clk_style"), 1)[0];
    let clk_acc: [u32; 31] = [0, 0xFF8A3D, 0, 0x61CED8, 0x5ACBFF, 0xF5C542, 0, 0xFFD666, 0xFFB23F, 0x9BE15D, 0, 0xD71921, 0xFF3D9A, 0xFBA43C, 0xFF2BD6, 0xFF2E93, 0xE6197F, 0xFF3D7F, 0, 0, 0xFF6A2A, 0xE8743B, 0x6A9BFF, 0xA78BFA, 0xE7BC51, 0xFF4FA3, 0xE7A429, 0xF870AF, 0xF29BB0, 0xD89A3D, 0xEA4A55];   // CLK_PAL[..][0]
    let clk_alt: [u32; 31] = [0x60A5FA, 0xFFB560, 0x94A3B8, 0x5AEBFF, 0xFF5C5C, 0xFF8FBA, 0, 0xFF8FBA, 0x3FD5FF, 0xD8FF8A, 0, 0, 0xFFC93D, 0xF26B32, 0x2DE2E6, 0x29E0FF, 0xFF7A00, 0x2EC4B6, 0xE5E5E5, 0x22C55E, 0xFFD23F, 0xFFC23C, 0xFFD23F, 0xFFD970, 0xE8A08C, 0x2F8BFF, 0xC0172E, 0xB9A2FF, 0xE5484D, 0x3CFF6B, 0x3E8EDB];   // CLK_PAL[..][1]
    let accents = [0xA78BFAu32, 0x22C55E, 0x38BDF8, 0xF472B6, 0xFB923C, 0x2DD4BF, 0xF87171, 0xFACC15];
    let mut steps = 0;
    while r.active() != 8 && steps < 25 { r.fn_tap(PGUP); r.step(1500.0); steps += 1; }
    check(&mut ok, &mut bad, r.active() == 8, "Settings reached");
    let goto = |r: &mut Rig, target: u8| { for _ in 0..8 { let cur = r.rd(nd104_kbemu::nwoff::addr("ds_row"), 1)[0]; if cur == target { break; } r.turn(target as i32 - cur as i32); } };
    goto(&mut r, 0);
    let a0 = acc(&mut r);
    let pos = accents.iter().position(|&c| c == a0);
    let i0 = pos.unwrap_or(4) as i32;                      // nothing saved yet: Match clock falls back on orange (index 4)
    let turns = match pos { Some(p) => 8 - p as i32, None => 9 };   // unset: the first turn lands on Purple
    println!("        start accent {a0:06x} (index {i0}), style {}", style(&mut r));
    r.tap(KNOB_PRESS); r.turn(turns); r.tap(KNOB_PRESS); r.step(2500.0); r.shot("acc_match");
    let rec = r.sc.board.flash[0x7E000..0x7E010].to_vec();
    check(&mut ok, &mut bad, rec[4] == 8 && rec[10] == i0 as u8, &format!("Match clock saved (record accent {} base {}, expected 8 / {i0})", rec[4], rec[10]));
    goto(&mut r, 2);
    for _ in 0..6 {
        r.tap(KNOB_PRESS); r.turn(1); r.tap(CALC); r.step(2500.0);
        let st = style(&mut r) as usize; let a = acc(&mut r);
        let want = if clk_acc[st] != 0 { clk_acc[st] } else if pos.is_some() { a0 } else { 0xFB923C };
        check(&mut ok, &mut bad, a == want, &format!("style {st}: accent {a:06x} (expected {want:06x})"));
        r.shot(&format!("acc_style{st:02}"));
    }
    // Match colour (row 1): a press steps to the face's second colour, saved; another face starts from its main one again
    goto(&mut r, 1); r.tap(KNOB_PRESS); r.step(2500.0); r.shot("acc_pick");
    let st = style(&mut r) as usize; let a = acc(&mut r); let rec = r.sc.board.flash[0x7E000..0x7E010].to_vec();
    check(&mut ok, &mut bad, a == clk_alt[st] && rec[11] == 1, &format!("Match colour: style {st} accent {a:06x} (expected {:06x}), saved pick {}", clk_alt[st], rec[11]));
    goto(&mut r, 2); r.tap(KNOB_PRESS); r.turn(1); r.tap(CALC); r.step(2500.0);
    let st2 = style(&mut r) as usize; let a2 = acc(&mut r);
    let want2 = if clk_acc[st2] != 0 { clk_acc[st2] } else if pos.is_some() { a0 } else { 0xFB923C };
    check(&mut ok, &mut bad, a2 == want2, &format!("next face {st2} starts from its main colour {a2:06x} (expected {want2:06x})"));
    println!("{ok} passed, {bad} failed");
}
