//! Ask the screen to run the probe at an external-flash address (op 50): it must start with "NDX1". usage: xcall <hex addr>
use nd104_core::device::Device;
fn main() {
    let a = u32::from_str_radix(std::env::args().nth(1).unwrap().trim_start_matches("0x"), 16).unwrap();
    let d = Device::keyboard().unwrap();
    let r = d.np(&[50, (a >> 24) as u8, (a >> 16) as u8, (a >> 8) as u8, a as u8]);
    println!("{a:#x}: {r:?}  (42 = the code ran from the external flash; 251 = no NDX1 there; 252 = refused address)");
}
