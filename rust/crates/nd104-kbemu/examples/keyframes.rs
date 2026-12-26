//! What 0x3A frames does one typed key send to the screen (typed-keys on)? Press / release / repeat?
use nd104_kbemu::session::Session;
fn frames(s: &Session, from: usize) -> Vec<Vec<u8>> {
    let mut l = nd104_kbemu::screenlink::ScreenLink::default();
    l.feed(&s.m.board.uart_tx[1][from..]);
    l.frames.into_iter().filter(|(c, _)| *c == 0x3a).map(|f| f.1).collect()
}
fn main() {
    let mut s = Session::used(&std::fs::read(std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock())).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(500.0);
    println!("typed-keys byte 0x70051 = {:#x}", s.m.board.flash[0x70051]);
    for (what, hold) in [("tap A 60 ms", 60.0), ("hold A 1.5 s", 1500.0)] {
        let p = s.m.board.uart_tx[1].len();
        s.key(3, 1, true); s.run_ms(hold); s.key(3, 1, false); s.run_ms(300.0);
        println!("{what}: {:02x?}", frames(&s, p));
    }
    let p = s.m.board.uart_tx[1].len();
    for _ in 0..5 { s.key(3, 2, true); s.run_ms(40.0); s.key(3, 2, false); s.run_ms(60.0); }
    s.run_ms(300.0);
    println!("5 taps of S: {} frames {:02x?}", frames(&s, p).len(), frames(&s, p));
}
