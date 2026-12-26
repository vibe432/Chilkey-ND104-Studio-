use nd104_kbemu::session::Session;
fn fnled(s: &Session) -> String { s.m.board.led_frame().and_then(|f| f.get(108).map(|c| format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2]))).unwrap_or("-".into()) }
fn total(s: &Session) -> u32 { s.m.board.led_frame().map(|f| f.iter().map(|c| c[0] as u32 + c[1] as u32 + c[2] as u32).sum()).unwrap_or(0) }
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    // charging: USB in, battery 60%
    let mut s = Session::new(&img);
    s.set_battery(60); s.boot(6000.0).unwrap();
    let mut v = vec![]; for _ in 0..12 { s.run_ms(250.0); v.push(fnled(&s)); }
    println!("USB in, battery 60%: Fn LED every 250 ms: {}", v.join(" "));
    s.set_battery(100); s.run_ms(3000.0);
    let mut v = vec![]; for _ in 0..8 { s.run_ms(250.0); v.push(fnled(&s)); }
    println!("USB in, battery 100%: Fn LED: {}", v.join(" "));
    // idle on battery
    let mut s = Session::new(&img);
    s.boot(6000.0).unwrap(); s.set_cable(false); s.run_ms(1000.0);
    let u0 = s.m.board.uart_tx[0].len();
    s.run_ms(8.0 * 60_000.0);
    for min in 9..=11 {
        s.run_ms(60_000.0);
        let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][u0..]).replace('\n', " | ");
        println!("battery idle {min:2} min: LED total {:6} off={} log: {}", total(&s), s.m.powered_off.is_some(), log.chars().rev().take(90).collect::<String>().chars().rev().collect::<String>());
    }
    println!("sleep power plan {:#06x}", s.m.off_plan);
    s.tap(3, 1, 50.0); s.run_ms(1500.0);
    println!("after pressing A: LED total {} off={} reboots={} resumes={}", total(&s), s.m.powered_off.is_some(), s.m.reboots, s.m.resumes);
}
