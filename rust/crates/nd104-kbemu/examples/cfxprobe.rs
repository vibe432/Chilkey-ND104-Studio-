//! custom-fx RE probe: where the key/bar effect modes live in RAM, the hottest code while lights render, the LED DMA buffer.
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    let snap = |s: &Session| s.m.board.ram.clone();
    let mut prev = None;
    for (ch, vals) in [(3u8, [5u8, 6, 9]), (2u8, [3u8, 7, 12])] {
        let mut snaps = vec![];
        for v in vals { s.via(&[7, ch, 2, v]); s.run_ms(200.0); snaps.push(snap(&s)); }
        let mut hits = vec![];
        for i in 0..snaps[0].len() { if snaps[0][i] == vals[0] && snaps[1][i] == vals[1] && snaps[2][i] == vals[2] { hits.push(format!("{:#x}", 0x20000000 + i)); } }
        println!("channel {ch} mode bytes: {:?}", hits);
        prev = Some(snaps);
    }
    let _ = prev;
    let b = 0x2400u32;
    let rg = |o: u32| u32::from_le_bytes(s.m.board.regs[(b + o) as usize..(b + o) as usize + 4].try_into().unwrap());
    println!("TMR1 dma beg {:#x} end {:#x} period {}", rg(0x18), rg(0x1c), rg(0xc));
    s.via(&[7, 3, 2, 13]); s.run_ms(300.0);
    let mut h = std::collections::HashMap::<u32, u64>::new();
    let start = s.m.board.cycles;
    while s.m.board.cycles < start + s.m.board.hclk as u64 / 10 { s.m.run(1); *h.entry(s.m.cpu.pc).or_default() += 1; }
    let mut v: Vec<_> = h.into_iter().collect(); v.sort_by(|a, b| b.1.cmp(&a.1));
    for (pc, n) in v.iter().take(60) { println!("{pc:#x} {n}"); }
}
