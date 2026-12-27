//! Space + Backspace factory reset: how long must it be held, and what do the LEDs show.
use nd104_kbemu::session::Session;
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    for hold in [1000.0, 2000.0, 2500.0, 3000.0, 3500.0, 4000.0, 5000.0] {
        let mut s = Session::new(&img);
        s.boot(6000.0).unwrap(); s.run_ms(800.0);
        s.via(&[0x05, 0, 3, 1, 0x00, 0x05]); // remap A -> B so a reset is visible
        let u0 = s.m.board.uart_tx[0].len();
        s.key(5, 3, true); s.run_ms(20.0); s.key(7, 10, true);
        let t0 = s.ms();
        let mut fired = None;
        let mut fnled = vec![];
        while s.ms() - t0 < hold {
            s.run_ms(100.0);
            let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][u0..]).to_string();
            if fired.is_none() && log.contains("factory all default start") { fired = Some(s.ms() - t0); }
            if let Some(f) = s.m.board.led_frame() { if let Some(c) = f.get(108) { fnled.push(format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])); } }
        }
        s.key(7, 10, false); s.key(5, 3, false); s.run_ms(1500.0);
        let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][u0..]).to_string();
        if fired.is_none() && log.contains("factory all default start") { fired = Some(hold); }
        let a = s.via(&[0x04, 0, 3, 1]).map(|r| format!("{:02x}{:02x}", r[4], r[5]));
        fnled.dedup();
        println!("hold {:.1} s: reset {} (A key now {:?}) | Fn LED during hold: {}", hold / 1000.0, fired.map(|t| format!("YES after {:.1} s", t / 1000.0)).unwrap_or("no".into()), a, fnled.iter().take(8).cloned().collect::<Vec<_>>().join(" "));
    }
}
