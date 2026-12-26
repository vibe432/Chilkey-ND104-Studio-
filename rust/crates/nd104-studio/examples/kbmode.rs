//! Knob/Calc mode on the real keyboard (screen-keys-knob): kbmode [get|screen|computer]
fn main() {
    let kb = nd104_core::device::Device::keyboard().expect("keyboard");
    match std::env::args().nth(1).as_deref() {
        Some("screen") => { kb.via(&[5, 5, 7, 0, 0, 0], 4).unwrap(); }
        Some("computer") => { kb.via(&[5, 5, 7, 0, 0, 1], 4).unwrap(); }
        _ => {}
    }
    let r = kb.via(&[4, 5, 7, 0], 4).unwrap().unwrap_or_default();
    let v = if r.len() >= 6 { (r[4] as u16) << 8 | r[5] as u16 } else { 0xFFFF };
    println!("mode slot {v:04x}: {}", if v == 0 { "screen mode" } else if v == 0xFFFF { "no answer" } else { "computer mode" });
}
