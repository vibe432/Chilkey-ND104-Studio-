//! How deep does the keyboard's stack (top 0x2000BC00) ever reach, and is anything ever written just above the end of
//! its variables (bss ends 0x2000B1B8)? Fills 0x2000B1B8..sp-64 with a marker after boot, runs a heavy workload,
//! then reports the lowest overwritten address. Used to pick RAM for the screen-keys patch.
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;

const BSS_END: u32 = 0x2000_B1B8;
const MARK: u8 = 0xC5;

fn frame(cmd: u8, p: &[u8]) -> Vec<u8> { let mut f = vec![0xA5, cmd, 0, p.len() as u8]; f.extend_from_slice(p); let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f }

fn main() {
    let fw = std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock());
    let mut s = Session::used(&std::fs::read(&fw).unwrap(), 80);
    let mut a = Air::default();
    s.boot(6000.0).unwrap(); s.run_ms(500.0);
    let sp = s.m.cpu.x[2];
    let lo = (BSS_END - 0x2000_0000) as usize;
    let hi = (sp - 64 - 0x2000_0000) as usize;
    for b in &mut s.m.board.ram[lo..hi] { *b = MARK; }
    println!("marked {:#x}..{:#x} ({} bytes), sp at boot {:#x}", BSS_END, sp - 64, hi - lo, sp);
    let st = |s: &mut Session, a: &mut Air, ms: f64| { let t = s.ms(); while s.ms() - t < ms { s.run_ms(2.0); a.tick(s); } };
    // typing every key, knob, Fn combos
    for r in 0..8 { for c in 0..16 { s.key(r, c, true); st(&mut s, &mut a, 15.0); s.key(r, c, false); st(&mut s, &mut a, 15.0); } }
    s.knob(5, 3.0); s.knob(-5, 3.0);
    for k in [(6usize, 4usize), (6, 6), (3, 12), (2, 12), (0, 1), (0, 2)] { s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(k.0, k.1, true); st(&mut s, &mut a, 60.0); s.key(k.0, k.1, false); s.key(5, 10, false); st(&mut s, &mut a, 200.0); }
    // every VIA command type
    for p in [vec![1u8], vec![2, 1], vec![4, 0, 3, 1], vec![5, 0, 3, 1, 0, 4], vec![8, 3, 1], vec![7, 3, 2, 5], vec![9, 3], vec![0x0C], vec![0x0D], vec![0x0E, 0, 0, 28], vec![0x0F, 0, 0, 4, 0x68, 0x69, 0, 0], vec![0x11], vec![0x12, 0, 0, 28], vec![0x14, 0, 0, 1], vec![0x15, 0, 0, 1, 0, 0xA9], vec![8, 0, 4, 11], vec![0xFE, 0]] { s.via(&p); }
    // lighting effects cycle
    for e in 0..18u8 { s.via(&[7, 3, 2, e]); st(&mut s, &mut a, 150.0); }
    // bridge commands from the "screen"
    for i in 0..200u32 { s.m.board.uart_rx[1].extend(frame(0x3C, &[8, 3, (i % 4 + 1) as u8])); st(&mut s, &mut a, 4.0); }
    // Bluetooth: pair, type, 2.4G
    s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(4, 1, true); st(&mut s, &mut a, 80.0); s.key(4, 1, false); s.key(5, 10, false); st(&mut s, &mut a, 2500.0);
    a.pair_request = true; st(&mut s, &mut a, 1500.0);
    for c in 1..10 { s.key(3, c, true); st(&mut s, &mut a, 20.0); s.key(3, c, false); st(&mut s, &mut a, 20.0); }
    for p in [vec![1u8], vec![8, 3, 1], vec![4, 0, 3, 1]] { a.to_keyboard.push_back({ let mut v = p.clone(); v.resize(32, 0); v }); st(&mut s, &mut a, 300.0); }
    s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(4, 4, true); st(&mut s, &mut a, 3300.0); s.key(4, 4, false); s.key(5, 10, false); st(&mut s, &mut a, 500.0);
    a.dongle = true; a.pair_request = true; st(&mut s, &mut a, 2500.0);
    for c in 1..10 { s.key(3, c, true); st(&mut s, &mut a, 20.0); s.key(3, c, false); st(&mut s, &mut a, 20.0); }
    s.set_cable(false); st(&mut s, &mut a, 3000.0); s.set_cable(true); st(&mut s, &mut a, 3000.0);
    println!("link: {}; restarts {}", a.status(&mut s), s.m.reboots);
    // results
    let ram = &s.m.board.ram;
    let lowest = (lo..hi).find(|&i| ram[i] != MARK).map(|i| 0x2000_0000 + i as u32);
    let untouched_from_bss = (lo..hi).take_while(|&i| ram[i] == MARK).count();
    println!("lowest address written in the marked area: {:x?}", lowest);
    println!("untouched bytes right after the end of the variables (0x{:X}): {} (stack used down to {:x?}, deepest stack {} bytes)",
        BSS_END, untouched_from_bss, lowest, lowest.map(|l| 0x2000_BC00 - l).unwrap_or(0));
}
