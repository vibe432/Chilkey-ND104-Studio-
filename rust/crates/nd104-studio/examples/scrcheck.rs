//! Read-only check of the real screen after an install: is it the new firmware, and its saved state.
use nd104_core::{device::Device, protocol as p};
fn main() {
    std::thread::sleep(std::time::Duration::from_secs(1));
    let scr = Device::screen().or_else(|_| Device::keyboard()).expect("screen not found");
    for (n, w) in [("Settings on the screen (0x49, 1 = yes)", 0x49u8), ("accent index (0x4A, 127 = custom)", 0x4A), ("clock style (0x42)", 0x42), ("clock look (0x4B)", 0x4B), ("current page (0)", 0), ("crash record word 0 (0xC8)", 0xC8)] {
        println!("{n:<42} {:?}", p::query(&scr, w).ok().flatten());
    }
}
