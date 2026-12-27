//! Battery level the firmware computes over time (gp-0x7F2 = 0x20000C1E; source struct 0x200003C8: +1 level, +8 ptr)
use nd104_kbemu::session::Session;
fn main() {
    let pct: u8 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(80);
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
    s.boot(6000.0).unwrap();
    s.set_battery(pct); s.set_cable(false);
    let lp = s.m.board.uart_tx[0].len();
    for i in 0..10 {
        s.run_ms(4000.0);
        let r = &s.m.board.ram;
        println!("t+{:>2}s level byte {:>3}  src {:02x?}  off {}", (i + 1) * 4, r[0x0C1E], &r[0x3C8..0x3D0], s.m.powered_off.is_some());
        if s.m.powered_off.is_some() { break; }
    }
    let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][lp..]).to_string();
    for l in log.lines().filter(|l| { let l = l.to_lowercase(); l.contains("bat") || l.contains("adc") || l.contains("vol") }).take(12) { println!("   kb: {}", l.trim()); }
}
