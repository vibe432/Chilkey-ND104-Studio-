//! Read-only link probe for the real keyboard: which link, and how the screen's status replies come back.
//! Sends only query 0 (current page) and query 8 (scene support): the same reads the engine makes every second.
use nd104_core::device::{link_lock, Device};
use nd104_core::frames;
use std::time::{Duration, Instant};

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }

fn main() {
    let kb = Device::keyboard().expect("keyboard not found");
    println!("link: {:?}  bluetooth: {}", kb.link, kb.is_bluetooth());
    let n: usize = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(12);
    let mut lat = vec![];
    let mut lost = 0;
    for i in 0..n {
        let what = if i % 2 == 0 { 0u8 } else { 8 };
        let _g = link_lock().lock();
        kb.drain();
        let t0 = Instant::now();
        kb.write(&frames::build_cmd(frames::NP_CMD, &[11, what], 2)).unwrap();
        let mut got = None;
        let mut seen = vec![];
        while t0.elapsed() < Duration::from_millis(2000) {
            if let Some(r) = kb.read(Duration::from_millis(50)) {
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                if r.len() >= 13 && r[8] == 0xA5 && r[9] == 0x3B { got = Some((ms, r)); break; }
                seen.push(format!("{ms:.0}ms {}", hex(&r[..r.len().min(14)])));
            }
        }
        match got {
            Some((ms, r)) => { lat.push(ms); println!("query {what}: reply {ms:6.0} ms  status {:02x}  ({} other reports first: {})", r[12], seen.len(), seen.join(" | ")); }
            None => { lost += 1; println!("query {what}: NO reply in 2 s   other reports: {}", seen.join(" | ")); }
        }
        drop(_g);
        std::thread::sleep(Duration::from_millis(150));
    }
    lat.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if !lat.is_empty() { println!("answered {}/{}  median {:.0} ms  worst {:.0} ms", lat.len(), n, lat[lat.len() / 2], lat[lat.len() - 1]); }
    println!("lost {lost}");
}
