//! Map the screen's external flash (memory-mapped at 0x70000000) with the read-only peek (op 31): which 64 KB blocks
//! hold data and which are blank (0xFF), and whether the upper half mirrors the lower one (= the chip's size).
//! usage: xipmap [start_hex] [end_hex] [step_hex]
use nd104_core::device::Device;
fn main() {
    let arg = |i: usize, d: u32| std::env::args().nth(i).map(|s| u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap()).unwrap_or(d);
    let (start, end, step) = (arg(1, 0x7000_0000), arg(2, 0x7100_0000), arg(3, 0x10000));
    let d = Device::keyboard().unwrap();
    let word = |addr: u32| -> Option<u32> {
        let mut v = 0u32;
        for k in 0..8u8 {
            let r = d.np(&[31, (addr >> 24) as u8, (addr >> 16) as u8, (addr >> 8) as u8, addr as u8, k]).ok().flatten()?;
            if r > 15 { return None; }
            v |= ((r & 15) as u32) << (k * 4);
        }
        Some(v)
    };
    let mut a = start;
    let mut line = String::new();
    while a < end {
        let w: Vec<Option<u32>> = [0u32, 0x100, step / 2, step - 4].iter().map(|o| word(a + o)).collect();
        let c = if w.iter().any(|x| x.is_none()) { '?' } else if w.iter().all(|x| *x == Some(0xFFFF_FFFF)) { '.' } else { '#' };
        line.push(c);
        if line.len() == 32 { println!("{:#010x} {line}", a + step - 32 * step); line.clear(); }
        if c == '?' { eprintln!("no answer at {a:#x}"); }
        a += step;
    }
    if !line.is_empty() { println!("{line}"); }
    for off in [0x0u32, 0x80000, 0x80100, 0x100000, 0x200000, 0x300000, 0x400000] {
        let (lo, hi) = (word(0x7000_0000 + off), word(0x7080_0000 + off));
        println!("mirror check +{off:#x}: {:x?} vs 8 MB higher {:x?}", lo, hi);
    }
}
