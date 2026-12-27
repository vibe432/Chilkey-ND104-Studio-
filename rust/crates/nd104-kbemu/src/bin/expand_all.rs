// Dev check: print every 16-bit encoding and its 32-bit expansion as .inst lines.
fn main() {
    let mut a = String::new();
    let mut b = String::new();
    for c in 0u32..0x10000 {
        if c & 3 == 3 { continue; }
        a.push_str(&format!(".hword 0x{:04x}\n", c));
        match nd104_kbemu::cpu::expand(c as u16) {
            Some(i) => b.push_str(&format!(".word 0x{:08x}\n", i)),
            None => b.push_str(".word 0x00000000\n"),
        }
    }
    std::fs::write(std::env::args().nth(1).unwrap(), a).unwrap();
    std::fs::write(std::env::args().nth(2).unwrap(), b).unwrap();
}
