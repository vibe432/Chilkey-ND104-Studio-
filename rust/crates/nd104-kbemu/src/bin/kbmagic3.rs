use nd104_kbemu::nd104::kb_state;
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
    s.boot(6000.0).unwrap(); s.run_ms(800.0);
    // customise: VIA remap layer0 r3c1 (A) -> B (0x05), dim backlight, NKRO on, Mac mode
    s.via(&[0x05, 0, 3, 1, 0x00, 0x05]);
    s.key(5, 10, true); s.run_ms(30.0); s.tap(5, 12, 60.0); s.tap(4, 6, 60.0); s.run_ms(30.0); s.key(5, 10, false); s.run_ms(500.0);
    let show = |s: &mut Session, t: &str| {
        let k = s.via(&[0x04, 0, 3, 1]).map(|r| format!("{:02x}{:02x}", r[4], r[5]));
        println!("{t}: A key mapped to {:?}, brightness {:?}, nkro {}, mode {}", k, s.via(&[0x08, 3, 1]).map(|r| r[3]), kb_state(&s.m.board.ram).nkro, kb_state(&s.m.board.ram).mode);
    };
    show(&mut s, "customised");
    let u0 = s.m.board.uart_tx[0].len();
    s.key(4, 0, true); s.run_ms(30.0); s.key(4, 11, true); s.run_ms(30.0);
    s.tap(7, 10, 60.0); s.run_ms(30.0); s.key(4, 11, false); s.run_ms(30.0); s.key(4, 0, false); s.run_ms(1500.0);
    println!("log: {}", String::from_utf8_lossy(&s.m.board.uart_tx[0][u0..]).replace('\n', " | "));
    show(&mut s, "after LShift+RShift+Backspace");
    let flash = s.m.board.flash.clone();
    let mut s2 = Session::from_flash(flash);
    s2.boot(6000.0).unwrap(); s2.run_ms(1500.0);
    show(&mut s2, "after power cycle");
    s2.take_reports(1); s2.tap(3, 1, 50.0); s2.run_ms(200.0);
    println!("pressing A after power cycle sends: {:?}", s2.take_reports(1).iter().map(|r| nd104_kbemu::usb::hex(r)).collect::<Vec<_>>());
    println!("device still answers VIA: {:?}", s2.via(&[0x01]).map(|r| r[2]));
}
