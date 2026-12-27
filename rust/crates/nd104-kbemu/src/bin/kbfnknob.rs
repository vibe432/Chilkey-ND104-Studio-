//! Fn + knob turn with the GUI's saved settings vs factory-fresh: what goes to the screen.
use nd104_kbemu::screenlink::{describe, ScreenLink};
use nd104_kbemu::session::Session;
use nd104_kbemu::nd104::kb_state;
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    let saved = std::fs::read(format!("{}/.config/nd104-emu/keyboard_eeprom.bin", std::env::var("HOME").unwrap())).ok();
    for (name, ee) in [("factory-fresh", None), ("your saved settings", saved)] {
        let mut s = Session::new(&img);
        if let Some(d) = &ee { s.m.board.flash[0x70000..0x78000].copy_from_slice(d); }
        s.boot(6000.0).unwrap(); s.run_ms(1500.0);
        let p = s.m.board.uart_tx[1].len();
        for ep in 1..4 { s.take_reports(ep); }
        s.key(5, 10, true); s.run_ms(300.0);
        s.knob(1, 2.0); s.run_ms(500.0);
        s.key(5, 10, false); s.run_ms(300.0);
        let mut l = ScreenLink::default(); l.feed(&s.m.board.uart_tx[1][p..]);
        let fr: Vec<String> = l.frames.iter().filter(|(c, _)| *c != 0x35).map(|(c, p)| describe(*c, p)).collect();
        let usb: Vec<String> = (1..4).flat_map(|ep| s.take_reports(ep)).map(|r| nd104_kbemu::usb::hex(&r)).collect();
        println!("{name}: state {:?}\n   to screen: {:?}\n   usb: {:?}", kb_state(&s.m.board.ram), fr, usb);
        // encoder map for layer 0/1 via VIA (cmd 0x14 get_encoder: layer, id, clockwise)
        for layer in 0..2u8 { for cw in 0..2u8 { if let Some(r) = s.via(&[0x14, layer, 0, cw]) { print!("   enc L{layer} {}: {:02x}{:02x}", if cw == 1 { "cw " } else { "ccw" }, r[4], r[5]); } } }
        println!();
    }
}
