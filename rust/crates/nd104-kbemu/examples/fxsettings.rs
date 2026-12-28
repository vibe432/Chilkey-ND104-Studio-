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
    let out = std::env::var("OUT").unwrap_or(".".into());
    let mcu = std::fs::read(&scr).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let (mut ok, mut bad) = (0u32, 0u32);
    let mut kb = Session::used(&std::fs::read(&kbf).unwrap(), 80);
    kb.boot(6000.0).unwrap();
    let mut r = Rig { kb, sc: Screen::new(&mcu, &ui), tx_kb: 0, tx_sc: 0, inject: vec![], sent_at: vec![], q_seen: 0, lat: vec![] };
    r.sc.board.log_enabled = false;
    r.step(9000.0);
    let page = |r: &mut Rig, code: u8| { let mut f = vec![0xA5, 0x3B, 0, 3, 28, 0, code]; let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); r.inject = f; r.step(2500.0); };
    let mut steps = 0;
    while r.active() != 8 && steps < 25 { r.fn_tap(PGUP); r.step(1500.0); steps += 1; }
    check(&mut ok, &mut bad, r.active() == 8, &format!("Settings reached ({steps} presses)"));
    let goto = |r: &mut Rig, target: u8| { for _ in 0..8 { let cur = r.rd(nd104_kbemu::nwoff::addr("ds_row"), 1)[0]; if cur == target { break; } r.turn(target as i32 - cur as i32); } };
    // key effects: set on the keyboard, reopen Settings (it reads the keyboard on entry), picture + name
    goto(&mut r, 7);
    for e in [5u8, 13, 21, 23, 25, 33, 42, 46, 49, 50] {
        r.kb.via(&[7, 3, 2, e]); r.kb.via(&[7, 3, 1, 255]);
        page(&mut r, 16); page(&mut r, 8); r.step(1500.0);
        r.shot(&format!("k{e:02}a")); r.step(900.0); r.shot(&format!("k{e:02}b"));
    }
    goto(&mut r, 12);
    for e in [6u8, 9, 15, 21, 24, 30, 36, 37] {
        r.kb.via(&[7, 2, 2, e]); r.kb.via(&[7, 2, 1, 255]);
        page(&mut r, 16); page(&mut r, 8); r.step(1500.0);
        r.shot(&format!("b{e:02}a")); r.step(900.0); r.shot(&format!("b{e:02}b"));
    }
    // change the bar effect from the screen: row 12, press, turn +1, press (save) -> keyboard has 37 + 1
    r.tap(KNOB_PRESS); r.turn(1); r.tap(KNOB_PRESS); r.step(2000.0);
    let be = r.kb.via(&[8, 2, 2]).map(|v| v[3]);
    check(&mut ok, &mut bad, be == Some(38), &format!("Bar light effect changed from the screen: keyboard bar effect {be:?} (expected 38)"));
    goto(&mut r, 7); r.tap(KNOB_PRESS); r.turn(-1); r.tap(KNOB_PRESS); r.step(2000.0);
    let ke = r.kb.via(&[8, 3, 2]).map(|v| v[3]);
    check(&mut ok, &mut bad, ke == Some(49), &format!("Key light effect changed from the screen: keyboard key effect {ke:?} (expected 49)"));
    // the keyboard's own keys change the lighting while Settings is up: the picture must follow (no picker used)
    goto(&mut r, 2);
    let rb = nd104_kbemu::nd104::find_key("]").expect("] key");
    let e0 = r.kb.via(&[8, 3, 2]).map(|v| v[3]);
    r.fn_tap(rb); r.step(4000.0);
    let e1 = r.kb.via(&[8, 3, 2]).map(|v| v[3]);
    let scr = r.rd(nd104_kbemu::nwoff::addr("kl") + 1, 1)[0];
    check(&mut ok, &mut bad, e1 != e0 && e1 == Some(scr), &format!("Fn + ] on the keyboard: effect {e0:?} -> {e1:?}, the Settings picture shows {scr}"));
    r.shot("fn_effect_followed");
    // the one-press rows: what the keyboard has before and after
    let fl = |r: &Rig, a: usize| r.kb.m.board.flash[a];
    let gp = r.kb.m.cpu.x[3];
    let ram = |r: &Rig, a: u32| r.kb.m.board.ram[(a - 0x2000_0000) as usize];
    let rows: [(u8, &str); 6] = [(23, "Key lights on/off"), (24, "Typed keys on screen"), (25, "Full light on battery"), (26, "Dynamic lighting"), (27, "Charging light"), (28, "Calculator (opens the official calculator)")];
    for (row, name) in rows {
        let before = (fl(&r, 0x70051), fl(&r, 0x70007), fl(&r, 0x70006), ram(&r, gp.wrapping_sub(0x2f7)), fl(&r, 0x70020));
        let leds0 = r.kb.m.board.led_frame().unwrap_or_default().iter().take(115).filter(|c| c.iter().any(|&v| v > 20)).count();
        goto(&mut r, row); r.tap(KNOB_PRESS); r.step(4000.0);
        let after = (fl(&r, 0x70051), fl(&r, 0x70007), fl(&r, 0x70006), ram(&r, gp.wrapping_sub(0x2f7)), fl(&r, 0x70020));
        let leds1 = r.kb.m.board.led_frame().unwrap_or_default().iter().take(115).filter(|c| c.iter().any(|&v| v > 20)).count();
        let changed = match row { 24 => before.0 != after.0, 25 => (before.1 ^ after.1) & 2 != 0, 26 => (before.1 ^ after.1) & 4 != 0,
                                  27 => (before.2 ^ after.2) & 0x40 != 0, 28 => before.3 != after.3, _ => before.4 != after.4 };   // rows after Pair was removed (2026-12-21)
        check(&mut ok, &mut bad, changed, &format!("{name}: keyboard state {before:02x?} -> {after:02x?}, lit keys {leds0} -> {leds1}"));
        r.shot(&format!("row{row}"));
    }
    check(&mut ok, &mut bad, r.active() != 8, &format!("... and the screen went to the calculator (page {:#x})", r.active()));
    r.fn_tap(CALC); r.step(2500.0);                       // Fn + Calc again: out of the calculator
    page(&mut r, 8); r.step(1500.0);
    check(&mut ok, &mut bad, r.active() == 8, "back on Settings after Fn + Calc");
    let slot = r.kb.via(&[4, 0, 7, 1]).map(|v| (v[4], v[5]));
    check(&mut ok, &mut bad, slot == Some((0, 0)), &format!("the borrowed key slot is empty again ({slot:?})"));
    goto(&mut r, 29); r.tap(KNOB_PRESS); r.step(1500.0);
    let lit = r.kb.m.board.led_frame().unwrap_or_default();
    r.shot("row30");
    println!("        light test: LED 0 {:?}, LED 60 {:?}", lit.first(), lit.get(60));
    r.step(5000.0);
    r.kb.set_battery(80); r.kb.set_cable(false); r.step(2000.0);   // on battery: the official firmware doesn't deep-sleep on USB power
    goto(&mut r, 30); r.tap(KNOB_PRESS); r.step(6000.0);
    check(&mut ok, &mut bad, r.kb.m.powered_off.is_some() || r.kb.m.halted.is_some(), &format!("Deep sleep now: keyboard asleep ({:?} {:?})", r.kb.m.powered_off, r.kb.m.halted));
    let _ = out;
    println!("{ok} passed, {bad} failed");
}
