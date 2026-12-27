//! Longest GUI-thread stall on the current page while NOT switching: repeat N times: reset, wait S seconds, read
//! DIAG[4] (ms) and DIAG[7] (the step it started at, CRUMB number). usage: gstall [N] [S]
use nd104_core::{device::Device, protocol as p};
fn b(scr: &Device, q: u8) -> u32 { p::query(scr, q).ok().flatten().unwrap_or(0) as u32 }
fn main() {
    let a: Vec<u64> = std::env::args().skip(1).filter_map(|x| x.parse().ok()).collect();
    let (n, s) = (a.first().copied().unwrap_or(5), a.get(1).copied().unwrap_or(5));
    let scr = Device::screen().or_else(|_| Device::keyboard()).expect("screen");
    let _ = p::query(&scr, 0x80 + 29);
    for _ in 0..n {
        std::thread::sleep(std::time::Duration::from_secs(s));
        let ms = b(&scr, 0x90) | b(&scr, 0x91) << 8 | b(&scr, 0x92) << 16;
        let step = b(&scr, 0x9C) | b(&scr, 0x9E) << 16;
        let _ = p::query(&scr, 0x80 + 29);               // (returns step byte 1, resets)
        println!("longest GUI stall {ms:>5} ms  started at step {step:#x}");
    }
}
