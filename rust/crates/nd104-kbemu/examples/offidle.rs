//! Keyboard with no computer (cable out, no wireless link): what does it do over the first 2 minutes,
//! with and without keys being pressed? Prints its own debug log lines about power/sleep and its screen commands.
use nd104_kbemu::session::Session;
fn main() {
    for (mode, typing) in [("USB mode, letter A every 5 s", 2u8), ("Bluetooth 1 mode, PC off, idle", 10), ("Bluetooth 1 mode, PC off, letter A every 5 s", 12), ("2.4G mode, receiver off, idle", 20)] {
        let fw = std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock());
        let mut s = Session::new(&std::fs::read(&fw).unwrap());
        s.boot(6000.0).unwrap(); s.run_ms(300.0);
        s.set_battery(80); s.set_cable(false);
        let fnk = |s: &mut Session, k: (usize, usize)| { s.key(5, 10, true); s.run_ms(30.0); s.key(k.0, k.1, true); s.run_ms(80.0); s.key(k.0, k.1, false); s.run_ms(30.0); s.key(5, 10, false); s.run_ms(300.0); };
        if typing >= 20 { fnk(&mut s, (4, 4)); } else if typing >= 10 { fnk(&mut s, (4, 1)); }
        let typing = typing % 10 == 2;
        let lp = s.m.board.uart_tx[0].len(); let tp = s.m.board.uart_tx[1].len();
        let t0 = s.ms();
        let mut next_key = 5000.0;
        let limit: f64 = std::env::var("SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(300.0) * 1000.0;
        while s.ms() - t0 < limit && s.m.powered_off.is_none() {
            s.run_ms(50.0);
            if typing && s.ms() - t0 > next_key { s.key(3, 1, true); s.run_ms(40.0); s.key(3, 1, false); next_key += 5000.0; }
        }
        println!("== {mode}: after {:.0} s, powered off: {:?}", (s.ms() - t0) / 1000.0, s.m.powered_off.is_some());
        let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][lp..]).to_string();
        for l in log.lines().filter(|l| { let l = l.to_lowercase(); l.contains("sleep") || l.contains("lcd") || l.contains("idle") || l.contains("power") || l.contains("timeout") || l.contains("shut") }).take(25) { println!("   kb log: {}", l.trim()); }
        let t = &s.m.board.uart_tx[1][tp..];
        let mut i = 0; while i + 4 < t.len() { if t[i] == 0xA5 && t[i + 1] == 0x32 { println!("   to screen: {:02x?}", &t[i..i + 7]); } i += 1; }
    }
}
