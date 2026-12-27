//! scremu: boot the ND104 screen firmware and report what it does.
use nd104_kbemu::screen::Screen;
fn arg(n: &str) -> Option<String> { let a: Vec<String> = std::env::args().collect(); a.iter().position(|x| x == n).and_then(|i| a.get(i + 1).cloned()) }
fn num(s: &str) -> u64 { if let Some(h) = s.strip_prefix("0x") { u64::from_str_radix(h, 16).unwrap() } else { s.parse().unwrap() } }
fn main() {
    let home = std::env::var("HOME").unwrap();
    let mcu = arg("--mcu").unwrap_or(format!("{home}/nd104/firmware/official/ND104_SCREEN_MCU_CF_320_172_V1.0.0_20260305.bin"));
    let ui = arg("--ui").unwrap_or(format!("{home}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin"));
    let steps = arg("--steps").map(|s| num(&s)).unwrap_or(20_000_000);
    let mut s = Screen::new(&std::fs::read(&mcu).unwrap(), &std::fs::read(&ui).unwrap());
    s.board.log_enabled = std::env::args().any(|a| a == "--log");
    if std::env::args().any(|a| a == "--prof") { s.prof = Some(Default::default()); }
    if std::env::args().any(|a| a == "--slowprof") { s.slowprof = Some(Default::default()); }
    s.track_calls = std::env::var("SCR_SLOW").is_ok();
    let settings_f = arg("--settings");
    if let Some(secs) = arg("--bench") {
        // pace like the GUI for N wall seconds and report the effective clock
        if let Some(f) = &settings_f { if let Ok(d) = std::fs::read(f) { s.load_settings(&d); } }
        let secs: f64 = secs.parse().unwrap();
        let t0 = std::time::Instant::now();
        let mut adapt = std::time::Instant::now();
        let mut samples = vec![];
        while t0.elapsed().as_secs_f64() < secs {
            let emu_ms = s.board.cycles as f64 / 120_000.0;
            let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;
            if emu_ms > wall_ms + 5.0 {
                std::thread::sleep(std::time::Duration::from_millis(((emu_ms - wall_ms) as u64).min(20)));
                if s.cycle_scale > 16 && adapt.elapsed().as_millis() > 100 { adapt = std::time::Instant::now(); s.adapt_clock(false); }
            } else {
                s.run(240_000);
                if emu_ms < wall_ms - 20.0 && adapt.elapsed().as_millis() > 100 { adapt = std::time::Instant::now(); s.adapt_clock(true); }
            }
            if t0.elapsed().as_secs_f64() > secs / 2.0 { samples.push(s.effective_mhz()); }
        }
        let avg = samples.iter().sum::<f64>() / samples.len().max(1) as f64;
        println!("bench {secs:.0}s: emulated {:.1}s, frames {}, effective CPU {:.1} MHz, halted {:?}", s.board.cycles as f64 / 120e6, s.board.panel.frames, avg, s.halted);
        return;
    }
    let settings = settings_f;
    if let Some(f) = &settings { if let Ok(d) = std::fs::read(f) { s.load_settings(&d); println!("loaded settings from {f}"); } }
    if let Some(b) = arg("--break") { s.breakpoints = b.split(',').map(|x| num(x) as u32).collect(); }
    // --feed u:hexbytes@ms  inject bytes into UART u after ms of emulated time (repeatable)
    let feeds: Vec<(usize, Vec<u8>, u64)> = std::env::args().collect::<Vec<_>>().windows(2).filter(|w| w[0] == "--feed").map(|w| {
        let (u, rest) = w[1].split_once(':').unwrap();
        let (h, ms) = rest.split_once('@').unwrap_or((rest, "3000"));
        (u.parse().unwrap(), h.split_whitespace().map(|x| u8::from_str_radix(x, 16).unwrap()).collect(), ms.parse().unwrap())
    }).collect();
    let mut fed = vec![false; feeds.len()];
    let t0 = std::time::Instant::now();
    let mut hot = std::collections::HashMap::new();
    let mut total = 0;
    while total < steps && s.halted.is_none() {
        for (i, (u, b, ms)) in feeds.iter().enumerate() { if !fed[i] && s.board.cycles >= ms * 120_000 { s.board.uart_rx[*u].extend(b.iter()); fed[i] = true; } }
        let n = s.run(1_000_000.min(steps - total)); total += n; *hot.entry(s.cpu.r[15]).or_insert(0) += 1; }
    if let Some(f) = &settings { std::fs::write(f, s.settings()).unwrap(); }
    println!("ran {total} instr in {:.1}s, pc={:#x} ipsr={} sleeping={} cycles={}", t0.elapsed().as_secs_f64(), s.cpu.r[15], s.cpu.ipsr, s.cpu.sleeping, s.board.cycles);
    if let Some(h) = &s.halted { println!("HALTED: {h}"); }
    println!("regs: {:x?}", s.cpu.r);
    println!("recent pcs: {}", s.recent_pcs().iter().rev().take(20).map(|p| format!("{p:x}")).collect::<Vec<_>>().join(" "));
    println!("recent calls: {}", s.recent_calls(24).iter().map(|(f, t)| format!("{f:x}>{t:x}")).collect::<Vec<_>>().join(" "));
    let mut h: Vec<_> = hot.into_iter().collect(); h.sort_by(|a, b| b.1.cmp(&a.1));
    println!("sampled pcs: {:x?}", &h[..h.len().min(10)]);
    println!("systick ctrl={:#x} load={} vtor={:#x} nvic_en={:x?}", s.board.st_ctrl, s.board.st_load, s.board.vtor, &s.board.nvic_en[..4]);
    println!("exceptions taken: {:?} active-ish ipsr={} primask={} basepri={:#x}", s.exc_count, s.cpu.ipsr, s.cpu.primask, s.cpu.basepri);
    println!("shpr={:x?} prio irq0..={:x?}", s.board.shpr, &s.board.nvic_prio[..40]);
    if let Some(p) = arg("--peek") { for x in p.split(',') { let (a, n) = x.split_once('+').unwrap_or((x, "16")); let a = num(a) as u32; println!("{a:#x}: {}", nd104_kbemu::usb::hex(&s.peek(a, n.parse().unwrap()))); } }
    println!("auto status regs: {:x?}", s.board.auto_status.iter().map(|(a, (n, _))| (*a, *n)).collect::<Vec<_>>());
    println!("rom calls: {} first {:x?}", s.rom_calls.len(), &s.rom_calls[..s.rom_calls.len().min(6)]);
    if !s.board.faults.is_empty() { println!("faults: {:x?}", &s.board.faults[..s.board.faults.len().min(8)]); }
    println!("--- screen firmware log ({} lines) ---", s.log_lines.len()); for l in s.log_lines.iter().take(80) { println!("  {l}"); }
    println!("uart tx: 0={} 1={}", nd104_kbemu::usb::hex(&s.board.uart_tx[0][..s.board.uart_tx[0].len().min(60)]), nd104_kbemu::usb::hex(&s.board.uart_tx[1][..s.board.uart_tx[1].len().min(60)]));
    if let Some(h) = &s.prof {
        let mut v: Vec<_> = h.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        let tot: u64 = h.values().sum();
        for (pc, c) in v.iter().take(6000) { println!("prof {:#07x} {:5.2}%", pc, **c as f64 * 100.0 / tot as f64); }
    }
    if let Some(h) = &s.slowprof {
        let tot: u64 = h.values().sum();
        println!("slow path: {} of {} instructions ({:.1}%)", tot, s.cpu.instret, tot as f64 * 100.0 / s.cpu.instret as f64);
        let mut v: Vec<_> = h.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        for (k, c) in v.iter().take(3000) { println!("slow {:08x} {}", k, c); }
    }
    println!("native shortcuts: memmove at {:#x}, heap check at {:#x}, object tree at {:#x}, {} calls run natively, last heap check result {}", s.hle_memmove, s.hle_heapcheck, s.hle_objtree, s.hle_hits, s.heapcheck_result());
    println!("idle skips {} by loop: {:x?}", s.idle_skips, s.skip_pcs);
    println!("xip reads {} jpegs {} errors {:?}", s.board.xip_reads, s.board.jpegs, &s.board.jpeg_errors[..s.board.jpeg_errors.len().min(3)]);
    println!("panel: pixels {} frames {} on={} madctl={:#x} seen={:?} blits={} dma={}", s.board.panel.pixels_written, s.board.panel.frames, s.board.panel.display_on, s.board.panel.madctl, s.board.panel.seen, s.board.blits, s.board.dma_xfers);
    println!("panel cmds (count, data bytes): {:x?}", s.board.panel.cmd_stats);
    println!("lcd ctrl 0x40044800 = {:#x}", s.board.regs.get(&0x4004_4800).copied().unwrap_or(0));
    if let Some(p) = arg("--png") { let rgb = s.board.panel.visible_rgb(320, 172); std::fs::write(&p, nd104_kbemu::panel::png(320, 172, &rgb)).unwrap(); let full: Vec<u8> = (0..320*320).flat_map(|i| { let c = s.board.panel.ram[i]; [(((c>>11)&31)<<3) as u8, (((c>>5)&63)<<2) as u8, ((c&31)<<3) as u8] }).collect(); std::fs::write(p.replace(".png", "_full.png"), nd104_kbemu::panel::png(320, 320, &full)).unwrap(); }
    if let Some(spec) = arg("--dumpfb") {
        // addr:w:h:out.png
        for one in spec.split(',') {
            let f: Vec<&str> = one.split(':').collect();
            let (a, w, h) = (num(f[0]) as u32, f[1].parse::<usize>().unwrap(), f[2].parse::<usize>().unwrap());
            let px = s.peek(a, (w * h * 2) as u32);
            let mut nz = 0;
            let rgb: Vec<u8> = px.chunks(2).flat_map(|c| { let v = u16::from_le_bytes([c[0], c[1]]); if v != 0 { nz += 1; } [(((v>>11)&31)<<3) as u8, (((v>>5)&63)<<2) as u8, ((v&31)<<3) as u8] }).collect();
            std::fs::write(f[3], nd104_kbemu::panel::png(w, h, &rgb)).unwrap();
            println!("dumped {a:#x} {w}x{h} -> {} (nonzero px {nz})", f[3]);
        }
    }
    if std::env::args().any(|a| a == "--log") {
        for (a, e) in &s.board.log { println!("  {a:08x}: r{:<8} w{:<6} {:#010x} pc={:#x}", e.reads, e.writes, e.last_val, e.last_pc); }
    }
}
