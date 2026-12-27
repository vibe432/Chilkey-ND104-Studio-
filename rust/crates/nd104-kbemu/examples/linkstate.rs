//! What does the keyboard tell the screen (0x35 status frame) about its link: USB, BT connected, BT searching, BT pairing?
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;
fn last35(s: &Session) -> Vec<u8> {
    let mut l = nd104_kbemu::screenlink::ScreenLink::default();
    l.feed(&s.m.board.uart_tx[1]);
    l.frames.into_iter().filter(|(c, _)| *c == 0x35).last().map(|f| f.1).unwrap_or_default()
}
fn main() {
    let mut s = Session::used(&std::fs::read(std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock())).unwrap(), 80);
    let mut a = Air::default();
    s.boot(6000.0).unwrap(); s.run_ms(500.0);
    let st = |s: &mut Session, a: &mut Air, ms: f64| { let t = s.ms(); while s.ms() - t < ms && s.m.powered_off.is_none() { s.run_ms(5.0); a.tick(s); } };
    let mut show = |s: &mut Session, a: &mut Air, what: &str| { st(s, a, 2500.0); println!("{what:28} {:02x?}  [{}]", last35(s), a.status(s)); };
    let fnkey = |s: &mut Session, a: &mut Air, r: usize, c: usize, ms: f64| { s.key(5, 10, true); st(s, a, 30.0); s.key(r, c, true); st(s, a, ms); s.key(r, c, false); st(s, a, 30.0); s.key(5, 10, false); };
    show(&mut s, &mut a, "usb");
    fnkey(&mut s, &mut a, 4, 1, 80.0); show(&mut s, &mut a, "bt1 switch (unpaired)");
    fnkey(&mut s, &mut a, 4, 1, 3500.0); show(&mut s, &mut a, "bt1 pairing held");
    a.pair_request = true; show(&mut s, &mut a, "bt1 paired+connected");
    s.set_battery(80); s.set_cable(false); show(&mut s, &mut a, "bt1 connected, no cable");
    a.in_range = false; show(&mut s, &mut a, "bt1 out of range");
    st(&mut s, &mut a, 20000.0); show(&mut s, &mut a, "bt1 out of range +20s");
    st(&mut s, &mut a, 60000.0); show(&mut s, &mut a, "bt1 out of range +80s");
    a.in_range = true; show(&mut s, &mut a, "bt1 back in range");
    fnkey(&mut s, &mut a, 4, 2, 80.0); show(&mut s, &mut a, "bt2 switch (unpaired)");
    fnkey(&mut s, &mut a, 4, 4, 80.0); show(&mut s, &mut a, "2.4g");
    for e in a.events.drain(..) { println!("   event: {e}"); }
}
