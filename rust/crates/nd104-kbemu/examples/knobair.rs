//! screen-keys-knob over Bluetooth / 2.4G: after Calc + knob press (computer mode), do the knob and Calc reach the PC?
//! usage: knobair <keyboard.bin>
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }
struct R { s: Session, a: Air, txp: usize }
impl R {
    fn step(&mut self, ms: f64) { let t = self.s.ms(); while self.s.ms() - t < ms { self.s.run_ms(1.0); self.a.tick(&mut self.s); } }
    fn fnkey(&mut self, k: (usize, usize), hold: f64) { self.s.key(5, 10, true); self.step(30.0); self.s.key(k.0, k.1, true); self.step(hold); self.s.key(k.0, k.1, false); self.step(30.0); self.s.key(5, 10, false); self.step(30.0); }
    fn act(&mut self, what: &str, f: &dyn Fn(&mut R)) {
        self.a.reports.clear(); let t0 = self.s.m.board.uart_tx[1].len(); self.s.take_reports(1); self.s.take_reports(2); self.s.take_reports(3);
        f(self); self.step(200.0);
        let tx = &self.s.m.board.uart_tx[1][t0..]; let n3a = tx.windows(2).filter(|w| w == &[0xA5, 0x3A]).count();
        let rs: Vec<String> = self.a.reports.iter().filter(|(_, r)| r.iter().skip(1).any(|&b| b != 0)).map(|(l, r)| format!("{l:?}[{}]", hex(&r[..r.len().min(6)]))).collect();
        println!("  {what:<28} screen frames {n3a:<2} PC reports: {}", if rs.is_empty() { "none".into() } else { rs.join(" ") });
        let _ = self.txp;
    }
    fn round(&mut self, name: &str) {
        println!("[{name}] {}", self.a.status(&mut self.s));
        let turn = |r: &mut R| { r.s.knob(1, 3.0); r.step(80.0); };
        let press = |r: &mut R| { r.s.key(6, 9, true); r.step(40.0); r.s.key(6, 9, false); r.step(80.0); };
        let calc = |r: &mut R| { r.s.key(7, 12, true); r.step(40.0); r.s.key(7, 12, false); r.step(80.0); };
        let both = |r: &mut R| { r.s.key(7, 12, true); r.step(60.0); r.s.key(6, 9, true); r.step(60.0); r.s.key(6, 9, false); r.step(40.0); r.s.key(7, 12, false); r.step(80.0); };
        self.act("turn (screen mode)", &turn);
        self.act("Calc + knob press", &both);
        self.act("turn (computer mode?)", &turn);
        self.act("knob press", &press);
        self.act("Calc", &calc);
        self.act("Calc + knob press (back)", &both);
        self.act("turn (screen mode again)", &turn);
    }
}
fn main() {
    let f = std::env::args().nth(1).expect("keyboard .bin");
    let mut s = Session::used(&std::fs::read(&f).unwrap(), 80);
    s.boot(6000.0).unwrap();
    let mut r = R { s, a: Air::default(), txp: 0 };
    r.step(1500.0);
    r.round("USB cable");
    r.s.set_cable(false); r.step(500.0);
    r.fnkey((4, 1), 80.0); r.step(2500.0);
    r.a.pair_request = true; r.step(2500.0);
    r.round("Bluetooth 1, cable out");
}
