//! Send an album cover to the screen and report every answer. usage: artprobe <url>
use nd104_core::{device::Device, protocol as p};
fn main() {
    let u = std::env::args().nth(1).unwrap();
    let b = nd104_core::spotify::fetch_bytes(&u); println!("fetched {:?}", b.as_ref().map(|b| b.len()));
    let img = b.and_then(|b| image::load_from_memory(&b).ok()); println!("decoded {}", img.is_some());
    println!("screen(): {:?}", Device::screen().map(|_| ()).map_err(|e| e.to_string()));
    let kb = Device::keyboard().unwrap();
    let t = std::time::Instant::now();
    let r = p::album_art(&kb, img.as_ref());
    println!("album_art via keyboard: {:?} in {:.1}s", r.map_err(|e| e.to_string()), t.elapsed().as_secs_f32());
}
