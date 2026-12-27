//! Log of entering Bluetooth pairing mode (unpaired BT1 by Fn+Z tap, then Fn+Z held 3.5 s), then one radio timeout.
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;
fn main() {
    let mut s = Session::used(&std::fs::read(std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock())).unwrap(), 80);
    let mut a = Air::default();
    s.boot(6000.0).unwrap(); s.run_ms(500.0);
    let st = |s: &mut Session, a: &mut Air, ms: f64| { let t = s.ms(); while s.ms() - t < ms && s.m.powered_off.is_none() { s.run_ms(5.0); a.tick(s); } };
    let mut pos = s.m.board.uart_tx[0].len();
    let mut dump = |s: &mut Session, a: &mut Air, what: &str| { let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][pos..]).to_string(); pos = s.m.board.uart_tx[0].len();
        println!("== {what} [{}] adv={}", a.status(s), a.advertising()); for l in log.lines().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.contains("processed")) { println!("   {l}"); } };
    let hold = std::env::var("HOLD").map(|v| v == "1").unwrap_or(false);
    s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(4, 1, true); st(&mut s, &mut a, if hold { 3600.0 } else { 80.0 }); s.key(4, 1, false); st(&mut s, &mut a, 30.0); s.key(5, 10, false); st(&mut s, &mut a, 2500.0);
    dump(&mut s, &mut a, if hold { "Fn+Z held" } else { "Fn+Z tap" });
    a.in_range = false; s.set_cable(false); st(&mut s, &mut a, 2000.0);
    dump(&mut s, &mut a, "unplugged");
    a.radio_adv_timeout(&mut s); st(&mut s, &mut a, 3000.0);
    dump(&mut s, &mut a, "after radio timeout");
    a.radio_adv_timeout(&mut s); st(&mut s, &mut a, 3000.0);
    dump(&mut s, &mut a, "after 2nd radio timeout");
}
