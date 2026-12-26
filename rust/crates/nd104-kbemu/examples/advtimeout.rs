//! Bluetooth out of range: when does the keyboard stop searching ("Advertising timeout"), and what does it print?
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;
fn main() {
    let mut s = Session::used(&std::fs::read(std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock())).unwrap(), 80);
    let mut a = Air::default();
    s.boot(6000.0).unwrap(); s.run_ms(500.0);
    let st = |s: &mut Session, a: &mut Air, ms: f64| { let t = s.ms(); while s.ms() - t < ms && s.m.powered_off.is_none() { s.run_ms(5.0); a.tick(s); } };
    s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(4, 1, true); st(&mut s, &mut a, 80.0); s.key(4, 1, false); st(&mut s, &mut a, 30.0); s.key(5, 10, false); st(&mut s, &mut a, 2500.0);
    a.pair_request = true; st(&mut s, &mut a, 2500.0);
    s.set_battery(80); s.set_cable(false); st(&mut s, &mut a, 1000.0);
    let pos = s.m.board.uart_tx[0].len(); let t0 = s.ms();
    a.in_range = false;
    let mins: f64 = std::env::var("MINS").ok().and_then(|v| v.parse().ok()).unwrap_or(4.0);
    let mut seen = 0usize;
    while s.ms() - t0 < mins * 60000.0 && s.m.powered_off.is_none() {
        st(&mut s, &mut a, 1000.0);
        let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][pos..]).to_string();
        let lines: Vec<&str> = log.lines().filter(|l| { let l = l.trim(); !l.is_empty() && !l.contains("processed") }).collect();
        for l in &lines[seen..] { println!("{:7.1}s kb: {}", (s.ms() - t0) / 1000.0, l.trim()); }
        seen = lines.len();
    }
    println!("end: {} off={:?}", a.status(&mut s), s.m.powered_off.is_some());
}
