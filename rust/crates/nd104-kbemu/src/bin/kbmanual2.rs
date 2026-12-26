use nd104_kbemu::nd104::kb_state;
use nd104_kbemu::session::Session;
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    let mut s = Session::new(&img); s.boot(6000.0).unwrap(); s.set_cable(false); s.run_ms(1000.0);
    s.key(5, 10, true); s.run_ms(30.0); s.key(4, 1, true); s.run_ms(3300.0);
    let mut v = String::new();
    for _ in 0..60 { s.run_ms(20.0); let f = s.m.board.led_frame().unwrap_or_default(); let c = f.get(82).copied().unwrap_or([0; 3]); let tot: u32 = f.iter().map(|c| c[0] as u32 + c[1] as u32 + c[2] as u32).sum(); v.push_str(&format!("{:02x}{:02x}{:02x}/{} ", c[0], c[1], c[2], tot)); }
    println!("pairing Fn+Z held, Z LED / all-LED total every 20 ms: {v}");
    s.key(4, 1, false); s.key(5, 10, false); s.run_ms(500.0);
    // USB priority: plug in while in Bluetooth, type A
    s.set_cable(true); s.run_ms(3000.0); s.take_reports(1);
    s.tap(3, 1, 50.0); s.run_ms(300.0);
    println!("Bluetooth mode + USB plugged: mode {} | typing A reaches USB: {}", kb_state(&s.m.board.ram).mode, !s.take_reports(1).is_empty());
    // power-on with USB while the saved mode is Bluetooth
    let mut s2 = Session::from_flash(s.m.board.flash.clone()); s2.boot(6000.0).ok(); s2.run_ms(2000.0); s2.take_reports(1);
    s2.tap(3, 1, 50.0); s2.run_ms(300.0);
    println!("power-on with USB, saved mode Bluetooth: mode {} | A reaches USB: {}", kb_state(&s2.m.board.ram).mode, !s2.take_reports(1).is_empty());
}
