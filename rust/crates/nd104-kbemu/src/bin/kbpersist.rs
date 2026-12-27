use nd104_kbemu::session::Session;
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap();
    let mut s = Session::new(&img);
    s.boot(6000.0).unwrap(); s.run_ms(1000.0);
    let n0 = s.m.board.uart_tx[0].len();
    s.key(5, 10, true); s.run_ms(30.0); s.tap(5, 12, 60.0); s.tap(5, 12, 60.0); s.tap(4, 6, 60.0); s.run_ms(30.0); s.key(5, 10, false); s.run_ms(2000.0);
    println!("before power cycle: brightness {:?} nkro {}", s.via(&[0x08, 3, 1]).map(|r| r[3]), nd104_kbemu::nd104::kb_state(&s.m.board.ram).nkro);
    let _ = n0;
    for base in [0x76000usize, 0x76100, 0x70000, 0x70100, 0x75000] { println!("flash {base:#x}: {}", nd104_kbemu::usb::hex(&s.m.board.flash[base..base + 24])); }
    let ops: Vec<String> = s.m.board.flashctl.ops.iter().filter(|(_, a)| *a >= 0x70000).map(|(k, a)| format!("{k}@{a:x}")).collect();
    println!("flash ops in data area: {} e.g. {:?}", ops.len(), &ops[..ops.len().min(30)]);
    let mut s2 = Session::from_flash(s.m.board.flash.clone());
    s2.boot(6000.0).unwrap(); s2.run_ms(1500.0);
    let log = String::from_utf8_lossy(&s2.m.board.uart_tx[0]).to_string();
    println!("after power cycle: brightness {:?} nkro {} | factory default at boot: {}", s2.via(&[0x08, 3, 1]).map(|r| r[3]), nd104_kbemu::nd104::kb_state(&s2.m.board.ram).nkro, log.contains("factory all default start"));
}
