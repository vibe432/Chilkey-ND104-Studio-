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
                if std::env::var("TRACE").is_ok() && tx[i + 1] != 0x35 { println!("      kb->screen at {:.0} ms: {:02x?}", self.kb.ms(), &tx[i..end]); }
                self.sc.board.uart_rx[1].extend(tx[i..end].iter().copied());
                i = end;
            }
            self.tx_kb = i;
            if !self.inject.is_empty() { let f = std::mem::take(&mut self.inject); self.sc.board.uart_rx[1].extend(f); }
            let target = self.sc.board.cycles + 240_000;
            while self.sc.board.cycles < target && self.sc.halted.is_none() { self.sc.run(20_000); }
            let tx = &self.sc.board.uart_tx[1];
            if tx.len() > self.tx_sc { let b: Vec<u8> = tx[self.tx_sc..].to_vec(); self.kb.m.board.uart_rx[1].extend(b); self.tx_sc = tx.len(); }
            t += 2.0;
            if std::env::var("BACKLOG").is_ok() && (self.kb.ms() as u64) % 1000 < 2 { println!("      t={:.0} screen rx backlog {} bytes", self.kb.ms(), self.sc.board.uart_rx[1].len()); }
            let q = { let v = self.sc.peek(0x801F_0010, 4); u32::from_le_bytes([v[0], v[1], v[2], v[3]]) };
            if q < self.q_seen { self.q_seen = 0; }
            while self.q_seen < q { self.q_seen += 1; if !self.sent_at.is_empty() { let a = self.sent_at.remove(0); self.lat.push(self.kb.ms() - a); } }
        }
    }
    fn tap(&mut self, k: (usize, usize)) { self.kb.key(k.0, k.1, true); self.step(50.0); self.kb.key(k.0, k.1, false); self.step(150.0); self.trace(&format!("tap r{}c{}", k.0, k.1)); }
    fn trace(&mut self, what: &str) {
        if std::env::var("TRACE").is_err() { return; }
        let a = self.active(); let q = self.rd(0x801F_0010, 4);
        println!("      [{what}] page {a}, knob codes queued {}", u32::from_le_bytes(q.try_into().unwrap()));
    }
    fn fn_tap(&mut self, k: (usize, usize)) { self.kb.key(FN.0, FN.1, true); self.step(40.0); self.tap(k); self.kb.key(FN.0, FN.1, false); self.step(200.0); }
    fn turn(&mut self, n: i32) { for _ in 0..n.abs() { self.kb.knob(n.signum(), 3.0); self.step(250.0); } self.trace(&format!("turn {n}")); }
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
    let mcu = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut kb = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
    kb.boot(6000.0).unwrap();
    let mut r = Rig { kb, sc: Screen::new(&mcu, &ui), tx_kb: 0, tx_sc: 0, inject: vec![], sent_at: vec![], q_seen: 0, lat: vec![] };
    r.sc.board.log_enabled = false;
    r.sc.track_calls = std::env::var("TRACK").is_ok();
    r.step(8000.0);
    r.kb.knob(1, 3.0);
    let t0 = r.kb.ms();
    nd104_kbemu::cpu::Bus::write(&mut r.sc.board, 0x801F_FF30, 4, 0).ok();
    // keyboard side: let the knob frame go out, then run the screen in small slices
    for _ in 0..50 { r.kb.run_ms(2.0); let tx = &r.kb.m.board.uart_tx[1]; if tx.len() > r.tx_kb { let b = tx[r.tx_kb..].to_vec(); r.sc.board.uart_rx[1].extend(b); r.tx_kb = tx.len(); } }
    for ((u, o, pc), n) in r.sc.board.uart_readers.iter().take(30) { println!("UART{u} +{o:#x} read at pc {pc:#x}: {n} times"); }
    for (a, e) in r.sc.board.log.iter().filter(|(a, _)| (0x4004_2800..0x4004_2900).contains(*a)) { println!("UART1 reg {a:#x}: reads {} writes {} last pc {:#x} last val {:#x}", e.reads, e.writes, e.last_pc, e.last_val); }
    let ptr = { let v = r.sc.peek(0x2000_BF44, 4); u32::from_le_bytes([v[0], v[1], v[2], v[3]]) };
    let st = |r: &mut Rig| { let v = r.sc.peek(ptr, 0x34); format!("state {} want {} got {} ring(+8): {:02x?} cr {:#x}", v[1], u16::from_le_bytes([v[0xc], v[0xd]]), u16::from_le_bytes([v[0xe], v[0xf]]), &v[8..0x14], r.sc.board.regs.get(&0x4004_2804).unwrap_or(&0)) };
    println!("driver struct at {ptr:#x}: {}", st(&mut r));
    let c0 = r.sc.board.cycles;
    let mut shown = 0;
    while r.sc.board.cycles - c0 < 120_000 * 6000 {
        if (r.sc.board.cycles - c0) / (120_000 * 500) > shown { shown += 1; println!("  t+{}ms rx waiting {} readers {}", shown * 500, r.sc.board.uart_rx[1].len(), r.sc.board.uart_readers.len()); }
        r.sc.run(500);
        if r.sc.peek(0x801F_FF30, 4) != [0, 0, 0, 0] {
            println!("0x3A stub ran {:.0} ms (screen time) after the frame arrived", (r.sc.board.cycles - c0) as f64 / 120_000.0);
            println!("calls: {}", r.sc.recent_calls(60).iter().map(|(f, t)| format!("{f:x}>{t:x}")).collect::<Vec<_>>().join(" "));
            break;
        }
    }
}
