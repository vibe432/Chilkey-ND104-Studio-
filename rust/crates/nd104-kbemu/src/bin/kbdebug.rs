use nd104_kbemu::session::{parse_pin, Session};
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    let mut s = Session::new(&img);
    s.boot(5000.0).unwrap();
    let mx = |s: &Session| nd104_kbemu::usb::hex(&s.m.board.ram[0x5cb8..0x5cc8]);
    let (p, q) = (parse_pin("PA12").unwrap(), parse_pin("PA0").unwrap());
    println!("idle      {}", mx(&s));
    s.press(p, q);
    for t in [5.0, 20.0, 40.0] { s.run_ms(t); println!("pressed+{t:<4} {}  scans? PA_PIN reads={}", mx(&s), s.m.board.log.get(&0x400010a4).map(|e| e.reads).unwrap_or(0)); }
    let mut hot = std::collections::BTreeMap::new();
    for _ in 0..200 { s.m.run(997); *hot.entry(s.m.cpu.pc).or_insert(0) += 1; }
    println!("a0={:#x} a3={:#x} s0={:#x} s2={:#x} s4={:#x}", s.m.cpu.x[10], s.m.cpu.x[13], s.m.cpu.x[8], s.m.cpu.x[18], s.m.cpu.x[20]);
    println!("pc={:#x} wfi={} depth={} mie={} halted={:?}", s.m.cpu.pc, s.m.cpu.wfi, s.m.cpu.trap_depth(), s.m.cpu.mie(), s.m.halted);
    println!("hot: {:x?}", hot.iter().filter(|(_, &c)| c > 3).collect::<Vec<_>>());
    println!("calls: {}", s.m.recent_calls(30).iter().map(|(f, t)| format!("{f:x}>{t:x}")).collect::<Vec<_>>().join(" "));
    println!("uart0 tail: {}", String::from_utf8_lossy(&s.m.board.uart_tx[0][s.m.board.uart_tx[0].len().saturating_sub(400)..]));
    s.release(p, q);
    for t in [5.0, 20.0, 100.0, 1000.0] { s.run_ms(t); println!("released+{t:<5} {}  PA_PIN reads={}", mx(&s), s.m.board.log.get(&0x400010a4).map(|e| e.reads).unwrap_or(0)); }
}
