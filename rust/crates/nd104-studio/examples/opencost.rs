//! How long does opening the devices cost, vs asking a question on an open one?
use nd104_core::{device::Device, protocol as p};
use std::time::Instant;
fn main() {
    let n = 20;
    let t = Instant::now(); for _ in 0..n { let _ = Device::keyboard().unwrap(); } println!("open keyboard: {:.1} ms each", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
    let t = Instant::now(); for _ in 0..n { let _ = Device::screen().unwrap(); } println!("open screen:   {:.1} ms each", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
    let t = Instant::now(); for _ in 0..n { let kb = Device::keyboard().unwrap(); let _ = p::query(&kb, 0x40); } println!("open keyboard + query (as the engine does): {:.1} ms each", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
    let (mut ta, mut tb, mut tc) = (0.0, 0.0, 0.0);
    for _ in 0..n {
        let t = Instant::now(); let k = Device::keyboard().unwrap(); ta += t.elapsed().as_secs_f64();
        let t = Instant::now(); let _ = p::query(&k, 0x40); tb += t.elapsed().as_secs_f64();
        let t = Instant::now(); drop(k); tc += t.elapsed().as_secs_f64();
    }
    println!("  split: open {:.1} ms, query {:.1} ms, close {:.1} ms", ta * 1000.0 / n as f64, tb * 1000.0 / n as f64, tc * 1000.0 / n as f64);
    let kb = Device::keyboard().unwrap();
    let t = Instant::now(); for _ in 0..n { let _ = p::query(&kb, 0x40); } println!("query on an open keyboard handle (rerouted to the screen): {:.1} ms each", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
    let s = Device::screen().unwrap();
    let t = Instant::now(); for _ in 0..n { let _ = p::query(&s, 0x40); } println!("query on an open screen handle: {:.1} ms each", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
}
// (appended) breakdown
#[allow(dead_code)]
fn _unused() {}
