use nd104_kbemu::screenlink::{describe, ScreenLink};
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
    s.boot(6000.0).unwrap(); s.run_ms(1000.0);
    for ep in 1..4 { s.take_reports(ep); }
    let p = s.m.board.uart_tx[1].len();
    let ee = s.m.board.flash[0x70000..0x78000].to_vec();
    s.key(5, 10, true); s.run_ms(40.0); s.key(4, 11, true); s.run_ms(40.0);
    s.knob_press(true); s.run_ms(80.0); s.knob_press(false); s.run_ms(40.0);
    s.key(4, 11, false); s.run_ms(40.0); s.key(5, 10, false); s.run_ms(500.0);
    let mut l = ScreenLink::default(); l.feed(&s.m.board.uart_tx[1][p..]);
    for (c, pl) in &l.frames { if *c != 0x35 { println!("screen: {}", describe(*c, pl)); } }
    let f = &s.m.board.flash[0x70000..0x78000];
    println!("eeprom changed: {:?}", (0..f.len()).filter(|&i| f[i] != ee[i]).map(|i| format!("{:x}:{:02x}>{:02x}", 0x70000 + i, ee[i], f[i])).collect::<Vec<_>>());
    for ep in 1..4 { for r in s.take_reports(ep) { println!("usb ep{ep}: {}", nd104_kbemu::usb::hex(&r)); } }
}
