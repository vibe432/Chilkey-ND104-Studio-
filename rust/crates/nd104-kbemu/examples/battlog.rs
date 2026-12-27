//! The keyboard's own log lines in the first 20 s on battery, distinct, to see how it measures the battery.
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
    s.boot(6000.0).unwrap();
    s.set_cable(false);
    let lp = s.m.board.uart_tx[0].len();
    s.run_ms(20000.0);
    let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][lp..]).to_string();
    let mut seen = std::collections::BTreeMap::new();
    for l in log.lines().map(|l| l.trim()).filter(|l| !l.is_empty()) { *seen.entry(l.chars().take(50).collect::<String>()).or_insert(0) += 1; }
    for (l, n) in seen.iter().take(60) { println!("{n:>4}x {l}"); }
    println!("battery byte 0x200003C9 = {}", s.m.board.ram[0x3C9]);
}
