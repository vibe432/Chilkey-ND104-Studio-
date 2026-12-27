//! Send one np payload (decimal bytes) over the keyboard link and print the answer. usage: npsend2 51 0 9 120
fn main() {
    let p: Vec<u8> = std::env::args().skip(1).map(|a| a.parse().unwrap()).collect();
    let d = nd104_core::device::Device::keyboard().unwrap();
    println!("{:?}", d.np(&p));
}
