use nd104_kbemu::session::Session;
use nd104_kbemu::screenlink::{describe, ScreenLink};
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
    s.boot(6000.0).unwrap(); s.run_ms(800.0);
    let u1 = s.m.board.uart_tx[1].len();
    s.key(5, 3, true); s.run_ms(20.0); s.key(7, 10, true); s.run_ms(4900.0);
    let mut line = vec![];
    for _ in 0..30 {
        s.run_ms(100.0);
        let f = s.m.board.led_frame().unwrap_or_default();
        let sum: u32 = f.iter().take(115).map(|c| c[0] as u32 + c[1] as u32 + c[2] as u32).sum();
        let white = f.iter().take(115).filter(|c| c[0] > 20 && c[1] > 20 && c[2] > 20 && (c[0] as i32 - c[2] as i32).abs() < 8).count();
        let fnc = f.get(108).map(|c| format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])).unwrap_or_default();
        line.push(format!("{sum}/{white}w/fn{fnc}"));
        if line.len() == 12 { s.key(7, 10, false); s.key(5, 3, false); }
    }
    println!("LED total/white-count/Fn colour every 100 ms from 4.9 s: {}", line.join(" "));
    let mut l = ScreenLink::default(); l.feed(&s.m.board.uart_tx[1][u1..]);
    for (c, p) in &l.frames { if *c != 0x35 && *c != 0x3a { println!("screen: {}", describe(*c, p)); } }
}
