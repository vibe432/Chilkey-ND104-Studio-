//! Deep sleep (Fn + Caps Lock held on battery) and waking, with the chip's real shutdown.
use nd104_kbemu::session::Session;
fn log(s: &Session, from: usize) -> String {
    String::from_utf8_lossy(&s.m.board.uart_tx[0][from..]).replace('\n', " | ").chars().take(300).collect()
}
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
    s.boot(6000.0).unwrap();
    s.set_cable(false);
    s.run_ms(1500.0);
    let p = s.m.board.uart_tx[0].len();
    s.key(5, 10, true); s.run_ms(30.0); s.key(3, 0, true);
    let t0 = s.ms();
    while !log(&s, p).contains("deep sleep enter") && s.ms() - t0 < 12000.0 { s.run_ms(50.0); }
    println!("'deep sleep enter' logged after holding {:.0} ms", s.ms() - t0);
    while s.m.powered_off.is_none() && s.ms() - t0 < 12000.0 { s.run_ms(50.0); }
    println!("Fn+Caps held {:.0} ms -> powered off: {:?} (PA/PB wake masks), log: {}", s.ms() - t0, s.m.powered_off.map(|(a, b)| format!("{a:04x}/{b:04x}")), log(&s, p));
    s.run_ms(500.0);
    println!("still holding the keys 0.5 s later: off={} wakes={}", s.m.powered_off.is_some(), s.m.shutdown_wakes);
    s.key(3, 0, false); s.key(5, 10, false);
    s.run_ms(3000.0);
    let tr = s.m.board.regs[0x1030];
    println!("rtc flag/ctrl {tr:#04x}, rtc wakes {}", s.m.rtc_wakes);
    if std::env::args().any(|a| a == "--long") {
        for min in 1..=30 { s.run_ms(60_000.0); if s.m.powered_off.is_none() { println!("woke by itself after ~{min} min (rtc wakes {})", s.m.rtc_wakes); break; } }
        println!("after up to 30 min off: off={} reboots={}", s.m.powered_off.is_some(), s.m.reboots);
    }
    println!("wake masks PA/PB: {:?}  R8_SLP_WAKE_CTRL={:#04x}  R16_POWER_PLAN={:#06x}", s.m.powered_off.map(|(a, b)| format!("{a:04x}/{b:04x}")), s.m.board.reg16(0x100e) & 0xff, s.m.board.reg16(0x1020));
    if std::env::args().any(|a| a == "--usb") {
        s.set_cable(true); s.run_ms(1000.0);
        println!("plugged USB while off: woke={}", s.m.powered_off.is_none());
    }
    println!("keys released, 3 s later: off={} wakes={} reboots={}", s.m.powered_off.is_some(), s.m.shutdown_wakes, s.m.reboots);
    if s.m.powered_off.is_some() {
        let mut woke_by = vec![];
        for (name, r, c) in [("A", 3usize, 1usize), ("Space", 5, 3), ("Esc", 0, 0), ("Fn", 5, 10), ("Caps", 3, 0), ("knob press", 6, 9)] {
            s.key(r, c, true); s.run_ms(100.0); s.key(r, c, false); s.run_ms(100.0);
            let woke = s.m.powered_off.is_none();
            println!("press {name}: woke={woke}");
            if woke { woke_by.push(name); break; }
        }
        if woke_by.is_empty() {
            s.set_cable(true); s.run_ms(500.0);
            println!("plug USB: woke={}", s.m.powered_off.is_none());
        }
        let p = s.m.board.uart_tx[0].len();
        s.run_ms(3000.0);
        println!("after wake: usb configured={} log: {}", s.m.usb.configured, log(&s, p));
    }
}
