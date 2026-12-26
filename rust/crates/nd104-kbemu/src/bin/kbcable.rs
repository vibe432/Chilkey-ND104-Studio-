//! Check what the firmware does when the USB cable is pulled and plugged back.
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
    s.boot(5000.0).unwrap();
    let pos = s.m.board.uart_tx[0].len();
    s.set_cable(false);
    s.run_ms(3000.0);
    let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][pos..]).to_string();
    println!("after unplug: usb attached={} configured={} mode={}\n  firmware log: {}", s.m.usb.attached, s.m.usb.configured, nd104_kbemu::nd104::kb_state(&s.m.board.ram).mode, log.replace('\n', " | ").chars().take(400).collect::<String>());
    let pos = s.m.board.uart_tx[0].len();
    s.set_cable(true);
    s.run_ms(3000.0);
    let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][pos..]).to_string();
    println!("after replug: usb attached={} configured={}\n  firmware log: {}", s.m.usb.attached, s.m.usb.configured, log.replace('\n', " | ").chars().take(400).collect::<String>());
}
