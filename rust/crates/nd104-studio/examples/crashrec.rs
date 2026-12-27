//! Read the screen's crash record (48 bytes at query 0xC8..) and diagnostics start count (query 0x84).
use nd104_core::{device::Device, protocol as p};
fn main() {
    let scr = Device::screen().or_else(|_| Device::keyboard()).expect("screen");
    let b: Vec<u8> = (0..48u8).map(|i| p::query(&scr, 0xC8 + i).ok().flatten().unwrap_or(0xEE)).collect();
    println!("crash record: {}", b.chunks(4).map(|c| format!("{:08x}", u32::from_le_bytes([c[0], c[1], c[2], c[3]]))).collect::<Vec<_>>().join(" "));
    println!("magic as text: {:?}", String::from_utf8_lossy(&b[0..4]));
    let starts: Vec<u8> = (0..4u8).map(|i| p::query(&scr, 0x84 + i).ok().flatten().unwrap_or(0xEE)).collect();
    println!("screen starts counter: {:?}", starts);
}
