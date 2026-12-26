//! Read-only: which packets survive the 2.4G dongle? Each one makes stock firmware do nothing but reply.
use nd104_core::device::Device;
use std::time::{Duration, Instant};
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }
fn main() {
    let kb = Device::keyboard().expect("keyboard");
    for (n, r, m) in [("08 get, unused channel 3B", vec![0x08u8, 0x3B, 0x01, 0xAA, 0xBB, 0xCC], 2usize),
                      ("08 get, unused channel 7F", vec![0x08, 0x7F, 0x01, 0x11, 0x22], 2),
                      ("08 get, rgb channel 3 bright", vec![0x08, 0x03, 0x01], 2),
                      ("02 get kb value, bad sub 0x77", vec![0x02, 0x77], 1),
                      ("vial FE 00", vec![0xFE, 0x00], 1)] {
        let t = Instant::now();
        let _ = kb.write(&{ let mut v = r.clone(); v.resize(32, 0); v });
        let mut got = vec![];
        while t.elapsed() < Duration::from_millis(1500) { if let Some(x) = kb.read(Duration::from_millis(50)) { got.push(format!("{:.0}ms {}", t.elapsed().as_secs_f64()*1e3, hex(&x[..x.len().min(10)]))); } }
        println!("{n:<32} -> {}", if got.is_empty() { "nothing".into() } else { got.join(" | ") });
        let _ = m;
        std::thread::sleep(Duration::from_millis(100));
    }
}
