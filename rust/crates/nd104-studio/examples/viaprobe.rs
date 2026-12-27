//! Read-only VIA probe over whatever link the keyboard is on.
use nd104_core::device::Device;
use std::time::{Duration, Instant};
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }
fn main() {
    let kb = Device::keyboard().expect("keyboard");
    let reqs: Vec<(&str, Vec<u8>)> = vec![
        ("protocol version", vec![0x01]),
        ("uptime (get kb value 1)", vec![0x02, 0x01]),
        ("layout options (get 2)", vec![0x02, 0x02]),
        ("lighting brightness", vec![0x08, 0x03, 0x01]),
        ("keymap layer0 r0c0", vec![0x04, 0, 0, 0]),
        ("layer count", vec![0x11]),
        ("macro count", vec![0x0C]),
        ("macro buffer size", vec![0x0D]),
        ("encoder layer0 idx0 cw", vec![0x14, 0, 0, 1]),
        ("vial get keyboard id", vec![0xFE, 0x00]),
    ];
    for (n, r) in reqs {
        let t = Instant::now();
        match kb.via(&r, 1) { Ok(Some(x)) => println!("{n:<26} {:4.0} ms  {}", t.elapsed().as_secs_f64()*1e3, hex(&x[..x.len().min(16)])), Ok(None) => println!("{n:<26} no reply"), Err(e) => println!("{n:<26} error {e}") }
        std::thread::sleep(Duration::from_millis(100));
    }
}
