// Bluetooth / 2.4G emulation, every case, on the official firmware.
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;
fn step(s: &mut Session, a: &mut Air, ms: f64) { let t = s.ms(); while s.ms() - t < ms { s.run_ms(2.0); a.tick(s); } }
fn show(s: &mut Session, a: &mut Air, what: &str) {
    for e in a.events.drain(..) { println!("      event: {e}"); }
    println!("{what:<44} -> {}", a.status(s));
}
fn fnkey(s: &mut Session, a: &mut Air, k: (usize, usize), hold: f64) { s.key(5, 10, true); step(s, a, 30.0); s.key(k.0, k.1, true); step(s, a, hold); s.key(k.0, k.1, false); step(s, a, 30.0); s.key(5, 10, false); }
fn typed(a: &mut Air) -> String { let r: Vec<String> = a.reports.drain(..).map(|(l, m)| format!("{l} {:02x?}", &m[..m.len().min(9)])).collect(); if r.is_empty() { "nothing".into() } else { r.join(" | ") } }
fn via(s: &mut Session, a: &mut Air) -> String { a.to_keyboard.push_back(vec![0x01]); step(s, a, 300.0); a.vendor_in.drain(..).map(|r| format!("{:02x?}", &r[..3])).collect::<Vec<_>>().join(" ") }
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap();
    let mut s = Session::new(&img);
    let mut a = Air::default();
    s.boot(6000.0).unwrap(); step(&mut s, &mut a, 500.0);
    show(&mut s, &mut a, "1. boot (USB mode)");
    fnkey(&mut s, &mut a, (4, 1), 80.0); step(&mut s, &mut a, 2500.0);
    show(&mut s, &mut a, "2. Fn+Z (Bluetooth 1), unpaired");
    a.pair_request = true; step(&mut s, &mut a, 1500.0);
    show(&mut s, &mut a, "3. PC: Pair");
    s.key(3, 1, true); step(&mut s, &mut a, 40.0); s.key(3, 1, false); step(&mut s, &mut a, 60.0);
    println!("   typing A over Bluetooth: {}", typed(&mut a));
    println!("   VIA protocol version over Bluetooth: {}", via(&mut s, &mut a));
    let lp = s.m.board.uart_tx[0].len();
    a.host_bt = false; step(&mut s, &mut a, 1500.0);
    show(&mut s, &mut a, "4. PC Bluetooth off");
    s.key(3, 1, true); step(&mut s, &mut a, 40.0); s.key(3, 1, false); step(&mut s, &mut a, 60.0);
    println!("   typing A now reaches the PC: {}", typed(&mut a));
    a.host_bt = true; step(&mut s, &mut a, std::env::var("AIRWAIT").ok().and_then(|v| v.parse().ok()).unwrap_or(2500.0));
    show(&mut s, &mut a, "5. PC Bluetooth on again");
    if std::env::var("AIRLOG").is_ok() { for l in String::from_utf8_lossy(&s.m.board.uart_tx[0][lp..]).lines().filter(|l| !l.trim().is_empty()) { println!("      kb log: {l}"); } }
    a.in_range = false; step(&mut s, &mut a, 1500.0);
    show(&mut s, &mut a, "6. walked out of range");
    a.in_range = true; step(&mut s, &mut a, 2500.0);
    show(&mut s, &mut a, "7. back in range");
    fnkey(&mut s, &mut a, (4, 2), 80.0); step(&mut s, &mut a, 2500.0);
    show(&mut s, &mut a, "8. Fn+X (Bluetooth 2, never paired)");
    fnkey(&mut s, &mut a, (4, 1), 80.0); step(&mut s, &mut a, 2500.0);
    show(&mut s, &mut a, "9. Fn+Z back to Bluetooth 1");
    fnkey(&mut s, &mut a, (4, 4), 80.0); step(&mut s, &mut a, 2000.0);
    show(&mut s, &mut a, "10. Fn+V (2.4G), no receiver");
    a.dongle = true; step(&mut s, &mut a, 1500.0);
    show(&mut s, &mut a, "11. receiver plugged in, not paired");
    fnkey(&mut s, &mut a, (4, 4), 3300.0); step(&mut s, &mut a, 500.0);
    a.pair_request = true; step(&mut s, &mut a, 1500.0);
    show(&mut s, &mut a, "12. Fn+V held 3 s, PC: Pair");
    s.key(3, 1, true); step(&mut s, &mut a, 40.0); s.key(3, 1, false); step(&mut s, &mut a, 60.0);
    println!("   typing A over 2.4G: {}", typed(&mut a));
    println!("   VIA protocol version over 2.4G: {}", via(&mut s, &mut a));
    a.dongle = false; step(&mut s, &mut a, 1500.0);
    show(&mut s, &mut a, "13. receiver unplugged");
    a.dongle = true; step(&mut s, &mut a, 1500.0);
    show(&mut s, &mut a, "14. receiver back in");
    s.m.reboot(); step(&mut s, &mut a, 6000.0);
    show(&mut s, &mut a, "15. keyboard restarted");
    let log = String::from_utf8_lossy(&s.m.board.uart_tx[0]).to_string();
    println!("   keyboard log mentions: rf connected x{}, rf disconnected x{}, Connected.. x{}, Disconnected.. x{}",
        log.matches("rf connected").count(), log.matches("rf disconnected").count(), log.matches("Connected..int").count(), log.matches("Disconnected..").count());
}
