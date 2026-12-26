//! Find the charger-status input: drive each unused GPIO and watch the Fn LED (green flashing = charging).
use nd104_kbemu::session::Session;
fn fnc(s: &Session) -> [u8; 3] { s.m.board.led_frame().and_then(|f| f.get(108).copied()).unwrap_or([0; 3]) }
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    let pins: Vec<(u32, u32)> = [7, 8, 9, 10, 11, 13, 14].iter().map(|&p| (0u32, p)).chain([9, 10, 11, 14, 15, 23].iter().map(|&p| (1u32, p))).collect();
    for (port, pin) in pins {
        for level in [false, true] {
            let mut s = Session::new(&img); s.set_battery(60); s.boot(6000.0).unwrap();
            s.m.board.drive_pin(port, pin, level);
            s.run_ms(1500.0);
            let mut v = vec![];
            for _ in 0..16 { s.run_ms(125.0); let c = fnc(&s); v.push(c); }
            let green = v.iter().filter(|c| c[1] > 0 && c[0] == 0 && c[2] == 0).count();
            let dark = v.iter().filter(|c| c[0] == 0 && c[1] == 0 && c[2] == 0).count();
            if green > 3 { println!("P{}{} {}: Fn green {} / dark {} of 16 samples: {:02x?}", if port == 0 { 'A' } else { 'B' }, pin, if level { "high" } else { "low" }, green, dark, &v[..8]); }
        }
    }
    println!("done");
}
