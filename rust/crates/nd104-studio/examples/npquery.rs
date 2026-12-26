//! Ask the screen (through the keyboard) a patched-firmware query (hex). usage: npquery 45 49
use nd104_core::{device::Device, protocol as p};
fn main() {
    let kb = Device::keyboard().unwrap();
    for h in std::env::args().skip(1) { let w = u8::from_str_radix(&h, 16).unwrap(); println!("query {w:#04x}: {:?}", p::query(&kb, w)); }
}
