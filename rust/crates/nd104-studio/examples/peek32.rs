//! Read 32-bit words from the screen's RAM with the read-only peek (op 31). usage: peek32 <hex addr> <words>
use nd104_core::device::Device;
fn main() {
    let a = u32::from_str_radix(&std::env::args().nth(1).unwrap(), 16).unwrap();
    let n: u32 = std::env::args().nth(2).unwrap().parse().unwrap();
    let d = Device::keyboard().unwrap();
    for w in 0..n {
        let addr = a + w * 4;
        let mut v = 0u32;
        for k in 0..8u8 {
            let r = d.np(&[31, (addr >> 24) as u8, (addr >> 16) as u8, (addr >> 8) as u8, addr as u8, k]).ok().flatten().unwrap_or(0xFF);
            v |= ((r & 15) as u32) << (k * 4);
        }
        println!("{addr:#x}: {v:#010x}");
    }
}
