use nd104_kbemu::session::Session;
fn tot(s: &Session) -> u32 { s.m.board.led_frame().map(|f| f.iter().take(115).map(|c| c[0] as u32 + c[1] as u32 + c[2] as u32).sum()).unwrap_or(0) }
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    let mut s = Session::new(&img); s.boot(6000.0).unwrap(); s.set_cable(false); s.run_ms(800.0);
    s.key(5, 10, true); s.run_ms(30.0); s.key(4, 4, true); s.run_ms(3400.0);
    let mut v = vec![]; for _ in 0..16 { s.run_ms(30.0); let c = s.m.board.led_frame().and_then(|f| f.get(85).copied()).unwrap_or([0; 3]); v.push(format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])); }
    println!("Fn+V held (2.4G pairing) V LED every 30 ms: {}", v.join(" "));
    // backlight limit on battery
    for toggle in [false, true] {
        let mut s = Session::new(&img); s.boot(6000.0).unwrap();
        if toggle { s.key(5, 10, true); s.run_ms(30.0); s.key(4, 11, true); s.run_ms(30.0); s.tap(3, 6, 80.0); s.key(4, 11, false); s.key(5, 10, false); s.run_ms(500.0); }
        s.run_ms(500.0); let usb = tot(&s);
        s.set_cable(false); s.run_ms(2000.0); let bat = tot(&s);
        println!("Fn+RS+H toggled {toggle}: key LED total on USB {usb}, on battery {bat} ({:.0}%), eeprom 0x70007={:#04x}", bat as f64 * 100.0 / usb as f64, s.m.board.flash[0x70007]);
    }
}
