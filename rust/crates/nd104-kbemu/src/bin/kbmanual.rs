//! Remaining checks from https://chilkey.com/pages/nd104-keyboard_support_c
use nd104_kbemu::nd104::kb_state;
use nd104_kbemu::session::Session;
fn led(s: &Session, i: usize) -> [u8; 3] { s.m.board.led_frame().and_then(|f| f.get(i).copied()).unwrap_or([0; 3]) }
fn hex(c: [u8; 3]) -> String { format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2]) }
fn img() -> Vec<u8> { std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap() }
fn boot(cable: bool) -> Session { let mut s = Session::new(&img()); s.boot(6000.0).unwrap(); s.set_cable(cable); s.run_ms(1000.0); s }
fn main() {
    // pairing: hold Fn + Z / V, watch that key's LED and the mode
    for (name, key, li) in [("Z (BT1)", (4usize, 1usize), 82usize), ("V (2.4G)", (4, 4), 85)] {
        let mut s = boot(false);
        s.key(5, 10, true); s.run_ms(30.0); s.key(key.0, key.1, true);
        let mut v = vec![];
        for i in 0..24 { s.run_ms(250.0); let c = led(&s, li); v.push(format!("{:.2}s:{}", (i + 1) as f64 * 0.25, hex(c))); }
        s.key(key.0, key.1, false); s.key(5, 10, false);
        let mut after = vec![];
        for _ in 0..8 { s.run_ms(250.0); after.push(hex(led(&s, li))); }
        let log = String::from_utf8_lossy(&s.m.board.uart_tx[0]).to_string();
        let tail: Vec<&str> = log.lines().filter(|l| l.contains("adv") || l.contains("pair") || l.contains("bluetooth") || l.contains("rf") || l.contains("blueth")).collect();
        println!("hold Fn+{name} 6 s on battery: LED {}\n   after release: {} | mode {:?} | log: {:?}", v.join(" "), after.join(" "), kb_state(&s.m.board.ram), &tail[tail.len().saturating_sub(6)..]);
    }
    // switch back to USB without a cable
    let mut s = boot(false);
    s.key(5, 10, true); s.run_ms(30.0); s.tap(4, 1, 80.0); s.run_ms(30.0); s.key(5, 10, false); s.run_ms(800.0);
    let m1 = kb_state(&s.m.board.ram).mode;
    s.key(5, 10, true); s.run_ms(30.0); s.tap(5, 3, 80.0); s.run_ms(30.0); s.key(5, 10, false); s.run_ms(800.0);
    println!("no cable: Fn+Z -> {m1}; then Fn+Space -> {}", kb_state(&s.m.board.ram).mode);
    // plug USB while in Bluetooth
    s.set_cable(true); s.run_ms(3000.0);
    println!("plug USB while in Bluetooth: mode {} usb configured {}", kb_state(&s.m.board.ram).mode, s.m.usb.configured);
    // idle on USB 12 minutes: no sleep
    let mut s = boot(true);
    s.run_ms(12.0 * 60_000.0);
    let tot: u32 = s.m.board.led_frame().map(|f| f.iter().map(|c| c[0] as u32 + c[1] as u32 + c[2] as u32).sum()).unwrap_or(0);
    println!("USB, idle 12 min: off={} LED total {} usb configured {}", s.m.powered_off.is_some(), tot, s.m.usb.configured);
}
