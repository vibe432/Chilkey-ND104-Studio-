//! kbscript: drive the emulated ND104 with simple commands.
//!   kbscript [--fw file.bin] "tap A" "tap LShift+A" "knob 3" "knob -2" "press-knob" "wait 100" "via 01" "reports" "log"
//! Keys: a legend (A, Esc, KP5, Calc, Fn ...) or rRcC. Combos with '+'.
use nd104_kbemu::nd104::{find_key, legend};
use nd104_kbemu::report::decode;
use nd104_kbemu::session::Session;

fn pos(k: &str) -> (usize, usize) {
    if let Some(rc) = k.strip_prefix('r') {
        if let Some((r, c)) = rc.split_once('c') {
            if let (Ok(r), Ok(c)) = (r.parse(), c.parse()) { return (r, c); }
        }
    }
    find_key(k).unwrap_or_else(|| panic!("unknown key {k}"))
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut fw = nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin").to_string();
    if args.first().map(|a| a == "--fw").unwrap_or(false) {
        fw = args[1].clone();
        args.drain(..2);
    }
    let mut s = Session::new(&std::fs::read(&fw).expect("firmware"));
    s.m.board.log_enabled = true;
    s.boot(5000.0).expect("boot");
    println!("[{:7.1} ms] booted, USB configured", s.ms());
    let mut log_pos = s.m.board.uart_tx[0].len();
    let mut scr_pos = 0;
    let flush = |s: &mut Session| {
        let mut r: Vec<(u8, Vec<u8>, u64)> = s.m.usb.reports.drain(..).collect();
        r.sort_by_key(|x| x.2);
        for (ep, d, cyc) in r {
            if ep == 2 { continue; }
            println!("[{:7.1} ms]   {}", cyc as f64 / 78_000.0, decode(ep, &d));
        }
    };
    for cmd in &args {
        let w: Vec<&str> = cmd.split_whitespace().collect();
        println!("[{:7.1} ms] > {cmd}", s.ms());
        match w[0] {
            "tap" | "down" | "up" => {
                let keys: Vec<(usize, usize)> = w[1].split('+').map(pos).collect();
                let hold: f64 = w.get(2).map(|x| x.parse().unwrap()).unwrap_or(30.0);
                if w[0] != "up" { for &(r, c) in &keys { s.key(r, c, true); s.run_ms(5.0); } }
                if w[0] == "tap" { s.run_ms(hold); }
                if w[0] != "down" { for &(r, c) in keys.iter().rev() { s.key(r, c, false); s.run_ms(5.0); } }
                s.run_ms(hold);
            }
            "knob" => s.knob(w[1].parse().unwrap(), 3.0),
            "press-knob" => { s.knob_press(true); s.run_ms(40.0); s.knob_press(false); s.run_ms(40.0); }
            "wait" => s.run_ms(w[1].parse().unwrap()),
            "via" => {
                let b: Vec<u8> = w[1..].iter().map(|x| u8::from_str_radix(x, 16).unwrap()).collect();
                let r = s.via(&b);
                println!("[{:7.1} ms]   via reply: {}", s.ms(), r.map(|d| nd104_kbemu::usb::hex(&d)).unwrap_or("none".into()));
            }
            "log" => {
                let u = &s.m.board.uart_tx[0];
                print!("{}", String::from_utf8_lossy(&u[log_pos..]));
                log_pos = u.len();
            }
            "screen" => {
                let u = &s.m.board.uart_tx[1];
                println!("[{:7.1} ms]   screen link: {}", s.ms(), nd104_kbemu::usb::hex(&u[scr_pos..]));
                scr_pos = u.len();
            }
            "keys" => {
                for r in 0..8 { println!("  r{r}: {}", (0..16).map(|c| format!("{:>7}", legend(r, c))).collect::<Vec<_>>().join("")); }
            }
            "leds" => match s.m.board.led_frame() {
                None => println!("  LED output not running"),
                Some(f) => {
                    println!("  {} LEDs", f.len());
                    for (i, c) in f.iter().enumerate().take(w.get(1).map(|x| x.parse().unwrap()).unwrap_or(130)) {
                        print!("{:3}:{:02x}{:02x}{:02x} ", i, c[0], c[1], c[2]);
                        if i % 10 == 9 { println!(); }
                    }
                    println!();
                }
            },
            "status" => println!("  reboots={} flash[5f00]={} pc={:#x} wfi={} mie={} halted={:?} recent calls: {}", s.m.reboots, nd104_kbemu::usb::hex(&s.m.board.flash[0x5f00..0x5f10]), s.m.cpu.pc, s.m.cpu.wfi, s.m.cpu.mie(), s.m.halted,
                s.m.recent_calls(8).iter().map(|(f, t)| format!("{f:x}>{t:x}")).collect::<Vec<_>>().join(" ")),
            "break" => { s.m.breakpoints = w[1..].iter().map(|x| u32::from_str_radix(x.trim_start_matches("0x"), 16).unwrap()).collect(); }
            "flashops" => {
                println!("  code-flash ops: {:x?}", s.m.board.flashctl.ops.iter().filter(|o| o.1 < 0x70000).collect::<Vec<_>>());
                for a in [0x40001800u32, 0x40001804, 0x40001805, 0x40001806, 0x40001807] {
                    if let Some(e) = s.m.board.log.get(&a) { println!("  {a:#x}: r{} w{} last={:#x} sz{} pc={:#x}", e.reads, e.writes, e.last_val, e.size, e.last_pc); }
                }
            }
            "reports" => {}
            other => println!("unknown command {other}"),
        }
        flush(&mut s);
        if let Some(h) = &s.m.halted { println!("HALTED: {h}"); break; }
    }
}
