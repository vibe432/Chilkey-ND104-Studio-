//! Read words the screen's CPU sees at an address (read-only peek, op 31): xippeek <addr_hex> [words]
use nd104_core::device::Device;
fn main() {
    let a = u32::from_str_radix(std::env::args().nth(1).unwrap().trim_start_matches("0x"), 16).unwrap();
    let n: u32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(4);
    let d = Device::keyboard().unwrap();
    for w in 0..n {
        let addr = a + w * 4;
        let mut v = 0u32;
        for k in 0..8u8 {
            let r = d.np(&[31, (addr >> 24) as u8, (addr >> 16) as u8, (addr >> 8) as u8, addr as u8, k]).ok().flatten().unwrap_or(0xFF);
            v |= ((r & 15) as u32) << (k * 4);
        }
        println!("{addr:#010x}: {:02x?}", v.to_le_bytes());
    }
}
