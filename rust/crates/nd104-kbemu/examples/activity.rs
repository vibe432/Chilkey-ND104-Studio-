//! Does a key press restart the sleep timers? Count passes through the event-8 handler (0x28dbe) and the
//! minutes timer start (0x28e30) after key presses, cable in vs cable out (no computer).
use nd104_kbemu::session::Session;
fn main() {
    let fw = std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock());
    for cable in [true, false] {
        let mut s = Session::new(&std::fs::read(&fw).unwrap());
        s.boot(6000.0).unwrap(); s.run_ms(1000.0);
        if !cable { s.set_battery(80); s.set_cable(false); s.run_ms(3000.0); }
        let watch = [0x28db6u32, 0x28dbe, 0x28e30, 0x28dfa, 0x28e5e];
        let mut hits = [0u32; 5];
        for _ in 0..3 {
            s.key(3, 1, true); s.run_ms(30.0); s.key(3, 1, false);
            let t = s.ms();
            while s.ms() - t < 400.0 { s.m.run(1); if let Some(i) = watch.iter().position(|&w| w == s.m.cpu.pc) { hits[i] += 1; } }
        }
        println!("cable {}: event-8 entry {} / branch {} / minutes timers {} / short timers {} / busy-retry {}", if cable { "in " } else { "out" }, hits[0], hits[1], hits[2], hits[3], hits[4]);
    }
}
