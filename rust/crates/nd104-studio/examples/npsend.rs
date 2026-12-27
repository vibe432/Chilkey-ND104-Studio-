//! Send one patched-firmware command (bytes in hex) and print the status. usage: npsend 21 e9 01
use nd104_core::device::Device;
fn main() {
    let p: Vec<u8> = std::env::args().skip(1).map(|h| u8::from_str_radix(&h, 16).unwrap()).collect();
    for (name, d) in [("screen", Device::screen()), ("keyboard", Device::keyboard())] {
        match d { Ok(d) => println!("{name}: {:?}", d.np(&p)), Err(e) => println!("{name}: {e}") }
    }
}
