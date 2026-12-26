//! Battery ADC value -> battery % reported by the firmware (on battery).
use nd104_kbemu::screenlink::ScreenLink;
use nd104_kbemu::session::Session;
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    for v in (3560..=4095).step_by(35) {
        let mut s = Session::new(&img);
        s.m.board.adc = [v as u16; 16];
        s.boot(6000.0).ok();
        s.set_cable(false);
        let p = s.m.board.uart_tx[1].len();
        let l0 = s.m.board.uart_tx[0].len();
        s.run_ms(6000.0);
        let mut l = ScreenLink::default();
        l.feed(&s.m.board.uart_tx[1][p..]);
        let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][l0..]).replace('\n', " | ");
        let lv: Vec<&str> = log.split(" | ").filter(|x| x.contains("level") || x.contains("bat") || x.contains("low")).take(4).collect();
        println!("adc {v:4}: screen battery {:?}  log {:?}", l.battery, lv);
    }
}
