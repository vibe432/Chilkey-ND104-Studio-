//! Read the screen's diagnostics: saves done / refused (DIAG[16], [17]) and the start counter. Optional: clear (op 17).
use nd104_core::{device::Device, protocol as p};
fn word(scr: &Device, base: u8) -> u32 { (0..4u8).map(|i| p::query(scr, base + i).ok().flatten().unwrap_or(0) as u32).enumerate().fold(0, |a, (i, b)| a | b << (8 * i)) }
fn main() {
    let scr = Device::screen().or_else(|_| Device::keyboard()).expect("screen");
    if std::env::var("CLEAR").is_ok() { println!("clear stopwatch + crash record: {:?}", scr.np(&nd104_core::frames::ctrl(&[17])).ok().flatten()); }
    println!("starts {}  saves done {}  saves refused {}  crash magic {:#010x} count {}",
        word(&scr, 0x84), word(&scr, 0x80 + 68), word(&scr, 0x80 + 64), word(&scr, 0xC8), word(&scr, 0xC8 + 40));
}
