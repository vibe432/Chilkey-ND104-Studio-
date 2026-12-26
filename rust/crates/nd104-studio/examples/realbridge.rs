//! Real keyboard + screen: the screen's Settings changes the keyboard's lighting effect over the bridge.
//! Reads the keyboard over USB before/after, then turns it back. Knob frames go to the screen's USB link.
use nd104_core::{device::Device, frames::ctrl, protocol as p};
use std::time::Duration;
fn knob(scr: &Device, code: u8) {
    let mut f = vec![0xA5, 0x3A, 0x00, 0x03, 0x00, 0x01, code];
    let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8);
    let _ = scr.write(&f); std::thread::sleep(Duration::from_millis(700));
}
fn effect(kb: &Device) -> Option<u8> { p::rgb_get(kb, p::EFFECT).ok().flatten().map(|v| v[0]) }
fn main() {
    let scr = Device::screen().expect("screen USB");
    let kb = Device::keyboard().expect("keyboard USB");
    let e0 = effect(&kb);
    println!("keyboard effect before: {e0:?}");
    let _ = scr.np(&ctrl(&[28, 0, 8])); std::thread::sleep(Duration::from_secs(4));   // Settings (reads the keyboard's lighting)
    println!("screen page {:?}", p::query(&scr, 0).ok().flatten());
    for _ in 0..7 { knob(&scr, 0xE9); }                     // down to "Key light effect" (row 7: accent, match colour, style, layout, side, OS, motion above it)
    knob(&scr, 0xE2); knob(&scr, 0xE9); knob(&scr, 0xE2);    // edit, +1, save
    std::thread::sleep(Duration::from_secs(2));
    let e1 = effect(&kb);
    println!("keyboard effect after the screen changed it: {e1:?}  -> bridge {}", if e1.is_some() && e1 != e0 { "WORKS" } else { "did not change it" });
    knob(&scr, 0xE2); knob(&scr, 0xEA); knob(&scr, 0xE2);    // put it back
    std::thread::sleep(Duration::from_secs(2));
    println!("restored: {:?} (was {e0:?})", effect(&kb));
    for _ in 0..7 { knob(&scr, 0xEA); }
    let _ = scr.np(&ctrl(&[28, 0, 16]));
}
