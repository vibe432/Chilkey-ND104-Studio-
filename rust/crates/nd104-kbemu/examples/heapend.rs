//! Where does the heap after bss (0x2000B1B8) end? Look for variables holding pointers into 0x2000B1B8..0x2000BC00
//! (newlib's sbrk break), after a busy run.
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(2000.0);
    for r in 0..8 { for c in 0..16 { s.key(r, c, true); s.run_ms(10.0); s.key(r, c, false); s.run_ms(10.0); } }
    let ram = &s.m.board.ram;
    for a in (0xF50..0xB1B8).step_by(4) {
        let v = u32::from_le_bytes([ram[a], ram[a + 1], ram[a + 2], ram[a + 3]]);
        if (0x2000_B1B8..0x2000_BC00).contains(&v) { println!("var at {:#x} = {v:#x}", 0x2000_0000 + a); }
    }
    // last non-zero byte between bss end and the deepest stack seen (~0x2000B880)
    let last = (0xB1B8..0xB880).rev().find(|&i| ram[i] != 0).map(|i| 0x2000_0000 + i);
    println!("last non-zero byte below 0x2000B880: {last:x?}");
    println!("non-zero runs: {}", { let mut v = vec![]; let mut i = 0xB1B8; while i < 0xB880 { if ram[i] != 0 { let st = i; while i < 0xB880 && ram[i] != 0 { i += 1; } v.push(format!("{:#x}-{:#x}", 0x2000_0000 + st, 0x2000_0000 + i)); } i += 1; } v.join(" ") });
}
