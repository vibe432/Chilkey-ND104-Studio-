//! On-device Settings, computer OFF: stock keyboard firmware + a screen firmware, linked over their UARTs.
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
    let kbf = std::env::args().nth(2).unwrap_or(nd104_kbemu::fwpaths::stock());
    let mcu = std::fs::read(&scr).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let (mut ok, mut bad) = (0u32, 0u32);

    let mut kb = Session::used(&std::fs::read(&kbf).unwrap(), 80);   // a used keyboard: real saved battery level
    kb.boot(6000.0).unwrap();
    let mut r = Rig { kb, sc: Screen::new(&mcu, &ui), tx_kb: 0, tx_sc: 0, inject: vec![], sent_at: vec![], q_seen: 0, lat: vec![] };
    r.sc.board.log_enabled = false;
    let flash_before = r.sc.board.flash.clone();
    // computer off: no cable, on battery, no wireless link. Stock keyboard firmware switches itself off ~40 s
    // after that, so this needs a keyboard firmware with the no-computer timeout patched; PC_OFF=0 keeps the cable in
    let pc_off = std::env::var("PC_OFF").map(|v| v != "0").unwrap_or(true);
    if pc_off { r.kb.set_battery(80); r.kb.set_cable(false); }
    r.step(9000.0);
    println!("screen fw {scr}\nkeyboard fw {kbf}\n-- {} --", if pc_off { "computer off (no cable, no wireless)" } else { "cable in (keyboard kept awake)" });
    check(&mut ok, &mut bad, r.alive(), "both chips boot");
    let boot_ms = r.kb.ms();
    let q = |r: &mut Rig, w: u8| -> u8 {             // ask the screen like the PC does (A5 3B 0B w), both chips running
        let f = { let mut f = vec![0xA5, 0x3B, 0, 2, 11, w]; let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f };
        // the emulated screen hands keyboard frames to its parser ~2 s late (the real one answers in <0.4 s,
        // measured over Bluetooth), so wait up to 4 s
        for _ in 0..3 {
            let t0 = r.sc.board.uart_tx[1].len();
            r.inject = f.clone();
            let mut out = vec![];
            for _ in 0..60 { r.step(100.0); out = r.sc.board.uart_tx[1][t0..].to_vec(); if out.windows(5).any(|x| x[0] == 0xA5 && x[1] == 0x3B && x[2] == 0) { break; } }
            if let Some(v) = out.windows(5).find(|x| x[0] == 0xA5 && x[1] == 0x3B && x[2] == 0).map(|x| x[4]) { return v; }
        }
        0xEE
    };
    // starting values, asked on the clock page (the emulated screen answers too slowly while Settings redraws)
    r.step(5000.0);                                   // let the screen settle before asking
    // the screen's own state, read from its RAM (field offsets of this build: NWOFF=accent,style,layout,side,os;
    // the emulated screen answers queries too late to rely on)
    let off: Vec<u32> = ["accent", "clk_style", "clk_layout", "clk_side", "clk_os"].iter().map(|f| nd104_kbemu::nwoff::addr(f) - 0x801F_0000).collect();
    let state = |r: &mut Rig| -> (u8, u8, u8) {
        let a = r.rd(0x801F_0000 + off[0], 4); let acc = u32::from_le_bytes([a[0], a[1], a[2], a[3]]);
        let accents = [0xA78BFAu32, 0x22C55E, 0x38BDF8, 0xF472B6, 0xFB923C, 0x2DD4BF, 0xF87171, 0xFACC15];
        let ai = accents.iter().position(|&c| c == acc).map(|i| i as u8).unwrap_or(0x7F);
        let st = r.rd(0x801F_0000 + off[1], 1)[0];
        let look = r.rd(0x801F_0000 + off[2], 1)[0] | (r.rd(0x801F_0000 + off[3], 1)[0] & 1) << 2 | r.rd(0x801F_0000 + off[4], 1)[0] << 3;
        (ai, st, look)
    };
    let _ = &q;
    let (acc0, style0, look0) = state(&mut r);
    println!("        start: accent {acc0}, style {style0}, look {look0:#x}");
    // to the Settings page with Fn + PgUp
    let mut steps = 0;
    while r.active() != 8 && steps < 25 { r.fn_tap(PGUP); r.step(1500.0); steps += 1; }
    check(&mut ok, &mut bad, r.active() == 8, &format!("Fn + PgUp reaches Settings ({steps} presses)"));
    r.step(2500.0);
    r.shot("1_settings");
    let rec = |r: &Rig| r.sc.board.flash[0x7E000..0x7E010].to_vec();
    // row 0 Accent: press, right x2, press = save
    r.tap(KNOB_PRESS); r.shot("2_editing_accent");
    r.turn(2); r.shot("3_accent_changed");
    r.tap(KNOB_PRESS); r.shot("4_saved");
    let want_acc = if acc0 >= 8 { 1 } else { (acc0 + 2) % 8 };
    check(&mut ok, &mut bad, &rec(&r)[0..4] == b"UDS1" && rec(&r)[4] == want_acc, &format!("accent: knob right x2 + press saved {} (expected {want_acc})", rec(&r)[4]));
    // row 2 Clock style (row 1 is Match colour): right x2, press, right, Calc = done (saves too)
    r.turn(2); r.tap(KNOB_PRESS); r.turn(1); r.shot("5_style_preview"); r.tap(CALC);
    let style1 = rec(&r)[5];
    check(&mut ok, &mut bad, style1 != style0 && style1 <= 30, &format!("clock style: right + Calc saved style {style1} (was {style0})"));
    // row 4 Clock side: right x2, press, right, press
    r.turn(2); r.tap(KNOB_PRESS); r.turn(1); r.tap(KNOB_PRESS); r.shot("6_side");
    let side0 = (look0 >> 2) & 1;
    check(&mut ok, &mut bad, rec(&r)[7] == side0 ^ 1, &format!("clock side: saved {} (was {side0})", rec(&r)[7]));
    check(&mut ok, &mut bad, r.active() == 8, "still on the Settings page");
    // keyboard lighting rows (through the keyboard's screen-bridge patch, or "Update keyboard" without it)
    let lo: Vec<u32> = std::env::var("BROFF").unwrap_or_else(|_| { let o = |n: &str| nd104_kbemu::nwoff::addr(n) - 0x801F_0000; format!("{:x},{:x},{:x}", o("br_ok"), o("br_ok") + 1, o("br_ok") + 6) }).split(',').map(|x| u32::from_str_radix(x, 16).unwrap()).collect();
    let bridge_kb = std::env::var("KB_BRIDGE").is_ok();
    let mut waited = 0;
    let bmon = |r: &mut Rig| { let g = |r: &mut Rig, o: u32, n: u32| { let v = r.rd(0x801F_0000 + o, n); v.iter().rev().fold(0u32, |a, &b| a << 8 | b as u32) };
        println!("      t={:.1}s uart0 A5-3C frames {} | rx_seq {} seen {} at {} qn {} busy {} try {} ok {} was_on {} | screen uart out {} B | diag12 {:#x} 13 {:#x} 16 {:#x} 17 {:#x}", r.kb.ms() / 1000.0, r.sc.board.uart_tx[0].windows(2).filter(|w| *w == [0xA5, 0x3C]).count(), g(r, 0x6154, 4), g(r, 0x6158, 4), g(r, 0x615c, 4), g(r, 0x61ac, 1), g(r, 0x61ad, 1), g(r, 0x61ae, 1), g(r, 0x61af, 1), g(r, 0x61b6, 1), r.sc.board.uart_tx[1].len(), g(r, 0xFF30, 4), g(r, 0xFF34, 4), g(r, 0xFF40, 4), g(r, 0xFF44, 4)); };
    loop { if std::env::var("BTRACE").is_ok() { bmon(&mut r); } let st = r.rd(0x801F_0000 + lo[0], 1)[0]; if (bridge_kb && st == 1 && r.rd(0x801F_0000 + lo[2], 1)[0] == 1) || (!bridge_kb && st == 2) || waited >= 30 { break; } r.step(1000.0); waited += 1; }
    if std::env::var("BTRACE").is_ok() { let v = r.rd(0x801F_0000 + lo[0] - 0x60, 0x70); println!("      bridge state area: {:02x?}", v); }
    let br_ok = r.rd(0x801F_0000 + lo[0], 1)[0];
    let kl0 = r.rd(0x801F_0000 + lo[1], 5);                    // bright, effect, speed, hue, sat
    if bridge_kb {
        check(&mut ok, &mut bad, br_ok == 1, &format!("screen reached the keyboard over the bridge in {waited} s and read its lighting {kl0:?}"));
        r.turn(3); r.tap(KNOB_PRESS); r.turn(1); r.shot("6b_effect"); r.tap(KNOB_PRESS);          // row 5 effect +1, save
        r.turn(1); r.tap(KNOB_PRESS); r.turn(-2); r.shot("6c_bright"); r.tap(KNOB_PRESS);         // row 6 brightness -2 steps, save
        r.step(5000.0);
        let kl1 = r.rd(0x801F_0000 + lo[1], 5);
        check(&mut ok, &mut bad, kl1[1] == (kl0[1] + 1) % 18 && (kl1[0] as i32 - (kl0[0] as i32 - 26).max(0)).abs() <= 1   /* (Settings re-reads the keyboard, which rounds by 1) */, &format!("screen's lighting values: effect {} -> {}, brightness {} -> {}", kl0[1], kl1[1], kl0[0], kl1[0]));
        // the keyboard itself: ask it over USB (cable back in)
        r.kb.set_cable(true); r.step(2000.0);
        let e = r.kb.via(&[0x08, 0x03, 0x02]).map(|v| v[3]);
        let b = r.kb.via(&[0x08, 0x03, 0x01]).map(|v| v[3]);
        check(&mut ok, &mut bad, e == Some(kl1[1]) && b.is_some_and(|b| (b as i32 - kl1[0] as i32).abs() <= 1), &format!("the KEYBOARD now has effect {e:?}, brightness {b:?} (set from the screen)"));
        if pc_off { r.kb.set_cable(false); r.step(1000.0); }
        // keyboard rows (screen-keys firmware): Connection, Win key lock, Sleep after. Row 6 now.
        if std::env::var("KB_KEYS").is_ok() {
            use nd104_kbemu::nd104::kb_state;
            // like a person: look at the highlighted row and turn until it's the one you want (in Bluetooth mode with
            // nothing connected, the official firmware sometimes doesn't pass a knob click on to the screen)
            let goto = |r: &mut Rig, target: u8| { for _ in 0..8 { let cur = r.rd(nd104_kbemu::nwoff::addr("ds_row"), 1)[0]; if cur == target { break; } r.turn(target as i32 - cur as i32); } };
            goto(&mut r, 17); r.tap(KNOB_PRESS); r.turn(2); r.shot("6d_connection"); r.tap(KNOB_PRESS);    // row 10: Bluetooth 2
            r.step(3000.0);
            let k = kb_state(&r.kb.m.board.ram);
            check(&mut ok, &mut bad, k.mode == "Bluetooth" && k.bt_slot == 2, &format!("Connection -> Bluetooth 2 from the screen (keyboard: {} slot {})", k.mode, k.bt_slot));
            r.tap(KNOB_PRESS); r.turn(-2); r.tap(KNOB_PRESS); r.step(3000.0);                       // back to USB
            let k = kb_state(&r.kb.m.board.ram);
            if pc_off { check(&mut ok, &mut bad, k.mode == "Bluetooth", &format!("Connection -> USB without a cable: keyboard stays wireless, as the official firmware does (keyboard: {})", k.mode)); }
            else { check(&mut ok, &mut bad, k.mode.starts_with("USB"), &format!("Connection -> USB from the screen (keyboard: {})", k.mode)); }
            goto(&mut r, 19); r.tap(KNOB_PRESS); r.step(1500.0);                                    // Win key lock
            check(&mut ok, &mut bad, kb_state(&r.kb.m.board.ram).win_lock, "Win key lock on from the screen".into());
            r.tap(KNOB_PRESS); r.step(1500.0);
            check(&mut ok, &mut bad, !kb_state(&r.kb.m.board.ram).win_lock, "Win key lock off again".into());
            let sl0 = r.rd(nd104_kbemu::nwoff::addr("kb_sleep"), 1)[0];
            goto(&mut r, 21); r.tap(KNOB_PRESS); r.turn(1); r.shot("6e_sleep"); r.tap(KNOB_PRESS); r.step(3000.0);   // row 15: sleep +1 step
            r.kb.set_cable(true); r.step(2000.0);
            let kv = r.kb.via(&[0x08, 0x00, 0x04, 11]).map(|v| v[4]);
            check(&mut ok, &mut bad, sl0 == 10 && kv == Some(15), &format!("Sleep after: screen read {sl0} min, keyboard now {kv:?} (expected 15)"));
            if pc_off { r.kb.set_cable(false); r.step(1000.0); }
            if std::env::var("KB_KNOB").is_ok() {                // screen-keys-knob: the Knob & Calc row (16) and the Calc + knob switch
                let kmode = |r: &mut Rig| { r.kb.set_cable(true); r.step(1500.0); let v = r.kb.via(&[4, 5, 7, 0]).map(|v| (v[4] as u16) << 8 | v[5] as u16); if pc_off { r.kb.set_cable(false); r.step(800.0); } v };
                goto(&mut r, 22); r.step(1500.0); r.shot("6f_knob_row");
                let shown = r.rd(nd104_kbemu::nwoff::addr("kb_knob"), 1)[0];
                check(&mut ok, &mut bad, shown == 1, &format!("Knob & Calc row read the keyboard: screen mode (state {shown})"));
                r.tap(KNOB_PRESS); r.step(2500.0); r.shot("6g_knob_computer");
                let m = kmode(&mut r);
                check(&mut ok, &mut bad, m == Some(1), &format!("pressing it put the keyboard in computer mode (slot {m:x?})"));
                let shown = r.rd(nd104_kbemu::nwoff::addr("kb_knob"), 1)[0];
                check(&mut ok, &mut bad, shown == 2, &format!("... and the row says Computer (state {shown})"));
                let row0 = r.rd(nd104_kbemu::nwoff::addr("ds_row"), 1)[0];
                r.turn(-2);
                let row1 = r.rd(nd104_kbemu::nwoff::addr("ds_row"), 1)[0];
                check(&mut ok, &mut bad, row0 == row1, &format!("computer mode: knob turns no longer reach the screen (row {row0} -> {row1})"));
                r.kb.key(CALC.0, CALC.1, true); r.step(80.0); r.kb.key(KNOB_PRESS.0, KNOB_PRESS.1, true); r.step(80.0);
                r.kb.key(KNOB_PRESS.0, KNOB_PRESS.1, false); r.step(60.0); r.kb.key(CALC.0, CALC.1, false); r.step(2000.0);
                let m = kmode(&mut r);
                check(&mut ok, &mut bad, m == Some(0), &format!("Calc + knob press on the keyboard: back to screen mode (slot {m:x?})"));
                r.turn(-1);
                let row2 = r.rd(nd104_kbemu::nwoff::addr("ds_row"), 1)[0]; let shown = r.rd(nd104_kbemu::nwoff::addr("kb_knob"), 1)[0];
                check(&mut ok, &mut bad, row2 + 1 == row1 && shown == 1, &format!("the knob reaches the screen again (row {row1} -> {row2}) and the row says Screen (state {shown})"));
                r.shot("6h_knob_screen");
            }
            goto(&mut r, 4);                                   // back up to row 4 (side) for the rest
        } else {
            r.turn(-3);                                        // back up to row 3 for the rest
        }
    } else {
        check(&mut ok, &mut bad, br_ok == 2, &format!("stock keyboard: screen knows there's no bridge (state {br_ok}) after {waited} s"));
        // from row 4 (side) past OS (5) and Clock motion (6) to the first lighting row (7)
        r.turn(3); r.tap(KNOB_PRESS); r.shot("6b_no_bridge");
        let row = r.rd(nd104_kbemu::nwoff::addr("ds_row"), 1)[0];
        let edit = r.rd(nd104_kbemu::nwoff::addr("ds_edit"), 1)[0];
        check(&mut ok, &mut bad, edit == 0, &format!("lighting row (row {row}) can't be edited without the keyboard update"));
        r.turn(-3);
    }
    // turning past both ends doesn't crash or leave the page
    r.turn(9); r.turn(-12);
    check(&mut ok, &mut bad, r.alive() && r.active() == 8, "still running and on Settings after turning past both ends");
    let cr = r.rd(0x801F_FF50, 48);
    check(&mut ok, &mut bad, cr[0..4] == [0, 0, 0, 0], "no crash recorded");
    let diag = r.rd(0x801F_FF40, 8);
    let (fails, saves) = (u32::from_le_bytes(diag[0..4].try_into().unwrap()), u32::from_le_bytes(diag[4..8].try_into().unwrap()));
    check(&mut ok, &mut bad, fails == 0 && saves == 3, &format!("exactly 3 saves to the screen's flash ({saves} saves, {fails} refused)"));
    let changed: Vec<usize> = (0..flash_before.len() / 4096).filter(|&s| flash_before[s * 4096..(s + 1) * 4096] != r.sc.board.flash[s * 4096..(s + 1) * 4096]).map(|s| s * 4096).collect();
    check(&mut ok, &mut bad, changed.iter().all(|&a| a == 0x7E000 || a == 0x7F000), &format!("flash sectors changed: {changed:x?} (only 0x7E000, and the official 0x7F000, allowed)"));
    let r1 = rec(&r);
    println!("        record at 0x7E000: {}", r1.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "));
    let fl = &r.sc.board.flash;
    let dice_ok = fl[0x7E100..0x7E104] == [0x44, 0x43, 0x4C, 0x31] || fl[0x7E100..0x7E208].iter().all(|&b| b == 0xFF);   // the dice lists block ("DCL1", 264 bytes) or nothing
    check(&mut ok, &mut bad, fl[0x7E010..0x7E100].iter().all(|&b| b == 0xFF) && dice_ok && fl[0x7E208..0x7F000].iter().all(|&b| b == 0xFF),
          "rest of the sector untouched (the 16-byte record + only the dice lists block at +0x100)");

    // power cycle the screen: its flash survives, its RAM doesn't
    let flash = r.sc.board.flash.clone();
    let mut sc2 = Screen::new(&mcu, &ui);
    sc2.board.log_enabled = false;
    sc2.board.flash = flash;
    r.sc = sc2; r.tx_sc = 0;
    r.step(9000.0);
    check(&mut ok, &mut bad, r.alive(), "screen boots again after the power cycle");
    let (acc2, style2, look2) = state(&mut r);
    check(&mut ok, &mut bad, acc2 == r1[4] && style2 == r1[5] && (look2 >> 2) & 1 == r1[7],
          &format!("choices came back after power-off: accent {acc2}, style {style2}, look {look2:#x} (saved {} {} side {})", r1[4], r1[5], r1[7]));
    r.shot("7_clock_after_restart");

    check(&mut ok, &mut bad, !pc_off || r.kb.m.powered_off.is_none(), &format!("keyboard still on after {:.0} s without a computer", (r.kb.ms() - boot_ms) / 1000.0));
    // other pages still get the knob as before? (nothing queued off our pages -> stock volume pop-up path unchanged)
    println!("\n{ok} passed, {bad} failed");
    std::process::exit(if bad == 0 { 0 } else { 1 });
}
