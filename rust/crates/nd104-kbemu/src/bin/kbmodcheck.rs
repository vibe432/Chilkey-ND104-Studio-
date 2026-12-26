use nd104_kbemu::session::Session;
fn held_until(img: &[u8], keys: &[(usize, usize)], cable: bool, text: &str, max: f64) -> Option<f64> {
    let mut s = Session::new(img); s.boot(6000.0).unwrap(); s.set_cable(cable); s.run_ms(800.0);
    let u0 = s.m.board.uart_tx[0].len();
    for k in keys { s.key(k.0, k.1, true); s.run_ms(20.0); }
    let t0 = s.ms();
    while s.ms() - t0 < max { s.run_ms(50.0); if String::from_utf8_lossy(&s.m.board.uart_tx[0][u0..]).contains(text) { return Some(s.ms() - t0); } }
    None
}
fn main() {
    for f in [nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin"), nd104_kbemu::fwpaths::p("mods/VN001_V3.0.14_manual-match.bin")] {
        let img = std::fs::read(&f).unwrap();
        let r = held_until(&img, &[(5, 3), (7, 10)], true, "factory all default start", 7000.0);
        let d = held_until(&img, &[(5, 10), (3, 0)], false, "deep sleep enter", 8000.0);
        let w = held_until(&img, &[(5, 10), (2, 2)], true, "", 0.0);
        let _ = w;
        println!("{f}\n   Space+Backspace factory reset after {:?} ms | Fn+Caps deep sleep after {:?} ms", r.map(|x| x.round()), d.map(|x| x.round()));
    }
}
