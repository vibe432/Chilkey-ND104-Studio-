//! Theory: the 30 s "low power deep sleep" in the emulator comes from a never-saved battery % (restored as 0 -> 1%).
//! Stock firmware, no computer, typing every 5 s; once with the saved battery byte (0x75002) = 0, once = 80.
use nd104_kbemu::session::Session;
fn main() {
    let img = std::fs::read(std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock())).unwrap();
    let secs: f64 = std::env::var("SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(120.0);
    for saved in [80u8] {
        let mut probe = Session::new(&img);
        probe.boot(6000.0).unwrap(); probe.run_ms(1000.0);
        let mut flash = probe.m.board.flash.clone();
        flash[0x75002] = saved;
        let mut s = Session::from_flash(flash);
        s.boot(6000.0).unwrap();
        s.set_cable(false);
        let t0 = s.ms();
        let mut next = 5000.0;
        while s.ms() - t0 < secs * 1000.0 && s.m.powered_off.is_none() { s.run_ms(50.0); if s.ms() - t0 > next { s.key(3, 1, true); s.run_ms(40.0); s.key(3, 1, false); next += 5000.0; } }
        println!("saved battery byte {saved:>2}: firmware battery {}%, after {:.0} s powered off: {}", s.m.board.ram[0x3C9], (s.ms() - t0) / 1000.0, s.m.powered_off.is_some());
    }
}
