//! Dice and typing stats on the screen with no PC: the knob rolls / switches mode, typed keys are counted.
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
    let kbf = std::env::args().nth(2).unwrap_or(format!("{h}/nd104/keyboard-firmware/mods/VN001_V3.0.14_screen-keys-knob-bt.bin"));
    let mcu = std::fs::read(&scr).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut kb = Session::used(&std::fs::read(&kbf).unwrap(), 100);
    kb.boot(6000.0).unwrap();
    let mut r = Rig { kb, sc: Screen::new(&mcu, &ui), tx_kb: 0, tx_sc: 0, inject: vec![], sent_at: vec![], q_seen: 0, lat: vec![] };
    r.sc.board.log_enabled = false;
    r.step(14000.0);
    let f = |r: &mut Rig, name: &str, n: u32| -> u32 { let v = r.rd(nd104_kbemu::nwoff::addr(name), n); let mut b = [0u8; 4]; b[..n as usize].copy_from_slice(&v); u32::from_le_bytes(b) };
    let (mut ok, mut bad) = (0, 0);
    let mut check = |c: bool, what: String| { if c { ok += 1 } else { bad += 1 } println!("  {}  {what}", if c { "PASS" } else { "FAIL" }); };
    // dice
    for _ in 0..30 { if r.active() == 10 && f(&mut r, "app_cur", 4) == 5 { break; } r.fn_tap(PGUP); r.step(800.0); }
    check(r.active() == 10 && f(&mut r, "app_cur", 4) == 5, format!("reached the dice (page {}, app {})", r.active(), f(&mut r, "app_cur", 4)));
    r.step(1500.0);
    check(f(&mut r, "sc_app", 1) == 5, format!("the screen drew the dice itself (scene app {})", f(&mut r, "sc_app", 1)));
    let names = ["d6", "d20", "coin", "8-ball", "bottle", "picker"];
    for m in 0..6 {
        let mode = f(&mut r, "dc_mode", 1);
        r.shot(&format!("dice_{}_ready", names[mode as usize % 6]));
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..4 {
            r.kb.knob(1, 3.0); r.step(700.0);
            r.shot(&format!("dice_{}_rolling", names[mode as usize % 6]));
            r.step(2800.0);
            seen.insert(f(&mut r, "dc_res", 1));
        }
        let lim = [6u32, 20, 2, 20, 12, 4][mode as usize % 6];
        let lo = if mode < 2 { 1 } else { 0 };
        let valid = seen.iter().all(|v| *v >= lo && *v < lo + lim);
        check(valid && f(&mut r, "dc_fresh", 1) == 0, format!("{}: 4 rolls by turning, results {:?} all in range", names[mode as usize % 6], seen));
        r.shot(&format!("dice_{}_result", names[mode as usize % 6]));
        if m < 5 { r.tap(KNOB_PRESS); check(f(&mut r, "dc_mode", 1) == (mode + 1) % 6, format!("press: next mode {} -> {}", mode, f(&mut r, "dc_mode", 1))); }
    }
    check(f(&mut r, "sc_app", 1) == 5 && r.active() == 10, "still the dice page, drawn by the screen".into());
    // typing on the dice page, straight from the keyboard (no PC): picker choices, bottle names, the 8-ball question
    let typ = |r: &mut Rig, text: &str| {
        for ch in text.chars() {
            let k = if ch == ' ' { nd104_kbemu::nd104::find_key("Space") } else if ch == '\n' { nd104_kbemu::nd104::find_key("Enter") } else { nd104_kbemu::nd104::find_key(&ch.to_string()) }.expect("key");
            r.kb.key(k.0, k.1, true); r.step(50.0); r.kb.key(k.0, k.1, false); r.step(120.0);
        }
        r.step(800.0);
    };
    let s16 = |r: &mut Rig, a: u32| -> String { let v = r.rd(a, 16); String::from_utf8_lossy(&v[..v.iter().position(|b| *b == 0).unwrap_or(16)]).to_string() };
    let list = nd104_kbemu::nwoff::addr("dc_list");
    check(f(&mut r, "dc_mode", 1) == 5, "on the picker".into());
    typ(&mut r, "tea\ncake\n");
    let (n0, a0, a1) = (r.rd(nd104_kbemu::nwoff::addr("dc_n"), 1)[0], s16(&mut r, list), s16(&mut r, list + 16));
    check(n0 == 2 && a0 == "Tea" && a1 == "Cake", format!("typed choices: {n0} [{a0}, {a1}]"));
    typ(&mut r, "piz");
    r.shot("dice_picker_typing");
    check(f(&mut r, "dc_len", 1) == 3, "the line being typed shows (3 letters)".into());
    let bk = nd104_kbemu::nd104::find_key("Bksp").expect("bksp");
    for _ in 0..3 { r.kb.key(bk.0, bk.1, true); r.step(50.0); r.kb.key(bk.0, bk.1, false); r.step(120.0); }
    r.kb.knob(1, 3.0); r.step(3500.0);
    let res = f(&mut r, "dc_res", 1);
    check(res < 2, format!("the pick is one of the typed choices (index {res})"));
    r.shot("dice_picker_typed_result");
    r.tap(KNOB_PRESS);                                   // -> d6
    for _ in 0..4 { r.tap(KNOB_PRESS); }                 // -> bottle
    check(f(&mut r, "dc_mode", 1) == 4, format!("on the bottle (mode {})", f(&mut r, "dc_mode", 1)));
    typ(&mut r, "amy\nbob\nkai\n");
    check(r.rd(nd104_kbemu::nwoff::addr("dc_n") + 1, 1)[0] == 3, "three players typed".into());
    r.kb.knob(1, 3.0); r.step(4000.0);
    check(f(&mut r, "dc_res", 1) < 3, format!("the bottle points at one of them ({})", f(&mut r, "dc_res", 1)));
    r.shot("dice_bottle_names");
    // Studio sends lists (op 51), as its Dice card's "Send the lists to the keyboard" does
    let send = |r: &mut Rig, pl: &[u8]| { let mut fr = vec![0xA5, 0x3B, 0, pl.len() as u8]; fr.extend_from_slice(pl); let sm: u32 = fr[1..].iter().map(|&b| b as u32).sum(); fr.push(((sm ^ 0xFF) & 0xFF) as u8); r.inject = fr; r.step(400.0); };
    send(&mut r, &[51, 1, 3, b'Z', b'o', b'e']); send(&mut r, &[51, 1, 0xFF, 4]);
    check(r.rd(nd104_kbemu::nwoff::addr("dc_n") + 1, 1)[0] == 4 && s16(&mut r, list + 8 * 16 + 3 * 16) == "Zoe", format!("Studio's list arrives: 4 players, the 4th is {}", s16(&mut r, list + 8 * 16 + 3 * 16)));
    // the lists are saved in the screen's flash (once quiet) and come back after a power cycle
    r.step(5000.0);
    let fl = r.sc.board.flash.clone();
    check(fl[0x7E100..0x7E104] == [0x44, 0x43, 0x4C, 0x31] && fl[0x7E104] == 2 && fl[0x7E105] == 4, format!("lists saved in flash ({:02x?})", &fl[0x7E100..0x7E106]));
    let mut sc2 = Screen::new(&mcu, &ui);
    sc2.board.log_enabled = false;
    sc2.board.flash = fl;
    r.sc = sc2; r.tx_sc = 0;
    r.step(12000.0);
    let back = (r.rd(nd104_kbemu::nwoff::addr("dc_n"), 2), s16(&mut r, list), s16(&mut r, list + 8 * 16 + 16));
    check(back.0 == vec![2, 4] && back.1 == "Tea" && back.2 == "Bob", format!("after power-off: counts {:?}, picker[0] {}, bottle[1] {}", back.0, back.1, back.2));
    for _ in 0..30 { if r.active() == 10 && f(&mut r, "app_cur", 4) == 5 { break; } r.fn_tap(PGUP); r.step(800.0); }
    while f(&mut r, "dc_mode", 1) != 4 { r.tap(KNOB_PRESS); }
    r.shot("dice_bottle_after_restart");
    for _ in 0..5 { r.tap(KNOB_PRESS); }                 // -> 8-ball
    check(f(&mut r, "dc_mode", 1) == 3, format!("on the 8-ball (mode {})", f(&mut r, "dc_mode", 1)));
    let d0 = f(&mut r, "dc_at", 4);
    typ(&mut r, "will it rain\n");
    check(f(&mut r, "dc_at", 4) != d0, "Enter after the question shakes the ball".into());
    r.step(2500.0);
    r.shot("dice_8ball_question");
    // typing stats: next app pages until typing (app 3), then type
    for _ in 0..30 { if r.active() == 10 && f(&mut r, "app_cur", 4) == 3 { break; } r.fn_tap(PGUP); r.step(800.0); }
    check(r.active() == 10 && f(&mut r, "app_cur", 4) == 3, format!("reached typing stats (page {}, app {})", r.active(), f(&mut r, "app_cur", 4)));
    let t0 = f(&mut r, "ty_today", 4);
    for i in 0..40 { let k = (3, 1 + (i % 9)); r.kb.key(k.0, k.1, true); r.step(60.0); r.kb.key(k.0, k.1, false); r.step(90.0); }
    r.step(2500.0);
    let t1 = f(&mut r, "ty_today", 4);
    check(t1 >= t0 + 38 && t1 <= t0 + 42, format!("40 typed keys counted ({t0} -> {t1})"));
    check(f(&mut r, "ty_best", 1) >= 7, format!("best WPM today {}", f(&mut r, "ty_best", 1)));
    check(f(&mut r, "sc_app", 1) == 3, format!("the screen drew typing stats itself (scene app {})", f(&mut r, "sc_app", 1)));
    r.shot("typing");
    check(r.alive(), "screen and keyboard still running".into());
    println!("== {ok} passed, {bad} failed");
}
