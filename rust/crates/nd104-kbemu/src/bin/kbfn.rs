//! Press every Fn (and Fn + Right Shift) combination of the keymap on a fresh boot and print
//! everything it does: USB reports, mode/flag changes, EEPROM writes, screen-link frames,
//! LED changes, firmware log lines.
//!   kbfn [firmware.bin] [--only r,c]
use nd104_kbemu::keycodes::{hid_name, name};
use nd104_kbemu::nd104::{kb_state, legend, LAYER1, LAYER2};
use nd104_kbemu::screenlink::{describe, ScreenLink};
use nd104_kbemu::session::Session;

fn leds(s: &Session) -> Vec<[u8; 3]> {
    s.m.board.led_frame().unwrap_or_default()
}

fn led_diff(a: &[[u8; 3]], b: &[[u8; 3]]) -> String {
    if a.len() != b.len() || a.is_empty() {
        return format!("frames {} -> {}", a.len(), b.len());
    }
    let sum = |v: &[[u8; 3]], r: std::ops::Range<usize>| v[r].iter().map(|c| c[0] as u32 + c[1] as u32 + c[2] as u32).sum::<u32>();
    let changed: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
    if changed.is_empty() {
        return "no LED change".into();
    }
    let n = a.len();
    format!("{} LEDs changed; keys {}->{} bar {}->{} sides {}->{}", changed.len(),
        sum(a, 0..115.min(n)), sum(b, 0..115.min(n)), sum(a, 115.min(n)..120.min(n)), sum(b, 115.min(n)..120.min(n)), sum(a, 120.min(n)..n), sum(b, 120.min(n)..n))
}

fn lighting(s: &mut Session) -> String {
    let mut out = vec![];
    for (ch, tag) in [(3u8, "keys"), (2u8, "bars")] {
        let mut v = vec![];
        for id in 1..=4u8 {
            let r = s.via(&[0x08, ch, id]).unwrap_or_default();
            if id == 4 { v.push(format!("hue {} sat {}", r.get(3).unwrap_or(&0), r.get(4).unwrap_or(&0))); } else { v.push(format!("{} {}", ["bri", "effect", "speed"][id as usize - 1], r.get(3).unwrap_or(&0))); }
        }
        out.push(format!("{tag}[{}]", v.join(", ")));
    }
    out.join(" ")
}

fn run(img: &[u8], r: usize, c: usize, rshift: bool, hold: f64, ctl: Option<&(Vec<[u8; 3]>, Vec<[u8; 3]>)>) -> (Vec<String>, (Vec<[u8; 3]>, Vec<[u8; 3]>)) {
    let mut s = Session::new(img);
    s.boot(6000.0).unwrap();
    s.run_ms(1500.0);
    for ep in 1..4 { s.take_reports(ep); }
    let light0 = lighting(&mut s);
    for ep in 1..4 { s.take_reports(ep); }
    let st0 = kb_state(&s.m.board.ram);
    let led0 = leds(&s);
    let ops0 = s.m.board.flashctl.ops.len();
    let (u0, u1) = (s.m.board.uart_tx[0].len(), s.m.board.uart_tx[1].len());
    s.key(5, 10, true);
    s.run_ms(30.0);
    if rshift { s.key(4, 11, true); s.run_ms(30.0); }
    if r < 8 { s.key(r, c, true); }
    s.run_ms(hold);
    let led_held = leds(&s);
    if r < 8 { s.key(r, c, false); }
    s.run_ms(30.0);
    if rshift { s.key(4, 11, false); s.run_ms(30.0); }
    s.key(5, 10, false);
    s.run_ms(800.0);
    let mut out = vec![];
    for ep in 1..4 {
        for rep in s.take_reports(ep) {
            let keys: Vec<String> = if ep == 1 && rep.len() >= 8 { rep[2..].iter().filter(|&&k| k != 0).map(|&k| hid_name(k).unwrap_or("?").to_string()).collect() } else { vec![] };
            if rep.iter().skip(1).any(|&b| b != 0) || ep == 1 && rep[0] != 0 {
                out.push(format!("usb ep{ep}: {} {}", nd104_kbemu::usb::hex(&rep), keys.join(" ")));
            }
        }
    }
    let st1 = kb_state(&s.m.board.ram);
    let light1 = lighting(&mut s);
    if light0 != light1 { out.push(format!("lighting: {light0}\n            -> {light1}")); }
    if format!("{st0:?}") != format!("{st1:?}") { out.push(format!("state: {st0:?} -> {st1:?}")); }
    let ee: Vec<_> = s.m.board.flashctl.ops[ops0..].iter().filter(|(_, a)| *a >= 0x70000).collect();
    if !ee.is_empty() { out.push(format!("eeprom: {} writes", ee.len())); }
    let mut link = ScreenLink::default();
    link.feed(&s.m.board.uart_tx[1][u1..]);
    for (cmd, p) in &link.frames {
        if *cmd != 0x35 { out.push(format!("screen: {}", describe(*cmd, p))); }
    }
    let led_after = leds(&s);
    let _ = led0;
    if let Some((ch, ca)) = ctl {
        let ld = led_diff(ch, &led_held);
        if ld != "no LED change" { out.push(format!("leds while held (vs Fn alone): {ld}")); }
        let la = led_diff(ca, &led_after);
        if la != "no LED change" { out.push(format!("leds after (vs Fn alone): {la}")); }
    }
    let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][u0..]).replace('\n', " | ");
    if !log.trim().is_empty() { out.push(format!("log: {}", log.chars().take(220).collect::<String>())); }
    if let Some(h) = &s.m.halted { out.push(format!("HALTED: {h}")); }
    (out, (led_held, led_after))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let img = std::fs::read(args.get(1).filter(|a| !a.starts_with("--")).cloned().unwrap_or(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin").into())).unwrap();
    let only = args.windows(2).find(|w| w[0] == "--only").map(|w| { let (a, b) = w[1].split_once(',').unwrap(); (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap()) });
    let mut ctl = std::collections::HashMap::new();
    for (rs, hold) in [(false, 100.0), (false, 4000.0), (true, 100.0), (true, 4000.0)] {
        let (out, l) = run(&img, 99, 99, rs, hold, None);
        println!("== control: Fn{} alone, hold {:.1}s", if rs { " + RShift" } else { "" }, hold / 1000.0);
        for x in out { println!("   {x}"); }
        ctl.insert((rs, hold as u32), l);
    }
    for layer in [1, 2] {
        for r in 0..8 {
            for c in 0..16 {
                let kc = if layer == 1 { LAYER1[r][c] } else { LAYER2[r][c] };
                if kc <= 1 || (0x5200..0x5300).contains(&kc) || only.is_some_and(|o| o != (r, c)) {
                    continue;
                }
                for hold in [100.0, 4000.0] {
                    let combo = format!("Fn{} + {} ({}) hold {:.1}s", if layer == 2 { " + RShift" } else { "" }, legend(r, c), name(kc), hold / 1000.0);
                    let (out, _) = run(&img, r, c, layer == 2, hold, ctl.get(&(layer == 2, hold as u32)));
                    println!("== r{r}c{c} {combo}");
                    if out.is_empty() { println!("   (nothing observable)"); }
                    for l in out { println!("   {l}"); }
                }
            }
        }
    }
}
