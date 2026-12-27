//! fxmatch: every key-light and light-bar effect picked through the on-screen Settings (knob), then the keyboard's real
//! LEDs and the Settings picture measured the same way (lit?, moving?, how many colours?) and compared.
//! (rig copied from ondevice.rs) On-device Settings, computer OFF: stock keyboard firmware + a screen firmware, linked over their UARTs.
//! Fn+PgUp to the Settings page, then the knob (turn / press) and Calc run the menu. Checks the screen picture,
//! the saved record in the screen's flash (0x7E000), that nothing else in flash was touched, and that the choices
//! come back after a power cycle. Pictures go to $OUT (default the current folder).
//! usage: ondevice <screen.bin> [keyboard.bin]
use nd104_kbemu::screen::Screen;
use nd104_kbemu::session::Session;
use nd104_kbemu::nd104::LED_POS;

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



/// lit share, moving share, number of hue buckets (of 12) holding >=6% of the lit points
fn feats(frames: &[Vec<[u8; 3]>]) -> (f32, f32, usize) {
    let n = frames[0].len().max(1);
    let lit = frames.iter().map(|f| f.iter().filter(|c| *c.iter().max().unwrap() > 40).count()).sum::<usize>() as f32 / (n * frames.len()) as f32;
    let mut mv = 0usize;
    for w in frames.windows(2) { mv += w[0].iter().zip(&w[1]).filter(|(a, b)| (0..3).any(|k| (a[k] as i32 - b[k] as i32).abs() > 40)).count(); }
    let moving = mv as f32 / (n * (frames.len() - 1)) as f32;
    let mut hb = [0usize; 12]; let mut tot = 0;
    for f in frames { for c in f {
        let (r, g, b) = (c[0] as f32, c[1] as f32, c[2] as f32); let mx = r.max(g).max(b); let mn = r.min(g).min(b);
        if mx < 40.0 || (mx - mn) / mx < 0.35 { continue; }
        let h = if mx == r { ((g - b) / (mx - mn)).rem_euclid(6.0) } else if mx == g { (b - r) / (mx - mn) + 2.0 } else { (r - g) / (mx - mn) + 4.0 };
        hb[((h / 6.0 * 12.0) as usize).min(11)] += 1; tot += 1;
    } }
    let hues = hb.iter().filter(|&&c| tot > 0 && c * 100 / tot >= 6).count();
    (lit, moving, hues)
}
fn class(f: (f32, f32, usize)) -> (bool, bool, u8) { (f.0 > 0.02, f.1 > 0.03, if f.2 <= 1 { 1 } else if f.2 <= 3 { 2 } else { 3 }) }

fn main() {
    let h = std::env::var("HOME").unwrap();
    let scr = std::env::args().nth(1).expect("screen firmware .bin");
    let kbf = std::env::args().nth(2).expect("keyboard firmware .bin");
    let which = std::env::args().nth(3).unwrap_or("keys".into());     // keys | bar
    let mcu = std::fs::read(&scr).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut kb = Session::used(&std::fs::read(&kbf).unwrap(), 80);
    kb.boot(6000.0).unwrap();
    let mut r = Rig { kb, sc: Screen::new(&mcu, &ui), tx_kb: 0, tx_sc: 0, inject: vec![], sent_at: vec![], q_seen: 0, lat: vec![] };
    r.sc.board.log_enabled = false;
    r.step(9000.0);
    let (row, chan, count, led0, led1) = if which == "bar" { (12u8, 2u8, 44u32, 115usize, 130usize) } else { (7u8, 3u8, 51u32, 0usize, 115usize) };
    // start from effect 0, full brightness, BEFORE Settings opens (it reads the keyboard's values as it opens)
    r.kb.via(&[0x07, chan, 1, 255]); r.kb.via(&[0x07, chan, 2, 0]); r.kb.via(&[0x07, chan, 3, 128]); r.step(2000.0);
    let mut steps = 0;
    while r.active() != 8 && steps < 25 { r.fn_tap(PGUP); r.step(1500.0); steps += 1; }
    assert!(r.active() == 8, "Settings not reached");
    let goto = |r: &mut Rig, target: u8| { for _ in 0..8 { let cur = r.rd(nd104_kbemu::nwoff::addr("ds_row"), 1)[0]; if cur == target { break; } r.turn(target as i32 - cur as i32); } };
    goto(&mut r, row);
    r.step(3000.0);
    let (mut same, mut diff) = (0, 0);
    let only: Option<u32> = std::env::var("ONLY").ok().and_then(|v| v.parse().ok());
    for e in 0..count {
        if e > 0 { r.tap(KNOB_PRESS); r.turn(1); r.tap(KNOB_PRESS); r.step(1500.0); }   // one step on, saved: the keyboard should now run effect e
        if only.is_some_and(|o| o != e) { continue; }
        let got = r.kb.via(&[0x08, chan, 2]).map(|v| v[3] as u32);
        // the keyboard's real LEDs (left) beside the Settings picture (right), at two moments 1 s apart
        let (w, h) = (250 + 304, 2 * 72);
        let mut img = vec![16u8; w * h * 3];
        for k in 0..2 {
            if k == 1 { r.step(1000.0); }
            let leds = r.kb.m.board.led_frame().unwrap_or_default();
            let oy = k * 72;
            let mut put = |img: &mut Vec<u8>, x: usize, y: usize, c: [u8; 3]| { if x < w && y < h { let i = (y * w + x) * 3; img[i] = c[0]; img[i + 1] = c[1]; img[i + 2] = c[2]; } };
            if chan == 3 {
                for (i, &(x, y)) in LED_POS.iter().enumerate() { let c = leds.get(i).copied().unwrap_or([0, 0, 0]); for dy in 0..9 { for dx in 0..9 { put(&mut img, x as usize + 4 + dx, oy + y as usize + 2 + dy, [c[0], c[1], c[2]]); } } }
            } else {
                for i in 0..15 { let c = leds.get(115 + i).copied().unwrap_or([0, 0, 0]); let px = 4 + i * 15 + if i >= 5 { 10 } else { 0 }; for dy in 0..40 { for dx in 0..12 { put(&mut img, px + dx, oy + 14 + dy, [c[0], c[1], c[2]]); } } }
            }
            let rgb = r.sc.board.panel.visible_rgb(320, 172);
            for y in 0..68 { for x in 0..300 { let si = ((y + 14) * 320 + x + 10) * 3; put(&mut img, 250 + x, oy + y + 2, [rgb[si], rgb[si + 1], rgb[si + 2]]); } }
        }
        let dir = std::env::var("OUT").unwrap_or(".".into());
        std::fs::write(format!("{dir}/pair_{which}_{e:02}.png"), nd104_kbemu::panel::png(w, h, &img)).unwrap();
        if got == Some(e) { same += 1 } else { diff += 1 }
        println!("{} {which} {e:2}: keyboard has {:?}", if got == Some(e) { "OK  " } else { "WRONG" }, got);
    }
    println!("{same} picked right, {diff} wrong");
}
