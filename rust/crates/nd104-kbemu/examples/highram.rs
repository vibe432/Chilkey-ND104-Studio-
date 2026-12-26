//! Is RAM above the RAM-resident code (0x20018F6C..0x20020000) used? Busy run incl. Bluetooth, then list non-zero runs.
use nd104_kbemu::{session::Session, wireless::Air};
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    let mut a = Air::default();
    s.boot(6000.0).unwrap();
    let st = |s: &mut Session, a: &mut Air, ms: f64| { let t = s.ms(); while s.ms() - t < ms { s.run_ms(2.0); a.tick(s); } };
    for r in 0..8 { for c in 0..16 { s.key(r, c, true); st(&mut s, &mut a, 10.0); s.key(r, c, false); st(&mut s, &mut a, 10.0); } }
    s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(4, 1, true); st(&mut s, &mut a, 80.0); s.key(4, 1, false); s.key(5, 10, false); st(&mut s, &mut a, 2500.0);
    a.pair_request = true; st(&mut s, &mut a, 3000.0);
    println!("link {}", a.status(&mut s));
    let ram = &s.m.board.ram;
    println!("ram size {:#x}", ram.len());
    let (lo, hi) = (0x18F6C, ram.len().min(0x20000));
    let mut runs = vec![]; let mut i = lo; let mut total = 0;
    while i < hi { if ram[i] != 0 { let st = i; while i < hi && ram[i] != 0 { i += 1; } total += i - st; runs.push((st, i)); } i += 1; }
    println!("non-zero bytes {total} in {} runs; first {:x?} last {:x?}", runs.len(), runs.first().map(|r| 0x2000_0000 + r.0), runs.last().map(|r| 0x2000_0000 + r.1));
    // biggest all-zero gaps
    let mut gaps = vec![]; let mut prev = lo; for r in &runs { if r.0 > prev { gaps.push((r.0 - prev, prev)); } prev = r.1; } if hi > prev { gaps.push((hi - prev, prev)); }
    gaps.sort(); gaps.reverse();
    for g in gaps.iter().take(5) { println!("zero gap {} bytes at {:#x}", g.0, 0x2000_0000 + g.1); }
}
