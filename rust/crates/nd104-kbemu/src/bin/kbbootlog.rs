use nd104_kbemu::session::Session;
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap();
    let mut s = Session::new(&img);
    if let Ok(d) = std::fs::read(format!("{}/.config/nd104-emu/keyboard_eeprom.bin", std::env::var("HOME").unwrap())) { s.m.board.flash[0x70000..0x78000].copy_from_slice(&d); println!("loaded saved eeprom ({} nonFF bytes)", d.iter().filter(|&&b| b != 0xff).count()); }
    s.boot(6000.0).ok(); s.run_ms(2000.0);
    let log = String::from_utf8_lossy(&s.m.board.uart_tx[0]).to_string();
    for l in log.lines().filter(|l| l.contains("factory") || l.contains("reset all") || l.contains("eeconfig") || l.contains("product init")) { println!("{l}"); }
}
