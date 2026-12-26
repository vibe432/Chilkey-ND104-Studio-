//! kbemu: boot an ND104 keyboard firmware image and report what it does.
use nd104_kbemu::machine::Machine;
use std::collections::HashMap;

fn arg(name: &str) -> Option<String> {
    let a: Vec<String> = std::env::args().collect();
    a.iter().position(|x| x == name).and_then(|i| a.get(i + 1).cloned())
}
fn num(s: &str) -> u64 {
    let s = s.replace('_', "");
    if let Some(h) = s.strip_prefix("0x") { u64::from_str_radix(h, 16).unwrap() } else { s.parse().unwrap() }
}

fn main() {
    let fw = arg("--fw").unwrap_or_else(|| nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin").into());
    let steps = arg("--steps").map(|s| num(&s)).unwrap_or(50_000_000);
    let image = std::fs::read(&fw).expect("read firmware");
    let mut m = Machine::new(&image);
    m.board.log_enabled = std::env::args().any(|a| a == "--log" || a == "--relog");
    if let Some(b) = arg("--break") {
        m.breakpoints = b.split(',').map(|x| num(x) as u32).collect();
    }
    if let Some(w) = arg("--watch") {
        for r in w.split(',') {
            let (a, n) = r.split_once('+').unwrap_or((r, "4"));
            let a = num(a) as u32;
            m.board.watch.push((a, a + num(n) as u32));
        }
    }
    // run in slices, sampling PCs to find hot loops
    let slice = 1_000_000u64;
    let mut total = 0u64;
    let mut hot: HashMap<u32, u64> = HashMap::new();
    let t0 = std::time::Instant::now();
    // --via HEX: send a 32-byte VIA report on EP2 once configured
    let mut via: Option<Vec<u8>> = arg("--via").map(|h| {
        let mut v: Vec<u8> = h.split(|c| c == ' ' || c == ',').filter(|x| !x.is_empty()).map(|x| u8::from_str_radix(x, 16).unwrap()).collect();
        v.resize(32, 0);
        v
    });
    while total < steps && m.halted.is_none() {
        if m.usb.configured && via.is_some() && m.board.cycles > 600 * 78_000 {
            m.usb.out_queue.push_back((2, via.take().unwrap()));
        }
        let n = m.run(slice.min(steps - total));
        total += n;
        *hot.entry(m.cpu.pc).or_default() += 1;
        if n == 0 { break; }
    }
    if let Some(ms) = arg("--relog") {
        m.board.log.clear();
        let c0 = m.board.cycles;
        while m.board.cycles - c0 < num(&ms) * 78_000 { m.run(100_000); }
        println!("--- accesses during {ms} ms after boot (wfi={}) ---", m.cpu.wfi);
        for (a, e) in &m.board.log {
            println!("  {a:08x}: r{:<9} w{:<7} {:#010x} pc={:#x} sz{}", e.reads, e.writes, e.last_val, e.last_pc, e.size);
        }
    }
    if let Some(ms) = arg("--gpio-trace") {
        m.board.gpio_trace = Some(Vec::new());
        m.run(num(&ms) * 78_000);
        let t = m.board.gpio_trace.take().unwrap();
        let names = |o: u32| -> String {
            let (p, b) = if o >= 0x10c0 { ("PB", 0x10c0) } else if o >= 0x10a0 { ("PA", 0x10a0) } else { ("INT", 0x1090) };
            let r = ["DIR", "PIN", "OUT", "CLR", "PU", "PD", "SET", "?"][(((o - b) / 4) as usize).min(7)];
            format!("{p}_{r}+{}", (o - b) % 4)
        };
        for (c, o, v, w) in t.iter().take(400) {
            println!("gpio {c:>12} {} {} {v:#010x}", if *w { "W" } else { "R" }, names(*o));
        }
        println!("gpio trace: {} events", t.len());
    }
    let dt = t0.elapsed().as_secs_f64();
    println!("ran {} instr ({:.1} MIPS), cycles {}, emulated time {:.3} s, pc={:#x}, instret={}",
        total, m.cpu.instret as f64 / dt / 1e6, m.board.cycles, m.board.cycles as f64 / m.board.hclk as f64, m.cpu.pc, m.cpu.instret);
    if let Some(h) = &m.halted { println!("HALTED: {h}"); }
    println!("mstatus={:#x} mtvec={:#x} wfi={} depth={}", m.cpu.mstatus, m.cpu.mtvec, m.cpu.wfi, m.cpu.trap_depth());
    print!("regs:");
    for (i, r) in m.cpu.x.iter().enumerate() { if i % 8 == 0 { print!("\n "); } print!(" x{i:<2}={r:08x}"); }
    println!();
    println!("recent pcs: {}", m.recent_pcs().iter().rev().take(24).map(|p| format!("{p:x}")).collect::<Vec<_>>().join(" "));
    println!("recent calls: {}", m.recent_calls(40).iter().map(|(f, t)| format!("{f:x}>{t:x}")).collect::<Vec<_>>().join(" "));
    let mut h: Vec<_> = hot.into_iter().collect();
    h.sort_by(|a, b| b.1.cmp(&a.1));
    println!("sampled pcs: {}", h.iter().take(12).map(|(p, c)| format!("{p:x}x{c}")).collect::<Vec<_>>().join(" "));
    println!("pfic enabled: {:08x?}", &m.board.pfic.enabled[..2]);
    if !m.board.faults.is_empty() {
        println!("bus faults (first 10): {:x?}", &m.board.faults[..m.board.faults.len().min(10)]);
    }
    for (i, u) in m.board.uart_tx.iter().enumerate() {
        if !u.is_empty() { println!("--- UART{i} ({} bytes) ---\n{}", u.len(), String::from_utf8_lossy(&u[u.len().saturating_sub(6000)..])); }
    }
    println!("usb: attached={} configured={} enum_failed={:?}", m.usb.attached, m.usb.configured, m.usb.enum_failed);
    for l in m.usb.log.iter().take(40) { println!("  usb {l}"); }
    for (i, s) in &m.usb.desc.strings { println!("  string {i}: {s}"); }
    for e in &m.usb.desc.in_eps { println!("  IN ep{} iface{} mps{} interval{}", e.num, e.iface, e.max_packet, e.interval); }
    for e in &m.usb.desc.out_eps { println!("  OUT ep{} iface{} mps{}", e.num, e.iface, e.max_packet); }
    for (i, r) in &m.usb.desc.report { println!("  report desc iface{i} ({} bytes): {}", r.len(), nd104_kbemu::usb::hex(r)); }
    println!("  {} IN reports; first: {:?}", m.usb.reports.len(), m.usb.reports.iter().take(5).map(|(e, d, _)| format!("ep{e}: {}", nd104_kbemu::usb::hex(d))).collect::<Vec<_>>());
    { let mut r: Vec<_> = m.board.flashctl.reads.iter().map(|x| x.1 & !0xff).collect(); r.sort(); r.dedup(); println!("flash read pages: {:x?}", r); }
    println!("flash cmds: {:x?}", m.board.flashctl.cmd_log);
    if std::env::args().any(|a| a == "--log") {
        println!("peripheral accesses (addr: reads writes last_val last_pc):");
        for (a, e) in &m.board.log {
            println!("  {a:08x}: r{:<9} w{:<7} {:#010x} pc={:#x} sz{}", e.reads, e.writes, e.last_val, e.last_pc, e.size);
        }
    }
}
