//! Bluetooth: when the radio's advertising time runs out (out of range / PC off), does the keyboard search again?
//! usage: advrestart [firmware.bin]    env ROUNDS (default 4)
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;
fn main() {
    let fw = std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock());
    let rounds: usize = std::env::var("ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(4);
    let mut ok = 0;
    for case in ["paired slot, PC out of range", "unpaired slot (pairing mode)"] {
        let mut s = Session::used(&std::fs::read(&fw).unwrap(), 80);
        let mut a = Air::default();
        s.boot(6000.0).unwrap(); s.run_ms(500.0);
        let st = |s: &mut Session, a: &mut Air, ms: f64| { let t = s.ms(); while s.ms() - t < ms && s.m.powered_off.is_none() { s.run_ms(5.0); a.tick(s); } };
        s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(4, 1, true); st(&mut s, &mut a, 80.0); s.key(4, 1, false); st(&mut s, &mut a, 30.0); s.key(5, 10, false); st(&mut s, &mut a, 2500.0);
        if case.starts_with("paired") { a.pair_request = true; st(&mut s, &mut a, 2500.0); }
        s.set_battery(80); s.set_cable(false); st(&mut s, &mut a, 1000.0);
        a.in_range = false; st(&mut s, &mut a, 3000.0);
        println!("{case}: {}", a.status(&mut s));
        let mut restarted = 0;
        for r in 0..rounds {
            let was = a.advertising();
            let pos = s.m.board.uart_tx[0].len();
            a.radio_adv_timeout(&mut s);
            st(&mut s, &mut a, std::env::var("GAP_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(6000.0));
            let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][pos..]).to_string();
            let lines: Vec<&str> = log.lines().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.contains("processed")).collect();
            if a.advertising() { restarted += 1; }
            println!("  timeout {}: advertising before {was}, after {}  log {:?}", r + 1, a.advertising(), lines);
        }
        a.in_range = true; st(&mut s, &mut a, 3000.0);
        println!("  back in range: {}", a.status(&mut s));
        if restarted == rounds { ok += 1; }
        println!("  => searched again after {restarted}/{rounds} timeouts");
    }
    println!("RESULT {ok}/2 cases keep searching");
}
