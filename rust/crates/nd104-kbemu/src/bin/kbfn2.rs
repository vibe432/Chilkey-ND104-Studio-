//! Scenario checks for Fn functions that need context (limits, toggles, battery, typing after).
use nd104_kbemu::keycodes::hid_name;
use nd104_kbemu::nd104::{find_key, kb_state};
use nd104_kbemu::screenlink::{describe, ScreenLink};
use nd104_kbemu::session::Session;

const FN: (usize, usize) = (5, 10);
const RS: (usize, usize) = (4, 11);

struct T { s: Session, ee: Vec<u8>, ram: Vec<u8>, u1: usize, u0: usize }

impl T {
    fn new() -> T {
        let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
        s.boot(6000.0).unwrap();
        s.run_ms(1500.0);
        let mut t = T { ee: vec![], ram: vec![], u1: 0, u0: 0, s };
        t.mark();
        t
    }
    fn mark(&mut self) {
        for ep in 1..4 { self.s.take_reports(ep); }
        self.ee = self.s.m.board.flash[0x70000..0x78000].to_vec();
        self.ram = self.s.m.board.ram.clone();
        self.u1 = self.s.m.board.uart_tx[1].len();
        self.u0 = self.s.m.board.uart_tx[0].len();
    }
    fn combo(&mut self, keys: &[&str], hold: f64) {
        let pos: Vec<(usize, usize)> = keys.iter().map(|k| match *k { "Fn" => FN, "RShift" => RS, k => find_key(k).unwrap_or_else(|| panic!("key {k}")) }).collect();
        for p in &pos { self.s.key(p.0, p.1, true); self.s.run_ms(30.0); }
        self.s.run_ms(hold);
        for p in pos.iter().rev() { self.s.key(p.0, p.1, false); self.s.run_ms(30.0); }
        self.s.run_ms(600.0);
    }
    fn via(&mut self, ch: u8, id: u8) -> Vec<u8> { self.s.via(&[0x08, ch, id]).unwrap_or_default()[3..5].to_vec() }
    fn report(&mut self, tag: &str) {
        let mut out = vec![];
        for ep in 1..4 {
            for r in self.s.take_reports(ep) {
                if r.iter().any(|&b| b != 0) || ep == 1 {
                    let k: Vec<&str> = if ep == 1 && r.len() >= 8 { r[2..].iter().filter(|&&x| x != 0).map(|&x| hid_name(x).unwrap_or("?")).collect() } else { vec![] };
                    out.push(format!("ep{ep} {} {}", nd104_kbemu::usb::hex(&r), k.join(" ")));
                }
            }
        }
        let ee = &self.s.m.board.flash[0x70000..0x78000];
        let d: Vec<String> = (0..ee.len()).filter(|&i| ee[i] != self.ee[i]).take(12).map(|i| format!("{:x}:{:02x}>{:02x}", 0x70000 + i, self.ee[i], ee[i])).collect();
        if !d.is_empty() { out.push(format!("eeprom bytes: {}", d.join(" "))); }
        let r = &self.s.m.board.ram;
        let d: Vec<String> = (0x1000..0x1600).filter(|&i| r[i] != self.ram[i]).take(16).map(|i| format!("{:x}:{:02x}>{:02x}", 0x2000_0000 + i, self.ram[i], r[i])).collect();
        let _ = d;
        let mut l = ScreenLink::default();
        l.feed(&self.s.m.board.uart_tx[1][self.u1..]);
        for (c, p) in &l.frames { if *c != 0x35 { out.push(format!("screen: {}", describe(*c, p))); } }
        let log = String::from_utf8_lossy(&self.s.m.board.uart_tx[0][self.u0..]).replace('\n', " | ");
        if !log.trim().is_empty() { out.push(format!("log: {}", log.chars().take(200).collect::<String>())); }
        if let Some(h) = &self.s.m.halted { out.push(format!("HALTED {h}")); }
        println!("-- {tag}");
        for o in out { println!("     {o}"); }
        self.mark();
    }
}

fn main() {
    // limits: go down first, then up
    let mut t = T::new();
    t.combo(&["Fn", "Down"], 100.0); t.combo(&["Fn", "Down"], 100.0); t.mark();
    let a = t.via(3, 1); t.combo(&["Fn", "Up"], 100.0); let b = t.via(3, 1);
    println!("Fn+Up after two Fn+Down: brightness {a:?} -> {b:?}"); t.mark();
    t.combo(&["Fn", "'"], 100.0); t.mark(); let a = t.via(3, 4); t.combo(&["Fn", "["], 100.0); let b = t.via(3, 4);
    println!("Fn+[ after Fn+': hue/sat {a:?} -> {b:?}");
    t.combo(&["Fn", "RShift", "Down"], 100.0); t.mark(); let a = t.via(2, 1); t.combo(&["Fn", "RShift", "Up"], 100.0); let b = t.via(2, 1);
    println!("Fn+RS+Up after Fn+RS+Down: bar brightness {a:?} -> {b:?}");
    t.combo(&["Fn", "RShift", "Right"], 100.0); t.mark(); let a = t.via(2, 3); t.combo(&["Fn", "RShift", "Left"], 100.0); let b = t.via(2, 3);
    println!("Fn+RS+Left after Fn+RS+Right: bar speed {a:?} -> {b:?}");
    t.mark(); let a = t.via(2, 4); t.combo(&["Fn", "RShift", "P"], 100.0); let b = t.via(2, 4); t.report("Fn+RS+P (bar hue+)");
    println!("   bar hue/sat {a:?} -> {b:?}");
    let a = t.via(2, 4); t.combo(&["Fn", "RShift", ";"], 100.0); let b = t.via(2, 4); t.report("Fn+RS+; (bar hue-)");
    println!("   bar hue/sat {a:?} -> {b:?}");
    // bar hue on a different bar effect (static colour?)
    for _ in 0..12 { t.combo(&["Fn", "RShift", "]"], 60.0); let e = t.via(2, 2); let a = t.via(2, 4); t.combo(&["Fn", "RShift", "P"], 60.0); let b = t.via(2, 4); println!("   bar effect {e:?}: hue+ {a:?} -> {b:?}"); }

    // toggles with no visible output
    let mut t = T::new();
    t.combo(&["A"], 50.0); t.report("type A (before key display toggle)");
    t.combo(&["Fn", "RShift", "Del"], 100.0); t.report("Fn+RS+Delete (typed-keys display)");
    t.combo(&["A"], 50.0); t.report("type A (after toggle)");
    t.combo(&["Fn", "RShift", "Del"], 100.0); t.report("Fn+RS+Delete again");
    t.combo(&["Fn", "RShift", "H"], 100.0); t.report("Fn+RS+H (battery backlight limit)");
    t.combo(&["Fn", "RShift", "H"], 100.0); t.report("Fn+RS+H again");
    t.combo(&["Fn", "RShift", "L"], 100.0); t.report("Fn+RS+L (dynamic lighting)");
    t.combo(&["Fn", "M"], 100.0); t.report("Fn+M (charge light)");
    t.combo(&["Fn", "M"], 100.0); t.report("Fn+M again");

    // Win lock / NKRO effects
    let mut t = T::new();
    t.combo(&["LGui"], 50.0); t.report("Win key (unlocked)");
    t.combo(&["Fn", "LGui"], 100.0); t.report("Fn+Win (lock)");
    t.combo(&["LGui"], 50.0); t.report("Win key (locked)");
    t.combo(&["Fn", "LGui"], 100.0); t.report("Fn+Win (unlock)");
    t.combo(&["LGui"], 50.0); t.report("Win key (unlocked again)");
    t.combo(&["Fn", "N"], 100.0); t.report("Fn+N (NKRO)");
    t.combo(&["A"], 50.0); t.report("type A in NKRO");
    t.combo(&["Fn", "N"], 100.0); t.report("Fn+N again"); println!("   nkro now {}", kb_state(&t.s.m.board.ram).nkro);
    t.combo(&["Fn", "W"], 3500.0); t.report("Fn+W 3.5s (Mac)");
    t.combo(&["LGui"], 50.0); t.report("Win key in Mac mode");
    t.combo(&["LAlt"], 50.0); t.report("Alt key in Mac mode");
    t.combo(&["F1"], 50.0); t.report("F1 in Mac mode");
    t.combo(&["Fn", "Q"], 3500.0); t.report("Fn+Q 3.5s (back to Windows)"); println!("   mac now {}", kb_state(&t.s.m.board.ram).mac);
    t.combo(&["Fn", "W"], 1000.0); t.report("Fn+W only 1 s (should do nothing)");

    // knob with Fn
    let mut t = T::new();
    t.s.knob_press(true); t.s.run_ms(60.0); t.s.knob_press(false); t.s.run_ms(300.0); t.report("knob press");
    t.s.key(5, 10, true); t.s.run_ms(30.0); t.s.knob_press(true); t.s.run_ms(60.0); t.s.knob_press(false); t.s.run_ms(30.0); t.s.key(5, 10, false); t.s.run_ms(500.0); t.report("Fn + knob press");
    t.s.knob(2, 3.0); t.s.run_ms(200.0); t.report("knob turn +2");
    t.s.key(5, 10, true); t.s.run_ms(30.0); t.s.knob(1, 3.0); t.s.run_ms(100.0); t.s.knob(-1, 3.0); t.s.run_ms(100.0); t.s.key(5, 10, false); t.s.run_ms(300.0); t.report("Fn + knob turn +1 then -1");
    t.s.key(5, 10, true); t.s.key(4, 11, true); t.s.run_ms(30.0); t.s.knob_press(true); t.s.run_ms(60.0); t.s.knob_press(false); t.s.run_ms(30.0); t.s.key(4, 11, false); t.s.key(5, 10, false); t.s.run_ms(500.0); t.report("Fn + RShift + knob press");
    t.combo(&["Fn", "Calc"], 100.0); t.report("Fn+Calc");
    t.combo(&["NumLk"], 50.0); t.report("Num Lock while in calc mode");
    t.combo(&["Calc"], 50.0); t.report("Calc key");

    // on battery
    let mut t = T::new();
    t.s.set_cable(false); t.s.run_ms(1500.0); t.mark();
    t.combo(&["Fn", "Bksp"], 3000.0); t.report("battery: Fn+Backspace 3 s");
    t.combo(&["Fn", "Caps"], 8000.0); t.report("battery: Fn+Caps 8 s (deep sleep)");
    t.s.run_ms(2000.0); t.report("2 s later");
    t.combo(&["A"], 50.0); t.report("type A while asleep");
    t.combo(&["Fn", "Caps"], 8000.0); t.report("battery: Fn+Caps 8 s again (wake)");

    // factory reset
    let mut t = T::new();
    t.combo(&["Fn", "Down"], 100.0); t.combo(&["Fn", "N"], 100.0); t.mark();
    t.combo(&["Space", "Bksp"], 5500.0); t.report("Space+Backspace 5.5 s (factory reset)");
    t.s.run_ms(3000.0);
    println!("   after reset: brightness {:?} nkro {}", t.via(3, 1), kb_state(&t.s.m.board.ram).nkro);
}
