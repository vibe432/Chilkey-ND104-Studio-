//! How fast the keyboard link carries screen commands: N harmless commands (clear the Settings preview), batched.
use nd104_core::device::Device;
fn main() {
    let kb = Device::keyboard().unwrap();
    println!("bluetooth: {}", kb.is_bluetooth());
    for n in [16usize, 64, 160] {
        let p: Vec<Vec<u8>> = (0..n).map(|_| vec![32u8, 0xFF]).collect();
        let t = std::time::Instant::now();
        let r = kb.np_batch(&p).unwrap();
        let ok = r.iter().filter(|s| **s == Some(0xFE)).count();
        let ms = t.elapsed().as_millis();
        println!("{n} commands: {ok} ok in {ms} ms = {:.0} per second (~{:.1} KB/s of screen data)", ok as f64 * 1000.0 / ms as f64, ok as f64 * 24.0 / ms as f64);
    }
}
