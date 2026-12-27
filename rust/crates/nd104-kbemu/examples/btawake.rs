//! On battery, a key every 5 s for N minutes: does the keyboard stay awake? (Bluetooth connected vs no computer)
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;
fn main() {
    let fw = std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock());
    let mins: f64 = std::env::var("MINS").ok().and_then(|v| v.parse().ok()).unwrap_or(12.0);
    let modes: Vec<String> = std::env::args().skip(2).collect();
    for mode in if modes.is_empty() { vec!["bt".to_string(), "none".to_string()] } else { modes } {
        let mut s = Session::used(&std::fs::read(&fw).unwrap(), 80);
        let mut a = Air::default();
        s.boot(6000.0).unwrap(); s.run_ms(500.0);
        let st = |s: &mut Session, a: &mut Air, ms: f64| { let t = s.ms(); while s.ms() - t < ms && s.m.powered_off.is_none() { s.run_ms(5.0); a.tick(s); } };
        if mode == "bt" {                                 // pair with the cable in (as the wireless test does), then unplug
            s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(4, 1, true); st(&mut s, &mut a, 80.0); s.key(4, 1, false); st(&mut s, &mut a, 30.0); s.key(5, 10, false); st(&mut s, &mut a, 2500.0);
            a.pair_request = true; st(&mut s, &mut a, 1500.0);
            println!("   after pairing: {}", a.status(&mut s));
        }
        s.set_battery(80); s.set_cable(false); st(&mut s, &mut a, 1000.0);
        println!("   on battery: {}", a.status(&mut s));
        let t0 = s.ms();
        while s.ms() - t0 < mins * 60_000.0 && s.m.powered_off.is_none() { s.key(3, 1, true); st(&mut s, &mut a, 40.0); s.key(3, 1, false); st(&mut s, &mut a, 4960.0); }
        for e in a.events.drain(..) { println!("   event: {e}"); }
        println!("   keyboard restarts: {}", s.m.reboots);
        let log = String::from_utf8_lossy(&s.m.board.uart_tx[0]).to_string();
        if std::env::var("KBLOG").is_ok() { for l in log.lines().filter(|l| !l.contains("processed") && !l.trim().is_empty()).rev().take(40).collect::<Vec<_>>().into_iter().rev() { println!("   kb: {l}"); } }
        let last: Vec<&str> = log.lines().filter(|l| { let l = l.to_lowercase(); l.contains("sleep") || l.contains("shutdown") }).collect();
        println!("{mode}: typing every 5 s -> {} after {:.1} min; {}; last sleep lines {:?}", if s.m.powered_off.is_some() { "SLEPT" } else { "still awake" }, (s.ms() - t0) / 60_000.0, a.status(&mut s), &last[last.len().saturating_sub(3)..]);
    }
}
