//! Functions that run only for a VIA command / a screen frame (diff against idle), for the screen->VIA bridge.
use nd104_kbemu::session::Session;
use std::collections::BTreeSet;
fn frame(cmd: u8, p: &[u8]) -> Vec<u8> { let mut f = vec![0xA5, cmd, 0, p.len() as u8]; f.extend_from_slice(p); let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f }
fn calls(s: &mut Session, ms: f64) -> BTreeSet<(u32, u32)> {
    let mut seen = BTreeSet::new();
    let t = s.ms();
    while s.ms() - t < ms { s.run_ms(0.02); for x in s.m.recent_calls(256) { seen.insert(x); } }
    seen
}
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    let mut idle = BTreeSet::new();
    for _ in 0..4 { idle.extend(calls(&mut s, 60.0)); }
    let mut show = |s: &mut Session, name: &str, f: &dyn Fn(&mut Session)| {
        f(s); let c = calls(s, 60.0);
        let new: Vec<String> = c.difference(&idle).map(|(a, b)| format!("{a:x}>{b:x}")).collect();
        println!("{name}:\n   {}", new.join(" "));
    };
    show(&mut s, "VIA 01 (protocol)", &|s| { let mut p = vec![1u8]; p.resize(32, 0); s.m.usb.out_queue.push_back((2, p)); });
    show(&mut s, "VIA 08 03 01 (get brightness)", &|s| { let mut p = vec![8u8, 3, 1]; p.resize(32, 0); s.m.usb.out_queue.push_back((2, p)); });
    show(&mut s, "screen frame 39 (button)", &|s| { s.m.board.uart_rx[1].extend(frame(0x39, &[0, 0x02])); });
}
