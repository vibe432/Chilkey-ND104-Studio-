//! Real dongle: who answers a valid U-BEST frame? Fast (~1-2 ms) = the dongle itself, slower = it crossed the radio.
use nd104_core::device::{link_lock, Device};
use std::time::{Duration, Instant};
fn crc16(d: &[u8]) -> u16 { let mut c: u16 = 0xFFFF; for &b in d { c ^= (b as u16) << 8; for _ in 0..8 { c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 }; } } c }
fn frame(h: u8) -> Vec<u8> { let mut p = vec![0u8; 32]; p[8] = 0xA5; p[9] = 0x3B; p[11] = 2; p[12] = 11; p[13] = 0;
    let sum: u32 = p[9..].iter().map(|&b| b as u32).sum(); p[14] = ((sum ^ 0xFF) & 0xFF) as u8; p[0] = h; p[1] = 2; p[5] = 7; let c = crc16(&p); p[6] = c as u8; p[7] = (c >> 8) as u8; p }
fn main() {
    let kb = Device::keyboard().unwrap();
    for (name, p) in [("U-BEST 0x1D (stock kb: rejects)", frame(0x1D)), ("U-BEST 0x1C (screen query)", frame(0x1C)), ("VIA protocol version", { let mut v = vec![1u8]; v.resize(32, 0); v }), ("U-BEST 0x1D again", frame(0x1D))] {
        for _ in 0..3 {
            let _g = link_lock().lock();
            kb.drain();
            let t = Instant::now(); kb.write(&p).unwrap();
            let mut first = None;
            while t.elapsed() < Duration::from_millis(400) { if let Some(r) = kb.read(Duration::from_millis(20)) { if r[0] == p[0] { first = Some((t.elapsed().as_secs_f64() * 1e3, r)); break; } } }
            match first { Some((ms, r)) => println!("{name:<34} {ms:6.1} ms  {}", r[..8].iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")), None => println!("{name:<34} no reply") }
            drop(_g); std::thread::sleep(Duration::from_millis(120));
        }
    }
}
