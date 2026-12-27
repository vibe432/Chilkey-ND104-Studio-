use nd104_kbemu::session::Session;
fn fnc(s: &mut Session) -> String { let mut v = vec![]; for _ in 0..6 { s.run_ms(200.0); let c = s.m.board.led_frame().and_then(|f| f.get(108).copied()).unwrap_or([0; 3]); v.push(format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])); } v.join(" ") }
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
    s.set_battery(60); s.boot(6000.0).unwrap(); s.run_ms(1000.0);
    println!("USB in, 60%:          Fn {}", fnc(&mut s));
    s.key(5, 10, true); s.run_ms(30.0); s.tap(4, 7, 80.0); s.run_ms(30.0); s.key(5, 10, false); s.run_ms(500.0);
    println!("after Fn+M:           Fn {}", fnc(&mut s));
    s.key(5, 10, true); s.run_ms(30.0); s.tap(4, 7, 80.0); s.run_ms(30.0); s.key(5, 10, false); s.run_ms(500.0);
    println!("after Fn+M again:     Fn {}", fnc(&mut s));
    s.set_battery(100); s.run_ms(1000.0);
    println!("USB in, 100% (full):  Fn {}", fnc(&mut s));
    s.set_battery(60); s.set_cable(false); s.run_ms(1000.0);
    println!("cable out, 60%:       Fn {}", fnc(&mut s));
}
