use nd104_kbemu::session::Session;
fn trace(s: &mut Session) -> String {
    let mut v = vec![];
    for _ in 0..16 { s.run_ms(250.0); let f = s.m.board.led_frame().unwrap_or_default(); v.push(f.iter().take(115).map(|c| c[0] as u32 + c[1] as u32 + c[2] as u32).sum::<u32>().to_string()); }
    v.join(" ")
}
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    let mut s = Session::new(&img);
    println!("power-on, default: {}", trace(&mut s));
    s.key(5, 10, true); s.run_ms(30.0); s.key(4, 11, true); s.run_ms(30.0); s.tap(3, 9, 80.0); s.key(4, 11, false); s.key(5, 10, false); s.run_ms(800.0);
    println!("eeprom 0x70007 = {:#04x}", s.m.board.flash[0x70007]);
    let mut s2 = Session::from_flash(s.m.board.flash.clone());
    println!("power-on after Fn+RS+L: {}", trace(&mut s2));
}
