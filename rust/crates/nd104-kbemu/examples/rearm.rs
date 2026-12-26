//! How often are the sleep timers re-armed while typing? (USB cable in / cable out / Bluetooth connected on battery)
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;
fn main() {
    let fw = std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock());
    for mode in ["cable in", "cable out (no computer)", "Bluetooth connected, battery"] {
        let mut s = Session::new(&std::fs::read(&fw).unwrap());
        let mut a = Air::default();
        s.boot(6000.0).unwrap(); s.run_ms(500.0);
        let st = |s: &mut Session, a: &mut Air, ms: f64| { let t = s.ms(); while s.ms() - t < ms { s.run_ms(2.0); a.tick(s); } };
        if mode != "cable in" { s.set_battery(80); s.set_cable(false); st(&mut s, &mut a, 300.0); }
        if mode.starts_with("Bluetooth") {
            s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(4, 1, true); st(&mut s, &mut a, 80.0); s.key(4, 1, false); st(&mut s, &mut a, 30.0); s.key(5, 10, false); st(&mut s, &mut a, 2500.0);
            a.pair_request = true; st(&mut s, &mut a, 1500.0);
        }
        let lp = s.m.board.uart_tx[0].len();
        let t0 = s.ms();
        for _ in 0..12 { s.key(3, 1, true); st(&mut s, &mut a, 40.0); s.key(3, 1, false); st(&mut s, &mut a, 4960.0); }
        let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][lp..]).to_string();
        let n = log.lines().filter(|l| l.contains("sleep timeout")).count();
        let other: Vec<&str> = log.lines().filter(|l| l.to_lowercase().contains("sleep")).take(6).collect();
        println!("{mode:<30} 12 key presses over {:.0} s: 'sleep timeout' (re-arm) logged {n} times; link: {}; {:?}", (s.ms() - t0) / 1000.0, a.status(&mut s), other);
    }
}
