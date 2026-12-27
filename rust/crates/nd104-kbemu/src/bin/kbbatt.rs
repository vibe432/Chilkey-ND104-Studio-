//! Fn + Backspace battery display on the 1..0 keys, at several battery levels.
use nd104_kbemu::session::Session;
use nd104_kbemu::nd104::LED_INDEX;
fn main() {
    for (cable, adc) in [(false, None), (true, None)] {
        let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
        s.boot(6000.0).unwrap();
        if let Some(a) = adc { s.m.board.adc = a; }
        s.set_cable(cable);
        s.run_ms(1500.0);
        let p = s.m.board.uart_tx[0].len();
        s.key(5, 10, true); s.run_ms(30.0); s.key(7, 10, true);
        let mut shots = vec![];
        for t in [200.0, 1000.0, 2500.0] {
            s.run_ms(if shots.is_empty() { t } else { t - [200.0, 1000.0, 2500.0][shots.len() - 1] });
            let f = s.m.board.led_frame().unwrap_or_default();
            let row: Vec<String> = (1..=10).map(|c| { let i = LED_INDEX[1][c] as usize; f.get(i).map(|x| format!("{:02x}{:02x}{:02x}", x[0], x[1], x[2])).unwrap_or("-".into()) }).collect();
            shots.push(format!("{:.1}s: 1..0 = {}", t / 1000.0, row.join(" ")));
        }
        s.key(7, 10, false); s.key(5, 10, false); s.run_ms(500.0);
        println!("cable {}: battery adc {:?}", if cable { "in" } else { "out" }, s.m.board.adc);
        for x in shots { println!("   {x}"); }
        println!("   log: {}", String::from_utf8_lossy(&s.m.board.uart_tx[0][p..]).replace('\n', " | ").chars().take(200).collect::<String>());
        println!("   reports: {:?}", s.take_reports(1).iter().map(|r| nd104_kbemu::usb::hex(r)).collect::<Vec<_>>());
    }
}
