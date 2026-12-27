//! The screen's stall statistics: longest gap between its ticks (overall), the slowest page build (which, how long),
//! the slowest stock tick. (DIAG words through query 0x80 + byte offset.)
use nd104_core::{device::Device, protocol as p};
fn word(d: &Device, base: u8) -> u32 { (0..4u8).map(|i| p::query(d, base + i).ok().flatten().unwrap_or(0) as u32).enumerate().fold(0, |a, (i, b)| a | b << (8 * i)) }
fn main() {
    let d = Device::keyboard().unwrap();
    println!("longest stall since last key {} ms, overall {} ms; slowest page build: page {} in {} ms; slowest stock tick {} ms; heartbeat {}",
        word(&d, 0x80 + 40), word(&d, 0x80 + 44), word(&d, 0x80 + 52), word(&d, 0x80 + 56), word(&d, 0x80 + 60), word(&d, 0x80 + 20));
}
