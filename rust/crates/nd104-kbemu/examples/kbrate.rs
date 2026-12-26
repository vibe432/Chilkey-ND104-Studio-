//! How many frames per second does the keyboard send the screen, and which? (cable in / cable out)
use nd104_kbemu::session::Session;
fn main() {
    for cable in [true, false] {
        let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
        s.boot(6000.0).unwrap(); s.run_ms(2000.0);
        if !cable { s.set_battery(80); s.set_cable(false); s.run_ms(500.0); }
        let t0 = s.m.board.uart_tx[1].len();
        s.run_ms(10_000.0);
        let t = &s.m.board.uart_tx[1][t0..];
        let mut counts = std::collections::BTreeMap::new();
        let mut i = 0; let mut last35: Vec<u8> = vec![]; let mut changes = 0;
        while i + 4 < t.len() { if t[i] == 0xA5 { let n = t[i + 3] as usize; *counts.entry(t[i + 1]).or_insert(0) += 1;
            if t[i + 1] == 0x35 { let f = t[i..(i + 5 + n).min(t.len())].to_vec(); if f != last35 { changes += 1; last35 = f; } } i += 5 + n; } else { i += 1; } }
        println!("cable {}: in 10 s: {:?} bytes {}; distinct 0x35 contents {}", if cable { "in" } else { "out" }, counts.iter().map(|(k, v)| format!("{k:02x}:{v}")).collect::<Vec<_>>(), t.len(), changes);
        if let Some(p) = t.windows(2).position(|w| w == [0xA5, 0x35]) { println!("   sample 0x35: {:02x?}", &t[p..(p + 29).min(t.len())]); }
    }
}
