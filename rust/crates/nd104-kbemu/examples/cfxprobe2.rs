//! custom-fx RE probe 2: mode storage bytes, clamping, who calls ws2812_setleds (0x2000e4a0).
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    let rd = |s: &Session, a: u32| s.m.board.ram[(a - 0x20000000) as usize];
    for v in [5u8, 6, 9, 50, 51, 60] {
        let r = s.via(&[7, 3, 2, v]); s.run_ms(200.0);
        let g = s.via(&[8, 3, 2]);
        println!("key set {v:2} -> reply {:?} get {:?} | c6a.. {:02x?} 10a8.. {:02x?} a7e2.. {:02x?}", &r.unwrap()[..4], &g.unwrap()[..4],
          (0..6).map(|i| rd(&s, 0x20000c68 + i)).collect::<Vec<_>>(), (0..6).map(|i| rd(&s, 0x200010a6 + i)).collect::<Vec<_>>(), (0..4).map(|i| rd(&s, 0x2000a7e2 + i)).collect::<Vec<_>>());
    }
    let snap = |s: &Session| s.m.board.ram.clone();
    let mut snaps = vec![];
    let vals = [3u8, 7, 12];
    for v in vals { s.via(&[7, 2, 2, v]); s.run_ms(200.0); snaps.push(snap(&s)); println!("bar get {:?}", &s.via(&[8, 2, 2]).unwrap()[..4]); }
    for i in 0..snaps[0].len() { let a = snaps[0][i]; let b = snaps[1][i]; let c = snaps[2][i];
        if a != b && b != c && a != c && (a as u32 * 4 + 3) % 1 == 0 { if (a == 7 && b == 15 && c == 25) || (a==3&&b==7&&c==12) || (a==6&&b==14&&c==24) { println!("bar cand {:#x}: {a} {b} {c}", 0x20000000 + i); } } }
    for v in [43u8, 44, 50] { let r = s.via(&[7, 2, 2, v]); s.run_ms(200.0); println!("bar set {v} -> {:?} get {:?}", &r.unwrap()[..4], &s.via(&[8, 2, 2]).unwrap()[..4]); }
    s.m.breakpoints = vec![0x2000e4a0];
    for _ in 0..3 {
        s.m.halted = None;
        let st = s.m.board.cycles; while s.m.halted.is_none() && s.m.board.cycles < st + 10_000_000 { s.m.run(20000); }
        println!("setleds a0 {:#x} a1 {} ra {:#x} trapdepth {} sp {:#x}", s.m.cpu.x[10], s.m.cpu.x[11], s.m.cpu.x[1], s.m.cpu.trap_depth(), s.m.cpu.x[2]);
        s.m.breakpoints.clear(); s.m.halted = None; s.m.run(10); s.m.breakpoints = vec![0x2000e4a0];
    }
}
